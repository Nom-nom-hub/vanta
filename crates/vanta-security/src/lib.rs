//! VANTA Phase 9 security policy layer.
//!
//! Provides first-party, safe-Rust policy checks shared by the loader and
//! browser: same-origin and CORS decisions, Content Security Policy parsing and
//! matching, mixed-content blocking, and secure-context helpers. This crate
//! owns policy only; network transport, cookies, storage, and rendering stay in
//! their owning crates. No third-party dependencies and no `unsafe`.
#![forbid(unsafe_code)]

pub mod cors;
pub mod csp;
pub mod mixed;

pub use cors::{
    CorsCredentials, CorsMode, CorsViolation, check_cors_preflight, check_cors_response,
    is_cors_safelisted_request, same_origin,
};
pub use csp::{CspPolicy, CspPolicyList, CspResource, CspViolation, parse_csp_header};
pub use mixed::{
    MixedContentKind, MixedContentViolation, check_mixed_content, require_secure_context,
    secure_context,
};

pub use vanta_network::{
    Site, is_loopback_host, is_potentially_trustworthy, is_public_suffix, is_same_site,
    public_suffix, registrable_domain, site_for_url,
};
