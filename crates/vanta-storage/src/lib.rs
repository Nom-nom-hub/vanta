//! SQLite profile persistence for VANTA.
//!
//! Persistence covers browsing history, the current session tab set, and
//! origin-keyed persistent web storage (`localStorage`). Cookies, cache,
//! credentials, and other page data are not stored here.
#![forbid(unsafe_code)]

use std::fmt;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

/// Current profile schema version stored in `PRAGMA user_version`.
///
/// Version 1 added history and session tabs; version 2 adds the
/// `web_storage` table keyed by serialized origin.
pub const SCHEMA_VERSION: i64 = 2;

/// Maximum accepted origin string length in bytes for web storage.
pub const MAX_STORAGE_ORIGIN_BYTES: usize = 4096;
/// Maximum accepted key length in bytes for one web-storage entry.
pub const MAX_STORAGE_KEY_BYTES: usize = 1024;
/// Maximum accepted value length in bytes for one web-storage entry.
pub const MAX_STORAGE_VALUE_BYTES: usize = 64 * 1024;

/// One history visit row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryEntry {
    /// Monotonic row id.
    pub id: i64,
    /// Visited URL.
    pub url: String,
    /// Page title when recorded (may be empty).
    pub title: String,
    /// Visit time in Unix milliseconds.
    pub visited_at_ms: i64,
}

/// One session tab row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTab {
    /// Stable ordering position, starting at zero.
    pub position: u32,
    /// Tab URL; `None` for a blank new tab.
    pub url: Option<String>,
    /// Last known title (empty when unknown).
    pub title: String,
}

/// Saved tab session.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionSnapshot {
    /// Tabs in strip order.
    pub tabs: Vec<SessionTab>,
    /// Active tab position, if any tabs exist.
    pub active_position: Option<u32>,
}

/// Typed storage failure.
#[derive(Debug)]
pub enum StorageError {
    /// Filesystem error while preparing the profile directory.
    Io(std::io::Error),
    /// SQLite error.
    Sqlite(rusqlite::Error),
    /// Profile uses a newer or unsupported schema version.
    UnsupportedSchema(i64),
    /// Profile content failed integrity or consistency checks.
    Corrupt(String),
    /// Caller supplied an invalid value.
    InvalidInput(String),
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "profile filesystem error: {error}"),
            Self::Sqlite(error) => write!(f, "profile database error: {error}"),
            Self::UnsupportedSchema(version) => {
                write!(f, "unsupported profile schema version {version}")
            }
            Self::Corrupt(message) => write!(f, "profile integrity failure: {message}"),
            Self::InvalidInput(message) => write!(f, "invalid profile input: {message}"),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Sqlite(error) => Some(error),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

impl From<std::io::Error> for StorageError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

/// Synchronous profile database.
pub struct ProfileDb {
    conn: Connection,
    path: Option<PathBuf>,
}

impl fmt::Debug for ProfileDb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfileDb")
            .field("path", &self.path)
            .field("schema_version", &SCHEMA_VERSION)
            .finish_non_exhaustive()
    }
}

impl ProfileDb {
    /// Opens or creates a profile database at `path`.
    ///
    /// Creates the parent directory when missing. On Unix the profile
    /// directory is restricted to mode `0700` and the database (plus any
    /// `-wal`/`-shm` siblings) to mode `0600`. Existing profiles are checked
    /// with `PRAGMA integrity_check`; databases with a newer schema version
    /// are rejected. Version 1 profiles are migrated transactionally to
    /// version 2.
    ///
    /// # Errors
    /// Returns [`StorageError`] when the file cannot be opened, permissions
    /// cannot be restricted, the profile is corrupt, or it has an unsupported
    /// schema.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
            secure_profile_directory(parent)?;
        }
        create_profile_file_mode(path)?;
        let conn = Connection::open(path)?;
        let db = Self::from_connection(conn, Some(path.to_path_buf()))?;
        secure_profile_files(path)?;
        Ok(db)
    }

    /// Opens an ephemeral in-memory profile (tests and private windows).
    ///
    /// # Errors
    /// Returns [`StorageError`] when SQLite initialization fails.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn, None)
    }

    fn from_connection(conn: Connection, path: Option<PathBuf>) -> Result<Self, StorageError> {
        conn.busy_timeout(std::time::Duration::from_secs(2))?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if !(0..=SCHEMA_VERSION).contains(&version) {
            return Err(StorageError::UnsupportedSchema(version));
        }
        check_integrity(&conn)?;
        if version == 0 {
            create_schema_v2(&conn)?;
        } else if version == 1 {
            migrate_v1_to_v2(&conn)?;
        }
        Ok(Self { conn, path })
    }

    /// Path of the profile database, or `None` for in-memory profiles.
    #[must_use]
    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Current schema version read from the live connection.
    ///
    /// # Errors
    /// Returns [`StorageError`] when the pragma cannot be read.
    pub fn schema_version(&self) -> Result<i64, StorageError> {
        Ok(self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?)
    }

    /// Runs SQLite `PRAGMA integrity_check`.
    ///
    /// # Errors
    /// Returns [`StorageError::Corrupt`] when any check row is not `ok`.
    pub fn integrity_check(&self) -> Result<(), StorageError> {
        check_integrity(&self.conn)
    }

    /// Appends a visit to history and returns its row id.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an empty URL, or a SQLite
    /// error.
    pub fn add_history(
        &mut self,
        url: &str,
        title: &str,
        visited_at_ms: i64,
    ) -> Result<i64, StorageError> {
        if url.trim().is_empty() {
            return Err(StorageError::InvalidInput(
                "history URL must not be empty".to_string(),
            ));
        }
        self.conn.execute(
            "INSERT INTO history (url, title, visited_at_ms) VALUES (?1, ?2, ?3)",
            params![url, title, visited_at_ms],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Returns recent history entries, newest first.
    ///
    /// # Errors
    /// Returns a SQLite error when the query fails.
    pub fn recent_history(&self, limit: usize) -> Result<Vec<HistoryEntry>, StorageError> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let mut statement = self.conn.prepare(
            "SELECT id, url, title, visited_at_ms FROM history
             ORDER BY visited_at_ms DESC, id DESC LIMIT ?1",
        )?;
        let rows = statement.query_map(params![limit], |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                visited_at_ms: row.get(3)?,
            })
        })?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    /// Counts history rows.
    ///
    /// # Errors
    /// Returns a SQLite error when the query fails.
    pub fn history_count(&self) -> Result<usize, StorageError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM history", [], |row| row.get(0))?;
        Ok(usize::try_from(count).unwrap_or(0))
    }

    /// Deletes one history entry, returning true when a row was removed.
    ///
    /// # Errors
    /// Returns a SQLite error when the delete fails.
    pub fn delete_history(&mut self, id: i64) -> Result<bool, StorageError> {
        let changed = self
            .conn
            .execute("DELETE FROM history WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }

    /// Clears all history rows.
    ///
    /// # Errors
    /// Returns a SQLite error when the delete fails.
    pub fn clear_history(&mut self) -> Result<(), StorageError> {
        self.conn.execute("DELETE FROM history", [])?;
        Ok(())
    }

    /// Replaces the saved session snapshot in one transaction.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for duplicate positions, an
    /// active position without a matching tab, or an empty URL string.
    pub fn save_session(&mut self, snapshot: &SessionSnapshot) -> Result<(), StorageError> {
        let mut positions = std::collections::BTreeSet::new();
        for tab in &snapshot.tabs {
            if !positions.insert(tab.position) {
                return Err(StorageError::InvalidInput(format!(
                    "duplicate tab position {}",
                    tab.position
                )));
            }
            if tab.url.as_deref().is_some_and(|url| url.trim().is_empty()) {
                return Err(StorageError::InvalidInput(
                    "session tab URL must not be empty".to_string(),
                ));
            }
        }
        if let Some(active) = snapshot.active_position
            && !snapshot.tabs.iter().any(|tab| tab.position == active)
        {
            return Err(StorageError::InvalidInput(format!(
                "active position {active} has no tab"
            )));
        }
        let transaction = self.conn.transaction()?;
        transaction.execute("DELETE FROM session_tabs", [])?;
        {
            let mut insert = transaction.prepare(
                "INSERT INTO session_tabs (position, url, title, active)
                 VALUES (?1, ?2, ?3, ?4)",
            )?;
            for tab in &snapshot.tabs {
                let active = i64::from(snapshot.active_position == Some(tab.position));
                insert.execute(params![
                    i64::from(tab.position),
                    tab.url.as_deref(),
                    tab.title,
                    active
                ])?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    /// Loads the saved session snapshot.
    ///
    /// # Errors
    /// Returns [`StorageError::Corrupt`] when multiple active tabs are stored,
    /// or a SQLite error.
    pub fn load_session(&self) -> Result<SessionSnapshot, StorageError> {
        let mut statement = self.conn.prepare(
            "SELECT position, url, title, active FROM session_tabs ORDER BY position ASC",
        )?;
        let rows = statement.query_map([], |row| {
            let position: i64 = row.get(0)?;
            let url: Option<String> = row.get(1)?;
            let title: String = row.get(2)?;
            let active: i64 = row.get(3)?;
            Ok((position, url, title, active))
        })?;
        let mut tabs = Vec::new();
        let mut active_position = None;
        for row in rows {
            let (position, url, title, active) = row?;
            let position = u32::try_from(position).map_err(|_| {
                StorageError::Corrupt(format!("negative or oversized tab position {position}"))
            })?;
            if active != 0 {
                if active_position.is_some() {
                    return Err(StorageError::Corrupt(
                        "multiple active tabs in session".to_string(),
                    ));
                }
                active_position = Some(position);
            }
            tabs.push(SessionTab {
                position,
                url,
                title,
            });
        }
        Ok(SessionSnapshot {
            tabs,
            active_position,
        })
    }

    /// Returns whether any saved session rows exist.
    ///
    /// # Errors
    /// Returns a SQLite error when the query fails.
    pub fn has_session(&self) -> Result<bool, StorageError> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM session_tabs", [], |row| row.get(0))?;
        Ok(count > 0)
    }

    /// Removes all saved session tabs.
    ///
    /// # Errors
    /// Returns a SQLite error when the delete fails.
    pub fn clear_session(&mut self) -> Result<(), StorageError> {
        self.conn.execute("DELETE FROM session_tabs", [])?;
        Ok(())
    }

    /// Reads one persistent origin-keyed web-storage value.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an invalid origin or key, or
    /// a SQLite error.
    pub fn storage_get(&self, origin: &str, key: &str) -> Result<Option<String>, StorageError> {
        validate_storage_origin(origin)?;
        validate_storage_key(key)?;
        let value = self
            .conn
            .query_row(
                "SELECT value FROM web_storage WHERE origin = ?1 AND key = ?2",
                params![origin, key],
                |row| row.get(0),
            )
            .optional()?;
        Ok(value)
    }

    /// Writes one persistent origin-keyed web-storage value.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an invalid origin, key, or
    /// oversized value, or a SQLite error.
    pub fn storage_set(
        &mut self,
        origin: &str,
        key: &str,
        value: &str,
    ) -> Result<(), StorageError> {
        validate_storage_origin(origin)?;
        validate_storage_key(key)?;
        validate_storage_value(value)?;
        self.conn.execute(
            "INSERT INTO web_storage (origin, key, value) VALUES (?1, ?2, ?3)
             ON CONFLICT(origin, key) DO UPDATE SET value = excluded.value",
            params![origin, key, value],
        )?;
        Ok(())
    }

    /// Removes one origin-keyed web-storage entry.
    ///
    /// Returns true when an entry existed.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an invalid origin or key, or
    /// a SQLite error.
    pub fn storage_remove(&mut self, origin: &str, key: &str) -> Result<bool, StorageError> {
        validate_storage_origin(origin)?;
        validate_storage_key(key)?;
        let changed = self.conn.execute(
            "DELETE FROM web_storage WHERE origin = ?1 AND key = ?2",
            params![origin, key],
        )?;
        Ok(changed > 0)
    }

    /// Removes every web-storage entry for one origin.
    ///
    /// Returns the number of removed entries.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an invalid origin, or a
    /// SQLite error.
    pub fn storage_clear_origin(&mut self, origin: &str) -> Result<usize, StorageError> {
        validate_storage_origin(origin)?;
        let changed = self
            .conn
            .execute("DELETE FROM web_storage WHERE origin = ?1", params![origin])?;
        Ok(changed)
    }

    /// Lists stored keys for one origin in ascending key order.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an invalid origin, or a
    /// SQLite error.
    pub fn storage_keys(&self, origin: &str) -> Result<Vec<String>, StorageError> {
        validate_storage_origin(origin)?;
        let mut statement = self
            .conn
            .prepare("SELECT key FROM web_storage WHERE origin = ?1 ORDER BY key ASC")?;
        let rows = statement.query_map(params![origin], |row| row.get(0))?;
        let mut keys = Vec::new();
        for row in rows {
            keys.push(row?);
        }
        Ok(keys)
    }

    /// Lists stored key/value pairs for one origin in ascending key order.
    ///
    /// # Errors
    /// Returns [`StorageError::InvalidInput`] for an invalid origin, or a
    /// SQLite error.
    pub fn storage_entries(&self, origin: &str) -> Result<Vec<(String, String)>, StorageError> {
        validate_storage_origin(origin)?;
        let mut statement = self
            .conn
            .prepare("SELECT key, value FROM web_storage WHERE origin = ?1 ORDER BY key ASC")?;
        let rows = statement.query_map(params![origin], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        let mut entries = Vec::new();
        for row in rows {
            entries.push(row?);
        }
        Ok(entries)
    }

    /// Returns the saved active tab position, if any.
    ///
    /// # Errors
    /// Returns a SQLite error when the query fails.
    pub fn active_tab_position(&self) -> Result<Option<u32>, StorageError> {
        let position: Option<i64> = self
            .conn
            .query_row(
                "SELECT position FROM session_tabs WHERE active = 1 LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()?;
        match position {
            Some(value) => u32::try_from(value)
                .map(Some)
                .map_err(|_| StorageError::Corrupt(format!("invalid active position {value}"))),
            None => Ok(None),
        }
    }
}

fn check_integrity(conn: &Connection) -> Result<(), StorageError> {
    let mut statement = conn.prepare("PRAGMA integrity_check")?;
    let mut rows = statement.query([])?;
    let mut saw_row = false;
    while let Some(row) = rows.next()? {
        saw_row = true;
        let value: String = row.get(0)?;
        if !value.eq_ignore_ascii_case("ok") {
            return Err(StorageError::Corrupt(value));
        }
    }
    if !saw_row {
        return Err(StorageError::Corrupt(
            "integrity_check returned no rows".to_string(),
        ));
    }
    Ok(())
}

fn create_schema_v2(conn: &Connection) -> Result<(), StorageError> {
    let transaction = conn.unchecked_transaction()?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT NOT NULL,
            title TEXT NOT NULL,
            visited_at_ms INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS history_visited_at
            ON history (visited_at_ms DESC, id DESC);
        CREATE TABLE IF NOT EXISTS session_tabs (
            position INTEGER PRIMARY KEY,
            url TEXT,
            title TEXT NOT NULL DEFAULT '',
            active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1))
        );
        CREATE TABLE IF NOT EXISTS web_storage (
            origin TEXT NOT NULL,
            key TEXT NOT NULL,
            value TEXT NOT NULL,
            PRIMARY KEY (origin, key)
        );
        PRAGMA user_version = 2;",
    )?;
    transaction.commit()?;
    Ok(())
}

fn migrate_v1_to_v2(conn: &Connection) -> Result<(), StorageError> {
    let transaction = conn.unchecked_transaction()?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS web_storage (
            origin TEXT NOT NULL,
            key TEXT NOT NULL,
            value TEXT NOT NULL,
            PRIMARY KEY (origin, key)
        );
        PRAGMA user_version = 2;",
    )?;
    transaction.commit()?;
    Ok(())
}

fn validate_storage_origin(origin: &str) -> Result<(), StorageError> {
    if origin.trim().is_empty() {
        return Err(StorageError::InvalidInput(
            "web-storage origin must not be empty".to_string(),
        ));
    }
    if origin.len() > MAX_STORAGE_ORIGIN_BYTES {
        return Err(StorageError::InvalidInput(format!(
            "web-storage origin exceeds {MAX_STORAGE_ORIGIN_BYTES} bytes"
        )));
    }
    Ok(())
}

fn validate_storage_key(key: &str) -> Result<(), StorageError> {
    if key.len() > MAX_STORAGE_KEY_BYTES {
        return Err(StorageError::InvalidInput(format!(
            "web-storage key exceeds {MAX_STORAGE_KEY_BYTES} bytes"
        )));
    }
    Ok(())
}

fn validate_storage_value(value: &str) -> Result<(), StorageError> {
    if value.len() > MAX_STORAGE_VALUE_BYTES {
        return Err(StorageError::InvalidInput(format!(
            "web-storage value exceeds {MAX_STORAGE_VALUE_BYTES} bytes"
        )));
    }
    Ok(())
}

#[cfg(unix)]
fn secure_profile_directory(path: &Path) -> Result<(), StorageError> {
    use std::os::unix::fs::PermissionsExt;
    match std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700)) {
        Ok(()) => Ok(()),
        // Existing directories owned by another account (for example a shared
        // temp directory) cannot be narrowed; the profile files themselves are
        // still opened and restricted to 0600.
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Ok(()),
        Err(error) => Err(error.into()),
    }
}

#[cfg(not(unix))]
fn secure_profile_directory(_path: &Path) -> Result<(), StorageError> {
    Ok(())
}

#[cfg(unix)]
fn create_profile_file_mode(path: &Path) -> Result<(), StorageError> {
    use std::os::unix::fs::OpenOptionsExt;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)?;
    drop(file);
    Ok(())
}

#[cfg(not(unix))]
fn create_profile_file_mode(_path: &Path) -> Result<(), StorageError> {
    Ok(())
}

#[cfg(unix)]
fn secure_profile_files(path: &Path) -> Result<(), StorageError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    for suffix in ["-wal", "-shm"] {
        let mut sibling = path.as_os_str().to_os_string();
        sibling.push(suffix);
        let sibling = PathBuf::from(sibling);
        if sibling.exists() {
            std::fs::set_permissions(&sibling, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn secure_profile_files(_path: &Path) -> Result<(), StorageError> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_roundtrip_and_injection_like_text() {
        let mut db = ProfileDb::open_in_memory().expect("open memory profile");
        assert_eq!(db.schema_version().expect("version"), SCHEMA_VERSION);
        let first = db
            .add_history("http://example.test/", "Example", 1_000)
            .expect("add");
        let second = db
            .add_history(
                "http://example.test/a?x='; DROP TABLE history;--",
                "A",
                2_000,
            )
            .expect("add injection-like text");
        let entries = db.recent_history(10).expect("recent");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, second);
        assert_eq!(
            entries[0].url,
            "http://example.test/a?x='; DROP TABLE history;--"
        );
        assert_eq!(entries[1].id, first);
        assert_eq!(db.history_count().expect("count"), 2);
        assert!(db.delete_history(first).expect("delete"));
        assert!(!db.delete_history(first).expect("delete again"));
        db.clear_history().expect("clear");
        assert_eq!(db.history_count().expect("count"), 0);
    }

    #[test]
    fn history_orders_by_time_then_id() {
        let mut db = ProfileDb::open_in_memory().expect("open memory profile");
        db.add_history("http://example.test/a", "A", 500)
            .expect("add");
        db.add_history("http://example.test/b", "B", 900)
            .expect("add");
        db.add_history("http://example.test/c", "C", 500)
            .expect("add");
        let entries = db.recent_history(2).expect("recent");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].url, "http://example.test/b");
        assert_eq!(entries[1].url, "http://example.test/c");
        assert!(db.recent_history(0).expect("zero limit").is_empty());
    }

    #[test]
    fn session_roundtrip_including_blank_tab() {
        let mut db = ProfileDb::open_in_memory().expect("open memory profile");
        let snapshot = SessionSnapshot {
            tabs: vec![
                SessionTab {
                    position: 0,
                    url: Some("http://example.test/".to_string()),
                    title: "Example".to_string(),
                },
                SessionTab {
                    position: 1,
                    url: None,
                    title: String::new(),
                },
            ],
            active_position: Some(1),
        };
        db.save_session(&snapshot).expect("save session");
        assert!(db.has_session().expect("has session"));
        assert_eq!(db.active_tab_position().expect("active"), Some(1));
        assert_eq!(db.load_session().expect("load"), snapshot);
        db.save_session(&SessionSnapshot::default())
            .expect("clear by save");
        assert!(!db.has_session().expect("has session"));
        assert_eq!(db.load_session().expect("load"), SessionSnapshot::default());
    }

    #[test]
    fn session_validation_rejects_bad_snapshots() {
        let mut db = ProfileDb::open_in_memory().expect("open memory profile");
        let duplicate = SessionSnapshot {
            tabs: vec![
                SessionTab {
                    position: 0,
                    url: Some("http://a.test/".into()),
                    title: String::new(),
                },
                SessionTab {
                    position: 0,
                    url: Some("http://b.test/".into()),
                    title: String::new(),
                },
            ],
            active_position: Some(0),
        };
        assert!(matches!(
            db.save_session(&duplicate),
            Err(StorageError::InvalidInput(_))
        ));
        let bad_active = SessionSnapshot {
            tabs: vec![SessionTab {
                position: 0,
                url: None,
                title: String::new(),
            }],
            active_position: Some(4),
        };
        assert!(matches!(
            db.save_session(&bad_active),
            Err(StorageError::InvalidInput(_))
        ));
        let empty_url = SessionSnapshot {
            tabs: vec![SessionTab {
                position: 0,
                url: Some("   ".into()),
                title: String::new(),
            }],
            active_position: Some(0),
        };
        assert!(matches!(
            db.save_session(&empty_url),
            Err(StorageError::InvalidInput(_))
        ));
        assert!(matches!(
            db.add_history("", "x", 1),
            Err(StorageError::InvalidInput(_))
        ));
    }

    #[test]
    fn persists_across_reopen() {
        let dir = std::env::temp_dir().join(format!(
            "vanta-storage-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        let path = dir.join("profile").join("vanta.sqlite3");
        {
            let mut db = ProfileDb::open(&path).expect("open file profile");
            db.add_history("http://example.test/", "Example", 42)
                .expect("add");
            db.save_session(&SessionSnapshot {
                tabs: vec![SessionTab {
                    position: 0,
                    url: Some("http://example.test/".into()),
                    title: "Example".into(),
                }],
                active_position: Some(0),
            })
            .expect("save");
            db.integrity_check().expect("integrity");
        }
        let db = ProfileDb::open(&path).expect("reopen");
        assert_eq!(db.recent_history(1).expect("history")[0].title, "Example");
        assert_eq!(db.load_session().expect("session").tabs.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_and_newer_schema_are_rejected() {
        let dir = std::env::temp_dir().join(format!(
            "vanta-storage-corrupt-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let corrupt = dir.join("corrupt.sqlite3");
        std::fs::write(&corrupt, b"this is not a sqlite database at all").expect("write");
        assert!(matches!(
            ProfileDb::open(&corrupt),
            Err(StorageError::Sqlite(_) | StorageError::Corrupt(_))
        ));
        let newer = dir.join("newer.sqlite3");
        {
            let conn = Connection::open(&newer).expect("raw sqlite");
            conn.execute_batch("PRAGMA user_version = 99;")
                .expect("set");
        }
        assert!(matches!(
            ProfileDb::open(&newer),
            Err(StorageError::UnsupportedSchema(99))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn origin_storage_roundtrip_isolation_and_validation() {
        let mut db = ProfileDb::open_in_memory().expect("open memory profile");
        let origin_a = "https://a.example";
        let origin_b = "https://b.example";
        db.storage_set(origin_a, "theme", "dark").expect("set a");
        db.storage_set(origin_a, "lang", "en").expect("set lang");
        db.storage_set(origin_b, "theme", "light").expect("set b");
        assert_eq!(
            db.storage_get(origin_a, "theme").expect("get").as_deref(),
            Some("dark")
        );
        assert_eq!(
            db.storage_get(origin_b, "theme").expect("get b"),
            Some("light".into())
        );
        assert_eq!(db.storage_get(origin_b, "lang").expect("isolated"), None);
        assert_eq!(
            db.storage_keys(origin_a).expect("keys"),
            vec!["lang", "theme"]
        );
        assert_eq!(
            db.storage_entries(origin_a).expect("entries"),
            vec![
                ("lang".to_string(), "en".to_string()),
                ("theme".to_string(), "dark".to_string())
            ]
        );
        db.storage_set(origin_a, "theme", "solarized")
            .expect("update");
        assert_eq!(
            db.storage_get(origin_a, "theme").expect("get updated"),
            Some("solarized".into())
        );
        assert!(db.storage_remove(origin_a, "theme").expect("remove"));
        assert!(!db.storage_remove(origin_a, "theme").expect("remove again"));
        assert_eq!(db.storage_clear_origin(origin_b).expect("clear"), 1);
        assert!(db.storage_keys(origin_b).expect("keys").is_empty());
        assert_eq!(db.storage_keys(origin_a).expect("keys"), vec!["lang"]);

        // SQL injection-like strings are stored literally via bound params.
        let weird_key = "'); DROP TABLE web_storage;--";
        db.storage_set(origin_a, weird_key, "value'; DELETE FROM history;--")
            .expect("injection-like");
        assert_eq!(
            db.storage_get(origin_a, weird_key).expect("get weird"),
            Some("value'; DELETE FROM history;--".to_string())
        );
        assert_eq!(
            db.storage_keys(origin_a).expect("keys still intact").len(),
            2
        );

        assert!(matches!(
            db.storage_get("", "key"),
            Err(StorageError::InvalidInput(_))
        ));
        assert!(matches!(
            db.storage_set(origin_a, &"k".repeat(MAX_STORAGE_KEY_BYTES + 1), "v"),
            Err(StorageError::InvalidInput(_))
        ));
        assert!(matches!(
            db.storage_set(origin_a, "big", &"v".repeat(MAX_STORAGE_VALUE_BYTES + 1)),
            Err(StorageError::InvalidInput(_))
        ));
        assert!(matches!(
            db.storage_get(&"o".repeat(MAX_STORAGE_ORIGIN_BYTES + 1), "key"),
            Err(StorageError::InvalidInput(_))
        ));
    }

    #[test]
    fn migrates_v1_profile_to_v2_without_losing_data() {
        let dir = std::env::temp_dir().join(format!(
            "vanta-storage-v1-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let path = dir.join("v1.sqlite3");
        {
            let conn = Connection::open(&path).expect("raw sqlite");
            conn.execute_batch(
                "CREATE TABLE history (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    url TEXT NOT NULL,
                    title TEXT NOT NULL,
                    visited_at_ms INTEGER NOT NULL
                );
                CREATE INDEX history_visited_at ON history (visited_at_ms DESC, id DESC);
                CREATE TABLE session_tabs (
                    position INTEGER PRIMARY KEY,
                    url TEXT,
                    title TEXT NOT NULL DEFAULT '',
                    active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1))
                );
                INSERT INTO history (url, title, visited_at_ms)
                    VALUES ('http://old.example/', 'Old', 7);
                INSERT INTO session_tabs (position, url, title, active)
                    VALUES (0, 'http://old.example/', 'Old', 1);
                PRAGMA user_version = 1;",
            )
            .expect("seed v1");
        }
        let mut db = ProfileDb::open(&path).expect("migrate");
        assert_eq!(db.schema_version().expect("version"), 2);
        assert_eq!(
            db.recent_history(1).expect("history")[0].url,
            "http://old.example/"
        );
        assert_eq!(db.load_session().expect("session").tabs.len(), 1);
        db.storage_set("http://old.example", "k", "v")
            .expect("storage after migrate");
        assert_eq!(
            db.storage_get("http://old.example", "k").expect("get"),
            Some("v".into())
        );
        db.integrity_check().expect("integrity");
        drop(db);
        let reopened = ProfileDb::open(&path).expect("reopen");
        assert_eq!(reopened.schema_version().expect("version"), 2);
        assert_eq!(
            reopened
                .storage_get("http://old.example", "k")
                .expect("get reopen"),
            Some("v".into())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn profile_directory_and_database_permissions_are_restricted() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!(
            "vanta-storage-perms-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("time")
                .as_nanos()
        ));
        let profile_dir = dir.join("profile");
        let path = profile_dir.join("vanta.sqlite3");
        {
            let db = ProfileDb::open(&path).expect("open profile");
            assert_eq!(db.schema_version().expect("version"), SCHEMA_VERSION);
        }
        let dir_mode = std::fs::metadata(&profile_dir)
            .expect("dir metadata")
            .permissions()
            .mode()
            & 0o777;
        let file_mode = std::fs::metadata(&path)
            .expect("file metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
