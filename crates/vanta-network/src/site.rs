//! Schemeful site/origin helpers, loopback trust, and the public suffix list.
//!
//! The public suffix data is the Mozilla Public Suffix List snapshot vendored
//! at `public_suffix_list.dat` (MPL-2.0 data licence; see DEPENDENCIES.md).
//! It is parsed once on first use into exact, wildcard, and exception rule
//! sets. This is a domain-name algorithm over ASCII hosts only (IDNA is not
//! implemented); IP literals are never treated as public suffixes.

use std::collections::HashSet;
use std::net::IpAddr;
use std::str::FromStr;
use std::sync::OnceLock;

use crate::url::{Scheme, Url};

/// Public suffix list snapshot shipped with this crate.
const PUBLIC_SUFFIX_LIST: &str = include_str!("public_suffix_list.dat");

struct Rules {
    exact: HashSet<&'static str>,
    wildcard: HashSet<&'static str>,
    exception: HashSet<&'static str>,
}

fn rules() -> &'static Rules {
    static RULES: OnceLock<Rules> = OnceLock::new();
    RULES.get_or_init(|| {
        let mut exact = HashSet::new();
        let mut wildcard = HashSet::new();
        let mut exception = HashSet::new();
        for line in PUBLIC_SUFFIX_LIST.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with("//") {
                continue;
            }
            let line = line.split_whitespace().next().unwrap_or("");
            if line.is_empty() {
                continue;
            }
            // Use the static slices directly: the vendored PSL rules are
            // lowercase ASCII, so only markers need stripping.
            let raw = line;
            if let Some(rest) = raw.strip_prefix('!') {
                exception.insert(rest);
            } else if let Some(rest) = raw.strip_prefix("*.") {
                wildcard.insert(rest);
            } else if !raw.contains(char::is_uppercase) {
                exact.insert(raw);
            }
        }
        Rules {
            exact,
            wildcard,
            exception,
        }
    })
}

fn normalized(host: &str) -> String {
    host.trim_end_matches('.').to_ascii_lowercase()
}

fn is_ip_host(host: &str) -> bool {
    IpAddr::from_str(host).is_ok()
}

fn matches_suffix(host: &str, suffix: &str) -> bool {
    host == suffix
        || (host.len() > suffix.len()
            && host.ends_with(suffix)
            && host.as_bytes()[host.len() - suffix.len() - 1] == b'.')
}

/// Returns true when the host is an IP literal.
#[must_use]
pub fn is_ip_address(host: &str) -> bool {
    is_ip_host(&normalized(host))
}

/// Returns the public suffix for `host` using the vendored PSL rules.
///
/// IP literals and empty hosts return an empty string. Unknown TLDs use the
/// implicit `*` rule (the last label).
#[must_use]
pub fn public_suffix(host: &str) -> String {
    let host = normalized(host);
    if host.is_empty() {
        return String::new();
    }
    let rules = rules();
    // Exception rules take priority and remove the leftmost label from the
    // public suffix: `!city.kawasaki.jp` makes `kawasaki.jp` the suffix.
    for exception in &rules.exception {
        if matches_suffix(&host, exception) {
            let mut labels: Vec<&str> = host.split('.').collect();
            if labels.len() > 1 {
                labels.remove(0);
                return labels.join(".");
            }
            return host;
        }
    }
    let mut best: Option<usize> = None;
    for exact in &rules.exact {
        if matches_suffix(&host, exact) {
            let labels = exact.split('.').count();
            if best.is_none_or(|current| labels > current) {
                best = Some(labels);
            }
        }
    }
    for wildcard in &rules.wildcard {
        // `*.base` matches `<label>.base` and any subdomain of that; the
        // public suffix is the label immediately before `base` plus `base`.
        if host == *wildcard || matches_suffix(&host, wildcard) {
            let base_labels = wildcard.split('.').count();
            let host_labels: Vec<&str> = host.split('.').collect();
            if host_labels.len() > base_labels {
                let labels = base_labels + 1;
                if best.is_none_or(|current| labels > current) {
                    best = Some(labels);
                }
            } else if host == *wildcard {
                let labels = base_labels;
                if best.is_none_or(|current| labels > current) {
                    best = Some(labels);
                }
            }
        }
    }
    let labels: Vec<&str> = host.split('.').collect();
    let count = best.unwrap_or(1).min(labels.len()).max(1);
    labels[labels.len() - count..].join(".")
}

/// True when `host` itself is a public suffix (or an IP literal).
#[must_use]
pub fn is_public_suffix(host: &str) -> bool {
    let host = normalized(host);
    if host.is_empty() || is_ip_host(&host) {
        return true;
    }
    public_suffix(&host) == host
}

/// Returns the registrable domain (public suffix plus one label), or `None`
/// for IP literals and public suffixes themselves.
#[must_use]
pub fn registrable_domain(host: &str) -> Option<String> {
    let host = normalized(host);
    if host.is_empty() || is_ip_host(&host) {
        return None;
    }
    let suffix = public_suffix(&host);
    if suffix.is_empty() || host == suffix {
        return None;
    }
    let suffix_labels = suffix.split('.').count();
    let labels: Vec<&str> = host.split('.').collect();
    let count = suffix_labels + 1;
    if labels.len() < count {
        return None;
    }
    Some(labels[labels.len() - count..].join("."))
}

/// A schemeful site for SameSite cookie decisions: scheme + registrable domain
/// (or the host itself for IPs and non-registrable single-label hosts).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Site {
    /// URL scheme.
    pub scheme: Scheme,
    /// Registrable domain or host.
    pub domain: String,
}

/// Computes the schemeful site for a URL.
#[must_use]
pub fn site_for_url(url: &Url) -> Site {
    let host = normalized(&url.host);
    Site {
        scheme: url.scheme,
        domain: registrable_domain(&host).unwrap_or(host),
    }
}

/// True when two URLs belong to the same schemeful site.
#[must_use]
pub fn is_same_site(a: &Url, b: &Url) -> bool {
    site_for_url(a) == site_for_url(b)
}

/// True for loopback hosts that Secure Contexts treats as potentially
/// trustworthy even over HTTP (`localhost`, `*.localhost`, 127.0.0.0/8, ::1).
#[must_use]
pub fn is_loopback_host(host: &str) -> bool {
    let host = normalized(host);
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    match IpAddr::from_str(&host) {
        Ok(IpAddr::V4(v4)) => v4.is_loopback(),
        Ok(IpAddr::V6(v6)) => v6.is_loopback(),
        Err(_) => false,
    }
}

/// True when the URL is a potentially trustworthy/secure context: HTTPS or
/// a loopback HTTP origin.
#[must_use]
pub fn is_potentially_trustworthy(url: &Url) -> bool {
    url.scheme == Scheme::Https || is_loopback_host(&url.host)
}
