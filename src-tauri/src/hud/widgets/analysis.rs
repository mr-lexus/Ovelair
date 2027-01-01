//! Derived instruments use the same packet and layout on Windows and Android.
use super::*;
mod driving;
mod strategy;
mod vehicle;
const MINT: u32 = 0x45f49f;
const BLUE: u32 = 0x60ceff;
const RED: u32 = 0xff657c;
pub(super) fn supports(k: &str) -> bool {
    CATALOG.get(k).is_some_and(|v| v["analysis"] == true)
}
fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}
fn pos(v: &Value) -> Option<f64> {
    num(v).filter(|x| *x > 0.)
}
fn fmt(v: Option<f64>, digits: usize) -> String {
    v.map(|v| format!("{v:.digits$}"))
        .unwrap_or_else(|| "—".into())
}
fn seconds(v: &Value) -> String {
    fmt(num(v).map(|v| v / 1000.), 2)
}
fn delta(x: f64) -> u32 {
    if x > 0. { RED } else { MINT }
}
fn timing(x: f64) -> String {
    format!("{:+.3} s", x / 1000.)
}
fn label(row: &Value) -> String {
    row["number"]
        .as_u64()
        .map(|n| format!("#{n}"))
        .or_else(|| row["name"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("P{}", fmt(num(&row["position"]), 0)))
}
#[derive(Default)]
struct View {
    lines: Vec<(String, String, u32)>,
    paths: Vec<(Vec<Option<(f32, f32)>>, u32)>,
    lights: Option<[bool; 2]>,
    bars: Vec<(f32, f32, usize, u32)>,
}
impl View {
    fn add(&mut self, tag: impl Into<String>, value: impl Into<String>, color: u32) {
        self.lines.push((tag.into(), value.into(), color));
    }
    fn curve(&mut self, values: Vec<Option<f64>>, c: u32) {
        self.paths.push((
            values
                .into_iter()
                .enumerate()
                .map(|(i, x)| x.map(|v| (i as f32, v as f32)))
                .collect(),
            c,
        ));
    }
    fn ready(self) -> Option<Self> {
        (!self.lines.is_empty() || !self.paths.is_empty() || !self.bars.is_empty()).then_some(self)
    }
}
impl Content<'_> {
    fn lang<'b>(&self, ru: &'b str, en: &'b str) -> &'b str {
        if self.scene.locale == "en" { en } else { ru }
    }
    pub(super) fn analysis_draw(&self, p: &mut Painter) -> Result<()> {
        let r = &self.s()["race"];
        let a = &r["analysis"];
        let v = self
            .strategy_analysis(r, a)
            .or_else(|| self.vehicle(r, a))
            .or_else(|| self.driving(r, a));
        let y = self.y;
        let width = self.w;
        let Some(v) = v else {
            p.text(
                "—",
                8.,
                y + 10.,
                width - 16.,
                42.,
                34.,
                self.muted,
                true,
                true,
            )?;
            let msg = match self.key {
                "corner-notes" | "pit-entry" | "speed-trap" => {
                    self.lang("Проверьте метку трассы", "Check the track marker")
                }
                "target-position" | "qualifying-exit" => {
                    self.lang("Нужны данные квалификации", "Qualifying data required")
                }
                "corner-speed" | "time-loss" | "racing-line" | "brake-point" => {
                    self.lang("Нужен эталонный круг", "Reference lap required")
                }
                _ => self.lang("Нет данных для расчёта", "Waiting for data"),
            };
            return p.text(
                msg,
                6.,
                y + 64.,
                width - 12.,
                23.,
                14.,
                self.muted,
                false,
                true,
            );
        };
        if let Some(lights) = v.lights {
            for (i, on) in lights.into_iter().enumerate() {
                let x = 8. + i as f32 * (width * 0.5 - 2.);
                p.rounded(
                    x,
                    y + 3.,
                    width / 2. - 14.,
                    73.,
                    9.,
                    if on { RED } else { TRACK },
                );
                p.text(
                    if i == 0 { "<" } else { ">" },
                    x,
                    y + 3.,
                    width / 2. - 14.,
                    73.,
                    42.,
                    if on { WHITE } else { self.muted },
                    true,
                    true,
                )?;
            }
        }
        let chart = !v.paths.is_empty() || !v.bars.is_empty() || v.lights.is_some();
        let n = v.lines.len().min(if chart { 2 } else { 5 });
        let h = if chart {
            if n == 2 { 66. } else { 80. }
        } else {
            0.
        };
        if !v.paths.is_empty() {
            let (mut x0, mut x1, mut y0, mut y1) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for (x, y) in v.paths.iter().flat_map(|(pts, _)| pts.iter().flatten()) {
                x0 = x0.min(*x);
                x1 = x1.max(*x);
                y0 = y0.min(*y);
                y1 = y1.max(*y);
            }
            p.rounded(8., y + 2., width - 16., h - 6., 5., 0x14202b);
            p.line((10., y + h / 2.), (width - 10., y + h / 2.), 1., TRACK);
            for (points, c) in &v.paths {
                let mut prev = None;
                for pt in points {
                    if let Some((u, b)) = pt {
                        let next = (
                            13. + (width - 26.) * (*u - x0) / (x1 - x0).max(0.001),
                            y + h - 9. - (h - 17.) * (*b - y0) / (y1 - y0).max(0.001),
                        );
                        if let Some(last) = prev {
                            p.line(last, next, 2., *c);
                        } else {
                            p.rounded(next.0 - 2., next.1 - 2., 4., 4., 2., *c);
                        }
                        prev = Some(next);
                    } else {
                        prev = None;
                    }
                }
            }
        }
        if !v.bars.is_empty() {
            for j in 0..2 {
                p.rounded(10., y + 9. + j as f32 * 27., width - 20., 17., 4., TRACK);
            }
            for (start, end, lane, ink) in &v.bars {
                p.rounded(
                    10. + start.clamp(0., 1.) * (width - 22.),
                    y + 9. + *lane as f32 * 27.,
                    ((end - start).abs() * (width - 22.)).max(2.),
                    17.,
                    2.,
                    *ink,
                );
            }
        }
        let row = (113. - h) / n.max(1) as f32;
        for (i, (tag, val, color)) in v.lines.iter().take(n).enumerate() {
            let top = y + h + i as f32 * row;
            if n == 1 && !chart {
                p.text(
                    tag,
                    8.,
                    top + 5.,
                    width - 16.,
                    30.,
                    17.,
                    self.muted,
                    true,
                    true,
                )?;
                p.text(
                    val,
                    8.,
                    top + 36.,
                    width - 16.,
                    62.,
                    40.,
                    *color,
                    true,
                    true,
                )?;
            } else {
                let size = (row * 0.61).min(23.);
                if i > 0 {
                    p.line((10., top), (width - 10., top), 1., TRACK);
                }
                let w = if val.chars().count() > 13 { 0.32 } else { 0.48 };
                p.text(
                    tag,
                    11.,
                    top,
                    width * w - 12.,
                    row,
                    size.min(15.),
                    self.muted,
                    true,
                    false,
                )?;
                p.text(
                    val,
                    width * w,
                    top,
                    width * (1. - w) - 9.,
                    row,
                    size,
                    *color,
                    true,
                    true,
                )?;
            }
        }
        Ok(())
    }
}
