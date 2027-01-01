//! Windows and Steam discovery. Webviews can request a picker but cannot supply a path.
use crate::platform::{self, Game, Simulator};
use std::{
    env,
    ffi::OsString,
    fs,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr,
};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree},
        UI::Shell::{
            FOLDERID_Documents, FOS_DONTADDTORECENT, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR,
            FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, KF_FLAG_DEFAULT,
            SHGetKnownFolderPath, SIGDN_FILESYSPATH,
        },
    },
    core::{HRESULT, PWSTR},
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW,
};

unsafe fn take_path(value: PWSTR) -> PathBuf {
    // Both shell functions return a null-terminated COM allocation owned by us.
    unsafe {
        let path = OsString::from_wide(value.as_wide());
        CoTaskMemFree(Some(value.0.cast()));
        path.into()
    }
}

pub(super) fn broadcast_file() -> Option<PathBuf> {
    let docs = unsafe {
        take_path(SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None).ok()?)
    };
    Some(docs.join(r"Assetto Corsa Competizione\Config\broadcasting.json"))
}

pub(super) fn pick_folder(owner: HWND) -> windows::core::Result<Option<PathBuf>> {
    // Synchronous Tauri command, on the WebView's STA thread.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        dialog.SetOptions(
            dialog.GetOptions()?
                | FOS_PICKFOLDERS
                | FOS_FORCEFILESYSTEM
                | FOS_NOCHANGEDIR
                | FOS_DONTADDTORECENT,
        )?;
        if let Err(e) = dialog.Show(Some(owner)) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e);
        }
        Ok(Some(take_path(
            dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?,
        )))
    }
}

fn steam_dir(hive: HKEY, name: &str, flags: u32) -> Option<PathBuf> {
    let key: Vec<_> = "Software\\Valve\\Steam\0".encode_utf16().collect();
    let name: Vec<_> = name.encode_utf16().chain([0]).collect();
    let mut path = [0u16; 1024];
    let mut bytes = size_of_val(&path) as u32;
    let error = unsafe {
        RegGetValueW(
            hive,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ | flags,
            ptr::null_mut(),
            path.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (error == 0 && bytes > 2).then(|| OsString::from_wide(&path[..bytes as usize / 2 - 1]).into())
}

// Valve's libraryfolders.vdf uses "path" inside each library. Older files use
// a numeric library index as the key. We only need quoted key/value lines.
fn vdf_entries(data: &str) -> impl Iterator<Item = (&str, String)> {
    data.lines().filter_map(|line| {
        let (key, rest) = line.trim().strip_prefix('"')?.split_once('"')?;
        let value = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
        Some((key, value.replace(r"\\", r"\")))
    })
}

pub(super) fn valid_root(dir: &Path, game: Simulator) -> bool {
    match game {
        Simulator::AssettoCorsa => {
            dir.join("acs.exe").is_file() || dir.join("acs_x86.exe").is_file()
        }
        Simulator::Competizione => {
            dir.join(r"AC2\Binaries\Win64\AC2-Win64-Shipping.exe")
                .is_file()
                || dir.join("acc.exe").is_file()
        }
    }
}

#[derive(Default)]
pub(super) struct Folders {
    pub ac: Option<PathBuf>,
    pub acc: Option<PathBuf>,
}

impl Folders {
    fn library(&mut self, root: &Path) {
        let apps = root.join("steamapps");
        for (dir, game, id, default) in [
            (
                &mut self.ac,
                Simulator::AssettoCorsa,
                244210,
                "assettocorsa",
            ),
            (
                &mut self.acc,
                Simulator::Competizione,
                805550,
                "Assetto Corsa Competizione",
            ),
        ] {
            if dir.is_some() {
                continue;
            }
            let manifest =
                fs::read_to_string(apps.join(format!("appmanifest_{id}.acf"))).unwrap_or_default();
            let custom = vdf_entries(&manifest)
                .find(|(key, _)| key.eq_ignore_ascii_case("installdir"))
                .map(|(_, value)| value)
                .filter(|name| Path::new(name).file_name() == Some(name.as_ref()));
            *dir = custom
                .as_deref()
                .into_iter()
                .chain([default])
                .map(|name| apps.join("common").join(name))
                .find(|path| valid_root(path, game));
        }
    }

    fn steam(&mut self, steam: &Path) {
        self.library(steam);
        let Ok(data) = fs::read_to_string(steam.join(r"steamapps\libraryfolders.vdf")) else {
            return;
        };
        for (key, value) in vdf_entries(&data) {
            if (key == "path" || key.parse::<u32>().is_ok()) && Path::new(&value).is_absolute() {
                self.library(Path::new(&value));
            }
        }
    }

    pub fn discover(&self) -> Self {
        let mut found = Self {
            ac: self
                .ac
                .clone()
                .filter(|p| valid_root(p, Simulator::AssettoCorsa)),
            acc: self
                .acc
                .clone()
                .filter(|p| valid_root(p, Simulator::Competizione)),
        };
        let game = Game::default().find();
        if let Some(sim) = game.simulator
            && let Some(path) = platform::window_path(game.hwnd)
            && let Some(root) = Path::new(&path)
                .ancestors()
                .skip(1)
                .take(4)
                .find(|p| valid_root(p, sim))
        {
            match sim {
                Simulator::AssettoCorsa => found.ac.get_or_insert_with(|| root.to_owned()),
                Simulator::Competizione => found.acc.get_or_insert_with(|| root.to_owned()),
            };
        }
        let steam = steam_dir(HKEY_CURRENT_USER, "SteamPath", 0)
            .or_else(|| steam_dir(HKEY_LOCAL_MACHINE, "InstallPath", RRF_SUBKEY_WOW6432KEY))
            .or_else(|| env::var_os("ProgramFiles(x86)").map(|p| PathBuf::from(p).join("Steam")));
        if let Some(root) = steam {
            found.steam(&root);
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn finds_both_games_in_extra_steam_libraries_and_requires_the_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let other = tmp.path().join("Другая библиотека");
        let apps = other.join("steamapps");
        let ac = apps.join(r"common\AC custom");
        let acc = apps.join(r"common\Assetto Corsa Competizione");
        fs::create_dir_all(&ac).unwrap();
        fs::create_dir_all(acc.join(r"AC2\Binaries\Win64")).unwrap();
        fs::create_dir_all(tmp.path().join("steamapps")).unwrap();
        fs::write(
            tmp.path().join(r"steamapps\libraryfolders.vdf"),
            format!(
                "\"1\"\n{{\n \"path\"\t\"{}\"\n}}",
                other.display().to_string().replace('\\', r"\\")
            ),
        )
        .unwrap();
        fs::write(
            apps.join("appmanifest_244210.acf"),
            "\"installdir\" \"AC custom\"",
        )
        .unwrap();
        fs::write(ac.join("acs_x86.exe"), []).unwrap();
        let mut found = Folders::default();
        found.steam(tmp.path());
        assert_eq!(found.ac, Some(ac));
        assert!(found.acc.is_none());
        fs::write(acc.join(r"AC2\Binaries\Win64\AC2-Win64-Shipping.exe"), []).unwrap();
        found.steam(tmp.path());
        assert_eq!(found.acc, Some(acc));
    }
}
