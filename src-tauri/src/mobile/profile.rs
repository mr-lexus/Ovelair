use super::templates::Link;
use crate::config;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::ErrorKind, path::Path};

#[derive(Clone, Deserialize, Serialize)]
pub struct Saved {
    pub revision: u64,
    pub profile: Value,
    #[serde(default)]
    pub links: BTreeMap<String, Link>,
}

impl Saved {
    pub fn open(dir: &Path, ru: bool) -> Result<Self, String> {
        match fs::read(dir.join("mobile-profiles.json")) {
            Ok(bytes) => {
                let saved: Self = serde_json::from_slice(&bytes)
                    .map_err(|e| format!("mobile-profiles.json: {e}"))?;
                validate(&saved.profile)?;
                Ok(saved)
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let mut profile: Value =
                    serde_json::from_str(include_str!("../../../src/mobile-default.json"))
                        .expect("mobile profile");
                if !ru {
                    profile["locale"] = "en".into();
                    profile["layouts"]["default"]["name"] = "Instruments".into();
                }
                Ok(Self {
                    revision: 0,
                    profile,
                    links: BTreeMap::new(),
                })
            }
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn check(&self, revision: u64) -> Result<(), String> {
        if self.revision != revision {
            return Err("Мобильная панель изменилась. Загрузите актуальную версию.".into());
        }
        Ok(())
    }

    pub fn advance(&mut self) -> Result<(), String> {
        validate(&self.profile)?;
        if serde_json::to_vec(&self.links)
            .map_err(|e| e.to_string())?
            .len()
            > 384 * 1024
        {
            return Err("Слишком много индивидуальных настроек. Сохраните отдельную копию.".into());
        }
        self.revision = self
            .revision
            .checked_add(1)
            .ok_or("Недопустимая версия панели.")?;
        Ok(())
    }
}

fn known(v: &Value) -> bool {
    v["key"].as_str().is_some_and(|key| {
        !matches!(key, "grid" | "gates" | "markers" | "assist")
            && acc_overlay::hud::known_widget(key)
    })
}

pub fn validate(profile: &Value) -> Result<(), String> {
    let valid = profile["version"] == 1
        && profile["locale"].is_string()
        && profile.as_object().is_some_and(|map| map.len() == 5)
        && profile["layouts"].as_object().is_some_and(|layouts| {
            layouts.len() <= 32
                && layouts.values().all(|l| {
                    l["guideMode"] == "off"
                        && l.get("extras").is_none_or(|extras| {
                            extras.as_array().is_some_and(|list| {
                                list.len() <= 64
                                    && list.iter().all(|w| {
                                        known(w)
                                            && w.get("dashboard").is_none_or(|d| {
                                                d["cells"]
                                                    .as_array()
                                                    .is_some_and(|cells| cells.iter().all(known))
                                            })
                                    })
                            })
                        })
                })
        })
        && config::valid_layouts(profile)
        && serde_json::to_vec(profile).is_ok_and(|bytes| bytes.len() <= 512 * 1024);
    if !valid {
        return Err(
            "Некорректная мобильная панель. Проверьте раскладки и параметры виджетов.".into(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mobile_revisions_survive_restart_and_conflicts_do_not_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        use super::super::Library;
        let saved = Saved::open(dir.path(), false).unwrap();
        assert_eq!(saved.profile["locale"], "en");
        let v1 = serde_json::to_vec(&json!({"profile":saved.profile,"revision":0})).unwrap();
        fs::write(dir.path().join("mobile-profiles.json"), &v1).unwrap();
        let mut library = Library::open(dir.path(), true).unwrap();
        assert_eq!(library.profiles[""].profile, saved.profile);
        let mut profile = saved.profile.clone();
        profile["layouts"]["default"]["name"] = json!("Racing");
        library.save("", profile.clone(), 0).unwrap();
        library.write(dir.path()).unwrap();
        let mut restored = Library::open(dir.path(), true).unwrap();
        assert_eq!(restored.profiles[""].revision, 1);
        assert!(restored.save("", saved.profile, 0).is_err());
        assert_eq!(
            Library::open(dir.path(), true).unwrap().profiles[""].profile,
            profile
        );
        assert_eq!(
            fs::read(dir.path().join("mobile-profiles.json")).unwrap(),
            v1
        );
        assert!(!dir.path().join("profiles.json").exists());
    }

    #[test]
    fn rejects_desktop_keys_invalid_widgets_and_malformed_files() {
        let dir = tempfile::tempdir().unwrap();
        let mut profile = Saved::open(dir.path(), true).unwrap().profile;
        validate(&profile).unwrap();
        profile["hudEnabled"] = json!(true);
        assert!(validate(&profile).is_err());
        profile.as_object_mut().unwrap().remove("hudEnabled");
        profile["layouts"]["default"]["extras"][0]["key"] = json!("unknown-widget");
        assert!(validate(&profile).is_err());
        profile["layouts"]["default"]["extras"][0]["key"] = json!("rpm");
        profile["layouts"]["default"]["extras"][0]["at"]["x"] = json!(-10);
        assert!(validate(&profile).is_err());
        fs::write(dir.path().join("mobile-profiles.json"), b"broken").unwrap();
        assert!(Saved::open(dir.path(), true).is_err());
    }
}
