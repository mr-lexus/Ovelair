#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod config;
mod driving_hud;
mod game_setup;
mod mobile;
mod page_input;
mod platform;
mod runtime;
mod signals;
mod telemetry;
mod updates;
use config::{DEFAULT_KEY, DEFAULT_VISIBILITY_KEY, FALLBACK_VISIBILITY_KEY, Saved, Store};
use runtime::{Frame, Shared};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, ipc::Channel, menu::{CheckMenuItem, MenuItem}};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

const EDIT: usize = 0;
const VISIBILITY: usize = 1;

struct HudMenu {
    visibility: CheckMenuItem<tauri::Wry>,
    open: MenuItem<tauri::Wry>,
    edit: MenuItem<tauri::Wry>,
    quit: MenuItem<tauri::Wry>,
}

fn tray_labels(ru: bool) -> [&'static str; 4] {
    if ru {
        ["Показывать HUD", "Открыть Ovelair", "Редактор оверлея", "Выход"]
    } else {
        ["Show HUD", "Open Ovelair", "Overlay editor", "Quit"]
    }
}

impl HudMenu {
    fn translate(&self, ru: bool) {
        let [visibility, open, edit, quit] = tray_labels(ru);
        let _ = self.visibility.set_text(visibility);
        let _ = self.open.set_text(open);
        let _ = self.edit.set_text(edit);
        let _ = self.quit.set_text(quit);
    }
}

fn configured_keys(config: Option<&Value>) -> [&str; 2] {
    let edit = config
        .and_then(|v| v["shortcut"].as_str())
        .unwrap_or(DEFAULT_KEY);
    let visibility = config
        .and_then(|v| v["visibilityShortcut"].as_str())
        .unwrap_or_else(|| {
            if edit.parse::<Shortcut>().ok() == DEFAULT_VISIBILITY_KEY.parse().ok() {
                FALLBACK_VISIBILITY_KEY
            } else {
                DEFAULT_VISIBILITY_KEY
            }
        });
    [edit, visibility]
}

fn assignments(
    before: [Option<Shortcut>; 2],
    configured: [Option<Shortcut>; 2],
    wanted: [Shortcut; 2],
) -> [Option<Shortcut>; 2] {
    std::array::from_fn(|i| {
        let key = Some(wanted[i]);
        // An existing key can change roles without re-registering it. Leave a key
        // that failed at startup alone until the user actually changes its binding.
        if before.contains(&key) || configured[i] != key || before[i].is_some() {
            key
        } else {
            None
        }
    })
}

#[tauri::command]
fn subscribe(
    window: WebviewWindow,
    shared: State<Shared>,
    channel: Channel<Frame>,
) -> Result<(), String> {
    let mut s = shared.lock().unwrap();
    channel.send(s.frame.clone()).map_err(|e| e.to_string())?;
    s.subscribers.insert(window.label().to_owned(), channel);
    Ok(())
}
#[tauri::command]
fn get_system_locale() -> &'static str {
    if unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x03ff == 0x19 {
        "ru"
    } else {
        "en"
    }
}

fn use_russian(config: Option<&Value>) -> bool {
    match config {
        Some(profile) => profile["locale"].as_str() != Some("en"),
        None => get_system_locale() == "ru",
    }
}

#[tauri::command]
fn get_config(store: State<Store>) -> Result<Saved, String> {
    store.read()
}
#[tauri::command]
fn get_track_path(shared: State<Shared>) -> Option<telemetry::TrackPath> {
    shared.lock().unwrap().frame.telemetry.track_path.clone()
}
#[tauri::command]
async fn save_config(app: AppHandle, config: Value, revision: u64) -> Result<Saved, String> {
    // The tray, hotkey and both windows serialize profile writes on the same thread.
    let (tx, mut rx) = tauri::async_runtime::channel(1);
    let target = app.clone();
    app.run_on_main_thread(move || {
        let _ = tx.try_send(commit_profile(&target, config, revision));
    })
    .map_err(|e| e.to_string())?;
    rx.recv()
        .await
        .ok_or_else(|| String::from("Запись профиля прервана"))?
}

fn commit_profile(app: &AppHandle, config: Value, revision: u64) -> Result<Saved, String> {
    let store = app.state::<Store>();
    let previous = store.read()?;
    if previous.revision != revision {
        return Err("Профиль изменился. Откройте редактор заново.".into());
    }
    let keys = configured_keys(Some(&config));
    let parse = |value: &str| {
        value
            .parse::<Shortcut>()
            .map_err(|_| format!("Некорректная горячая клавиша: {value}"))
    };
    let wanted = [parse(keys[EDIT])?, parse(keys[VISIBILITY])?];
    if wanted[EDIT] == wanted[VISIBILITY] {
        return Err("У редактора и показа HUD должны быть разные горячие клавиши.".into());
    }
    page_input::validate_config(&config, &wanted)?;
    let shared = app.state::<Shared>();
    let before = shared.lock().unwrap().shortcuts;
    let configured = configured_keys(previous.config.as_ref()).map(|key| key.parse().ok());
    let after = assignments(before, configured, wanted);
    let hotkeys = app.global_shortcut();
    let mut added = Vec::new();
    let rollback = |added: Vec<Shortcut>| {
        for key in added {
            let _ = hotkeys.unregister(key);
        }
    };
    for (i, key) in after.iter().copied().enumerate() {
        if let Some(new) = key.filter(|_| !before.contains(&key)) {
            if let Err(e) = hotkeys.register(new) {
                rollback(added);
                return Err(format!("Горячая клавиша {} недоступна: {e}", keys[i]));
            }
            added.push(new);
        }
    }
    let shortcut_notice = after
        .iter()
        .zip(keys)
        .filter_map(|(bound, key)| {
            bound
                .is_none()
                .then(|| format!("Горячая клавиша {key} недоступна"))
        })
        .collect::<Vec<_>>()
        .join(". ");
    let saved = match store.save(config, revision) {
        Ok(v) => v,
        Err(e) => {
            rollback(added);
            return Err(e);
        }
    };
    let enabled = saved
        .config
        .as_ref()
        .and_then(|v| v["hudEnabled"].as_bool())
        .unwrap_or(true);
    {
        let mut s = shared.lock().unwrap();
        s.set_profile(saved.config.clone());
        s.shortcuts = after;
        s.shortcut_notice = shortcut_notice;
        s.hud_enabled = enabled;
        s.notice.clear();
    }
    for key in before
        .into_iter()
        .flatten()
        .filter(|key| !after.contains(&Some(*key)))
    {
        let _ = hotkeys.unregister(key);
    }
    let _ = app.state::<HudMenu>().visibility.set_checked(enabled);
    if use_russian(previous.config.as_ref()) != use_russian(saved.config.as_ref()) {
        app.state::<HudMenu>().translate(use_russian(saved.config.as_ref()));
    }
    let _ = app.emit("config-saved", &saved);
    Ok(saved)
}

fn toggle_visibility(app: &AppHandle) -> Result<(), String> {
    let saved = app.state::<Store>().read()?;
    let visibility_key = configured_keys(saved.config.as_ref())[VISIBILITY].to_string();
    let first = saved.config.is_none();
    let ru = use_russian(saved.config.as_ref());
    let mut config = config::promote_for_visibility(saved.config, &visibility_key);
    if first {
        config["locale"] = Value::String(if ru { "ru" } else { "en" }.into());
        if !ru {
            config["layouts"]["default"]["name"] = Value::String("Default".into());
        }
    }
    config["hudEnabled"] = Value::Bool(config["hudEnabled"] != true);
    commit_profile(app, config, saved.revision)?;
    Ok(())
}

#[tauri::command]
fn open_trainer(window: WebviewWindow, russian: bool) -> Result<(), String> {
    main_only(&window)?;
    let url = if russian { "https://mr-lexus.github.io/SimGym/ru/" } else { "https://mr-lexus.github.io/SimGym/" };
    std::process::Command::new("explorer.exe").arg(url).spawn().map(|_| ()).map_err(|e|e.to_string())
}

fn main_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Настройка доступна в главном окне.".into());
    }
    Ok(())
}

#[tauri::command]
fn get_autostart(window: WebviewWindow) -> Result<bool, String> {
    main_only(&window)?;
    window.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_autostart(window: WebviewWindow, enabled: bool) -> Result<bool, String> {
    main_only(&window)?;
    let manager = window.autolaunch();
    if manager.is_enabled().map_err(|e| e.to_string())? != enabled {
        if enabled {
            manager.enable()
        } else {
            manager.disable()
        }
        .map_err(|e| e.to_string())?;
    }
    manager.is_enabled().map_err(|e| e.to_string())
}
#[tauri::command]
async fn save_steering_log(
    window: WebviewWindow,
    log: State<'_, telemetry::steering_log::Recording>,
) -> Result<String, String> {
    main_only(&window)?;
    let snapshot = log.lock().unwrap().clone();
    if snapshot.is_empty() {
        return Err("Нет данных заезда. Начните движение в игре.".into());
    }
    let dir = window.path().document_dir().map_err(|e| e.to_string())?.join("Ovelair");
    tauri::async_runtime::spawn_blocking(move || snapshot.save(&dir))
        .await
        .map_err(|e| e.to_string())?
        .map(|path| path.display().to_string())
        .map_err(|e| format!("Не удалось сохранить запись руля: {e}"))
}
#[tauri::command]
fn set_demo(shared: State<Shared>, enabled: bool) {
    let mut s = shared.lock().unwrap();
    s.editing = false;
    s.edit_entry = None;
    s.demo = enabled;
    s.latency.clear();
}
#[tauri::command]
fn edit_overlay(shared: State<Shared>) -> Result<(), String> {
    runtime::toggle_editor(&shared)
}
#[tauri::command]
fn end_edit(shared: State<Shared>) {
    runtime::finish_edit(&mut shared.lock().unwrap());
}
#[tauri::command]
async fn render_preview(
    request: acc_overlay::hud::Request,
) -> Result<acc_overlay::hud::Preview, String> {
    tauri::async_runtime::spawn_blocking(move || acc_overlay::hud::render_preview(request))
        .await
        .map_err(|e| e.to_string())?
}
fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn run_tray_action(app: &AppHandle, run: impl FnOnce() -> Result<(), String>) {
    let shared = app.state::<Shared>();
    if let Err(error) = run() {
        let enabled = {
            let mut s = shared.lock().unwrap();
            s.notice = error;
            s.hud_enabled
        };
        let _ = app.state::<HudMenu>().visibility.set_checked(enabled);
        show_main(app);
    } else {
        shared.lock().unwrap().notice.clear();
    }
}

fn main() {
    tauri::Builder::default()
        .manage(updates::Updates::default())
        .plugin(tauri_plugin_updater::Builder::new().pubkey(include_str!("../updater.pub").trim()).build())
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|a| a == "--tray") {
                show_main(app);
            }
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                // NSIS removes this Run entry using the installed product name.
                .app_name("ACCOverlay")
                .arg("--tray")
                .build(),
        )
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, key, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    let target = app.clone();
                    let key = *key;
                    let _ = app.run_on_main_thread(move || {
                        let shared = target.state::<Shared>();
                        let active = {
                            let mut s = shared.lock().unwrap();
                            if let Some((_, channel)) = s.capture.take() {
                                drop(s);
                                let _ = channel.send(Err(page_input::CONFLICT.into()));
                                return;
                            }
                            s.shortcuts
                        };
                        if active[EDIT] == Some(key) {
                            run_tray_action(&target, || runtime::toggle_editor(&shared));
                        } else if active[VISIBILITY] == Some(key) {
                            run_tray_action(&target, || toggle_visibility(&target));
                        }
                    });
                })
                .build(),
        )
        .setup(|app| {
            use tauri::{
                menu::{Menu, MenuItem},
                tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
            };
            let profile_dir = std::env::var_os("ACCOVERLAY_CONFIG_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or(app.path().app_config_dir()?);
            let store = Store::open(profile_dir.join("profiles.json"));
            let saved = store.read().ok();
            let profile = saved.as_ref().and_then(|s| s.config.as_ref());
            let keys = configured_keys(profile);
            let enabled = profile
                .and_then(|v| v["hudEnabled"].as_bool())
                .unwrap_or(true);
            let shared = Shared::default();
            {
                let mut s = shared.lock().unwrap();
                s.hud_enabled = enabled;
                if let Some(saved) = &saved {
                    let locale = if use_russian(profile) { "ru" } else { "en" };
                    let mut config = config::promote_for_visibility(saved.config.clone(), DEFAULT_VISIBILITY_KEY);
                    config["locale"] = serde_json::json!(locale);
                    s.set_profile(Some(config));
                }
                let mut notices = Vec::new();
                for (i, key) in keys.into_iter().enumerate() {
                    match key.parse::<Shortcut>() {
                        Ok(parsed) => match app.global_shortcut().register(parsed) {
                            Ok(()) => s.shortcuts[i] = Some(parsed),
                            Err(e) => {
                                notices.push(format!("Горячая клавиша {key} недоступна: {e}"))
                            }
                        },
                        Err(_) => notices.push(format!("Некорректная горячая клавиша: {key}")),
                    }
                }
                s.shortcut_notice = notices.join(". ");
            }
            app.manage(store);
            app.manage(shared.clone());
            let [visibility, open, edit, quit] = tray_labels(use_russian(profile));
            let items = HudMenu {
                visibility: CheckMenuItem::with_id(app, "visibility", visibility, true, enabled, None::<&str>)?,
                open: MenuItem::with_id(app, "open", open, true, None::<&str>)?,
                edit: MenuItem::with_id(app, "edit", edit, true, None::<&str>)?,
                quit: MenuItem::with_id(app, "quit", quit, true, None::<&str>)?,
            };
            let menu = Menu::with_items(app, &[&items.open, &items.edit, &items.visibility, &items.quit])?;
            app.manage(items);
            TrayIconBuilder::new()
                .icon(tauri::image::Image::new(
                    include_bytes!("../icons/tray.rgba"),
                    32,
                    32,
                ))
                .tooltip("Ovelair")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        show_main(tray.app_handle());
                    }
                })
                .on_menu_event(|app, e| match e.id.as_ref() {
                    "open" => show_main(app),
                    "edit" => {
                        run_tray_action(app, || runtime::toggle_editor(&app.state::<Shared>()))
                    }
                    "visibility" => run_tray_action(app, || toggle_visibility(app)),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;
            let samples = runtime::Samples::default();
            runtime::start(app.handle(), shared, samples.clone())?;
            mobile::start(app.handle(), profile_dir, samples, use_russian(profile));
            if !std::env::args_os().any(|a| a == "--tray") {
                show_main(app.handle());
            }
            Ok(())
        })
        .on_window_event(|w, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if w.label() == "overlay" {
                    end_edit(w.state::<Shared>());
                } else {
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            open_trainer,
            updates::check_update,
            updates::install_update,
            updates::cancel_update,
            subscribe,
            page_input::turn_dashboard,
            page_input::press_page_key,
            game_setup::game_setup_status,
            game_setup::setup_games,
            game_setup::select_game_folder,
            page_input::capture_button,
            page_input::cancel_capture,
            get_system_locale,
            get_config,
            mobile::get_mobile_profile,
            mobile::save_mobile_profile,
            mobile::preview_mobile_profile,
            mobile::get_mobile_status,
            mobile::set_mobile_enabled,
            mobile::approve_mobile,
            mobile::revoke_mobile,
            mobile::turn_mobile_page,
            mobile::rename_mobile,
            mobile::distribute_mobile_layout,
            mobile::manage_mobile_link,
            get_track_path,
            save_config,
            get_autostart,
            set_autostart,
            save_steering_log,
            set_demo,
            edit_overlay,
            end_edit,
            render_preview
        ])
        .run(tauri::generate_context!())
        .expect("Запуск Ovelair");
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn a_legacy_editor_binding_keeps_priority_over_the_new_default() {
        let legacy = serde_json::json!({"version": 1, "shortcut": "Shift+Ctrl+F9"});
        assert_eq!(
            configured_keys(Some(&legacy)),
            ["Shift+Ctrl+F9", FALLBACK_VISIBILITY_KEY]
        );
    }

    #[test]
    fn bindings_swap_and_unchanged_unavailable_keys_do_not_block_saves() {
        let edit = DEFAULT_KEY.parse::<Shortcut>().unwrap();
        let visibility = DEFAULT_VISIBILITY_KEY.parse::<Shortcut>().unwrap();
        let both = [Some(edit), Some(visibility)];
        assert_eq!(
            assignments(both, both, [visibility, edit]),
            [Some(visibility), Some(edit)]
        );
        assert_eq!(
            assignments([Some(edit), None], both, [edit, visibility]),
            [Some(edit), None]
        );
        assert_eq!(
            assignments([Some(edit), None], both, [visibility, edit]),
            [Some(visibility), Some(edit)]
        );
    }
}
