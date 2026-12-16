//! URL parsing, resolution, and origin computation for HTTP(S).
//!
//! This is a deliberately small, strict subset of the WHATWG URL Standard.
//! It supports absolute `http`/`https` URLs and relative references used by
//! redirects and resource attributes. IDNA, percent-encoding normalization,
//! credentials in URLs, and non-HTTP schemes are not supported and return
//! typed errors.

use std::fmt;

use crate::error::NetworkError;

/// Allowed URL scheme.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scheme {
    /// `http`
    Http,
    /// `https`
    Https,
}

impl Scheme {
    /// Lowercase scheme name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
        }
    }

    /// Default port.
    #[must_use]
    pub const fn default_port(self) -> u16 {
        match self {
            Self::Http => 80,
            Self::Https => 443,
        }
    }
}

/// Origin tuple used for same-origin checks.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin {
    /// Scheme.
    pub scheme: Scheme,
    /// Lowercase host without brackets.
    pub host: String,
    /// Effective port.
    pub port: u16,
}

/// Parsed absolute HTTP(S) URL.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Url {
    /// Scheme.
    pub scheme: Scheme,
    /// Lowercase host (IPv6 without brackets).
    pub host: String,
    /// Effective port (default port stored explicitly).
    pub port: u16,
    /// Absolute path starting with `/`.
    pub path: String,
    /// Optional query without `?`.
    pub query: Option<String>,
    /// Optional fragment without `#` (never sent on the wire).
    pub fragment: Option<String>,
}

/// Maximum URL input length accepted by the parser.
pub const MAX_URL_LENGTH: usize = 16 * 1024;

impl Url {
    /// Parses an absolute `http` or `https` URL.
    ///
    /// # Errors
    /// Returns `InvalidUrl` or `UnsupportedScheme` for rejected input.
    pub fn parse(input: &str) -> Result<Self, NetworkError> {
        if input.len() > MAX_URL_LENGTH {
            return Err(NetworkError::invalid_url(input, "URL is too long"));
        }
        let trimmed = input.trim_matches(|c: char| c <= ' ');
        let Some(colon) = trimmed.find(':') else {
            return Err(NetworkError::invalid_url(input, "missing scheme"));
        };
        let scheme_text = &trimmed[..colon];
        if scheme_text.is_empty()
            || !scheme_text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
        {
            return Err(NetworkError::invalid_url(input, "invalid scheme"));
        }
        let scheme = match scheme_text.to_ascii_lowercase().as_str() {
            "http" => Scheme::Http,
            "https" => Scheme::Https,
            other => {
                return Err(NetworkError::UnsupportedScheme {
                    scheme: other.to_string(),
                });
            }
        };
        let rest = &trimmed[colon + 1..];
        let Some(after_slashes) = rest.strip_prefix("//") else {
            return Err(NetworkError::invalid_url(
                input,
                "http(s) URL requires '//' authority",
            ));
        };
        let authority_end = after_slashes
            .find(['/', '?', '#'])
            .unwrap_or(after_slashes.len());
        let authority = &after_slashes[..authority_end];
        if authority.is_empty() {
            return Err(NetworkError::invalid_url(input, "missing host"));
        }
        if authority.contains('@') {
            return Err(NetworkError::invalid_url(
                input,
                "credentials in URLs are not supported",
            ));
        }
        let (host, port) = parse_authority(input, authority, scheme)?;
        let tail = &after_slashes[authority_end..];
        let (before_fragment, fragment) = split_once_char(tail, '#');
        let (path_and_query, _) = (before_fragment, ());
        let (raw_path, query) = split_once_char(path_and_query, '?');
        let path = if raw_path.is_empty() {
            "/".to_string()
        } else if raw_path.starts_with('/') {
            raw_path.to_string()
        } else {
            return Err(NetworkError::invalid_url(input, "path must start with '/'"));
        };
        validate_path(&path, input)?;
        if let Some(q) = query {
            validate_component(q, input, "query")?;
        }
        if let Some(f) = fragment {
            validate_component(f, input, "fragment")?;
        }
        let fragment = fragment.map(str::to_string);
        let path = remove_dot_segments(&path);
        let query = query.map(str::to_string).filter(|q| !q.is_empty());
        let fragment = fragment.filter(|f| !f.is_empty());
        Ok(Self {
            scheme,
            host,
            port,
            path,
            query,
            fragment,
        })
    }

    /// Returns true when the effective port is the scheme default.
    #[must_use]
    pub const fn is_default_port(&self) -> bool {
        self.port == self.scheme.default_port()
    }

    /// Serializes to a canonical absolute URL (fragment included).
    #[must_use]
    pub fn as_string(&self) -> String {
        let mut out = String::new();
        out.push_str(self.scheme.as_str());
        out.push_str("://");
        out.push_str(&self.format_host());
        if !self.is_default_port() {
            out.push(':');
            out.push_str(&self.port.to_string());
        }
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

    /// Host formatted for a URL or `Host` header (IPv6 wrapped in brackets).
    #[must_use]
    pub fn format_host(&self) -> String {
        if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        }
    }

    /// Host and explicit non-default port for the HTTP `Host` header.
    #[must_use]
    pub fn host_header(&self) -> String {
        let mut out = self.format_host();
        if !self.is_default_port() {
            out.push(':');
            out.push_str(&self.port.to_string());
        }
        out
    }

    /// Origin (scheme, host, effective port).
    #[must_use]
    pub fn origin(&self) -> Origin {
        Origin {
            scheme: self.scheme,
            host: self.host.clone(),
            port: self.port,
        }
    }

    /// Origin-form request target (`/path?query`).
    #[must_use]
    pub fn request_target(&self) -> String {
        let mut out = self.path.clone();
        if let Some(query) = &self.query {
            out.push('?');
            out.push_str(query);
        }
        out
    }

    /// Returns a copy without fragment/query as suitable for a cache key.
    #[must_use]
    pub fn without_fragment(&self) -> Self {
        let mut copy = self.clone();
        copy.fragment = None;
        copy
    }

    /// Resolves a relative reference against this URL.
    ///
    /// # Errors
    /// Returns a typed error for invalid references or unsupported schemes.
    pub fn join(&self, reference: &str) -> Result<Self, NetworkError> {
        let reference = reference.trim();
        if reference.is_empty() {
            return Ok(self.clone());
        }
        if reference.len() > MAX_URL_LENGTH {
            return Err(NetworkError::invalid_url(reference, "URL is too long"));
        }
        if let Some(colon) = scheme_prefix_end(reference) {
            let scheme = &reference[..colon];
            if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
                return Self::parse(reference);
            }
            if scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
            {
                return Err(NetworkError::UnsupportedScheme {
                    scheme: scheme.to_ascii_lowercase(),
                });
            }
        }
        if let Some(rest) = reference.strip_prefix("//") {
            let mut absolute = String::new();
            absolute.push_str(self.scheme.as_str());
            absolute.push_str("://");
            absolute.push_str(rest);
            return Self::parse(&absolute);
        }
        let (before_fragment, fragment) = split_once_char(reference, '#');
        let (path_ref, query_ref) = split_once_char(before_fragment, '?');
        if let Some(fragment) = fragment {
            validate_component(fragment, reference, "fragment")?;
        }
        if let Some(query) = query_ref {
            validate_component(query, reference, "query")?;
        }
        let mut out = self.clone();
        out.fragment = fragment.map(str::to_string).filter(|f| !f.is_empty());
        if path_ref.is_empty() {
            if let Some(query) = query_ref {
                out.query = Some(query.to_string()).filter(|q| !q.is_empty());
            }
            return Ok(out);
        }
        if path_ref.starts_with('/') {
            validate_path(path_ref, reference)?;
            out.path = remove_dot_segments(path_ref);
        } else {
            let base_dir = match self.path.rfind('/') {
                Some(index) => &self.path[..=index],
                None => "/",
            };
            let merged = format!("{base_dir}{path_ref}");
            validate_path(&merged, reference)?;
            out.path = remove_dot_segments(&merged);
        }
        out.query = query_ref.map(str::to_string).filter(|q| !q.is_empty());
        Ok(out)
    }
}

impl fmt::Display for Url {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.as_string())
    }
}

fn scheme_prefix_end(input: &str) -> Option<usize> {
    let colon = input.find(':')?;
    let prefix = &input[..colon];
    if prefix.is_empty()
        || !prefix.as_bytes()[0].is_ascii_alphabetic()
        || !prefix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
    {
        return None;
    }
    Some(colon)
}

fn parse_authority(
    input: &str,
    authority: &str,
    scheme: Scheme,
) -> Result<(String, u16), NetworkError> {
    if authority.contains('\\') {
        return Err(NetworkError::invalid_url(input, "backslash in authority"));
    }
    let (host_text, port_text) = if let Some(rest) = authority.strip_prefix('[') {
        let Some(close) = rest.find(']') else {
            return Err(NetworkError::invalid_url(input, "unterminated IPv6 host"));
        };
        let host = &rest[..close];
        let after = &rest[close + 1..];
        if !host.contains(':') {
            return Err(NetworkError::invalid_url(input, "invalid IPv6 host"));
        }
        let parsed: std::net::Ipv6Addr = host
            .parse()
            .map_err(|_| NetworkError::invalid_url(input, "invalid IPv6 host"))?;
        let host = parsed.to_string();
        if after.is_empty() {
            (host, None)
        } else if let Some(port) = after.strip_prefix(':') {
            (host, Some(port))
        } else {
            return Err(NetworkError::invalid_url(
                input,
                "invalid text after IPv6 host",
            ));
        }
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if port.contains(':') {
            return Err(NetworkError::invalid_url(input, "invalid host/port"));
        }
        (host.to_string(), Some(port))
    } else {
        (authority.to_string(), None)
    };
    if host_text.is_empty() {
        return Err(NetworkError::invalid_url(input, "missing host"));
    }
    if !host_text.is_ascii() {
        return Err(NetworkError::invalid_url(
            input,
            "non-ASCII host names (IDNA) are not supported",
        ));
    }
    let host = host_text.to_ascii_lowercase();
    if host.contains('[') || host.contains(']') {
        return Err(NetworkError::invalid_url(input, "invalid host characters"));
    }
    if !host.contains(':') {
        for label in host.split('.') {
            if label.is_empty() || label.len() > 63 {
                return Err(NetworkError::invalid_url(input, "invalid host label"));
            }
            if !label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            {
                return Err(NetworkError::invalid_url(input, "invalid host character"));
            }
            if label.starts_with('-') || label.ends_with('-') {
                return Err(NetworkError::invalid_url(
                    input,
                    "invalid host label hyphen",
                ));
            }
        }
    }
    let port = match port_text {
        None => scheme.default_port(),
        Some("") => {
            return Err(NetworkError::invalid_url(input, "empty port"));
        }
        Some(text) => {
            if !text.bytes().all(|b| b.is_ascii_digit()) || text.len() > 5 {
                return Err(NetworkError::invalid_url(input, "invalid port"));
            }
            let value: u32 = text
                .parse()
                .map_err(|_| NetworkError::invalid_url(input, "invalid port"))?;
            if value == 0 || value > 65535 {
                return Err(NetworkError::invalid_url(input, "port out of range"));
            }
            value as u16
        }
    };
    Ok((host, port))
}

fn split_once_char(input: &str, needle: char) -> (&str, Option<&str>) {
    match input.find(needle) {
        Some(index) => (&input[..index], Some(&input[index + needle.len_utf8()..])),
        None => (input, None),
    }
}

fn validate_component(value: &str, input: &str, what: &str) -> Result<(), NetworkError> {
    if value
        .chars()
        .any(|c| c.is_control() || c == ' ' || c == '\t')
    {
        return Err(NetworkError::invalid_url(
            input,
            format!("invalid character in {what}"),
        ));
    }
    Ok(())
}

fn validate_path(path: &str, input: &str) -> Result<(), NetworkError> {
    validate_component(path, input, "path")
}

fn remove_dot_segments(path: &str) -> String {
    let mut output: Vec<&str> = Vec::new();
    let absolute = path.starts_with('/');
    let trailing_slash = path.ends_with('/') || path.ends_with("/.") || path.ends_with("/..");
    for segment in path.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                output.pop();
            }
            other => output.push(other),
        }
    }
    let mut result = String::new();
    if absolute {
        result.push('/');
    }
    result.push_str(&output.join("/"));
    if trailing_slash && !result.ends_with('/') {
        result.push('/');
    }
    if result.is_empty() {
        result.push('/');
    }
    result
}
