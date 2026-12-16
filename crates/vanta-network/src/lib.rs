//! VANTA first-party networking crate (Phase 7, hardened in Phase 9).
//!
//! Owns URL parsing, HTTP/1.1 framing, redirects, cookies with public-suffix
//! and SameSite request rules, an in-memory HTTP cache, gzip/deflate
//! decoding, bounded timeouts and sizes, and a TLS client using rustls with
//! certificate and hostname verification always enabled. It does not parse
//! HTML/CSS or execute JavaScript; see `vanta-loader` for engine resource
//! loading.
#![forbid(unsafe_code)]

pub mod cache;
pub mod client;
pub mod compress;
pub mod cookie;
pub mod error;
pub mod http;
pub mod site;
pub mod tls;
pub mod url;

pub use cache::{CacheEntry, CacheStatus, HttpCache};
pub use client::{Client, ClientOptions, Request, RequestTiming, Response};
pub use compress::{crc32, gunzip, inflate_raw, zlib_decompress};
pub use cookie::{Cookie, CookieContext, CookieJar, SameSite};
pub use error::{ErrorClass, NetworkError};
pub use http::{Header, Headers, HttpLimits, Method};
pub use site::{
    Site, is_ip_address, is_loopback_host, is_potentially_trustworthy, is_public_suffix,
    is_same_site, public_suffix, registrable_domain, site_for_url,
};
pub use tls::{TlsConfig, build_client_config, system_trust_store};
pub use url::{Origin, Scheme, Url};
