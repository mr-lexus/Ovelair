//! Optional local telemetry sources. Only a native scan or the Windows folder
//! picker can establish the paths. No IPC command accepts file contents or names.
mod discovery;
mod files;

use crate::{main_only, platform::Simulator, telemetry};
use discovery::Folders;
use files::{Broadcast, Change};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::WebviewWindow;
use windows::Win32::Foundation::HWND;

pub fn broadcasting_config() -> Result<(u16, String), String> {
    let path = discovery::broadcast_file().ok_or("documents")?;
    let data = files::read(&path).map_err(|_| "read")?.ok_or("missing")?;
    Broadcast::parse(&data)
        .and_then(|b| b.endpoint())
        .ok_or_else(|| "unavailable".into())
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum State {
    Missing,
    Install,
    Update,
    Create,
    Enable,
    Ready,
    Custom,
    Invalid,
    Documents,
    Access,
}

#[derive(Clone, PartialEq, Eq, Serialize)]
struct Target {
    game: Simulator,
    file: Option<PathBuf>,
    state: State,
    #[serde(skip)]
    fingerprint: Option<[u8; 32]>,
}

impl Target {
    fn inspect(game: Simulator, root: Option<&Path>, path: Option<PathBuf>) -> Self {
        let mut target = Self {
            game,
            file: path,
            state: State::Missing,
            fingerprint: None,
        };
        let Some(file) = target.file.as_deref() else {
            if game == Simulator::Competizione && root.is_some() {
                target.state = State::Documents;
            }
            return target;
        };
        // Don't follow an apps/python junction to write into an unrelated directory.
        let base = match game {
            Simulator::AssettoCorsa => root,
            Simulator::Competizione => file.ancestors().nth(3),
        };
        if !base.is_some_and(|base| confined(base, file)) {
            target.state = State::Access;
            return target;
        }
        let bytes = match files::read(file) {
            Ok(b) => b,
            Err(e) => {
                target.state = if e.kind() == ErrorKind::InvalidData {
                    State::Invalid
                } else {
                    State::Access
                };
                return target;
            }
        };
        target.fingerprint = bytes.as_deref().map(|b| Sha256::digest(b).into());
        target.state = match (game, bytes.as_deref()) {
            (Simulator::AssettoCorsa, None) => State::Install,
            (Simulator::AssettoCorsa, Some(data)) => files::plugin_state(data),
            (Simulator::Competizione, None) if root.is_some() => State::Create,
            (Simulator::Competizione, None) => State::Missing,
            (Simulator::Competizione, Some(data)) => match Broadcast::parse(data) {
                None => State::Invalid,
                Some(b) if b.endpoint().is_some() => State::Ready,
                Some(_) if root.is_some() => State::Enable,
                Some(_) => State::Missing,
            },
        };
        if target.state == State::Missing {
            target.file = None;
        }
        target
    }

    fn change(&self) -> Result<Option<Change>, &'static str> {
        if !matches!(
            self.state,
            State::Install | State::Update | State::Create | State::Enable
        ) {
            return Ok(None);
        }
        let path = self.file.as_ref().ok_or("changed")?;
        let data = files::read(path).map_err(|_| "read")?;
        if data.as_deref().map(|b| Sha256::digest(b).into()) != self.fingerprint {
            return Err("changed");
        }
        Change::new(path.clone(), data, self.state)
            .map(Some)
            .map_err(|_| "write")
    }
}

fn confined(base: &Path, file: &Path) -> bool {
    let Ok(parent) = base.canonicalize() else {
        return false;
    };
    for path in file.ancestors() {
        match path.canonicalize() {
            Ok(existing) => return existing.starts_with(&parent),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return false,
        }
    }
    false
}

fn inspect(folders: &Folders, broadcast: Option<PathBuf>) -> [Target; 2] {
    [
        Target::inspect(
            Simulator::AssettoCorsa,
            folders.ac.as_deref(),
            folders
                .ac
                .as_ref()
                .map(|dir| dir.join(r"apps\python\Ovelair\Ovelair.py")),
        ),
        Target::inspect(Simulator::Competizione, folders.acc.as_deref(), broadcast),
    ]
}

#[derive(Default)]
struct Session {
    folders: Folders,
    preview: Option<[Target; 2]>,
    backups: Vec<PathBuf>,
}

#[derive(Serialize)]
pub struct Status {
    targets: [Target; 2],
    sources: [&'static str; 2],
    backups: Vec<PathBuf>,
}

impl Session {
    fn scan(&self) -> [Target; 2] {
        inspect(&self.folders.discover(), discovery::broadcast_file())
    }

    fn report(&mut self, refresh: bool) -> Status {
        if refresh || self.preview.is_none() {
            self.preview = Some(self.scan());
        }
        let targets = self.preview.clone().unwrap();
        let sources = targets
            .each_ref()
            .map(|t| telemetry::leaderboard_status(t.game));
        Status {
            targets,
            sources,
            backups: self.backups.clone(),
        }
    }

    fn install(&mut self, selected: [bool; 2]) -> Result<Status, &'static str> {
        let current = self.scan();
        if self.preview.as_ref() != Some(&current) {
            return Err("changed");
        }
        let mut edits = Vec::new();
        for (target, selected) in current.iter().zip(selected) {
            if selected
                && telemetry::leaderboard_status(target.game) != "live"
                && let Some(edit) = target.change()?
            {
                edits.push(edit);
            }
        }
        if !edits.is_empty() {
            self.backups.clear();
            files::apply(&edits, &mut self.backups)?;
        }
        Ok(self.report(true))
    }
}

// One settings window. Cache the preview so polling for live status never
// scans Steam, reads passwords or calls the shell in the telemetry loop.
static SESSION: Mutex<Session> = Mutex::new(Session {
    folders: Folders {
        ac: None,
        acc: None,
    },
    preview: None,
    backups: Vec::new(),
});

#[tauri::command]
pub async fn game_setup_status(window: WebviewWindow, refresh: bool) -> Result<Status, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || SESSION.lock().unwrap().report(refresh))
        .await
        .map_err(|_| "read".to_string())
}

#[tauri::command]
pub async fn setup_games(window: WebviewWindow, selected: [bool; 2]) -> Result<Status, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || SESSION.lock().unwrap().install(selected))
        .await
        .map_err(|_| "write")?
        .map_err(String::from)
}

#[tauri::command]
pub fn select_game_folder(window: WebviewWindow, acc: bool) -> Result<bool, String> {
    main_only(&window)?;
    let owner = HWND(window.hwnd().map_err(|_| "picker")?.0);
    let Some(path) = discovery::pick_folder(owner).map_err(|_| "picker")? else {
        return Ok(false);
    };
    let game = if acc {
        Simulator::Competizione
    } else {
        Simulator::AssettoCorsa
    };
    if !discovery::valid_root(&path, game) {
        return Err("folder".into());
    }
    let mut session = SESSION.lock().unwrap();
    if acc {
        session.folders.acc = Some(path);
    } else {
        session.folders.ac = Some(path);
    }
    session.preview = None;
    Ok(true)
}

#[cfg(test)]
mod tests;
