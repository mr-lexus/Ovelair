//! The empty screen id names the PC's template library. A phone receives a
//! materialized profile and can only edit that copy, never the source template.
use super::{Saved, profile::validate};
use crate::config;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::ErrorKind,
    path::Path,
};

type Paths = BTreeSet<Vec<String>>;

#[derive(Clone, Deserialize, Serialize, PartialEq)]
pub struct Link {
    pub template: String,
    pub name: String,
    pub overrides: Paths,
}

// Paths through lists use stable instance IDs (signal for TC/ABS). An empty
// component denotes the relative order and cannot collide with a valid ID.
fn by_id(path: &[String]) -> Option<&'static str> {
    match path.last()?.as_str() {
        "widgets" | "extras" | "cells" => Some("id"),
        "lamps" => Some("signal"),
        _ => None,
    }
}

fn ids<'a>(list: &'a Value, key: &str) -> Vec<&'a str> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v[key].as_str())
        .collect()
}

fn entry<'a>(list: &'a Value, key: &str, id: &str) -> Option<&'a Value> {
    list.as_array()?.iter().find(|item| item[key] == id)
}

fn diff(base: Option<&Value>, local: Option<&Value>, path: &mut Vec<String>, out: &mut Paths) {
    if base == local {
        return;
    }
    if let Some(key) = by_id(path)
        && (base.is_some_and(Value::is_array) || local.is_some_and(Value::is_array))
    {
        let a = base.unwrap_or(&Value::Null);
        let b = local.unwrap_or(&Value::Null);
        let old = ids(a, key);
        let new = ids(b, key);
        if old
            .iter()
            .filter(|id| new.contains(id))
            .ne(new.iter().filter(|id| old.contains(id)))
        {
            path.push(String::new());
            out.insert(path.clone());
            path.pop();
        }
        for id in old.into_iter().chain(new).collect::<BTreeSet<_>>() {
            path.push(id.into());
            diff(entry(a, key, id), entry(b, key, id), path, out);
            path.pop();
        }
    } else if let (Some(Value::Object(a)), Some(Value::Object(b))) = (base, local) {
        for field in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
            path.push(field.clone());
            diff(a.get(field), b.get(field), path, out);
            path.pop();
        }
    } else {
        out.insert(path.clone());
    }
}

fn differences(base: &Value, local: &Value) -> Paths {
    let mut paths = Paths::new();
    diff(Some(base), Some(local), &mut Vec::new(), &mut paths);
    paths
}

// Apply local leaves to the current template. A deleted or replaced parent
// is a structural conflict, never a reason to redirect edits to another row.
fn apply(target: &mut Value, local: &Value, path: &[String], key: Option<&str>) -> bool {
    let Some((field, rest)) = path.split_first() else {
        return false;
    };
    if let Some(key) = key {
        let Some(items) = target.as_array_mut() else {
            return false;
        };
        if field.is_empty() {
            let order = ids(local, key);
            items.sort_by_key(|item| {
                order
                    .iter()
                    .position(|id| item[key] == *id)
                    .unwrap_or(usize::MAX)
            });
            return true;
        }
        let source = entry(local, key, field);
        let index = items.iter().position(|item| item[key] == *field);
        if !rest.is_empty() {
            let (Some(i), Some(source)) = (index, source) else {
                return false;
            };
            if items[i]["key"] != source["key"] {
                return false;
            }
            return apply(&mut items[i], source, rest, None);
        }
        match (index, source) {
            (Some(i), None) => {
                items.remove(i);
            }
            (Some(i), Some(v)) => items[i] = v.clone(),
            (None, Some(v)) => {
                let order = ids(local, key);
                let before = order
                    .into_iter()
                    .take_while(|id| *id != field)
                    .filter_map(|id| items.iter().position(|item| item[key] == id))
                    .last()
                    .map_or(0, |i| i + 1);
                items.insert(before, v.clone());
            }
            (None, None) => {}
        }
        return true;
    }
    let Some(fields) = target.as_object_mut() else {
        return false;
    };
    if rest.is_empty() {
        if let Some(v) = local.get(field) {
            fields.insert(field.clone(), v.clone());
        } else {
            fields.remove(field);
        }
        return true;
    }
    let key = by_id(&path[..1]);
    // A structured parent such as "frame" needs both dimensions. Recreating
    // only its locally modified width after a switch to uniform scale would
    // make the entire profile invalid. Preserve that edit in a separate copy.
    if key.is_none() && field != "options" && !fields.contains_key(field) {
        return false;
    }
    let child = fields
        .entry(field)
        .or_insert_with(|| if key.is_some() { json!([]) } else { json!({}) });
    apply(child, &local[field], rest, key)
}

#[derive(Clone, Deserialize, Serialize)]
pub struct Library {
    version: u8,
    pub serial: u64,
    pub profiles: BTreeMap<String, Saved>,
}

const FILE: &str = "mobile-panels.json";

impl Library {
    pub fn from_profiles(serial: u64, profiles: BTreeMap<String, Saved>) -> Self {
        Self {
            version: 1,
            serial,
            profiles,
        }
    }

    pub fn open(dir: &Path, ru: bool) -> Result<Self, String> {
        let book: Self = match fs::read(dir.join(FILE)) {
            Ok(raw) => serde_json::from_slice(&raw).map_err(|e| format!("{FILE}: {e}"))?,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                // Leave the entire v1 file intact, even after the first successful save.
                let saved = Saved::open(dir, ru)?;
                Self::from_profiles(0, BTreeMap::from([(String::new(), saved)]))
            }
            Err(e) => return Err(e.to_string()),
        };
        if book.version != 1
            || !book.profiles.contains_key("")
            || !book.profiles[""].links.is_empty()
        {
            return Err("Неизвестный формат мобильных панелей.".into());
        }
        for saved in book.profiles.values() {
            validate(&saved.profile)?;
            for (id, link) in &saved.links {
                if saved.profile["layouts"].get(id).is_none()
                    || book.profiles[""].profile["layouts"]
                        .get(&link.template)
                        .is_none()
                {
                    return Err("Не найден связанный шаблон.".into());
                }
            }
        }
        Ok(book)
    }

    pub fn write(&self, dir: &Path) -> Result<(), String> {
        config::atomic_write(&dir.join(FILE), self).map_err(|e| e.to_string())
    }

    fn next_id(&mut self) -> Result<String, String> {
        loop {
            self.serial = self
                .serial
                .checked_add(1)
                .ok_or("Недопустимая версия панели.")?;
            let id = format!("panel-{}", self.serial);
            if self
                .profiles
                .values()
                .all(|s| s.profile["layouts"].get(&id).is_none())
            {
                return Ok(id);
            }
        }
    }

    pub fn save(&mut self, device: &str, profile: Value, revision: u64) -> Result<(), String> {
        let current = self.profiles.get(device).ok_or("Устройство не найдено.")?;
        current.check(revision)?;
        validate(&profile)?;
        if device.is_empty() {
            self.publish(&profile)?;
        } else {
            let templates = &self.profiles[""].profile["layouts"];
            let mut links = current.links.clone();
            links.retain(|id, link| {
                let Some(next) = profile["layouts"].get(id) else {
                    return false;
                };
                let old = &current.profile["layouts"][id];
                let edited = differences(old, next);
                // Keep explicit overrides even when the template happens to
                // converge on their values. Only an edit or reset releases them.
                link.overrides
                    .retain(|p| !edited.iter().any(|e| p.starts_with(e) || e.starts_with(p)));
                link.overrides
                    .extend(differences(&templates[&link.template], next));
                true
            });
            self.profiles.get_mut(device).unwrap().links = links;
        }
        let saved = self.profiles.get_mut(device).unwrap();
        saved.profile = profile;
        saved.advance()
    }

    fn publish(&mut self, templates: &Value) -> Result<(), String> {
        let mut conflicts = Vec::new();
        for (device, panel) in &mut self.profiles {
            if device.is_empty() {
                continue;
            }
            let mut updated = false;
            for (id, link) in &mut panel.links {
                let mut next = templates["layouts"]
                    .get(&link.template)
                    .ok_or("Сначала отвяжите экраны от удаляемого шаблона.")?
                    .clone();
                let local = &panel.profile["layouts"][id];
                let name = next["name"].as_str().unwrap_or("").to_owned();
                let mut orphan = false;
                link.overrides.retain(|path| {
                    let applied = apply(&mut next, local, path, None);
                    orphan |= !applied;
                    applied
                });
                if orphan {
                    conflicts.push((device.clone(), local.clone()));
                }
                if next != *local || link.name != name || orphan {
                    link.name = name;
                    panel.profile["layouts"][id] = next;
                    updated = true;
                }
            }
            if updated {
                panel.advance()?;
            }
        }
        for (device, mut backup) in conflicts {
            let id = self.next_id()?;
            let title: String = backup["name"]
                .as_str()
                .unwrap_or_default()
                .chars()
                .take(24)
                .collect();
            let panel = self.profiles.get_mut(&device).unwrap();
            let suffix = if panel.profile["locale"] == "en" {
                "copy"
            } else {
                "копия"
            };
            backup["name"] = json!(format!("{title} · {suffix}"));
            panel.profile["layouts"][id] = backup;
            validate(&panel.profile)?;
        }
        Ok(())
    }

    pub fn distribute(
        &mut self,
        device: &str,
        revision: u64,
        targets: &[String],
        linked: bool,
    ) -> Result<(), String> {
        let source = self.profiles.get(device).ok_or("Устройство не найдено.")?;
        source.check(revision)?;
        let template = source.profile["activeLayoutId"]
            .as_str()
            .unwrap()
            .to_string();
        let layout = source.profile["layouts"][&template].clone();
        if targets.is_empty() || (linked && !device.is_empty()) {
            return Err("Выберите шаблон на ПК и экраны.".into());
        }
        for target in targets.iter().collect::<BTreeSet<_>>() {
            if target == device {
                return Err("Выберите другой экран.".into());
            }
            let id = self.next_id()?;
            let panel = self
                .profiles
                .get_mut(target)
                .ok_or("Устройство не найдено.")?;
            panel.profile["layouts"][&id] = layout.clone();
            panel.profile["activeLayoutId"] = json!(&id);
            if linked {
                panel.links.insert(
                    id,
                    Link {
                        template: template.clone(),
                        name: layout["name"].as_str().unwrap().to_owned(),
                        overrides: Paths::new(),
                    },
                );
            }
            panel.advance()?;
        }
        Ok(())
    }

    pub fn manage(
        &mut self,
        device: &str,
        revision: u64,
        layout: &str,
        detach: bool,
        path: Option<&[String]>,
    ) -> Result<(), String> {
        if device.is_empty() {
            return Err("Выберите другой экран.".into());
        }
        let mut panel = self
            .profiles
            .get(device)
            .ok_or("Устройство не найдено.")?
            .clone();
        panel.check(revision)?;
        let link = panel
            .links
            .get_mut(layout)
            .ok_or("Не найден связанный шаблон.")?;
        if detach {
            panel.links.remove(layout);
        } else {
            let mut next = self.profiles[""].profile["layouts"][&link.template].clone();
            let local = &panel.profile["layouts"][layout];
            match path {
                None => link.overrides.clear(),
                Some(p) if link.overrides.remove(p) => {}
                _ => return Err("Параметр не найден.".into()),
            }
            for p in &link.overrides {
                if !apply(&mut next, local, p, None) {
                    return Err("Параметр не найден.".into());
                }
            }
            panel.profile["layouts"][layout] = next;
        }
        panel.advance()?;
        self.profiles.insert(device.to_owned(), panel);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linked() -> Library {
        let temp = tempfile::tempdir().unwrap();
        let mut book = Library::open(temp.path(), true).unwrap();
        let sample = book.profiles[""].clone();
        for id in ["left", "right", "spare"] {
            book.profiles.insert(id.to_owned(), sample.clone());
        }
        book.distribute("", 0, &["left".into(), "right".into()], true)
            .unwrap();
        book.distribute("", 0, &["spare".into()], false).unwrap();
        book
    }

    fn active(profile: &Value) -> &Value {
        &profile["layouts"][profile["activeLayoutId"].as_str().unwrap()]
    }

    #[test]
    fn template_preserves_local_leaves_across_reorder_restart_and_individual_reset() {
        let mut book = linked();
        let mut local = book.profiles["left"].profile.clone();
        let id = local["activeLayoutId"].as_str().unwrap().to_string();
        local["layouts"][&id]["extras"][0]["at"]["x"] = json!(0.65);
        local["layouts"][&id]["extras"][0]["options"]["shiftAt"] = json!(85);
        book.save("left", local, 1).unwrap();
        let mut master = book.profiles[""].profile.clone();
        let widgets = &mut master["layouts"]["default"]["extras"];
        widgets[0]["at"] = json!({"x":0.55,"y":0.34});
        widgets[0]["options"]["showAssists"] = json!(false);
        widgets[0]["accent"] = json!("#226aff");
        widgets.as_array_mut().unwrap().swap(0, 1);
        book.save("", master.clone(), 0).unwrap();
        let left = &active(&book.profiles["left"].profile)["extras"][1];
        assert_eq!(left["id"], "rpm");
        assert_eq!(left["accent"], "#226aff");
        assert_eq!(left["at"], json!({"x":0.65,"y":0.34}));
        assert_eq!(
            left["options"],
            json!({"showAssists":false,"shiftAt":85,"showTitle":false})
        );
        assert_eq!(active(&book.profiles["right"].profile), active(&master));
        assert_eq!(
            active(&book.profiles["spare"].profile)["extras"][0]["id"],
            "rpm"
        );
        assert_eq!(book.profiles["spare"].revision, 1);
        let temp = tempfile::tempdir().unwrap();
        book.write(temp.path()).unwrap();
        let mut book = Library::open(temp.path(), false).unwrap();
        let path = ["extras", "rpm", "at", "x"].map(String::from);
        assert!(book.manage("left", 2, &id, false, Some(&path)).is_err());
        assert_eq!(book.profiles["left"].links[&id].overrides.len(), 2);
        book.manage("left", 3, &id, false, Some(&path)).unwrap();
        assert_eq!(
            active(&book.profiles["left"].profile)["extras"][1]["at"]["x"],
            0.55
        );
        assert_eq!(
            active(&book.profiles["left"].profile)["extras"][1]["options"]["shiftAt"],
            85
        );
        book.manage("left", 4, &id, false, None).unwrap();
        assert_eq!(active(&book.profiles["left"].profile), active(&master));
        book.manage("left", 5, &id, true, None).unwrap();
        master["layouts"]["default"]["name"] = json!("Rain");
        book.save("", master, 1).unwrap();
        assert_eq!(active(&book.profiles["left"].profile)["name"], "Приборы");
        assert_eq!(active(&book.profiles["right"].profile)["name"], "Rain");
    }

    #[test]
    fn removed_widget_never_transfers_overrides_to_its_replacement() {
        let mut book = linked();
        let mut local = book.profiles["left"].profile.clone();
        let id = local["activeLayoutId"].as_str().unwrap().to_string();
        local["layouts"][&id]["extras"][0]["scale"] = json!(1.85);
        book.save("left", local.clone(), 1).unwrap();
        let mut master = book.profiles[""].profile.clone();
        master["layouts"]["default"]["extras"][0]["id"] = json!("new-rpm");
        book.save("", master.clone(), 0).unwrap();
        let left = &book.profiles["left"];
        assert_eq!(active(&left.profile), active(&master));
        assert!(left.links[&id].overrides.is_empty());
        assert!(
            left.profile["layouts"]
                .as_object()
                .unwrap()
                .values()
                .any(|layout| layout["extras"][0]["scale"] == 1.85)
        );
        assert_eq!(left.profile["layouts"].as_object().unwrap().len(), 3);
        assert!(book.save("left", local, 2).is_err());
    }

    #[test]
    fn switching_to_scale_preserves_a_local_width_in_an_independent_copy() {
        let mut book = linked();
        let mut master = book.profiles[""].profile.clone();
        master["layouts"]["default"]["extras"][0]["frame"] = json!({"width":0.55,"height":0.2});
        book.save("", master.clone(), 0).unwrap();
        let mut local = book.profiles["left"].profile.clone();
        let id = local["activeLayoutId"].as_str().unwrap().to_string();
        local["layouts"][&id]["extras"][0]["frame"]["width"] = json!(0.9);
        book.save("left", local, 2).unwrap();
        master["layouts"]["default"]["extras"][0]
            .as_object_mut()
            .unwrap()
            .remove("frame");
        book.save("", master.clone(), 1).unwrap();
        let saved = &book.profiles["left"];
        assert_eq!(active(&saved.profile), active(&master));
        assert!(saved.links[&id].overrides.is_empty());
        assert!(
            saved.profile["layouts"]
                .as_object()
                .unwrap()
                .values()
                .any(|l| { l["extras"][0]["frame"] == json!({"width":0.9,"height":0.2}) })
        );
    }
}
