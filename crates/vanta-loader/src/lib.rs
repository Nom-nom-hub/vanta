//! Page resource loader for VANTA (Phase 7).
//!
//! Fetches a document over `vanta-network`, parses it with `vanta-html`,
//! loads linked stylesheets in document order and hands them to `vanta-style`,
//! then runs inline and external scripts in document order through
//! `vanta-js`. All failures are recorded as typed page errors or returned.
#![forbid(unsafe_code)]

use std::fmt;

use vanta_dom::{Document, NodeId};
use vanta_html::parse_document;
use vanta_js::{ConsoleEntry, JsError, Runtime};
use vanta_network::{Client, RequestTiming, Url};
use vanta_style::{Origin, Stylesheet, parse_stylesheet};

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
    /// All subresource and script errors collected during loading.
    pub errors: Vec<PageError>,
    /// HTML parser diagnostics.
    pub html_errors: Vec<vanta_html::ParseError>,
    /// HTML diagnostics dropped after the parser cap.
    pub dropped_html_errors: u64,
}

impl std::fmt::Debug for LoadedPage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedPage")
            .field("final_url", &self.final_url.as_string())
            .field("status", &self.status)
            .field("body_bytes", &self.body_bytes)
            .field("stylesheets", &self.stylesheets.len())
            .field("scripts", &self.scripts.len())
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

    /// Loads a page from a parsed URL.
    ///
    /// # Errors
    /// Returns a typed network/text error when the document itself cannot be
    /// fetched or decoded.
    pub fn load_url(&mut self, url: Url) -> Result<LoadedPage, vanta_network::NetworkError> {
        let response = self.client.get(&url.as_string())?;
        let final_url = response.final_url.clone();
        let status = response.status;
        let timing = response.timing.clone();
        let body_bytes = response.body.len();
        let html = response.text()?;
        let parsed = parse_document(&html);
        let mut document = parsed.document;
        document.set_url(final_url.as_string());
        let html_errors = parsed.errors;
        let dropped_html_errors = parsed.dropped_errors;
        let mut runtime = Runtime::new();
        let mut stylesheets = Vec::new();
        let mut scripts = Vec::new();
        let mut errors = Vec::new();
        let mut subresource_fetches = 0usize;

        let link_refs = collect_link_stylesheets(&document, &mut errors);
        let script_refs = collect_scripts(&document, &mut errors);

        if self.options.load_stylesheets {
            for link in link_refs {
                let target = match final_url.join(&link.href) {
                    Ok(url) => url,
                    Err(error) => {
                        errors.push(PageError::Url {
                            reference: link.href,
                            error,
                        });
                        continue;
                    }
                };
                if subresource_fetches >= self.options.max_subresources {
                    errors.push(PageError::SubresourceLimit {
                        url: target.as_string(),
                    });
                    continue;
                }
                subresource_fetches += 1;
                match self.client.get(&target.as_string()) {
                    Ok(response) => {
                        if !(200..300).contains(&response.status) {
                            errors.push(PageError::HttpStatus {
                                url: response.final_url,
                                status: response.status,
                            });
                            continue;
                        }
                        let stylesheet_url = response.final_url.clone();
                        match response.text() {
                            Ok(css) => {
                                let source_bytes = css.len();
                                let stylesheet = parse_stylesheet(&css, Origin::Author);
                                stylesheets.push(LoadedStylesheet {
                                    url: stylesheet_url,
                                    source_bytes,
                                    stylesheet,
                                });
                            }
                            Err(error) => errors.push(PageError::Network {
                                url: stylesheet_url,
                                error,
                            }),
                        }
                    }
                    Err(error) => errors.push(PageError::Network { url: target, error }),
                }
            }
        }

        for script_ref in script_refs {
            if !self.options.execute_scripts {
                scripts.push(LoadedScript {
                    url: None,
                    inline: script_ref.src.is_none(),
                    source_bytes: 0,
                    executed: false,
                    skip_reason: Some("script execution disabled".to_string()),
                });
                continue;
            }
            if let Some(script_type) = &script_ref.script_type
                && !is_javascript_mime(script_type)
            {
                scripts.push(LoadedScript {
                    url: None,
                    inline: script_ref.src.is_none(),
                    source_bytes: 0,
                    executed: false,
                    skip_reason: Some(format!("unsupported script type '{script_type}'")),
                });
                continue;
            }
            let (source, url, inline, origin) = if let Some(src) = &script_ref.src {
                let target = match final_url.join(src) {
                    Ok(url) => url,
                    Err(error) => {
                        errors.push(PageError::Url {
                            reference: src.clone(),
                            error,
                        });
                        scripts.push(LoadedScript {
                            url: None,
                            inline: false,
                            source_bytes: 0,
                            executed: false,
                            skip_reason: Some("invalid script URL".to_string()),
                        });
                        continue;
                    }
                };
                if subresource_fetches >= self.options.max_subresources {
                    errors.push(PageError::SubresourceLimit {
                        url: target.as_string(),
                    });
                    scripts.push(LoadedScript {
                        url: Some(target),
                        inline: false,
                        source_bytes: 0,
                        executed: false,
                        skip_reason: Some("subresource limit".to_string()),
                    });
                    continue;
                }
                subresource_fetches += 1;
                match self.client.get(&target.as_string()) {
                    Ok(response) => {
                        if !(200..300).contains(&response.status) {
                            errors.push(PageError::HttpStatus {
                                url: response.final_url.clone(),
                                status: response.status,
                            });
                            scripts.push(LoadedScript {
                                url: Some(response.final_url),
                                inline: false,
                                source_bytes: 0,
                                executed: false,
                                skip_reason: Some(format!("HTTP status {}", response.status)),
                            });
                            continue;
                        }
                        let script_url = response.final_url.clone();
                        let origin = script_url.as_string();
                        match response.text() {
                            Ok(source) => (source, Some(script_url), false, origin),
                            Err(error) => {
                                errors.push(PageError::Network {
                                    url: script_url.clone(),
                                    error,
                                });
                                scripts.push(LoadedScript {
                                    url: Some(script_url),
                                    inline: false,
                                    source_bytes: 0,
                                    executed: false,
                                    skip_reason: Some("script decoding failed".to_string()),
                                });
                                continue;
                            }
                        }
                    }
                    Err(error) => {
                        errors.push(PageError::Network {
                            url: target.clone(),
                            error,
                        });
                        scripts.push(LoadedScript {
                            url: Some(target),
                            inline: false,
                            source_bytes: 0,
                            executed: false,
                            skip_reason: Some("script fetch failed".to_string()),
                        });
                        continue;
                    }
                }
            } else {
                let source = script_ref.inline_text.unwrap_or_default();
                let origin = final_url.as_string();
                (source, None, true, origin)
            };
            let source_bytes = source.len();
            let origin_for_error = origin.clone();
            let result = runtime.run_script(&mut document, &source, &origin);
            match result {
                Ok(_value) => scripts.push(LoadedScript {
                    url,
                    inline,
                    source_bytes,
                    executed: true,
                    skip_reason: None,
                }),
                Err(error) => {
                    errors.push(PageError::Script {
                        origin: origin_for_error,
                        inline,
                        error,
                    });
                    scripts.push(LoadedScript {
                        url,
                        inline,
                        source_bytes,
                        executed: false,
                        skip_reason: Some("script threw or failed to parse".to_string()),
                    });
                }
            }
        }

        if self.options.execute_scripts
            && let Err(error) = runtime.run_event_loop(&mut document)
        {
            errors.push(PageError::EventLoop { error });
        }

        Ok(LoadedPage {
            document,
            runtime,
            final_url,
            status,
            body_bytes,
            timing,
            stylesheets,
            scripts,
            errors,
            html_errors,
            dropped_html_errors,
        })
    }
}

struct LinkRef {
    href: String,
}

struct ScriptRef {
    src: Option<String>,
    script_type: Option<String>,
    inline_text: Option<String>,
}

fn collect_link_stylesheets(document: &Document, errors: &mut Vec<PageError>) -> Vec<LinkRef> {
    let mut links = Vec::new();
    let Some(root) = document.document_element() else {
        return links;
    };
    for node in document.descendants(root) {
        let Some(element) = document.element(node) else {
            continue;
        };
        if !element.local_name().eq_ignore_ascii_case("link") {
            continue;
        }
        let rel = match document.get_attribute(node, "rel") {
            Ok(Some(value)) => value,
            Ok(None) => continue,
            Err(error) => {
                errors.push(PageError::Dom {
                    node,
                    message: error.to_string(),
                });
                continue;
            }
        };
        if !rel
            .split_ascii_whitespace()
            .any(|token| token.eq_ignore_ascii_case("stylesheet"))
        {
            continue;
        }
        match document.get_attribute(node, "href") {
            Ok(Some(href)) if !href.trim().is_empty() => links.push(LinkRef {
                href: href.trim().to_string(),
            }),
            Ok(_) => {}
            Err(error) => errors.push(PageError::Dom {
                node,
                message: error.to_string(),
            }),
        }
    }
    links
}

fn collect_scripts(document: &Document, errors: &mut Vec<PageError>) -> Vec<ScriptRef> {
    let mut scripts = Vec::new();
    let Some(root) = document.document_element() else {
        return scripts;
    };
    for node in document.descendants(root) {
        let Some(element) = document.element(node) else {
            continue;
        };
        if !element.local_name().eq_ignore_ascii_case("script") {
            continue;
        }
        let src = match document.get_attribute(node, "src") {
            Ok(Some(value)) => Some(value),
            Ok(None) => None,
            Err(error) => {
                errors.push(PageError::Dom {
                    node,
                    message: error.to_string(),
                });
                continue;
            }
        };
        let script_type = match document.get_attribute(node, "type") {
            Ok(Some(value)) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_ascii_lowercase())
                }
            }
            Ok(None) => None,
            Err(error) => {
                errors.push(PageError::Dom {
                    node,
                    message: error.to_string(),
                });
                None
            }
        };
        let inline_text = if src.is_some() {
            None
        } else {
            match document.text_content(node) {
                Ok(text) => Some(text.unwrap_or_default()),
                Err(error) => {
                    errors.push(PageError::Dom {
                        node,
                        message: error.to_string(),
                    });
                    Some(String::new())
                }
            }
        };
        scripts.push(ScriptRef {
            src,
            script_type,
            inline_text,
        });
    }
    scripts
}

fn is_javascript_mime(value: &str) -> bool {
    let essence = value.split(';').next().unwrap_or(value).trim();
    matches!(
        essence,
        "text/javascript"
            | "application/javascript"
            | "application/ecmascript"
            | "text/ecmascript"
            | "text/jscript"
            | "text/livescript"
    )
}
