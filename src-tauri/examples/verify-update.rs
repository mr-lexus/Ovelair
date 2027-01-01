//! Offline preflight for the same signed NSIS package consumed by the updater.
use base64::{Engine, engine::general_purpose::STANDARD};
use minisign_verify::{PublicKey, Signature};
use std::{env, error::Error, fs};

fn decoded(s: &str) -> Result<String, Box<dyn Error>> {
    Ok(String::from_utf8(STANDARD.decode(s.trim())?)?)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let installer = fs::read(args.next().ok_or("installer required")?)?;
    let encoded = fs::read_to_string(args.next().ok_or("signature required")?)?;
    let key = PublicKey::decode(&decoded(include_str!("../updater.pub"))?)?;
    let signature = Signature::decode(&decoded(&encoded)?)?;
    key.verify(&installer, &signature, true)?;
    let mut versions = signature
        .trusted_comment()
        .split('\t')
        .filter_map(|field| field.strip_prefix("version:"));
    if versions.next() != Some(env!("CARGO_PKG_VERSION")) || versions.next().is_some() {
        return Err("unexpected signed version, use tauri signer sign --app-version".into());
    }
    Ok(())
}
