use super::*;

// Keep driver identity separate from classification and physical proximity.
// The local sample remains useful when the optional driver feed disconnects.
#[derive(Clone, Copy)]
struct Driver<'a> {
    row: &'a Value,
    local: Option<&'a Value>,
}
impl Driver<'_> {
    fn number(self, name: &str) -> Option<f64> {
        self.row[name]
            .as_f64()
            .or_else(|| self.local?[name].as_f64())
    }
    fn player(self) -> bool {
        self.local.is_some()
    }
    fn order(self, key: &str) -> Option<f64> {
        if self.player() {
            Some(0.)
        } else {
            self.row[key].as_f64()
        }
    }
}

fn drivers<'a>(sample: &'a Value, relative: bool, scope: &str, count: usize) -> Vec<Driver<'a>> {
    let source = sample["race"]["standings"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut list = Vec::with_capacity(source.len() + 1);
    let mut player = false;
    for row in source.iter().filter(|v| v.is_object()) {
        let local = row["player"] == true;
        player |= local;
        list.push(Driver {
            row,
            local: local.then_some(sample),
        });
    }
    if !player {
        let own = Driver {
            row: &Value::Null,
            local: Some(sample),
        };
        let pos = own.number("position").unwrap_or(f64::INFINITY);
        let index = list.partition_point(|d| d.number("position").unwrap_or(f64::INFINITY) < pos);
        list.insert(index, own);
    }
    if relative {
        // Never compare metres and milliseconds or infer track order from race position.
        let key = if list
            .iter()
            .any(|d| !d.player() && d.number("relativeM").is_some())
        {
            "relativeM"
        } else {
            "relativeMs"
        };
        list.retain(|d| d.order(key).is_some());
        list.sort_by(|a, b| b.order(key).unwrap().total_cmp(&a.order(key).unwrap()));
    }
    if scope != "all" && list.len() > count {
        let center = list.iter().position(|d| d.player()).unwrap_or_default();
        let start = if scope == "top" {
            0
        } else {
            center.saturating_sub(count / 2).min(list.len() - count)
        };
        list.drain(..start);
        list.truncate(count);
    }
    list
}

fn opponent<'a>(list: &[Driver<'a>], target: &str, value: f64) -> Option<Driver<'a>> {
    let own = list.iter().find(|d| d.player())?;
    let (key, rank) = match target {
        "number" => ("number", value),
        "position" => ("position", value),
        "leader" => ("position", 1.),
        "behind" => ("position", own.number("position")? + 1.),
        _ => ("position", own.number("position")? - 1.),
    };
    list.iter()
        .copied()
        .find(|d| !d.player() && d.number(key) == Some(rank))
}

#[test]
fn classification_and_relative_use_different_orders_and_preserve_the_player() {
    let sample = serde_json::json!({"position":3,"race":{"standings":[
        {"position":1,"number":14,"relativeM":800},
        {"position":2,"number":31,"relativeM":100},
        {"position":3,"number":8,"player":true},
        {"position":4,"number":28,"relativeM":-70},
        {"position":5,"number":17,"relativeM":15,"lapDiff":-1},
        {"position":6,"number":16}
    ]}});
    let order = |relative, scope| {
        drivers(&sample, relative, scope, 3)
            .iter()
            .map(|d| d.number("position").unwrap() as i32)
            .collect::<Vec<_>>()
    };
    assert_eq!(order(false, "top"), [1, 2, 3]);
    assert_eq!(order(false, "around"), [2, 3, 4]);
    assert_eq!(order(false, "all"), [1, 2, 3, 4, 5, 6]);
    assert_eq!(order(true, "around"), [5, 3, 4]);
    let list = drivers(&sample, false, "all", 0);
    assert_eq!(
        opponent(&list, "ahead", 0.).unwrap().number("number"),
        Some(31.)
    );
    assert_eq!(
        opponent(&list, "number", 17.).unwrap().number("lapDiff"),
        Some(-1.)
    );
    assert!(opponent(&list, "position", 3.).is_none());
}

#[test]
fn missing_driver_feed_never_creates_fake_rivals_or_zero_times() {
    let sample = serde_json::json!({"position":5,"lastLapMs":101200});
    let list = drivers(&sample, false, "around", 5);
    assert_eq!(list.len(), 1);
    assert!(list[0].player());
    assert_eq!(list[0].number("position"), Some(5.));
    assert_eq!(list[0].number("lastLapMs"), Some(101200.));
    assert_eq!(list[0].number("bestLapMs"), None);
    assert!(opponent(&list, "ahead", 0.).is_none());
}

#[derive(Clone, Copy)]
struct Column {
    key: &'static str,
    label: &'static str,
    width: f32,
}

impl Content<'_> {
    fn driver_columns(&self, relative: bool) -> Vec<Column> {
        let mut cols = vec![Column {
            key: "position",
            label: "P",
            width: 28.,
        }];
        let mut add = |option, key, label, width| {
            if self.enabled(option) {
                cols.push(Column { key, label, width })
            }
        };
        add("showNumber", "number", "#", 36.);
        add(
            "showDriver",
            "name",
            "Пилот",
            if self.compact() { 74. } else { 101. },
        );
        add("showPit", "inPit", "PIT", 26.);
        if relative {
            add("showInterval", "relativeMs", "Интервал", 65.);
            add("showDistance", "relativeM", "Дистанция", 65.);
            add("showLapDiff", "lapDiff", "Круги", 38.);
        } else {
            add("showLaps", "laps", "Круги", 35.);
            add("showGap", "gapMs", "Отрыв", 64.);
            add("showLast", "lastLapMs", "Последний", 74.);
            add("showBest", "bestLapMs", "Лучший", 74.);
        }
        cols
    }
    fn driver_text(&self, d: Driver, key: &str) -> (String, Color) {
        let v = d.number(key);
        let mut ink = if d.player() && self.enabled("highlight") {
            self.accent
        } else {
            self.ink
        };
        let text = match key {
            "name" => {
                let name = text_or_dash(&d.row[key]);
                if name == "—" && d.player() {
                    self.tr("Вы").into()
                } else {
                    name.chars()
                        .take(if self.compact() { 12 } else { 18 })
                        .collect()
                }
            }
            "inPit" => match d.row[key]
                .as_bool()
                .or_else(|| d.local?["inPitLane"].as_bool())
            {
                Some(true) => {
                    ink = WARN;
                    "PIT".to_string()
                }
                Some(false) => String::new(),
                None => "—".into(),
            },
            "gapMs" if d.number("position") == Some(1.) => self.tr("Лидер").into(),
            "gapMs" => self.gap(v),
            "relativeMs" | "relativeM" | "lapDiff" => {
                if d.player() {
                    String::new()
                } else {
                    if v.is_some_and(|n| n < 0.) {
                        ink = color(&self.opts["behindColor"], BLUE);
                    }
                    match key {
                        "relativeMs" => self.gap(v),
                        "relativeM" => self.distance(v, true),
                        _ if v == Some(0.) => String::new(),
                        _ => self.unit(self.signed(v, 0), "кр."),
                    }
                }
            }
            "lastLapMs" | "bestLapMs" => {
                if v.is_some() && v == self.stat("sessionBestMs") {
                    ink = GOOD;
                }
                lap_time(v)
            }
            _ => self.fmt(v, 0),
        };
        if text == "—" {
            ink = self.muted;
        }
        (text, ink)
    }

    pub(super) fn standings(&self, p: &mut Painter, area: Area) -> Result<()> {
        let relative = self.key == "relative";
        let scope = self.option("scope").as_str().unwrap_or("around");
        let list = drivers(self.s(), relative, scope, rows(self.key, self.opts));
        let columns = self.driver_columns(relative);
        let strip = scope == "strip" || self.opts["view"] == "strip" || area.w > area.h * 6.;
        let highlight = self.enabled("highlight");
        let stacked = area.stacked(list.len());
        if strip || stacked {
            // Wrap on very narrow screens instead of stretching each driver's text.
            let across = if stacked {
                1
            } else {
                list.len().min((area.w / 85.).round().max(1.) as usize)
            };
            let lines = list.len().div_ceil(across);
            let scale = if stacked { 1.8 } else { 1. };
            for (i, &d) in list.iter().enumerate() {
                let tile = area.cell(i, across, lines).inset(1.5);
                self.plate(p, tile);
                let body = tile.inset(2.);
                let mut title = format!("P{}", self.fmt(d.number("position"), 0));
                if self.enabled("showNumber") {
                    title.push_str(&format!("  #{}", self.fmt(d.number("number"), 0)));
                }
                if self.enabled("showDriver") {
                    title.push_str(&format!("  {}", self.driver_text(d, "name").0));
                }
                if self.enabled("showPit") && d.row["inPit"] == true {
                    title.push_str(" PIT");
                }
                let ink = if d.player() && highlight {
                    self.accent
                } else {
                    self.ink
                };
                body.rows(0., 0.31)
                    .text(p, &title, 14. * scale, ink, true)?;
                let stats = columns
                    .iter()
                    .filter(|c| !matches!(c.key, "position" | "number" | "name" | "inPit"));
                let n = stats.clone().count().max(1);
                for (j, c) in stats.enumerate() {
                    let (value, ink) = self.driver_text(d, c.key);
                    if value.is_empty() {
                        continue;
                    }
                    let row = body.rows(0.31, 0.69).cell(j, 1, n);
                    if self.labels() {
                        row.columns(0., 0.42).text(
                            p,
                            self.tr(c.label),
                            10. * scale,
                            self.muted,
                            false,
                        )?;
                        row.columns(0.42, 0.58)
                            .text(p, &value, 13. * scale, ink, true)?;
                    } else {
                        row.text(p, &value, 14. * scale, ink, true)?;
                    }
                }
            }
            return Ok(());
        }
        let total: f32 = columns.iter().map(|c| c.width).sum();
        // Full classification flows into side-by-side columns when space permits.
        let groups = if scope == "all" {
            list.len()
                .div_ceil(rows(self.key, self.opts))
                .min((area.w / (total * 0.7)).floor().max(1.) as usize)
        } else {
            1
        };
        let n = list.len().div_ceil(groups);
        for (g, group) in list.chunks(n).enumerate() {
            let block = area.cell(g, groups, 1).inset(1.);
            let head = if self.labels() {
                (block.h / (n as f32 + 1.)).min(16.)
            } else {
                0.
            };
            let row_h = ((block.h - head) / n as f32).min(if self.compact() { 23. } else { 56. });
            let mut x = block.x;
            for c in &columns {
                let w = block.w * c.width / total;
                if self.labels() {
                    Area {
                        x,
                        y: block.y,
                        w,
                        h: head,
                    }
                    .text(p, self.tr(c.label), 10., self.muted, false)?;
                }
                x += w;
            }
            for (i, &d) in group.iter().enumerate() {
                let row = Area {
                    y: block.y + head + row_h * i as f32,
                    h: row_h,
                    ..block
                }
                .inset(1.);
                let active = d.player() && highlight;
                if i % 2 == 0 || active {
                    self.plate(p, row);
                }
                let mut x = row.x;
                for c in &columns {
                    let w = row.w * c.width / total;
                    let field = Area { x, w, ..row };
                    let (text, mut ink) = self.driver_text(d, c.key);
                    let rank = c.key == "position";
                    if rank && active {
                        p.rounded(x, row.y, w, row.h, 2., self.accent);
                        ink = contrast(self.accent);
                    }
                    let size = if rank {
                        17.
                    } else if self.compact() {
                        12.
                    } else {
                        14.
                    };
                    field.text(p, &text, size, ink, true)?;
                    x += w;
                }
            }
        }
        Ok(())
    }

    pub(super) fn battle(&self, p: &mut Painter, area: Area) -> Result<()> {
        let list = drivers(self.s(), false, "all", 0);
        let own = *list.iter().find(|d| d.player()).unwrap();
        let other = opponent(
            &list,
            self.option("target").as_str().unwrap_or("ahead"),
            self.n("targetValue"),
        )
        .unwrap_or(Driver {
            row: &Value::Null,
            local: None,
        });
        let mut title = self.driver_text(other, "name").0;
        if self.enabled("showNumber")
            && let Some(n) = other.number("number")
        {
            title = format!("#{n:.0}  {title}");
        }
        let strip = area.w > area.h * 4.;
        let (rivals, times) = if strip {
            (area.columns(0., 0.33), area.columns(0.33, 0.67))
        } else {
            (area.rows(0., 0.31), area.rows(0.31, 0.69))
        };
        let banner = rivals.inset(1.5);
        self.plate(p, banner);
        let (name, gap) = if strip {
            (banner.rows(0., 0.55), banner.rows(0.55, 0.45))
        } else {
            (banner.columns(0., 0.68), banner.columns(0.68, 0.32))
        };
        if self.enabled("showGap") {
            gap.text(
                p,
                &self.gap(other.number("relativeMs")),
                18.,
                self.accent,
                true,
            )?;
        }
        (if self.enabled("showGap") {
            name
        } else {
            banner
        })
        .text(p, &title, 18., self.ink, true)?;
        let head = if self.labels() { 0.23 } else { 0. };
        let columns = if self.enabled("showBest") { 2 } else { 1 };
        let first = if self.labels() { 0.19 } else { 0. };
        if self.labels() {
            for (name, start, width) in [
                ("Вы", 0.19, 0.25),
                ("Соперник", 0.44, 0.27),
                ("Разница", 0.71, 0.29),
            ] {
                times.rows(0., head).columns(start, width).text(
                    p,
                    self.tr(name),
                    11.,
                    self.muted,
                    false,
                )?;
            }
        }
        for (i, key) in ["lastLapMs", "bestLapMs"]
            .into_iter()
            .take(columns)
            .enumerate()
        {
            let row = times.rows(head, 1. - head).cell(i, 1, columns).inset(1.);
            let a = own.number(key);
            let b = other.number(key);
            let diff = difference(a, b);
            if self.labels() {
                row.columns(0., first).text(
                    p,
                    self.tr(if i == 0 {
                        "Последний"
                    } else {
                        "Лучший"
                    }),
                    11.,
                    self.muted,
                    false,
                )?;
            }
            let content = row.columns(first, 1. - first);
            let cells = [
                (lap_time(a), self.ink),
                (lap_time(b), self.ink),
                (self.gap(diff), delta_color(diff, self.ink)),
            ];
            for (j, (value, c)) in cells.iter().enumerate() {
                content
                    .cell(j, 3, 1)
                    .text(p, value, if i == 0 { 19. } else { 16. }, *c, true)?;
            }
        }
        Ok(())
    }
}
