use super::*;
use serde_json::{Value, json};
use std::fs;

fn editable(targets: &[Target]) -> Vec<Change> {
    targets.iter().filter_map(|t| t.change().unwrap()).collect()
}

fn fixture(dir: &Path) -> (Folders, PathBuf) {
    let folders = Folders {
        ac: Some(dir.join("AC")),
        acc: Some(dir.join("ACC")),
    };
    fs::create_dir(dir.join("AC")).unwrap();
    fs::create_dir(dir.join("ACC")).unwrap();
    (folders, dir.join(r"ACC\Config\broadcasting.json"))
}

#[test]
fn missing_games_and_unresolved_documents_do_not_create_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(r"ACC\Config\broadcasting.json");
    let empty = inspect(&Folders::default(), Some(path));
    assert!(empty.iter().all(|target| target.state == State::Missing));
    assert!(editable(&empty).is_empty());
    let folders = Folders {
        acc: Some(dir.path().into()),
        ..Folders::default()
    };
    let unresolved = inspect(&folders, None);
    assert!(matches!(unresolved[1].state, State::Documents));
    assert!(editable(&unresolved).is_empty());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn setup_installs_both_components_once_and_never_exposes_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let (folders, config) = fixture(dir.path());
    let first = inspect(&folders, Some(config.clone()));
    assert!(matches!(first[0].state, State::Install));
    assert!(matches!(first[1].state, State::Create));
    let mut backups = Vec::new();
    files::apply(&editable(&first), &mut backups).unwrap();
    assert!(backups.is_empty());
    let second = inspect(&folders, Some(config.clone()));
    assert!(second.iter().all(|t| t.state == State::Ready));
    assert!(editable(&second).is_empty());
    let plugin = fs::read_to_string(second[0].file.as_ref().unwrap()).unwrap();
    assert!(plugin.contains("Ovelair_AC_v3"));
    let crlf = plugin.replace("\r\n", "\n").replace('\n', "\r\n");
    assert!(matches!(files::plugin_state(crlf.as_bytes()), State::Ready));
    let bytes = fs::read(config).unwrap();
    let (port, password) = Broadcast::parse(&bytes).unwrap().endpoint().unwrap();
    assert_eq!(port, 9000);
    assert!(!password.is_empty());
    let report = Status {
        targets: second,
        sources: ["waiting"; 2],
        backups,
    };
    let text = serde_json::to_string(&report).unwrap();
    assert!(!text.contains(&password));
    assert!(!text.contains("fingerprint"));
}

#[test]
fn existing_third_party_files_are_unchanged_including_utf16_and_empty_passwords() {
    let dir = tempfile::tempdir().unwrap();
    let (folders, config) = fixture(dir.path());
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let original = r#"{"updListenerPort":13454,"connectionPassword":"тест","commandPassword":"control","unknown":[2]}"#;
    let utf16: Vec<_> = [0xff, 0xfe]
        .into_iter()
        .chain(original.encode_utf16().flat_map(u16::to_le_bytes))
        .collect();
    fs::write(&config, &utf16).unwrap();
    let [_, target] = inspect(&folders, Some(config.clone()));
    assert!(target.change().unwrap().is_none());
    assert_eq!(fs::read(config).unwrap(), utf16);
    assert_eq!(
        Broadcast::parse(&utf16).unwrap().endpoint(),
        Some((13454, "тест".into()))
    );
    let other = br#"{"udpListenerPort":9099,"connectionPassword":""}"#;
    assert_eq!(
        Broadcast::parse(other).unwrap().endpoint(),
        Some((9099, String::new()))
    );
}

#[test]
fn switching_on_a_disabled_port_preserves_foreign_fields_bom_and_existing_backups() {
    let dir = tempfile::tempdir().unwrap();
    let (folders, config) = fixture(dir.path());
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    let mut data = json!({"updListenerPort":0, "connectionPassword":"owner", "commandPassword":"other", "plugin":{"v":1}});
    let mut original = b"\xef\xbb\xbf".to_vec();
    original.extend(serde_json::to_vec(&data).unwrap());
    fs::write(&config, &original).unwrap();
    let old_backup = config.with_file_name("broadcasting.json.ovelair-1.bak");
    fs::write(&old_backup, b"old").unwrap();
    let [_, target] = inspect(&folders, Some(config.clone()));
    assert!(matches!(target.state, State::Enable));
    let mut backups = Vec::new();
    files::apply(&editable(&[target]), &mut backups).unwrap();
    assert_eq!(backups.len(), 1);
    assert_eq!(fs::read(&backups[0]).unwrap(), original);
    assert_eq!(fs::read(old_backup).unwrap(), b"old");
    data["updListenerPort"] = 9000.into();
    let saved = fs::read(config).unwrap();
    assert!(saved.starts_with(b"\xef\xbb\xbf"));
    assert_eq!(serde_json::from_slice::<Value>(&saved[3..]).unwrap(), data);
}

#[test]
fn custom_script_unknown_format_and_concurrent_changes_are_never_overwritten() {
    let dir = tempfile::tempdir().unwrap();
    let (folders, config) = fixture(dir.path());
    let [ac, acc] = inspect(&folders, Some(config.clone()));
    let plugin = ac.file.as_ref().unwrap();
    fs::create_dir_all(plugin.parent().unwrap()).unwrap();
    fs::create_dir_all(config.parent().unwrap()).unwrap();
    fs::write(plugin, b"# Local\\Ovelair_AC_v2\ncustom()").unwrap();
    fs::write(&config, b"malformed").unwrap();
    assert!(matches!(ac.change(), Err("changed")));
    assert!(matches!(acc.change(), Err("changed")));
    for file in [
        "malformed",
        "[]",
        r#"{"unknown":1}"#,
        r#"{"updListenerPort":"str"}"#,
        r#"{"updListenerPort":65536}"#,
        r#"{"updListenerPort":0,"commandPassword":true}"#,
        r#"{"udpListenerPort":5,"updListenerPort":0}"#,
    ] {
        fs::write(&config, file).unwrap();
        let scanned = inspect(&folders, Some(config.clone()));
        assert!(matches!(scanned[0].state, State::Custom));
        assert!(matches!(scanned[1].state, State::Invalid));
        assert!(editable(&scanned).is_empty());
    }
}

#[test]
fn failed_write_reverts_updates_and_removes_only_newly_created_files() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("Ovelair.py");
    let new_config = dir.path().join("broadcasting.json");
    let blocked = dir.path().join("blocked");
    fs::write(&script, b"old version").unwrap();
    fs::write(&blocked, b"locked").unwrap();
    // Simulate another Windows program allowing reads but denying replacement.
    let _lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&blocked)
        .unwrap();
    let changes = [
        Change::new(script.clone(), Some(b"old version".to_vec()), State::Update).unwrap(),
        Change::new(new_config.clone(), None, State::Create).unwrap(),
        Change::new(blocked.clone(), Some(b"locked".to_vec()), State::Update).unwrap(),
    ];
    let mut backups = Vec::new();
    assert_eq!(files::apply(&changes, &mut backups), Err("write"));
    assert_eq!(fs::read(script).unwrap(), b"old version");
    assert_eq!(fs::read(&backups[0]).unwrap(), b"old version");
    assert!(!new_config.exists());
    assert_eq!(fs::read(blocked).unwrap(), b"locked");
}

#[test]
fn failed_backup_prevents_even_the_first_install() {
    let dir = tempfile::tempdir().unwrap();
    let plugin = dir.path().join("Ovelair.py");
    let blocked = dir.path().join("not-a-directory");
    fs::write(&blocked, b"unrelated file").unwrap();
    let changes = [
        Change::new(plugin.clone(), None, State::Install).unwrap(),
        Change::new(
            blocked.join("Ovelair.py"),
            Some(b"old".to_vec()),
            State::Update,
        )
        .unwrap(),
    ];
    let mut backups = Vec::new();
    assert_eq!(files::apply(&changes, &mut backups), Err("backup"));
    assert!(backups.is_empty());
    assert!(!plugin.exists());
    assert_eq!(fs::read(blocked).unwrap(), b"unrelated file");
}
