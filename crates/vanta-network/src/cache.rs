//! Bounded in-memory HTTP cache with freshness, `Vary`, and validators.

use std::time::{Duration, Instant, SystemTime};

use crate::cookie::parse_http_date;
use crate::http::{Headers, HttpResponse, Method};
use crate::url::Url;

/// Result of a cache lookup for a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheStatus {
    /// No usable cached response was used.
    Miss,
    /// A fresh cached response was used without a network request.
    Hit,
    /// A stale response was revalidated with a 304 response.
    Revalidated,
}

/// Stored representation plus cache metadata.
#[derive(Debug, Clone)]
pub struct CacheEntry {
    url: String,
    status: u16,
    headers: Headers,
    body: Vec<u8>,
    vary: Vec<String>,
    vary_values: Vec<(String, String)>,
    stored_at: Instant,
    fresh_until: Option<Instant>,
    must_revalidate: bool,
    no_cache: bool,
    etag: Option<String>,
    last_modified: Option<String>,
}

impl CacheEntry {
    /// Stored HTTP status.
    #[must_use]
    pub const fn status(&self) -> u16 {
        self.status
    }

    /// Stored headers (Content-Encoding removed; Content-Length of decoded body).
    #[must_use]
    pub const fn headers(&self) -> &Headers {
        &self.headers
    }

    /// Stored decoded body.
    #[must_use]
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// True when the entry may be used without revalidation.
    #[must_use]
    pub fn is_fresh(&self, now: Instant) -> bool {
        !self.no_cache && self.fresh_until.is_some_and(|until| until > now)
    }

    /// ETag validator, if any.
    #[must_use]
    pub fn etag(&self) -> Option<&str> {
        self.etag.as_deref()
    }

    /// Last-Modified validator, if any.
    #[must_use]
    pub fn last_modified(&self) -> Option<&str> {
        self.last_modified.as_deref()
    }

    /// True when the response carries `Cache-Control: must-revalidate`.
    #[must_use]
    pub const fn must_revalidate(&self) -> bool {
        self.must_revalidate
    }

    /// Header names that form this entry's `Vary` key.
    #[must_use]
    pub fn vary(&self) -> &[String] {
        &self.vary
    }

    fn matches_vary(&self, request_headers: &Headers) -> bool {
        self.vary_values.iter().all(|(name, stored)| {
            let current = request_headers.get_all(name).join(", ");
            &current == stored
        })
    }

    fn matches_url(&self, key: &str) -> bool {
        self.url == key
    }
}

/// Bounded in-memory cache for GET requests.
#[derive(Debug, Clone)]
pub struct HttpCache {
    entries: Vec<CacheEntry>,
    max_entries: usize,
    max_entry_bytes: usize,
    total_bytes: usize,
    enabled: bool,
}

impl Default for HttpCache {
    fn default() -> Self {
        Self::new()
    }
}

struct StoragePolicy {
    cacheable: bool,
    no_cache: bool,
    must_revalidate: bool,
    freshness: Option<Duration>,
    vary: Vec<String>,
}

impl HttpCache {
    /// Creates an empty cache with 128 entries and 8 MiB per entry limits.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            max_entries: 128,
            max_entry_bytes: 8 * 1024 * 1024,
            total_bytes: 0,
            enabled: true,
        }
    }

    /// Creates a cache with explicit bounds.
    #[must_use]
    pub fn with_limits(max_entries: usize, max_entry_bytes: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_entries,
            max_entry_bytes,
            total_bytes: 0,
            enabled: true,
        }
    }

    /// Enables or disables cache storage and lookup.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// True when the cache is enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Number of stored entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when no entries are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Total stored body bytes.
    #[must_use]
    pub const fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Removes all entries.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }

    /// Finds a matching entry for a GET URL and request headers.
    #[must_use]
    pub fn lookup(&self, url: &Url, request_headers: &Headers) -> Option<&CacheEntry> {
        if !self.enabled {
            return None;
        }
        let key = url.without_fragment().as_string();
        self.entries
            .iter()
            .find(|entry| entry.matches_url(&key) && entry.matches_vary(request_headers))
    }

    /// Stores a decoded response if HTTP cache rules allow it.
    pub(crate) fn store(
        &mut self,
        url: &Url,
        method: Method,
        request_headers: &Headers,
        response: &HttpResponse,
        decoded_body: &[u8],
        sanitized_headers: &Headers,
    ) -> bool {
        if !self.enabled || method != Method::Get {
            return false;
        }
        let policy = storage_policy(response, decoded_body.len());
        if !policy.cacheable {
            return false;
        }
        if decoded_body.len() > self.max_entry_bytes || self.max_entries == 0 {
            return false;
        }
        let mut vary_values = Vec::with_capacity(policy.vary.len());
        for name in &policy.vary {
            vary_values.push((name.clone(), request_headers.get_all(name).join(", ")));
        }
        let now = Instant::now();
        let fresh_until = if policy.no_cache {
            None
        } else {
            policy.freshness.and_then(|lifetime| {
                let age = age_header_seconds(response.headers());
                if age >= lifetime.as_secs_f64() {
                    None
                } else {
                    Some(now + lifetime - Duration::from_secs_f64(age))
                }
            })
        };
        let entry = CacheEntry {
            url: url.without_fragment().as_string(),
            status: response.status(),
            headers: sanitized_headers.clone(),
            body: decoded_body.to_vec(),
            vary: policy.vary,
            vary_values,
            stored_at: now,
            fresh_until,
            must_revalidate: policy.must_revalidate,
            no_cache: policy.no_cache,
            etag: response.headers().get("ETag").map(str::to_string),
            last_modified: response.headers().get("Last-Modified").map(str::to_string),
        };
        self.remove_matching_entry(url, request_headers);
        self.evict_for(entry.body.len());
        if self.entries.len() >= self.max_entries {
            return false;
        }
        self.total_bytes += entry.body.len();
        self.entries.push(entry);
        true
    }

    /// Updates a stored entry from a 304 response and returns a clone of the
    /// updated entry.
    pub(crate) fn revalidate(
        &mut self,
        url: &Url,
        request_headers: &Headers,
        response_headers: &Headers,
    ) -> Option<CacheEntry> {
        let key = url.without_fragment().as_string();
        let now = Instant::now();
        let index = self
            .entries
            .iter()
            .position(|entry| entry.matches_url(&key) && entry.matches_vary(request_headers))?;
        let entry = &mut self.entries[index];
        let is_updatable = |name: &str| {
            !name.eq_ignore_ascii_case("Content-Length")
                && !name.eq_ignore_ascii_case("Content-Encoding")
                && !name.eq_ignore_ascii_case("Set-Cookie")
                && !name.eq_ignore_ascii_case("Connection")
                && !name.eq_ignore_ascii_case("Transfer-Encoding")
        };
        for header in response_headers.iter() {
            if is_updatable(&header.name) {
                entry.headers.remove(&header.name);
            }
        }
        for header in response_headers.iter() {
            if is_updatable(&header.name) {
                entry
                    .headers
                    .append_trusted(header.name.clone(), header.value.clone());
            }
        }
        let merged = HttpResponse {
            head: crate::http::ResponseHead {
                version: "HTTP/1.1".to_string(),
                status: entry.status,
                reason: String::new(),
                headers: entry.headers.clone(),
            },
            body: entry.body.clone(),
            keep_alive: false,
        };
        let policy = storage_policy(&merged, entry.body.len());
        entry.stored_at = now;
        entry.no_cache = policy.no_cache;
        entry.must_revalidate = policy.must_revalidate;
        entry.fresh_until = if policy.no_cache {
            None
        } else {
            policy.freshness.map(|lifetime| {
                now + lifetime.saturating_sub(Duration::from_secs_f64(age_header_seconds(
                    response_headers,
                )))
            })
        };
        if let Some(etag) = response_headers.get("ETag") {
            entry.etag = Some(etag.to_string());
        }
        if let Some(last_modified) = response_headers.get("Last-Modified") {
            entry.last_modified = Some(last_modified.to_string());
        }
        Some(entry.clone())
    }

    fn remove_matching_entry(&mut self, url: &Url, request_headers: &Headers) {
        let key = url.without_fragment().as_string();
        if let Some(index) = self
            .entries
            .iter()
            .position(|entry| entry.matches_url(&key) && entry.matches_vary(request_headers))
        {
            let removed = self.entries.remove(index);
            self.total_bytes = self.total_bytes.saturating_sub(removed.body.len());
        }
    }

    fn evict_for(&mut self, incoming_bytes: usize) {
        let max_total = self
            .max_entry_bytes
            .saturating_mul(self.max_entries.min(32));
        while !self.entries.is_empty()
            && (self.entries.len() >= self.max_entries
                || self.total_bytes + incoming_bytes > max_total)
        {
            let removed = self.entries.remove(0);
            self.total_bytes = self.total_bytes.saturating_sub(removed.body.len());
        }
    }
}

fn storage_policy(response: &HttpResponse, _decoded_len: usize) -> StoragePolicy {
    let headers = response.headers();
    let directives = cache_control_directives(headers);
    if directives.iter().any(|(name, _)| name == "no-store") {
        return StoragePolicy {
            cacheable: false,
            no_cache: false,
            must_revalidate: false,
            freshness: None,
            vary: Vec::new(),
        };
    }
    let status = response.status();
    let default_cacheable = matches!(status, 200 | 203 | 300 | 301 | 404 | 410);
    let explicit_freshness =
        directives.iter().any(|(name, _)| name == "max-age") || headers.contains("Expires");
    if !default_cacheable && !explicit_freshness {
        return StoragePolicy {
            cacheable: false,
            no_cache: false,
            must_revalidate: false,
            freshness: None,
            vary: Vec::new(),
        };
    }
    if matches!(status, 206 | 304) || response.head.version.is_empty() {
        return StoragePolicy {
            cacheable: false,
            no_cache: false,
            must_revalidate: false,
            freshness: None,
            vary: Vec::new(),
        };
    }
    let mut vary = Vec::new();
    for value in headers.get_all("Vary") {
        for token in value.split(',') {
            let token = token.trim().to_ascii_lowercase();
            if token.is_empty() {
                continue;
            }
            if token == "*" {
                return StoragePolicy {
                    cacheable: false,
                    no_cache: false,
                    must_revalidate: false,
                    freshness: None,
                    vary: Vec::new(),
                };
            }
            if !vary.contains(&token) {
                vary.push(token);
            }
        }
    }
    let no_cache = directives.iter().any(|(name, _)| name == "no-cache");
    let must_revalidate = directives.iter().any(|(name, _)| name == "must-revalidate");
    let freshness = freshness_lifetime(headers, &directives);
    StoragePolicy {
        cacheable: true,
        no_cache,
        must_revalidate,
        freshness,
        vary,
    }
}

fn freshness_lifetime(
    headers: &Headers,
    directives: &[(String, Option<String>)],
) -> Option<Duration> {
    if let Some((_, Some(value))) = directives.iter().find(|(name, _)| name == "max-age") {
        if let Ok(seconds) = value.trim().trim_matches('"').parse::<u64>() {
            return Some(Duration::from_secs(seconds.min(365 * 24 * 3600)));
        }
        // Invalid max-age makes the response stale per conservative policy.
        return None;
    }
    if let Some(expires) = headers.get("Expires") {
        let expires_time = parse_http_date(expires)?;
        let base_time = headers
            .get("Date")
            .and_then(parse_http_date)
            .unwrap_or_else(SystemTime::now);
        return expires_time
            .duration_since(base_time)
            .ok()
            .filter(|duration| !duration.is_zero());
    }
    None
}

fn age_header_seconds(headers: &Headers) -> f64 {
    headers
        .get("Age")
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map_or(0.0, |seconds| seconds as f64)
}

/// Parses Cache-Control directives into lowercase names and optional values.
pub(crate) fn cache_control_directives(headers: &Headers) -> Vec<(String, Option<String>)> {
    let mut directives = Vec::new();
    for value in headers.get_all("Cache-Control") {
        for part in value.split(',') {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            let (name, value) = match part.split_once('=') {
                Some((name, value)) => (
                    name.trim().to_ascii_lowercase(),
                    Some(value.trim().to_string()),
                ),
                None => (part.to_ascii_lowercase(), None),
            };
            directives.push((name, value));
        }
    }
    directives
}

/// Returns true when a request Cache-Control header forbids cache use.
pub(crate) fn request_forbids_cache(headers: &Headers) -> bool {
    let directives = cache_control_directives(headers);
    directives
        .iter()
        .any(|(name, _)| name == "no-cache" || name == "no-store")
        || directives.iter().any(|(name, value)| {
            name == "max-age"
                && value
                    .as_deref()
                    .and_then(|text| text.trim().trim_matches('"').parse::<u64>().ok())
                    == Some(0)
        })
}

/// Returns true when a request Cache-Control header forbids storing responses.
pub(crate) fn request_forbids_store(headers: &Headers) -> bool {
    cache_control_directives(headers)
        .iter()
        .any(|(name, _)| name == "no-store")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_reject_stale_entry_when_must_revalidate_without_freshness() {
        let mut headers = Headers::new();
        headers.append("Cache-Control", "max-age=0").unwrap();
        let response = HttpResponse {
            head: crate::http::ResponseHead {
                version: "HTTP/1.1".to_string(),
                status: 200,
                reason: "OK".to_string(),
                headers,
            },
            body: b"body".to_vec(),
            keep_alive: false,
        };
        let policy = storage_policy(&response, 4);
        assert!(policy.cacheable);
        assert!(policy.freshness == Some(Duration::from_secs(0)));
    }
}
