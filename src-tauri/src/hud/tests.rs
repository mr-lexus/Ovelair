use super::*;
use serde_json::json;

fn scene(value: Value) -> Scene {
    serde_json::from_value(value).unwrap()
}
fn data(tc: bool, abs: bool) -> Data {
    Data {
        tc_active: Some(tc),
        abs_active: Some(abs),
        ..Default::default()
    }
}
fn fixture() -> Scene {
    scene(
        json!({"widgets":[{"type":"assist","id":"both","at":{"x":0.5,"y":0.5},"lamps":[
        {"signal":"absActive","color":"#ffb761","size":50,"idle":false},
        {"signal":"tcActive","color":"#c7f464","size":36,"idle":false}]}]}),
    )
}
fn cockpit_keys() -> impl Iterator<Item = &'static str> {
    CATALOG
        .keys()
        .map(String::as_str)
        .filter(|key| is_cockpit(key))
}

#[test]
fn desktop_draws_race_fields_and_panels_from_android_templates() {
    let assets: Value = serde_json::from_str(include_str!(
        "../../../android/app/src/main/assets/mobile.json"
    )).unwrap();
    let templates = assets["catalog"].as_array().unwrap();
    for (demo, locale) in [("demo", "ru"), ("acDemo", "en")] {
        let frame: Data = serde_json::from_value(assets[demo].clone()).unwrap();
        for key in [
            "leaderboard", "relative", "battle", "track-info", "session-info", "weather-pro",
            "lap-history", "race-strategy", "best-sectors", "consistency", "position-change",
            "race-pace", "tyre-monitor", "fuel-per-lap", "stint-time", "pit-time", "lap-comparison",
            "dash-duel-pro", "dash-qualifying-pro", "dash-strategy", "dash-conditions", "dash-race-pro",
        ] {
            let entry = templates.iter().find(|item| item["key"] == key).unwrap();
            let hud = scene(json!({"locale":locale, "widgets":[entry["template"].clone()]}));
            let render = |data: &Data| graphics::bitmap(&hud, data, 500, 350, 1.).unwrap().0;
            let live = render(&frame);
            assert!(live != render(&Data::default()), "{key} has no live output in {demo}");
        }
    }
}

#[test]
fn cockpit_layouts_are_distinct_and_respond_to_the_shift_threshold() {
    let data = Data {
        sample: json!({"rpm":7200, "maxRpm":8000, "gear":4, "speedKmh":180}),
        ..Default::default()
    };
    let mut images = Vec::new();
    for key in cockpit_keys() {
        // A shared accent catches a missing layout that falls back to Apex.
        let render = |threshold: u8| {
            let panel = scene(json!({"widgets":[{"type":"extra","key":key,
                "at":{"x":0.5,"y":0.5},"accent":"#43f5ce","options":{"shiftAt":threshold}}]}));
            graphics::bitmap(&panel, &data, 516, 240, 1.).unwrap().0
        };
        let normal = render(96);
        assert!(normal != render(90), "{key} shift signal");
        assert!(!images.contains(&normal), "{key} duplicate layout");
        images.push(normal);
    }
}

// Compare just the changing glyphs, independent of the surrounding instrument.
fn changed_bounds(a: &[u8], b: &[u8], width: usize) -> (usize, usize, usize, usize) {
    let (mut left, mut right, mut top, mut bottom) = (width, 0, a.len() / (4 * width), 0);
    for (i, (x, y)) in a.chunks_exact(4).zip(b.chunks_exact(4)).enumerate() {
        if x != y {
            left = left.min(i % width);
            right = right.max(i % width);
            top = top.min(i / width);
            bottom = bottom.max(i / width);
        }
    }
    (left, right, top, bottom)
}

#[test]
fn cockpit_gear_stays_at_panel_center_on_every_page() {
    for key in cockpit_keys() {
        let mut panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5}}]}));
        for page in 0..COCKPIT_PAGES.len() as u8 {
            panel.page_offset = page;
            let render = |gear: i32| {
                let data = Data { sample: json!({"gear":gear}), ..Default::default() };
                graphics::bitmap(&panel, &data, 516, 240, 1.).unwrap().0
            };
            let (left, right, top, bottom) = changed_bounds(&render(1), &render(8), 516);
            assert!(left < right && top < bottom, "{key} page {page}: missing gear");
            assert!(((left + right) / 2).abs_diff(258) <= 3, "{key} page {page}: x");
            assert!(((top + bottom) / 2).abs_diff(120) <= 3, "{key} page {page}: y");
        }
    }
}

#[test]
fn cockpit_overview_shows_all_four_tyres_fuel_and_coolant_together() {
    for key in cockpit_keys() {
        let panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5}}]}));
        let render = |sample| {
            let data = Data { sample, ..Default::default() };
            graphics::bitmap(&panel, &data, 516, 240, 1.).unwrap().0
        };
        let sample = json!({
            "pressurePsi":[26.5,26.8,26.4,26.2], "tyreTempC":[87,88,84,86],
            "fuelLiters":24.6, "fuelPerLap":2.84, "coolantC":92
        });
        let full = render(sample.clone());
        for field in ["pressurePsi", "tyreTempC", "fuelLiters", "fuelPerLap", "coolantC"] {
            let wheels = sample[field].is_array();
            for i in 0..if wheels { 4 } else { 1 } {
                let mut missing = sample.clone();
                if wheels {
                    missing[field][i] = Value::Null;
                } else {
                    missing[field] = Value::Null;
                }
                assert!(full != render(missing), "{key} missing {field} {i}");
            }
        }
    }
}

#[test]
fn wheel_limits_accept_zero_and_reject_invalid_cockpit_profiles() {
    assert!(valid_cockpit_limits(&json!({})));
    assert!(valid_cockpit_limits(&json!({"lowPsi":25.5,"highPsi":0,"lowC":0,"highC":98})));
    for opts in [
        json!({"lowPsi":-1}), json!({"highPsi":51}), json!({"lowC":"50"}),
        json!({"highC":181}), json!({"lowPsi":27}), json!({"lowC":95,"highC":90}),
        json!({"rearBrakeHighC":1201}), json!({"frontBrakeLowC":-1}),
        json!({"frontBrakeLowC":600,"frontBrakeHighC":599}), json!({"rearBrakeHighC":250}),
    ] {
        assert!(!valid_cockpit_limits(&opts), "{opts}");
    }
}

fn wheel_signals(pixels: &[u8]) -> [bool; 3] {
    [graphics::BLUE, graphics::GOOD, graphics::HOT].map(|color| {
        pixels.chunks_exact(4).any(|p| p[0..3] == color.to_be_bytes()[1..])
    })
}

#[test]
fn cockpit_tyres_show_pressure_and_heat_independently_on_both_pages() {
    for key in cockpit_keys() {
        for page in [4, 2] {
            let render = |mut options: Value, sample: Value| {
                options["page"] = json!(page);
                let panel = scene(json!({"units":{"pressure":"kpa","temperature":"f"},
                    "widgets":[{"type":"extra","key":key,"at":{"x":0.5,"y":0.5},"options":options}]}));
                let data = Data { sample, ..Default::default() };
                wheel_signals(&graphics::bitmap(&panel, &data, 516, 240, 1.).unwrap().0)
            };
            let sample = json!({"pressurePsi":[25.5], "tyreTempC":[105]});
            assert_eq!(render(json!({}), sample.clone()), [true,false,true], "{key} page {page}");
            assert_eq!(render(json!({"lowPsi":25.5}), sample.clone()), [false,true,true]);
            assert_eq!(render(json!({"highC":105}), sample.clone()), [true,true,false]);
            assert_eq!(render(json!({"lowPsi":0,"highPsi":0,"lowC":0,"highC":0}), sample), [false;3]);
            assert_eq!(render(json!({}), json!({"pressurePsi":[27.2],"tyreTempC":[65]})), [true,false,true]);
        }
    }
}

#[test]
fn wheel_cells_keep_alerts_in_all_dashboard_styles() {
    let data = Data {
        sample: json!({"pressurePsi":[25.1,26,27,28],"tyreTempC":[63,70,100,103],"brakeTempC":[299,650,250,601]}),
        ..Default::default()
    };
    for key in ["pressure", "tyre-temp", "brake-temp"] {
        for style in ["theme","lcd","sport","gt","stealth"] {
            let panel = scene(json!({"widgets":[{"type":"extra","key":"dash-custom",
                "at":{"x":0.5,"y":0.5},"options":{"panelStyle":style},"dashboard":{"columns":1,
                "cells":[{"key":key,"column":1,"row":1,"width":1,"height":1,"options":{}}]}}]}));
            let (pixels, _) = graphics::bitmap(&panel, &data, 240, 180, 1.).unwrap();
            assert_eq!(wheel_signals(&pixels), [true;3], "{key} {style}");
        }
    }
}

#[test]
fn brake_colours_use_the_correct_axle_and_only_temperature_readouts() {
    for key in cockpit_keys() {
        let render = |mut options: Value, brakes: Value| {
            options["page"] = json!(1);
            let scene = scene(json!({"units":{"temperature":"f"},"widgets":[{"type":"extra",
                "key":key,"at":{"x":0.5,"y":0.5},"options":options}]}));
            let data = Data {
                sample: json!({"brakeTempC":brakes, "discMm":[28,28,30,30], "padMm":[23,24,24,22]}),
                ..Default::default()
            };
            graphics::bitmap(&scene, &data, 516, 240, 1.).unwrap().0
        };
        let limits = json!({"frontBrakeLowC":450,"frontBrakeHighC":700,
                            "rearBrakeLowC":200,"rearBrakeHighC":350,"highC":80});
        for i in 0..4 {
            let mut temperatures = json!([null,null,null,null]);
            temperatures[i] = json!(400);
            let expected = if i < 2 { [true,false,false] } else { [false,false,true] };
            assert_eq!(wheel_signals(&render(limits.clone(), temperatures)), expected, "{key} {i}");
        }
        let edges = render(limits.clone(), json!([450,700,200,350]));
        assert_eq!(wheel_signals(&edges), [false,true,false], "{key}");
        let disabled = json!({"frontBrakeLowC":0,"frontBrakeHighC":0,"rearBrakeLowC":0,"rearBrakeHighC":0});
        let plain = render(disabled, json!([450,700,200,350]));
        assert_eq!(wheel_signals(&plain), [false;3]);
        if key == "dash-thermal" {
            // The right side displays disc and pad thickness, not temperature.
            for (a, b) in edges.chunks_exact(516*4).zip(plain.chunks_exact(516*4)) {
                assert_eq!(&a[346*4..], &b[346*4..]);
            }
        }
    }
}

#[test]
fn legacy_brake_cell_limits_do_not_leak_into_cockpits() {
    let opts = json!({"highC":540});
    assert_eq!(wheel_limits("brake-temp", 0, &opts, true), Some([300.,540.]));
    assert_eq!(wheel_limits("brake-temp", 2, &opts, true), Some([250.,540.]));
    assert_eq!(wheel_limits("brake-temp", 0, &opts, false), Some([300.,650.]));
    assert_eq!(wheel_limits("brake-temp", 2, &opts, false), Some([250.,600.]));
}

#[test]
fn race_sidebars_keep_live_data_on_every_page() {
    for (key, x, sample) in [
        ("dash-duel", 12, json!({"throttle":0.8})),
        ("dash-duel", 12, json!({"brake":0.6})),
        ("dash-duel", 12, json!({"clutch":0.4})),
        ("dash-duel", 12, json!({"steering":-0.7})),
        ("dash-stint", 346, json!({"coolantC":90})),
        ("dash-stint", 346, json!({"discMm":[28.5,29.3,30.1,29.9]})),
        ("dash-thermal", 12, json!({"brakeTempC":[502,null,421,448]})),
    ] {
        let mut panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5}}]}));
        let sidebar = |scene: &Scene, data: &Data| {
            let (rgba, _) = graphics::bitmap(scene, data, 516, 240, 1.).unwrap();
            rgba.chunks_exact(516 * 4)
                .skip(12)
                .take(190)
                .flat_map(|row| row[x * 4..(x + 158) * 4].iter().copied())
                .collect::<Vec<_>>()
        };
        let data = Data { sample, ..Default::default() };
        let live = sidebar(&panel, &data);
        assert!(live != sidebar(&panel, &Data::default()), "{key} missing telemetry");
        for offset in 1..COCKPIT_PAGES.len() as u8 {
            panel.page_offset = offset;
            assert!(live == sidebar(&panel, &data), "{key} offset {offset}");
        }
    }
}

#[test]
fn cockpit_border_follows_enabled_interventions_only() {
    let green = [0x45, 0xf4, 0x9f, 255];
    let amber = [0xff, 0xbf, 0x4b, 255];
    for key in cockpit_keys() {
        let render = |options: Value, signals: Data| {
            let panel = scene(json!({"widgets":[{"type":"extra","key":key,
                "at":{"x":0.5,"y":0.5},"options":options}]}));
            let (pixels, _) = graphics::bitmap(&panel, &signals, 516, 240, 1.).unwrap();
            [1, 514].map(|x| {
                let i = (120 * 516 + x) * 4;
                <[u8; 4]>::try_from(&pixels[i..i+4]).unwrap()
            })
        };
        let both = || json!({"tcBorder":true, "absBorder":true});
        let idle = render(json!({}), data(false, false));
        assert_eq!(render(json!({}), data(true, true)), idle);
        assert_eq!(render(both(), Data::default()), idle);
        assert_eq!(render(both(), data(false, false)), idle);
        assert_eq!(render(both(), data(true, false)), [green; 2]);
        assert_eq!(render(both(), data(false, true)), [amber; 2]);
        assert_eq!(render(both(), data(true, true)), [green; 2]);
        assert_eq!(render(json!({"tcBorder":true}), data(true, true)), [green; 2]);
        assert_eq!(render(json!({"absBorder":true}), data(true, true)), [amber; 2]);
        let custom = || json!({
            "tcBorder":true, "tcBorderColor":"#41E4FF",
            "absBorder":true, "absBorderColor":"#f52b83"
        });
        let cyan = [0x41, 0xe4, 0xff, 255];
        let pink = [0xf5, 0x2b, 0x83, 255];
        assert_eq!(render(custom(), data(false, false)), idle);
        assert_eq!(render(custom(), data(true, false)), [cyan; 2]);
        assert_eq!(render(custom(), data(false, true)), [pink; 2]);
        assert_eq!(render(custom(), data(true, true)), [cyan; 2]);
        assert_eq!(render(json!({"tcBorderColor":"#41E4FF"}), data(true, false)), idle);
    }
}
#[test]
fn cockpit_border_has_one_color_and_width_on_all_four_edges() {
    for key in cockpit_keys() {
        let render = |width: Option<usize>, mut signals: Data| {
            let mut options = json!({"tcBorder":true, "absBorder":true});
            if let Some(width) = width {
                options["assistBorderWidth"] = json!(width);
            }
            let panel = scene(json!({"widgets":[{"type":"extra","key":key,
                "at":{"x":0.5,"y":0.5},"options":options}]}));
            signals.sample = json!({"rpm":8000, "maxRpm":8000, "pitLimiter":true});
            graphics::bitmap(&panel, &signals, 516, 240, 1.).unwrap().0
        };
        let default = render(None, data(true, false));
        assert!(render(Some(3), data(true, false)) == default);
        let idle = render(None, data(false, false));
        let wide_idle = render(Some(8), data(false, false));
        let green = [0x45, 0xf4, 0x9f, 255];
        let amber = [0xff, 0xbf, 0x4b, 255];
        for (width, signals, color) in [
            (1, data(true, false), green),
            (3, data(false, true), amber),
            (8, data(true, false), green),
            (8, data(false, true), amber),
            (8, data(true, true), green),
        ] {
            let pixels = render(Some(width), signals);
            let pixel = |x: usize, y: usize| {
                let i = (y * 516 + x) * 4;
                &pixels[i..i + 4]
            };
            // Exclude the 13 px rounded corners. Check every straight edge, including under PIT.
            for y in 13..227 {
                for x in 0..width {
                    assert_eq!(pixel(x, y), color, "{key} left at {y}");
                    assert_eq!(pixel(515 - x, y), color, "{key} right at {y}");
                }
                assert_ne!(pixel(width, y), color);
                assert_ne!(pixel(515 - width, y), color);
            }
            for x in 13..503 {
                for y in 0..width {
                    assert_eq!(pixel(x, y), color, "{key} top at {x}");
                    assert_eq!(pixel(x, 239 - y), color, "{key} bottom at {x}");
                }
            }
            for y in 40..207 {
                let inner = (y * 516 + 10) * 4..(y * 516 + 506) * 4;
                assert!(pixels[inner.clone()] == default[inner], "{key} row {y}");
            }
        }
        for y in [0, 239] {
            let edge = y * 516 * 4..(y + 1) * 516 * 4;
            assert!(idle[edge.clone()] == wide_idle[edge]);
        }
    }
}
#[test]
fn cockpit_pages_change_telemetry_and_keep_the_same_bounds() {
    for key in cockpit_keys() {
        let mut scene = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5},"options":{"page":1}}]}));
        let mut images = Vec::new();
        for offset in 0..COCKPIT_PAGES.len() as u8 {
            scene.page_offset = offset;
            let (pixels, bounds) = graphics::bitmap(&scene, &Data::default(), 516, 240, 1.).unwrap();
            assert_eq!((bounds[0].width, bounds[0].height), (516., 240.));
            let race = Data {
                sample: json!({
                    "position":5, "lap":4, "validLap":false, "sector":2, "progress":0.7,
                    "bestLapMs":85000, "currentLapMs":26900, "lastLapMs":88000, "deltaMs":-700,
                    "gapAheadMs":1300, "gapBehindMs":1550, "sessionMs":120000, "mandatoryPits":1,
                    "flag":"Жёлтый флаг", "roadTempC":32, "grip":"Оптимально", "rain":"Сухо",
                    "strategyTyreSet":3
                }),
                ..Default::default()
            };
            let (other, _) = graphics::bitmap(&scene, &race, 516, 240, 1.).unwrap();
            assert!(pixels == other, "{key} page offset {offset} shows race data");
            let sample = match offset {
                0 => json!({"padMm":[24.5,null,null,null]}),
                1 => json!({"pressurePsi":[26.5,null,null,null]}),
                2 => json!({"fuelLiters":12.3}),
                3 => json!({"fuelPerLap":2.84}),
                _ => json!({"slipRatio":[0.05,null,null,null]}),
            };
            let data = Data { sample, ..Default::default() };
            let (live, _) = graphics::bitmap(&scene, &data, 516, 240, 1.).unwrap();
            assert!(pixels != live, "{key} page offset {offset}");
            assert!(!images.contains(&pixels));
            images.push(pixels);
        }
    }
}
#[test]
fn combined_lamp_keeps_size_and_gives_tc_priority() {
    let scene = fixture();
    let mut previous = None;
    for (tc, abs, c) in [
        (true, false, [199, 244, 100, 255]),
        (false, true, [255, 183, 97, 255]),
        (true, true, [199, 244, 100, 255]),
    ] {
        let (rgba, regions) = graphics::bitmap(&scene, &data(tc, abs), 160, 120, 1.).unwrap();
        let r = &regions[0];
        assert_eq!(r.width, r.height);
        assert_eq!(r.width, 63.);
        let xy = (r.x, r.y);
        if let Some(prev) = previous {
            assert_eq!(xy, prev);
        }
        previous = Some(xy);
        let index = ((r.y as usize + 6) * 160 + r.x as usize + 6) * 4;
        assert_eq!(&rgba[index..index + 4], &c);
        assert!(rgba[0..4].iter().all(|v| *v == 0));
    }
    let (rgba, r) = graphics::bitmap(&scene, &data(false, false), 160, 120, 1.).unwrap();
    assert!(r.is_empty() && rgba.iter().all(|v| *v == 0));
}
#[test]
fn rpm_stays_centered_with_optional_units_and_strip() {
    for (style, columns, rpm, units, strip, assists) in [
        ("lcd", 3, 8888, true, true, false),
        ("lcd", 3, 18888, true, false, false),
        ("lcd", 1, 8888, false, false, false),
        ("theme", 3, 8888, true, true, false),
        ("theme", 3, 8888, false, false, true),
        ("theme", 1, 8888, false, true, true),
    ] {
        let render = |ink: &str| {
            let panel = scene(json!({"widgets":[{"type":"extra","key":"dash-custom",
                "at":{"x":0.5,"y":0.5},"options":{"panelStyle":style,"showTitle":false},
                "dashboard":{"columns":columns,"cells":[
                    {"key":"rpm","column":1,"row":1,"width":columns,"height":1,
                     "options":{"showTitle":false,"valueColor":ink,"showUnits":units,
                                "showScale":strip,"showAssists":assists}}
                ]}}]}));
            let data = Data { sample: json!({"rpm":rpm,"maxRpm":22000}), ..Default::default() };
            graphics::bitmap(&panel, &data, 400, 180, 1.).unwrap().0
        };
        let (left, right, top, bottom) = changed_bounds(&render("#ffffff"), &render("#000000"), 400);
        assert!(left < right && top < bottom, "{style} {rpm}: missing reading");
        assert!((left + right + 1).abs_diff(400) <= 3, "{style} {rpm}: x {left}..{right}");
        if !strip {
            assert!((top + bottom + 1).abs_diff(180) <= 4, "{style} {rpm}: y {top}..{bottom}");
        }
    }
}

#[test]
fn rpm_lamps_show_independent_interventions_in_wide_and_narrow_cells() {
    for columns in [1, 3] {
        let panel = scene(json!({"widgets":[{"type":"extra","key":"dash-gt-pro",
        "at":{"x":0.5,"y":0.5},"dashboard":{"columns":columns,"cells":[
            {"key":"rpm","column":1,"row":1,"width":columns,"height":1,
             "options":{"showTitle":false,"showAssists":true}}
        ]}}]}));
        let render = |tc, abs| {
            let data = Data {
                tc_active: tc,
                abs_active: abs,
                sample: json!({"rpm":7000,"maxRpm":8000,"tcLevel":4,"absLevel":3}),
                ..Default::default()
            };
            graphics::bitmap(&panel, &data, 400, 180, 1.).unwrap().0
        };
        let idle = render(Some(false), Some(false));
        assert_ne!(idle, render(None, None));
        for (tc, abs) in [(false, false), (true, false), (false, true), (true, true)] {
            let pixels = render(Some(tc), Some(abs));
            for (side, color, active) in [(0, graphics::GOOD, tc), (1, graphics::WARN, abs)] {
                let rgb = color.to_be_bytes();
                let count = pixels
                    .chunks_exact(400 * 4)
                    .flat_map(|row| row[side * 800..(side + 1) * 800].chunks_exact(4))
                    .filter(|pixel| pixel[..3] == rgb[1..])
                    .count();
                assert_eq!(
                    count > 0,
                    active,
                    "{columns} columns, TC={tc}, ABS={abs}, side={side}"
                );
            }
        }
    }
}

#[test]
fn ac_brake_cells_select_independent_session_and_lap_peaks() {
    let render = |part, session, lap| {
        let panel = scene(json!({"widgets":[{"type":"extra","key":"brake-life",
            "at":{"x":0.5,"y":0.5},"options":{"part":part}}]}));
        let data = Data {
            sample: json!({"ac":{"peakBrakeC":[session,null,null,null], "lapPeakBrakeC":[lap,null,null,null]}}),
            ..Default::default()
        };
        graphics::bitmap(&panel, &data, 160, 120, 1.).unwrap().0
    };
    assert!(render("pads", 540, 280) == render("pads", 540, 310));
    assert!(render("discs", 540, 280) != render("discs", 540, 310));
    assert!(render("discs", 540, 280) == render("discs", 600, 280));
}

#[test]
fn high_rev_dials_move_above_twelve_thousand_and_keep_the_shift_zone() {
    for key in ["tach-dial", "dash-strada"] {
        let panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5},"options":{"showReading":false}}]}));
        let render = |rpm| {
            let data = Data { sample: json!({"maxRpm":18000,"rpm":rpm}), ..Default::default() };
            let pixels = graphics::bitmap(&panel, &data, 516, 240, 1.).unwrap().0;
            // Exclude the digital readouts and the top shift lights.
            pixels[55 * 516 * 4..175 * 516 * 4].to_vec()
        };
        assert!(render(13000) != render(15000), "{key} needle stuck at 12000");
    }
}

#[test]
fn standalone_wheel_thresholds_match_the_displayed_precision() {
    for (key, field, options, exact, raw) in [
        ("pressure", "pressurePsi", json!({"lowPsi":26.4}), 26.4, 26.4f32 as f64),
        ("tyre-temp", "tyreTempC", json!({"highC":90}), 90., 90.01),
        ("brake-temp", "brakeTempC", json!({"highC":550}), 550., 550.1),
    ] {
        let panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5},"options":options}]}));
        let render = |value| {
            let data = Data { sample: json!({(field):[value,null,null,null]}), ..Default::default() };
            graphics::bitmap(&panel, &data, 160, 120, 1.).unwrap().0
        };
        assert!(render(exact) == render(raw), "{key} false alarm");
    }
}

#[test]
fn original_ac_widgets_and_cockpits_use_their_own_readings() {
    let ac = json!({
        "ac":{"peakBrakeC":[350,400,250,280], "compound":"Hard (H)", "stintLap":6,
              "tcLimitPct":8, "absLimitPct":12, "engineBrake":2, "brakeBiasPct":57,
              "gripPct":97, "windMs":2.5},
        "airTempC":23, "fuelPerLap":2.4, "pressurePsi":[27.1,26.7,27.3,26.9],
        "slipRatio":[0.05,0.07,0.02,0.04]
    });
    let pages = ["/slipRatio", "/ac/peakBrakeC", "/pressurePsi", "/fuelPerLap", "/airTempC"];
    assert_eq!(pages.len(), COCKPIT_PAGES.len());
    let cockpits = cockpit_keys().flat_map(|key| {
        pages.into_iter().enumerate().map(move |(page, field)| (key, page, field))
    });
    for (key, page, field) in [
        ("electronics", 0, "/ac/tcLimitPct"), ("tyre-sets", 0, "/ac/compound"),
        ("coolant", 0, "/airTempC"), ("brake-life", 0, "/ac/peakBrakeC"),
        ("conditions", 0, "/ac/gripPct"),
    ].into_iter().chain(cockpits) {
        let panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5},"options":{"page":page}}]}));
        let render = |sample| {
            let data = Data { sample, ..Default::default() };
            graphics::bitmap(&panel, &data, 516, 240, 1.).unwrap().0
        };
        let mut missing = ac.clone();
        *missing.pointer_mut(field).unwrap() = Value::Null;
        assert!(render(ac.clone()) != render(missing), "{key} page {page} ignores {field}");
    }
}
#[test]
fn all_catalog_widgets_render_opaque_content_in_both_themes_and_languages() {
    let src = Data::default();
    for key in CATALOG
        .keys()
        .filter(|k| !matches!(k.as_str(), "assist" | "markers" | "gates" | "grid"))
    {
        let mut w =
            json!({"id":"item","type":"extra","key":key,"at":{"x":0.5,"y":0.5},"options":{}});
        if key.starts_with("dash-") {
            w["dashboard"] = json!({"columns":2,"cells":[{"key":"speed","column":1,"row":1,"width":2,"height":1,"options":{}}]});
        }
        for (locale, theme) in [("ru", "classic"), ("en", "gt90")] {
            let scene = scene(json!({"widgets":[w],"editing":true,"locale":locale,"theme":theme}));
            let width = if key == "understeer" { 960 } else { 320 };
            let (rgba, r) = graphics::bitmap(&scene, &src, width, 200, 1.).unwrap();
            assert_eq!(r.len(), 1, "{key}");
            assert!(rgba.chunks_exact(4).any(|p| p[3] > 200), "{key}");
        }
    }
}
#[test]
fn dashboard_cell_title_changes_pixels_and_draft_does_not_change_live_scene() {
    let w = json!({"key":"dash-custom","type":"extra","at":{"x":0.5,"y":0.5},"dashboard":{"columns":2,"cells":[
        {"key":"rpm","column":1,"row":1,"width":2,"height":1,"options":{"showTitle":false}}]}});
    let live = scene(json!({"widgets":[w]}));
    let mut draft = live.clone();
    draft.widgets[0].dashboard.as_mut().unwrap().cells[0].options["showTitle"] = json!(true);
    let render = |s| {
        graphics::bitmap(s, &Data::default(), 320, 180, 1.)
            .unwrap()
            .0
    };
    assert_ne!(render(&live), render(&draft));
    assert_eq!(render(&live), render(&live));
}
#[test]
fn saved_guides_preserve_fractional_coordinates_at_all_target_sizes() {
    let scene = scene(
        json!({"widgets":[{"type":"guide","id":"g","at":{"x":0.37,"y":0.58},"color":"#ffffff","opacity":1.0}]}),
    );
    for (w, h, dpi) in [
        (1920, 1080, 1.),
        (1920, 1080, 1.5),
        (3440, 1440, 1.),
        (3440, 1440, 1.5),
    ] {
        let (rgba, r) = graphics::bitmap(&scene, &Data::default(), w, h, dpi).unwrap();
        let cx = (w as f32 * 0.37).round() as usize;
        let cy = (h as f32 * 0.58).round() as usize;
        assert!((r[0].at.x * dpi - cx as f32).abs() <= 1.);
        assert!((r[0].at.y * dpi - cy as f32).abs() <= 1.);
        assert_eq!(rgba[(cy * w as usize + cx) * 4 + 3], 255);
    }
}

#[test]
fn widget_opacity_applies_to_the_composited_tile() {
    let opaque = scene(json!({"widgets":[{"type":"extra","key":"speed","at":{"x":0.5,"y":0.5}}]}));
    let mut faded = opaque.clone();
    faded.widgets[0].opacity = Some(0.5);
    let render = |s| {
        graphics::bitmap(s, &Data::default(), 160, 120, 1.)
            .unwrap()
            .0
    };
    let full = render(&opaque);
    let half = render(&faded);
    assert!(full.chunks_exact(4).any(|p| p[3] == 255));
    for (a, b) in full.chunks_exact(4).zip(half.chunks_exact(4)) {
        assert!((a[3] as i16 - 2 * b[3] as i16).abs() <= 2);
    }
}

#[test]
fn radar_has_transparent_corners_and_separate_fill_and_traffic() {
    let data = Data {
        sample: json!({"radar":[{"x":10,"y":0},{"x":4,"y":5}]}),
        ..Default::default()
    };
    let render = |options, opacity| {
        let scene = scene(json!({"widgets":[{"type":"extra","key":"radar",
            "accent":"#00ff00","at":{"x":0.5,"y":0.5},"options":options,"opacity":opacity}]}));
        graphics::bitmap(&scene, &data, 156, 150, 1.).unwrap()
    };
    let pixel = |frame: &[u8], x: usize, y: usize| {
        let start = (y * 156 + x) * 4;
        <[u8; 4]>::try_from(&frame[start..start + 4]).unwrap()
    };
    let (default, bounds) = render(json!({}), 1.);
    assert_eq!(bounds[0].height, 150.);
    assert_eq!(pixel(&default, 4, 4)[3], 0);
    assert_eq!(pixel(&default, 1, 72)[3], 0);
    assert!((63..=65).contains(&pixel(&default, 93, 87)[3]));
    assert_eq!(pixel(&default, 78, 76), [0, 255, 0, 255]);
    assert_eq!(pixel(&default, 108, 72), [246, 248, 252, 255]);
    let (clear, _) = render(json!({"showInner":false,"opponentColor":"#123456"}), 1.);
    assert_eq!(pixel(&clear, 93, 87)[3], 0);
    assert_eq!(pixel(&clear, 108, 72), [18, 52, 86, 255]);
    assert_eq!(pixel(&clear, 90, 57), [255, 98, 115, 255]);
    let (background, _) = render(
        json!({"showBackground":true,"backgroundColor":"#1100aa",
        "backgroundOpacity":1,"innerOpacity":0}),
        1.,
    );
    assert_eq!(pixel(&background, 12, 12), [17, 0, 170, 255]);
    assert_eq!(pixel(&background, 93, 87), [17, 0, 170, 255]);
    let (faded, _) = render(json!({"innerOpacity":0.5}), 0.5);
    assert!((63..=65).contains(&pixel(&faded, 93, 87)[3]));
    assert!((127..=129).contains(&pixel(&faded, 78, 76)[3]));
    let (_, fitted) = render(json!({"showTitle":true,"labels":true}), 1.);
    assert_eq!(fitted[0].height, 150.);
    let titled_scene = scene(json!({"widgets":[{"type":"extra","key":"radar",
        "at":{"x":0.5,"y":0.5},"options":{"showTitle":true,"labels":true}}]}));
    let (_, titled) = graphics::bitmap(&titled_scene, &data, 156, 166, 1.).unwrap();
    assert_eq!(titled[0].height, 166.);
}

#[test]
fn transparent_dashboard_preserves_cell_overrides_and_does_not_bleed_into_siblings() {
    let panel = scene(json!({"widgets":[{"type":"extra","key":"dash-custom",
    "options":{"showBackground":false,"showTitle":false,"panelStyle":"sport"},
    "dashboard":{"columns":2,"cells":[
        {"key":"gear","column":1,"row":1,"width":1,"height":1,
         "options":{"showBackground":false,"showTitle":false,"valueScale":0.75}},
        {"key":"gear","column":2,"row":1,"width":1,"height":1,
         "options":{"showTitle":false,"backgroundColor":"#4f2dc7","valueScale":1.5}}
    ]}}]}));
    let data = Data {
        sample: json!({"gear":4}),
        ..Default::default()
    };
    let (rgba, _) = graphics::bitmap(&panel, &data, 248, 58, 1.).unwrap();
    let pixel = |x: usize, y: usize| &rgba[(y * 248 + x) * 4..(y * 248 + x) * 4 + 4];
    assert_eq!(pixel(1, 1)[3], 0);
    assert_eq!(pixel(16, 16)[3], 0);
    assert_eq!(pixel(142, 16), [79, 45, 199, 255]);
    assert!(
        rgba.chunks_exact(248 * 4)
            .any(|r| r[..118 * 4].chunks_exact(4).any(|p| p[3] == 255))
    );
}

#[test]
fn transparent_inner_tiles_keep_warning_colors_and_independent_text_sizes() {
    let data = Data {
        sample: json!({"pressurePsi":[31.1,26.8,24.8,26.3]}),
        ..Default::default()
    };
    let render = |values, labels| {
        let scene = scene(
            json!({"widgets":[{"type":"extra","key":"pressure","at":{"x":0.5,"y":0.5},
            "options":{"showBackground":false,"showInner":false,"highPsi":29,"lowPsi":25,
                       "valueScale":values,"labelScale":labels,"valueColor":"#33ee55","labelColor":"#fefedd"}}]}),
        );
        graphics::bitmap(&scene, &data, 149, 104, 1.).unwrap().0
    };
    let large = render(1.5, 1.5);
    for c in [graphics::WARN, graphics::BLUE, 0x33ee55] {
        assert!(
            large
                .chunks_exact(4)
                .any(|p| p[0..3] == c.to_be_bytes()[1..])
        );
    }
    // Neither the hot nor the cold wheel should bring back its tile.
    for y in [27, 65] {
        assert_eq!(large[(149 * y + 10) * 4 + 3], 0);
    }
    let title = 149 * 16 * 4;
    let small_values = render(0.75, 1.5);
    assert_eq!(&large[..title], &small_values[..title]);
    assert_ne!(&large[title..], &small_values[title..]);
    assert_ne!(&large[..title], &render(1.5, 0.75)[..title]);
}

#[test]
fn appearance_validation_accepts_legacy_profiles_and_bounds_new_values() {
    for opts in [
        json!({}),
        json!({"showTitle":false,"backgroundOpacity":0,"innerColor":"#abcdef","labelScale":1.5}),
    ] {
        assert!(valid_appearance(&json!({"key":"radar","options":opts})));
    }
    for opts in [
        json!({"showInner":1}),
        json!({"valueScale":0.74}),
        json!({"innerColor":"red"}),
        json!({"backgroundOpacity":1.01}),
    ] {
        assert!(!valid_appearance(&json!({"key":"radar","options":opts})));
    }
    assert!(valid_appearance(
        &json!({"key":"example.addon","options":{"labelScale":12}})
    ));
}

#[test]
fn dashboard_styles_change_pixels_without_changing_geometry() {
    let mut panel = scene(
        json!({"theme":"gt90","widgets":[{"type":"extra","key":"dash-gt",
        "at":{"x":0.5,"y":0.5},"options":{},"dashboard":{"columns":2,"cells":[
            {"key":"gear","column":1,"row":1,"width":1,"height":1,"options":{}},
            {"key":"speed","column":2,"row":1,"width":1,"height":1,"options":{}}
        ]}}]}),
    );
    let mut frames = Vec::new();
    for style in ["theme", "gt", "sport", "lcd", "stealth"] {
        panel.widgets[0].options["panelStyle"] = json!(style);
        let sample = Data {
            sample: json!({"speedKmh":191,"gear":5}),
            ..Default::default()
        };
        let (pixels, bounds) = graphics::bitmap(&panel, &sample, 360, 180, 1.).unwrap();
        assert_eq!(bounds[0].width, 248.);
        assert!(!frames.contains(&pixels), "{style}");
        frames.push(pixels);
    }
}

#[test]
fn understeer_lights_are_symmetric_progressive_and_transparent_in_the_middle() {
    let render = |key: &str, value: Value, start| {
        let panel = scene(json!({"widgets":[{"type":"extra","key":key,
            "at":{"x":0.5,"y":0.5},"options":{"span":320,"slipStart":start}}]}));
        let data = Data { sample: json!({"excessSteeringPct":value}), ..Default::default() };
        graphics::bitmap(&panel, &data, 320, 240, 1.).unwrap().0
    };
    for value in [Value::Null, json!(0), json!(24)] {
        assert!(render("understeer", value, 25).iter().all(|v| *v == 0));
    }
    assert!(render("understeer", json!(39), 40).iter().all(|v| *v == 0));
    let mut previous = (0, 0, 255);
    for value in [25, 50, 75, 100] {
        let pixels = render("understeer", json!(value), 25);
        let at = |x: usize, y: usize| {
            let i = (320 * y + x) * 4;
            &pixels[i..i+4]
        };
        let left = at(4, 120);
        assert_eq!(left, at(315, 120));
        assert!((0..240).all(|y| (80..240).all(|x| at(x, y)[3] == 0)));
        let length = (0..240).filter(|y| at(4, *y)[3] > 50).count();
        assert!(length > previous.0 && left[3] > previous.1 && left[1] < previous.2);
        previous = (length, left[3], left[1]);
    }
    let gauge = |v, start| render("steering-force", v, start);
    assert!(gauge(Value::Null, 25) != gauge(json!(0), 25));
    assert!(gauge(json!(50), 25) != gauge(json!(50), 55));
    assert!(gauge(json!(100), 25) != gauge(json!(50), 25));
}

#[test]
fn instruments_handle_missing_and_boundary_values() {
    let render = |key: &str, sample| {
        let scene = scene(
            json!({"widgets":[{"type":"extra","key":key,"at":{"x":0.5,"y":0.5},"options":{}}]}),
        );
        graphics::bitmap(
            &scene,
            &Data {
                sample,
                ..Default::default()
            },
            320,
            200,
            1.,
        )
        .unwrap()
        .0
    };
    for (key, sample) in [
        ("speed-dial", json!({"speedKmh":390})),
        ("tach-dial", json!({"rpm":8200,"maxRpm":8200})),
        ("shift-lights", json!({"rpm":7790,"maxRpm":8200})),
        ("control-pad", json!({"throttle":1,"brake":1,"steering":-1})),
        (
            "lap-forecast",
            json!({"bestLapMs":91000,"deltaMs":-250,"validLap":true}),
        ),
        ("intervals", json!({"gapAheadMs":9000,"gapBehindMs":null})),
    ] {
        assert_ne!(render(key, sample), render(key, Value::Null), "{key}");
    }
    assert!(
        render(
            "lap-forecast",
            json!({"bestLapMs":91000,"deltaMs":200,"validLap":false})
        ) == render("lap-forecast", Value::Null)
    );
    assert!(
        render("shift-lights", json!({"rpm":12,"maxRpm":0})) == render("shift-lights", Value::Null)
    );
    assert!(render("gear", json!({"gear":0})) != render("gear", json!({"gear":-1})));
}
