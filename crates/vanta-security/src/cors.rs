//! Same-origin and CORS response/preflight checks.
//!
//! The loader applies these checks to subresource modes and to the public
//! `CorsClient` helper. Classic no-cors script/style loads stay allowed but
//! response bytes are not exposed across origins (VANTA has no DOM cross-origin
//! reads). `crossorigin` script/style loads require a valid CORS response.

use std::fmt;

use vanta_network::{Headers, Origin, Scheme, Url};

/// CORS request mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorsMode {
    /// No-CORS (opaque response); classic scripts/stylesheets without
    /// `crossorigin`.
    NoCors,
    /// CORS-enabled request; response requires `Access-Control-Allow-Origin`.
    Cors,
    /// Same-origin only; cross-origin request or response is rejected.
    SameOrigin,
}

/// Credentials mode for a CORS request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CorsCredentials {
    /// Never send credentials; wildcard allow-origin is accepted.
    Omit,
    /// Send credentials only to same-origin URLs.
    SameOrigin,
    /// Send credentials cross-origin too; wildcard allow-origin is rejected
    /// and `Access-Control-Allow-Credentials: true` is required.
    Include,
}

/// Why a CORS request or response failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CorsViolation {
    /// A `SameOrigin` request targeted another origin.
    CrossOriginDenied {
        /// Request origin.
        origin: String,
        /// Target URL.
        target: String,
    },
    /// No `Access-Control-Allow-Origin` header was present.
    MissingAllowOrigin {
        /// Target URL.
        target: String,
    },
    /// `Access-Control-Allow-Origin` did not match the request origin.
    OriginMismatch {
        /// Request origin.
        origin: String,
        /// Header value received.
        allowed: String,
    },
    /// Wildcard allow-origin cannot be used with credentials.
    WildcardWithCredentials {
        /// Target URL.
        target: String,
    },
    /// Credentials were requested but `Access-Control-Allow-Credentials` is
    /// not `true`.
    CredentialsNotAllowed {
        /// Target URL.
        target: String,
    },
    /// Preflight did not allow the HTTP method.
    MethodNotAllowed {
        /// Requested method.
        method: String,
    },
    /// Preflight did not allow one or more request headers.
    HeaderNotAllowed {
        /// Disallowed header.
        header: String,
    },
    /// Preflight requested a method that is not valid.
    InvalidMethod {
        /// Requested method.
        method: String,
    },
}

impl fmt::Display for CorsViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CrossOriginDenied { origin, target } => {
                write!(f, "cross-origin request from {origin} to {target} denied")
            }
            Self::MissingAllowOrigin { target } => {
                write!(
                    f,
                    "CORS response from {target} has no Access-Control-Allow-Origin"
                )
            }
            Self::OriginMismatch { origin, allowed } => {
                write!(
                    f,
                    "CORS allow-origin '{allowed}' does not match origin '{origin}'"
                )
            }
            Self::WildcardWithCredentials { target } => {
                write!(
                    f,
                    "CORS wildcard allow-origin is not allowed with credentials for {target}"
                )
            }
            Self::CredentialsNotAllowed { target } => {
                write!(f, "CORS response from {target} does not allow credentials")
            }
            Self::MethodNotAllowed { method } => {
                write!(f, "CORS preflight does not allow method {method}")
            }
            Self::HeaderNotAllowed { header } => {
                write!(f, "CORS preflight does not allow header {header}")
            }
            Self::InvalidMethod { method } => write!(f, "invalid CORS request method '{method}'"),
        }
    }
}

/// True when two URLs share scheme, host, and effective port.
#[must_use]
pub fn same_origin(a: &Url, b: &Url) -> bool {
    a.origin() == b.origin()
}

/// Formats an origin as `scheme://host[:port]` (default ports omitted).
#[must_use]
pub fn format_origin(origin: &Origin) -> String {
    let mut out = String::new();
    out.push_str(origin.scheme.as_str());
    out.push_str("://");
    if origin.host.contains(':') {
        out.push('[');
        out.push_str(&origin.host);
        out.push(']');
    } else {
        out.push_str(&origin.host);
    }
    if origin.port != origin.scheme.default_port() {
        out.push(':');
        out.push_str(&origin.port.to_string());
    }
    out
}

fn origin_matches(origin: &Origin, value: &str) -> bool {
    let value = value.trim();
    if value == "*" {
        return true;
    }
    // Compare canonical serialization while accepting default-port omission.
    if value == format_origin(origin) {
        return true;
    }
    if origin.port == origin.scheme.default_port() {
        // Accept an explicit default port in the header.
        let with_port = format!("{}:{}", format_origin(origin), origin.port);
        return value == with_port;
    }
    false
}

fn header_value<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    headers.get(name)
}

fn has_method_token(headers: &Headers, name: &str, want: &str) -> bool {
    let want = want.trim();
    headers.get_all(name).iter().any(|value| {
        value.split(',').any(|token| {
            let token = token.trim();
            token == "*" || token.eq_ignore_ascii_case(want)
        })
    })
}

/// Checks a non-preflight CORS response. Same-origin responses always pass.
/// No-CORS responses pass without granting readable access (callers must not
/// expose their bytes to cross-origin scripts).
///
/// # Errors
/// Returns a typed `CorsViolation` when the response does not grant access.
pub fn check_cors_response(
    request_origin: &Origin,
    target: &Url,
    mode: CorsMode,
    credentials: CorsCredentials,
    headers: &Headers,
) -> Result<(), CorsViolation> {
    if *request_origin == target.origin() {
        return Ok(());
    }
    match mode {
        CorsMode::NoCors => Ok(()),
        CorsMode::SameOrigin => Err(CorsViolation::CrossOriginDenied {
            origin: format_origin(request_origin),
            target: target.as_string(),
        }),
        CorsMode::Cors => {
            let allow = header_value(headers, "Access-Control-Allow-Origin")
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .ok_or_else(|| CorsViolation::MissingAllowOrigin {
                    target: target.as_string(),
                })?;
            let with_credentials = credentials == CorsCredentials::Include;
            if allow == "*" {
                if with_credentials {
                    return Err(CorsViolation::WildcardWithCredentials {
                        target: target.as_string(),
                    });
                }
            } else if !origin_matches(request_origin, allow) {
                return Err(CorsViolation::OriginMismatch {
                    origin: format_origin(request_origin),
                    allowed: allow.to_string(),
                });
            }
            if with_credentials {
                let credentials_ok = headers
                    .get_all("Access-Control-Allow-Credentials")
                    .iter()
                    .any(|value| value.trim().eq_ignore_ascii_case("true"));
                if !credentials_ok {
                    return Err(CorsViolation::CredentialsNotAllowed {
                        target: target.as_string(),
                    });
                }
            }
            Ok(())
        }
    }
}

/// Checks a CORS preflight response for `method` and `requested_headers`.
///
/// # Errors
/// Returns a typed `CorsViolation` when the preflight response does not allow
/// the method or headers.
pub fn check_cors_preflight(
    request_origin: &Origin,
    target: &Url,
    method: &str,
    requested_headers: &[String],
    credentials: CorsCredentials,
    headers: &Headers,
) -> Result<(), CorsViolation> {
    let method = method.trim();
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase() || b == b'-') {
        return Err(CorsViolation::InvalidMethod {
            method: method.to_string(),
        });
    }
    if *request_origin == target.origin() {
        return Ok(());
    }
    check_cors_response(request_origin, target, CorsMode::Cors, credentials, headers)?;
    if !has_method_token(headers, "Access-Control-Allow-Methods", method) {
        return Err(CorsViolation::MethodNotAllowed {
            method: method.to_string(),
        });
    }
    for header in requested_headers {
        if !has_method_token(headers, "Access-Control-Allow-Headers", header) {
            return Err(CorsViolation::HeaderNotAllowed {
                header: header.clone(),
            });
        }
    }
    Ok(())
}

/// True when a request can be sent without a CORS preflight.
///
/// `method` must be uppercase. Only GET, HEAD, POST and CORS-safelisted request
/// headers are permitted.
#[must_use]
pub fn is_cors_safelisted_request(method: &str, headers: &[String]) -> bool {
    if !matches!(method, "GET" | "HEAD" | "POST") {
        return false;
    }
    headers.iter().all(|name| {
        let lower = name.trim().to_ascii_lowercase();
        matches!(
            lower.as_str(),
            "accept" | "accept-language" | "content-language" | "content-type"
        )
    })
}

/// Format helper used by error messages: `scheme://host:port`.
#[must_use]
pub fn origin_label(scheme: Scheme, host: &str, port: u16) -> String {
    let origin = Origin {
        scheme,
        host: host.to_string(),
        port,
    };
    format_origin(&origin)
}
