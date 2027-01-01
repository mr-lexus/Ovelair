mod race;
use super::*;
use crate::COCKPIT_PAGES;

const OVERVIEW: usize = 4;

pub(super) const SIZE: (f32, f32) = (516., 240.);
const RED: Color = 0xff435b;
const GREEN: Color = 0x45f49f;
const DIM: Color = 0x9eafbf;
const RAIL: Color = 0x293443;
const BASE: Color = 0x090d12;

fn centered_gear(p: &mut Painter, gear: &str, size: f32, ink: Color) -> Result<()> {
    // Align the visible Bahnschrift digits with the panel center on every page.
    let x = (SIZE.0 - size) / 2.;
    let y = (SIZE.1 - size) / 2. + size * 0.026;
    p.text(gear, x, y, size, size, size, ink, true, true)
}

fn background(p: &mut Painter, border: Option<Color>, thickness: f32) {
    let (width, height) = SIZE;
    let radius = 13.;
    if let Some(active) = border {
        p.rounded(0., 0., width, height, radius, active);
    } else {
        p.rounded(0., 0., width, height, radius, BASE);
        p.outline(width, height, radius, 0x515e6a);
        return;
    }
    // Keep the glow inside the 10 px margin around the instruments.
    let glow = (10. - thickness).min(5.);
    for (fraction, alpha) in [(0., 0.6), (0.2, 0.5), (0.5, 0.55), (1., 1.)] {
        let inset = thickness + fraction * glow;
        p.opacity = alpha;
        p.rounded(inset, inset, width - 2. * inset, height - 2. * inset, radius - inset, BASE);
    }
}

pub(super) fn draw(p: &mut Painter, scene: &Scene, w: &Widget, data: &Data) -> Result<()> {
    let accent = color(&w.accent, color(&CATALOG[&w.key]["cockpit"], WHITE));
    let ctx = Content {
        scene,
        data,
        accent,
        key: &w.key,
        opts: &w.options,
        style: "cockpit",
        in_panel: true,
        w: SIZE.0,
        body_h: SIZE.1,
        y: 0.,
        ink: WHITE,
        muted: DIM,
    };
    let start = w.options["page"].as_u64().unwrap_or(OVERVIEW as u64);
    let count = COCKPIT_PAGES.len();
    let offset = scene.page_offsets.get(&w.id).copied().unwrap_or(scene.page_offset);
    let page = (start as usize % count + offset as usize) % count;
    let rpm = ctx
        .num("rpm")
        .zip(ctx.num("maxRpm").filter(|max| *max > 0.))
        .map_or(0., |(rpm, max)| (rpm / max).clamp(0., 1.));
    let shift_at = w.options["shiftAt"].as_f64().unwrap_or(96.);
    let shift = rpm * 100. >= shift_at;
    let gear = match ctx.s()["gear"].as_i64() {
        Some(-1) => "R".into(),
        Some(0) => "N".into(),
        _ => ctx.number("gear", 0),
    };
    let mph = scene.units["speed"] == "mph";
    let speed = ctx.fmt(ctx.num("speedKmh").map(|v| if mph { v / 1.609344 } else { v }), 0);
    let unit = ctx.tr(if mph { "миль/ч" } else { "км/ч" }).to_uppercase();
    // Centre the two fonts as a single line, including short speeds and translated units.
    let inline_speed = |p: &mut Painter, y: f32, size: f32, label: f32, bold: bool| -> Result<()> {
        let digits = p.text_width(&speed, size, true)?;
        let suffix = p.text_width(&unit, label, bold)?;
        let left = (SIZE.0 - digits - 5. - suffix) / 2.;
        p.text(&speed, left, y - size / 2., digits + 1., size, size, WHITE, true, false)?;
        p.text(&unit, left + digits + 5., y - 10., suffix + 1., 20., label, DIM, bold, false)
    };
    let highlight = if shift { RED } else { accent };
    let tc = w.options["tcBorder"] == true;
    let abs = w.options["absBorder"] == true;
    let thickness = w.options["assistBorderWidth"].as_f64().unwrap_or(3.).clamp(1., 8.) as f32;
    // Reserve room before the intervention so the indicators don't jump on activation.
    let wide_border = (tc || abs) && thickness > 4.;
    // Match the combined indicator's priority if a telemetry frame sets both flags.
    let border = if tc && data.tc_active == Some(true) {
        Some(color(&w.options["tcBorderColor"], GREEN))
    } else if abs && data.abs_active == Some(true) {
        Some(color(&w.options["absBorderColor"], WARN))
    } else {
        None
    };
    background(p, border, thickness);

    let grid = |left, right, top: f32, width, row: f32| {
        [
            (left, top, width),
            (right, top, width),
            (left, top + row, width),
            (right, top + row, width),
        ]
    };
    let fields = match w.key.as_str() {
        "dash-duel" | "dash-stint" | "dash-thermal" => {
            ctx.race_sidebar(p)?;
            ctx.race_center(p, &gear, &speed, &unit, rpm, highlight)?;
            ctx.race_page(p, page)?;
            return ctx.status(p, page, wide_border);
        }
        "dash-strada" => {
            ctx.strada_dial(p, shift_at / 100.)?;
            p.circle(258., 120., 34., highlight, true);
            centered_gear(p, &gear, 68., contrast(highlight))?;
            p.text(&speed, 214., 155., 88., 33., 34., WHITE, true, true)?;
            p.text(&unit, 229., 183., 58., 16., 11., DIM, false, true)?;

            p.rounded(12., 12., 492., 26., 5., 0x211e19);
            p.text(&format!("{} RPM", ctx.number("rpm", 0)), 190., 13., 136., 24., 21., highlight, true, true)?;
            for i in 0..10 {
                let x = 48. + i as f32 * 30. + if i >= 5 { 150. } else { 0. };
                let lit = rpm * 100. >= shift_at * (0.55 + i as f64 * 0.05);
                let c = match i {
                    _ if shift => RED,
                    0..=4 => GREEN,
                    5..=7 => accent,
                    _ => RED,
                };
                p.circle(x, 25., 7., if lit { c } else { RAIL }, true);
                if lit {
                    p.circle(x, 25., 3., WHITE, true);
                }
            }
            grid(12., 350., 46., 154., 78.)
        }
        "dash-pulse" => {
            pulse_bar(p, rpm, accent, shift);
            p.right(&ctx.number("rpm", 0), 371., 10., 88., 40., 33., highlight, true)?;
            p.text("RPM", 465., 16., 40., 32., 13., DIM, true, false)?;
            p.rounded(183., 66., 150., 108., 5., highlight);
            centered_gear(p, &gear, 105., contrast(highlight))?;
            inline_speed(p, 191., 34., 12., false)?;
            grid(12., 342., 57., 162., 74.)
        }
        "dash-prism" => {
            prism_lights(p, rpm, accent, shift);
            p.text(&ctx.number("rpm", 0), 199., 14., 118., 35., 34., highlight, true, true)?;
            p.text("RPM", 218., 47., 80., 17., 12., DIM, true, true)?;
            centered_gear(p, &gear, 104., WHITE)?;
            let (size, label) = if unit.chars().count() > 4 { (28., 10.) } else { (31., 11.) };
            inline_speed(p, 186., size, label, false)?;
            grid(12., 360., 18., 144., 82.)
        }
        "dash-orbit" => {
            // The ticks span 270 degrees. Leave the bottom sector open for speed.
            let at = |t: f32, radius: f32| {
                let a = (135. + 270. * t).to_radians();
                (258. + radius * a.cos(), 107. + radius * a.sin())
            };
            p.circle(258., 107., 97., 0x101c28, true);
            p.circle(258., 107., 97., RAIL, false);
            p.circle(258., 107., 76., BASE, true);
            for i in 0..=72 {
                let t = i as f32 / 72.;
                let c = if t > 0.90 {
                    RED
                } else if rpm > 0. && t <= rpm as f32 {
                    accent
                } else {
                    RAIL
                };
                if c != RAIL {
                    p.opacity = 0.12;
                    p.line(at(t, 78.), at(t, 96.), 6., c);
                    p.opacity = 1.;
                }
                p.line(at(t, if i % 6 == 0 { 77. } else { 83. }), at(t, 93.), 3.5, c);
            }
            if rpm > 0. {
                p.line(at(rpm as f32, 69.), at(rpm as f32, 96.), 3., WHITE);
            }
            p.text(
                &format!("{} RPM", ctx.number("rpm", 0)),
                193.,
                49.,
                130.,
                22.,
                16.,
                highlight,
                true,
                true,
            )?;
            centered_gear(p, &gear, 97., WHITE)?;
            p.text(&speed, 206., 156., 104., 33., 35., accent, true, true)?;
            p.text(&unit, 206., 186., 104., 16., 11., WHITE, false, true)?;
            grid(12., 359., 19., 145., 82.)
        }
        "dash-vector" => {
            p.rounded(181., 47., 154., 154., 6., highlight);
            let ink = contrast(highlight);
            centered_gear(p, &gear, 112., ink)?;
            p.rounded(185., 165., 146., 32., 3., BASE);
            inline_speed(p, 182., 34., 12., true)?;
            for i in 0..6 {
                let c = if i < 3 {
                    GREEN
                } else if i < 5 {
                    RED
                } else {
                    0x62a6ff
                };
                let lit = (rpm - 0.50) * 13. >= (i + 1) as f64;
                for x in [31. + i as f32 * 25., 485. - i as f32 * 25.] {
                    p.circle(x, 26., 8., RAIL, true);
                    if lit {
                        p.opacity = 0.15;
                        p.circle(x, 26., 11., c, true);
                        p.opacity = 1.;
                        p.circle(x, 26., 6.7, c, true);
                        p.circle(x - 1., 25., 3., WHITE, true);
                    }
                }
            }
            p.text(
                &ctx.number("rpm", 0),
                203.,
                8.,
                110.,
                24.,
                23.,
                if shift { RED } else { WHITE },
                true,
                true,
            )?;
            p.text("RPM", 203., 30., 110., 14., 10., DIM, false, true)?;
            grid(12., 344., 48., 160., 78.)
        }
        _ => {
            for i in 0..36 {
                let c = match i {
                    0..=21 => accent,
                    22..=28 => WARN,
                    _ => RED,
                };
                let h = 12. + (i / 6) as f32 * 2.;
                p.rev_strip(
                    12. + i as f32 * 11.,
                    34. - h,
                    11. + 0.32 * h,
                    h,
                    1,
                    if rpm * 36. >= (i + 1) as f64 { 1. } else { 0. },
                    c,
                    RAIL,
                );
            }
            p.right(
                &ctx.number("rpm", 0),
                413.,
                8.,
                60.,
                30.,
                if ctx.num("rpm").is_some_and(|v| v >= 10000.) { 20. } else { 24. },
                if shift { RED } else { WHITE },
                true,
            )?;
            p.text("RPM", 478., 13., 32., 24., 11., DIM, false, false)?;
            for (x, key, c) in [(175., "brake", RED), (333., "throttle", GREEN)] {
                let fill = ctx.num(key).unwrap_or(0.).clamp(0., 1.) as f32;
                for i in 0..22 {
                    p.rect(
                        x,
                        195. - i as f32 * 7.,
                        8.,
                        5.,
                        if fill * 22. > i as f32 { c } else { RAIL },
                    );
                }
            }
            p.rounded(190., 46., 136., 154., 4., 0x181f28);
            p.rect(190., 46., 136., 3., highlight);
            centered_gear(p, &gear, 111., highlight)?;
            p.rect(199., 164., 118., 1., RAIL);
            inline_speed(p, 184., 37., 11., false)?;
            grid(10., 348., 44., 158., 80.)
        }
    };
    if matches!(w.key.as_str(), "dash-orbit" | "dash-prism") {
        for (x, key, c) in [(16., "brake", RED), (363., "throttle", GREEN)] {
            let fraction = ctx.num(key).unwrap_or(0.).clamp(0., 1.) as f32;
            p.rect(x, 189., 137., 4., RAIL);
            p.rect(x, 189., 137. * fraction, 4., c);
        }
    }
    if page == OVERVIEW {
        let (left, top, width) = fields[0];
        let height = (fields[2].1 - top) * 2. - 4.;
        ctx.overview_tyres(p, left, top, width, height)?;
        ctx.overview_engine(p, fields[1].0, top, width, height)?;
        return ctx.status(p, page, wide_border);
    }
    for (i, (x, y, width)) in fields.into_iter().enumerate() {
        if w.key == "dash-vector" {
            p.rounded(x, y, width, 74., 4., if i < 2 { 0x1d2837 } else { 0x111a26 });
            p.rect(x, y + 9., 3., 15., accent);
        } else if w.key == "dash-pulse" {
            p.rect(x, y, width, 71., 0x122127);
            p.rect(x, y, width, 2., accent);
        } else if i >= 2 {
            p.rect(x + 5., y - 1., width - 10., 1., RAIL);
        }
        let (label, value, ink) = ctx.readout(page, i);
        let (label_ink, value_ink) = ctx.wheel_inks(page, i, ink);
        p.text(
            &label.to_uppercase(),
            x + 4.,
            y + 5.,
            width - 8.,
            20.,
            if page == 2 { 16. } else { 13. },
            label_ink,
            page == 2,
            true,
        )?;
        let size = match value.chars().count() {
            0..=3 => 46.,
            4..=5 => 39.,
            6..=7 => 33.,
            8 => 30.,
            _ => 25.,
        };
        p.text(&value, x + 2., y + 23., width - 4., 50., size, value_ink, true, true)?;
    }
    ctx.status(p, page, wide_border)
}

fn pulse_bar(p: &mut Painter, rpm: f64, accent: Color, shift: bool) {
    // The lower edge climbs above the speed readout, then levels out above RPM.
    for i in 0..44 {
        let x = 14. + i as f32 * 8.;
        let rise = i.min(22) as f32;
        let y = 36. - rise;
        let h = 12. + rise * 0.65;
        let active = rpm * 44. >= (i + 1) as f64;
        let c = match i {
            _ if shift => RED,
            0..=32 => accent,
            33..=38 => WARN,
            _ => RED,
        };
        p.rect(x, y, 6., h, if active { c } else { RAIL });
        p.rect(x, y + h + 3., 6., 2., c);
    }
}

fn prism_lights(p: &mut Painter, rpm: f64, accent: Color, shift: bool) {
    p.rounded(157., 11., 202., 191., 9., 0x141322);
    let outline = if shift { RED } else { accent };
    for side in [-1., 1.] {
        let point = |x: f32, y| (258. + side * x, y);
        for i in 0..18 {
            let y = 185. - i as f32 * 9.5 - if i >= 9 { 4. } else { 0. };
            let x = 92. - (y - 98.).abs() * 0.31;
            let c = match i {
                _ if shift => RED,
                0..=11 => accent,
                12..=15 => 0xff70ba,
                _ => RED,
            };
            let slope = if y > 98. { 2.4 } else { -2.4 };
            let from = point(x - 15., y - slope);
            let to = point(x, y + slope);
            if rpm * 18. >= (i + 1) as f64 {
                p.opacity = 0.15;
                p.line(from, to, 10., c);
                p.opacity = 1.;
                p.line(from, to, 6., c);
            } else {
                p.line(from, to, 6., RAIL);
            }
        }
        p.line(point(38., 70.), point(60., 120.), 2., outline);
        p.line(point(60., 120.), point(38., 169.), 2., outline);
    }
    for y in [70., 169.] {
        p.rect(219., y - 1., 78., 2., outline);
    }
}

impl Content<'_> {
    fn strada_dial(&self, p: &mut Painter, shift_at: f64) -> Result<()> {
        let at = |t: f32, radius: f32| {
            let a = (145. + 250. * t).to_radians();
            (258. + radius * a.cos(), 120. + radius * a.sin())
        };
        p.circle(258., 120., 81., 0x24211e, true);
        p.circle(258., 120., 81., 0x736854, false);
        p.circle(258., 120., 68., BASE, true);
        p.circle(258., 120., 37., 0x736854, false);
        let Some(max) = self.num("maxRpm").filter(|max| *max > 0.) else {
            return Ok(());
        };
        let (ticks, step) = instruments::tach_scale(max);
        let limit = (ticks * step) as f64 * 1000.;
        let redline = max * shift_at;
        for i in 0..=ticks * 5 {
            let t = i as f32 / (ticks * 5) as f32;
            let major = i % 5 == 0;
            let hot = (i * step) as f64 * 200. >= redline;
            let c = if hot { RED } else if major { WHITE } else { DIM };
            let (start, width) = if major { (66., 3.) } else { (72., 1.5) };
            p.line(at(t, start), at(t, 78.), width, c);
        }
        if let Some(value) = self.num("rpm") {
            let t = (value / limit).clamp(0., 1.) as f32;
            p.line(at(t, 35.), at(t, 80.), 4., RED);
            p.line(at(t, 35.), at(t, 77.), 1., WHITE);
        }
        // Leave the numerals legible when the needle passes behind them.
        for i in 0..=ticks {
            let (x, y) = at(i as f32 / ticks as f32, 55.);
            let c = if (i * step) as f64 * 1000. >= redline { RED } else { WHITE };
            p.circle(x, y, 10., BASE, true);
            p.text(&(i * step).to_string(), x - 13., y - 10., 26., 20., 15., c, true, true)?;
        }
        Ok(())
    }

    fn wheel_inks(&self, page: usize, i: usize, ink: Color) -> (Color, Color) {
        match page {
            1 if self.key != "dash-thermal" => (DIM, self.wheel_color("brake-temp", i).unwrap_or(ink)),
            2 => (
                self.wheel_color("tyre-temp", i).unwrap_or(DIM),
                self.wheel_color("pressure", i).unwrap_or(WHITE),
            ),
            _ => (DIM, ink),
        }
    }

    // Each corner pairs a secondary reading in the label with a large primary reading.
    fn wheel_readout(&self, page: usize, i: usize) -> (String, String, &str) {
        let wheel = self.tr(["ЛП", "ПП", "ЛЗ", "ПЗ"][i]);
        let at = |key: &str| self.s()[key][i].as_f64();
        let mm = self.tr("мм");
        match page {
            0 => {
                let travel = self.fmt(at("suspensionMm"), 0);
                let slip = at("slipRatio")
                    .map_or("—".into(), |v| ((v * 100.).round() as i32).to_string());
                (format!("{wheel}  {travel} {mm}"), slip, "%")
            }
            1 if self.is_ac() => {
                let peak = self.temperature(self.s()["ac"]["peakBrakeC"][i].as_f64());
                if self.key == "dash-thermal" {
                    (format!("{wheel}  MAX"), peak, self.temp_unit())
                } else {
                    (format!("{wheel}  ↑{peak}"), self.temperature(at("brakeTempC")), self.temp_unit())
                }
            }
            1 => {
                let pad = self.fmt(at("padMm"), 1);
                let label = format!("{wheel}  {pad} {mm}");
                if self.key == "dash-thermal" {
                    // The fixed sidebar already shows all four temperatures.
                    (label, self.fmt(at("discMm"), 1), mm)
                } else {
                    (label, self.temperature(at("brakeTempC")), self.temp_unit())
                }
            }
            _ => {
                let temp = self.temperature(at("tyreTempC"));
                let label = format!("{wheel}  {temp}{}", self.temp_unit());
                let pressure = at("pressurePsi");
                if self.scene.units["pressure"] == "kpa" {
                    (label, self.fmt(pressure.map(|v| v * 6.894757), 0), "kPa")
                } else {
                    (label, self.fmt(pressure, 1), "psi")
                }
            }
        }
    }

    fn temperature_readout(&self) -> (&'static str, String) {
        let (label, key) = if self.is_ac() {
            ("Воздух", "airTempC")
        } else {
            ("Охлаждение", "coolantC")
        };
        (label, format!("{}{}", self.temperature(self.num(key)), self.temp_unit()))
    }

    fn overview_tyres(&self, p: &mut Painter, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        let width = (w - 3.) / 2.;
        let height = (h - 3.) / 2.;
        for i in 0..4 {
            let left = x + (i % 2) as f32 * (width + 3.);
            let top = y + (i / 2) as f32 * (height + 3.);
            let (label, pressure, unit) = self.wheel_readout(2, i);
            let (temp_ink, pressure_ink) = self.wheel_inks(2, i, WHITE);
            p.rounded(left, top, width, height, 4., if i < 2 { 0x1b2531 } else { 0x121a24 });
            p.text(&label, left, top + 2., width, 18., 13., temp_ink, true, true)?;
            let size = if pressure.len() > 4 { 25. } else { 30. };
            p.text(&pressure, left, top + 17., width, height - 31., size, pressure_ink, true, true)?;
            p.text(unit, left, top + height - 16., width, 15., 11., DIM, false, true)?;
        }
        Ok(())
    }

    fn overview_engine(&self, p: &mut Painter, x: f32, y: f32, w: f32, h: f32) -> Result<()> {
        let row = (h - 6.) / 3.;
        for (i, field) in [0, 2, 3].into_iter().enumerate() {
            let (label, value, _) = self.fuel_readout(field);
            let top = y + i as f32 * (row + 3.);
            let fill = if i == 0 { 0x1b2531 } else { 0x121a24 };
            p.rounded(x, top, w, row, 4., fill);
            p.rect(x, top + 5., 3., row - 10., if i == 0 { self.accent } else { RAIL });
            p.text(&label.to_uppercase(), x, top + 1., w, 16., 12., DIM, true, true)?;
            p.text(&value, x, top + 15., w, row - 15., 31., WHITE, true, true)?;
        }
        Ok(())
    }

    fn readout(&self, page: usize, i: usize) -> (String, String, Color) {
        if page < 3 {
            let (label, value, unit) = self.wheel_readout(page, i);
            if page == 2 {
                return (label, format!("{value} {unit}"), WHITE);
            }
            return (label, format!("{value}{unit}"), WHITE);
        }
        self.fuel_readout(i)
    }

    fn fuel_readout(&self, i: usize) -> (String, String, Color) {
        match i {
            0 => (
                format!("{} · {}", self.tr("Топливо"), self.tr("л")),
                self.number("fuelLiters", 1),
                WHITE,
            ),
            1 => (self.tr("Запас в кругах").into(), self.number("fuelLaps", 1), self.accent),
            2 => (self.tr("л/круг").into(), self.number("fuelPerLap", 2), WHITE),
            _ if self.is_ac() && matches!(self.key, "dash-stint" | "dash-thermal") => {
                ("BB %".into(), self.number("brakeBiasPct", 1), WHITE)
            }
            _ if matches!(self.key, "dash-stint" | "dash-thermal") => {
                ("TC CUT".into(), self.number("tcCut", 0), WHITE)
            }
            _ => {
                let (label, value) = self.temperature_readout();
                (self.tr(label).into(), value, WHITE)
            }
        }
    }

    fn status(&self, p: &mut Painter, page: usize, wide_border: bool) -> Result<()> {
        let (top, height) = if wide_border { (210., 20.) } else { (212., 22.) };
        let center = top + height / 2.;
        p.rect(12., 207., 492., 1., RAIL);
        let index = (page + 1) % COCKPIT_PAGES.len();
        for i in 0..COCKPIT_PAGES.len() {
            p.rect(
                14. + i as f32 * 11.,
                center - 3.,
                8.,
                6.,
                if i == index { self.accent } else { RAIL },
            );
        }
        let name = self.tr(COCKPIT_PAGES[page]).to_uppercase();
        p.text(
            &format!("0{}  {name}", index + 1),
            74.,
            center - 13.,
            114.,
            26.,
            14.,
            self.accent,
            true,
            false,
        )?;
        let fields = if self.is_ac() {
            [("TC", "tcLimitPct"), ("ABS", "absLimitPct"), ("EB", "engineBrake")]
        } else {
            [("TC", "tcLevel"), ("ABS", "absLevel"), ("MAP", "engineMap")]
        };
        for (i, (label, key)) in fields.into_iter().enumerate() {
            let x = 191. + 78. * i as f32;
            let active = [self.data.tc_active, self.data.abs_active, Some(false)][i];
            let color = [GREEN, WARN, WHITE][i];
            let lit = active == Some(true);
            if lit {
                p.rounded(x, top, 72., height, 3., color);
            }
            let value = self.electronics_value(key, true);
            let marker = if active.is_none() { "·" } else { "" };
            let text = format!("{label} {value}{marker}");
            p.text(
                &text,
                x,
                center - 12.,
                72.,
                24.,
                if text.chars().count() > 8 { 12. } else { 15. },
                if lit { BASE } else { WHITE },
                true,
                true,
            )?;
        }
        let pit = self.s()["pitLimiter"].as_bool();
        if pit == Some(true) {
            p.rounded(436., top, 66., height, 3., BLUE);
        }
        p.text(
            if pit.is_none() { "PIT —" } else { "PIT" },
            436.,
            center - 12.,
            66.,
            24.,
            15.,
            if pit == Some(true) { BASE } else { DIM },
            true,
            true,
        )
    }
}
