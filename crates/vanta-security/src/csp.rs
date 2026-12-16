//! Content Security Policy Level 3 subset: parser, source-list matching, and
//! inline/nonce enforcement for script-src and common directives.

use std::fmt;

use vanta_network::Url;

/// Resource class checked against CSP directives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CspResource {
    /// Inline or external script.
    Script,
    /// Stylesheet or inline style block.
    Style,
    /// Image resource.
    Image,
    /// `fetch`/XHR/connect resource.
    Connect,
    /// Font resource.
    Font,
    /// Audio/video resource.
    Media,
    /// Nested frame/document.
    Frame,
    /// Worker script.
    Worker,
    /// Plugin/object resource.
    Object,
    /// Document base URL.
    BaseUri,
    /// Form submission target.
    FormAction,
}

impl CspResource {
    fn directive_names(self) -> &'static [&'static str] {
        match self {
            Self::Script => &["script-src-elem", "script-src", "default-src"],
            Self::Style => &["style-src-elem", "style-src", "default-src"],
            Self::Image => &["img-src", "default-src"],
            Self::Connect => &["connect-src", "default-src"],
            Self::Font => &["font-src", "default-src"],
            Self::Media => &["media-src", "default-src"],
            Self::Frame => &["frame-src", "child-src", "default-src"],
            Self::Worker => &["worker-src", "child-src", "script-src", "default-src"],
            Self::Object => &["object-src", "default-src"],
            Self::BaseUri => &["base-uri"],
            Self::FormAction => &["form-action"],
        }
    }
}

/// One parsed CSP policy (one header/meta value item).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CspPolicy {
    /// Raw policy text for violation messages.
    pub raw: String,
    /// Directives in first-seen order with their source-list tokens.
    pub directives: Vec<(String, Vec<String>)>,
    /// Directives recognized as unsupported by enforcement.
    pub unsupported_directives: Vec<String>,
    /// Source tokens recognized as unsupported (hashes, unknown keywords).
    pub unsupported_sources: Vec<String>,
    /// Whether `upgrade-insecure-requests` is present.
    pub upgrade_insecure_requests: bool,
    /// Whether `block-all-mixed-content` is present.
    pub block_all_mixed_content: bool,
}

/// A set of enforcing CSP policies. Every policy must allow an action.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CspPolicyList {
    /// Enforcing policies in header/document order.
    pub policies: Vec<CspPolicy>,
}

/// Typed CSP enforcement failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CspViolation {
    /// Directive that blocked the action (for inline checks this is the
    /// effective script/style directive).
    pub directive: String,
    /// Blocked URL or `"inline"`.
    pub blocked: String,
    /// Document URL that supplied the policy.
    pub document: String,
    /// Resource class.
    pub resource: CspResource,
    /// True for inline script/style blocks.
    pub inline: bool,
    /// Raw policy that produced the decision.
    pub policy: String,
    /// Human-readable reason.
    pub reason: &'static str,
}

impl fmt::Display for CspViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "CSP violation: {} blocked by directive '{}' ({}) in policy \"{}\"",
            self.blocked, self.directive, self.reason, self.policy
        )
    }
}

impl std::error::Error for CspViolation {}

const KNOWN_DIRECTIVES: &[&str] = &[
    "default-src",
    "script-src",
    "script-src-elem",
    "script-src-attr",
    "style-src",
    "style-src-elem",
    "style-src-attr",
    "img-src",
    "connect-src",
    "font-src",
    "media-src",
    "object-src",
    "frame-src",
    "child-src",
    "worker-src",
    "manifest-src",
    "base-uri",
    "form-action",
    "frame-ancestors",
    "upgrade-insecure-requests",
    "block-all-mixed-content",
    "report-uri",
    "report-to",
    "sandbox",
    "require-trusted-types-for",
    "trusted-types",
    "prefetch-src",
    "navigate-to",
];

/// Parses one `Content-Security-Policy` header value (which may contain
/// comma-separated policies) into enforcing policies.
///
/// Malformed or empty policies are ignored conservatively as CSP requires;
/// unsupported directives/sources are recorded on each policy rather than
/// silently treated as permissive. An empty source list (`directive`) blocks
/// all sources for that directive.
#[must_use]
pub fn parse_csp_header(value: &str) -> CspPolicyList {
    let mut policies = Vec::new();
    // Split on commas outside single quotes so source tokens stay intact.
    let mut current = String::new();
    let mut in_quote = false;
    for ch in value.chars() {
        match ch {
            '\'' => {
                in_quote = !in_quote;
                current.push(ch);
            }
            ',' if !in_quote => {
                if !current.trim().is_empty() {
                    policies.push(parse_policy(&current));
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if !current.trim().is_empty() {
        policies.push(parse_policy(&current));
    }
    CspPolicyList { policies }
}

fn parse_policy(raw: &str) -> CspPolicy {
    let mut directives: Vec<(String, Vec<String>)> = Vec::new();
    let mut unsupported_directives = Vec::new();
    let mut unsupported_sources = Vec::new();
    let mut upgrade_insecure_requests = false;
    let mut block_all_mixed_content = false;
    for part in raw.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let mut tokens = part.split_whitespace();
        let Some(name_raw) = tokens.next() else {
            continue;
        };
        let name = name_raw.to_ascii_lowercase();
        if !name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') {
            unsupported_directives.push(format!("{name_raw} (invalid directive name)"));
            continue;
        }
        if directives.iter().any(|(existing, _)| existing == &name) {
            // Duplicate directives: first wins per CSP.
            continue;
        }
        if !KNOWN_DIRECTIVES.contains(&name.as_str()) {
            unsupported_directives.push(name);
            continue;
        }
        let values: Vec<String> = tokens.map(str::to_string).collect();
        match name.as_str() {
            "upgrade-insecure-requests" => {
                if values.is_empty() {
                    upgrade_insecure_requests = true;
                } else {
                    unsupported_directives
                        .push("upgrade-insecure-requests (unexpected value)".into());
                }
            }
            "block-all-mixed-content" => {
                if values.is_empty() {
                    block_all_mixed_content = true;
                } else {
                    unsupported_directives
                        .push("block-all-mixed-content (unexpected value)".into());
                }
            }
            "report-uri"
            | "report-to"
            | "sandbox"
            | "require-trusted-types-for"
            | "trusted-types" => {
                // Recognized syntax but not enforced by VANTA. Keep it out of
                // enforcement; record as unsupported so it is not silent.
                unsupported_directives.push(format!("{name} (not enforced)"));
            }
            "frame-ancestors" => {
                // No frame embedding exists in the single-window shell yet.
                unsupported_directives.push("frame-ancestors (no frames yet)".into());
                directives.push((name, values));
            }
            _ => {
                let mut kept = Vec::new();
                for value in values {
                    if value.starts_with("'sha256-")
                        || value.starts_with("'sha384-")
                        || value.starts_with("'sha512-")
                    {
                        unsupported_sources.push(value);
                    } else if value.starts_with('\'') {
                        let lower = value.to_ascii_lowercase();
                        if matches!(
                            lower.as_str(),
                            "'self'"
                                | "'none'"
                                | "'unsafe-inline'"
                                | "'unsafe-eval'"
                                | "'strict-dynamic'"
                                | "'unsafe-hashes'"
                                | "'wasm-unsafe-eval'"
                                | "'report-sample'"
                        ) || lower.starts_with("'nonce-")
                        {
                            kept.push(value);
                        } else {
                            unsupported_sources.push(value);
                        }
                    } else {
                        kept.push(value);
                    }
                }
                directives.push((name, kept));
            }
        }
    }
    CspPolicy {
        raw: raw.trim().to_string(),
        directives,
        unsupported_directives,
        unsupported_sources,
        upgrade_insecure_requests,
        block_all_mixed_content,
    }
}

impl CspPolicy {
    fn directive(&self, resource: CspResource) -> Option<(&str, &[String])> {
        for name in resource.directive_names() {
            if let Some((_, values)) = self
                .directives
                .iter()
                .find(|(directive, _)| directive == name)
            {
                return Some((name, values));
            }
        }
        None
    }

    fn allows_url(
        &self,
        resource: CspResource,
        url: &Url,
        document_url: &Url,
        nonce: Option<&str>,
    ) -> Result<(), (String, &'static str)> {
        let Some((directive, values)) = self.directive(resource) else {
            return Ok(());
        };
        if values
            .iter()
            .any(|token| token.eq_ignore_ascii_case("'none'"))
        {
            return Err((directive.to_string(), "source list is 'none'"));
        }
        if let Some(nonce) = nonce {
            for token in values {
                if let Some(value) = token.strip_prefix("'nonce-")
                    && let Some(value) = value.strip_suffix('\'')
                    && value == nonce
                {
                    return Ok(());
                }
            }
        }
        for token in values {
            if source_matches_url(token, url, document_url) {
                return Ok(());
            }
        }
        Err((
            directive.to_string(),
            "URL does not match the directive source list",
        ))
    }

    fn allows_inline(
        &self,
        resource: CspResource,
        nonce: Option<&str>,
    ) -> Result<(), (String, &'static str)> {
        let Some((directive, values)) = self.directive(resource) else {
            return Ok(());
        };
        if let Some(nonce) = nonce {
            for token in values {
                if let Some(value) = token.strip_prefix("'nonce-")
                    && let Some(value) = value.strip_suffix('\'')
                    && value == nonce
                {
                    return Ok(());
                }
            }
        }
        let has_nonce_or_hash = values.iter().any(|token| {
            token.to_ascii_lowercase().starts_with("'nonce-")
                || token.to_ascii_lowercase().starts_with("'sha256-")
                || token.to_ascii_lowercase().starts_with("'sha384-")
                || token.to_ascii_lowercase().starts_with("'sha512-")
        });
        if !has_nonce_or_hash
            && values
                .iter()
                .any(|token| token.eq_ignore_ascii_case("'unsafe-inline'"))
        {
            return Ok(());
        }
        Err((
            directive.to_string(),
            "inline content is not allowed by source list",
        ))
    }
}

fn source_matches_url(token: &str, url: &Url, document_url: &Url) -> bool {
    let lower = token.to_ascii_lowercase();
    if token.is_empty() || token == "'none'" {
        return false;
    }
    if lower == "'self'" {
        return url.origin() == document_url.origin();
    }
    if token.starts_with('\'') {
        // Other quoted keywords do not authorize network URLs.
        return false;
    }
    if token == "*" {
        return true;
    }
    // Scheme source such as `https:` (not a host:port pair).
    if let Some(scheme) = token.strip_suffix(':')
        && !scheme.contains('/')
        && !scheme.is_empty()
    {
        return scheme.eq_ignore_ascii_case(url.scheme.as_str());
    }
    let (scheme, rest) = match token.split_once("://") {
        Some((scheme, rest)) => (Some(scheme), rest),
        None => (None, token),
    };
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], Some(&rest[index..])),
        None => (rest, None),
    };
    if authority.is_empty() {
        return false;
    }
    let (host_token, port_token) = if let Some(rest) = authority.strip_prefix('[') {
        match rest.split_once(']') {
            Some((host, after)) => {
                let port = after.strip_prefix(':');
                if after.is_empty() || port.is_some() {
                    (format!("[{host}]"), port)
                } else {
                    return false;
                }
            }
            None => return false,
        }
    } else if let Some((host, port)) = authority.rsplit_once(':') {
        if port.bytes().all(|b| b.is_ascii_digit()) && !port.is_empty() {
            (host.to_string(), Some(port))
        } else {
            (authority.to_string(), None)
        }
    } else {
        (authority.to_string(), None)
    };
    if let Some(scheme) = scheme
        && !scheme.eq_ignore_ascii_case(url.scheme.as_str())
        && !(scheme.eq_ignore_ascii_case("http") && url.scheme.as_str() == "https")
    {
        return false;
    }
    let host_token = host_token.to_ascii_lowercase();
    let host_matches = if let Some(suffix) = host_token.strip_prefix("*.") {
        url.host == suffix
            || (url.host.len() > suffix.len()
                && url.host.ends_with(suffix)
                && url.host.as_bytes()[url.host.len() - suffix.len() - 1] == b'.')
    } else {
        url.host == host_token
    };
    if !host_matches {
        return false;
    }
    if let Some(path) = path {
        let allowed = if path.ends_with('/') {
            url.path.starts_with(path)
        } else {
            url.path == path || url.path.starts_with(&format!("{path}/"))
        };
        if !allowed {
            return false;
        }
    }
    match port_token {
        Some(port) => port.parse::<u16>().ok() == Some(url.port),
        None => {
            if let Some(scheme) = scheme {
                let default = if scheme.eq_ignore_ascii_case("https") {
                    443
                } else {
                    80
                };
                url.port == default
            } else {
                url.port == url.scheme.default_port()
                    || url.port == document_url.scheme.default_port()
            }
        }
    }
}

/// Checks a parsed CSP policy with `policy` (a single policy or a list).
/// Preference is given to [`CspPolicyList`] methods for multiple policies;
/// these helpers are exposed for one-policy callers and tests.
impl CspPolicyList {
    /// True when no enforcing policy is present.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.policies.is_empty()
    }

    /// True when any policy requests `upgrade-insecure-requests`.
    #[must_use]
    pub fn upgrade_insecure_requests(&self) -> bool {
        self.policies
            .iter()
            .any(|policy| policy.upgrade_insecure_requests)
    }

    /// True when any policy requests `block-all-mixed-content`.
    #[must_use]
    pub fn block_all_mixed_content(&self) -> bool {
        self.policies
            .iter()
            .any(|policy| policy.block_all_mixed_content)
    }

    /// Checks a network resource URL against every enforcing policy.
    ///
    /// # Errors
    /// Returns the first policy violation encountered.
    pub fn check_url(
        &self,
        resource: CspResource,
        url: &Url,
        document_url: &Url,
        nonce: Option<&str>,
    ) -> Result<(), CspViolation> {
        for policy in &self.policies {
            if let Err((directive, reason)) = policy.allows_url(resource, url, document_url, nonce)
            {
                return Err(CspViolation {
                    directive,
                    blocked: url.as_string(),
                    document: document_url.as_string(),
                    resource,
                    inline: false,
                    policy: policy.raw.clone(),
                    reason,
                });
            }
        }
        Ok(())
    }

    /// Checks inline script/style content against every enforcing policy.
    ///
    /// # Errors
    /// Returns the first policy violation encountered.
    pub fn check_inline(
        &self,
        resource: CspResource,
        document_url: &Url,
        nonce: Option<&str>,
    ) -> Result<(), CspViolation> {
        for policy in &self.policies {
            if let Err((directive, reason)) = policy.allows_inline(resource, nonce) {
                return Err(CspViolation {
                    directive,
                    blocked: "inline".to_string(),
                    document: document_url.as_string(),
                    resource,
                    inline: true,
                    policy: policy.raw.clone(),
                    reason,
                });
            }
        }
        Ok(())
    }
}
