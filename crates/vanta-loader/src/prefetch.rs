//! Two-phase page preparation and assembly.
//!
//! The network stages return plain `Send` data and the DOM/JS stages stay on
//! the browser UI thread. This lets a window fetch resources on a worker
//! thread without moving the non-`Send` DOM/JavaScript runtime across threads.

use vanta_dom::Document;
use vanta_html::parse_document;
use vanta_js::Runtime;
use vanta_network::{NetworkError, RequestTiming, Url};
use vanta_style::{Origin, parse_stylesheet};

use crate::{
    LoadedPage, LoadedScript, LoadedStylesheet, PageError, PageLoadOptions, is_javascript_mime,
};

/// A fetched and text-decoded document ready for DOM parsing.
#[derive(Debug, Clone)]
pub struct FetchedDocument {
    /// Final URL after redirects.
    pub final_url: Url,
    /// Final HTTP status code.
    pub status: u16,
    /// Decoded body size in bytes.
    pub body_bytes: usize,
    /// Request timing for the document.
    pub timing: RequestTiming,
    /// Decoded UTF-8 HTML text.
    pub html: String,
}

/// A successfully fetched, text-decoded subresource.
#[derive(Debug, Clone)]
pub struct FetchedResource {
    /// Final URL after redirects.
    pub final_url: Url,
    /// Final HTTP status code.
    pub status: u16,
    /// Decoded UTF-8 text.
    pub text: String,
    /// Text size in bytes.
    pub source_bytes: usize,
}

/// Outcome of one planned subresource fetch. All variants are `Send`.
#[derive(Debug, Clone)]
pub enum FetchOutcome {
    /// The resource fetched with a 2xx status and decoded as text.
    Ok(FetchedResource),
    /// The resource returned a non-2xx HTTP status.
    HttpStatus {
        /// Final URL after redirects.
        url: Url,
        /// HTTP status code.
        status: u16,
    },
    /// Fetching the resource failed.
    Network {
        /// Requested URL.
        url: Url,
        /// Typed network error.
        error: NetworkError,
    },
    /// The bytes could not be decoded as UTF-8 text.
    Decode {
        /// Final URL after redirects.
        url: Url,
        /// Typed text/network error.
        error: NetworkError,
    },
    /// Internal outcome-list mismatch.
    Internal {
        /// Description.
        message: String,
    },
}

/// One script entry in a resource plan.
#[derive(Debug, Clone)]
pub enum PlannedScript {
    /// Inline script source text.
    Inline {
        /// Script source.
        source: String,
    },
    /// External script at `fetch_index` in the plan's fetch list.
    External {
        /// Index into `ResourcePlan::fetches` and the outcome list.
        fetch_index: usize,
        /// Requested script URL.
        url: Url,
    },
    /// Script that will not run; the record is kept in the page result.
    Skipped {
        /// Script URL when known.
        url: Option<Url>,
        /// True for inline scripts.
        inline: bool,
        /// Reason the script is skipped.
        reason: String,
    },
}

/// Plain data plan of subresource fetches and script actions.
#[derive(Debug, Clone, Default)]
pub struct ResourcePlan {
    /// URLs to fetch in order.
    pub fetches: Vec<Url>,
    /// Indices into `fetches` for linked stylesheets, in document order.
    pub stylesheets: Vec<usize>,
    /// Script actions in document order.
    pub scripts: Vec<PlannedScript>,
}

/// A parsed document plus its resource plan and pre-fetch errors.
///
/// This value stays on the UI thread because `Document` is not `Send`.
pub struct PreparedDocument {
    /// Parsed DOM with its URL set to the final document URL.
    pub document: Document,
    /// Final URL after redirects.
    pub final_url: Url,
    /// Final HTTP status code.
    pub status: u16,
    /// Decoded body size in bytes.
    pub body_bytes: usize,
    /// Document request timing.
    pub timing: RequestTiming,
    /// HTML parser diagnostics.
    pub html_errors: Vec<vanta_html::ParseError>,
    /// HTML diagnostics dropped after the parser cap.
    pub dropped_html_errors: u64,
    /// Fetch and script plan.
    pub plan: ResourcePlan,
    /// Errors collected while planning resources.
    pub plan_errors: Vec<PageError>,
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

/// Builds a resource plan for a parsed document.
///
/// Resolution and limit failures are returned in the second value as typed
/// page errors; the plan itself contains only `Send` data for worker threads.
#[must_use]
pub fn plan_resources(
    document: &Document,
    final_url: &Url,
    options: &PageLoadOptions,
) -> (ResourcePlan, Vec<PageError>) {
    let mut errors = Vec::new();
    let link_refs = collect_link_stylesheets(document, &mut errors);
    let script_refs = collect_scripts(document, &mut errors);
    let mut plan = ResourcePlan::default();
    let mut subresource_fetches = 0usize;

    if options.load_stylesheets {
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
            if subresource_fetches >= options.max_subresources {
                errors.push(PageError::SubresourceLimit {
                    url: target.as_string(),
                });
                continue;
            }
            subresource_fetches += 1;
            let fetch_index = plan.fetches.len();
            plan.fetches.push(target);
            plan.stylesheets.push(fetch_index);
        }
    }

    for script_ref in script_refs {
        if !options.execute_scripts {
            plan.scripts.push(PlannedScript::Skipped {
                url: None,
                inline: script_ref.src.is_none(),
                reason: "script execution disabled".to_string(),
            });
            continue;
        }
        if let Some(script_type) = &script_ref.script_type
            && !is_javascript_mime(script_type)
        {
            plan.scripts.push(PlannedScript::Skipped {
                url: None,
                inline: script_ref.src.is_none(),
                reason: format!("unsupported script type '{script_type}'"),
            });
            continue;
        }
        if let Some(src) = &script_ref.src {
            let target = match final_url.join(src) {
                Ok(url) => url,
                Err(error) => {
                    errors.push(PageError::Url {
                        reference: src.clone(),
                        error,
                    });
                    plan.scripts.push(PlannedScript::Skipped {
                        url: None,
                        inline: false,
                        reason: "invalid script URL".to_string(),
                    });
                    continue;
                }
            };
            if subresource_fetches >= options.max_subresources {
                errors.push(PageError::SubresourceLimit {
                    url: target.as_string(),
                });
                plan.scripts.push(PlannedScript::Skipped {
                    url: Some(target),
                    inline: false,
                    reason: "subresource limit".to_string(),
                });
                continue;
            }
            subresource_fetches += 1;
            let fetch_index = plan.fetches.len();
            plan.fetches.push(target.clone());
            plan.scripts.push(PlannedScript::External {
                fetch_index,
                url: target,
            });
        } else {
            plan.scripts.push(PlannedScript::Inline {
                source: script_ref.inline_text.unwrap_or_default(),
            });
        }
    }
    (plan, errors)
}

/// Parses a fetched document and builds its resource plan.
#[must_use]
pub fn prepare_document(fetched: FetchedDocument, options: &PageLoadOptions) -> PreparedDocument {
    let parsed = parse_document(&fetched.html);
    let mut document = parsed.document;
    document.set_url(fetched.final_url.as_string());
    let (plan, plan_errors) = plan_resources(&document, &fetched.final_url, options);
    PreparedDocument {
        document,
        final_url: fetched.final_url,
        status: fetched.status,
        body_bytes: fetched.body_bytes,
        timing: fetched.timing,
        html_errors: parsed.errors,
        dropped_html_errors: parsed.dropped_errors,
        plan,
        plan_errors,
    }
}

fn missing_outcome() -> FetchOutcome {
    FetchOutcome::Internal {
        message: "missing fetch outcome".to_string(),
    }
}

/// Assembles a loaded page from a prepared document and fetch outcomes.
///
/// Stylesheets are parsed and scripts run in document order. Script execution
/// and event-loop errors are recorded in `LoadedPage::errors`.
#[must_use]
pub fn assemble_page(
    prepared: PreparedDocument,
    outcomes: Vec<FetchOutcome>,
    execute_scripts: bool,
) -> LoadedPage {
    let PreparedDocument {
        mut document,
        final_url,
        status,
        body_bytes,
        timing,
        html_errors,
        dropped_html_errors,
        plan,
        plan_errors,
    } = prepared;
    let mut runtime = Runtime::new();
    let mut stylesheets = Vec::new();
    let mut scripts = Vec::new();
    let mut errors = plan_errors;

    let outcome_at = |index: usize| -> FetchOutcome {
        outcomes.get(index).cloned().unwrap_or_else(missing_outcome)
    };

    for &fetch_index in &plan.stylesheets {
        match outcome_at(fetch_index) {
            FetchOutcome::Ok(resource) => {
                let stylesheet = parse_stylesheet(&resource.text, Origin::Author);
                stylesheets.push(LoadedStylesheet {
                    url: resource.final_url,
                    source_bytes: resource.source_bytes,
                    stylesheet,
                });
            }
            FetchOutcome::HttpStatus { url, status } => {
                errors.push(PageError::HttpStatus { url, status });
            }
            FetchOutcome::Network { url, error } | FetchOutcome::Decode { url, error } => {
                errors.push(PageError::Network { url, error });
            }
            FetchOutcome::Internal { message } => {
                errors.push(PageError::Internal { message });
            }
        }
    }

    for script in &plan.scripts {
        match script {
            PlannedScript::Skipped {
                url,
                inline,
                reason,
            } => scripts.push(LoadedScript {
                url: url.clone(),
                inline: *inline,
                source_bytes: 0,
                executed: false,
                skip_reason: Some(reason.clone()),
            }),
            PlannedScript::Inline { source } => {
                let source_bytes = source.len();
                let origin = final_url.as_string();
                let result = runtime.run_script(&mut document, source, &origin);
                match result {
                    Ok(_) => scripts.push(LoadedScript {
                        url: None,
                        inline: true,
                        source_bytes,
                        executed: true,
                        skip_reason: None,
                    }),
                    Err(error) => {
                        errors.push(PageError::Script {
                            origin,
                            inline: true,
                            error,
                        });
                        scripts.push(LoadedScript {
                            url: None,
                            inline: true,
                            source_bytes,
                            executed: false,
                            skip_reason: Some("script threw or failed to parse".to_string()),
                        });
                    }
                }
            }
            PlannedScript::External { fetch_index, url } => match outcome_at(*fetch_index) {
                FetchOutcome::Ok(resource) => {
                    let script_url = resource.final_url;
                    let origin = script_url.as_string();
                    let source_bytes = resource.source_bytes;
                    let result = runtime.run_script(&mut document, &resource.text, &origin);
                    match result {
                        Ok(_) => scripts.push(LoadedScript {
                            url: Some(script_url),
                            inline: false,
                            source_bytes,
                            executed: true,
                            skip_reason: None,
                        }),
                        Err(error) => {
                            errors.push(PageError::Script {
                                origin,
                                inline: false,
                                error,
                            });
                            scripts.push(LoadedScript {
                                url: Some(script_url),
                                inline: false,
                                source_bytes,
                                executed: false,
                                skip_reason: Some("script threw or failed to parse".to_string()),
                            });
                        }
                    }
                }
                FetchOutcome::HttpStatus { url, status } => {
                    errors.push(PageError::HttpStatus {
                        url: url.clone(),
                        status,
                    });
                    scripts.push(LoadedScript {
                        url: Some(url),
                        inline: false,
                        source_bytes: 0,
                        executed: false,
                        skip_reason: Some(format!("HTTP status {status}")),
                    });
                }
                FetchOutcome::Network {
                    url: failed_url,
                    error,
                } => {
                    errors.push(PageError::Network {
                        url: failed_url.clone(),
                        error,
                    });
                    scripts.push(LoadedScript {
                        url: Some(failed_url),
                        inline: false,
                        source_bytes: 0,
                        executed: false,
                        skip_reason: Some("script fetch failed".to_string()),
                    });
                }
                FetchOutcome::Decode {
                    url: failed_url,
                    error,
                } => {
                    errors.push(PageError::Network {
                        url: failed_url.clone(),
                        error,
                    });
                    scripts.push(LoadedScript {
                        url: Some(failed_url),
                        inline: false,
                        source_bytes: 0,
                        executed: false,
                        skip_reason: Some("script decoding failed".to_string()),
                    });
                }
                FetchOutcome::Internal { message } => {
                    errors.push(PageError::Internal { message });
                    scripts.push(LoadedScript {
                        url: Some(url.clone()),
                        inline: false,
                        source_bytes: 0,
                        executed: false,
                        skip_reason: Some("internal fetch mismatch".to_string()),
                    });
                }
            },
        }
    }

    if execute_scripts && let Err(error) = runtime.run_event_loop(&mut document) {
        errors.push(PageError::EventLoop { error });
    }

    LoadedPage {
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
    }
}
