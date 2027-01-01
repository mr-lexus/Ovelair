use crate::{Shared, main_only, signals::Phase};
use semver::Version;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{sync::Mutex, time::Duration};
use tauri::{Manager, WebviewWindow, ipc::Channel};
use tauri_plugin_updater::{Update, UpdaterExt};

const HOST: &str = "https://mr-lexus.github.io/Ovelair/updates";
const DOWNLOADS: &str = "https://github.com/mr-lexus/Ovelair/releases/download";
const MAX: u64 = 128 * 1024 * 1024;
#[derive(Default)]
pub struct Updates {
    offer: Mutex<Option<Update>>,
    abort: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}
#[derive(Serialize)]
pub struct Offer {
    version: String,
    bytes: u64,
    notes: String,
}
fn allowed(channel: &str, next: &Version, current: &Version) -> bool {
    next > current
        && match channel {
            "stable" => next.pre.is_empty(),
            "beta" => next
                .pre
                .as_str()
                .strip_prefix("beta.")
                .is_some_and(|s| s.parse::<u32>().is_ok()),
            _ => false,
        }
}
fn validate(update: &Update, channel: &str) -> Result<Offer, String> {
    let metadata = &update.raw_json;
    let version = &update.version;
    let expected = format!("{DOWNLOADS}/v{version}/Ovelair-Windows-{version}-x64-setup.exe");
    let bytes = metadata["bytes"].as_u64().unwrap_or_default();
    let sha = metadata["sha256"].as_str().unwrap_or_default();
    if metadata["channel"] != channel
        || metadata["platform"] != "windows-x86_64"
        || update.download_url.as_str() != expected
        || update.signature.is_empty()
        || sha.len() != 64
        || !sha.bytes().all(|b| b.is_ascii_hexdigit())
        || !(1..=MAX).contains(&bytes)
    {
        return Err("invalid".into());
    }
    Ok(Offer {
        version: version.clone(),
        bytes,
        notes: update
            .body
            .as_deref()
            .unwrap_or("")
            .chars()
            .take(1500)
            .collect(),
    })
}
#[tauri::command]
pub async fn check_update(window: WebviewWindow, channel: String) -> Result<Option<Offer>, String> {
    main_only(&window)?;
    if !matches!(channel.as_str(), "stable" | "beta") {
        return Err("invalid".into());
    }
    let endpoint =
        tauri::Url::parse(&format!("{HOST}/windows-{channel}.json")).map_err(|_| "invalid")?;
    let selected = channel.clone();
    let updater = window
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|_| "invalid")?
        .timeout(Duration::from_secs(60))
        .version_comparator(move |current, remote| allowed(&selected, &remote.version, &current))
        .build()
        .map_err(|_| "invalid")?;
    let update = updater.check().await.map_err(|_| "network")?;
    let offer = update.as_ref().map(|u| validate(u, &channel)).transpose()?;
    *window.state::<Updates>().offer.lock().unwrap() = update;
    Ok(offer)
}
fn idle(window: &WebviewWindow) -> Result<(), String> {
    let state = window.state::<Shared>();
    let s = state.lock().unwrap();
    if s.editing
        || matches!(
            s.frame.telemetry.phase,
            Phase::Live | Phase::Paused | Phase::Stale
        )
    {
        return Err("busy".into());
    }
    Ok(())
}
#[tauri::command]
pub fn cancel_update(window: WebviewWindow) -> Result<(), String> {
    main_only(&window)?;
    if let Some(abort) = window.state::<Updates>().abort.lock().unwrap().take() {
        abort();
    }
    Ok(())
}
#[tauri::command]
pub async fn install_update(
    window: WebviewWindow,
    channel: String,
    version: String,
    progress: Channel<u64>,
) -> Result<(), String> {
    main_only(&window)?;
    idle(&window)?;
    let state = window.state::<Updates>();
    let update = state.offer.lock().unwrap().clone().ok_or("invalid")?;
    let offer = validate(&update, &channel)?;
    if offer.version != version {
        return Err("invalid".into());
    }
    let size = offer.bytes;
    let task = {
        let mut slot = state.abort.lock().unwrap();
        if slot.is_some() {
            return Err("busy".into());
        }
        let download = update.clone();
        let handle = tauri::async_runtime::spawn(async move {
            let mut written = 0;
            let data = download
                .download(
                    |chunk, _| {
                        written += chunk as u64;
                        let _ = progress.send(written);
                    },
                    || {},
                )
                .await
                .map_err(|_| "verify")?;
            Ok::<_, &str>(data)
        });
        let cancel = handle.inner().abort_handle();
        *slot = Some(Box::new(move || cancel.abort()));
        handle
    };
    let result = task.await;
    if state.abort.lock().unwrap().take().is_none() {
        return Err("cancel".into());
    }
    let data = result.map_err(|_| "cancel")??;
    if data.len() as u64 != size
        || update.raw_json["sha256"] != format!("{:x}", Sha256::digest(&data))
    {
        return Err("verify".into());
    }
    idle(&window)?;
    update.install(data).map_err(|_| "install".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn follows_installed_channel_without_rolling_back() {
        let a = Version::parse("0.7.0-beta.1").unwrap();
        let b = Version::parse("0.7.0-beta.2").unwrap();
        let stable = Version::parse("0.7.0").unwrap();
        assert!(allowed("beta", &b, &a));
        assert!(!allowed("beta", &a, &b));
        assert!(allowed("stable", &stable, &b));
        assert!(!allowed("stable", &b, &a));
        assert!(!allowed("beta", &b, &stable));
        assert!(!allowed("stable", &stable, &stable));
    }
}
