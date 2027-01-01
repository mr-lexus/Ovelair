mod analysis;
mod cockpit;
mod instruments;
mod plots;
mod race;
use super::{CATALOG, Dashboard, Data, Scene, Widget, addons, graphics::*};
use serde_json::Value;
use crate::DrawResult as Result;

fn opt<'a>(key: &str, options: &'a Value, name: &str) -> &'a Value {
    options
        .get(name)
        .or_else(|| {
            CATALOG.get(key)?["settings"]
                .as_array()?
                .iter()
                .find(|s| s["key"] == name)?
                .get("default")
        })
        .unwrap_or(&Value::Null)
}
fn title_on(key: &str, opts: &Value) -> bool {
    opts["showTitle"]
        .as_bool()
        .unwrap_or(key != "radar" && opts["labels"] != false)
}
fn header(key: &str, opts: &Value) -> f32 {
    if title_on(key, opts) { 16. } else { 0. }
}
fn natural(key: &str, opts: &Value) -> (f32, f32) {
    let (w, h) = match key {
        key if analysis::supports(key) => (296., 124.),
        key if race::supports(key) => race::size(key, opts),
        "tach-dial" | "speed-dial" => (176., 158.),
        "control-pad" => (196., 164.),
        "understeer" => {
            let span = opt(key, opts, "span").as_f64().unwrap_or(960.).clamp(160., 1920.);
            return (span as f32, 240.);
        }
        "steering-force" => (202., if opts["showScale"] == false { 42. } else { 62. }),
        "shift-lights" => (264., 40.),
        "lap-forecast" => (184., 52.),
        "intervals" => (190., 74.),
        "gear" => (84., 42.),
        "speed" | "fuel" => (118., 42.),
        "rpm" if opts["showAssists"] == true => (232., 66.),
        "rpm" => (174., 54.),
        "inputs" => (210., if opts["labels"] == false { 84. } else { 99. }),
        "pedals" if opts["direction"] == "horizontal" => {
            (170., if opts["clutch"] == true { 66. } else { 49. })
        }
        "pedals" => (
            if opts["clutch"] == true { 158. } else { 116. },
            if opts["labels"] == false { 78. } else { 90. },
        ),
        "pressure" | "tyre-temp" | "brake-temp" | "suspension" | "wheel-slip" | "brake-life" => {
            (149., 88.)
        }
        "damage" => (157., 78.),
        "radar" => (156., 150.),
        "map" => (234., 136.),
        "lap-times" | "conditions" => (194., 74.),
        "position" => (
            if opt(key, opts, "showGaps") == true {
                186.
            } else {
                84.
            },
            48.,
        ),
        "tyre-sets" => (158., 54.),
        "electronics" => (172., 51.),
        "flags" => (174., 38.),
        "fuel-plan" | "fuel-estimate" | "sector" => (174., 65.),
        "delta" | "steering" | "progress" => (145., 57.),
        _ => (151., 43.),
    };
    (w, h + header(key, opts))
}
fn cell_size(key: &str, options: &Value, available: f32) -> (f32, f32) {
    if key == "understeer" {
        return (available, 84.);
    }
    if key == "rpm" && options["showAssists"] == true && available < 210. {
        return (available.max(140.), 92. + header(key, options));
    }
    if key == "position" && available <= 145. && opt(key, options, "showGaps") == true {
        return (available, 82. + header(key, options));
    }
    if key == "electronics" && available <= 145. {
        return (available, 84. + header(key, options));
    }
    natural(key, options)
}
fn panel_grid(w: &Widget, d: &Dashboard) -> (f32, Vec<f32>) {
    let col = if w.key == "dash-compact" { 78. } else { 118. };
    let mut heights = vec![
        40.;
        d.cells
            .iter()
            .map(|c| c.row.saturating_add(c.height).saturating_sub(1))
            .max()
            .unwrap_or(1)
            .clamp(1, 6) as usize
    ];
    for c in &d.cells {
        let (width, height) = cell_size(&c.key, &c.options, col * c.width as f32 - 4.);
        let fit = ((col * c.width as f32 - 4.) / width).min(1.);
        for row in heights
            .iter_mut()
            .skip(c.row.saturating_sub(1) as usize)
            .take(c.height as usize)
        {
            *row = f32::max(*row, height * fit / c.height.max(1) as f32 + 4.);
        }
    }
    (col, heights)
}
pub(super) fn size(_scene: &Scene, w: &Widget) -> (f32, f32) {
    if super::is_cockpit(&w.key) {
        return cockpit::SIZE;
    }
    if let Some(d) = &w.dashboard {
        let (col, rows) = panel_grid(w, d);
        return (
            col * d.columns as f32 + 12.,
            rows.iter().sum::<f32>() + 12. + header(&w.key, &w.options),
        );
    }
    natural(&w.key, &w.options)
}
const TRACK: Color = 0x343e4c;
const TILE: Color = 0x212933;
const CELL: Color = 0x151b23;

fn caption<'a>(scene: &Scene, w: &'a Widget, ac: bool) -> &'a str {
    scene.tr(match w.key.as_str() {
        "tach-dial" => "Тахометр",
        "speed-dial" => "Спидометр",
        "control-pad" => "Тренажёр",
        "intervals" => "Интервалы",
        "lap-comparison" => "Разница с лучшим",
        "pedals" => "Педали",
        "steering" => "Руль",
        "pressure" => "Давление",
        "tyre-temp" => "Шины",
        "brake-temp" => "Тормоза",
        "wheel-slip" => "Скольжение",
        "coolant" if ac => "Воздух",
        "coolant" => "Охлаждение",
        "brake-life" if ac && w.options["part"] == "discs" => "Пик за круг",
        "brake-life" if ac => "Пик за сессию",
        "tyre-sets" if ac => "Шины",
        "brake-life" if w.options["part"] == "discs" => "Диски",
        "brake-life" => "Колодки",
        "electronics" => "Электроника",
        "lap" => "Круг",
        "position" => "Позиция",
        "session" => "Сессия",
        "mandatory-pits" => "Пит-стопы",
        "pit-limiter" => "Лимитер",
        "radar" => "Радар",
        "fuel" => "Топливо",
        "fuel-estimate" => "Запас хода",
        "conditions" => "Трасса и погода",
        "dash-custom" => "Своя панель",
        _ => return scene.title(&w.key),
    })
}
struct Content<'a> {
    scene: &'a Scene,
    key: &'a str,
    opts: &'a Value,
    data: &'a Data,
    style: &'a str,
    in_panel: bool,
    accent: u32,
    body_h: f32,
    ink: u32,
    muted: u32,
    w: f32,
    y: f32,
}
impl Content<'_> {
    fn s(&self) -> &Value {
        &self.data.sample
    }
    fn is_ac(&self) -> bool {
        self.s()["ac"].is_object()
    }
    fn compound(&self) -> &str {
        self.s()["ac"]["compound"].as_str().filter(|s| !s.is_empty()).unwrap_or("—")
    }
    fn num(&self, k: &str) -> Option<f64> {
        self.s().get(k).or_else(|| self.s()["ac"].get(k))?.as_f64()
    }

    fn wheel_value(&self, key: &str, i: usize) -> Option<f64> {
        let value = match key {
            "pressure" => (self.s()["pressurePsi"][i].as_f64()? * 10.).round() / 10.,
            "brake-temp" => self.s()["brakeTempC"][i].as_f64()?.round(),
            "tyre-temp" => self.s()["tyreTempC"][i].as_f64()?.round(),
            _ => return None,
        };
        Some(value)
    }

    fn wheel_color(&self, key: &str, i: usize) -> Option<Color> {
        let [low, high] = super::wheel_limits(key, i, self.opts, self.key == "brake-temp")?;
        if low == 0. && high == 0. {
            return None;
        }
        // Compare at the precision of the native units, independent of display conversion.
        let value = self.wheel_value(key, i)?;
        Some(if low > 0. && value < low {
            BLUE
        } else if high > 0. && value > high {
            HOT
        } else {
            GOOD
        })
    }
    fn option(&self, k: &str) -> &Value {
        opt(self.key, self.opts, k)
    }
    fn n(&self, k: &str) -> f64 {
        self.option(k).as_f64().unwrap_or_default()
    }
    fn inner(&self, p: &mut Painter, default: Color, draw: impl FnOnce(&Painter, Color)) {
        if self.opts["showInner"] == false {
            return;
        }
        let alpha = self.opts["innerOpacity"]
            .as_f64()
            .unwrap_or(if self.key == "radar" { 0.25 } else { 1. });
        if alpha > 0. {
            let outer = p.opacity;
            p.opacity *= alpha as f32;
            draw(p, color(&self.opts["innerColor"], default));
            p.opacity = outer;
        }
    }
    fn tr<'a>(&self, s: &'a str) -> &'a str {
        self.scene.tr(s)
    }
    fn fmt(&self, v: Option<f64>, dec: usize) -> String {
        v.filter(|x| x.is_finite())
            .map(|x| {
                let s = format!("{x:.dec$}");
                if self.scene.locale == "en" {
                    s
                } else {
                    s.replace('.', ",")
                }
            })
            .unwrap_or_else(|| "—".into())
    }
    fn number(&self, k: &str, dec: usize) -> String {
        self.fmt(self.num(k), dec)
    }
    fn electronics_value(&self, key: &str, inline_unit: bool) -> String {
        let value = self.num(key);
        let percent = key.ends_with("Pct") && value.is_some();
        let decimals = usize::from(percent && value.is_some_and(|v| (v - v.round()).abs() >= 0.05));
        let mut text = self.fmt(value, decimals);
        if percent && inline_unit {
            text.push('%');
        }
        text
    }
    fn interval(&self, k: &str, signed: bool) -> String {
        self.seconds(k, signed)
            .map(|value| format!("{value} {}", self.tr("с")))
            .unwrap_or_else(|| "—".into())
    }
    fn session_clock(&self) -> String {
        let Some(ms) = self.num("sessionMs").filter(|n| *n >= 0.) else {
            return "—".into();
        };
        clock_time((ms / 1000.).ceil() as u64)
    }

    fn flag(&self) -> (&str, Color) {
        let flag = self.s()["flag"].as_str().unwrap_or("—");
        let ink = if ["Красн", "Чёрн", "Штраф"].iter().any(|v| flag.contains(v)) {
            HOT
        } else if flag.contains("Жёлт") || flag.contains("Оранж") {
            WARN
        } else if flag.contains("Син") {
            BLUE
        } else if flag.contains("Зелён") {
            GOOD
        } else {
            self.ink
        };
        (flag, ink)
    }

    fn seconds(&self, k: &str, signed: bool) -> Option<String> {
        self.num(k).map(|v| {
            let sign = if v < 0. { "−" } else if signed && v > 0. { "+" } else { "" };
            format!("{sign}{}", self.fmt(Some(v.abs() / 1000.), 3))
        })
    }
    fn temperature(&self, v: Option<f64>) -> String {
        self.fmt(
            v.map(|n| {
                if self.scene.units["temperature"] == "f" {
                    n * 1.8 + 32.
                } else {
                    n
                }
            }),
            0,
        )
    }
    fn temp_unit(&self) -> &str {
        if self.scene.units["temperature"] == "f" {
            "°F"
        } else {
            "°C"
        }
    }
    fn visible(&self) -> bool {
        if self.key == "grid-check" && !self.scene.editing && self.s()["race"]["analysis"]["demo"]!=true {
            return self.option("armed")==true && self.num("speedKmh").is_some_and(|s|s<2.);
        }
        if self.scene.editing || self.option("hideQuiet") != true || self.s().is_null() {
            return true;
        }
        match self.key {
            "damage" => !self.s()["damage"]
                .as_array()
                .is_some_and(|a| a.iter().all(|v| v.as_f64() == Some(0.))),
            "flags" => self.s()["flag"] != "Нет флага",
            "pit-limiter" => self.s()["inPitLane"] != false || self.s()["pitLimiter"] != false,
            "mandatory-pits" => self.num("mandatoryPits") != Some(0.),
            "radar" => !self.s()["radar"]
                .as_array()
                .is_some_and(|a| a.iter().all(|v| dist(v) > self.n("range"))),
            _ => true,
        }
    }
    fn body_center(&self) -> f32 {
        header(self.key, self.opts) + self.body_h / 2.
    }

    fn reading(&self, p: &mut Painter, value: &str, unit: &str, ink: u32) -> Result<()> {
        let w = self.w;
        let y = self.y;
        let unit = if self.opts["showUnits"] == false
            || (self.key == "rpm" && self.opts["labels"] == false)
        {
            ""
        } else {
            unit
        };
        if self.style == "lcd"
            && matches!(self.key, "gear" | "speed" | "fuel" | "rpm")
            && self.segments(p, value, unit, ink)?
        {
            return Ok(());
        }
        let len = value.chars().count();
        if self.key == "gear" {
            let h = self.body_h;
            return p.text(
                value,
                0.,
                header(self.key, self.opts),
                w,
                h,
                (h * 0.94).min(w * 0.88),
                ink,
                true,
                true,
            );
        }
        if self.key == "speed" && self.body_h >= 74. {
            return self.speed_stack(p, value, unit);
        }
        let size = match self.key {
            "speed" if len >= 4 => 26.,
            "speed" if unit.chars().count() > 4 => 30.,
            "speed" => 35.,
            "lap" if len >= 4 => 20.,
            "fuel" if len >= 5 => 30.,
            "fuel" | "coolant" | "lap" | "mandatory-pits" => 33.,
            "position" if len >= 4 => 22.,
            "position" => 30.,
            "session" if len <= 5 => 32.,
            "session" if w <= 120. => 21.,
            "fuel-estimate" if w <= 130. && len > 4 => 19.,
            "delta" if len >= 10 => 18.,
            "delta" if w < 140. || len == 9 => 23.,
            "sector" | "session" => 25.,
            "fuel-plan" | "fuel-estimate" if len >= 7 => 20.,
            "fuel-plan" | "fuel-estimate" if len > 4 => 24.,
            _ => 27.,
        };
        let single = match self.key {
            "rpm" | "steering" | "progress" | "delta" => self.opts["showScale"] == false,
            "sector" | "fuel-estimate" | "fuel-plan" => self.opts["showDetail"] == false,
            "position" => self.option("showGaps") != true || w > 145.,
            _ => true,
        };
        let stacked = self.key == "fuel-estimate" && w <= 130. && !unit.is_empty();
        let top = if single {
            self.body_center() - if stacked { 29. } else { 20. }
        } else if stacked {
            y - 11.
        } else {
            y - 5.
        };
        let custom_text = p.value_scale != 1. || p.label_scale != 1.;
        let reserve = if stacked {
            0.
        } else if self.key == "position" && self.option("showGaps") == true && w > 145. {
            w - 72.
        } else if self.key == "progress" && self.opts["showDecor"] != false {
            30.
        } else if self.key == "lap" && self.s()["validLap"] == true {
            24.
        } else if unit.is_empty() {
            0.
        } else {
            (unit.chars().count() as f32 * 7. + 5.).clamp(22., w * 0.48)
        };
        // Keep steering steady when the direction disappears at zero input.
        let center = self.key == "rpm" || (reserve == 0. && self.key != "steering");
        let left = if self.key == "rpm" { 9. + reserve } else { 9. };
        let value_w = w - left - 9. - reserve;
        let size = if self.key == "rpm" {
            (value_w / (len as f32 * 0.56)).min(size)
        } else {
            size
        };
        let row_h = if custom_text
            && matches!(
                self.key,
                "rpm"
                    | "sector"
                    | "fuel-plan"
                    | "fuel-estimate"
                    | "progress"
                    | "steering"
                    | "delta"
                    | "position"
            ) {
            34.
        } else {
            40.
        };
        p.text(
            value,
            left,
            top + (40. - row_h) / 2.,
            value_w,
            row_h,
            size,
            ink,
            true,
            center,
        )?;
        if self.key == "lap" && self.s()["validLap"] == true {
            let x = w - 20.;
            let y = top + 20.;
            p.circle(x, y, 10., 0x123a34, true);
            p.line((x - 5., y), (x - 1., y + 4.), 2., GOOD);
            p.line((x - 1.5, y + 4.), (x + 5., y - 4.), 2., GOOD);
        }
        if self.key == "progress" && self.opts["showDecor"] != false {
            for row in 0..3 {
                for col in 0..5 {
                    let color = if (row + col) % 2 == 0 {
                        self.muted
                    } else {
                        TRACK
                    };
                    p.rect(
                        w - 35. + col as f32 * 5.,
                        top + 13. + row as f32 * 5.,
                        5.,
                        5.,
                        color,
                    );
                }
            }
        }
        if stacked {
            p.text(unit, 0., top + 31., w, 14., 10., self.muted, false, true)?;
        } else if !unit.is_empty() {
            let warning = self.key == "lap";
            let unit_w = reserve - 3.;
            p.right(
                unit,
                w - 10. - unit_w,
                top + 5.,
                unit_w,
                30.,
                if self.key == "fuel" {
                    16.
                } else if self.key == "lap" {
                    10.
                } else {
                    12.
                },
                if warning { HOT } else { self.muted },
                false,
            )?;
        }
        Ok(())
    }
    fn speed_stack(&self, p: &mut Painter, value: &str, unit: &str) -> Result<()> {
        let y = self.body_center() - if unit.is_empty() { 25.5 } else { 35. };
        p.text(value, 0., y, self.w, 51., 48., self.ink, true, true)?;
        p.text(unit, 0., y + 49., self.w, 20., 13., self.muted, false, true)
    }
    fn row_y(&self, index: usize) -> f32 {
        let rows = match self.key {
            "tyre-sets" => 1 + usize::from(self.option("showNext") == true),
            "lap-times" => 1 + usize::from(self.option("showLast") == true)
                + usize::from(self.option("showBest") == true),
            _ => 2 + usize::from(self.opts["showDetail"] != false),
        };
        self.body_center() - rows as f32 * 10. + index as f32 * 20.
    }

    fn row(&self, p: &mut Painter, index: usize, name: &str, value: &str, ink: u32) -> Result<()> {
        let y = self.row_y(index);
        let split = self.w * if self.key == "tyre-sets" { 0.5 } else { 0.45 };
        if index == 0 {
            self.inner(p, TILE, |p, c| p.rounded(6., y, self.w - 12., 20., 3., c));
        }
        if self.opts["labels"] == false {
            return p.text(value, 6., y, self.w - 12., 20., 16., ink, true, true);
        }
        p.text(
            self.tr(name),
            11.,
            y,
            split - 11.,
            20.,
            11.,
            self.muted,
            false,
            false,
        )?;
        p.right(
            value,
            split,
            y,
            self.w - split - 11.,
            20.,
            16.,
            ink,
            true,
        )
    }
    fn detail(&self, p: &mut Painter, s: &str) -> Result<()> {
        if self.opts["showDetail"] == false {
            return Ok(());
        }
        let narrow = self.w <= 130.;
        let y = self.y + if narrow { 37. } else { 32. };
        p.rect(10., y, self.w - 20., 1., TRACK);
        p.text(
            s,
            10.,
            y + 2.,
            self.w - 20.,
            20.,
            if narrow { 9. } else { 11. },
            self.muted,
            false,
            narrow,
        )
    }
    fn main(&self, p: &mut Painter) -> Result<()> {
        let s = self.s();
        let key = self.key;
        let ink = self.ink;
        let reading = |p: &mut Painter, v: String, u: &str, c| self.reading(p, &v, self.tr(u), c);
        match key {
            key if analysis::supports(key) => self.analysis_draw(p)?,
            key if race::supports(key) => self.race_draw(p)?,
            "tach-dial" | "speed-dial" => self.dial(p)?,
            "control-pad" => self.control_pad(p)?,
            "steering-force" => self.excess_steering_gauge(p)?,
            "shift-lights" => self.shift_lights(p)?,
            "lap-forecast" => self.forecast(p)?,
            "intervals" => self.intervals(p)?,
            "speed" => {
                let mph = self.scene.units["speed"] == "mph";
                reading(
                    p,
                    self.fmt(
                        self.num("speedKmh")
                            .map(|v| if mph { v / 1.609344 } else { v }),
                        0,
                    ),
                    if mph { "миль/ч" } else { "км/ч" },
                    ink,
                )?;
            }
            "gear" => reading(
                p,
                match s["gear"].as_i64() {
                    Some(-1) => "R".into(),
                    Some(0) => "N".into(),
                    _ => self.number("gear", 0),
                },
                "",
                ink,
            )?,
            "rpm" => {
                let fraction = self
                    .num("rpm")
                    .zip(self.num("maxRpm").filter(|n| *n > 0.))
                    .map_or(0., |(v, m)| (v / m).clamp(0., 1.));
                let shift = fraction * 100. >= self.n("shiftAt");
                let color = if shift { HOT } else { ink };
                let strip_y = if self.option("showAssists") == true {
                    self.rpm_lights(p, color)?
                } else {
                    if self.opts["showReading"] != false {
                        reading(p, self.number("rpm", 0), "об/мин", color)?;
                    }
                    self.y + 32.
                };
                if self.opts["showScale"] == false && self.opts["showReading"] != false {
                    return Ok(());
                }
                p.rev_strip(
                    10.,
                    if self.opts["showReading"] == false && self.option("showAssists") != true {
                        self.body_center() - 4.5
                    } else {
                        strip_y
                    },
                    self.w - 19.,
                    9.,
                    if self.w > 250. { 32 } else { 18 },
                    fraction,
                    if shift { HOT } else { self.accent },
                    TRACK,
                );
            }
            "pedals" => self.pedals(p)?,
            "inputs" => self.trace(p)?,
            "pressure" | "tyre-temp" | "brake-temp" | "wheel-slip" | "suspension"
            | "brake-life" => self.corners(p)?,
            "radar" | "map" => self.spatial(p)?,
            "steering" | "progress" | "delta" => {
                let steer = key == "steering";
                let delta = key == "delta";
                let v = self.num(if steer {
                    "steering"
                } else if delta {
                    "deltaMs"
                } else {
                    "progress"
                });
                let c = if delta && v.is_some_and(|v| v < 0.) {
                    GOOD
                } else if delta && v.is_some_and(|v| v > 0.) {
                    HOT
                } else {
                    ink
                };
                let value = if delta {
                    self.interval("deltaMs", true)
                } else {
                    v.map(|n| self.fmt(Some(n.abs() * 100.), 0) + "%")
                        .unwrap_or_else(|| "—".into())
                };
                reading(
                    p,
                    value,
                    if steer && v.is_some_and(|n| n < 0.) {
                        "влево"
                    } else if steer && v.is_some_and(|n| n > 0.) {
                        "вправо"
                    } else {
                        ""
                    },
                    c,
                )?;
                if self.opts["showScale"] == false {
                    return Ok(());
                }
                let width = self.w - 20.;
                let mid = 10. + width / 2.;
                let y = self.y + 36.;
                p.rounded(10., y, width, 5., 2., TRACK);
                if self.opts["showTicks"] != false {
                    for i in 1..10 {
                        let x = 10. + width * i as f32 / 10.;
                        p.rect(x, y - 4., 1., 2., TRACK);
                    }
                }
                if let Some(v) = v {
                    if delta {
                        let extent = ((v.abs() / 1000. / self.n("range").max(0.01)).min(1.) as f32)
                            * width
                            / 2.;
                        p.rect(if v < 0. { mid - extent } else { mid }, y, extent, 5., c);
                    } else if steer {
                        p.rect(
                            mid + v.clamp(-1., 1.) as f32 * width / 2. - 2.,
                            y - 2.,
                            4.,
                            9.,
                            self.accent,
                        );
                    } else {
                        p.rect(10., y, width * v.clamp(0., 1.) as f32, 5., self.accent);
                    }
                }
                if delta || steer {
                    p.rect(mid - 0.75, y - 3., 1.5, 11., WHITE);
                }
            }
            "coolant" if self.is_ac() => {
                let value = self.temperature(self.num("airTempC"));
                if header(key, self.opts) == 0. {
                    let unit = if self.opts["showUnits"] == false { "" } else { self.temp_unit() };
                    let label = format!("{}  {value}{unit}", self.tr("Воздух"));
                    p.text(&label, 4., self.y, self.w - 8., 35., 17., ink, true, true)?;
                } else {
                    reading(p, value, self.temp_unit(), ink)?;
                }
            }
            "coolant" => reading(
                p,
                self.temperature(self.num("coolantC")),
                self.temp_unit(),
                if self.n("highC") > 0.
                    && self.num("coolantC").is_some_and(|n| n >= self.n("highC"))
                {
                    WARN
                } else {
                    ink
                },
            )?,
            "tyre-sets" if self.is_ac() => {
                let compound = self.compound();
                let size = ((self.w - 14.) / (compound.chars().count() as f32 * 0.6)).min(14.);
                p.text(compound, 7., self.row_y(0), self.w - 14., 20., size, ink, true, true)?;
                if self.option("showNext") == true {
                    self.row(p, 1, "Круг серии", &self.number("stintLap", 0), ink)?;
                }
            }
            "tyre-sets" => {
                self.row(p, 0, "На машине", &self.number("currentTyreSet", 0), ink)?;
                if self.option("showNext") == true {
                    self.row(p, 1, "На пит-стоп", &self.number("strategyTyreSet", 0), ink)?;
                }
            }
            "electronics" => {
                let cols = if self.option("showMap") == true { 4 } else { 3 };
                let per_row = if self.w <= 145. { 2 } else { cols };
                let width = (self.w - 12.) / per_row as f32;
                let fields = if self.is_ac() {
                    [
                        ("tcLimitPct", "TC %"),
                        ("brakeBiasPct", "BB %"),
                        ("absLimitPct", "ABS %"),
                        ("engineBrake", "EB"),
                    ]
                } else {
                    [
                        ("tcLevel", "TC"),
                        ("tcCut", "TC CUT"),
                        ("absLevel", "ABS"),
                        ("engineMap", "MAP"),
                    ]
                };
                let labels = self.opts["labels"] != false;
                for (i, (k, label)) in fields.iter().take(cols).enumerate() {
                    let x = 7.5 + (i % per_row) as f32 * width;
                    let y = self.y + (i / per_row) as f32 * 36.;
                    self.inner(p, TILE, |p, c| p.rounded(x, y, width - 3., 34., 3., c));
                    p.text(
                        if labels { label } else { "" },
                        x,
                        y + 1.,
                        width - 3.,
                        12.,
                        9.,
                        self.muted,
                        false,
                        true,
                    )?;
                    let value = self.electronics_value(k, !labels);
                    let size = ((width - 3.) / (value.chars().count() as f32 * 0.59)).min(20.);
                    p.text(
                        &value,
                        x,
                        y + if labels { 11. } else { 5. },
                        width - 3.,
                        23.,
                        size,
                        ink,
                        true,
                        true,
                    )?;
                }
            }
            "damage" => {
                p.label_scale = p.value_scale;
                for (i, (name, col, row)) in [
                    ("Перед", 1, 0),
                    ("Зад", 1, 2),
                    ("Слева", 0, 1),
                    ("Справа", 2, 1),
                    ("Центр", 1, 1),
                ]
                .iter()
                .enumerate()
                {
                    let width = (self.w - 16.) / 3.;
                    let x = 8. + *col as f32 * width;
                    let y = self.y + 1. + *row as f32 * 21.;
                    let v = s["damage"][i].as_f64();
                    let damaged = v.is_some_and(|n| n > 0.);
                    let mut text = if damaged { HOT } else { ink };
                    self.inner(p, TILE, |p, c| {
                        if damaged && p.opacity >= 0.5 {
                            text = WHITE;
                        }
                        p.rounded(
                            x,
                            y,
                            width - 2.,
                            19.,
                            3.,
                            if damaged { 0xbc3049 } else { c },
                        );
                    });
                    p.text(
                        if v.is_some() { self.tr(name) } else { "—" },
                        x,
                        y,
                        width - 2.,
                        19.,
                        10.,
                        text,
                        false,
                        true,
                    )?;
                }
            }
            "lap-times" => {
                let mut i = 0;
                for (k, label, visible) in [
                    ("currentLapMs", "Текущий", true),
                    ("lastLapMs", "Последний", self.option("showLast") == true),
                    ("bestLapMs", "Лучший", self.option("showBest") == true),
                ] {
                    if visible {
                        self.row(
                            p,
                            i,
                            label,
                            &lap_time(self.num(k)),
                            if k == "bestLapMs" { GOOD } else { ink },
                        )?;
                        i += 1;
                    }
                }
            }
            "sector" => {
                reading(p, lap_time(self.num("sectorMs")), "", ink)?;
                self.detail(
                    p,
                    &format!(
                        "{}  {}",
                        self.tr("Текущий сектор"),
                        self.number("sector", 0)
                    ),
                )?;
            }
            "lap" => reading(
                p,
                self.number("lap", 0),
                if s["validLap"] == false {
                    "Невалидный"
                } else {
                    ""
                },
                ink,
            )?,
            "position" => {
                reading(
                    p,
                    self.num("position")
                        .map_or("—".into(), |v| format!("P{v:.0}")),
                    "",
                    ink,
                )?;
                if self.option("showGaps") == true {
                    let stacked = self.w <= 145.;
                    let x = if stacked { 10. } else { 65. };
                    let value_x = if stacked { 53. } else { self.w - 74. };
                    for (i, (name, k)) in [("Впереди", "gapAheadMs"), ("Позади", "gapBehindMs")]
                        .iter()
                        .enumerate()
                    {
                        let y = self.y + if stacked { 31. } else { 0. } + i as f32 * 17.;
                        p.text(
                            if self.opts["labels"] != false {
                                self.tr(name)
                            } else {
                                ""
                            },
                            x,
                            y,
                            value_x - x - 3.,
                            17.,
                            10.,
                            self.muted,
                            false,
                            false,
                        )?;
                        let gap = self.interval(k, false);
                        p.right(
                            &gap,
                            value_x,
                            y,
                            self.w - value_x - 8.,
                            17.,
                            if gap.chars().count() > 8 { 10. } else { 13. },
                            ink,
                            true,
                        )?;
                    }
                }
            }
            "session" => reading(p, self.session_clock(), "", ink)?,
            "flags" | "pit-limiter" => {
                let (name, c) = if key == "flags" {
                    self.flag()
                } else {
                    match s["pitLimiter"].as_bool() {
                        Some(true) => ("Включён", GOOD),
                        Some(false) => {
                            ("Выключен", if s["inPitLane"] == true { WARN } else { ink })
                        }
                        None => ("—", ink),
                    }
                };
                p.label_scale = p.value_scale;
                let flag = key == "flags";
                let y = self.y + if flag { 0. } else { 2. };
                if self.opts["showInner"] != false {
                    p.opacity = 0.13;
                    p.rounded(7., y, self.w - 14., 25., 4., c);
                    p.opacity = 1.;
                }
                if flag {
                    p.rect(13., y + 6., 1.5, 14., c);
                    p.rect(15., y + 6., 9., 8., c);
                } else {
                    p.circle(18., y + 12.5, 4., c, true);
                }
                p.text(
                    self.tr(name),
                    29.,
                    y,
                    self.w - 39.,
                    25.,
                    if flag && self.w < 200. { 11.5 } else { 14. },
                    c,
                    false,
                    false,
                )?;
            }
            "mandatory-pits" => reading(
                p,
                self.number("mandatoryPits", 0),
                "осталось",
                if self.num("mandatoryPits").is_some_and(|v| v > 0.) {
                    WARN
                } else {
                    ink
                },
            )?,
            "fuel" | "fuel-estimate" | "fuel-plan" => {
                let v = match key {
                    "fuel" => self.num("fuelLiters"),
                    "fuel-estimate" => self.num("fuelLaps"),
                    _ => self
                        .num("fuelPerLap")
                        .zip(self.num("fuelLiters"))
                        .map(|(per, fuel)| {
                            (self.n("laps") * per + self.n("reserve") - fuel).max(0.)
                        }),
                };
                let warning = v.is_some_and(|v| {
                    if key == "fuel-plan" {
                        v > 0.
                    } else {
                        v < self.n("warning")
                    }
                });
                reading(
                    p,
                    self.fmt(v, 1),
                    match key {
                        "fuel" => "л",
                        "fuel-plan" => "л добавить",
                        _ => "круга ≈",
                    },
                    if warning { WARN } else { ink },
                )?;
                let units = self.opts["showUnits"] != false;
                if key == "fuel-estimate" {
                    self.detail(
                        p,
                        &format!(
                            "{}  {} {}",
                            self.tr("Расход"),
                            self.number("fuelPerLap", 2),
                            if units { self.tr("л/круг") } else { "" }
                        ),
                    )?;
                }
                if key == "fuel-plan"
                    && self.opts["showDetail"]
                        .as_bool()
                        .unwrap_or(self.opts["labels"] != false)
                {
                    self.detail(
                        p,
                        &format!(
                            "{} × {} {} {} {}",
                            self.n("laps"),
                            self.number("fuelPerLap", 2),
                            if units { self.tr("л +") } else { "+" },
                            self.n("reserve"),
                            if units { self.tr("л") } else { "" }
                        ),
                    )?;
                }
            }
            "conditions" => {
                if self.w >= 350. && self.w >= self.body_h * 3. {
                    return self.weather_strip(p);
                }
                for (i, (k, name)) in [("airTempC", "Воздух"), ("roadTempC", "Асфальт")]
                    .iter()
                    .enumerate()
                {
                    self.row(
                        p,
                        i,
                        name,
                        &format!(
                            "{} {}",
                            self.temperature(self.num(k)),
                            if self.opts["showUnits"] == false {
                                ""
                            } else {
                                self.temp_unit()
                            }
                        ),
                        ink,
                    )?;
                }
                if self.opts["showDetail"] == false {
                    return Ok(());
                }
                let grip = match s["grip"].as_str() {
                    Some("Оптимальное сцепление") => "Оптимально",
                    Some(value) => value,
                    None => "—",
                };
                let status = if self.is_ac() {
                    let units = self.opts["showUnits"] != false;
                    format!("{}{}  ·  {} {}{}", self.number("gripPct", 1),
                        if units { "%" } else { "" }, self.tr("Ветер"), self.number("windMs", 1),
                        if units { format!(" {}", self.tr("м/с")) } else { String::new() })
                } else {
                    format!("{}  ·  {}", self.tr(grip), self.tr(s["rain"].as_str().unwrap_or("—")))
                };
                p.text(
                    &status,
                    10.,
                    self.row_y(2) + 1.,
                    self.w - 20.,
                    17.,
                    if status.chars().count() > 27 {
                        10.
                    } else {
                        11.
                    },
                    self.muted,
                    false,
                    false,
                )?;
            }
            _ => {}
        }
        Ok(())
    }
}
impl Content<'_> {
    fn weather_strip(&self, p: &mut Painter) -> Result<()> {
        let units = self.opts["showUnits"] != false;
        let labels = self.opts["labels"] != false;
        let details = self.opts["showDetail"] != false;
        let column = (self.w - 12.) / if details { 4. } else { 2. };
        let y = self.body_center();
        let mut field = |i: usize, title: &str, value: &str| -> Result<()> {
            let x = 6. + column * i as f32;
            if i != 0 {
                p.rect(x, y - 22., 1., 44., TRACK);
            }
            if labels {
                p.text(self.tr(title), x + 3., y - 24., column - 6., 16., 12., self.muted, false, true)?;
            }
            p.text(value, x + 4., y - if labels { 7. } else { 16. },
                column - 8., 32., 24., self.ink, true, true)
        };
        for (i, (key, title)) in [("airTempC", "Воздух"), ("roadTempC", "Асфальт")].iter().enumerate() {
            let mut value = self.temperature(self.num(key));
            if units && self.num(key).is_some() {
                value.push_str(self.temp_unit());
            }
            field(i, title, &value)?;
        }
        if details {
            if self.is_ac() {
                let mut grip = self.number("gripPct", 1);
                let mut wind = self.number("windMs", 1);
                if units && self.num("gripPct").is_some() { grip.push('%'); }
                if units && self.num("windMs").is_some() { wind.push(' '); wind.push_str(self.tr("м/с")); }
                field(2, "Сцепление", &grip)?;
                field(3, "Ветер", &wind)?;
            } else {
                let grip = match self.s()["grip"].as_str() {
                    Some("Оптимальное сцепление") => "Оптимально",
                    value => value.unwrap_or("—"),
                };
                field(2, "Сцепление", self.tr(grip))?;
                field(3, "Дождь", self.tr(self.s()["rain"].as_str().unwrap_or("—")))?;
            }
        }
        Ok(())
    }
}

fn clock_time(seconds: u64) -> String {
    let m = seconds / 60 % 60;
    let s = seconds % 60;
    if seconds >= 3600 {
        format!("{}:{m:02}:{s:02}", seconds / 3600)
    } else {
        format!("{m:02}:{s:02}")
    }
}

fn lap_time(ms: Option<f64>) -> String {
    ms.filter(|n| *n >= 0.)
        .map(|n| {
            let t = n as i64;
            format!("{}:{:02}.{:03}", t / 60000, t / 1000 % 60, t % 1000)
        })
        .unwrap_or_else(|| "—".into())
}
fn xy(v: &Value) -> (f32, f32) {
    (
        v["x"].as_f64().unwrap_or_default() as f32,
        v["y"].as_f64().unwrap_or_default() as f32,
    )
}
fn dist(v: &Value) -> f64 {
    let (x, y) = xy(v);
    x.hypot(y) as f64
}

pub(super) fn draw(
    p: &mut Painter,
    scene: &Scene,
    w: &Widget,
    data: &Data,
    width: f32,
    height: f32,
    insets: [f32; 4],
) -> Result<bool> {
    let [left, top, right, bottom] = insets;
    let (ox, oy, scale) = p.origin;
    let (inner_w, inner_h) = (width - left - right, height - top - bottom);
    if super::is_cockpit(&w.key) {
        let (bw, bh) = cockpit::SIZE;
        if width > bw + 0.01 || height > bh + 0.01 {
            p.rounded(0., 0., width, height, 13., 0x090d12);
            p.transform(ox + (left + (inner_w - bw) * 0.5) * scale,
                oy + (top + (inner_h - bh) * 0.5) * scale, scale);
        }
        cockpit::draw(p, scene, w, data)?;
        return Ok(true);
    }
    let style = w.options["panelStyle"].as_str().unwrap_or("theme");
    p.lcd = style == "lcd";
    p.transform(ox + left * scale, oy + top * scale, scale);
    let result = draw_field(p, scene, w, data, inner_w, inner_h, None, insets);
    p.lcd = false;
    result
}
fn assist_border(w: &Widget, data: &Data) -> (Option<Color>, f32) {
    let opts = &w.options;
    let active = if opts["tcBorder"] == true && data.tc_active == Some(true) {
        Some(color(&opts["tcBorderColor"], 0x45f49f))
    } else if opts["absBorder"] == true && data.abs_active == Some(true) {
        Some(color(&opts["absBorderColor"], WARN))
    } else {
        None
    };
    (active, opts["assistBorderWidth"].as_f64().unwrap_or(3.).clamp(1., 8.) as f32)
}

fn draw_field(
    p: &mut Painter,
    scene: &Scene,
    w: &Widget,
    data: &Data,
    width: f32,
    height: f32,
    parent_style: Option<&str>,
    insets: [f32; 4],
) -> Result<bool> {
    let embedded = parent_style.is_some();
    if w.key == "understeer" {
        return Ok(instruments::side_lights(p, scene, data, &w.options, width, height));
    }
    let style = parent_style
        .or_else(|| w.options["panelStyle"].as_str())
        .unwrap_or("theme");
    let gt = style == "gt" || (style == "theme" && scene.theme == "gt90");
    let stealth = style == "stealth";
    let accent = color(
        &w.accent,
        match style {
            "sport" => 0x41e4eb,
            "lcd" => 0xd7f589,
            "stealth" => WHITE,
            "gt" => 0xffb042,
            _ if gt => 0xe9ac5e,
            _ => 0xb4f779,
        },
    );
    let gear = w.key == "gear";
    let panel = w.dashboard.is_some();
    let radius = if matches!(style, "sport" | "lcd") {
        1.
    } else if embedded {
        4.
    } else if gt {
        6.
    } else {
        10.
    };
    let surface = if stealth {
        DARK
    } else if gear {
        accent
    } else if style == "sport" {
        if embedded { 0x101f2a } else { 0x060c14 }
    } else if style == "gt" {
        if embedded { 0x1d1b19 } else { 0x100f0e }
    } else if embedded {
        CELL
    } else if gt {
        DARK
    } else {
        0x0d1521
    };
    let opts = &w.options;
    let radar = w.key == "radar";
    let surface = color(&opts["backgroundColor"], surface);
    let radius = opts["cornerRadius"].as_f64().map_or(radius, |n| n as f32);
    let default_alpha = if stealth && embedded {
        0.38
    } else if embedded || gear {
        1.
    } else {
        0.96
    };
    let alpha = if opts["showBackground"]
        .as_bool()
        .unwrap_or(!radar && (!stealth || embedded))
    {
        opts["backgroundOpacity"].as_f64().unwrap_or(default_alpha) as f32
    } else {
        0.
    };
    let gear_ink = if alpha >= 0.5 {
        contrast(surface)
    } else {
        accent
    };
    p.value_scale = opts["valueScale"].as_f64().unwrap_or(1.) as f32;
    p.label_scale = opts["labelScale"].as_f64().unwrap_or(1.) as f32;
    let h = header(&w.key, &w.options);
    let valign = if w.dashboard.is_none() {
        (height - cell_size(&w.key, &w.options, width).1).max(0.) / 2.
    } else {
        0.
    };
    let ctx = Content {
        scene,
        key: &w.key,
        opts: &w.options,
        data,
        style,
        in_panel: embedded,
        accent,
        body_h: height - h,
        ink: color(&opts["valueColor"], if gear { gear_ink } else { WHITE }),
        muted: color(
            &opts["labelColor"],
            if gear {
                gear_ink
            } else if panel {
                WHITE
            } else {
                MUTED
            },
        ),
        w: width,
        y: h + 6. + valign,
    };
    if !ctx.visible() {
        return Ok(false);
    }
    if !CATALOG.contains_key(&w.key) {
        if addons::draw(p, scene, w, data, width, height)? {
            return Ok(true);
        }
        if !scene.editing {
            return Ok(false);
        }
        p.text(
            &format!("{} {}", w.key, scene.tr("· Недоступен")),
            2.,
            0.,
            width - 4.,
            height,
            12.,
            MUTED,
            false,
            false,
        )?;
        return Ok(true);
    }
    if w.dashboard.as_ref().is_some_and(|d| d.cells.is_empty()) && !scene.editing {
        return Ok(false);
    }
    if alpha > 0. {
        let [left, top, right, bottom] = insets;
        let (ox, oy, scale) = p.origin;
        let (width, height) = (width + left + right, height + top + bottom);
        p.transform(ox - left * scale, oy - top * scale, scale);
        let inset = if stealth && embedded { 1. } else { 0. };
        p.opacity = alpha;
        p.rounded(
            inset,
            inset,
            width - inset * 2.,
            height - inset * 2.,
            radius,
            surface,
        );
        p.opacity = 1.;
        if embedded && style == "sport" && !gear {
            p.rect(0., 0., 2., height, accent);
        }
        if opts["showBorder"]
            .as_bool()
            .unwrap_or(!embedded && !gear && !stealth && !radar)
        {
            p.outline(width, height, radius, color(&opts["borderColor"], TRACK));
        }
        if h == 0. && !embedded && !gear && !stealth && !w.accent.is_null() {
            p.rounded(1., height / 2. - 10., 3., 20., 1.5, accent);
        }
        p.transform(ox, oy, scale);
    }
    if h > 0. {
        let start = if embedded || alpha <= 0. { 9. } else { 24. };
        let mark = if gear { ctx.ink } else { accent };
        if !embedded && alpha > 0. {
            if gt {
                for x in [9., 14.] {
                    p.line((x, 15.), (x + 4., 7.), 3., mark);
                }
            } else {
                p.rounded(10., 6., 5., 10., 2.5, mark);
            }
        }
        let title = caption(scene, w, ctx.is_ac()).to_uppercase();
        p.text(
            &title,
            start,
            2.,
            width
                - start
                - if panel && width >= 240. && alpha > 0. {
                    74.
                } else {
                    5.
                },
            18.,
            if panel { 11. } else { 10. },
            ctx.muted,
            false,
            false,
        )?;
        if panel && width >= 240. && alpha > 0. {
            for i in 0..10 {
                let x = width - 15. - i as f32 * 6.;
                p.line(
                    (x, 15.),
                    (x + 4., 7.),
                    3.,
                    if i < 2 { accent } else { TRACK },
                );
            }
        }
    }
    if let Some(d) = &w.dashboard {
        let (_, mut rows) = panel_grid(w, d);
        let col = (width - 12.) / d.columns.max(1) as f32;
        let stretch = (height - h - 12.) / rows.iter().sum::<f32>();
        rows.iter_mut().for_each(|row| *row *= stretch);
        let (ox, oy, scale) = p.origin;
        if d.cells.is_empty() {
            p.text(
                scene.tr("Добавьте поля в конструкторе"),
                7.,
                h + 6.,
                width - 14.,
                36.,
                12.,
                MUTED,
                false,
                true,
            )?;
        }
        for cell in &d.cells {
            let begin = cell.row.saturating_sub(1) as usize;
            let end = (begin + cell.height as usize).min(rows.len());
            if begin >= end {
                continue;
            }
            let area_w = col * cell.width as f32 - 4.;
            let (cw, ch) = cell_size(&cell.key, &cell.options, area_w);
            let area_h = rows[begin..end].iter().sum::<f32>() - 4.;
            // Use spare row height for readable type in narrow dashboard columns.
            let min_width = match cell.key.as_str() {
                "session" | "fuel-estimate" | "pit-limiter" => 114.,
                "position" if opt(&cell.key, &cell.options, "showGaps") == true => cw.max(114.),
                "electronics" => cw.max(114.),
                "delta" => 124.,
                _ => cw,
            };
            let fit = (area_w / min_width).min(area_h / ch).clamp(0.01, 1.);
            let x = 8. + col * cell.column.saturating_sub(1) as f32;
            let y = h + 8. + rows[..begin].iter().sum::<f32>();
            p.transform(ox + x * scale, oy + y * scale, scale * fit);
            let field = Widget {
                key: cell.key.clone(),
                options: cell.options.clone(),
                accent: cell.options.get("accent").unwrap_or(&w.accent).clone(),
                ..Default::default()
            };
            draw_field(
                p,
                scene,
                &field,
                data,
                area_w / fit,
                area_h / fit,
                Some(style),
                [0.; 4],
            )?;
        }
        // Draw after the cells so the frame works on transparent and edge-to-edge panels too.
        if let (Some(ink), thickness) = assist_border(w, data) {
            // Keep the selected warning colours independent of the LCD palette.
            let lcd = p.lcd;
            p.lcd = false;
            let [left, top, right, bottom] = insets;
            p.opacity = 1.;
            for i in 0..thickness.round() as u32 {
                let t = i as f32;
                p.transform(ox + (t - left) * scale, oy + (t - top) * scale, scale);
                p.outline(width + left + right - 2. * t, height + top + bottom - 2. * t,
                    (radius - t).max(0.), ink);
            }
            p.lcd = lcd;
        }
        p.transform(ox, oy, scale);
    } else {
        ctx.main(p)?;
    }
    Ok(true)
}
