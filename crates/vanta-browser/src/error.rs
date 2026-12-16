//! Typed browser errors and user-visible load failures.

use std::fmt;

use vanta_network::{ErrorClass, NetworkError};

/// Failure shown on a trusted browser error page.
#[derive(Debug, Clone)]
pub enum LoadError {
    /// The document fetch or decoding failed.
    Network {
        /// Requested URL.
        url: String,
        /// Typed network error.
        error: NetworkError,
    },
    /// The document returned a non-success HTTP status.
    HttpStatus {
        /// Final URL after redirects.
        url: String,
        /// HTTP status code.
        status: u16,
    },
    /// Address text was not a usable URL.
    InvalidUrl {
        /// Address text the user entered.
        input: String,
        /// Reason parsing failed.
        message: String,
    },
    /// Internal browser/shell failure.
    Internal {
        /// Description.
        message: String,
    },
}

impl LoadError {
    /// Short trusted heading for the error page and tab title.
    #[must_use]
    pub fn heading(&self) -> &'static str {
        match self {
            Self::Network { error, .. } => match error.class() {
                ErrorClass::Tls | ErrorClass::TrustStore => "Secure connection failed",
                ErrorClass::Connect | ErrorClass::Dns | ErrorClass::Timeout => {
                    "This site cannot be reached"
                }
                _ => "This page could not be loaded",
            },
            Self::HttpStatus { .. } => "The server returned an error",
            Self::InvalidUrl { .. } => "This address is not valid",
            Self::Internal { .. } => "The browser could not start this load",
        }
    }

    /// URL or input associated with the failure, when any.
    #[must_use]
    pub fn url(&self) -> Option<&str> {
        match self {
            Self::Network { url, .. } | Self::HttpStatus { url, .. } => Some(url),
            Self::InvalidUrl { input, .. } => Some(input),
            Self::Internal { .. } => None,
        }
    }

    /// Short uppercase category shown above the error heading.
    #[must_use]
    pub const fn category(&self) -> &'static str {
        match self {
            Self::Network { error, .. } => match error.class() {
                ErrorClass::Tls | ErrorClass::TrustStore => "CONNECTION SECURITY",
                ErrorClass::Connect | ErrorClass::Dns | ErrorClass::Timeout => "CONNECTION ERROR",
                _ => "NETWORK ERROR",
            },
            Self::HttpStatus { .. } => "SERVER ERROR",
            Self::InvalidUrl { .. } => "ADDRESS ERROR",
            Self::Internal { .. } => "BROWSER ERROR",
        }
    }

    /// One-sentence next step shown under "What to do".
    #[must_use]
    pub const fn guidance(&self) -> &'static str {
        match self {
            Self::Network { error, .. } => match error.class() {
                ErrorClass::Tls | ErrorClass::TrustStore => {
                    "Check the address and your system certificates or clock, then try again."
                }
                ErrorClass::Connect | ErrorClass::Dns | ErrorClass::Timeout => {
                    "Check the address and your internet connection, then try again."
                }
                _ => "Check the address, then try again.",
            },
            Self::HttpStatus { .. } => {
                "The server refused the request. Try again later or check the address."
            }
            Self::InvalidUrl { .. } => "Check the spelling of the address and try again.",
            Self::Internal { .. } => "Try again. If it keeps failing, restart VANTA.",
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network { error, .. } => write!(f, "{error}"),
            Self::HttpStatus { url, status } => {
                write!(f, "{url} returned HTTP status {status}")
            }
            Self::InvalidUrl { input, message } => {
                write!(f, "'{input}' is not a valid address: {message}")
            }
            Self::Internal { message } => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for LoadError {}

/// Rendering or browser session error.
#[derive(Debug, Clone)]
pub enum BrowserError {
    /// Headless canvas allocation or painting failed.
    Canvas(String),
    /// Requested viewport dimensions are invalid.
    InvalidViewport,
    /// Requested render scale is invalid.
    InvalidScale,
}

impl fmt::Display for BrowserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Canvas(message) => write!(f, "canvas error: {message}"),
            Self::InvalidViewport => write!(f, "viewport dimensions must be non-zero"),
            Self::InvalidScale => write!(f, "render scale must be finite and positive"),
        }
    }
}

impl std::error::Error for BrowserError {}
