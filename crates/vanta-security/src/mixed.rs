//! Mixed-content blocking and secure-context rules.

use std::fmt;

use vanta_network::{Scheme, Url, is_potentially_trustworthy};

/// Mixed-content classification for a subresource request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixedContentKind {
    /// Scripts, stylesheets, frames, fetches/XHR, and other blockable active
    /// resources.
    Active,
    /// Images, fonts, media, and other optionally blockable resources.
    Passive,
}

/// Reason a request was blocked as mixed content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MixedContentViolation {
    /// Document URL that is a secure context.
    pub document: String,
    /// Insecure resource URL that was blocked.
    pub resource: String,
    /// Resource class that was blocked.
    pub kind: MixedContentKind,
}

impl fmt::Display for MixedContentViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let class = match self.kind {
            MixedContentKind::Active => "active",
            MixedContentKind::Passive => "passive",
        };
        write!(
            f,
            "blocked {class} mixed content {} on secure page {}",
            self.resource, self.document
        )
    }
}

/// True when the URL is a secure context (HTTPS or loopback HTTP).
#[must_use]
pub fn secure_context(url: &Url) -> bool {
    is_potentially_trustworthy(url)
}

/// Returns a typed error when a capability requires a secure context and the
/// current document is not one.
///
/// # Errors
/// Returns the capability name and document URL when `url` is not a secure
/// context.
pub fn require_secure_context(url: &Url, capability: &str) -> Result<(), String> {
    if secure_context(url) {
        Ok(())
    } else {
        Err(format!(
            "secure context required for {capability} (page {})",
            url.as_string()
        ))
    }
}

/// Blocks insecure HTTP subresources requested from a secure (HTTPS) document.
///
/// Loopback HTTP origins are potentially trustworthy and are not classified as
/// mixed content. HTTPS -> HTTPS and HTTP -> HTTP are allowed.
///
/// # Errors
/// Returns a typed `MixedContentViolation` for blocked downgrades.
pub fn check_mixed_content(
    document_url: &Url,
    resource_url: &Url,
    kind: MixedContentKind,
) -> Result<(), MixedContentViolation> {
    if document_url.scheme == Scheme::Https
        && resource_url.scheme == Scheme::Http
        && !is_potentially_trustworthy(resource_url)
    {
        return Err(MixedContentViolation {
            document: document_url.as_string(),
            resource: resource_url.as_string(),
            kind,
        });
    }
    Ok(())
}
