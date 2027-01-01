use crate::{platform, runtime::Shared};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    ffi::c_void,
    sync::{Arc, LazyLock},
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Manager, State, WebviewWindow, ipc::Channel};
use tauri_plugin_global_shortcut::Shortcut;
use windows::{
    Win32::{
        Devices::HumanInterfaceDevice::*,
        Foundation::HWND,
        System::LibraryLoader::GetModuleHandleW,
        UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT},
    },
    core::{BOOL, Interface, Result as WinResult},
};

pub const CONFLICT: &str = "Эта кнопка уже назначена. Выберите другую.";
mod routing;
pub use routing::swipe;
use routing::{Route, dispatch, routes};
static KEYS: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../src/page-keys.json")).unwrap());

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Button {
    device: String,
    name: String,
    button: u8,
}

#[derive(Clone, Deserialize, Debug)]
#[serde(untagged)]
enum Binding {
    Keyboard(String),
    Wheel(Button),
}
type Bindings = [Option<Binding>; 2];
pub type Capture = Channel<Result<Button, String>>;

fn keyboard(key: &str) -> Option<(i32, [bool; 3])> {
    let mut code = key;
    let modifiers = ["Ctrl+", "Alt+", "Shift+"].map(|prefix| {
        if let Some(rest) = code.strip_prefix(prefix) {
            code = rest;
            true
        } else {
            false
        }
    });
    Some((KEYS[code].as_i64()? as i32, modifiers))
}

fn validate_bindings<'a>(bindings: impl Iterator<Item = &'a Binding>, reserved: &[Shortcut]) -> Result<(), String> {
    let invalid = "Некорректная кнопка листания";
    let mut used = reserved.to_vec();
    let mut buttons = Vec::new();
    for b in bindings {
        match b {
            Binding::Keyboard(key) => {
                keyboard(key).ok_or(invalid)?;
                let shortcut = key.parse::<Shortcut>().map_err(|_| invalid)?;
                if used.contains(&shortcut) {
                    return Err(CONFLICT.into());
                }
                used.push(shortcut);
            }
            Binding::Wheel(b) => {
                if !(1..=128).contains(&b.button)
                    || b.name.encode_utf16().count() > 260
                    || b.device.len() != 32
                    || !b
                        .device
                        .bytes()
                        .all(|v| v.is_ascii_hexdigit() && !v.is_ascii_uppercase())
                {
                    return Err(invalid.into());
                }
                if buttons.contains(&(&b.device, b.button)) {
                    return Err(CONFLICT.into());
                }
                buttons.push((&b.device, b.button));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
fn validate(value: &Value, reserved: &[Shortcut]) -> Result<(), String> {
    let bindings: Bindings = serde_json::from_value(value.clone()).map_err(|_| "Некорректная кнопка листания")?;
    validate_bindings(bindings.iter().flatten(), reserved)
}

pub fn validate_config(profile: &Value, reserved: &[Shortcut]) -> Result<(), String> {
    let routes = routes(profile)?;
    validate_bindings(routes.iter().map(|r| &r.binding), reserved)
}

pub fn advance(current: u8, step: i8) -> u8 {
    (current as i16 + step as i16).rem_euclid(acc_overlay::hud::COCKPIT_PAGES.len() as i16) as u8
}

pub fn start_page(widget: &Value) -> u8 {
    widget["options"]["page"].as_u64().unwrap_or(4) as u8
}

#[tauri::command]
pub fn press_page_key(window: WebviewWindow, shared: State<Shared>, key: String) -> Result<(), String> {
    crate::main_only(&window)?;
    let profile = {
        let state = shared.lock().unwrap();
        if state.capture.is_some() || state.editing { return Ok(()); }
        state.render_profile.clone()
    };
    if let Some(profile) = profile
        && let Some(route) = routes(&profile)?.iter().find(|r| matches!(&r.binding, Binding::Keyboard(k) if k == &key))
    {
        dispatch(window.app_handle(), route, false)?;
    }
    Ok(())
}

#[tauri::command]
pub fn turn_dashboard(shared: State<Shared>, step: i8) {
    shared.lock().unwrap().turn_page(step);
}

#[tauri::command]
pub fn capture_button(window: WebviewWindow, shared: State<Shared>, channel: Capture) -> Result<(), String> {
    crate::main_only(&window)?;
    shared.lock().unwrap().capture = Some((Instant::now() + Duration::from_secs(12), channel));
    Ok(())
}

#[tauri::command]
pub fn cancel_capture(shared: State<Shared>) {
    shared.lock().unwrap().capture = None;
}

// The SDK supplies this data format in dinput8.lib. It maps all 128 button offsets in DIJOYSTATE2.
#[link(name = "dinput8", kind = "static", modifiers = "-bundle")]
#[link(name = "dxguid", kind = "static", modifiers = "-bundle")]
unsafe extern "system" {
    static c_dfDIJoystick2: DIDATAFORMAT;
}

struct Controller {
    device: IDirectInputDevice8W,
    id: String,
    name: String,
    last: Option<[u8; 128]>,
}

unsafe extern "system" fn collect(info: *mut DIDEVICEINSTANCEW, context: *mut c_void) -> BOOL {
    // EnumDevices calls this synchronously with our local vector.
    unsafe { (*context.cast::<Vec<DIDEVICEINSTANCEW>>()).push(*info) };
    BOOL(1)
}

fn direct_input() -> WinResult<IDirectInput8W> {
    let mut raw = std::ptr::null_mut();
    unsafe {
        DirectInput8Create(
            GetModuleHandleW(None)?.into(),
            DIRECTINPUT_VERSION,
            &IDirectInput8W::IID,
            &mut raw,
            None,
        )?;
        Ok(IDirectInput8W::from_raw(raw))
    }
}

fn enumerate(input: &IDirectInput8W) -> WinResult<Vec<DIDEVICEINSTANCEW>> {
    let mut list = Vec::<DIDEVICEINSTANCEW>::new();
    unsafe {
        input.EnumDevices(
            DI8DEVCLASS_GAMECTRL,
            Some(collect),
            std::ptr::from_mut(&mut list).cast(),
            DIEDFL_ATTACHEDONLY,
        )?;
    }
    Ok(list)
}

fn scan(input: &IDirectInput8W, hwnd: isize, devices: &mut Vec<Controller>, wanted: &[&str]) -> WinResult<()> {
    for info in enumerate(input)? {
        let id = format!("{:032x}", info.guidInstance.to_u128());
        if !wanted.is_empty() && !wanted.contains(&id.as_str()) {
            continue;
        }
        if devices.iter().any(|d| d.id == id) {
            continue;
        }
        let mut device = None;
        unsafe {
            if input.CreateDevice(&info.guidInstance, &mut device, None).is_err() {
                continue;
            }
            let Some(device) = device else { continue };
            if device
                .SetDataFormat(std::ptr::addr_of!(c_dfDIJoystick2).cast_mut())
                .and_then(|_| device.SetCooperativeLevel(HWND(hwnd as _), DISCL_NONEXCLUSIVE | DISCL_BACKGROUND))
                .and_then(|_| device.Acquire())
                .is_err()
            {
                continue;
            }
            let len = info
                .tszInstanceName
                .iter()
                .position(|v| *v == 0)
                .unwrap_or(info.tszInstanceName.len());
            devices.push(Controller {
                id,
                device,
                last: None,
                name: String::from_utf16_lossy(&info.tszInstanceName[..len]),
            });
        }
    }
    Ok(())
}

fn new_presses(last: &mut Option<[u8; 128]>, now: [u8; 128], mut press: impl FnMut(u8)) {
    // A held button at focus change or reconnect is not a new press.
    if let Some(before) = last.replace(now) {
        for (i, (&old, &new)) in before.iter().zip(&now).enumerate() {
            if old & 128 == 0 && new & 128 != 0 {
                press(i as u8 + 1);
            }
        }
    }
}

impl Controller {
    fn poll(&mut self, press: impl FnMut(u8)) -> WinResult<()> {
        let mut state = DIJOYSTATE2::default();
        unsafe {
            self.device.Poll()?;
            self.device
                .GetDeviceState(size_of::<DIJOYSTATE2>() as u32, std::ptr::from_mut(&mut state).cast())?;
        }
        new_presses(&mut self.last, state.rgbButtons, press);
        Ok(())
    }
}

fn bindings(profile: &Value) -> Result<Bindings, String> {
    if let Some(keys) = profile.get("pageBindings") {
        return serde_json::from_value(keys.clone()).map_err(|_| "Некорректная кнопка листания".into());
    }
    Ok(["PageUp", "PageDown"].map(|key| Some(Binding::Keyboard(key.into()))))
}

fn down(key: i32) -> bool {
    unsafe { GetAsyncKeyState(key) < 0 }
}

pub fn start(app: AppHandle, shared: Shared, main: isize) {
    // Device enumeration and drivers must never stall telemetry or the drawing thread.
    thread::spawn(move || {
        let mut previous = None;
        let mut bound = Vec::<Route>::new();
        let mut held = Vec::new();
        let mut wheels = Vec::<String>::new();
        let mut input = None;
        let mut devices: Vec<Controller> = Vec::new();
        let mut next_scan = Instant::now();
        loop {
            let foreground = platform::foreground_window();
            let (game, capture, profile) = {
                let mut s = shared.lock().unwrap();
                if s.capture
                    .as_ref()
                    .is_some_and(|(deadline, _)| Instant::now() > *deadline || foreground != main)
                {
                    s.capture = None;
                }
                let game = foreground != 0 && foreground == s.game.hwnd && !s.editing && !s.demo;
                (game, s.capture.is_some(), s.render_profile.clone())
            };
            if let Some(profile) = profile.filter(|v| previous.as_ref().is_none_or(|old| !Arc::ptr_eq(v, old))) {
                bound = routes(&profile).unwrap_or_else(|message| {
                    shared.lock().unwrap().notice = message;
                    Vec::new()
                });
                wheels = bound.iter().filter_map(|r| match &r.binding {
                    Binding::Wheel(b) => Some(b.device.clone()),
                    _ => None,
                }).collect();
                previous = Some(profile);
                held = vec![true; bound.len()];
            }
            let mut pressed_routes = Vec::new();
            for (i, route) in bound.iter().enumerate() {
                let Binding::Keyboard(key) = &route.binding else {
                    continue;
                };
                let Some((vk, modifiers)) = keyboard(key) else { continue };
                let pressed = !game || down(vk);
                if game
                    && pressed
                    && !held[i]
                    && [VK_CONTROL, VK_MENU, VK_SHIFT].map(|v| down(v.0 as i32)) == modifiers
                    && !down(VK_LWIN.0 as i32)
                    && !down(VK_RWIN.0 as i32)
                {
                    pressed_routes.push(route);
                }
                held[i] = pressed;
            }
            let poll = capture || ((game || foreground == main) && !wheels.is_empty());
            if poll {
                if !capture {
                    devices.retain(|d| wheels.contains(&d.id));
                }
                let missing = wheels.iter().any(|id| !devices.iter().any(|d| d.id == *id));
                if (capture || missing) && Instant::now() >= next_scan {
                    next_scan = Instant::now() + Duration::from_secs(2);
                    let result = (|| {
                        if input.is_none() {
                            input = Some(direct_input()?);
                        }
                        let wanted = if capture {
                            Vec::new()
                        } else {
                            wheels.iter().map(String::as_str).collect()
                        };
                        scan(input.as_ref().unwrap(), main, &mut devices, &wanted)
                    })();
                    if let Err(error) = result {
                        input = None;
                        if capture {
                            let pending = shared.lock().unwrap().capture.take();
                            if let Some((_, channel)) = pending {
                                let _ = channel.send(Err(format!("DirectInput: {error}")));
                            }
                        }
                    }
                }
                devices.retain_mut(|device| {
                    let mut pressed = Vec::new();
                    if device.poll(|button| pressed.push(button)).is_err() { return false; }
                    for button in pressed {
                        if capture {
                            let pending = shared.lock().unwrap().capture.take();
                            if let Some((_, channel)) = pending {
                                let _ = channel.send(Ok(Button { device: device.id.clone(), name: device.name.clone(), button }));
                            }
                        } else {
                            for route in &bound {
                                if matches!(&route.binding, Binding::Wheel(v) if device.id == v.device && button == v.button) {
                                    pressed_routes.push(route);
                                }
                            }
                        }
                    }
                    true
                });
            } else if input.is_some() {
                devices.clear();
                input = None;
                next_scan = Instant::now();
            }
            for route in pressed_routes {
                if let Err(message) = dispatch(&app, route, game) {
                    shared.lock().unwrap().notice = message;
                }
            }
            thread::sleep(Duration::from_millis(
                if poll || (game && !bound.is_empty()) {
                    8
                } else {
                    80
                },
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;
    use serde_json::json;

    #[test]
    fn keyboard_map_and_conflicts_match_the_shortcut_parser() {
        for key in KEYS.as_object().unwrap().keys() {
            assert!(validate(&json!([key, null]), &[]).is_ok(), "{key}");
        }
        assert_eq!(keyboard("Ctrl+Shift+KeyQ"), Some((81, [true, false, true])));
        let edit = "Shift+Ctrl+F10".parse().unwrap();
        assert!(validate(&json!(["Ctrl+Shift+F10", null]), &[edit]).is_err());
        assert!(validate(&json!(["KeyA", "KeyA"]), &[]).is_err());
        assert!(validate(&json!(["KeyA", "unknown"]), &[]).is_err());
        assert!(validate(&json!([null]), &[]).is_err());
    }

    #[test]
    fn wheel_buttons_are_device_specific_and_one_based() {
        let mut a = json!({"device":"a".repeat(32),"button":128,"name":"Wheel"});
        let b = json!({"device":"b".repeat(32),"button":128,"name":"Wheel"});
        assert!(validate(&json!([a, b]), &[]).is_ok());
        assert!(validate(&json!([a, a]), &[]).is_err());
        for i in [0, 129] {
            a["button"] = json!(i);
            assert!(validate(&json!([a, null]), &[]).is_err());
        }
    }

    #[test]
    fn direct_input_can_start_and_enumerate_controllers() {
        let api = direct_input().unwrap();
        enumerate(&api).unwrap();
        unsafe {
            assert_eq!(c_dfDIJoystick2.dwDataSize as usize, size_of::<DIJOYSTATE2>());
        }
    }

    #[test]
    fn holding_or_reconnecting_does_not_repeat_a_button() {
        let mut last = None;
        let mut state = [0; 128];
        state[127] = 128;
        let mut presses = Vec::new();
        for sample in [state, state, [0; 128], state, state, [0; 128], state] {
            new_presses(&mut last, sample, |button| presses.push(button));
        }
        assert_eq!(presses, [128, 128]);
    }

    #[test]
    fn page_turns_wrap_without_editing_the_saved_start_page() {
        let mut s = Runtime::default();
        let profile = json!({"activeLayoutId":"a","layouts":{"a":{"extras":[
            {"key":"dash-vector","options":{"page":2}}
        ]}}});
        assert!(bindings(&profile).unwrap().iter().all(Option::is_some));
        s.set_profile(Some(profile.clone()));
        s.turn_page(-1);
        assert_eq!(s.page_offset, 4);
        assert_eq!(s.render_profile.as_deref(), Some(&profile));
        s.turn_page(1);
        assert_eq!(s.page_offset, 0);
        s.turn_page(1);
        s.set_profile(Some(profile));
        assert_eq!(s.page_offset, 1);
        s.set_profile(Some(json!({"activeLayoutId":"b"})));
        assert_eq!(s.page_offset, 0);
    }
}
