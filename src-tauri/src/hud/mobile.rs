use crate::{Data, Region, Scene, graphics::Painter};
use serde_json::Value;

/// State owned by one Android view. Shared widgets run here, on the device.
pub struct Display {
    painter: Painter,
    scene: Scene,
    regions: Vec<Region>,
}

impl Display {
    pub fn new(widths: [f32; 32]) -> Self {
        Self {
            painter: Painter::new(widths),
            scene: Scene::default(),
            regions: Vec::new(),
        }
    }

    pub fn configure(&mut self, profile: &Value, editing: bool, page: u8) -> Result<(), String> {
        let mut scene = Scene::profile_scene(
            profile,
            "",
            1.,
            profile["locale"].as_str().unwrap_or("ru"),
            editing,
        )?;
        scene.mobile = true;
        scene.page_offset = page;
        scene.page_offsets = serde_json::from_value(profile["pageOffsets"].clone()).unwrap_or_default();
        scene.safe = serde_json::from_value(profile["safe"].clone()).unwrap_or_default();
        self.scene = scene;
        Ok(())
    }

    pub fn render(&mut self, data: &Data, width: f32, height: f32, output: &mut [u8]) -> usize {
        self.painter.reset();
        self.regions = crate::draw(&mut self.painter, &self.scene, data, width, height).unwrap();
        self.painter.copy(output)
    }

    pub fn regions(&self) -> &[Region] {
        &self.regions
    }
}

// cargo test --manifest-path src-tauri/Cargo.toml -p hud-core --release mobile_frame_cost -- --ignored --nocapture
// Measures Rust command generation and the buffer copy, excluding JNI, Canvas and transport.
#[cfg(test)]
#[test]
#[ignore = "host microbenchmark, run explicitly in release mode"]
fn mobile_frame_cost() {
    use std::{hint::black_box, time::Instant};

    let assets: Value = serde_json::from_str(include_str!(
        "../../../android/app/src/main/assets/mobile.json"
    ))
    .unwrap();
    let mut profile: Value =
        serde_json::from_str(include_str!("../../../src/mobile-default.json")).unwrap();
    let mut data: Data = serde_json::from_value(assets["demo"].clone()).unwrap();
    let mut display = Display::new([0.55; 32]);
    let mut output = vec![0u8; 128 * 1024];
    for (label, fields, scope) in [
        ("default", &[][..], ""),
        ("leaderboard 5/30 + lap history", &["leaderboard", "lap-history"][..], "around"),
        ("leaderboard 30/30 + lap history", &["leaderboard", "lap-history"][..], "all"),
        ("cockpit + radar + map + 12s inputs", &["dash-thermal", "radar", "map", "inputs"][..], ""),
    ] {
        if !fields.is_empty() {
            let mut widgets = Vec::new();
            for &key in fields {
                let entry = assets["catalog"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|e| e["key"] == key)
                    .unwrap();
                let mut widget = entry["template"].clone();
                if key == "inputs" {
                    widget["options"]["seconds"] = 12.into();
                    widget["options"]["clutch"] = true.into();
                }
                if key == "leaderboard" {
                    widget["options"]["scope"] = scope.into();
                    let rows = data.sample["race"]["standings"].as_array_mut().unwrap();
                    for n in rows.len()+1..=30 {
                        let mut row = rows[1].clone();
                        row["id"] = n.into();
                        row["position"] = n.into();
                        row["number"] = (100+n).into();
                        row["name"] = format!("Driver {n}").into();
                        row["gapMs"] = (n*980).into();
                        rows.push(row);
                    }
                }
                widgets.push(widget);
            }
            profile["layouts"]["default"]["extras"] = Value::Array(widgets);
        }
        if fields.contains(&"inputs") {
            data.history = (0..=300)
                .map(|i| crate::Probe {
                    time: i * 40,
                    throttle: Some((i % 50) as f64 / 50.),
                    brake: Some((i % 30) as f64 / 30.),
                    clutch: Some(0.),
                    tc: i % 55 == 0,
                    abs: i % 47 == 0,
                })
                .collect();
        }
        display.configure(&profile, false, 0).unwrap();
        let mut frame = || {
            let n = display.render(black_box(&data), 960., 432., black_box(&mut output));
            black_box(&output[..n]);
            n
        };
        let bytes = frame();
        for _ in 0..256 {
            frame();
        }
        let mut times = Vec::with_capacity(10_000);
        for _ in 0..10_000 {
            let start = Instant::now();
            frame();
            times.push(start.elapsed().as_nanos());
        }
        times.sort_unstable();
        println!(
            "{label}: {bytes} bytes, p50 {} ns, p95 {} ns, p99 {} ns",
            times[5000], times[9500], times[9900]
        );
    }
}
