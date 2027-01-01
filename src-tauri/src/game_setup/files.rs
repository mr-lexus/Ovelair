//! Inspect first, back up every existing file, then replace atomically.
//! Neither game credentials nor arbitrary parser errors cross the IPC boundary.
use super::State;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, ErrorKind, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};

const PLUGIN: &[u8] = include_bytes!("../../../assetto-corsa/apps/python/Ovelair/Ovelair.py");
// Exact bundled v2 release from 2e9310c. A version marker alone is not proof
// that the user hasn't edited a script.
const V2: &str = "1641efc680c7be653cfb80ac7f7352b2ad750bb298d2d8c578b6dd6443646b88";

pub(super) fn plugin_state(bytes: &[u8]) -> State {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return State::Custom;
    };
    let lf = text.replace("\r\n", "\n");
    if lf == String::from_utf8_lossy(PLUGIN).replace("\r\n", "\n") {
        State::Ready
    } else if format!("{:x}", Sha256::digest(lf.as_bytes())) == V2 {
        State::Update
    } else {
        State::Custom
    }
}

fn password() -> io::Result<String> {
    let mut random = [0u8; 16];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            random.as_mut_ptr(),
            random.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status < 0 {
        return Err(io::Error::other("random"));
    }
    Ok(format!("{:032x}", u128::from_le_bytes(random)))
}

// ACC ships the misspelled key "updListenerPort". Some tools use the
// alternative spelling; never replace a working port or conflicting keys.
pub(super) struct Broadcast {
    config: Value,
    port: Option<u16>,
    key: &'static str,
}

impl Broadcast {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        let utf16;
        let data = if let Some(raw) = bytes.strip_prefix(&[0xff, 0xfe]) {
            if raw.len() % 2 != 0 {
                return None;
            }
            let units: Vec<_> = raw
                .chunks_exact(2)
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .collect();
            utf16 = String::from_utf16(&units).ok()?;
            utf16.as_bytes()
        } else {
            bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)
        };
        let config: Value = serde_json::from_slice(data).ok()?;
        let map = config.as_object()?;
        for key in ["connectionPassword", "commandPassword"] {
            if map.get(key).is_some_and(|p| !p.is_string()) {
                return None;
            }
        }
        let key = match (map.get("updListenerPort"), map.get("udpListenerPort")) {
            (Some(_), Some(_)) => return None,
            (None, Some(_)) => "udpListenerPort",
            (None, None)
                if !map.is_empty()
                    && !map.contains_key("connectionPassword")
                    && !map.contains_key("commandPassword") =>
            {
                return None;
            }
            _ => "updListenerPort",
        };
        let port = match map.get(key) {
            None => None,
            Some(raw) => match raw.as_i64()? {
                -1 | 0 => None,
                v => Some(u16::try_from(v).ok()?),
            },
        };
        Some(Self { config, key, port })
    }

    pub fn endpoint(&self) -> Option<(u16, String)> {
        Some((
            self.port?,
            self.config["connectionPassword"]
                .as_str()
                .unwrap_or("")
                .into(),
        ))
    }

    fn enable(mut self, previous: &[u8]) -> io::Result<Vec<u8>> {
        if self.port.is_some() {
            return Err(ErrorKind::InvalidInput.into());
        }
        self.config[self.key] = 9000.into();
        if self.config.get("connectionPassword").is_none() {
            self.config["connectionPassword"] = password()?.into();
        }
        if self.config.get("commandPassword").is_none() {
            self.config["commandPassword"] = password()?.into();
        }
        let text = serde_json::to_string_pretty(&self.config)?;
        if previous.starts_with(&[0xff, 0xfe]) {
            return Ok([0xff, 0xfe]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
                .collect());
        }
        let mut bytes = if previous.starts_with(b"\xef\xbb\xbf") {
            b"\xef\xbb\xbf".to_vec()
        } else {
            Vec::new()
        };
        bytes.extend_from_slice(text.as_bytes());
        Ok(bytes)
    }
}

pub(super) fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    const LIMIT: u64 = 1 << 20;
    match path.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
        Ok(meta) if !meta.is_file() || meta.len() > LIMIT => Err(ErrorKind::InvalidData.into()),
        Ok(_) => {
            let mut data = Vec::new();
            fs::File::open(path)?
                .take(LIMIT + 1)
                .read_to_end(&mut data)?;
            if data.len() as u64 > LIMIT {
                return Err(ErrorKind::InvalidData.into());
            }
            Ok(Some(data))
        }
    }
}

pub(super) struct Change {
    path: PathBuf,
    before: Option<Vec<u8>>,
    after: Vec<u8>,
}

impl Change {
    pub fn new(path: PathBuf, before: Option<Vec<u8>>, state: State) -> io::Result<Self> {
        let after = match (state, before.as_deref()) {
            (State::Install, None) | (State::Update, Some(_)) => PLUGIN.to_vec(),
            (State::Create, None) => Broadcast {
                config: json!({}),
                port: None,
                key: "updListenerPort",
            }
            .enable(&[])?,
            (State::Enable, Some(data)) => Broadcast::parse(data)
                .ok_or(ErrorKind::InvalidData)?
                .enable(data)?,
            _ => return Err(ErrorKind::InvalidInput.into()),
        };
        Ok(Self {
            path,
            before,
            after,
        })
    }

    fn staged(&self, data: &[u8]) -> io::Result<NamedTempFile> {
        let parent = self.path.parent().ok_or(ErrorKind::InvalidInput)?;
        fs::create_dir_all(parent)?;
        let mut file = NamedTempFile::new_in(parent)?;
        file.write_all(data)?;
        file.as_file().sync_all()?;
        Ok(file)
    }

    fn backup(&self, data: &[u8]) -> io::Result<PathBuf> {
        let mut file = self.staged(data)?;
        for n in 1..=999 {
            let mut dest = self.path.as_os_str().to_os_string();
            dest.push(format!(".ovelair-{n}.bak"));
            match file.persist_noclobber(&dest) {
                Ok(_) => return Ok(dest.into()),
                Err(e) if e.error.kind() == ErrorKind::AlreadyExists => file = e.file,
                Err(e) => return Err(e.error),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    fn write(&self) -> io::Result<()> {
        let file = self.staged(&self.after)?;
        if read(&self.path)? != self.before {
            return Err(ErrorKind::InvalidData.into());
        }
        if self.before.is_some() {
            file.persist(&self.path)?;
        } else {
            file.persist_noclobber(&self.path)?;
        }
        Ok(())
    }

    fn restore(&self) -> io::Result<()> {
        // Do not undo an independent edit made after our write.
        if read(&self.path)?.as_ref() != Some(&self.after) {
            return Err(ErrorKind::InvalidData.into());
        }
        if let Some(original) = &self.before {
            self.staged(original)?.persist(&self.path)?;
        } else {
            fs::remove_file(&self.path)?;
        }
        Ok(())
    }
}

pub(super) fn apply(changes: &[Change], backups: &mut Vec<PathBuf>) -> Result<(), &'static str> {
    for change in changes {
        if let Some(data) = &change.before {
            backups.push(change.backup(data).map_err(|_| "backup")?);
        }
    }
    for (i, change) in changes.iter().enumerate() {
        if change.write().is_err() {
            let mut failure = "write";
            for previous in changes[..i].iter().rev() {
                if previous.restore().is_err() {
                    failure = "restore";
                }
            }
            return Err(failure);
        }
    }
    Ok(())
}
