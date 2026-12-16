//! In-memory cookie jar with RFC 6265-style domain/path/expiry matching.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::http::Headers;
use crate::site::{Site, is_ip_address, is_public_suffix, site_for_url};
use crate::url::{Scheme, Url};

/// SameSite cookie attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SameSite {
    /// Lax (default policy when unspecified for cross-site requests).
    Lax,
    /// Strict.
    Strict,
    /// None.
    None,
}

/// Request-time site context used for SameSite enforcement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CookieContext {
    /// Schemeful site of the initiating document, when known. `None` means a
    /// top-level navigation with no initiator (treated as same-site).
    pub initiator: Option<Site>,
    /// True when this request is a safe (GET/HEAD) top-level navigation.
    pub top_level_safe_navigation: bool,
}

impl Default for CookieContext {
    fn default() -> Self {
        Self {
            initiator: None,
            top_level_safe_navigation: true,
        }
    }
}

impl CookieContext {
    /// Subresource request initiated by a document at `document_url`.
    #[must_use]
    pub fn subresource(document_url: &Url) -> Self {
        Self {
            initiator: Some(site_for_url(document_url)),
            top_level_safe_navigation: false,
        }
    }

    /// Top-level navigation initiated by a document at `document_url`.
    #[must_use]
    pub fn top_level_from(document_url: &Url, safe_method: bool) -> Self {
        Self {
            initiator: Some(site_for_url(document_url)),
            top_level_safe_navigation: safe_method,
        }
    }
}

/// One stored cookie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cookie {
    /// Cookie name.
    pub name: String,
    /// Cookie value.
    pub value: String,
    /// Canonical lowercase domain.
    pub domain: String,
    /// True when Domain attribute was absent (host-only cookie).
    pub host_only: bool,
    /// Path prefix.
    pub path: String,
    /// Secure attribute.
    pub secure: bool,
    /// HttpOnly attribute (not exposed to script).
    pub http_only: bool,
    /// SameSite attribute.
    pub same_site: SameSite,
    /// Absolute expiry; `None` means session cookie.
    pub expires: Option<SystemTime>,
    /// Creation order for deterministic ordering.
    created: u64,
}

/// Bounded in-memory cookie jar (not persisted).
#[derive(Debug, Clone)]
pub struct CookieJar {
    cookies: Vec<Cookie>,
    next_id: u64,
    max_cookies: usize,
    max_cookies_per_domain: usize,
}

impl Default for CookieJar {
    fn default() -> Self {
        Self::new()
    }
}

impl CookieJar {
    /// Creates an empty jar with bounded size.
    #[must_use]
    pub fn new() -> Self {
        Self {
            cookies: Vec::new(),
            next_id: 1,
            max_cookies: 1024,
            max_cookies_per_domain: 64,
        }
    }

    /// Number of stored cookies (including expired ones not yet pruned).
    #[must_use]
    pub fn len(&self) -> usize {
        self.cookies.len()
    }

    /// True when no cookies are stored.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty()
    }

    /// Returns the cookies currently visible for a URL, ordered by path length
    /// then creation order.
    ///
    /// `include_http_only` must be false for script-facing reads.
    #[must_use]
    pub fn cookies_for_url(&self, url: &Url, include_http_only: bool) -> Vec<&Cookie> {
        self.cookies_for_url_with_context(url, include_http_only, &CookieContext::default())
    }

    /// Returns cookies visible for a URL under an explicit SameSite request
    /// context, ordered by longer path then creation order.
    #[must_use]
    pub fn cookies_for_url_with_context(
        &self,
        url: &Url,
        include_http_only: bool,
        context: &CookieContext,
    ) -> Vec<&Cookie> {
        let now = SystemTime::now();
        let target_site = site_for_url(url);
        let same_site = context
            .initiator
            .as_ref()
            .is_none_or(|initiator| initiator == &target_site);
        let mut matched: Vec<&Cookie> = self
            .cookies
            .iter()
            .filter(|cookie| !cookie.is_expired(now))
            .filter(|cookie| include_http_only || !cookie.http_only)
            .filter(|cookie| !cookie.secure || url.scheme == Scheme::Https)
            .filter(|cookie| domain_matches(&url.host, &cookie.domain, cookie.host_only))
            .filter(|cookie| path_matches(&url.path, &cookie.path))
            .filter(|cookie| match cookie.same_site {
                SameSite::None => true,
                SameSite::Strict => same_site,
                SameSite::Lax => same_site || context.top_level_safe_navigation,
            })
            .collect();
        matched.sort_by(|a, b| {
            b.path
                .len()
                .cmp(&a.path.len())
                .then_with(|| a.created.cmp(&b.created))
        });
        matched
    }

    /// Builds a `Cookie` request header value for a URL, or `None` when no
    /// cookies match.
    #[must_use]
    pub fn cookie_header(&self, url: &Url, include_http_only: bool) -> Option<String> {
        self.cookie_header_with_context(url, include_http_only, &CookieContext::default())
    }

    /// Builds a `Cookie` header under an explicit SameSite request context.
    #[must_use]
    pub fn cookie_header_with_context(
        &self,
        url: &Url,
        include_http_only: bool,
        context: &CookieContext,
    ) -> Option<String> {
        let cookies = self.cookies_for_url_with_context(url, include_http_only, context);
        if cookies.is_empty() {
            return None;
        }
        Some(
            cookies
                .iter()
                .map(|cookie| format!("{}={}", cookie.name, cookie.value))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }

    /// Stores cookies from response `Set-Cookie` headers for `url`.
    ///
    /// Invalid cookies are rejected. Returns the number of cookies stored.
    pub fn store_from_headers(&mut self, url: &Url, headers: &Headers) -> usize {
        let mut stored = 0;
        for value in headers.get_all("Set-Cookie") {
            if self.store_cookie(url, value).is_ok() {
                stored += 1;
            }
        }
        self.prune();
        stored
    }

    /// Parses and stores one `Set-Cookie` value. Returns `false` for rejected
    /// cookies.
    ///
    /// # Errors
    /// Returns a short reason string when the cookie violates rules.
    pub fn store_cookie(&mut self, url: &Url, header: &str) -> Result<(), &'static str> {
        if header.len() > 4096 || header.bytes().any(|b| b == 0 || b == b'\r' || b == b'\n') {
            return Err("invalid cookie characters");
        }
        let mut parts = header.split(';');
        let pair = parts.next().ok_or("empty cookie")?.trim();
        let Some((name, value)) = pair.split_once('=') else {
            return Err("missing name=value");
        };
        let name = name.trim();
        let value = value.trim();
        if name.is_empty() || !is_cookie_name(name) || value.len() > 4096 {
            return Err("invalid cookie name or value");
        }
        if value
            .bytes()
            .any(|b| b <= 0x20 || b == 0x7f || b == b';' || b == b',')
        {
            return Err("invalid cookie value character");
        }
        let now = SystemTime::now();
        let mut domain = url.host.clone();
        let mut host_only = true;
        let mut path = default_path(&url.path);
        let mut secure = false;
        let mut http_only = false;
        let mut same_site = SameSite::Lax;
        let mut expires: Option<SystemTime> = None;
        let mut max_age_seen = false;
        for attribute in parts {
            let attribute = attribute.trim();
            if attribute.is_empty() {
                continue;
            }
            let (key, val) = match attribute.split_once('=') {
                Some((key, val)) => (key.trim(), Some(val.trim())),
                None => (attribute, None),
            };
            if key.eq_ignore_ascii_case("Domain") {
                let Some(val) = val else { continue };
                if is_ip_address(&url.host) {
                    return Err("Domain attribute is not allowed on IP hosts");
                }
                let candidate = val.trim_start_matches('.').to_ascii_lowercase();
                if candidate.is_empty() || !host_matches_domain(&url.host, &candidate) {
                    return Err("domain does not match request host");
                }
                if is_public_suffix(&candidate) && candidate != url.host {
                    return Err("Domain attribute is a public suffix");
                }
                if !candidate.contains('.') && candidate != url.host {
                    return Err("single-label domain attribute rejected");
                }
                domain = candidate;
                host_only = false;
            } else if key.eq_ignore_ascii_case("Path") {
                if let Some(val) = val
                    && val.starts_with('/')
                    && !val.bytes().any(|b| b <= 0x20 || b == 0x7f || b == b';')
                {
                    path = val.to_string();
                }
            } else if key.eq_ignore_ascii_case("Secure") {
                secure = true;
            } else if key.eq_ignore_ascii_case("HttpOnly") {
                http_only = true;
            } else if key.eq_ignore_ascii_case("SameSite") {
                if let Some(val) = val {
                    same_site = match val.to_ascii_lowercase().as_str() {
                        "strict" => SameSite::Strict,
                        "none" => SameSite::None,
                        "lax" => SameSite::Lax,
                        other => {
                            return Err(if other.is_empty() {
                                "empty SameSite"
                            } else {
                                "unknown SameSite"
                            });
                        }
                    };
                }
            } else if key.eq_ignore_ascii_case("Max-Age") {
                let Some(val) = val else { continue };
                let Ok(seconds) = val.parse::<i64>() else {
                    continue;
                };
                max_age_seen = true;
                if seconds <= 0 {
                    expires = Some(UNIX_EPOCH);
                } else {
                    let clamped = (seconds as u64).min(400 * 24 * 3600);
                    expires = Some(now + Duration::from_secs(clamped));
                }
            } else if key.eq_ignore_ascii_case("Expires") {
                if max_age_seen {
                    continue;
                }
                if let Some(parsed) = parse_http_date(val.unwrap_or("")) {
                    expires = Some(parsed);
                }
            }
        }
        if secure && url.scheme != Scheme::Https {
            // A non-secure origin may not set Secure cookies in modern
            // browsers; reject to keep policy conservative.
            return Err("Secure cookie from non-secure origin");
        }
        if same_site == SameSite::None && !secure {
            return Err("SameSite=None requires Secure");
        }
        if name.starts_with("__Secure-") && (!secure || url.scheme != Scheme::Https) {
            return Err("__Secure- prefix requires Secure and HTTPS");
        }
        if name.starts_with("__Host-")
            && (!secure || !host_only || path != "/" || url.scheme != Scheme::Https)
        {
            return Err("__Host- prefix requires Secure, HTTPS, no Domain, and Path=/");
        }
        let expired = expires.is_some_and(|time| time <= now);
        // Remove any existing cookie with the same name/domain/path.
        self.cookies.retain(|cookie| {
            !(cookie.name == name && cookie.domain == domain && cookie.path == path)
        });
        if expired {
            return Ok(());
        }
        // Enforce per-domain bound by removing oldest for that domain.
        let domain_count = self
            .cookies
            .iter()
            .filter(|cookie| cookie.domain == domain)
            .count();
        if domain_count >= self.max_cookies_per_domain
            && let Some(index) = self
                .cookies
                .iter()
                .position(|cookie| cookie.domain == domain)
        {
            self.cookies.remove(index);
        }
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);
        self.cookies.push(Cookie {
            name: name.to_string(),
            value: value.to_string(),
            domain,
            host_only,
            path,
            secure,
            http_only,
            same_site,
            expires,
            created: id,
        });
        Ok(())
    }

    /// Removes expired cookies and enforces the total jar bound (oldest first).
    pub fn prune(&mut self) {
        let now = SystemTime::now();
        self.cookies.retain(|cookie| !cookie.is_expired(now));
        while self.cookies.len() > self.max_cookies {
            let mut oldest_index = 0usize;
            for (index, cookie) in self.cookies.iter().enumerate() {
                if cookie.created < self.cookies[oldest_index].created {
                    oldest_index = index;
                }
            }
            self.cookies.remove(oldest_index);
        }
    }

    /// Clears all cookies.
    pub fn clear(&mut self) {
        self.cookies.clear();
    }
}

impl Cookie {
    /// True when the cookie has an expiry at or before now.
    #[must_use]
    pub fn is_expired(&self, now: SystemTime) -> bool {
        self.expires.is_some_and(|expiry| expiry <= now)
    }
}

fn is_cookie_name(name: &str) -> bool {
    name.bytes().all(|b| {
        b > 0x20
            && b < 0x7f
            && !matches!(
                b,
                b'(' | b')'
                    | b'<'
                    | b'>'
                    | b'@'
                    | b','
                    | b';'
                    | b':'
                    | b'\\'
                    | b'"'
                    | b'/'
                    | b'['
                    | b']'
                    | b'?'
                    | b'='
                    | b'{'
                    | b'}'
            )
    })
}

fn default_path(request_path: &str) -> String {
    if !request_path.starts_with('/') {
        return "/".to_string();
    }
    match request_path.rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(index) => request_path[..index].to_string(),
    }
}

fn host_matches_domain(host: &str, domain: &str) -> bool {
    host == domain
        || (host.len() > domain.len()
            && host.ends_with(domain)
            && host.as_bytes()[host.len() - domain.len() - 1] == b'.')
}

fn domain_matches(host: &str, domain: &str, host_only: bool) -> bool {
    if host_only {
        host == domain
    } else {
        host_matches_domain(host, domain)
    }
}

fn path_matches(request_path: &str, cookie_path: &str) -> bool {
    if request_path == cookie_path {
        return true;
    }
    if !request_path.starts_with(cookie_path) {
        return false;
    }
    cookie_path.ends_with('/') || request_path.as_bytes().get(cookie_path.len()) == Some(&b'/')
}

pub(crate) fn parse_http_date(input: &str) -> Option<SystemTime> {
    // IMF-fixdate: "Sun, 06 Nov 1994 08:49:37 GMT"
    let input = input.trim();
    let mut parts = input.split_whitespace();
    let _weekday = parts.next()?;
    let day: u32 = parts.next()?.parse().ok()?;
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i32 = parts.next()?.parse().ok()?;
    let time = parts.next()?;
    let zone = parts.next()?;
    if zone != "GMT" || parts.next().is_some() {
        return None;
    }
    let mut time_parts = time.split(':');
    let hour: u32 = time_parts.next()?.parse().ok()?;
    let minute: u32 = time_parts.next()?.parse().ok()?;
    let second: u32 = time_parts.next()?.parse().ok()?;
    if time_parts.next().is_some()
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
        || year < 1970
    {
        return None;
    }
    let days = days_since_epoch(year, month, day)?;
    let seconds = days
        .checked_mul(86_400)?
        .checked_add(i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second))?;
    UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(seconds).ok()?))
}

fn days_since_epoch(year: i32, month: u32, day: u32) -> Option<i64> {
    // Howard Hinnant's civil calendar algorithm.
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}
