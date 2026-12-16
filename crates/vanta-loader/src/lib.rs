//! Page resource loader for VANTA (Phase 7).
//!
//! Fetches a document over `vanta-network`, parses it with `vanta-html`,
//! loads linked stylesheets in document order and hands them to `vanta-style`,
//! then runs inline and external scripts in document order through
//! `vanta-js`. All failures are recorded as typed page errors or returned.
#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use vanta_dom::{Document, NodeId};
use vanta_js::{ConsoleEntry, JsError, Runtime, WebStorageHost};
use vanta_network::{Client, CookieContext, Request, RequestTiming, Url};
use vanta_security::{
    CorsCredentials, CorsMode, CorsViolation, CspPolicyList, CspViolation, MixedContentViolation,
};
use vanta_style::Stylesheet;

mod network_host;
mod prefetch;
pub use prefetch::{
    CssImportLink, FetchOutcome, FetchedDocument, FetchedResource, LoadedAsset, LoadedFont,
    PlannedFont, PlannedScript, PreparedDocument, ResourcePlan, SubresourceKind, assemble_page,
    assemble_page_with_storage, plan_css_dependencies, plan_resources, prepare_document,
};

/// Origin-scoped JavaScript Web Storage host installed while assembling a page.
pub struct WebStorageSetup {
    /// Serialized document origin (`scheme://host[:port]`) that namespaces all
    /// keys written by this page.
    pub origin: String,
    /// Shared host implementation owned by the browser session.
    pub host: Rc<RefCell<dyn WebStorageHost>>,
}

/// Options controlling page loading.
#[derive(Debug, Clone, Copy)]
pub struct PageLoadOptions {
    /// Execute inline and external scripts.
    pub execute_scripts: bool,
    /// Fetch and parse linked stylesheets.
    pub load_stylesheets: bool,
    /// Maximum number of subresource fetches (stylesheets and scripts).
    pub max_subresources: usize,
}

impl Default for PageLoadOptions {
    fn default() -> Self {
        Self {
            execute_scripts: true,
            load_stylesheets: true,
            max_subresources: 128,
        }
    }
}

/// One fetched and parsed stylesheet.
#[derive(Debug)]
pub struct LoadedStylesheet {
    /// Final URL after redirects.
    pub url: Url,
    /// UTF-8 source bytes after content decoding.
    pub source_bytes: usize,
    /// Parsed stylesheet with diagnostics.
    pub stylesheet: Stylesheet,
}

/// Record of one script element.
#[derive(Debug)]
pub struct LoadedScript {
    /// External script final URL, or `None` for inline scripts.
    pub url: Option<Url>,
    /// True for inline scripts.
    pub inline: bool,
    /// Source size in UTF-8 bytes (0 when skipped before fetch).
    pub source_bytes: usize,
    /// True when the script ran without a top-level error.
    pub executed: bool,
    /// Reason the script did not run.
    pub skip_reason: Option<String>,
}

/// Typed failure collected while loading a page.
#[derive(Debug)]
pub enum PageError {
    /// A subresource fetch exceeded the configured fetch count.
    SubresourceLimit {
        /// URL that was not fetched.
        url: String,
    },
    /// A subresource URL reference could not be resolved.
    Url {
        /// Original reference text.
        reference: String,
        /// Typed URL error.
        error: vanta_network::NetworkError,
    },
    /// Subresource network or decoding error.
    Network {
        /// Requested URL.
        url: Url,
        /// Typed network error.
        error: vanta_network::NetworkError,
    },
    /// Subresource returned a non-success HTTP status.
    HttpStatus {
        /// Final URL.
        url: Url,
        /// HTTP status code.
        status: u16,
    },
    /// DOM read error while inspecting a script or link element.
    Dom {
        /// Node whose attribute/text could not be read.
        node: NodeId,
        /// Error description.
        message: String,
    },
    /// Script top-level syntax or runtime error.
    Script {
        /// Script origin used in stack traces.
        origin: String,
        /// True for inline scripts.
        inline: bool,
        /// JavaScript error with frames.
        error: JsError,
    },
    /// Event-loop driver error after scripts completed.
    EventLoop {
        /// JavaScript error.
        error: JsError,
    },
    /// A secure document attempted to load an insecure subresource.
    MixedContent {
        /// Typed mixed-content violation.
        violation: MixedContentViolation,
    },
    /// Content Security Policy blocked an inline or external resource.
    Csp {
        /// Typed CSP violation.
        violation: CspViolation,
    },
    /// A cross-origin CORS response or `crossorigin` load was denied.
    Cors {
        /// Typed CORS violation.
        violation: CorsViolation,
    },
    /// An image or font asset could not be decoded or has no supported source.
    Asset {
        /// Asset URL or family description.
        url: String,
        /// Error description.
        message: String,
    },
    /// Internal loader mismatch.
    Internal {
        /// Error description.
        message: String,
    },
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SubresourceLimit { url } => {
                write!(f, "subresource limit exceeded before fetching {url}")
            }
            Self::Url { reference, error } => {
                write!(f, "cannot resolve resource URL '{reference}': {error}")
            }
            Self::Network { url, error } => write!(f, "resource {url}: {error}"),
            Self::HttpStatus { url, status } => {
                write!(f, "resource {url} returned HTTP status {status}")
            }
            Self::Dom { node, message } => write!(f, "DOM error on {}: {message}", node.raw()),
            Self::Script {
                origin,
                inline,
                error,
            } => {
                let kind = if *inline { "inline script" } else { "script" };
                write!(f, "{kind} at {origin}: {error}")
            }
            Self::EventLoop { error } => write!(f, "event loop error: {error}"),
            Self::MixedContent { violation } => write!(f, "{violation}"),
            Self::Csp { violation } => write!(f, "{violation}"),
            Self::Cors { violation } => write!(f, "{violation}"),
            Self::Asset { url, message } => write!(f, "asset {url}: {message}"),
            Self::Internal { message } => write!(f, "internal loader error: {message}"),
        }
    }
}

/// Result of loading a page and its resources.
pub struct LoadedPage {
    /// Parsed DOM after script execution.
    pub document: Document,
    /// JavaScript runtime used for page scripts (console and uncaught errors).
    pub runtime: Runtime,
    /// Final document URL after redirects.
    pub final_url: Url,
    /// Document HTTP status.
    pub status: u16,
    /// Document body size after content decoding.
    pub body_bytes: usize,
    /// Document request timing.
    pub timing: RequestTiming,
    /// Fetched stylesheets in document order.
    pub stylesheets: Vec<LoadedStylesheet>,
    /// Script records in document order.
    pub scripts: Vec<LoadedScript>,
    /// Decoded image bytes fetched for `<img>` and CSS backgrounds.
    pub images: Vec<LoadedAsset>,
    /// Font bytes fetched for `@font-face` rules.
    pub fonts: Vec<LoadedFont>,
    /// Font bytes fetched by `<link rel="preload" as="font">`.
    pub preloaded_fonts: Vec<LoadedAsset>,
    /// All subresource and script errors collected during loading.
    pub errors: Vec<PageError>,
    /// HTML parser diagnostics.
    pub html_errors: Vec<vanta_html::ParseError>,
    /// HTML diagnostics dropped after the parser cap.
    pub dropped_html_errors: u64,
    /// Enforcing Content Security Policy parsed from headers and meta tags.
    pub csp: CspPolicyList,
    /// True when the final document URL is a secure context.
    pub secure_context: bool,
}

impl std::fmt::Debug for LoadedPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedPage")
            .field("final_url", &self.final_url.as_string())
            .field("status", &self.status)
            .field("body_bytes", &self.body_bytes)
            .field("stylesheets", &self.stylesheets.len())
            .field("scripts", &self.scripts.len())
            .field("images", &self.images.len())
            .field("fonts", &self.fonts.len())
            .field("errors", &self.errors.len())
            .finish_non_exhaustive()
    }
}

impl LoadedPage {
    /// Captured console output entries.
    #[must_use]
    pub fn console_entries(&self) -> &[ConsoleEntry] {
        self.runtime.console_entries()
    }

    /// Captured console output as joined lines.
    #[must_use]
    pub fn console_text(&self) -> String {
        self.runtime.console_output()
    }

    /// Uncaught script/microtask/timer errors recorded by the runtime.
    #[must_use]
    pub fn uncaught_errors(&self) -> &[JsError] {
        self.runtime.uncaught_errors()
    }

    /// Runs pending timers and microtasks, returning errors through the
    /// runtime's uncaught list and result.
    ///
    /// # Errors
    /// Returns a `JsError` when the event loop cap is exceeded.
    pub fn run_event_loop(&mut self) -> Result<(), JsError> {
        self.runtime.run_event_loop(&mut self.document)
    }

    /// Provides mutable access to the page runtime and document together.
    pub fn runtime_mut(&mut self) -> &mut Runtime {
        &mut self.runtime
    }
}

/// Loader that owns a networking client.
pub struct PageLoader {
    client: Client,
    options: PageLoadOptions,
}

impl PageLoader {
    /// Creates a loader with system trust roots and default options.
    ///
    /// # Errors
    /// Returns a trust-store or TLS configuration error.
    pub fn new() -> Result<Self, vanta_network::NetworkError> {
        Ok(Self {
            client: Client::new()?,
            options: PageLoadOptions::default(),
        })
    }

    /// Creates a loader with explicit options.
    pub fn with_client(client: Client, options: PageLoadOptions) -> Self {
        Self { client, options }
    }

    /// Shared networking client.
    #[must_use]
    pub const fn client(&self) -> &Client {
        &self.client
    }

    /// Mutable networking client.
    pub fn client_mut(&mut self) -> &mut Client {
        &mut self.client
    }

    /// Loads a page from a URL string.
    ///
    /// # Errors
    /// Returns a typed network/text error when the document itself cannot be
    /// fetched or decoded. Subresource and script failures are recorded in
    /// `LoadedPage::errors` or the runtime's uncaught error list.
    pub fn load(&mut self, url: &str) -> Result<LoadedPage, vanta_network::NetworkError> {
        let parsed = Url::parse(url)?;
        self.load_url(parsed)
    }

    /// Fetches and text-decodes a document. All returned data is `Send`.
    ///
    /// # Errors
    /// Returns a typed network/text error when the document itself cannot be
    /// fetched or decoded.
    pub fn fetch_document(
        &mut self,
        url: Url,
    ) -> Result<FetchedDocument, vanta_network::NetworkError> {
        self.fetch_document_with_context(url, CookieContext::default())
    }

    /// Fetches and text-decodes a document with an explicit SameSite cookie
    /// navigation context (for example a link click initiated by the current
    /// page). All returned data is `Send`.
    ///
    /// # Errors
    /// Returns a typed network/text error when the document cannot be fetched
    /// or decoded.
    pub fn fetch_document_with_context(
        &mut self,
        url: Url,
        context: CookieContext,
    ) -> Result<FetchedDocument, vanta_network::NetworkError> {
        let request = Request::get(&url.as_string())?.cookie_context(context);
        let response = self.client.request(request)?;
        let final_url = response.final_url.clone();
        let status = response.status;
        let timing = response.timing.clone();
        let body_bytes = response.body.len();
        let html = response.text()?;
        Ok(FetchedDocument {
            final_url,
            status,
            body_bytes,
            timing,
            html,
            headers: response.headers.clone(),
        })
    }

    /// Fetches planned subresources in order and returns plain outcomes.
    #[must_use]
    pub fn fetch_resources(&mut self, plan: &ResourcePlan) -> Vec<FetchOutcome> {
        let mut outcomes = Vec::with_capacity(plan.fetches.len());
        let cookie_context = plan
            .document_url
            .as_ref()
            .map(CookieContext::subresource)
            .unwrap_or_default();
        let document_origin = plan
            .document_url
            .as_ref()
            .map(|url| vanta_security::cors::format_origin(&url.origin()));
        for fetch in &plan.fetches {
            let url = &fetch.url;
            let mut request = match Request::get(&url.as_string()) {
                Ok(request) => request,
                Err(error) => {
                    outcomes.push(FetchOutcome::Network {
                        url: url.clone(),
                        error,
                    });
                    continue;
                }
            };
            request = request.cookie_context(cookie_context.clone());
            let cross_origin = plan
                .document_url
                .as_ref()
                .is_some_and(|document| document.origin() != fetch.url.origin());
            if cross_origin
                && fetch.cors_mode == CorsMode::Cors
                && fetch.cors_credentials == CorsCredentials::Omit
            {
                request = request.omit_cookies();
            }
            if fetch.cors_mode != CorsMode::NoCors
                && let Some(origin) = &document_origin
            {
                match request.header("Origin", origin.clone()) {
                    Ok(next) => request = next,
                    Err(error) => {
                        outcomes.push(FetchOutcome::Network {
                            url: url.clone(),
                            error,
                        });
                        continue;
                    }
                }
            }
            let binary = matches!(fetch.kind, SubresourceKind::Image | SubresourceKind::Font);
            let outcome = match self.client.request(request) {
                Ok(response) => {
                    if (200..300).contains(&response.status) {
                        if binary {
                            let source_bytes = response.body.len();
                            FetchOutcome::Ok(FetchedResource {
                                final_url: response.final_url,
                                status: response.status,
                                text: String::new(),
                                source_bytes,
                                bytes: response.body,
                                headers: response.headers.clone(),
                            })
                        } else {
                            match response.text() {
                                Ok(text) => {
                                    let source_bytes = text.len();
                                    let bytes = text.as_bytes().to_vec();
                                    FetchOutcome::Ok(FetchedResource {
                                        final_url: response.final_url,
                                        status: response.status,
                                        text,
                                        source_bytes,
                                        bytes,
                                        headers: response.headers.clone(),
                                    })
                                }
                                Err(error) => FetchOutcome::Decode {
                                    url: response.final_url,
                                    error,
                                },
                            }
                        }
                    } else {
                        FetchOutcome::HttpStatus {
                            url: response.final_url,
                            status: response.status,
                        }
                    }
                }
                Err(error) => FetchOutcome::Network {
                    url: url.clone(),
                    error,
                },
            };
            outcomes.push(outcome);
        }
        outcomes
    }

    /// Loads a page from a parsed URL.
    ///
    /// # Errors
    /// Returns a typed network/text error when the document itself cannot be
    /// fetched or decoded. Subresource and script failures are recorded in
    /// `LoadedPage::errors` or the runtime's uncaught error list.
    pub fn load_url(&mut self, url: Url) -> Result<LoadedPage, vanta_network::NetworkError> {
        let fetched = self.fetch_document(url)?;
        let mut prepared = prepare_document(fetched, &self.options);
        let mut outcomes: Vec<FetchOutcome> = Vec::new();
        loop {
            if prepared.plan.fetches.len() > outcomes.len() {
                let subplan = ResourcePlan {
                    fetches: prepared.plan.fetches[outcomes.len()..].to_vec(),
                    document_url: prepared.plan.document_url.clone(),
                    ..ResourcePlan::default()
                };
                outcomes.extend(self.fetch_resources(&subplan));
            }
            plan_css_dependencies(&mut prepared, &outcomes, &self.options);
            if prepared.plan.fetches.len() <= outcomes.len() {
                break;
            }
        }
        Ok(assemble_page(
            prepared,
            outcomes,
            self.options.execute_scripts,
        ))
    }
}

fn is_javascript_mime(value: &str) -> bool {
    let essence = value
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    essence == "text/javascript"
        || essence == "application/javascript"
        || essence == "application/ecmascript"
        || essence == "text/ecmascript"
}
