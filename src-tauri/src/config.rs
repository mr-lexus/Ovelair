use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
    sync::Mutex,
};
#[derive(Clone, Serialize)]
pub struct Saved {
    pub revision: u64,
    pub config: Option<Value>,
}
pub struct Store {
    path: PathBuf,
    state: Mutex<Result<Stored, String>>,
}

struct Stored {
    saved: Saved,
    legacy_bytes: Option<Vec<u8>>,
}

pub const DEFAULT_KEY: &str = "Ctrl+Shift+F10";
pub const DEFAULT_VISIBILITY_KEY: &str = "Ctrl+Shift+F9";
pub const FALLBACK_VISIBILITY_KEY: &str = "Ctrl+Shift+F8";

impl Store {
    pub fn open(path: PathBuf) -> Self {
        let load = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
                .map_err(|e| format!("Ошибка JSON профиля: {e}"))
                .and_then(|v| {
                    validate(&v)?;
                    Ok(Stored {
                        legacy_bytes: (v["version"] == 1).then_some(bytes),
                        saved: Saved {
                            revision: 0,
                            config: Some(v),
                        },
                    })
                }),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Stored {
                saved: Saved {
                    revision: 0,
                    config: None,
                },
                legacy_bytes: None,
            }),
            Err(e) => Err(e.to_string()),
        };
        Self {
            path,
            state: Mutex::new(load),
        }
    }
    pub fn read(&self) -> Result<Saved, String> {
        self.state
            .lock()
            .unwrap()
            .as_ref()
            .map(|s| s.saved.clone())
            .map_err(Clone::clone)
    }
    pub fn save(&self, config: Value, revision: u64) -> Result<Saved, String> {
        validate(&config)?;
        let mut guard = self.state.lock().unwrap();
        let state = guard.as_mut().map_err(|e| e.clone())?;
        if state.saved.revision != revision {
            return Err("Профиль изменился. Откройте редактор заново.".into());
        }
        if config["version"] != 2 {
            return Err("Для записи требуется профиль версии 2.".into());
        }
        if let Some(bytes) = &state.legacy_bytes {
            let current = fs::read(&self.path).map_err(|e| e.to_string())?;
            if &current != bytes {
                return Err(
                    "Исходный профиль изменился на диске. Перезапустите приложение.".into(),
                );
            }
            backup_legacy(self.path.parent().unwrap(), bytes)
                .map_err(|e| format!("Не удалось сохранить копию старого профиля: {e}"))?;
        }
        atomic_write(&self.path, &config).map_err(|e| e.to_string())?;
        state.legacy_bytes = None;
        state.saved.revision += 1;
        state.saved.config = Some(config);
        Ok(state.saved.clone())
    }
}

fn validate(v: &Value) -> Result<(), String> {
    if v["shortcut"].is_string() && valid_cars(&v["cars"]) {
        match v["version"].as_u64() {
            Some(1) if valid_widgets(v) => return Ok(()),
            Some(2) if valid_v2(v) => return Ok(()),
            _ => {}
        }
    }
    Err("Неподдерживаемый формат profiles.json. Исходный файл сохранён.".into())
}

fn safe_key(name: &str) -> bool {
    !name.is_empty()
        && name.encode_utf16().count() <= 128
        && !matches!(name, "__proto__" | "constructor" | "prototype")
}

fn between(v: &Value, min: f64, max: f64) -> bool {
    v.as_f64().is_some_and(|n| (min..=max).contains(&n))
}

fn point(v: &Value) -> bool {
    between(&v["x"], 0.0, 1.0) && between(&v["y"], 0.0, 1.0)
}

fn color(v: &Value) -> bool {
    v.as_str()
        .and_then(|s| s.strip_prefix('#'))
        .is_some_and(|hex| hex.len() == 6 && hex.bytes().all(|digit| digit.is_ascii_hexdigit()))
}

fn widget_id(v: &Value) -> Option<&str> {
    v["id"].as_str().filter(|id| !id.is_empty())
}

fn valid_widgets(layout: &Value) -> bool {
    if ["edgeToEdge", "protectCutout"].iter().any(|key| layout.get(key).is_some_and(|x| !x.is_boolean())) {
        return false;
    }
    let Some(widgets) = layout["widgets"].as_array() else {
        return false;
    };
    let mut ids = HashSet::new();
    let mut signals = HashSet::new();
    if !widgets.iter().all(|w| {
        w["type"] == "assist"
            && point(&w["at"])
            && widget_id(w).is_some_and(|id| ids.insert(id))
            && w["lamps"].as_array().is_some_and(|lamps| {
                !lamps.is_empty()
                    && lamps.iter().all(|lamp| {
                        lamp["signal"].as_str().is_some_and(|signal| {
                            matches!(signal, "tcActive" | "absActive") && signals.insert(signal)
                        }) && color(&lamp["color"])
                            && between(&lamp["size"], 16.0, 96.0)
                            && lamp["idle"].is_boolean()
                            && lamp.get("backgroundOpacity").is_none_or(|v| between(v, 0., 1.))
                            && lamp.get("showBorder").is_none_or(Value::is_boolean)
                            && lamp.get("labelScale").is_none_or(|v| between(v, 0.75, 1.5))
                    })
            })
    }) || signals.len() != 2
    {
        return false;
    }
    layout.get("extras").is_none_or(|extras| {
        extras.as_array().is_some_and(|extras| {
            extras.iter().all(|w| {
                w["type"] == "extra"
                    && point(&w["at"])
                    && widget_id(w).is_some_and(|id| ids.insert(id))
                    && w["key"].is_string()
                    && w["options"].is_object()
                    && acc_overlay::hud::valid_appearance(w)
                    && (!w["key"].as_str().is_some_and(acc_overlay::hud::is_cockpit) ||
                        (acc_overlay::hud::valid_cockpit_limits(&w["options"])
                        && w["options"].get("page").is_none_or(|v| v.as_u64().is_some_and(|n| n < acc_overlay::hud::COCKPIT_PAGES.len() as u64))
                        && w["options"].get("tcBorder").is_none_or(Value::is_boolean)
                        && w["options"].get("absBorder").is_none_or(Value::is_boolean)
                        && w["options"].get("shiftAt").is_none_or(|v| v.as_u64().is_some_and(|n| (70..=100).contains(&n)))))
                    && w.get("enabled").is_none_or(Value::is_boolean)
                    && w.get("scale").is_none_or(|v| between(v, 0.05, 64.0))
                    && w.get("locked").is_none_or(Value::is_boolean)
                    && w.get("frame").is_none_or(|v| {
                        ["width", "height"].iter().all(|key| {
                            v.get(key).and_then(Value::as_f64).is_some_and(|n| n > 0. && n <= 1.)
                        })
                    })
                    && w.get("opacity").is_none_or(|v| between(v, 0.15, 1.0))
                    && w.get("accent").is_none_or(color)
                    && w.get("dashboard").is_none_or(|d| {
                        valid_dashboard(d) && w["options"].get("panelStyle").is_none_or(|style|
                            matches!(style.as_str(), Some("theme" | "gt" | "sport" | "lcd" | "stealth")))
                    })
            })
        })
    }) && layout.get("assistPositions").is_none_or(|positions| {
        positions
            .as_object()
            .is_some_and(|positions| positions.values().all(point))
    })
}

fn valid_dashboard(value: &Value) -> bool {
    let Some(columns) = value["columns"].as_u64().filter(|n| (1..=4).contains(n)) else {
        return false;
    };
    let Some(cells) = value["cells"].as_array() else {
        return false;
    };
    let mut ids = HashSet::new();
    let mut occupied = HashSet::new();
    cells.len() as u64 <= columns * 6 && cells.iter().all(|cell| {
        let position = ["column", "row", "width", "height"].map(|key| cell[key].as_u64());
        let [Some(column), Some(row), Some(width), Some(height)] = position else {
            return false;
        };
        (1..=columns).contains(&column) && (1..=columns).contains(&width)
            && (1..=6).contains(&row) && (1..=6).contains(&height)
            && column + width <= columns + 1 && row + height <= 7
            && widget_id(cell).is_some_and(|id| ids.insert(id))
            && cell["key"].as_str().is_some_and(|key| !key.is_empty() && !key.starts_with("dash-"))
            && acc_overlay::hud::valid_appearance(cell)
            && (cell["key"] != "brake-temp" || acc_overlay::hud::valid_brake_limits(&cell["options"], true))
            && cell["options"].as_object().is_some_and(|options| options.values().all(|v|
                v.is_string() || v.is_boolean() || v.is_number()))
            && (row..row + height).all(|y| (column..column + width).all(|x| occupied.insert((x, y))))
    })
}

fn guide_layout(layout: &Value, built_in: bool) -> bool {
    let mut ids = HashSet::new();
    between(&layout["aspect"], 0.1, 10.0)
        && layout["widgets"].as_array().is_some_and(|widgets| {
            (!built_in || widgets.len() == 2)
                && widgets.iter().all(|w| {
                    w["type"] == "guide"
                        && widget_id(w).is_some_and(|id| ids.insert(id))
                        && point(&w["at"])
                        && w.get("end")
                            .is_some_and(|p| point(p) || (!built_in && p.is_null()))
                        && color(&w["color"])
                        && between(&w["opacity"], 0.1, 1.0)
                        && w.get("thickness").is_none_or(|v| between(v, 1., 16.))
                        && w.get("enabled").is_none_or(Value::is_boolean)
                })
        })
}

fn valid_cars(cars: &Value) -> bool {
    cars.as_object().is_some_and(|cars| {
        cars.iter().all(|(model, car)| {
            let Some(active) = car["active"].as_str() else {
                return false;
            };
            let Some(views) = car["views"].as_object() else {
                return false;
            };
            safe_key(model)
                && views.contains_key(active)
                && views.iter().all(|(name, view)| {
                    safe_key(name)
                        && guide_layout(view, false)
                        && view
                            .get("preset")
                            .is_none_or(|preset| match preset.as_str() {
                                Some(mode @ ("grid" | "gates")) => {
                                    view["presets"].get(mode).is_some()
                                }
                                Some("markers" | "off") => true,
                                _ => false,
                            })
                        && view.get("presets").is_none_or(|layouts| {
                            layouts.as_object().is_some_and(|layouts| {
                                layouts.iter().all(|(mode, layout)| {
                                    matches!(mode.as_str(), "grid" | "gates")
                                        && guide_layout(layout, true)
                                })
                            })
                        })
                })
        })
    })
}

fn valid_v2(v: &Value) -> bool {
    v["visibilityShortcut"].is_string()
        && crate::page_input::validate_config(v, &[]).is_ok()
        && v["hudEnabled"].is_boolean()
        && valid_layouts(v)
}

pub fn valid_layouts(v: &Value) -> bool {
    let Some(layouts) = v["layouts"].as_object() else {
        return false;
    };
    let Some(active) = v["activeLayoutId"].as_str() else {
        return false;
    };
    v.get("locale").is_none_or(|locale| matches!(locale.as_str(), Some("ru" | "en")))
        && matches!(v["units"]["speed"].as_str(), Some("kmh" | "mph"))
        && matches!(v["units"]["pressure"].as_str(), Some("psi" | "kpa"))
        && matches!(v["units"]["temperature"].as_str(), Some("c" | "f"))
        && layouts.contains_key(active)
        && layouts.iter().all(|(id, layout)| {
            safe_key(id)
                && layout["name"].as_str().is_some_and(|name| {
                    !name.trim().is_empty() && name.encode_utf16().count() <= 64
                })
                && valid_widgets(layout)
                && layout.get("theme").is_none_or(|theme| matches!(theme.as_str(), Some("classic" | "gt90")))
                && matches!(
                    layout["guideMode"].as_str(),
                    Some("car-view" | "grid" | "gates" | "markers" | "off")
                )
                && layout.get("assistEnabled").is_none_or(Value::is_boolean)
        })
}

// The tray can toggle the HUD before any webview has loaded or saved the migrated profile.
pub fn promote_for_visibility(profile: Option<Value>, visibility_key: &str) -> Value {
    let fresh = profile.is_none();
    let mut previous = profile.unwrap_or_else(|| {
        json!({
            "shortcut": DEFAULT_KEY,
            "cars": {},
            "widgets": [{
                "type":"assist", "id":"assists", "at":{"x":0.5,"y":0.78},
                "lamps":[
                    {"signal":"tcActive","color":"#c7f464","size":36,"idle":false},
                    {"signal":"absActive","color":"#ffb761","size":36,"idle":false}
                ]
            }]
        })
    });
    if previous["version"] == 2 {
        return previous;
    }
    let old = previous.as_object_mut().expect("validated profile");
    let mut layout = json!({ "name": "Основная", "guideMode": "car-view" });
    if fresh {
        layout["theme"] = json!("gt90");
    }
    for key in ["widgets", "assistPositions", "extras"] {
        if let Some(value) = old.remove(key) {
            layout[key] = value;
        }
    }
    json!({
        "version": 2, "shortcut": old.remove("shortcut"),
        "visibilityShortcut": visibility_key, "hudEnabled": true,
        "units": {"speed":"kmh","pressure":"psi","temperature":"c"},
        "activeLayoutId": "default", "layouts": {"default": layout},
        "cars": old.remove("cars")
    })
}

fn backup_legacy(dir: &Path, bytes: &[u8]) -> std::io::Result<()> {
    for index in 1.. {
        let name = if index == 1 {
            "profiles.v1.json".into()
        } else {
            format!("profiles.v1-{index}.json")
        };
        let path = dir.join(name);
        match fs::read(&path) {
            Ok(existing) if existing == bytes => return Ok(()),
            Ok(_) => continue,
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let mut temp = tempfile::NamedTempFile::new_in(dir)?;
        temp.write_all(bytes)?;
        temp.as_file().sync_all()?;
        match temp.persist_noclobber(&path) {
            Ok(_) => return Ok(()),
            Err(e) if e.error.kind() == ErrorKind::AlreadyExists => {
                if fs::read(&path)? == bytes {
                    return Ok(());
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    unreachable!()
}
pub fn atomic_write(path: &Path, v: &impl Serialize) -> std::io::Result<()> {
    let dir = path.parent().unwrap();
    fs::create_dir_all(dir)?;
    let mut temp = tempfile::NamedTempFile::new_in(dir)?;
    serde_json::to_writer_pretty(&mut temp, v)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist(path)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_responsive_frames_and_preserves_legacy_widgets() {
        let mut profile = promote_for_visibility(None, DEFAULT_VISIBILITY_KEY);
        let layout = &mut profile["layouts"]["default"];
        layout["extras"] = json!([{"type":"extra","id":"weather","key":"conditions",
            "at":{"x":0.5,"y":0.5},"options":{},"scale":1.25}]);
        assert!(valid_widgets(layout));
        layout["edgeToEdge"] = json!(true);
        layout["protectCutout"] = json!(false);
        layout["extras"][0]["locked"] = json!(true);
        layout["extras"][0]["scale"] = json!(4.0);
        layout["extras"][0]["frame"] = json!({"width":1.0,"height":0.25});
        assert!(valid_widgets(layout));
        for value in [json!(0.), json!(-1), json!(1.001), json!("100%"), Value::Null] {
            layout["extras"][0]["frame"]["width"] = value;
            assert!(!valid_widgets(layout));
        }
        layout["extras"][0]["frame"]["width"] = json!(1.);
        layout["protectCutout"] = json!("true");
        assert!(!valid_widgets(layout));
    }

    #[test]
    fn validates_appearance_in_both_standalone_widgets_and_panel_cells() {
        let mut profile = promote_for_visibility(None, DEFAULT_VISIBILITY_KEY);
        profile["layouts"]["default"]["extras"] = json!([
            {"type":"extra","key":"radar","id":"r","at":{"x":0.2,"y":0.6},"options":{"innerOpacity":0.25}},
            {"type":"extra","key":"dash-race","id":"p","at":{"x":0.6,"y":0.8},"options":{"showBackground":false},
             "dashboard":{"columns":1,"cells":[{"key":"speed","id":"s","column":1,"row":1,"width":1,"height":1,"options":{"labelScale":1.5}}]}}
        ]);
        assert!(validate(&profile).is_ok());
        profile["layouts"]["default"]["extras"][0]["options"]["innerOpacity"] = json!(-0.2);
        assert!(validate(&profile).is_err());
        profile["layouts"]["default"]["extras"][0]["options"] = json!({});
        profile["layouts"]["default"]["extras"][1]["dashboard"]["cells"][0]["options"]["labelScale"] = json!(2);
        assert!(validate(&profile).is_err());
    }

    #[test]
    fn malformed_legacy_positions_and_car_views_are_not_promoted() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profiles.json");
        let fresh = promote_for_visibility(None, DEFAULT_VISIBILITY_KEY);
        let legacy = json!({
            "version": 1, "shortcut": DEFAULT_KEY, "widgets": fresh["layouts"]["default"]["widgets"],
            "cars": {"m4": {"active": "Кокпит", "views": {}}},
            "assistPositions": {"combined": {"x":1.5,"y":0.5}}
        });
        let original = serde_json::to_vec_pretty(&legacy).unwrap();
        fs::write(&file, &original).unwrap();
        let store = Store::open(file.clone());
        assert!(store.read().is_err());
        assert!(store.save(fresh, 0).is_err());
        assert_eq!(fs::read(file).unwrap(), original);
        assert!(!dir.path().join("profiles.v1.json").exists());
    }

    #[test]
    fn migration_preserves_original_bytes_and_survives_a_prior_backup() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profiles.json");
        let mut replacement = promote_for_visibility(None, DEFAULT_VISIBILITY_KEY);
        let legacy = json!({ "version": 1, "widgets": replacement["layouts"]["default"]["widgets"],
            "shortcut": DEFAULT_KEY, "cars": {} });
        let original =
            format!("\n{}\n", serde_json::to_string_pretty(&legacy).unwrap()).into_bytes();
        let backup = dir.path().join("profiles.v1.json");
        fs::write(&file, &original).unwrap();
        fs::write(&backup, b"earlier profile").unwrap();
        let store = Store::open(file.clone());
        replacement["hudEnabled"] = Value::Bool(false);
        store.save(replacement.clone(), 0).unwrap();
        assert_eq!(fs::read(&backup).unwrap(), b"earlier profile");
        assert_eq!(
            fs::read(dir.path().join("profiles.v1-2.json")).unwrap(),
            original
        );
        assert_eq!(Store::open(file).read().unwrap().config, Some(replacement));
    }
    #[test]
    fn restore_and_reject_stale_writer_or_unknown_version() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("profiles.json");
        let store = Store::open(file.clone());
        let v = promote_for_visibility(None, DEFAULT_VISIBILITY_KEY);
        store.save(v.clone(), 0).unwrap();
        assert!(store.save(v.clone(), 0).is_err());
        assert_eq!(
            Store::open(file.clone()).read().unwrap().config,
            Some(v.clone())
        );
        fs::write(&file, b"{\"version\":2}").unwrap();
        assert!(Store::open(file.clone()).save(v, 0).is_err());
        assert_eq!(fs::read(file).unwrap(), b"{\"version\":2}");
    }
}
