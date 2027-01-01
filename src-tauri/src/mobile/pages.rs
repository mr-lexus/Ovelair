use super::{Mobile, Session};
use serde::Serialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::Arc};
use tauri::AppHandle;

#[derive(Default, Clone, Serialize, PartialEq)]
pub(super) struct Pages {
    pub offset: u8,
    pub offsets: BTreeMap<String, u8>,
}

fn cockpit_ids(profile: &Value) -> impl Iterator<Item = &str> {
    let layout = &profile["layouts"][profile["activeLayoutId"].as_str().unwrap_or("")];
    layout["extras"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|w| {
            w["enabled"] != false && w["key"].as_str().is_some_and(acc_overlay::hud::is_cockpit)
        })
        .filter_map(|w| w["id"].as_str())
}

fn shift(value: u8, step: i8) -> u8 {
    (value as i16 + step as i16).rem_euclid(acc_overlay::hud::COCKPIT_PAGES.len() as i16) as u8
}

impl Session {
    pub(super) fn turn(
        &mut self,
        device: &str,
        widget_ids: &[String],
        step: i8,
    ) -> Result<(), String> {
        let profile = self.panel(device)?.effective.clone();
        let pages = self.status.pages.entry(device.to_string()).or_default();
        if widget_ids.is_empty() && pages.offsets.is_empty() {
            pages.offset = shift(pages.offset, step);
        } else {
            let offsets = cockpit_ids(&profile)
                .map(|id| {
                    let current = pages.offsets.get(id).copied().unwrap_or(pages.offset);
                    let moves = widget_ids.is_empty() || widget_ids.iter().any(|w| w == id);
                    (
                        id.to_owned(),
                        if moves { shift(current, step) } else { current },
                    )
                })
                .collect();
            pages.offsets = offsets;
            pages.offset = 0;
        }
        Ok(())
    }
}

impl Mobile {
    pub fn page_targets(&self) -> Vec<(String, Arc<Value>)> {
        let s = self.session.lock().unwrap();
        s.status
            .connections
            .iter()
            .filter_map(|c| {
                let id = &c.device.id;
                let panel = s.panels.get(id)?;
                Some((id.clone(), panel.effective.clone()))
            })
            .collect()
    }

    pub fn page_offsets(&self, device: &str) -> BTreeMap<String, u8> {
        let s = self.session.lock().unwrap();
        let (Some(panel), Some(pages)) = (s.panels.get(device), s.status.pages.get(device)) else {
            return BTreeMap::new();
        };
        cockpit_ids(&panel.effective)
            .map(|id| {
                (
                    id.to_owned(),
                    pages.offsets.get(id).copied().unwrap_or(pages.offset),
                )
            })
            .collect()
    }

    pub fn turn_targets(
        &self,
        app: &AppHandle,
        device: &str,
        layout: &str,
        widget_ids: &[String],
        step: i8,
    ) -> Result<(), String> {
        let mut s = self.session.lock().unwrap();
        if !s.status.connections.iter().any(|c| c.device.id == device)
            || s.panel(device)?.effective["activeLayoutId"] != layout
        {
            return Ok(());
        }
        s.turn(device, widget_ids, step)?;
        s.notify(app);
        Ok(())
    }
}
