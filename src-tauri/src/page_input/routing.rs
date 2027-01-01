use super::{Binding, advance, bindings, start_page};
use crate::{mobile::Mobile, runtime::Shared};
use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::Mutex};
use tauri::{AppHandle, Manager};

const DESKTOP: &str = "desktop";
const INVALID: &str = "Некорректное назначение кнопки.";

#[derive(Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Target {
    device: String,
    #[serde(default)]
    layout: String,
    #[serde(default)]
    widget: String,
}

impl Target {
    fn matches(&self, panel: &Panel) -> bool {
        self.device == panel.device
            && (self.widget.is_empty() || (self.layout == panel.layout && self.widget == panel.id))
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.device == other.device
            && (self.widget.is_empty() || other.widget.is_empty() || self == other)
    }
}

#[derive(Deserialize, Debug)]
pub(super) struct Route {
    pub binding: Binding,
    step: i8,
    targets: Vec<Target>,
    #[serde(default)]
    sync: bool,
    #[serde(default)]
    swipe: bool,
}

pub(super) fn routes(profile: &Value) -> Result<Vec<Route>, String> {
    let mut routes: Vec<Route> = match profile.get("pageRoutes") {
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| INVALID)?,
        None => Vec::new(),
    };
    for (i, route) in routes.iter().enumerate() {
        if !matches!(route.step, -1 | 1)
            || route.targets.is_empty()
            || route
                .targets
                .iter()
                .any(|t| t.device.is_empty() || t.layout.is_empty() != t.widget.is_empty())
        {
            return Err(INVALID.into());
        }
        // A gesture has no key code to disambiguate two overlapping groups.
        if route.swipe
            && routes[..i].iter().any(|r| {
                r.swipe
                    && r.targets
                        .iter()
                        .any(|a| a.device != DESKTOP && route.targets.iter().any(|b| a.overlaps(b)))
            })
        {
            return Err("Свайп уже назначен другой группе.".into());
        }
    }
    // Legacy buttons apply to all connected displays, including phone-only setups.
    for (i, key) in bindings(profile)?.into_iter().enumerate() {
        if let Some(binding) = key {
            routes.push(Route {
                binding,
                step: if i == 0 { -1 } else { 1 },
                targets: vec![],
                sync: false,
                swipe: false,
            });
        }
    }
    Ok(routes)
}

#[derive(Debug)]
struct Panel {
    device: String,
    layout: String,
    id: String,
    page: u8,
}

fn collect(
    panels: &mut Vec<Panel>,
    device: &str,
    profile: &Value,
    offset_for: impl Fn(&str) -> u8,
) {
    let Some(layout) = profile["activeLayoutId"].as_str() else {
        return;
    };
    let Some(widgets) = profile["layouts"][layout]["extras"].as_array() else {
        return;
    };
    for w in widgets {
        let Some(id) = w["id"].as_str() else { continue };
        if w["enabled"] == false || !w["key"].as_str().is_some_and(acc_overlay::hud::is_cockpit) {
            continue;
        }
        let offset = offset_for(id);
        panels.push(Panel {
            device: device.to_owned(),
            layout: layout.to_owned(),
            id: id.to_owned(),
            page: advance(start_page(w), offset as i8),
        });
    }
}

// Keep target selection order for the leader. A whole display and one of its
// widgets may overlap, but a panel can receive only one command per press.
fn changes<'a>(
    panels: &'a [Panel],
    targets: &[Target],
    sync: bool,
    step: i8,
) -> BTreeMap<(&'a str, &'a str, i8), Vec<String>> {
    let mut result = BTreeMap::new();
    let leader = if sync {
        targets
            .iter()
            .find_map(|target| panels.iter().find(|p| target.matches(p)))
            .map(|p| advance(p.page, step))
    } else {
        None
    };
    for p in panels {
        if !targets.is_empty() && !targets.iter().any(|t| t.matches(p)) {
            continue;
        }
        let delta = match leader {
            Some(page) if page != advance(p.page, step) => page as i8 - p.page as i8,
            _ => step,
        };
        if delta != 0 {
            result
                .entry((p.device.as_str(), p.layout.as_str(), delta))
                .or_insert_with(Vec::new)
                .push(p.id.clone());
        }
    }
    result
}

fn swipe_targets<'a>(routes: &'a [Route], origin: &Panel) -> Option<&'a Route> {
    routes
        .iter()
        .find(|r| r.swipe && r.targets.iter().any(|t| t.matches(origin)))
}

enum Trigger<'a> {
    Button {
        route: &'a Route,
        in_game: bool,
    },
    Swipe {
        device: &'a str,
        widget: Option<&'a str>,
        step: i8,
    },
}

pub fn swipe(
    app: &AppHandle,
    device: &str,
    widget_id: Option<&str>,
    step: i8,
) -> Result<(), String> {
    if !matches!(step, -1 | 1) || device.is_empty() || device == DESKTOP {
        return Err(INVALID.into());
    }
    apply(
        app,
        Trigger::Swipe {
            device,
            widget: widget_id,
            step,
        },
    )
}

pub(super) fn dispatch(app: &AppHandle, route: &Route, in_game: bool) -> Result<(), String> {
    apply(app, Trigger::Button { route, in_game })
}

// Serialize short page changes from DirectInput, the desktop controls and
// phones. Never hold the desktop runtime lock while acquiring the mobile one.
fn apply(app: &AppHandle, trigger: Trigger<'_>) -> Result<(), String> {
    static DISPATCH: Mutex<()> = Mutex::new(());
    let _guard = DISPATCH.lock().unwrap();
    let runtime = app.state::<Shared>();
    let mobile = app.try_state::<Mobile>();
    let mut panels = Vec::new();
    let profile = {
        let state = runtime.lock().unwrap();
        let hidden = matches!(trigger, Trigger::Button { in_game: true, .. }) && !state.hud_enabled;
        if !hidden && let Some(profile) = &state.render_profile {
            collect(&mut panels, DESKTOP, profile, |id| {
                state
                    .page_offsets
                    .get(id)
                    .copied()
                    .unwrap_or(state.page_offset)
            });
        }
        state.render_profile.clone()
    };
    if let Some(mobile) = &mobile {
        for (device, data) in mobile.page_targets() {
            let offsets = mobile.page_offsets(&device);
            collect(&mut panels, &device, &data, |id| {
                offsets.get(id).copied().unwrap_or(0)
            });
        }
    }
    let local;
    let configured;
    let (targets, sync, step) = match trigger {
        Trigger::Button { route, .. } => (route.targets.as_slice(), route.sync, route.step),
        Trigger::Swipe {
            device,
            widget: widget_id,
            step,
        } => {
            let Some(origin) = panels
                .iter()
                .find(|p| p.device == device && widget_id.is_none_or(|id| p.id == id))
            else {
                return Ok(());
            };
            configured = profile
                .as_deref()
                .map(routes)
                .transpose()?
                .unwrap_or_default();
            if let Some(group) = widget_id.and_then(|_| swipe_targets(&configured, origin)) {
                (group.targets.as_slice(), group.sync, step)
            } else {
                local = [Target {
                    device: device.to_owned(),
                    layout: widget_id.map_or_else(String::new, |_| origin.layout.clone()),
                    widget: widget_id.unwrap_or("").to_owned(),
                }];
                (local.as_slice(), false, step)
            }
        }
    };
    let mut result = Ok(());
    for ((device, layout, delta), ids) in changes(&panels, targets, sync, step) {
        if device == DESKTOP {
            runtime.lock().unwrap().turn_panels(layout, &ids, delta);
        } else if let Some(mobile) = &mobile {
            result = result.and(mobile.turn_targets(app, device, layout, &ids, delta));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{page_input::validate_config, runtime::Runtime};
    use serde_json::json;

    fn profile() -> Value {
        json!({"activeLayoutId":"race","layouts":{"race":{"extras":[
            {"id":"left","key":"dash-vector","options":{"page":2}},
            {"id":"right","key":"dash-vector","options":{}},
            {"id":"off","key":"dash-vector","enabled":false},
            {"id":"speed","key":"speed"}
        ]}}})
    }

    fn target(device: &str, id: &str) -> Target {
        Target {
            device: device.into(),
            layout: if id.is_empty() {
                String::new()
            } else {
                "race".into()
            },
            widget: id.into(),
        }
    }

    #[test]
    fn phone_only_and_overlapping_groups_turn_once() {
        let mut panels = vec![];
        let profile = profile();
        collect(&mut panels, "phone", &profile, |_| 0);
        assert_eq!(panels.len(), 2);
        let assignments = routes(&json!({"layouts":{},"hudEnabled":false})).unwrap();
        assert_eq!(assignments.len(), 2);
        let all = changes(&panels, &assignments[1].targets, false, 1);
        assert_eq!(all[&("phone", "race", 1)], ["left", "right"]);

        collect(&mut panels, DESKTOP, &profile, |_| 0);
        let targets = [
            target(DESKTOP, "left"),
            target("phone", ""),
            target("phone", "left"),
        ];
        let moves = changes(&panels, &targets, false, -1);
        assert_eq!(moves[&(DESKTOP, "race", -1)], ["left"]);
        assert_eq!(moves[&("phone", "race", -1)], ["left", "right"]);
        assert!(changes(&panels, &[target("offline", "left")], false, 1).is_empty());
        let mut copy = target("phone", "left");
        copy.layout = "copy".into();
        assert!(changes(&panels, &[copy], false, 1).is_empty());
    }

    #[test]
    fn synchronized_group_uses_first_selected_online_panel_and_current_pages() {
        let mut panels = Vec::new();
        collect(&mut panels, DESKTOP, &profile(), |_| 0);
        collect(&mut panels, "phone", &profile(), |_| 0);
        let targets = [
            target("offline", "left"),
            target("phone", "left"),
            target(DESKTOP, "right"),
        ];
        let moves = changes(&panels, &targets, true, 1);
        // Tyres (2) -> Fuel (3), Overview (4) -> Fuel (3).
        assert_eq!(moves[&("phone", "race", 1)], ["left"]);
        assert_eq!(moves[&(DESKTOP, "race", -1)], ["right"]);
        panels[2].page = 4;
        panels[1].page = 0;
        let moves = changes(&panels, &targets, true, 1);
        assert_eq!(moves.len(), 1);
        assert_eq!(moves[&("phone", "race", 1)], ["left"]);
    }

    #[test]
    fn targeted_and_common_steps_leave_profile_unchanged() {
        let mut runtime = Runtime::default();
        let source = profile();
        runtime.set_profile(Some(source.clone()));
        runtime.turn_panels("race", &["right".to_string()], 1);
        assert_eq!(runtime.page_offsets["right"], 1);
        assert!(!runtime.page_offsets.contains_key("left"));
        runtime.turn_page(-1);
        assert_eq!(runtime.page_offsets["right"], 0);
        assert_eq!(runtime.page_offset, 4);
        runtime.turn_panels("old", &["left".to_string()], -1);
        assert!(!runtime.page_offsets.contains_key("left"));
        assert_eq!(runtime.render_profile.as_deref(), Some(&source));
        runtime.set_profile(Some(source));
        assert_eq!(runtime.page_offsets["right"], 0);
        runtime.set_profile(Some(json!({"activeLayoutId":"copy"})));
        assert!(runtime.page_offsets.is_empty());
    }

    #[test]
    fn conflicts_include_system_shortcuts_defaults_other_routes_and_swipes() {
        let wheel = json!({"device":"a".repeat(32),"name":"Wheel","button":5});
        let mut p = json!({"pageRoutes":[
            {"binding":wheel,"targets":[{"device":"phone","layout":"race","widget":"left"}],"step":1,"swipe":true},
            {"binding":"KeyA","targets":[{"device":"phone"}],"step":-1}
        ]});
        assert!(validate_config(&p, &[]).is_ok());
        let mut panels = vec![];
        collect(&mut panels, "phone", &profile(), |_| 0);
        assert!(swipe_targets(&routes(&p).unwrap(), &panels[0]).is_some());
        assert!(swipe_targets(&routes(&p).unwrap(), &panels[1]).is_none());
        assert!(validate_config(&p, &["KeyA".parse().unwrap()]).is_err());
        for duplicate in [wheel, json!("PageDown")] {
            let mut bad = p.clone();
            bad["pageRoutes"][1]["binding"] = duplicate;
            assert!(validate_config(&bad, &[]).is_err());
        }
        p["pageRoutes"][1]["swipe"] = true.into();
        assert!(validate_config(&p, &[]).is_err());
        p["pageRoutes"][1]["targets"][0] = json!({"device":"other"});
        assert!(validate_config(&p, &[]).is_ok());
        p["pageRoutes"][1]["targets"][0]["widget"] = json!("orphan");
        assert!(validate_config(&p, &[]).is_err());
    }
}
