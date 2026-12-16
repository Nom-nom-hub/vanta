//! Browser-session Web Storage backend shared by all loaded pages.
//!
//! Keys are namespaced by canonical origin and storage kind. `localStorage` is
//! copied from and flushed to the profile database; `sessionStorage` lives only
//! in this in-memory store for the browser session.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use vanta_js::{WebStorageHost, WebStorageKind};
use vanta_storage::{ProfileDb, StorageError};

/// Cloneable handle to the session's shared Web Storage state.
#[derive(Clone, Default)]
pub(crate) struct SharedWebStorage {
    inner: Rc<RefCell<WebStorageStore>>,
}

#[derive(Default)]
struct WebStorageStore {
    local: BTreeMap<String, BTreeMap<String, String>>,
    session: BTreeMap<String, BTreeMap<String, String>>,
    dirty_local_origins: BTreeSet<String>,
}

impl SharedWebStorage {
    /// Creates an empty store for a fresh browser session.
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Builds the trait-object host installed into a page runtime.
    pub(crate) fn host(&self) -> Rc<RefCell<dyn WebStorageHost>> {
        let host = HostRef(self.clone());
        Rc::new(RefCell::new(host))
    }

    /// Loads persisted `localStorage` entries for `origin`, replacing any
    /// stale in-memory copy for that origin.
    pub(crate) fn load_origin(&self, db: &ProfileDb, origin: &str) -> Result<usize, StorageError> {
        let entries = db.storage_entries(origin)?;
        let mut store = self.inner.borrow_mut();
        store.local.remove(origin);
        let count = entries.len();
        if count > 0 {
            let origin_map = store.local.entry(origin.to_string()).or_default();
            for (key, value) in entries {
                origin_map.insert(key, value);
            }
        }
        store.dirty_local_origins.remove(origin);
        Ok(count)
    }

    /// Writes all dirty `localStorage` origins back to the profile database.
    pub(crate) fn flush(&self, db: &mut ProfileDb) -> Result<usize, StorageError> {
        let (origins, local) = {
            let mut store = self.inner.borrow_mut();
            let origins = std::mem::take(&mut store.dirty_local_origins);
            (origins, store.local.clone())
        };
        let mut saved = 0usize;
        for origin in origins {
            let entries = local.get(&origin).cloned().unwrap_or_default();
            let result = (|| -> Result<usize, StorageError> {
                db.storage_clear_origin(&origin)?;
                let mut count = 0;
                for (key, value) in &entries {
                    db.storage_set(&origin, key, value)?;
                    count += 1;
                }
                Ok(count)
            })();
            match result {
                Ok(count) => saved += count,
                Err(error) => {
                    // Keep the origin dirty so a later flush retries it.
                    self.inner.borrow_mut().dirty_local_origins.insert(origin);
                    return Err(error);
                }
            }
        }
        Ok(saved)
    }
}

#[derive(Clone)]
struct HostRef(SharedWebStorage);

impl HostRef {
    fn with_map(
        &self,
        origin: &str,
        kind: WebStorageKind,
    ) -> Result<BTreeMap<String, String>, String> {
        if origin.is_empty() {
            return Err("Web Storage requires a non-empty origin".to_string());
        }
        let store = self.0.inner.borrow();
        let map = match kind {
            WebStorageKind::Local => &store.local,
            WebStorageKind::Session => &store.session,
        };
        Ok(map.get(origin).cloned().unwrap_or_default())
    }

    fn mark_dirty(&self, origin: &str, kind: WebStorageKind) {
        if kind == WebStorageKind::Local {
            self.0
                .inner
                .borrow_mut()
                .dirty_local_origins
                .insert(origin.to_string());
        }
    }
}

impl WebStorageHost for HostRef {
    fn get(&self, origin: &str, kind: WebStorageKind, key: &str) -> Result<Option<String>, String> {
        self.with_map(origin, kind).map(|map| map.get(key).cloned())
    }

    fn set(
        &mut self,
        origin: &str,
        kind: WebStorageKind,
        key: &str,
        value: &str,
    ) -> Result<(), String> {
        if origin.is_empty() {
            return Err("Web Storage requires a non-empty origin".to_string());
        }
        {
            let mut store = self.0.inner.borrow_mut();
            let map = match kind {
                WebStorageKind::Local => &mut store.local,
                WebStorageKind::Session => &mut store.session,
            };
            map.entry(origin.to_string())
                .or_default()
                .insert(key.to_string(), value.to_string());
        }
        self.mark_dirty(origin, kind);
        Ok(())
    }

    fn remove(&mut self, origin: &str, kind: WebStorageKind, key: &str) -> Result<(), String> {
        if origin.is_empty() {
            return Err("Web Storage requires a non-empty origin".to_string());
        }
        {
            let mut store = self.0.inner.borrow_mut();
            let map = match kind {
                WebStorageKind::Local => &mut store.local,
                WebStorageKind::Session => &mut store.session,
            };
            if let Some(origin_map) = map.get_mut(origin) {
                origin_map.remove(key);
            }
        }
        self.mark_dirty(origin, kind);
        Ok(())
    }

    fn clear(&mut self, origin: &str, kind: WebStorageKind) -> Result<(), String> {
        if origin.is_empty() {
            return Err("Web Storage requires a non-empty origin".to_string());
        }
        {
            let mut store = self.0.inner.borrow_mut();
            let map = match kind {
                WebStorageKind::Local => &mut store.local,
                WebStorageKind::Session => &mut store.session,
            };
            map.remove(origin);
        }
        self.mark_dirty(origin, kind);
        Ok(())
    }

    fn keys(&self, origin: &str, kind: WebStorageKind) -> Result<Vec<String>, String> {
        self.with_map(origin, kind)
            .map(|map| map.into_keys().collect())
    }
}
