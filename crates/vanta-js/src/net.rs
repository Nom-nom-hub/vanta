//! Host network hook for script-driven requests (`fetch`, `XMLHttpRequest`).
//!
//! The JavaScript engine never opens sockets itself. It forwards requests to a
//! host implementation installed by the loader/browser, which applies the
//! existing cache, CORS, CSP, and mixed-content rules.

use std::cell::RefCell;
use std::rc::Rc;

/// One script-initiated HTTP request.
#[derive(Debug, Clone)]
pub struct FetchRequest {
    /// HTTP method (uppercased, e.g. `GET`, `POST`).
    pub method: String,
    /// Request URL as written by the script (may be relative).
    pub url: String,
    /// Caller-supplied request headers.
    pub headers: Vec<(String, String)>,
    /// Optional request body bytes.
    pub body: Option<Vec<u8>>,
    /// True when the request should include credentials/cookies.
    pub credentials: bool,
}

/// One script-initiated HTTP response.
#[derive(Debug, Clone)]
pub struct FetchResponse {
    /// Final URL after redirects.
    pub url: String,
    /// HTTP status code.
    pub status: u16,
    /// HTTP status text.
    pub status_text: String,
    /// Response headers.
    pub headers: Vec<(String, String)>,
    /// Response body bytes.
    pub body: Vec<u8>,
}

/// Host implementation used by `fetch` and `XMLHttpRequest`.
pub trait NetworkHost {
    /// Performs one request through the host's loader/security stack.
    ///
    /// # Errors
    /// Returns a human-readable error when the URL is invalid, blocked by
    /// CORS/CSP/mixed-content rules, or the network request fails.
    fn fetch(&mut self, request: FetchRequest) -> Result<FetchResponse, String>;
}

/// Shared host handle stored in the runtime.
pub type NetworkHostRef = Rc<RefCell<dyn NetworkHost>>;
