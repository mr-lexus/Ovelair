use super::*;

mod standings;
mod timing;

pub(super) fn supports(key: &str) -> bool {
    matches!(
        key,
        "leaderboard"
            | "relative"
            | "battle"
            | "track-info"
            | "session-info"
            | "weather-pro"
            | "lap-history"
            | "race-strategy"
            | "best-sectors"
            | "race-pace"
            | "consistency"
            | "position-change"
            | "tyre-monitor"
            | "fuel-per-lap"
            | "stint-time"
            | "pit-time"
            | "lap-comparison"
    )
}

fn rows(key: &str, opts: &Value) -> usize {
    opt(key, opts, "rows").as_f64().unwrap_or(5.).clamp(1., 20.) as usize
}

// Natural body size. The editor may override either dimension independently.
pub(super) fn size(key: &str, opts: &Value) -> (f32, f32) {
    let compact = opts["view"] == "compact";
    let strip = opts["view"] == "strip" || opts["scope"] == "strip";
    match key {
        "leaderboard" | "relative" | "lap-history" => {
            let count = rows(key, opts) as f32;
            if strip {
                let lines = (count / 8.).ceil();
                return (
                    (count * 113. + 10.).min(914.),
                    lines * if compact { 57. } else { 82. },
                );
            }
            let count = if opts["scope"] == "all" {
                count.max(12.)
            } else {
                count
            };
            let (w, h) = if compact {
                (308., 18.)
            } else if key == "relative" {
                (358., 24.)
            } else {
                (420., 24.)
            };
            let summary = key == "lap-history" && opt(key, opts, "showConsistency") == true;
            (
                if opts["scope"] == "all" { w * 1.75 } else { w },
                12. + h * count
                    + if opts["labels"] != false { 17. } else { 0. }
                    + if summary { 22. } else { 0. },
            )
        }
        "battle" if strip => (490., 66.),
        "battle" if compact => (272., 85.),
        "battle" => (332., 131.),
        "weather-pro" if strip => (550., 69.),
        "weather-pro" if compact => (232., 98.),
        "weather-pro" => (256., 158.),
        "track-info" | "session-info" | "race-strategy" if strip => (500., 55.),
        "track-info" | "session-info" | "race-strategy" if compact => (234., 82.),
        "race-strategy" => (338., 128.),
        "track-info" | "session-info" => (282., 131.),
        "best-sectors" => (320., 55.),
        "tyre-monitor" => (232., 146.),
        "race-pace" => (222., 53.),
        _ => (168., 48.),
    }
}

#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Area {
    fn stacked(self, count: usize) -> bool {
        self.h > self.w * 0.9 && self.h > count as f32 * 66.
    }

    fn inset(self, d: f32) -> Self {
        let d = d.min(self.w * 0.22).min(self.h * 0.22);
        Self {
            x: self.x + d,
            y: self.y + d,
            w: self.w - d * 2.,
            h: self.h - d * 2.,
        }
    }

    fn columns(self, start: f32, width: f32) -> Self {
        Self {
            x: self.x + start * self.w,
            w: self.w * width,
            ..self
        }
    }

    fn rows(self, start: f32, height: f32) -> Self {
        Self {
            y: self.y + start * self.h,
            h: self.h * height,
            ..self
        }
    }

    fn cell(self, index: usize, columns: usize, rows: usize) -> Self {
        let (x, y) = ((index % columns) as f32, (index / columns) as f32);
        self.columns(x / columns as f32, 1. / columns as f32)
            .rows(y / rows as f32, 1. / rows as f32)
    }

    fn text(self, p: &mut Painter, value: &str, size: f32, ink: Color, bold: bool) -> Result<()> {
        // Use the same physical aspect on both renderers, including tall/narrow cells.
        let units: f32 = value
            .chars()
            .map(|c| match c {
                ' ' | '.' | ',' | ':' | '·' | 'i' | 'l' => 0.30,
                '0'..='9' => 0.57,
                '%' | 'Ж' | 'Ш' | 'Щ' | 'М' | 'M' | 'W' => 0.93,
                _ => 0.67,
            })
            .sum();
        let size = size.min(self.h * 0.85).min((self.w - 2.) / units.max(1.));
        if size <= 0. {
            return Ok(());
        }
        p.text(value, self.x, self.y, self.w, self.h, size, ink, bold, true)
    }
}

struct Metric {
    name: &'static str,
    value: String,
    color: Color,
}

impl Metric {
    fn new(name: &'static str, value: String, color: Color) -> Self {
        Self { name, value, color }
    }
}

fn delta_color(ms: Option<f64>, default: Color) -> Color {
    match ms {
        Some(n) if n < 0. => GOOD,
        Some(n) if n > 0. => HOT,
        _ => default,
    }
}

fn difference(a: Option<f64>, b: Option<f64>) -> Option<f64> {
    Some(a? - b?)
}

fn text_or_dash(value: &Value) -> &str {
    value
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or("—")
}

impl Content<'_> {
    fn race(&self) -> &Value {
        &self.s()["race"]
    }
    fn stat(&self, name: &str) -> Option<f64> {
        self.race()[name].as_f64()
    }
    fn enabled(&self, name: &str) -> bool {
        self.option(name) == true
    }
    fn compact(&self) -> bool {
        self.opts["view"] == "compact"
    }
    fn labels(&self) -> bool {
        self.opts["labels"] != false
    }
    fn unit(&self, mut value: String, unit: &str) -> String {
        if self.opts["showUnits"] != false && value != "—" && !unit.is_empty() {
            if unit != "%" && !unit.starts_with('°') {
                value.push(' ');
            }
            value.push_str(self.tr(unit));
        }
        value
    }
    fn signed(&self, v: Option<f64>, dec: usize) -> String {
        let Some(n) = v else {
            return "—".into();
        };
        let sign = if n > 0. {
            "+"
        } else if n < 0. {
            "−"
        } else {
            ""
        };
        format!("{sign}{}", self.fmt(Some(n.abs()), dec))
    }
    fn gap(&self, ms: Option<f64>) -> String {
        self.unit(
            self.signed(ms.map(|v| v / 1000.), if self.compact() { 2 } else { 3 }),
            "с",
        )
    }
    fn plate(&self, p: &mut Painter, area: Area) {
        self.inner(p, TILE, |p, c| {
            p.rounded(area.x, area.y, area.w, area.h, 3_f32.min(area.h * 0.25), c)
        });
    }

    fn metric(&self, p: &mut Painter, area: Area, item: &Metric, primary: bool) -> Result<()> {
        let area = area.inset(1.5);
        self.plate(p, area);
        let area = area.inset(2.);
        let label = if self.labels() && !item.name.is_empty() {
            let cap = if self.compact() { 10. } else { 13. };
            let h = (area.h * 0.35).min(cap);
            area.rows(0., h / area.h)
                .text(p, self.tr(item.name), h * 0.82, self.muted, false)?;
            h
        } else {
            0.
        };
        let value = Area {
            y: area.y + label,
            h: area.h - label,
            ..area
        };
        let ink = if item.value == "—" {
            self.muted
        } else {
            item.color
        };
        let size = if primary {
            31.
        } else if self.compact() {
            15.
        } else {
            20.
        };
        value.text(p, &item.value, size, ink, true)
    }

    // Balance rows instead of leaving an empty trailing cell or distorting the text.
    fn metrics(&self, p: &mut Painter, area: Area, items: &[Metric]) -> Result<()> {
        if items.is_empty() {
            return Ok(());
        }
        let count = items.len();
        let preferred = if self.compact() { 1.9 } else { 2.2 };
        let columns = if area.w > area.h * 5. && area.w >= count as f32 * 67. {
            count
        } else {
            ((area.w * count as f32 / (area.h * preferred))
                .sqrt()
                .round() as usize)
                .clamp(1, count)
        };
        let rows = count.div_ceil(columns);
        let mut i = 0;
        for row in 0..rows {
            let cols = (count - i).div_ceil(rows - row);
            for j in 0..cols {
                self.metric(p, area.cell(row * cols + j, cols, rows), &items[i], i == 0)?;
                i += 1;
            }
        }
        Ok(())
    }
    fn summary(&self, p: &mut Painter, area: Area, items: &[Metric]) -> Result<()> {
        if items.len() < 3 || area.w > area.h * 4.2 || self.compact() {
            return self.metrics(p, area, items);
        }
        let (lead, rest) = if area.w > area.h * 2.35 {
            (area.columns(0., 0.34), area.columns(0.34, 0.66))
        } else {
            (area.rows(0., 0.39), area.rows(0.39, 0.61))
        };
        self.metric(p, lead, &items[0], true)?;
        self.metrics(p, rest, &items[1..])
    }

    pub(super) fn race_draw(&self, p: &mut Painter) -> Result<()> {
        let area = Area {
            x: 0.,
            y: header(self.key, self.opts),
            w: self.w,
            h: self.body_h,
        }
        .inset(5.);
        if area.w < 1. || area.h < 1. {
            return Ok(());
        }
        match self.key {
            "leaderboard" | "relative" => self.standings(p, area),
            "battle" => self.battle(p, area),
            "lap-history" => self.lap_history(p, area),
            "track-info" => self.track_info(p, area),
            "session-info" => self.session_info(p, area),
            "weather-pro" => self.weather(p, area),
            "race-strategy" => self.strategy(p, area),
            "tyre-monitor" => self.tyre_monitor(p, area),
            _ => self.timing(p, area),
        }
    }

    fn distance(&self, m: Option<f64>, signed: bool) -> String {
        let imperial = self.scene.units["speed"] == "mph";
        let (factor, unit) = match (imperial, signed) {
            (false, true) => (1., "м"),
            (true, true) => (0.3048, "фут"),
            (false, false) => (1000., "км"),
            (true, false) => (1609.344, "мили"),
        };
        let v = m.map(|v| v / factor);
        self.unit(
            if signed {
                self.signed(v, 0)
            } else {
                self.fmt(v, 3)
            },
            unit,
        )
    }
    fn track_info(&self, p: &mut Painter, area: Area) -> Result<()> {
        let length = self.stat("trackLengthM").filter(|v| *v > 0.);
        let progress = self.num("progress").filter(|v| (0.0..=1.0).contains(v));
        let mut items = vec![Metric::new(
            "Трасса",
            text_or_dash(&self.race()["trackName"]).to_string(),
            self.accent,
        )];
        if self.enabled("showLength") {
            items.push(Metric::new("Длина", self.distance(length, false), self.ink));
        }
        if self.enabled("showSector") {
            items.push(Metric::new("Сектор", self.number("sector", 0), self.ink));
        }
        if self.enabled("showDistance") {
            items.push(Metric::new(
                "До линии",
                self.distance(progress.zip(length).map(|(r, l)| (1. - r) * l), false),
                self.ink,
            ));
        }
        if self.enabled("showProgress") {
            items.push(Metric::new(
                "Круг",
                self.unit(self.fmt(progress.map(|r| r * 100.), 1), "%"),
                self.ink,
            ));
            let h = (area.h * 0.08).min(5.);
            let y = area.y + area.h - h;
            p.rect(area.x, y, area.w, h, TRACK);
            if let Some(done) = progress {
                p.rect(area.x, y, area.w * done as f32, h, self.accent);
            }
            return self.summary(
                p,
                Area {
                    h: area.h - h - 1.,
                    ..area
                },
                &items,
            );
        }
        self.summary(p, area, &items)
    }
    fn session_info(&self, p: &mut Painter, area: Area) -> Result<()> {
        let session = match self.race()["sessionType"].as_str() {
            Some("practice") => "Тренировка",
            Some("qualifying") => "Квалификация",
            Some("race") => "Гонка",
            Some("hotlap") => "Hotlap",
            Some("hotlapSuperpole") => "Superpole",
            Some("timeAttack") => "Time Attack",
            Some("hotstint") => "Hotstint",
            Some("drift") => "Дрифт",
            Some("drag") => "Дрэг",
            _ => "—",
        };
        let mut items = vec![Metric::new("Осталось", self.session_clock(), self.accent)];
        if self.enabled("showSession") {
            items.push(Metric::new("Заезд", self.tr(session).into(), self.ink));
        }
        if self.enabled("showPosition") {
            let pos = self
                .num("position")
                .map(|v| format!("P{v:.0}"))
                .unwrap_or_else(|| "—".into());
            items.push(Metric::new("Позиция", pos, self.ink));
        }
        if self.enabled("showLaps") {
            let mut lap = self.number("lap", 0);
            if let Some(total) = self.stat("totalLaps") {
                lap.push_str(&format!(" / {total:.0}"));
            }
            items.push(Metric::new("Круг", lap, self.ink));
            let left = self
                .stat("remainingLaps")
                .map(|v| self.fmt(Some(v), 0))
                .or_else(|| {
                    self.stat("estimatedLaps")
                        .map(|v| format!("≈{}", self.fmt(Some(v), 1)))
                })
                .unwrap_or_else(|| "—".into());
            items.push(Metric::new("До финиша", self.unit(left, "кр."), self.ink));
        }
        if self.enabled("showBest") {
            items.push(Metric::new(
                "Рекорд сессии",
                lap_time(self.stat("sessionBestMs")),
                GOOD,
            ));
        }
        self.summary(p, area, &items)
    }
    fn weather(&self, p: &mut Painter, area: Area) -> Result<()> {
        let air = self.enabled("showAir");
        let mut items = vec![Metric::new(
            "Асфальт",
            self.unit(self.temperature(self.num("roadTempC")), self.temp_unit()),
            self.accent,
        )];
        if air {
            items.push(Metric::new(
                "Воздух",
                self.unit(self.temperature(self.num("airTempC")), self.temp_unit()),
                BLUE,
            ));
        }
        if self.enabled("showGrip") {
            let grip = if self.is_ac() {
                self.unit(self.number("gripPct", 1), "%")
            } else {
                let v = text_or_dash(&self.s()["grip"]);
                self.tr(if v == "Оптимальное сцепление" {
                    "Оптимально"
                } else {
                    v
                })
                .into()
            };
            items.push(Metric::new("Сцепление трассы", grip, self.ink));
        }
        if self.enabled("showWeather") {
            items.push(if self.is_ac() {
                Metric::new(
                    "Ветер",
                    self.unit(self.number("windMs", 1), "м/с"),
                    self.ink,
                )
            } else {
                Metric::new(
                    "Осадки",
                    self.tr(text_or_dash(&self.s()["rain"])).into(),
                    self.ink,
                )
            });
        }
        if !self.enabled("showTrend") {
            return self.metrics(p, area, &items);
        }
        let (readings, chart) = if area.w > area.h * 3.6 {
            (area.columns(0., 0.66), area.columns(0.66, 0.34))
        } else {
            (area.rows(0., 0.64), area.rows(0.64, 0.36))
        };
        self.metrics(p, readings, &items)?;
        let chart = chart.inset(1.5);
        self.plate(p, chart);
        let mut plot = chart.inset(4.);
        let minutes = self.n("minutes").clamp(1., 10.);
        if self.labels() && plot.h > 25. {
            let text = self.unit(format!("−{minutes:.0}"), "мин");
            plot.rows(0.65, 0.35)
                .columns(0., 0.31)
                .text(p, &text, 10., self.muted, false)?;
            plot.rows(0.65, 0.35).columns(0.69, 0.31).text(
                p,
                self.tr("Сейчас"),
                10.,
                self.muted,
                false,
            )?;
            plot = plot.rows(0., 0.65);
        }
        let samples = self.race()["weather"].as_array().into_iter().flatten();
        let point = |v: &Value, k: &str| {
            let age = v["ageSec"].as_f64()?;
            if age < 0. || age > minutes * 60. {
                return None;
            }
            Some((1. - age / (minutes * 60.), v[k].as_f64()?))
        };
        let series = [("roadTempC", self.accent), ("airTempC", BLUE)];
        let series = &series[..if air { 2 } else { 1 }];
        let mut min = f64::INFINITY;
        let mut max = f64::NEG_INFINITY;
        for v in samples.clone() {
            for &(k, _) in series {
                if let Some((_, t)) = point(v, k) {
                    min = min.min(t);
                    max = max.max(t);
                }
            }
        }
        let mut drawn = false;
        for &(key, color) in series {
            let mut last = None;
            for v in samples.clone() {
                let Some((f, t)) = point(v, key) else {
                    last = None;
                    continue;
                };
                let x = plot.x + plot.w * f as f32;
                let y = plot.y + plot.h * ((max - t + 0.2) / (max - min + 0.4)) as f32;
                if let Some(prev) = last {
                    p.line(prev, (x, y), 1.8, color);
                    drawn = true;
                }
                last = Some((x, y));
            }
        }
        if !drawn {
            plot.text(p, "—", 15., self.muted, false)?;
        }
        Ok(())
    }

    fn tyre_monitor(&self, p: &mut Painter, area: Area) -> Result<()> {
        let kpa = self.scene.units["pressure"] == "kpa";
        let columns = if area.w > area.h * 4. {
            4
        } else if area.h > area.w * 1.6 {
            1
        } else {
            2
        };
        for (i, key) in ["ЛП", "ПП", "ЛЗ", "ПЗ"].iter().enumerate() {
            let tile = area.cell(i, columns, 4 / columns).inset(1.5);
            self.plate(p, tile);
            let low = self.wheel_color("pressure", i);
            let temp = self.wheel_color("tyre-temp", i);
            let ink = |color: Option<Color>| color.filter(|&c| c != GOOD).unwrap_or(self.ink);
            let psi = self.wheel_value("pressure", i);
            let pressure = if kpa {
                self.unit(self.fmt(psi.map(|v| v * 6.894757), 0), "кПа")
            } else {
                self.unit(self.fmt(psi, 1), "psi")
            };
            let heat = self.unit(
                self.temperature(self.wheel_value("tyre-temp", i)),
                self.temp_unit(),
            );
            let mut body = tile.inset(2.);
            if self.labels() {
                body.columns(0., 0.22)
                    .text(p, self.tr(key), 11., self.muted, false)?;
                body = body.columns(0.22, 0.78);
            }
            if body.w > body.h * 3.8 {
                body.columns(0., 0.55)
                    .text(p, &pressure, 20., ink(low), true)?;
                body.columns(0.55, 0.45)
                    .text(p, &heat, 20., ink(temp), true)?;
            } else {
                body.rows(0., 0.54)
                    .text(p, &pressure, 21., ink(low), true)?;
                body.rows(0.54, 0.46).text(p, &heat, 18., ink(temp), true)?;
            }
        }
        Ok(())
    }
}
