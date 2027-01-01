//! Persistent certificate for Android pinning. Protect the private key with the
//! current Windows account's DPAPI key, independently of editable HUD profiles.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use rustls::{
    ServerConfig,
    pki_types::{CertificateDer, PrivatePkcs8KeyDer},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, ErrorKind},
    path::Path,
    ptr,
    sync::Arc,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
};

#[derive(Serialize, Deserialize)]
struct Stored {
    cert: String,
    protected_key: String,
}

fn dpapi(mut bytes: Vec<u8>, protect: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len().try_into().map_err(|_| ErrorKind::InvalidData)?,
        pbData: bytes.as_mut_ptr(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                flags,
                &mut output,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(result)
    }
}

pub struct Identity {
    pub tls: Arc<ServerConfig>,
    pub pin: String,
}

impl Identity {
    pub fn open(dir: &Path) -> io::Result<Self> {
        let path = dir.join("mobile-certificate.json");
        let stored: Stored = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                let key = rcgen::generate_simple_self_signed(vec!["ovelair.local".into()])
                    .map_err(io::Error::other)?;
                let stored = Stored {
                    cert: STANDARD.encode(key.cert.der()),
                    protected_key: STANDARD.encode(dpapi(key.signing_key.serialize_der(), true)?),
                };
                crate::config::atomic_write(&path, &stored)?;
                stored
            }
            Err(e) => return Err(e),
        };
        let cert = STANDARD.decode(stored.cert).map_err(io::Error::other)?;
        let key = dpapi(
            STANDARD
                .decode(stored.protected_key)
                .map_err(io::Error::other)?,
            false,
        )?;
        let pin = format!("{:x}", Sha256::digest(&cert));
        let config = ServerConfig::builder_with_provider(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .with_no_client_auth()
        .with_single_cert(
            vec![CertificateDer::from(cert)],
            PrivatePkcs8KeyDer::from(key).into(),
        )
        .map_err(io::Error::other)?;
        Ok(Self {
            tls: Arc::new(config),
            pin,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn protected_identity_survives_restart_and_corruption_does_not_replace_it() {
        let dir = tempfile::tempdir().unwrap();
        let identity = Identity::open(dir.path()).unwrap();
        assert_eq!(identity.pin.len(), 64);
        assert_eq!(identity.pin, Identity::open(dir.path()).unwrap().pin);
        let path = dir.path().join("mobile-certificate.json");
        fs::write(&path, b"broken").unwrap();
        assert!(Identity::open(dir.path()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"broken");
    }
}
