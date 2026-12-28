use super::*;

// Keep the full rev range on the dial even on high-revving formula cars.
pub(super) fn tach_scale(max_rpm: f64) -> (i32, i32) {
    let step = if max_rpm > 12_000. { 2 } else { 1 };
    let ticks = (max_rpm / (step * 1000) as f64).ceil().clamp(4., 12.) as i32;
    (ticks, step)
}

fn threshold(key: &str, options: &Value) -> f32 {
    opt(key, options, "slipStart").as_f64().unwrap_or(25.).clamp(10., 60.) as f32
}

fn intensity(value: f32, start: f32) -> f32 {
    ((value - start) / (100. - start)).clamp(0., 1.)
}

fn light_color(level: f32) -> Color {
    let green = (198. - level * 165.) as u32;
    0xff0022 | (green << 8)
}

pub(super) fn side_lights(
    p: &mut Painter, scene: &Scene, data: &Data, opts: &Value, w: f32, h: f32,
) -> bool {
    let start = threshold("understeer", opts);
    let value = data.sample["excessSteeringPct"].as_f64().unwrap_or(0.) as f32;
    if value < start && !scene.editing {
        return false;
    }
    let level = if value < start { 0.8 } else { intensity(value, start) };
    let tint = light_color(level);
    let extent = h * (0.32 + 0.68 * level);
    let width = (h * 0.31).min(w * 0.3);
    let alpha = p.opacity;
    for right in [false, true] {
        let x = |size| if right { w - size } else { 0. };
        // Layer soft halos towards the centre; the outer edge stays sharply defined.
        for i in (1..=24).rev() {
            let t = i as f32 / 24.;
            let size = width * (0.11 + 0.89 * t);
            let length = extent * (0.78 + 0.22 * t);
            p.opacity = alpha * (0.05 + level * 0.14) * (1. - t).powi(2);
            p.rounded(x(size), (h - length) / 2., size, length, size * 0.5, tint);
        }
        let bar = width * (0.1 + 0.08 * level);
        p.opacity = alpha * (0.34 + 0.66 * level);
        p.rounded(x(bar), h / 2. - extent * 0.41, bar, extent * 0.82, bar / 2., tint);
        p.opacity = alpha * level * 0.68;
        p.rounded(x(bar * 0.25), h / 2. - extent * 0.33, bar * 0.25, extent * 0.66, bar * 0.12, WHITE);
    }
    p.opacity = alpha;
    true
}

impl Content<'_> {
    pub(super) fn excess_steering_gauge(&self, p: &mut Painter) -> Result<()> {
        let excess = self.num("excessSteeringPct").map(|v| v.clamp(0., 100.) as f32);
        let start = threshold(self.key, self.opts);
        let warning = excess.filter(|v| *v >= start).map(|v| light_color(intensity(v, start)));
        let value = excess.map_or_else(|| "—".into(), |v| format!("{v:.0}%"));
        p.text(&value, 9., self.y, 82., 30., 28., warning.unwrap_or(self.ink), true, false)?;
        p.right(self.tr("Спад усилия"), 92., self.y, self.w - 102., 30., 12., self.muted, false)?;
        if self.opts["showScale"] != false {
            let width = self.w - 20.;
            let y = self.y + 36.;
            p.rounded(10., y, width, 10., 3., TRACK);
            if let Some(v) = excess {
                p.rounded(10., y, width * v / 100., 10., 3., warning.unwrap_or(self.accent));
            }
            let mark = 10. + width * start / 100.;
            p.rect(mark - 1., y - 3., 2., 16., WHITE);
        }
        Ok(())
    }

    pub(super) fn dial(&self, p: &mut Painter) -> Result<()> {
        let tach = self.key == "tach-dial";
        let mph = self.scene.units["speed"] == "mph";
        let value = if tach {
            self.num("rpm")
        } else {
            self.num("speedKmh")
                .map(|v| if mph { v / 1.609344 } else { v })
        };
        let maximum = if tach {
            self.num("maxRpm").filter(|n| *n > 0.)
        } else {
            Some(if mph { 220. } else { 360. })
        };
        let (x, y) = (self.w * 0.5, self.body_center());
        let at = |t: f32, radius: f32| {
            let a = (140. + 260. * t).to_radians();
            (x + a.cos() * radius, y + a.sin() * radius)
        };
        self.inner(p, DARK, |p, c| p.circle(x, y, 76., c, true));
        p.circle(x, y, 76., TRACK, false);
        if let Some(max) = maximum {
            let (ticks, step) = if tach {
                tach_scale(max)
            } else if mph {
                (11, 20)
            } else {
                (9, 40)
            };
            let limit = if tach { (ticks * step) as f64 * 1000. } else { max };
            let red = (max / limit * self.n("shiftAt") / 100.) as f32;
            for i in 0..=ticks * 5 {
                let t = i as f32 / (ticks * 5) as f32;
                let major = i % 5 == 0;
                let c = if tach && t >= red {
                    HOT
                } else if major {
                    WHITE
                } else {
                    MUTED
                };
                if self.opts["showTicks"] != false {
                    p.line(
                        at(t, if major { 61. } else { 67. }),
                        at(t, 72.),
                        if major { 2.4 } else { 1.2 },
                        c,
                    );
                }
                if major && self.opts["showNumbers"] != false {
                    let (tx, ty) = at(t, 50.);
                    let n = i / 5 * step;
                    // Leave room between adjacent three-digit speed labels at larger text scales.
                    let height = if tach { 16. } else { 12. };
                    p.text(
                        &n.to_string(),
                        tx - 12.,
                        ty - height / 2.,
                        24.,
                        height,
                        11.,
                        c,
                        true,
                        true,
                    )?;
                }
            }
            if let Some(v) = value {
                let t = (v / limit).clamp(0., 1.) as f32;
                let c = if tach && t >= red { HOT } else { self.accent };
                for i in 0..60 {
                    let f = i as f32 / 60.;
                    if f >= t {
                        break;
                    }
                    p.line(at(f, 74.), at((f + 1. / 60.).min(t), 74.), 2.5, c);
                }
                p.line(at(t, -8.), at(t, 60.), 3., c);
                p.circle(x, y, 6., c, true);
                p.circle(x, y, 3., DARK, true);
            }
        }
        let unit = if tach {
            "×1000"
        } else if mph {
            "миль/ч"
        } else {
            "км/ч"
        };
        if self.opts["showUnits"]
            .as_bool()
            .unwrap_or(self.opts["labels"] != false)
        {
            p.text(
                self.tr(unit),
                x - 30.,
                y - 32.,
                60.,
                14.,
                10.,
                self.muted,
                false,
                true,
            )?;
        }
        if self.opts["showReading"] == false {
            return Ok(());
        }
        p.text(
            &self.fmt(value, 0),
            x - 37.,
            y + 37.,
            74.,
            26.,
            25.,
            self.ink,
            true,
            true,
        )
    }

    pub(super) fn shift_lights(&self, p: &mut Painter) -> Result<()> {
        let Some((rpm, max)) = self.num("rpm").zip(self.num("maxRpm").filter(|n| *n > 0.)) else {
            return p.text("—", 0., self.y, self.w, 28., 18., MUTED, true, true);
        };
        let fraction = rpm / (max * self.n("shiftAt") / 100.);
        let count = ((fraction - 0.65) / 0.35 * 8.).clamp(0., 8.).floor() as i32;
        let step = (self.w - 16.) / 16.;
        let scale = self.opts["lightScale"].as_f64().unwrap_or(1.) as f32;
        for i in 0..8 {
            let c = if fraction >= 1. {
                BLUE
            } else if i >= count {
                TRACK
            } else if i < 4 {
                color(&self.opts["lightColor"], GOOD)
            } else if i < 6 {
                WARN
            } else {
                HOT
            };
            for index in [i, 15 - i] {
                let x = 8. + (index as f32 + 0.5) * step;
                p.circle(x, self.y + 14., (step * 0.45).min(12.) * scale, c, true);
                if i < count || fraction >= 1. {
                    p.circle(x, self.y + 14., (step * 0.18).min(5.) * scale, WHITE, true);
                }
            }
        }
        Ok(())
    }

    pub(super) fn control_pad(&self, p: &mut Painter) -> Result<()> {
        let (x, y) = (self.w / 2., self.y + 76.);
        let gas = self.num("throttle");
        let brake = self.num("brake");
        if self.opts["showGrid"] != false {
            for i in -2..=2 {
                let d = i as f32 * 25.;
                let color = if i == 0 { MUTED } else { TRACK };
                p.line((x + d, y - 50.), (x + d, y + 50.), 1., color);
                p.line((x - 50., y + d), (x + 50., y + d), 1., color);
            }
        }
        for (cx, v, name, color) in [
            (x - 72., gas, "Газ", color(&self.opts["gasColor"], GOOD)),
            (
                x + 72.,
                brake,
                "Тормоз",
                color(&self.opts["brakeColor"], HOT),
            ),
        ] {
            p.rounded(cx - 5., y - 50., 10., 100., 2., TRACK);
            if let Some(v) = v {
                let h = v.clamp(0., 1.) as f32 * 100.;
                p.rect(cx - 5., y + 50. - h, 10., h, color);
            }
            if self.opts["labels"] != false {
                p.text(
                    self.tr(name),
                    cx - 26.,
                    y - 72.,
                    52.,
                    16.,
                    10.,
                    color,
                    false,
                    true,
                )?;
            }
            if self.opts["showReading"] == false {
                continue;
            }
            p.text(
                &self.fmt(v.map(|n| n * 100.), 0),
                cx - 24.,
                y + 53.,
                48.,
                20.,
                14.,
                self.ink,
                true,
                true,
            )?;
        }
        if let (Some(steer), Some(g), Some(b)) = (self.num("steering"), gas, brake) {
            let dx = steer.clamp(-1., 1.) as f32 * 50.;
            let dy = (b - g).clamp(-1., 1.) as f32 * 50.;
            p.line((x, y), (x + dx, y + dy), 2., self.accent);
            p.circle(x + dx, y + dy, 6., self.accent, true);
            p.circle(x + dx, y + dy, 3., WHITE, true);
        } else {
            p.text("—", x - 18., y - 12., 36., 24., 18., WHITE, true, true)?;
        }
        Ok(())
    }

    pub(super) fn predicted_lap(&self) -> String {
        let time = self.num("bestLapMs")
            .zip(self.num("deltaMs"))
            .filter(|_| self.s()["validLap"] != false)
            .map(|(best, delta)| best + delta)
            .filter(|n| *n > 0.);
        lap_time(time)
    }

    pub(super) fn forecast(&self, p: &mut Painter) -> Result<()> {
        p.text(
            &self.predicted_lap(),
            4.,
            self.y,
            self.w - 8.,
            40.,
            28.,
            self.ink,
            true,
            true,
        )
    }

    pub(super) fn intervals(&self, p: &mut Painter) -> Result<()> {
        for (row, key, title, c) in [
            (0., "gapAheadMs", "Впереди", self.accent),
            (
                1.,
                "gapBehindMs",
                "Позади",
                color(&self.opts["behindColor"], BLUE),
            ),
        ] {
            let y = self.y + row * 32.;
            if self.opts["labels"] != false {
                p.text(
                    self.tr(title),
                    9.,
                    y,
                    70.,
                    20.,
                    12.,
                    self.muted,
                    false,
                    false,
                )?;
            }
            p.right(
                &self.interval(key, false),
                70.,
                y,
                self.w - 80.,
                20.,
                15.,
                self.ink,
                true,
            )?;
            if self.opts["showScale"] == false {
                continue;
            }
            p.rect(9., y + 22., self.w - 18., 4., TRACK);
            if let Some(v) = self.num(key) {
                let f = (v.abs() / (1000. * self.n("range").max(1.))).min(1.) as f32;
                p.rect(9., y + 22., (self.w - 18.) * f, 4., c);
            }
        }
        Ok(())
    }

    // Seven-segment glyphs leave the units and other text to DirectWrite.
    pub(super) fn segments(
        &self,
        p: &mut Painter,
        value: &str,
        unit: &str,
        ink: Color,
    ) -> Result<bool> {
        if !value
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ',' | '.'))
        {
            return Ok(false);
        }
        let rpm = self.key == "rpm";
        let unit_w = if unit.is_empty() {
            0.
        } else {
            let width = p.text_width(unit, 11., false)? * p.label_scale;
            width.ceil().min(self.w * if rpm { 0.25 } else { 0.36 }) + 2.
        };
        let gap = if unit.is_empty() { 0. } else { 6. };
        // RPM stays over the centre of the strip. Shorter fields centre the number and unit together.
        let reserve = (unit_w + gap) * if rpm { 2. } else { 1. };
        let advance = value
            .chars()
            .map(|c| if c.is_ascii_digit() { 0.66 } else { 0.22 })
            .sum::<f32>();
        // The last digit ends before its advance. A leading 1 has only right-hand segments.
        let leading = if value.starts_with('1') { 0.5 } else { 0. };
        let span = advance - 0.16 - leading;
        let base = if rpm { 26. } else { self.body_h - 12. };
        let max_h = if rpm { 29. } else { (self.body_h - 6.) / 1.1 };
        let h = (base * p.value_scale)
            .min((self.w - reserve - 12.) / span.max(0.5))
            .min(max_h);
        let y = if rpm && self.opts["showScale"] != false {
            self.y + 13. - h * 0.5
        } else {
            self.body_center() - h * 0.5
        };
        let left = (self.w - h * span - if rpm { 0. } else { reserve }) * 0.5;
        let mut x = left - leading * h;
        let lines = [
            (0., 0., 0.5, 0.),
            (0.5, 0., 0.5, 0.5),
            (0.5, 0.5, 0.5, 1.),
            (0., 1., 0.5, 1.),
            (0., 0.5, 0., 1.),
            (0., 0., 0., 0.5),
            (0., 0.5, 0.5, 0.5),
        ];
        for c in value.chars() {
            if let Some(d) = c.to_digit(10) {
                let mask = [0x3f, 0x06, 0x5b, 0x4f, 0x66, 0x6d, 0x7d, 0x07, 0x7f, 0x6f][d as usize];
                for (i, (a, b, c, d)) in lines.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        p.line(
                            (x + a * h, y + b * h),
                            (x + c * h, y + d * h),
                            0.092 * h,
                            ink,
                        );
                    }
                }
                x += 0.66 * h;
            } else {
                p.circle(x, y + h, 0.06 * h, ink, true);
                x += 0.22 * h;
            }
        }
        if !unit.is_empty() {
            p.text(
                unit,
                if rpm { self.w - 9. - unit_w } else { left + span * h + gap },
                y + h * 0.5 - 10.,
                unit_w,
                20.,
                11.,
                self.muted,
                false,
                true,
            )?;
        }
        Ok(true)
    }
}
