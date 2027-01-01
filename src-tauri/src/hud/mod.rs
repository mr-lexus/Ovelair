mod addons;
mod geometry;
mod palette;
#[cfg(feature = "desktop")]
mod graphics;
#[cfg(not(feature = "desktop"))]
#[path = "canvas.rs"]
mod graphics;
#[cfg(not(feature = "desktop"))]
pub mod mobile;
mod widgets;
#[cfg(feature = "desktop")]
use base64::{Engine as _, engine::general_purpose::STANDARD};
#[cfg(feature = "desktop")]
pub use graphics::GameSurface;

// Page IDs are stored in user profiles. The overview follows fuel and is displayed first.
pub const COCKPIT_PAGES: [&str; 5] = ["Шасси", "Тормоза", "Шины", "Топливо", "Обзор"];
use graphics::{Painter, color};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;
#[cfg(feature = "desktop")]
use windows::core::Result as DrawResult;
#[cfg(not(feature = "desktop"))]
type DrawResult<T> = Result<T, std::convert::Infallible>;

#[derive(Default, Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
#[derive(Clone, Deserialize, Default, Debug)]
#[serde(default)]
pub struct Widget {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    pub key: String,
    pub at: Point,
    pub end: Option<Point>,
    pub color: Value,
    pub lamps: Vec<Value>,
    pub options: Value,
    pub dashboard: Option<Dashboard>,
    pub enabled: Option<bool>,
    pub scale: Option<f32>,
    pub frame: Option<geometry::Frame>,
    pub opacity: Option<f32>,
    pub thickness: Option<f32>,
    pub accent: Value,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Dashboard {
    pub columns: u32,
    pub cells: Vec<Cell>,
}
#[derive(Clone, Deserialize, Debug)]
pub struct Cell {
    pub key: String,
    pub column: u32,
    pub row: u32,
    pub width: u32,
    pub height: u32,
    pub options: Value,
}

#[derive(Default, Clone, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub widgets: Vec<Widget>,
    pub mobile: bool,
    pub page_offset: u8,
    #[serde(rename = "pageOffsets")]
    pub page_offsets: HashMap<String, u8>,
    pub safe: [f32; 4],
    pub grid: bool,
    pub editing: bool,
    pub locale: String,
    pub theme: String,
    pub units: Value,
}
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Data {
    pub sample: Value,
    pub tc_active: Option<bool>,
    pub abs_active: Option<bool>,
    pub track_path: Value,
    pub history: VecDeque<Probe>,
}
#[derive(Clone, Copy, Default, Deserialize)]
pub struct Probe {
    pub time: i64,
    pub throttle: Option<f64>,
    pub brake: Option<f64>,
    pub clutch: Option<f64>,
    pub tc: bool,
    pub abs: bool,
}
#[derive(Serialize, Debug)]
pub struct Region {
    pub id: String,
    pub kind: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    #[serde(rename = "baseWidth")]
    pub base_width: f32,
    #[serde(rename = "baseHeight")]
    pub base_height: f32,
    pub at: Point,
    pub end: Option<Point>,
}
#[derive(Deserialize)]
pub struct Request {
    pub scene: Scene,
    pub data: Data,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    #[serde(default)]
    pub tile: bool,
}
#[derive(Serialize)]
pub struct Preview {
    pub png: String,
    pub width: u32,
    pub height: u32,
    pub regions: Vec<Region>,
}

static CATALOG: LazyLock<HashMap<String, Value>> = LazyLock::new(|| {
    serde_json::from_str::<Vec<Value>>(include_str!("../../../src/widgets/catalog-data.json"))
        .expect("widget catalog")
        .into_iter()
        .map(|v| (v["key"].as_str().unwrap().into(), v))
        .collect()
});
static APPEARANCE: LazyLock<HashMap<String, Value>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/widgets/appearance.json"))
        .expect("appearance settings")
});

pub fn is_analysis(key: &str) -> bool {
    CATALOG.get(key).is_some_and(|v|v["analysis"]==true)
}

pub fn known_widget(key: &str) -> bool {
    CATALOG.contains_key(key)
}

pub fn is_cockpit(key: &str) -> bool {
    CATALOG.get(key).is_some_and(|entry| entry["cockpit"].is_string())
}

// Brake settings are ordered in low/high pairs, front axle first.
fn wheel_limits(key: &str, wheel: usize, options: &Value, cell: bool) -> Option<[f64; 2]> {
    let brakes = key == "brake-temp";
    let settings = &CATALOG[key][if brakes { "panelSettings" } else { "settings" }];
    let start = if brakes && wheel >= 2 { 2 } else { 0 };
    // Old brake cells had one high limit. In cockpits highC belongs to the tyres.
    let legacy = if brakes && cell {
        options["highC"].as_f64().filter(|v| *v > 0.)
    } else {
        None
    };
    let limit = |index: usize| {
        let spec = &settings[start + index];
        let default = spec["panelDefault"].as_f64()?;
        let value = match options.get(spec["key"].as_str()?) {
            Some(value) => value.as_f64()?,
            None if index == 1 => legacy.unwrap_or(default),
            None if legacy.is_some_and(|high| high <= default) => 0.,
            None => default,
        };
        (spec["min"].as_f64()?..=spec["max"].as_f64()?).contains(&value).then_some(value)
    };
    let (low, high) = (limit(0)?, limit(1)?);
    (low == 0. || high == 0. || low < high).then_some([low, high])
}

pub fn valid_brake_limits(options: &Value, cell: bool) -> bool {
    [0, 2].into_iter().all(|i| wheel_limits("brake-temp", i, options, cell).is_some())
}

pub fn valid_cockpit_limits(options: &Value) -> bool {
    wheel_limits("pressure", 0, options, false).is_some()
        && wheel_limits("tyre-temp", 0, options, false).is_some()
        && valid_brake_limits(options, false)
}

pub fn valid_appearance(widget: &Value) -> bool {
    if !CATALOG.contains_key(widget["key"].as_str().unwrap_or_default()) {
        return true;
    }
    APPEARANCE.iter().all(|(key, setting)| {
        let Some(v) = widget["options"].get(key) else {
            return true;
        };
        match &setting["default"] {
            Value::Bool(_) => v.is_boolean(),
            Value::String(_) => v
                .as_str()
                .and_then(|s| s.strip_prefix('#'))
                .is_some_and(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit())),
            _ => v.as_f64().is_some_and(|n| {
                n >= setting["min"].as_f64().unwrap() && n <= setting["max"].as_f64().unwrap()
            }),
        }
    })
}
static EN: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../../src/locales.en.json")).expect("English messages")
});
impl Scene {
    pub fn tr<'a>(&self, s: &'a str) -> &'a str {
        if self.locale == "en" {
            EN.get(s).map(String::as_str).unwrap_or(s)
        } else {
            s
        }
    }
    pub fn title<'a>(&self, key: &'a str) -> &'a str {
        self.tr(CATALOG
            .get(key)
            .and_then(|v| v["title"].as_str())
            .unwrap_or(key))
    }
    pub fn from_profile(
        profile: &Value,
        car: &str,
        aspect: f64,
        locale: &str,
    ) -> Result<Self, String> {
        Self::profile_scene(profile, car, aspect, locale, false)
    }

    fn profile_scene(
        profile: &Value,
        car: &str,
        aspect: f64,
        locale: &str,
        editing: bool,
    ) -> Result<Self, String> {
        let layout = &profile["layouts"][profile["activeLayoutId"].as_str().unwrap_or("")];
        let car = &profile["cars"][car];
        let view = &car["views"][car["active"].as_str().unwrap_or("")];
        let mode = match layout["guideMode"].as_str() {
            Some("car-view") | None => view["preset"].as_str().unwrap_or("markers"),
            Some(mode) => mode,
        };
        let guide = match mode {
            "grid" | "gates" => &view["presets"][mode],
            "markers" => view,
            _ => &Value::Null,
        };
        let mut scene = Self {
            editing,
            locale: locale.into(),
            theme: layout["theme"].as_str().unwrap_or("classic").into(),
            units: profile["units"].clone(),
            grid: mode == "grid",
            ..Default::default()
        };
        let mut extend = |value: &Value| -> Result<(), String> {
            if let Some(list) = value.as_array() {
                for v in list {
                    if editing || v["enabled"] != false {
                        scene
                            .widgets
                            .push(serde_json::from_value(v.clone()).map_err(|e| e.to_string())?);
                    }
                }
            }
            Ok(())
        };
        if layout["assistEnabled"] != false {
            extend(&layout["widgets"])?;
        }
        extend(&layout["extras"])?;
        if guide["aspect"]
            .as_f64()
            .is_some_and(|a| (a / aspect - 1.).abs() < 0.012)
        {
            extend(&guide["widgets"])?;
        }
        Ok(scene)
    }
}
fn lamp_size(w: &Widget) -> f32 {
    w.lamps
        .iter()
        .find(|l| l["signal"] == "tcActive")
        .or(w.lamps.first())
        .and_then(|l| l["size"].as_f64())
        .unwrap_or(36.) as f32
        * 1.75
}
fn size(scene: &Scene, w: &Widget) -> (f32, f32) {
    match w.kind.as_str() {
        "assist" => (lamp_size(w), lamp_size(w)),
        "extra" => widgets::size(scene, w),
        _ => (w.thickness.unwrap_or(6.), w.thickness.unwrap_or(6.)),
    }
}
fn draw(
    p: &mut Painter,
    scene: &Scene,
    data: &Data,
    width: f32,
    height: f32,
) -> DrawResult<Vec<Region>> {
    let pos = |v: Point| (v.x * width, v.y * height);
    p.transform(0., 0., 1.);
    if scene.grid {
        let mut guides = scene.widgets.iter().filter(|w| w.kind == "guide");
        if let (Some(a), Some(b)) = (guides.next(), guides.next()) {
            if let (Some(e), Some(f)) = (a.end, b.end) {
                let along = |s: Point, e: Point, t: f32| {
                    pos(Point {
                        x: s.x + (e.x - s.x) * t,
                        y: s.y + (e.y - s.y) * t,
                    })
                };
                p.opacity = a.opacity.unwrap_or(1.).min(b.opacity.unwrap_or(1.)) * 0.55;
                for t in [0.16, 0.48, 0.72, 0.9] {
                    p.line(
                        along(a.at, e, t),
                        along(b.at, f, t),
                        1.,
                        color(&a.color, 0xffffff),
                    );
                }
            }
        }
    }
    let mut regions = Vec::new();
    for w in &scene.widgets {
        if w.enabled == Some(false) && !scene.editing {
            continue;
        }
        let (ax, ay) = pos(w.at);
        let (bw, bh) = size(scene, w);
        let geometry::Bounds { x, y, width: sw, height: sh, scale, insets } =
            geometry::bounds(w, (bw, bh), (width, height), scene.safe);
        p.opacity = if w.enabled == Some(false) {
            0.35
        } else {
            w.opacity.unwrap_or(1.)
        };
        p.value_scale = 1.;
        p.label_scale = 1.;
        p.transform(x, y, scale);
        let mut region = Region {
            id: w.id.clone(),
            kind: w.kind.clone(),
            x,
            y,
            width: sw,
            height: sh,
            base_width: bw,
            base_height: bh,
            at: Point { x: ax, y: ay },
            end: w.end.map(|v| Point {
                x: v.x * width,
                y: v.y * height,
            }),
        };
        match w.kind.as_str() {
            "guide" => {
                let ink = color(&w.color, 0xffffff);
                if let Some(end) = w.end {
                    p.transform(0., 0., 1.);
                    let (ex, ey) = pos(end);
                    let width = w.thickness.unwrap_or(3.);
                    let radius = width / 2.;
                    p.line((ax, ay), (ex, ey), width, ink);
                    p.circle(ax, ay, radius, ink, true);
                    p.circle(ex, ey, radius, ink, true);
                    region.x = ax.min(ex) - radius;
                    region.y = ay.min(ey) - radius;
                    region.width = (ex - ax).abs() + width;
                    region.height = (ey - ay).abs() + width;
                } else {
                    p.circle(bw / 2., bh / 2., bw / 2., ink, true)
                }
            }
            "assist" => {
                let state = |lamp: &Value| {
                    if lamp["signal"] == "tcActive" {
                        data.tc_active
                    } else {
                        data.abs_active
                    }
                };
                let priority = |l: &&Value| l["signal"] != "tcActive";
                let active = w
                    .lamps
                    .iter()
                    .filter(|l| state(l) == Some(true))
                    .min_by_key(priority);
                let idle = w
                    .lamps
                    .iter()
                    .filter(|l| l["idle"] == true && state(l) == Some(false))
                    .min_by_key(priority);
                let shown = active.or(idle).or_else(|| {
                    if scene.editing {
                        w.lamps.iter().min_by_key(priority)
                    } else {
                        None
                    }
                });
                let Some(l) = shown else { continue };
                let ink = color(&l["color"], 0xc7f464);
                let radius = bw * 0.14;
                let lit = active.is_some();
                let alpha = l["backgroundOpacity"].as_f64().unwrap_or(1.) as f32;
                let fg = if lit && alpha >= 0.5 {
                    graphics::contrast(ink)
                } else {
                    ink
                };
                p.value_scale = l["labelScale"].as_f64().unwrap_or(1.) as f32;
                if !lit {
                    p.opacity *= 0.75;
                }
                let opacity = p.opacity;
                p.opacity *= alpha;
                p.rounded(
                    0.,
                    0.,
                    bw,
                    bh,
                    radius,
                    if lit { ink } else { graphics::DARK },
                );
                p.opacity = opacity;
                if !lit && alpha > 0. && l["showBorder"] != false {
                    p.outline(bw, bh, radius, ink);
                }
                for i in 0..3 {
                    let x = bw * (0.32 + i as f32 * 0.14);
                    p.rounded(x, bh * 0.78, bw * 0.09, bh * 0.055, 1., fg);
                }
                p.text(
                    if l["signal"] == "tcActive" {
                        "TC"
                    } else {
                        "ABS"
                    },
                    0.,
                    0.,
                    bw,
                    bh * 0.91,
                    if l["signal"] == "tcActive" {
                        bw * 0.58
                    } else {
                        bw * 0.46
                    },
                    fg,
                    true,
                    true,
                )?;
            }
            "extra" => {
                let _group = p.group(sw / scale, sh / scale, p.opacity)?;
                p.opacity = 1.;
                if !widgets::draw(p, scene, w, data, sw / scale, sh / scale, insets.map(|n| n / scale))? {
                    continue;
                }
            }
            _ => continue,
        }
        regions.push(region);
    }
    Ok(regions)
}
#[cfg(feature = "desktop")]
pub fn render_preview(mut req: Request) -> Result<Preview, String> {
    if !req.scale.is_finite() || !(0.04..=8.).contains(&req.scale) {
        return Err("Invalid preview scale".into());
    }
    if req.tile {
        let [w] = req.scene.widgets.as_slice() else {
            return Err("Expected one widget".into());
        };
        // Resolve relative dimensions and cutout overlap against the whole screen once.
        let rect = geometry::bounds(w, size(&req.scene, w),
            (req.width as f32 / req.scale, req.height as f32 / req.scale), req.scene.safe);
        req.width = (rect.width * req.scale).ceil() as u32;
        req.height = (rect.height * req.scale).ceil() as u32;
        let w = &mut req.scene.widgets[0];
        w.at = Point { x: 0.5, y: 0.5 };
        if w.kind == "extra" {
            w.frame = Some(geometry::Frame { width: 1., height: 1. });
            req.scene.safe = rect.insets;
        }
    }
    if req.width == 0
        || req.height == 0
        || req.width > 8192
        || req.height > 8192
        || u64::from(req.width) * u64::from(req.height) > 16_777_216
    {
        return Err("Invalid preview dimensions".into());
    }
    let (rgba, regions) = graphics::bitmap(&req.scene, &req.data, req.width, req.height, req.scale)
        .map_err(|e| e.to_string())?;
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, req.width, req.height);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::Fast);
        enc.write_header()
            .map_err(|e| e.to_string())?
            .write_image_data(&rgba)
            .map_err(|e| e.to_string())?;
    }
    Ok(Preview {
        png: STANDARD.encode(bytes),
        width: req.width,
        height: req.height,
        regions,
    })
}

#[cfg(all(test, feature = "desktop"))]
mod tests;
