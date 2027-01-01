//! A companion display has its own profile, page and trust store. Only the
//! read-only telemetry snapshot is shared with the Windows overlay.
mod bluetooth;
mod client;
mod identity;
mod pages;
mod profile;
mod protocol;
mod server;
mod stream;
mod templates;

use crate::{config, main_only, runtime::Samples};
use pages::Pages;
use profile::Saved;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use templates::Library;

const PORT: u16 = 39831;

#[derive(Clone, Deserialize, Serialize)]
struct Device {
    id: String,
    name: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Transport {
    Tcp,
    Bluetooth,
}

#[derive(Clone, Deserialize, Serialize)]
struct Grant {
    device: Device,
    #[serde(default)]
    panel_id: Option<String>,
    transport: Transport,
    token_hash: [u8; 32],
}

impl Grant {
    fn panel_id(&self) -> &str {
        self.panel_id.as_deref().unwrap_or(&self.device.id)
    }
}

#[derive(Default, Deserialize, Serialize, Clone)]
struct Permissions {
    enabled: bool,
    grants: Vec<Grant>,
    #[serde(default)]
    names: BTreeMap<String, String>,
}

impl Permissions {
    fn open(dir: &Path) -> Result<Self, String> {
        match fs::read(dir.join("mobile-devices.json")) {
            Ok(raw) => {
                serde_json::from_slice(&raw).map_err(|e| format!("mobile-devices.json: {e}"))
            }
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    #[cfg(test)]
    fn trusted(&self, candidate: &Grant) -> bool {
        self.resolve(candidate).is_some()
    }

    fn panel(&self, g: &Grant) -> Device {
        let id = g.panel_id();
        Device {
            id: id.to_owned(),
            name: self.names.get(id).unwrap_or(&g.device.name).clone(),
        }
    }

    fn resolve(&self, candidate: &Grant) -> Option<Device> {
        self.grants
            .iter()
            .find(|g| {
                g.device.id == candidate.device.id
                    && g.transport == candidate.transport
                    && g.token_hash == candidate.token_hash
            })
            .map(|g| self.panel(g))
    }

    fn allow(&mut self, grant: Grant) {
        // A reinstalled APK generates a new UUID. Replace its old permission
        // for this screen and transport, even when the UUID has changed.
        self.grants.retain(|g| {
            g.transport != grant.transport
                || (g.device.id != grant.device.id && g.panel_id() != grant.panel_id())
        });
        self.grants.push(grant);
    }

    fn devices(&self) -> Vec<Device> {
        let mut devices: Vec<Device> = Vec::new();
        for grant in &self.grants {
            let panel = self.panel(grant);
            if !devices.iter().any(|d| d.id == panel.id) {
                devices.push(panel);
            }
        }
        devices
    }
}

#[derive(Clone, Serialize)]
struct Pending {
    #[serde(flatten)]
    device: Device,
    transport: Transport,
    code: String,
    #[serde(skip)]
    lease: u64,
    #[serde(skip)]
    token_hash: [u8; 32],
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Connected {
    #[serde(flatten)]
    device: Device,
    transport: Transport,
    width: u32,
    height: u32,
    safe: [u32; 4],
    #[serde(skip)]
    lease: u64,
    hz: u32,
    bytes_per_second: u64,
}

#[derive(Clone, Serialize)]
struct Endpoint {
    address: String,
    qr: String,
}

#[derive(Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    enabled: bool,
    port: u16,
    endpoints: Vec<Endpoint>,
    bluetooth: bool,
    warning: String,
    devices: Vec<Device>,
    requests: Vec<Pending>,
    connections: Vec<Connected>,
    pages: BTreeMap<String, Pages>,
}

struct Session {
    status: Status,
    permissions: Result<Permissions, String>,
    panels: BTreeMap<String, Panel>,
    profile_error: Option<String>,
    serial: u64,
    generation: u64,
}

struct Panel {
    saved: Arc<Saved>,
    // Cheap snapshots for the input thread. Never serialize or clone the full profile per poll.
    effective: Arc<Value>,
    preview: bool,
    version: u64,
}

impl Panel {
    fn new(saved: Saved) -> Self {
        Self {
            effective: Arc::new(saved.profile.clone()),
            saved: Arc::new(saved),
            preview: false,
            version: 0,
        }
    }
    fn preview(&mut self, profile: Option<Value>) {
        self.version += 1;
        self.preview = profile.is_some();
        self.effective = Arc::new(profile.unwrap_or_else(|| self.saved.profile.clone()));
    }
}

trait Events {
    fn status(&self, value: &Status);
    fn saved(&self, device: &str, value: &Saved);
    fn swipe(&self, _device: &str, _widget: Option<&str>, _step: i8) -> Option<Result<(), String>> {
        None
    }
}

impl Events for AppHandle {
    fn status(&self, value: &Status) {
        let _ = self.emit_to("main", "mobile-status", value);
    }

    fn saved(&self, device: &str, value: &Saved) {
        let _ = self.emit_to(
            "main",
            "mobile-profile-saved",
            serde_json::json!({"deviceId":device,"saved":value}),
        );
    }
    fn swipe(&self, device: &str, widget: Option<&str>, step: i8) -> Option<Result<(), String>> {
        Some(crate::page_input::swipe(self, device, widget, step))
    }
}

impl Session {
    fn notify(&self, app: &impl Events) {
        app.status(&self.status);
    }

    fn update_access(
        &mut self,
        dir: &Path,
        update: impl FnOnce(&mut Permissions),
    ) -> Result<(), String> {
        let mut result = self.permissions.clone()?;
        update(&mut result);
        config::atomic_write(&dir.join("mobile-devices.json"), &result)
            .map_err(|e| e.to_string())?;
        self.status.enabled = result.enabled;
        self.status.devices = result.devices();
        self.permissions = Ok(result);
        Ok(())
    }

    fn panel(&self, device: &str) -> Result<&Panel, String> {
        if let Some(error) = &self.profile_error {
            return Err(error.clone());
        }
        self.panels
            .get(device)
            .ok_or_else(|| "Устройство не найдено.".into())
    }

    fn connected(&self, lease: u64) -> bool {
        self.status.connections.iter().any(|c| c.lease == lease)
    }

    fn active(&self, generation: u64) -> bool {
        self.status.enabled && self.generation == generation
    }

    fn approve(
        &mut self,
        dir: &Path,
        id: &str,
        code: &str,
        accept: bool,
        target: Option<&str>,
    ) -> Result<(), String> {
        let index = self
            .status
            .requests
            .iter()
            .position(|p| p.device.id == id && p.code == code)
            .ok_or("Запрос на подключение уже неактивен.")?;
        let pending = self.status.requests[index].clone();
        if accept {
            let device = target.unwrap_or(id);
            if target.is_some() && !self.status.devices.iter().any(|d| d.id == device) {
                return Err("Устройство не найдено.".into());
            }
            // A reinstalled client may present a known UUID with a new token.
            // The operator must explicitly select that panel before replacing it.
            let permissions = self.permissions.as_ref().map_err(Clone::clone)?;
            if (target.is_none() && self.status.devices.iter().any(|d| d.id == id))
                || permissions.grants.iter().any(|g| {
                    g.device.id == id && g.transport == pending.transport && g.panel_id() != device
                })
            {
                return Err("Выберите ранее подключённое устройство.".into());
            }
            let initial = self.panel("")?.saved.as_ref().clone();
            self.update_access(dir, |p| {
                if let Some(panel) = target {
                    if let Some(existing) = p.devices().iter().find(|d| d.id == panel) {
                        p.names
                            .entry(panel.to_owned())
                            .or_insert_with(|| existing.name.clone());
                    }
                }
                p.allow(Grant {
                    device: pending.device,
                    panel_id: target.map(str::to_owned),
                    transport: pending.transport,
                    token_hash: pending.token_hash,
                })
            })?;
            self.status
                .connections
                .retain(|c| c.device.id != device || c.transport != pending.transport);
            self.panels
                .entry(device.to_string())
                .or_insert_with(|| Panel::new(initial));
        }
        self.status.requests.remove(index);
        Ok(())
    }

    fn revoke(&mut self, dir: &Path, id: &str) -> Result<bool, String> {
        if !self.status.devices.iter().any(|d| d.id == id) {
            return Err("Устройство не найдено.".into());
        }
        self.update_access(dir, |p| p.grants.retain(|g| g.panel_id() != id))?;
        self.status.requests.retain(|p| p.device.id != id);
        self.status.connections.retain(|c| c.device.id != id);
        let mut detached = false;
        if let Some(panel) = self.panels.get_mut(id) {
            panel.preview(None);
            // Keep the last local copy for re-pairing. A forgotten phone must
            // no longer receive template updates or prevent template deletion.
            detached = !panel.saved.links.is_empty();
            Arc::make_mut(&mut panel.saved).links.clear();
        }
        self.status.pages.remove(id);
        Ok(detached)
    }
}

pub struct Mobile {
    dir: PathBuf,
    samples: Samples,
    session: Mutex<Session>,
    writer: Mutex<()>,
    wake: mpsc::Sender<()>,
}

fn load(dir: PathBuf, samples: Samples, ru: bool) -> (Mobile, mpsc::Receiver<()>) {
    let library = Library::open(&dir, ru);
    let permissions = Permissions::open(&dir);
    let mut status = Status {
        port: PORT,
        ..Default::default()
    };
    match &permissions {
        Ok(p) => {
            status.enabled = p.enabled;
            status.devices = p.devices();
        }
        Err(e) => status.warning = e.clone(),
    }
    let (panels, serial, profile_error) = match library {
        Ok(mut book) => {
            // Recovery after an interruption between revoking credentials
            // and persisting the corresponding detached layout copies.
            if permissions.is_ok() {
                for (id, saved) in &mut book.profiles {
                    if !id.is_empty() && !status.devices.iter().any(|d| d.id == *id) {
                        saved.links.clear();
                    }
                }
            }
            for d in &status.devices {
                if !book.profiles.contains_key(&d.id) {
                    book.profiles
                        .insert(d.id.clone(), book.profiles[""].clone());
                }
            }
            (
                book.profiles
                    .into_iter()
                    .map(|(id, s)| (id, Panel::new(s)))
                    .collect(),
                book.serial,
                None,
            )
        }
        Err(e) => (BTreeMap::new(), 0, Some(e)),
    };
    let (wake, wait) = mpsc::channel();
    let mobile = Mobile {
        dir,
        samples,
        wake,
        writer: Mutex::new(()),
        session: Mutex::new(Session {
            panels,
            serial,
            profile_error,
            permissions,
            status,
            generation: 0,
        }),
    };
    (mobile, wait)
}

pub fn start(app: &AppHandle, dir: PathBuf, samples: Samples, ru: bool) {
    let (mobile, wait) = load(dir, samples, ru);
    app.manage(mobile);
    let app = app.clone();
    thread::spawn(move || server::run(app, wait));
}

impl Mobile {
    fn saved_copy(&self, id: &str) -> Result<Saved, String> {
        let saved = self.session.lock().unwrap().panel(id)?.saved.clone();
        Ok(saved.as_ref().clone())
    }

    // Writers are serialized, but encoding and durable storage never block a
    // different client's telemetry or the driving input thread.
    fn change(
        &self,
        app: &impl Events,
        lease: Option<u64>,
        action: impl FnOnce(&mut Library) -> Result<(), String>,
    ) -> Result<(), String> {
        let _guard = self.writer.lock().unwrap();
        let (serial, devices, snapshot) = {
            let s = self.session.lock().unwrap();
            s.panel("")?;
            if lease.is_some_and(|id| !s.connected(id)) {
                return Err("Устройство не найдено.".into());
            }
            let snapshot: BTreeMap<_, _> = s
                .panels
                .iter()
                .map(|(id, p)| (id.clone(), p.saved.clone()))
                .collect();
            (s.serial, s.status.devices.clone(), snapshot)
        };
        let (active, archived) = snapshot
            .iter()
            .map(|(id, saved)| (id.clone(), saved.as_ref().clone()))
            .partition::<BTreeMap<_, _>, _>(|(id, _)| {
                id.is_empty() || devices.iter().any(|d| d.id == *id)
            });
        let mut book = Library::from_profiles(serial, active);
        action(&mut book)?;
        book.profiles.extend(archived);
        book.write(&self.dir)?;
        let updates: Vec<_> = book
            .profiles
            .into_iter()
            .filter(|(id, saved)| saved.revision != snapshot[id].revision)
            .map(|(id, saved)| (id, Panel::new(saved)))
            .collect();
        let mut events = Vec::new();
        let mut s = self.session.lock().unwrap();
        s.serial = book.serial;
        for (id, mut next) in updates {
            next.version = s.panels[&id].version + 1;
            if snapshot[&id].profile["activeLayoutId"] != next.saved.profile["activeLayoutId"] {
                s.status.pages.remove(&id);
            }
            events.push((id.clone(), next.saved.clone()));
            s.panels.insert(id, next);
        }
        s.notify(app);
        drop(s);
        for (id, saved) in events {
            app.saved(&id, &saved);
        }
        Ok(())
    }
}

#[tauri::command]
pub fn get_mobile_profile(
    window: WebviewWindow,
    state: State<Mobile>,
    device_id: Option<String>,
) -> Result<Saved, String> {
    main_only(&window)?;
    state.saved_copy(device_id.as_deref().unwrap_or(""))
}

#[tauri::command]
pub fn save_mobile_profile(
    window: WebviewWindow,
    state: State<Mobile>,
    device_id: Option<String>,
    profile: Value,
    revision: u64,
) -> Result<Saved, String> {
    main_only(&window)?;
    let id = device_id.as_deref().unwrap_or("");
    state.change(window.app_handle(), None, |b| b.save(id, profile, revision))?;
    state.saved_copy(id)
}

#[tauri::command]
pub fn preview_mobile_profile(
    window: WebviewWindow,
    state: State<Mobile>,
    device_id: Option<String>,
    profile: Option<Value>,
    revision: Option<u64>,
) -> Result<(), String> {
    main_only(&window)?;
    if let Some(value) = &profile {
        profile::validate(value)?;
    }
    let mut s = state.session.lock().unwrap();
    let panel = s
        .panels
        .get_mut(device_id.as_deref().unwrap_or(""))
        .ok_or("Устройство не найдено.")?;
    if let Some(version) = revision {
        panel.saved.check(version)?
    }
    panel.preview(profile);
    Ok(())
}

#[tauri::command]
pub fn distribute_mobile_layout(
    window: WebviewWindow,
    state: State<Mobile>,
    device_id: String,
    revision: u64,
    targets: Vec<String>,
    linked: bool,
) -> Result<(), String> {
    main_only(&window)?;
    state.change(window.app_handle(), None, |b| {
        b.distribute(&device_id, revision, &targets, linked)
    })
}

#[tauri::command]
pub fn manage_mobile_link(
    window: WebviewWindow,
    state: State<Mobile>,
    device_id: String,
    layout_id: String,
    revision: u64,
    detach: bool,
    path: Option<Vec<String>>,
) -> Result<Saved, String> {
    main_only(&window)?;
    state.change(window.app_handle(), None, |b| {
        b.manage(&device_id, revision, &layout_id, detach, path.as_deref())
    })?;
    state.saved_copy(&device_id)
}

#[tauri::command]
pub fn rename_mobile(
    window: WebviewWindow,
    state: State<Mobile>,
    id: String,
    name: String,
) -> Result<Status, String> {
    main_only(&window)?;
    let mut s = state.session.lock().unwrap();
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 64
        || name.chars().any(char::is_control)
        || !s.status.devices.iter().any(|d| d.id == id)
    {
        return Err("Проверьте название устройства.".into());
    }
    s.update_access(&state.dir, |p| {
        p.names.insert(id.clone(), name.into());
    })?;
    if let Some(c) = s.status.connections.iter_mut().find(|c| c.device.id == id) {
        c.device.name = name.into();
    }
    s.notify(window.app_handle());
    Ok(s.status.clone())
}

#[tauri::command]
pub fn get_mobile_status(window: WebviewWindow, state: State<Mobile>) -> Result<Status, String> {
    main_only(&window)?;
    Ok(state.session.lock().unwrap().status.clone())
}

#[tauri::command]
pub fn set_mobile_enabled(
    window: WebviewWindow,
    state: State<Mobile>,
    enabled: bool,
) -> Result<Status, String> {
    main_only(&window)?;
    let mut s = state.session.lock().unwrap();
    if s.status.enabled != enabled {
        s.update_access(&state.dir, |p| p.enabled = enabled)?;
        s.generation += 1;
        s.status.requests.clear();
        s.status.connections.clear();
        s.status.bluetooth = false;
        s.status.endpoints.clear();
        s.status.warning.clear();
        for panel in s.panels.values_mut().filter(|p| p.preview) {
            panel.preview(None);
        }
        state.wake.send(()).map_err(|e| e.to_string())?;
        s.notify(window.app_handle());
    }
    Ok(s.status.clone())
}

#[tauri::command]
pub fn approve_mobile(
    window: WebviewWindow,
    state: State<Mobile>,
    id: String,
    code: String,
    accept: bool,
    target: Option<String>,
) -> Result<Status, String> {
    main_only(&window)?;
    let _guard = state.writer.lock().unwrap();
    let mut s = state.session.lock().unwrap();
    s.approve(&state.dir, &id, &code, accept, target.as_deref())?;
    s.notify(window.app_handle());
    Ok(s.status.clone())
}

#[tauri::command]
pub fn revoke_mobile(
    window: WebviewWindow,
    state: State<Mobile>,
    id: String,
) -> Result<Status, String> {
    main_only(&window)?;
    let detached = {
        let _guard = state.writer.lock().unwrap();
        let mut s = state.session.lock().unwrap();
        let detached = s.revoke(&state.dir, &id)?;
        s.notify(window.app_handle());
        detached
    };
    if detached {
        state.change(window.app_handle(), None, |_| Ok(()))?;
    }
    Ok(state.session.lock().unwrap().status.clone())
}

#[tauri::command]
pub fn turn_mobile_page(
    window: WebviewWindow,
    state: State<Mobile>,
    step: i8,
    device_id: Option<String>,
) -> Result<Status, String> {
    main_only(&window)?;
    let mut s = state.session.lock().unwrap();
    if !matches!(step, -1 | 1) {
        return Err("Неверное направление.".into());
    }
    s.turn(device_id.as_deref().unwrap_or(""), &[], step)?;
    s.notify(window.app_handle());
    Ok(s.status.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: &str, transport: Transport, token: u8) -> Pending {
        Pending {
            device: Device {
                id: id.into(),
                name: "Phone".into(),
            },
            transport,
            token_hash: [token; 32],
            code: "code".into(),
            lease: token.into(),
        }
    }

    #[test]
    fn reinstall_restores_the_panel_but_replaces_the_old_network_grant() {
        let dir = tempfile::tempdir().unwrap();
        let (mobile, _) = load(dir.path().into(), Default::default(), true);
        let mut s = mobile.session.lock().unwrap();
        for (id, transport, token, target) in [
            ("before", Transport::Tcp, 1, None),
            ("bt", Transport::Bluetooth, 2, Some("before")),
            ("tablet", Transport::Tcp, 3, None),
        ] {
            s.status.requests.push(request(id, transport, token));
            s.approve(dir.path(), id, "code", true, target).unwrap();
        }
        let old = s.permissions.as_ref().unwrap().grants[0].clone();
        let mut book = Library::from_profiles(
            0,
            s.panels
                .iter()
                .map(|(id, panel)| (id.clone(), panel.saved.as_ref().clone()))
                .collect(),
        );
        book.distribute("", 0, &["before".into()], true).unwrap();
        let mut profile = book.profiles["before"].profile.clone();
        let layout = profile["activeLayoutId"].as_str().unwrap().to_owned();
        profile["layouts"][&layout]["name"] = "Rain".into();
        book.save("before", profile.clone(), 1).unwrap();
        book.write(dir.path()).unwrap();

        let (pc, _) = load(dir.path().into(), Default::default(), true);
        let mut s = pc.session.lock().unwrap();
        s.status.requests.push(request("after", Transport::Tcp, 4));
        s.approve(dir.path(), "after", "code", true, Some("before"))
            .unwrap();
        let permissions = Permissions::open(dir.path()).unwrap();
        assert!(!permissions.trusted(&old));
        assert_eq!(permissions.grants.len(), 3);
        let new = permissions
            .grants
            .iter()
            .find(|g| g.device.id == "after")
            .unwrap();
        let id = permissions.resolve(new).unwrap().id;
        assert_eq!(id, "before");
        let saved = s.panel(&id).unwrap().saved.as_ref();
        assert_eq!(saved.profile, profile);
        assert_eq!(saved.revision, 2);
        assert_eq!(saved.links[&layout].template, "default");
        assert!(
            saved.links[&layout]
                .overrides
                .contains(&vec!["name".into()])
        );
    }

    #[test]
    fn a_second_transport_requires_confirmation_and_preserves_the_panel_name() {
        let dir = tempfile::tempdir().unwrap();
        let (mobile, _) = load(dir.path().into(), Default::default(), true);
        let mut s = mobile.session.lock().unwrap();
        s.status.requests.push(request("wifi", Transport::Tcp, 1));
        s.approve(dir.path(), "wifi", "code", true, None).unwrap();
        s.update_access(dir.path(), |p| {
            p.names.insert("wifi".into(), "Centre".into());
        })
        .unwrap();
        s.status
            .requests
            .push(request("bt", Transport::Bluetooth, 2));
        s.approve(dir.path(), "bt", "code", true, Some("wifi"))
            .unwrap();
        s.status.requests.push(request("wifi", Transport::Tcp, 3));
        assert!(s.approve(dir.path(), "wifi", "code", true, None).is_err());
        s.approve(dir.path(), "wifi", "code", false, None).unwrap();
        let permissions = Permissions::open(dir.path()).unwrap();
        assert_eq!(permissions.devices().len(), 1);
        assert_eq!(permissions.grants.len(), 2);
        for g in &permissions.grants {
            let panel = permissions.resolve(g).unwrap();
            assert_eq!(panel.id, "wifi");
            assert_eq!(panel.name, "Centre");
        }
        assert_eq!(s.panels.len(), 2); // PC library and one physical screen
        s.revoke(dir.path(), "wifi").unwrap();
        assert!(Permissions::open(dir.path()).unwrap().grants.is_empty());
    }
}
