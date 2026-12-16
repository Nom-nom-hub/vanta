//! Phase 8 profile persistence integration tests through the facade.

use std::time::{SystemTime, UNIX_EPOCH};

use vanta::storage::{ProfileDb, SCHEMA_VERSION, SessionSnapshot, SessionTab, StorageError};

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir()
        .join(format!(
            "vanta-phase8-storage-{}-{}-{}",
            std::process::id(),
            name,
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ))
        .join("profile.sqlite3")
}

#[test]
fn profile_persists_only_history_and_session_tabs() {
    let path = temp_path("roundtrip");
    {
        let mut db = ProfileDb::open(&path).expect("open profile");
        assert_eq!(db.schema_version().expect("version"), SCHEMA_VERSION);
        db.add_history("http://example.test/a?q=1", "A", 10)
            .expect("history");
        db.add_history("http://example.test/b", "B", 20)
            .expect("history");
        db.save_session(&SessionSnapshot {
            tabs: vec![
                SessionTab {
                    position: 0,
                    url: Some("http://example.test/a?q=1".into()),
                    title: "A".into(),
                },
                SessionTab {
                    position: 1,
                    url: Some("http://example.test/b".into()),
                    title: "B".into(),
                },
            ],
            active_position: Some(1),
        })
        .expect("session");
    }
    let db = ProfileDb::open(&path).expect("reopen");
    assert_eq!(db.history_count().expect("count"), 2);
    let history = db.recent_history(1).expect("recent");
    assert_eq!(history[0].url, "http://example.test/b");
    let session = db.load_session().expect("load session");
    assert_eq!(session.tabs.len(), 2);
    assert_eq!(session.active_position, Some(1));
    assert_eq!(db.active_tab_position().expect("active"), Some(1));
    let _ = std::fs::remove_dir_all(path.parent().expect("parent"));
}

#[test]
fn profile_rejects_corrupt_bytes() {
    let corrupt_path = temp_path("corrupt");
    std::fs::create_dir_all(corrupt_path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&corrupt_path, b"not sqlite at all").expect("write corrupt");
    assert!(matches!(
        ProfileDb::open(&corrupt_path),
        Err(StorageError::Sqlite(_) | StorageError::Corrupt(_))
    ));
    let _ = std::fs::remove_dir_all(corrupt_path.parent().expect("parent"));
}
