//! Typed network errors with stable cause classes.

use std::fmt;

/// Stable failure class for diagnostics and tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorClass {
    /// Malformed or unsupported URL.
    InvalidUrl,
    /// URL scheme is not allowed.
    UnsupportedScheme,
    /// Invalid header name or value.
    InvalidHeader,
    /// DNS resolution failed.
    Dns,
    /// TCP connection establishment failed.
    Connect,
    /// A network operation exceeded its deadline.
    Timeout,
    /// TLS handshake or certificate verification failed.
    Tls,
    /// Malformed or unsupported HTTP framing.
    Protocol,
    /// Response header size or count limit exceeded.
    HeaderLimit,
    /// Response body size limit exceeded.
    BodyLimit,
    /// Compressed body could not be decoded or its size cap was exceeded.
    Decompression,
    /// Content-Encoding is not supported.
    UnsupportedEncoding,
    /// Redirect chain failed or exceeded limits.
    Redirect,
    /// Redirect loop detected.
    RedirectLoop,
    /// Content-Type charset is not supported.
    UnsupportedCharset,
    /// Text body is not valid in its declared encoding.
    InvalidText,
    /// Socket or stream I/O error.
    Io,
    /// System trust store could not be loaded.
    TrustStore,
}

impl ErrorClass {
    /// Stable snake_case identifier.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidUrl => "invalid_url",
            Self::UnsupportedScheme => "unsupported_scheme",
            Self::InvalidHeader => "invalid_header",
            Self::Dns => "dns",
            Self::Connect => "connect",
            Self::Timeout => "timeout",
            Self::Tls => "tls",
            Self::Protocol => "protocol",
            Self::HeaderLimit => "header_limit",
            Self::BodyLimit => "body_limit",
            Self::Decompression => "decompression",
            Self::UnsupportedEncoding => "unsupported_encoding",
            Self::Redirect => "redirect",
            Self::RedirectLoop => "redirect_loop",
            Self::UnsupportedCharset => "unsupported_charset",
            Self::InvalidText => "invalid_text",
            Self::Io => "io",
            Self::TrustStore => "trust_store",
        }
    }
}

/// Typed network error. Messages never contain cookie or authorization values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkError {
    /// URL could not be parsed.
    InvalidUrl {
        /// Offending input, truncated for safety.
        input: String,
        /// Reason.
        reason: String,
    },
    /// Scheme is outside `http` and `https`.
    UnsupportedScheme {
        /// Rejected scheme.
        scheme: String,
    },
    /// A header name or value is invalid.
    InvalidHeader {
        /// Header name when known.
        name: String,
        /// Reason.
        reason: String,
    },
    /// DNS lookup failed.
    Dns {
        /// Host name.
        host: String,
        /// Resolver message.
        message: String,
    },
    /// TCP connect failed.
    Connect {
        /// Host and port.
        target: String,
        /// OS or connect message.
        message: String,
    },
    /// Deadline exceeded.
    Timeout {
        /// Operation stage.
        stage: &'static str,
        /// Configured timeout in milliseconds.
        timeout_ms: u64,
    },
    /// TLS verification or handshake failed.
    Tls {
        /// Host name.
        host: String,
        /// Library message (contains no secret material).
        message: String,
    },
    /// HTTP framing is malformed or unsupported.
    Protocol {
        /// Reason.
        message: String,
    },
    /// Response header bytes or count exceeded the configured limit.
    HeaderLimit {
        /// Configured limit.
        limit: usize,
        /// What exceeded the limit.
        what: &'static str,
    },
    /// Response body exceeded the configured limit.
    BodyLimit {
        /// Configured limit in bytes.
        limit: usize,
        /// Stage that exceeded it.
        stage: &'static str,
    },
    /// Content decoding failed.
    Decompression {
        /// Reason.
        message: String,
    },
    /// Content-Encoding value is not supported.
    UnsupportedEncoding {
        /// Header value token.
        encoding: String,
    },
    /// Redirect handling failed.
    Redirect {
        /// Reason.
        message: String,
    },
    /// Redirect target was already visited in this request.
    RedirectLoop {
        /// Repeated URL.
        url: String,
    },
    /// Charset is not supported by the text decoder.
    UnsupportedCharset {
        /// Charset name.
        charset: String,
    },
    /// Bytes are not valid text in the declared encoding.
    InvalidText {
        /// Reason.
        message: String,
    },
    /// Underlying I/O failure.
    Io {
        /// Operation stage.
        stage: &'static str,
        /// OS message.
        message: String,
    },
    /// Operating-system trust store could not be used.
    TrustStore {
        /// Reason.
        message: String,
    },
}

impl NetworkError {
    /// Returns the stable class for this error.
    #[must_use]
    pub const fn class(&self) -> ErrorClass {
        match self {
            Self::InvalidUrl { .. } => ErrorClass::InvalidUrl,
            Self::UnsupportedScheme { .. } => ErrorClass::UnsupportedScheme,
            Self::InvalidHeader { .. } => ErrorClass::InvalidHeader,
            Self::Dns { .. } => ErrorClass::Dns,
            Self::Connect { .. } => ErrorClass::Connect,
            Self::Timeout { .. } => ErrorClass::Timeout,
            Self::Tls { .. } => ErrorClass::Tls,
            Self::Protocol { .. } => ErrorClass::Protocol,
            Self::HeaderLimit { .. } => ErrorClass::HeaderLimit,
            Self::BodyLimit { .. } => ErrorClass::BodyLimit,
            Self::Decompression { .. } => ErrorClass::Decompression,
            Self::UnsupportedEncoding { .. } => ErrorClass::UnsupportedEncoding,
            Self::Redirect { .. } => ErrorClass::Redirect,
            Self::RedirectLoop { .. } => ErrorClass::RedirectLoop,
            Self::UnsupportedCharset { .. } => ErrorClass::UnsupportedCharset,
            Self::InvalidText { .. } => ErrorClass::InvalidText,
            Self::Io { .. } => ErrorClass::Io,
            Self::TrustStore { .. } => ErrorClass::TrustStore,
        }
    }

    pub(crate) fn invalid_url(input: &str, reason: impl Into<String>) -> Self {
        let preview: String = input.chars().take(120).collect();
        Self::InvalidUrl {
            input: preview,
            reason: reason.into(),
        }
    }
}

impl fmt::Display for NetworkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl { input, reason } => {
                write!(f, "invalid URL '{input}': {reason}")
            }
            Self::UnsupportedScheme { scheme } => {
                write!(f, "unsupported URL scheme '{scheme}'")
            }
            Self::InvalidHeader { name, reason } => {
                write!(f, "invalid header '{name}': {reason}")
            }
            Self::Dns { host, message } => write!(f, "DNS lookup failed for '{host}': {message}"),
            Self::Connect { target, message } => {
                write!(f, "connection to '{target}' failed: {message}")
            }
            Self::Timeout { stage, timeout_ms } => {
                write!(f, "network timeout during {stage} ({timeout_ms} ms)")
            }
            Self::Tls { host, message } => {
                write!(f, "TLS failure for '{host}': {message}")
            }
            Self::Protocol { message } => write!(f, "HTTP protocol error: {message}"),
            Self::HeaderLimit { limit, what } => {
                write!(f, "response {what} limit exceeded ({limit} bytes/items)")
            }
            Self::BodyLimit { limit, stage } => {
                write!(f, "response body limit exceeded ({limit} bytes, {stage})")
            }
            Self::Decompression { message } => write!(f, "content decoding failed: {message}"),
            Self::UnsupportedEncoding { encoding } => {
                write!(f, "unsupported Content-Encoding '{encoding}'")
            }
            Self::Redirect { message } => write!(f, "redirect error: {message}"),
            Self::RedirectLoop { url } => write!(f, "redirect loop at '{url}'"),
            Self::UnsupportedCharset { charset } => {
                write!(f, "unsupported charset '{charset}'")
            }
            Self::InvalidText { message } => write!(f, "invalid text body: {message}"),
            Self::Io { stage, message } => write!(f, "I/O error during {stage}: {message}"),
            Self::TrustStore { message } => write!(f, "trust store error: {message}"),
        }
    }
}

impl std::error::Error for NetworkError {}
