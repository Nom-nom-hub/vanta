//! Script-driven web APIs: URL, URLSearchParams, location, fetch,
//! XMLHttpRequest, URI encoding, and repeating timers.
//!
//! Network requests never touch sockets directly. They are forwarded through
//! [`Runtime::network_fetch`], which calls the host installed by the loader so
//! the existing cache, CORS, CSP, and mixed-content rules still apply.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;

use crate::error::JsError;
use crate::json;
use crate::net::FetchRequest;
use crate::runtime::{ErrorKind, Runtime};
use crate::value::{NativeFn, ObjRef, ObjectKind, Property, Value};

// ---------------------------------------------------------------------------
// URL parsing
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
struct UrlParts {
    scheme: String,
    host: String,
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl UrlParts {
    fn default_port(&self) -> u16 {
        if self.scheme == "https" { 443 } else { 80 }
    }

    fn authority(&self) -> String {
        match self.port {
            Some(port) if port != self.default_port() => format!("{}:{port}", self.host),
            _ => self.host.clone(),
        }
    }

    fn origin(&self) -> String {
        format!("{}://{}", self.scheme, self.authority())
    }

    fn href(&self) -> String {
        let mut out = self.origin();
        out.push_str(&self.path);
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        if let Some(fragment) = &self.fragment {
            out.push('#');
            out.push_str(fragment);
        }
        out
    }

    fn port_string(&self) -> String {
        match self.port {
            Some(port) if port != self.default_port() => port.to_string(),
            _ => String::new(),
        }
    }
}

fn split_reference(input: &str) -> (&str, Option<&str>, Option<&str>) {
    let (before_fragment, fragment) = match input.split_once('#') {
        Some((before, fragment)) => (before, Some(fragment)),
        None => (input, None),
    };
    let (path, query) = match before_fragment.split_once('?') {
        Some((path, query)) => (path, Some(query)),
        None => (before_fragment, None),
    };
    (path, query, fragment)
}

fn normalize_path(path: &str) -> String {
    let mut segments: Vec<&str> = Vec::new();
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    let mut out = String::from("/");
    out.push_str(&segments.join("/"));
    if trailing_slash && !out.ends_with('/') {
        out.push('/');
    }
    out
}

fn parse_absolute_url(input: &str) -> Result<UrlParts, String> {
    let trimmed = input.trim();
    let Some(colon) = trimmed.find(':') else {
        return Err(format!("invalid URL '{input}': missing scheme"));
    };
    let scheme = trimmed[..colon].to_ascii_lowercase();
    if scheme != "http" && scheme != "https" {
        return Err(format!("unsupported URL scheme '{scheme}'"));
    }
    let rest = &trimmed[colon + 1..];
    let Some(after_slashes) = rest.strip_prefix("//") else {
        return Err(format!("invalid URL '{input}': missing '//'"));
    };
    let authority_end = after_slashes
        .find(['/', '?', '#'])
        .unwrap_or(after_slashes.len());
    let authority = &after_slashes[..authority_end];
    if authority.is_empty() {
        return Err(format!("invalid URL '{input}': missing host"));
    }
    if authority.contains('@') {
        return Err(format!(
            "invalid URL '{input}': credentials are not supported"
        ));
    }
    let (host, port) = if let Some(rest) = authority.strip_prefix('[') {
        let Some(close) = rest.find(']') else {
            return Err(format!("invalid URL '{input}': unterminated IPv6 host"));
        };
        let host = rest[..close].to_string();
        let after = &rest[close + 1..];
        let port = if let Some(port_text) = after.strip_prefix(':') {
            Some(
                port_text
                    .parse::<u16>()
                    .map_err(|_| format!("invalid URL '{input}': invalid port"))?,
            )
        } else if after.is_empty() {
            None
        } else {
            return Err(format!("invalid URL '{input}': invalid authority"));
        };
        (host, port)
    } else if let Some((host, port_text)) = authority.rsplit_once(':') {
        let port = port_text
            .parse::<u16>()
            .map_err(|_| format!("invalid URL '{input}': invalid port"))?;
        (host.to_ascii_lowercase(), Some(port))
    } else {
        (authority.to_ascii_lowercase(), None)
    };
    if host.is_empty() {
        return Err(format!("invalid URL '{input}': missing host"));
    }
    let remainder = &after_slashes[authority_end..];
    let (path_part, query, fragment) = split_reference(remainder);
    let path = if path_part.is_empty() {
        "/".to_string()
    } else {
        normalize_path(path_part)
    };
    Ok(UrlParts {
        scheme,
        host,
        port,
        path,
        query: query.map(str::to_string),
        fragment: fragment.map(str::to_string),
    })
}

fn resolve_url(base: Option<&UrlParts>, reference: &str) -> Result<UrlParts, String> {
    let reference = reference.trim();
    if reference.is_empty() {
        return base
            .cloned()
            .ok_or_else(|| "invalid URL: empty reference without base".to_string());
    }
    if let Some(colon) = reference.find(':') {
        let scheme = &reference[..colon];
        if !scheme.is_empty()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            && reference[colon + 1..].starts_with("//")
        {
            return parse_absolute_url(reference);
        }
    }
    let Some(base) = base else {
        return Err(format!("invalid URL '{reference}': missing base URL"));
    };
    if let Some(rest) = reference.strip_prefix("//") {
        return parse_absolute_url(&format!("{}://{rest}", base.scheme));
    }
    let (path_part, query, fragment) = split_reference(reference);
    if path_part.is_empty() {
        let mut next = base.clone();
        if query.is_some() {
            next.query = query.map(str::to_string);
        }
        if fragment.is_some() {
            next.fragment = fragment.map(str::to_string);
        }
        return Ok(next);
    }
    let mut next = base.clone();
    next.fragment = fragment.map(str::to_string);
    if path_part.starts_with('/') {
        next.path = normalize_path(path_part);
        next.query = query.map(str::to_string);
    } else {
        let directory = match base.path.rfind('/') {
            Some(index) => &base.path[..=index],
            None => "/",
        };
        next.path = normalize_path(&format!("{directory}{path_part}"));
        next.query = query.map(str::to_string);
    }
    Ok(next)
}

fn document_url_parts(doc: &Document) -> Option<UrlParts> {
    parse_absolute_url(doc.url()).ok()
}

fn resolve_for_document(doc: &Document, reference: &str) -> Result<UrlParts, String> {
    let base = document_url_parts(doc);
    resolve_url(base.as_ref(), reference)
}

// ---------------------------------------------------------------------------
// Percent encoding and URLSearchParams
// ---------------------------------------------------------------------------

fn is_hex(byte: u8) -> bool {
    byte.is_ascii_hexdigit()
}

fn hex_value(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        b'A'..=b'F' => byte - b'A' + 10,
        _ => 0,
    }
}

fn percent_encode(input: &str, safe: &str) -> String {
    let mut out = String::new();
    for &byte in input.as_bytes() {
        let ch = byte as char;
        if byte.is_ascii_alphanumeric() || safe.contains(ch) {
            out.push(ch);
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

fn percent_decode(input: &str, plus_as_space: bool) -> Result<String, String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'%' => {
                if index + 2 >= bytes.len()
                    || !is_hex(bytes[index + 1])
                    || !is_hex(bytes[index + 2])
                {
                    return Err("malformed percent-encoding".to_string());
                }
                out.push((hex_value(bytes[index + 1]) << 4) | hex_value(bytes[index + 2]));
                index += 3;
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                index += 1;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "invalid UTF-8 in percent-encoded input".to_string())
}

fn encode_query_component(input: &str) -> String {
    let mut out = String::new();
    for &byte in input.as_bytes() {
        let ch = byte as char;
        if byte.is_ascii_alphanumeric()
            || matches!(ch, '-' | '_' | '.' | '!' | '~' | '*' | '\'' | '(' | ')')
        {
            out.push(ch);
        } else if byte == b' ' {
            out.push('+');
        } else {
            out.push('%');
            out.push_str(&format!("{byte:02X}"));
        }
    }
    out
}

fn parse_query_pairs(query: &str) -> Vec<(String, String)> {
    let query = query.strip_prefix('?').unwrap_or(query);
    if query.is_empty() {
        return Vec::new();
    }
    query
        .split('&')
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (key, value) = match part.split_once('=') {
                Some((key, value)) => (key, value),
                None => (part, ""),
            };
            (
                percent_decode(key, true).unwrap_or_else(|_| key.to_string()),
                percent_decode(value, true).unwrap_or_else(|_| value.to_string()),
            )
        })
        .collect()
}

fn serialize_query_pairs(pairs: &[(String, String)]) -> String {
    pairs
        .iter()
        .map(|(key, value)| {
            format!(
                "{}={}",
                encode_query_component(key),
                encode_query_component(value)
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

type ParamsState = Rc<RefCell<Vec<(String, String)>>>;

fn make_params_object(rt: &mut Runtime, params: ParamsState) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "URLSearchParams".to_string();

    let params_get = params.clone();
    define_method(
        rt,
        &object,
        "get",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let found = params_get
                .borrow()
                .iter()
                .find(|(name, _)| *name == key)
                .map(|(_, value)| value.clone());
            Ok(found.map_or(Value::Null, Value::string))
        }),
    );

    let params_get_all = params.clone();
    define_method(
        rt,
        &object,
        "getAll",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let values: Vec<Value> = params_get_all
                .borrow()
                .iter()
                .filter(|(name, _)| *name == key)
                .map(|(_, value)| Value::string(value.clone()))
                .collect();
            Ok(rt.new_array_value(values))
        }),
    );

    let params_has = params.clone();
    define_method(
        rt,
        &object,
        "has",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let found = params_has.borrow().iter().any(|(name, _)| *name == key);
            Ok(Value::Bool(found))
        }),
    );

    let params_append = params.clone();
    define_method(
        rt,
        &object,
        "append",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            params_append.borrow_mut().push((key, value));
            Ok(Value::Undefined)
        }),
    );

    let params_set = params.clone();
    define_method(
        rt,
        &object,
        "set",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            let mut borrow = params_set.borrow_mut();
            if let Some(index) = borrow.iter().position(|(name, _)| *name == key) {
                borrow[index].1 = value;
                let mut seen = false;
                borrow.retain(|(name, _)| {
                    if *name == key {
                        if seen {
                            false
                        } else {
                            seen = true;
                            true
                        }
                    } else {
                        true
                    }
                });
            } else {
                borrow.push((key, value));
            }
            Ok(Value::Undefined)
        }),
    );

    let params_delete = params.clone();
    define_method(
        rt,
        &object,
        "delete",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let key = rt.js_to_string(doc, &arg(args, 0))?;
            params_delete.borrow_mut().retain(|(name, _)| *name != key);
            Ok(Value::Undefined)
        }),
    );

    let params_to_string = params.clone();
    define_method(
        rt,
        &object,
        "toString",
        0,
        Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(serialize_query_pairs(
                &params_to_string.borrow(),
            )))
        }),
    );

    let params_sort = params.clone();
    define_method(
        rt,
        &object,
        "sort",
        0,
        Rc::new(move |_rt, _doc, _this, _args| {
            params_sort.borrow_mut().sort_by(|a, b| a.0.cmp(&b.0));
            Ok(Value::Undefined)
        }),
    );

    let params_keys = params.clone();
    define_method(
        rt,
        &object,
        "keys",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let keys: Vec<Value> = params_keys
                .borrow()
                .iter()
                .map(|(key, _)| Value::string(key.clone()))
                .collect();
            Ok(rt.new_array_value(keys))
        }),
    );

    let params_values = params.clone();
    define_method(
        rt,
        &object,
        "values",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let values: Vec<Value> = params_values
                .borrow()
                .iter()
                .map(|(_, value)| Value::string(value.clone()))
                .collect();
            Ok(rt.new_array_value(values))
        }),
    );

    let params_entries = params.clone();
    define_method(
        rt,
        &object,
        "entries",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let entries: Vec<Value> = params_entries
                .borrow()
                .iter()
                .map(|(key, value)| {
                    rt.new_array_value(vec![
                        Value::string(key.clone()),
                        Value::string(value.clone()),
                    ])
                })
                .collect();
            Ok(rt.new_array_value(entries))
        }),
    );

    let params_for_each = params.clone();
    define_method(
        rt,
        &object,
        "forEach",
        1,
        Rc::new(move |rt, doc, this, args| {
            let callback = arg(args, 0);
            if !callback.is_callable() {
                return Err(rt.type_error("URLSearchParams.forEach callback is not a function"));
            }
            let snapshot = params_for_each.borrow().clone();
            for (key, value) in snapshot {
                rt.call_value(
                    doc,
                    &callback,
                    this.clone(),
                    &[Value::string(value), Value::string(key), this.clone()],
                )?;
            }
            Ok(Value::Undefined)
        }),
    );

    let params_size = params.clone();
    define_accessor(
        rt,
        &object,
        "size",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::Number(params_size.borrow().len() as f64))
        })),
        None,
    );

    object
}

fn params_from_value(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
) -> Result<Vec<(String, String)>, JsError> {
    match value {
        Value::Undefined | Value::Null => Ok(Vec::new()),
        Value::String(text) => Ok(parse_query_pairs(text)),
        Value::Object(object) => {
            let is_array = matches!(&object.borrow().kind, ObjectKind::Array { .. });
            if is_array {
                let length = match &object.borrow().kind {
                    ObjectKind::Array { length } => *length as usize,
                    _ => 0,
                };
                let mut pairs = Vec::new();
                for index in 0..length {
                    let item = rt.get_property(doc, value, &index.to_string())?;
                    if let Value::Object(pair) = &item {
                        let pair_len = match &pair.borrow().kind {
                            ObjectKind::Array { length } => *length as usize,
                            _ => 0,
                        };
                        if pair_len >= 2 {
                            let key = rt.get_property(doc, &item, "0")?;
                            let val = rt.get_property(doc, &item, "1")?;
                            pairs.push((rt.js_to_string(doc, &key)?, rt.js_to_string(doc, &val)?));
                        }
                    }
                }
                return Ok(pairs);
            }
            let own_to_string = object.borrow().own_property("toString").is_some();
            if own_to_string {
                let to_string = rt.get_property(doc, value, "toString")?;
                if to_string.is_callable() {
                    let text = rt.call_value(doc, &to_string, value.clone(), &[])?;
                    let text = rt.js_to_string(doc, &text)?;
                    return Ok(parse_query_pairs(&text));
                }
            }
            let keys: Vec<String> = object
                .borrow()
                .properties
                .iter()
                .filter(|(_, property)| property.enumerable)
                .map(|(name, _)| name.clone())
                .collect();
            let mut pairs = Vec::new();
            for key in keys {
                let val = rt.get_property(doc, value, &key)?;
                pairs.push((key, rt.js_to_string(doc, &val)?));
            }
            Ok(pairs)
        }
        other => Ok(parse_query_pairs(&rt.js_to_string(doc, other)?)),
    }
}

// ---------------------------------------------------------------------------
// URL object
// ---------------------------------------------------------------------------

struct UrlState {
    parts: UrlParts,
    params: ParamsState,
}

fn url_state_href(state: &UrlState) -> String {
    let mut out = state.parts.origin();
    out.push_str(&state.parts.path);
    let query = serialize_query_pairs(&state.params.borrow());
    if !query.is_empty() {
        out.push('?');
        out.push_str(&query);
    }
    if let Some(fragment) = &state.parts.fragment {
        out.push('#');
        out.push_str(fragment);
    }
    out
}

fn make_url_object(rt: &mut Runtime, state: Rc<RefCell<UrlState>>) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "URL".to_string();
    let params_cache: Rc<RefCell<Option<ObjRef>>> = Rc::new(RefCell::new(None));

    let state_href_get = state.clone();
    let state_href_set = state.clone();
    define_accessor(
        rt,
        &object,
        "href",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(url_state_href(&state_href_get.borrow())))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let input = rt.js_to_string(doc, &arg(args, 0))?;
            let parts = parse_absolute_url(&input).map_err(|message| rt.type_error(message))?;
            let mut borrow = state_href_set.borrow_mut();
            *borrow.params.borrow_mut() = parse_query_pairs(parts.query.as_deref().unwrap_or(""));
            borrow.parts = parts;
            Ok(Value::Undefined)
        })),
    );

    let state_origin = state.clone();
    define_accessor(
        rt,
        &object,
        "origin",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(state_origin.borrow().parts.origin()))
        })),
        None,
    );

    let state_protocol_get = state.clone();
    let state_protocol_set = state.clone();
    define_accessor(
        rt,
        &object,
        "protocol",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(format!(
                "{}:",
                state_protocol_get.borrow().parts.scheme
            )))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            let scheme = value.trim_end_matches(':').to_ascii_lowercase();
            if scheme != "http" && scheme != "https" {
                return Err(rt.type_error(format!("unsupported URL scheme '{scheme}'")));
            }
            state_protocol_set.borrow_mut().parts.scheme = scheme;
            Ok(Value::Undefined)
        })),
    );

    let state_host_get = state.clone();
    let state_host_set = state.clone();
    define_accessor(
        rt,
        &object,
        "host",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(state_host_get.borrow().parts.authority()))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            let parts = parse_absolute_url(&format!("http://{value}/"))
                .map_err(|message| rt.type_error(message))?;
            let mut borrow = state_host_set.borrow_mut();
            borrow.parts.host = parts.host;
            borrow.parts.port = parts.port;
            Ok(Value::Undefined)
        })),
    );

    let state_hostname_get = state.clone();
    let state_hostname_set = state.clone();
    define_accessor(
        rt,
        &object,
        "hostname",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(
                state_hostname_get.borrow().parts.host.clone(),
            ))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            state_hostname_set.borrow_mut().parts.host = value.to_ascii_lowercase();
            Ok(Value::Undefined)
        })),
    );

    let state_port_get = state.clone();
    let state_port_set = state.clone();
    define_accessor(
        rt,
        &object,
        "port",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(state_port_get.borrow().parts.port_string()))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            let port = if value.is_empty() {
                None
            } else {
                Some(
                    value
                        .parse::<u16>()
                        .map_err(|_| rt.type_error("invalid port"))?,
                )
            };
            state_port_set.borrow_mut().parts.port = port;
            Ok(Value::Undefined)
        })),
    );

    let state_pathname_get = state.clone();
    let state_pathname_set = state.clone();
    define_accessor(
        rt,
        &object,
        "pathname",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(
                state_pathname_get.borrow().parts.path.clone(),
            ))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            let path = if value.starts_with('/') {
                normalize_path(&value)
            } else {
                normalize_path(&format!("/{value}"))
            };
            state_pathname_set.borrow_mut().parts.path = path;
            Ok(Value::Undefined)
        })),
    );

    let state_search_get = state.clone();
    let state_search_set = state.clone();
    define_accessor(
        rt,
        &object,
        "search",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            let borrow = state_search_get.borrow();
            let query = serialize_query_pairs(&borrow.params.borrow());
            if query.is_empty() {
                Ok(Value::string(""))
            } else {
                Ok(Value::string(format!("?{query}")))
            }
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            let query = value.strip_prefix('?').unwrap_or(&value).to_string();
            let mut borrow = state_search_set.borrow_mut();
            *borrow.params.borrow_mut() = parse_query_pairs(&query);
            borrow.parts.query = if query.is_empty() { None } else { Some(query) };
            Ok(Value::Undefined)
        })),
    );

    let state_hash_get = state.clone();
    let state_hash_set = state.clone();
    define_accessor(
        rt,
        &object,
        "hash",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            let borrow = state_hash_get.borrow();
            match &borrow.parts.fragment {
                Some(fragment) if !fragment.is_empty() => Ok(Value::string(format!("#{fragment}"))),
                _ => Ok(Value::string("")),
            }
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            let fragment = value.strip_prefix('#').unwrap_or(&value).to_string();
            state_hash_set.borrow_mut().parts.fragment = if fragment.is_empty() {
                None
            } else {
                Some(fragment)
            };
            Ok(Value::Undefined)
        })),
    );

    let state_params = state.clone();
    let cache_params = params_cache.clone();
    define_accessor(
        rt,
        &object,
        "searchParams",
        Some(Rc::new(move |rt, _doc, _this, _args| {
            if let Some(existing) = cache_params.borrow().clone() {
                return Ok(Value::Object(existing));
            }
            let params = state_params.borrow().params.clone();
            let object = make_params_object(rt, params);
            *cache_params.borrow_mut() = Some(object.clone());
            Ok(Value::Object(object))
        })),
        None,
    );

    let state_to_string = state.clone();
    define_method(
        rt,
        &object,
        "toString",
        0,
        Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(url_state_href(&state_to_string.borrow())))
        }),
    );
    let state_json = state.clone();
    define_method(
        rt,
        &object,
        "toJSON",
        0,
        Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(url_state_href(&state_json.borrow())))
        }),
    );

    object
}

fn make_url_from_parts(rt: &mut Runtime, parts: UrlParts) -> ObjRef {
    let params = Rc::new(RefCell::new(parse_query_pairs(
        parts.query.as_deref().unwrap_or(""),
    )));
    make_url_object(rt, Rc::new(RefCell::new(UrlState { parts, params })))
}

// ---------------------------------------------------------------------------
// Headers and Response
// ---------------------------------------------------------------------------

fn make_headers_object(rt: &mut Runtime, headers: Rc<RefCell<Vec<(String, String)>>>) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "Headers".to_string();

    let headers_get = headers.clone();
    define_method(
        rt,
        &object,
        "get",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let values: Vec<String> = headers_get
                .borrow()
                .iter()
                .filter(|(key, _)| key.eq_ignore_ascii_case(&name))
                .map(|(_, value)| value.clone())
                .collect();
            if values.is_empty() {
                Ok(Value::Null)
            } else {
                Ok(Value::string(values.join(", ")))
            }
        }),
    );

    let headers_has = headers.clone();
    define_method(
        rt,
        &object,
        "has",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let found = headers_has
                .borrow()
                .iter()
                .any(|(key, _)| key.eq_ignore_ascii_case(&name));
            Ok(Value::Bool(found))
        }),
    );

    let headers_append = headers.clone();
    define_method(
        rt,
        &object,
        "append",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            headers_append.borrow_mut().push((name, value));
            Ok(Value::Undefined)
        }),
    );

    let headers_set = headers.clone();
    define_method(
        rt,
        &object,
        "set",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            let mut borrow = headers_set.borrow_mut();
            borrow.retain(|(key, _)| !key.eq_ignore_ascii_case(&name));
            borrow.push((name, value));
            Ok(Value::Undefined)
        }),
    );

    let headers_delete = headers.clone();
    define_method(
        rt,
        &object,
        "delete",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            headers_delete
                .borrow_mut()
                .retain(|(key, _)| !key.eq_ignore_ascii_case(&name));
            Ok(Value::Undefined)
        }),
    );

    let headers_entries = headers.clone();
    define_method(
        rt,
        &object,
        "entries",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let entries: Vec<Value> = headers_entries
                .borrow()
                .iter()
                .map(|(key, value)| {
                    rt.new_array_value(vec![
                        Value::string(key.clone()),
                        Value::string(value.clone()),
                    ])
                })
                .collect();
            Ok(rt.new_array_value(entries))
        }),
    );

    let headers_keys = headers.clone();
    define_method(
        rt,
        &object,
        "keys",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let keys: Vec<Value> = headers_keys
                .borrow()
                .iter()
                .map(|(key, _)| Value::string(key.clone()))
                .collect();
            Ok(rt.new_array_value(keys))
        }),
    );

    let headers_values = headers.clone();
    define_method(
        rt,
        &object,
        "values",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let values: Vec<Value> = headers_values
                .borrow()
                .iter()
                .map(|(_, value)| Value::string(value.clone()))
                .collect();
            Ok(rt.new_array_value(values))
        }),
    );

    let headers_for_each = headers;
    define_method(
        rt,
        &object,
        "forEach",
        1,
        Rc::new(move |rt, doc, this, args| {
            let callback = arg(args, 0);
            if !callback.is_callable() {
                return Err(rt.type_error("Headers.forEach callback is not a function"));
            }
            let snapshot = headers_for_each.borrow().clone();
            for (key, value) in snapshot {
                rt.call_value(
                    doc,
                    &callback,
                    this.clone(),
                    &[Value::string(value), Value::string(key), this.clone()],
                )?;
            }
            Ok(Value::Undefined)
        }),
    );

    object
}

struct ResponseState {
    url: String,
    status: u16,
    status_text: String,
    headers: Rc<RefCell<Vec<(String, String)>>>,
    body: Vec<u8>,
    body_used: bool,
}

fn make_response_object(rt: &mut Runtime, state: Rc<RefCell<ResponseState>>) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "Response".to_string();
    let (status, status_text, url, headers) = {
        let borrow = state.borrow();
        (
            borrow.status,
            borrow.status_text.clone(),
            borrow.url.clone(),
            borrow.headers.clone(),
        )
    };
    object
        .borrow_mut()
        .set_data("status", Value::Number(f64::from(status)));
    object
        .borrow_mut()
        .set_data("statusText", Value::string(status_text));
    object.borrow_mut().set_data("url", Value::string(url));
    object
        .borrow_mut()
        .set_data("ok", Value::Bool((200..300).contains(&status)));
    object
        .borrow_mut()
        .set_data("redirected", Value::Bool(false));
    object.borrow_mut().set_data("type", Value::string("basic"));
    let headers_object = make_headers_object(rt, headers);
    object
        .borrow_mut()
        .set_data("headers", Value::Object(headers_object));

    let state_used = state.clone();
    define_accessor(
        rt,
        &object,
        "bodyUsed",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::Bool(state_used.borrow().body_used))
        })),
        None,
    );

    let state_text = state.clone();
    define_method(
        rt,
        &object,
        "text",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let body = {
                let mut borrow = state_text.borrow_mut();
                borrow.body_used = true;
                borrow.body.clone()
            };
            let text = String::from_utf8_lossy(&body).into_owned();
            Ok(resolved_promise(rt, Value::string(text)))
        }),
    );

    let state_json = state.clone();
    define_method(
        rt,
        &object,
        "json",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let body = {
                let mut borrow = state_json.borrow_mut();
                borrow.body_used = true;
                borrow.body.clone()
            };
            let text = String::from_utf8_lossy(&body).into_owned();
            let (object, data) = rt.new_promise();
            match json::parse_json(rt, &text) {
                Ok(value) => rt.resolve_promise(&data, value),
                Err(error) => rt.reject_promise(&data, error.value),
            }
            Ok(Value::Object(object))
        }),
    );

    let state_array = state.clone();
    define_method(
        rt,
        &object,
        "arrayBuffer",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let body = {
                let mut borrow = state_array.borrow_mut();
                borrow.body_used = true;
                borrow.body.clone()
            };
            let values: Vec<Value> = body
                .into_iter()
                .map(|byte| Value::Number(f64::from(byte)))
                .collect();
            Ok(resolved_promise(rt, rt.new_array_value(values)))
        }),
    );

    let state_clone = state;
    define_method(
        rt,
        &object,
        "clone",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let cloned = {
                let borrow = state_clone.borrow();
                ResponseState {
                    url: borrow.url.clone(),
                    status: borrow.status,
                    status_text: borrow.status_text.clone(),
                    headers: Rc::new(RefCell::new(borrow.headers.borrow().clone())),
                    body: borrow.body.clone(),
                    body_used: false,
                }
            };
            Ok(Value::Object(make_response_object(
                rt,
                Rc::new(RefCell::new(cloned)),
            )))
        }),
    );

    object
}

fn resolved_promise(rt: &mut Runtime, value: Value) -> Value {
    let (object, data) = rt.new_promise();
    rt.resolve_promise(&data, value);
    Value::Object(object)
}

fn rejected_promise(rt: &mut Runtime, value: Value) -> Value {
    let (object, data) = rt.new_promise();
    rt.reject_promise(&data, value);
    Value::Object(object)
}

fn collect_headers(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
) -> Result<Vec<(String, String)>, JsError> {
    match value {
        Value::Undefined | Value::Null => Ok(Vec::new()),
        Value::Object(object) => {
            let class = object.borrow().class.clone();
            if class == "Headers" {
                let entries = rt.get_property(doc, value, "entries")?;
                let entries = rt.call_value(doc, &entries, value.clone(), &[])?;
                let length = match entries.as_object() {
                    Some(object) => match &object.borrow().kind {
                        ObjectKind::Array { length } => *length as usize,
                        _ => 0,
                    },
                    None => 0,
                };
                let mut out = Vec::new();
                for index in 0..length {
                    let pair = rt.get_property(doc, &entries, &index.to_string())?;
                    let key = rt.get_property(doc, &pair, "0")?;
                    let val = rt.get_property(doc, &pair, "1")?;
                    out.push((rt.js_to_string(doc, &key)?, rt.js_to_string(doc, &val)?));
                }
                return Ok(out);
            }
            let is_array = matches!(&object.borrow().kind, ObjectKind::Array { .. });
            if is_array {
                let length = match &object.borrow().kind {
                    ObjectKind::Array { length } => *length as usize,
                    _ => 0,
                };
                let mut out = Vec::new();
                for index in 0..length {
                    let pair = rt.get_property(doc, value, &index.to_string())?;
                    let key = rt.get_property(doc, &pair, "0")?;
                    let val = rt.get_property(doc, &pair, "1")?;
                    out.push((rt.js_to_string(doc, &key)?, rt.js_to_string(doc, &val)?));
                }
                return Ok(out);
            }
            let keys: Vec<String> = object
                .borrow()
                .properties
                .iter()
                .filter(|(_, property)| property.enumerable)
                .map(|(name, _)| name.clone())
                .collect();
            let mut out = Vec::new();
            for key in keys {
                let val = rt.get_property(doc, value, &key)?;
                out.push((key, rt.js_to_string(doc, &val)?));
            }
            Ok(out)
        }
        other => Err(rt.type_error(format!("invalid headers value: {}", other.type_of()))),
    }
}

// ---------------------------------------------------------------------------
// fetch
// ---------------------------------------------------------------------------

fn install_fetch(rt: &mut Runtime) {
    define_global_method(
        rt,
        "fetch",
        2,
        Rc::new(|rt, doc, _this, args| {
            let input = arg(args, 0);
            let input_text = rt.js_to_string(doc, &input)?;
            let resolved = match resolve_for_document(doc, &input_text) {
                Ok(parts) => parts,
                Err(message) => {
                    let error = rt.type_error(message);
                    return Ok(rejected_promise(rt, error.value));
                }
            };
            let init = arg(args, 1);
            let mut method = "GET".to_string();
            let mut headers = Vec::new();
            let mut body = None;
            let same_origin =
                document_url_parts(doc).is_some_and(|parts| parts.origin() == resolved.origin());
            let mut credentials = same_origin;
            if init.is_object() {
                let method_value = rt.get_property(doc, &init, "method")?;
                if !method_value.is_undefined() && !method_value.is_null() {
                    method = rt.js_to_string(doc, &method_value)?.to_ascii_uppercase();
                }
                let headers_value = rt.get_property(doc, &init, "headers")?;
                headers = collect_headers(rt, doc, &headers_value)?;
                let body_value = rt.get_property(doc, &init, "body")?;
                if !body_value.is_undefined() && !body_value.is_null() {
                    let text = rt.js_to_string(doc, &body_value)?;
                    body = Some(text.into_bytes());
                }
                let credentials_value = rt.get_property(doc, &init, "credentials")?;
                if !credentials_value.is_undefined() && !credentials_value.is_null() {
                    let text = rt.js_to_string(doc, &credentials_value)?;
                    credentials = match text.as_str() {
                        "omit" => false,
                        "include" => true,
                        _ => same_origin,
                    };
                }
            }
            let request = FetchRequest {
                method,
                url: resolved.href(),
                headers,
                body,
                credentials,
            };
            match rt.network_fetch(request) {
                Ok(response) => {
                    let headers = Rc::new(RefCell::new(response.headers));
                    let state = Rc::new(RefCell::new(ResponseState {
                        url: response.url,
                        status: response.status,
                        status_text: response.status_text,
                        headers,
                        body: response.body,
                        body_used: false,
                    }));
                    let object = make_response_object(rt, state);
                    Ok(resolved_promise(rt, Value::Object(object)))
                }
                Err(message) => {
                    let error = rt.type_error(format!("Failed to fetch: {message}"));
                    Ok(rejected_promise(rt, error.value))
                }
            }
        }),
    );
}

// ---------------------------------------------------------------------------
// XMLHttpRequest
// ---------------------------------------------------------------------------

struct XhrState {
    method: String,
    url: String,
    async_flag: bool,
    request_headers: Vec<(String, String)>,
    ready_state: u16,
    status: u16,
    status_text: String,
    response_url: String,
    response_body: Vec<u8>,
    response_headers: Vec<(String, String)>,
    response_type: String,
    aborted: bool,
    onload: Option<Value>,
    onerror: Option<Value>,
    onreadystatechange: Option<Value>,
}

impl XhrState {
    fn new() -> Self {
        Self {
            method: "GET".to_string(),
            url: String::new(),
            async_flag: true,
            request_headers: Vec::new(),
            ready_state: 0,
            status: 0,
            status_text: String::new(),
            response_url: String::new(),
            response_body: Vec::new(),
            response_headers: Vec::new(),
            response_type: String::new(),
            aborted: false,
            onload: None,
            onerror: None,
            onreadystatechange: None,
        }
    }
}

fn xhr_response_text(state: &XhrState) -> String {
    String::from_utf8_lossy(&state.response_body).into_owned()
}

fn xhr_finish(
    rt: &mut Runtime,
    doc: &mut Document,
    state: &Rc<RefCell<XhrState>>,
    this: &Value,
    result: Result<crate::net::FetchResponse, String>,
) -> Result<(), JsError> {
    let (onreadystatechange, onload, onerror) = {
        let mut borrow = state.borrow_mut();
        if borrow.aborted {
            return Ok(());
        }
        match result {
            Ok(response) => {
                borrow.status = response.status;
                borrow.status_text = response.status_text;
                borrow.response_url = response.url;
                borrow.response_headers = response.headers;
                borrow.response_body = response.body;
            }
            Err(_) => {
                borrow.status = 0;
                borrow.status_text = String::new();
                borrow.response_url = String::new();
                borrow.response_headers = Vec::new();
                borrow.response_body = Vec::new();
            }
        }
        borrow.ready_state = 4;
        (
            borrow.onreadystatechange.clone(),
            borrow.onload.clone(),
            borrow.onerror.clone(),
        )
    };
    if let Some(callback) = onreadystatechange {
        rt.call_value(doc, &callback, this.clone(), &[])?;
    }
    let callback = if state.borrow().status == 0 {
        onerror
    } else {
        onload
    };
    if let Some(callback) = callback {
        rt.call_value(doc, &callback, this.clone(), &[])?;
    }
    Ok(())
}

fn make_xhr_object(rt: &mut Runtime) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "XMLHttpRequest".to_string();
    let state = Rc::new(RefCell::new(XhrState::new()));

    let state_ready = state.clone();
    define_accessor(
        rt,
        &object,
        "readyState",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::Number(f64::from(state_ready.borrow().ready_state)))
        })),
        None,
    );
    let state_status = state.clone();
    define_accessor(
        rt,
        &object,
        "status",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::Number(f64::from(state_status.borrow().status)))
        })),
        None,
    );
    let state_status_text = state.clone();
    define_accessor(
        rt,
        &object,
        "statusText",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(
                state_status_text.borrow().status_text.clone(),
            ))
        })),
        None,
    );
    let state_response_url = state.clone();
    define_accessor(
        rt,
        &object,
        "responseURL",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(
                state_response_url.borrow().response_url.clone(),
            ))
        })),
        None,
    );
    let state_response_text = state.clone();
    define_accessor(
        rt,
        &object,
        "responseText",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            let borrow = state_response_text.borrow();
            if borrow.ready_state != 4 {
                return Ok(Value::string(""));
            }
            Ok(Value::string(xhr_response_text(&borrow)))
        })),
        None,
    );
    let state_response = state.clone();
    define_accessor(
        rt,
        &object,
        "response",
        Some(Rc::new(move |rt, _doc, _this, _args| {
            let borrow = state_response.borrow();
            if borrow.ready_state != 4 {
                return Ok(Value::Null);
            }
            match borrow.response_type.as_str() {
                "json" => {
                    let text = xhr_response_text(&borrow);
                    drop(borrow);
                    match json::parse_json(rt, &text) {
                        Ok(value) => Ok(value),
                        Err(_) => Ok(Value::Null),
                    }
                }
                "arraybuffer" => {
                    let values: Vec<Value> = borrow
                        .response_body
                        .iter()
                        .map(|byte| Value::Number(f64::from(*byte)))
                        .collect();
                    Ok(rt.new_array_value(values))
                }
                _ => Ok(Value::string(xhr_response_text(&borrow))),
            }
        })),
        None,
    );
    let state_response_type_get = state.clone();
    let state_response_type_set = state.clone();
    define_accessor(
        rt,
        &object,
        "responseType",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::string(
                state_response_type_get.borrow().response_type.clone(),
            ))
        })),
        Some(Rc::new(move |rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            state_response_type_set.borrow_mut().response_type = value;
            Ok(Value::Undefined)
        })),
    );

    for (name, field) in [
        ("onload", 0u8),
        ("onerror", 1u8),
        ("onreadystatechange", 2u8),
    ] {
        let state_get = state.clone();
        let state_set = state.clone();
        define_accessor(
            rt,
            &object,
            name,
            Some(Rc::new(move |_rt, _doc, _this, _args| {
                let borrow = state_get.borrow();
                let value = match field {
                    0 => borrow.onload.clone(),
                    1 => borrow.onerror.clone(),
                    _ => borrow.onreadystatechange.clone(),
                };
                Ok(value.unwrap_or(Value::Null))
            })),
            Some(Rc::new(move |_rt, _doc, _this, args| {
                let value = arg(args, 0);
                let mut borrow = state_set.borrow_mut();
                let stored = if value.is_callable() {
                    Some(value)
                } else {
                    None
                };
                match field {
                    0 => borrow.onload = stored,
                    1 => borrow.onerror = stored,
                    _ => borrow.onreadystatechange = stored,
                }
                Ok(Value::Undefined)
            })),
        );
    }

    let state_open = state.clone();
    define_method(
        rt,
        &object,
        "open",
        3,
        Rc::new(move |rt, doc, _this, args| {
            let method = rt.js_to_string(doc, &arg(args, 0))?.to_ascii_uppercase();
            let url = rt.js_to_string(doc, &arg(args, 1))?;
            let async_value = arg(args, 2);
            let async_flag = if async_value.is_undefined() {
                true
            } else {
                async_value.truthy()
            };
            let mut borrow = state_open.borrow_mut();
            let onload = borrow.onload.clone();
            let onerror = borrow.onerror.clone();
            let onreadystatechange = borrow.onreadystatechange.clone();
            *borrow = XhrState::new();
            borrow.onload = onload;
            borrow.onerror = onerror;
            borrow.onreadystatechange = onreadystatechange;
            borrow.method = method;
            borrow.url = url;
            borrow.async_flag = async_flag;
            borrow.ready_state = 1;
            Ok(Value::Undefined)
        }),
    );

    let state_header = state.clone();
    define_method(
        rt,
        &object,
        "setRequestHeader",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            state_header
                .borrow_mut()
                .request_headers
                .push((name, value));
            Ok(Value::Undefined)
        }),
    );

    let state_send = state.clone();
    define_method(
        rt,
        &object,
        "send",
        1,
        Rc::new(move |rt, doc, this, args| {
            let (method, url, async_flag, headers, aborted) = {
                let borrow = state_send.borrow();
                (
                    borrow.method.clone(),
                    borrow.url.clone(),
                    borrow.async_flag,
                    borrow.request_headers.clone(),
                    borrow.aborted,
                )
            };
            if aborted {
                return Ok(Value::Undefined);
            }
            let resolved = match resolve_for_document(doc, &url) {
                Ok(parts) => parts,
                Err(message) => {
                    let error = rt.type_error(message);
                    let _ = xhr_finish(rt, doc, &state_send, &this, Err(error.summary));
                    return Ok(Value::Undefined);
                }
            };
            let body_value = arg(args, 0);
            let body = if body_value.is_undefined() || body_value.is_null() {
                None
            } else {
                Some(rt.js_to_string(doc, &body_value)?.into_bytes())
            };
            let same_origin =
                document_url_parts(doc).is_some_and(|parts| parts.origin() == resolved.origin());
            let request = FetchRequest {
                method,
                url: resolved.href(),
                headers,
                body,
                credentials: same_origin,
            };
            if async_flag {
                let state_cb = state_send.clone();
                let this_cb = this.clone();
                let callback = rt.make_native_function(
                    "XMLHttpRequest send",
                    0,
                    Rc::new(move |rt, doc, _this, _args| {
                        let result = rt.network_fetch(request.clone());
                        xhr_finish(rt, doc, &state_cb, &this_cb, result)?;
                        Ok(Value::Undefined)
                    }),
                );
                rt.schedule_timer(callback, 0.0, Vec::new());
            } else {
                let result = rt.network_fetch(request);
                xhr_finish(rt, doc, &state_send, &this, result)?;
            }
            Ok(Value::Undefined)
        }),
    );

    let state_abort = state.clone();
    define_method(
        rt,
        &object,
        "abort",
        0,
        Rc::new(move |_rt, _doc, _this, _args| {
            let mut borrow = state_abort.borrow_mut();
            borrow.aborted = true;
            borrow.ready_state = 0;
            borrow.status = 0;
            borrow.response_body.clear();
            Ok(Value::Undefined)
        }),
    );

    let state_get_header = state.clone();
    define_method(
        rt,
        &object,
        "getResponseHeader",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let found = state_get_header
                .borrow()
                .response_headers
                .iter()
                .find(|(key, _)| key.eq_ignore_ascii_case(&name))
                .map(|(_, value)| value.clone());
            Ok(found.map_or(Value::Null, Value::string))
        }),
    );

    let state_all_headers = state.clone();
    define_method(
        rt,
        &object,
        "getAllResponseHeaders",
        0,
        Rc::new(move |_rt, _doc, _this, _args| {
            let text = state_all_headers
                .borrow()
                .response_headers
                .iter()
                .map(|(key, value)| format!("{key}: {value}\r\n"))
                .collect::<String>();
            Ok(Value::string(text))
        }),
    );

    object
}

// ---------------------------------------------------------------------------
// location
// ---------------------------------------------------------------------------

fn set_location_href(rt: &mut Runtime, doc: &mut Document, value: &str) -> Result<(), JsError> {
    let parts = resolve_for_document(doc, value).map_err(|message| rt.type_error(message))?;
    doc.set_url(parts.href());
    Ok(())
}

fn make_location_object(rt: &mut Runtime) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "Location".to_string();

    define_accessor(
        rt,
        &object,
        "href",
        Some(Rc::new(|_rt, doc, _this, _args| {
            Ok(Value::string(doc.url().to_string()))
        })),
        Some(Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            set_location_href(rt, doc, &value)?;
            Ok(Value::Undefined)
        })),
    );

    define_accessor(
        rt,
        &object,
        "origin",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let origin = document_url_parts(doc)
                .map(|parts| parts.origin())
                .unwrap_or_default();
            Ok(Value::string(origin))
        })),
        None,
    );

    define_accessor(
        rt,
        &object,
        "protocol",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let protocol = document_url_parts(doc)
                .map(|parts| format!("{}:", parts.scheme))
                .unwrap_or_default();
            Ok(Value::string(protocol))
        })),
        None,
    );

    define_accessor(
        rt,
        &object,
        "host",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let host = document_url_parts(doc)
                .map(|parts| parts.authority())
                .unwrap_or_default();
            Ok(Value::string(host))
        })),
        None,
    );

    define_accessor(
        rt,
        &object,
        "hostname",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let hostname = document_url_parts(doc)
                .map(|parts| parts.host)
                .unwrap_or_default();
            Ok(Value::string(hostname))
        })),
        None,
    );

    define_accessor(
        rt,
        &object,
        "port",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let port = document_url_parts(doc)
                .map(|parts| parts.port_string())
                .unwrap_or_default();
            Ok(Value::string(port))
        })),
        None,
    );

    define_accessor(
        rt,
        &object,
        "pathname",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let pathname = document_url_parts(doc)
                .map(|parts| parts.path)
                .unwrap_or_default();
            Ok(Value::string(pathname))
        })),
        Some(Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            if let Some(mut parts) = document_url_parts(doc) {
                parts.path = if value.starts_with('/') {
                    normalize_path(&value)
                } else {
                    normalize_path(&format!("/{value}"))
                };
                doc.set_url(parts.href());
            }
            Ok(Value::Undefined)
        })),
    );

    define_accessor(
        rt,
        &object,
        "search",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let search = document_url_parts(doc)
                .and_then(|parts| parts.query)
                .map(|query| format!("?{query}"))
                .unwrap_or_default();
            Ok(Value::string(search))
        })),
        Some(Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            if let Some(mut parts) = document_url_parts(doc) {
                let query = value.strip_prefix('?').unwrap_or(&value).to_string();
                parts.query = if query.is_empty() { None } else { Some(query) };
                doc.set_url(parts.href());
            }
            Ok(Value::Undefined)
        })),
    );

    define_accessor(
        rt,
        &object,
        "hash",
        Some(Rc::new(|_rt, doc, _this, _args| {
            let hash = document_url_parts(doc)
                .and_then(|parts| parts.fragment)
                .map(|fragment| format!("#{fragment}"))
                .unwrap_or_default();
            Ok(Value::string(hash))
        })),
        Some(Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            if let Some(mut parts) = document_url_parts(doc) {
                let fragment = value.strip_prefix('#').unwrap_or(&value).to_string();
                parts.fragment = if fragment.is_empty() {
                    None
                } else {
                    Some(fragment)
                };
                doc.set_url(parts.href());
            }
            Ok(Value::Undefined)
        })),
    );

    define_method(
        rt,
        &object,
        "assign",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            set_location_href(rt, doc, &value)?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &object,
        "replace",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            set_location_href(rt, doc, &value)?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &object,
        "reload",
        0,
        Rc::new(|_rt, _doc, _this, _args| Ok(Value::Undefined)),
    );
    define_method(
        rt,
        &object,
        "toString",
        0,
        Rc::new(|_rt, doc, _this, _args| Ok(Value::string(doc.url().to_string()))),
    );

    object
}

// ---------------------------------------------------------------------------
// Helpers and installation
// ---------------------------------------------------------------------------

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

fn define_global(rt: &Runtime, name: &str, value: Value) {
    rt.global
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_method(rt: &Runtime, target: &ObjRef, name: &str, length: usize, func: NativeFn) {
    let value = rt.make_native_function(name, length, func);
    target
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_global_method(rt: &Runtime, name: &str, length: usize, func: NativeFn) {
    let value = rt.make_native_function(name, length, func);
    rt.global
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_accessor(
    rt: &Runtime,
    target: &ObjRef,
    name: &str,
    getter: Option<NativeFn>,
    setter: Option<NativeFn>,
) {
    let get = getter.map(|func| rt.make_native_function(&format!("get {name}"), 0, func));
    let set = setter.map(|func| rt.make_native_function(&format!("set {name}"), 1, func));
    target
        .borrow_mut()
        .define_property(name, Property::accessor(get, set, true));
}

fn install_constructor(rt: &mut Runtime, name: &str, length: usize, func: NativeFn) -> ObjRef {
    let proto = rt.new_object();
    let ctor = rt.make_native_function(name, length, func);
    if let Value::Object(object) = &ctor {
        object.borrow_mut().define_property(
            "prototype",
            Property::data_with(Value::Object(proto.clone()), false, false, false),
        );
    }
    proto.borrow_mut().define_property(
        "constructor",
        Property::data_with(ctor.clone(), true, false, true),
    );
    define_global(rt, name, ctor);
    proto
}

fn set_constructor_prototype(rt: &mut Runtime, name: &str, proto: ObjRef) {
    let ctor = rt
        .global
        .borrow()
        .own_property(name)
        .and_then(|property| match &property.kind {
            crate::value::PropertyKind::Data {
                value: Value::Object(ctor),
                ..
            } => Some(ctor.clone()),
            _ => None,
        });
    let Some(ctor) = ctor else {
        return;
    };
    let old = {
        let mut borrow = ctor.borrow_mut();
        match &mut borrow.kind {
            ObjectKind::Native(native) => {
                let old = native.func.clone();
                native.func = Rc::new(move |rt, doc, this, args| {
                    let value = old(rt, doc, this, args)?;
                    if let Value::Object(object) = &value {
                        object.borrow_mut().prototype = Some(proto.clone());
                    }
                    Ok(value)
                });
                true
            }
            _ => false,
        }
    };
    let _ = old;
}

fn install_headers(rt: &mut Runtime) {
    let _proto = install_constructor(
        rt,
        "Headers",
        1,
        Rc::new(|rt, doc, _this, args| {
            let pairs = collect_headers(rt, doc, &arg(args, 0))?;
            Ok(Value::Object(make_headers_object(
                rt,
                Rc::new(RefCell::new(pairs)),
            )))
        }),
    );
}

fn install_url(rt: &mut Runtime) {
    let proto = install_constructor(
        rt,
        "URL",
        2,
        Rc::new(|rt, doc, _this, args| {
            let input = rt.js_to_string(doc, &arg(args, 0))?;
            let base_value = arg(args, 1);
            let base = if base_value.is_undefined() {
                None
            } else {
                let base_text = rt.js_to_string(doc, &base_value)?;
                Some(parse_absolute_url(&base_text).map_err(|message| rt.type_error(message))?)
            };
            let parts =
                resolve_url(base.as_ref(), &input).map_err(|message| rt.type_error(message))?;
            Ok(Value::Object(make_url_from_parts(rt, parts)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let href = rt.get_property(_doc, &this, "href")?;
            Ok(href)
        }),
    );
    set_constructor_prototype(rt, "URL", proto);
    let ctor = rt
        .global
        .borrow()
        .own_property("URL")
        .and_then(|property| match &property.kind {
            crate::value::PropertyKind::Data { value, .. } => Some(value.clone()),
            _ => None,
        });
    if let Some(Value::Object(ctor)) = ctor {
        define_method(
            rt,
            &ctor,
            "canParse",
            2,
            Rc::new(|rt, doc, _this, args| {
                let input = rt.js_to_string(doc, &arg(args, 0))?;
                let base_value = arg(args, 1);
                let base = if base_value.is_undefined() {
                    None
                } else {
                    match rt.js_to_string(doc, &base_value) {
                        Ok(text) => parse_absolute_url(&text).ok(),
                        Err(_) => None,
                    }
                };
                Ok(Value::Bool(resolve_url(base.as_ref(), &input).is_ok()))
            }),
        );
    }
}

fn install_url_search_params(rt: &mut Runtime) {
    let proto = install_constructor(
        rt,
        "URLSearchParams",
        1,
        Rc::new(|rt, doc, _this, args| {
            let pairs = params_from_value(rt, doc, &arg(args, 0))?;
            Ok(Value::Object(make_params_object(
                rt,
                Rc::new(RefCell::new(pairs)),
            )))
        }),
    );
    set_constructor_prototype(rt, "URLSearchParams", proto);
}

fn make_formdata_object(rt: &mut Runtime, entries: ParamsState) -> ObjRef {
    let object = rt.new_object();
    object.borrow_mut().class = "FormData".to_string();

    let append_entries = entries.clone();
    define_method(
        rt,
        &object,
        "append",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            append_entries.borrow_mut().push((name, value));
            Ok(Value::Undefined)
        }),
    );

    let delete_entries = entries.clone();
    define_method(
        rt,
        &object,
        "delete",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            delete_entries
                .borrow_mut()
                .retain(|(entry, _)| entry != &name);
            Ok(Value::Undefined)
        }),
    );

    let get_entries = entries.clone();
    define_method(
        rt,
        &object,
        "get",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            Ok(get_entries
                .borrow()
                .iter()
                .find(|(entry, _)| *entry == name)
                .map_or(Value::Null, |(_, value)| Value::string(value.clone())))
        }),
    );

    let all_entries = entries.clone();
    define_method(
        rt,
        &object,
        "getAll",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let values: Vec<Value> = all_entries
                .borrow()
                .iter()
                .filter(|(entry, _)| *entry == name)
                .map(|(_, value)| Value::string(value.clone()))
                .collect();
            Ok(rt.new_array_value(values))
        }),
    );

    let has_entries = entries.clone();
    define_method(
        rt,
        &object,
        "has",
        1,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            Ok(Value::Bool(
                has_entries.borrow().iter().any(|(entry, _)| *entry == name),
            ))
        }),
    );

    let set_entries = entries.clone();
    define_method(
        rt,
        &object,
        "set",
        2,
        Rc::new(move |rt, doc, _this, args| {
            let name = rt.js_to_string(doc, &arg(args, 0))?;
            let value = rt.js_to_string(doc, &arg(args, 1))?;
            let mut borrow = set_entries.borrow_mut();
            if let Some(index) = borrow.iter().position(|(entry, _)| *entry == name) {
                borrow[index].1 = value;
                let mut seen = false;
                borrow.retain(|(entry, _)| {
                    if *entry == name {
                        if seen {
                            false
                        } else {
                            seen = true;
                            true
                        }
                    } else {
                        true
                    }
                });
            } else {
                borrow.push((name, value));
            }
            Ok(Value::Undefined)
        }),
    );

    let keys_entries = entries.clone();
    define_method(
        rt,
        &object,
        "keys",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let keys: Vec<Value> = keys_entries
                .borrow()
                .iter()
                .map(|(name, _)| Value::string(name.clone()))
                .collect();
            Ok(rt.make_iterator_value(keys))
        }),
    );

    let values_entries = entries.clone();
    define_method(
        rt,
        &object,
        "values",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let values: Vec<Value> = values_entries
                .borrow()
                .iter()
                .map(|(_, value)| Value::string(value.clone()))
                .collect();
            Ok(rt.make_iterator_value(values))
        }),
    );

    let entries_iter = entries.clone();
    let entries_fn: NativeFn = Rc::new(move |rt, _doc, _this, _args| {
        let pairs: Vec<Value> = entries_iter
            .borrow()
            .iter()
            .map(|(name, value)| {
                rt.new_array_value(vec![
                    Value::string(name.clone()),
                    Value::string(value.clone()),
                ])
            })
            .collect();
        Ok(rt.make_iterator_value(pairs))
    });
    define_method(rt, &object, "entries", 0, entries_fn.clone());
    define_method(rt, &object, "@@iterator", 0, entries_fn);

    let each_entries = entries.clone();
    define_method(
        rt,
        &object,
        "forEach",
        1,
        Rc::new(move |rt, doc, this, args| {
            let callback = arg(args, 0);
            if !callback.is_callable() {
                return Err(rt.type_error("FormData.forEach callback is not a function"));
            }
            let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
            let receiver = if this_arg.is_undefined() {
                this.clone()
            } else {
                this_arg
            };
            let snapshot = each_entries.borrow().clone();
            for (name, value) in snapshot {
                rt.call_value(
                    doc,
                    &callback,
                    receiver.clone(),
                    &[Value::string(value), Value::string(name), this.clone()],
                )?;
            }
            Ok(Value::Undefined)
        }),
    );

    let size_entries = entries;
    define_accessor(
        rt,
        &object,
        "size",
        Some(Rc::new(move |_rt, _doc, _this, _args| {
            Ok(Value::Number(size_entries.borrow().len() as f64))
        })),
        None,
    );

    object
}

fn install_form_data(rt: &mut Runtime) {
    let proto = install_constructor(
        rt,
        "FormData",
        0,
        Rc::new(|rt, doc, _this, args| {
            let entries = rt.form_data_entries(doc, &arg(args, 0))?;
            Ok(Value::Object(make_formdata_object(
                rt,
                Rc::new(RefCell::new(entries)),
            )))
        }),
    );
    set_constructor_prototype(rt, "FormData", proto);
}

fn install_uri_functions(rt: &mut Runtime) {
    define_global_method(
        rt,
        "encodeURIComponent",
        1,
        Rc::new(|rt, doc, _this, args| {
            let text = rt.js_to_string(doc, &arg(args, 0))?;
            Ok(Value::string(percent_encode(&text, "-_.!~*'()")))
        }),
    );
    define_global_method(
        rt,
        "encodeURI",
        1,
        Rc::new(|rt, doc, _this, args| {
            let text = rt.js_to_string(doc, &arg(args, 0))?;
            Ok(Value::string(percent_encode(&text, "-_.!~*'();/?:@&=+$,#")))
        }),
    );
    define_global_method(
        rt,
        "decodeURIComponent",
        1,
        Rc::new(|rt, doc, _this, args| {
            let text = rt.js_to_string(doc, &arg(args, 0))?;
            percent_decode(&text, false)
                .map(Value::string)
                .map_err(|message| rt.make_error(ErrorKind::UriError, message))
        }),
    );
    define_global_method(
        rt,
        "decodeURI",
        1,
        Rc::new(|rt, doc, _this, args| {
            let text = rt.js_to_string(doc, &arg(args, 0))?;
            percent_decode(&text, false)
                .map(Value::string)
                .map_err(|message| rt.make_error(ErrorKind::UriError, message))
        }),
    );
}

fn install_location(rt: &mut Runtime) {
    let location_cache: Rc<RefCell<Option<ObjRef>>> = Rc::new(RefCell::new(None));
    let cache_get = location_cache.clone();
    let getter = rt.make_native_function(
        "get location",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            if let Some(existing) = cache_get.borrow().clone() {
                return Ok(Value::Object(existing));
            }
            let object = make_location_object(rt);
            *cache_get.borrow_mut() = Some(object.clone());
            Ok(Value::Object(object))
        }),
    );
    let setter = rt.make_native_function(
        "set location",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = rt.js_to_string(doc, &arg(args, 0))?;
            set_location_href(rt, doc, &value)?;
            Ok(Value::Undefined)
        }),
    );
    rt.global.borrow_mut().define_property(
        "location",
        Property::accessor(Some(getter), Some(setter), true),
    );
}

/// Installs URL, URLSearchParams, location, fetch, XMLHttpRequest, and URI
/// encoding globals on the runtime.
pub(crate) fn init(rt: &mut Runtime) {
    install_url(rt);
    install_url_search_params(rt);
    install_form_data(rt);
    install_headers(rt);
    install_uri_functions(rt);
    install_location(rt);
    install_fetch(rt);
    let xhr_proto = rt.new_object();
    let xhr_proto_ctor = xhr_proto.clone();
    let xhr_ctor = rt.make_native_function(
        "XMLHttpRequest",
        0,
        Rc::new(move |rt, _doc, _this, _args| {
            let object = make_xhr_object(rt);
            object.borrow_mut().prototype = Some(xhr_proto_ctor.clone());
            Ok(Value::Object(object))
        }),
    );
    if let Value::Object(object) = &xhr_ctor {
        object.borrow_mut().define_property(
            "prototype",
            Property::data_with(Value::Object(xhr_proto.clone()), false, false, false),
        );
    }
    xhr_proto.borrow_mut().define_property(
        "constructor",
        Property::data_with(xhr_ctor.clone(), true, false, true),
    );
    define_global(rt, "XMLHttpRequest", xhr_ctor);
}
