//! Origin-scoped Web Storage bindings (`localStorage` and `sessionStorage`).
//!
//! The JavaScript runtime owns the `Storage` objects and argument coercion;
//! the host owns the actual data and must key it by `(origin, kind, key)` so
//! pages from different origins cannot read each other's storage.

use std::cell::RefCell;
use std::rc::Rc;

use crate::error::JsError;
use crate::runtime::{ErrorKind, Runtime};
use crate::value::{ObjRef, Property, Value};

/// Web Storage area selected by a binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WebStorageKind {
    /// Persistent per-origin local storage.
    Local,
    /// Per-session per-origin storage.
    Session,
}

/// Host backend for origin-scoped Web Storage.
///
/// Implementations must namespace entries by `origin` and `kind`. Returned
/// error strings are surfaced to script as a JavaScript `Error`.
pub trait WebStorageHost {
    /// Returns the stored value for a key, or `None` when absent.
    ///
    /// # Errors
    /// Returns a host error string when the backend cannot read storage.
    fn get(&self, origin: &str, kind: WebStorageKind, key: &str) -> Result<Option<String>, String>;

    /// Stores a value for a key, replacing any previous value.
    ///
    /// # Errors
    /// Returns a host error string when the backend cannot write storage.
    fn set(
        &mut self,
        origin: &str,
        kind: WebStorageKind,
        key: &str,
        value: &str,
    ) -> Result<(), String>;

    /// Removes one key.
    ///
    /// # Errors
    /// Returns a host error string when the backend cannot update storage.
    fn remove(&mut self, origin: &str, kind: WebStorageKind, key: &str) -> Result<(), String>;

    /// Removes all keys in this origin and storage area.
    ///
    /// # Errors
    /// Returns a host error string when the backend cannot clear storage.
    fn clear(&mut self, origin: &str, kind: WebStorageKind) -> Result<(), String>;

    /// Returns all keys in deterministic order for `key(index)` and `length`.
    ///
    /// # Errors
    /// Returns a host error string when the backend cannot enumerate storage.
    fn keys(&self, origin: &str, kind: WebStorageKind) -> Result<Vec<String>, String>;
}

type SharedHost = Rc<RefCell<dyn WebStorageHost>>;

impl Runtime {
    /// Sets the global `isSecureContext` boolean exposed to page scripts.
    pub fn install_secure_context(&mut self, secure: bool) {
        define_global(self, "isSecureContext", Value::Bool(secure));
    }

    /// Installs `localStorage` and `sessionStorage` globals backed by `host`.
    ///
    /// All operations pass `origin` to the host. Calling this again replaces
    /// the globals and binds them to the new origin/host.
    pub fn install_web_storage(&mut self, origin: String, host: SharedHost) {
        let local = build_storage_object(self, WebStorageKind::Local, origin.clone(), host.clone());
        let session = build_storage_object(self, WebStorageKind::Session, origin, host);
        define_global(self, "localStorage", Value::Object(local));
        define_global(self, "sessionStorage", Value::Object(session));
    }
}

fn define_global(rt: &Runtime, name: &str, value: Value) {
    rt.global
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_method(rt: &Runtime, target: &ObjRef, name: &str, func: crate::value::NativeFn) {
    let value = rt.make_native_function(name, 1, func);
    target
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

fn host_error(rt: &mut Runtime, message: String) -> JsError {
    rt.make_error(ErrorKind::Error, format!("Web Storage error: {message}"))
}

fn build_storage_object(
    rt: &Runtime,
    kind: WebStorageKind,
    origin: String,
    host: SharedHost,
) -> ObjRef {
    let object = rt.new_object();
    {
        let mut borrow = object.borrow_mut();
        borrow.class = "Storage".to_string();
    }

    let host_get = host.clone();
    let origin_get = origin.clone();
    define_method(
        rt,
        &object,
        "getItem",
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let result = host_get.borrow().get(&origin_get, kind, &key);
            match result {
                Ok(Some(value)) => Ok(Value::string(value)),
                Ok(None) => Ok(Value::Null),
                Err(message) => Err(host_error(rt, message)),
            }
        }),
    );

    let host_set = host.clone();
    let origin_set = origin.clone();
    define_method(
        rt,
        &object,
        "setItem",
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            let result = host_set.borrow_mut().set(&origin_set, kind, &key, &value);
            match result {
                Ok(()) => Ok(Value::Undefined),
                Err(message) => Err(host_error(rt, message)),
            }
        }),
    );

    let host_remove = host.clone();
    let origin_remove = origin.clone();
    define_method(
        rt,
        &object,
        "removeItem",
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let result = host_remove.borrow_mut().remove(&origin_remove, kind, &key);
            match result {
                Ok(()) => Ok(Value::Undefined),
                Err(message) => Err(host_error(rt, message)),
            }
        }),
    );

    let host_clear = host.clone();
    let origin_clear = origin.clone();
    define_method(
        rt,
        &object,
        "clear",
        Rc::new(move |rt, _doc, _this, _args| {
            let result = host_clear.borrow_mut().clear(&origin_clear, kind);
            match result {
                Ok(()) => Ok(Value::Undefined),
                Err(message) => Err(host_error(rt, message)),
            }
        }),
    );

    let host_key = host.clone();
    let origin_key = origin.clone();
    define_method(
        rt,
        &object,
        "key",
        Rc::new(move |rt, doc, _this, args| {
            let index_value = rt.js_to_number(doc, &arg(args, 0))?;
            if !index_value.is_finite() || index_value < 0.0 {
                return Ok(Value::Null);
            }
            let index = index_value.trunc();
            if index > u32::MAX as f64 {
                return Ok(Value::Null);
            }
            let index = index as usize;
            let keys = match host_key.borrow().keys(&origin_key, kind) {
                Ok(keys) => keys,
                Err(message) => return Err(host_error(rt, message)),
            };
            Ok(keys
                .get(index)
                .map_or(Value::Null, |key| Value::string(key.clone())))
        }),
    );

    let host_length = host;
    let origin_length = origin;
    let getter = rt.make_native_function(
        "get length",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let count = match host_length.borrow().keys(&origin_length, kind) {
                Ok(keys) => keys.len(),
                Err(message) => return Err(host_error(rt, message)),
            };
            Ok(Value::Number(count as f64))
        }),
    );
    object
        .borrow_mut()
        .define_property("length", Property::accessor(Some(getter), None, false));
    object
}
