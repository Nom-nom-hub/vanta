//! Network worker for asynchronous document and subresource fetching.
//!
//! The worker only handles `Send` data: it fetches a document, returns the
//! decoded HTML to the UI thread for DOM parsing and planning, then fetches
//! planned subresources and returns plain outcomes. DOM, style, layout,
//! JavaScript, and storage stay on the UI thread.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use vanta_loader::{FetchOutcome, FetchedDocument, PageLoader, ResourcePlan};
use vanta_network::{CookieContext, Method, NetworkError, Request, Url};

/// Callback used to wake the UI event loop after a worker message is queued.
pub(crate) type Waker = Arc<dyn Fn() + Send + Sync>;

/// Shared wake callback slot; the UI can install its event-loop proxy after
/// constructing the session.
#[derive(Clone, Default)]
pub(crate) struct WakerSlot {
    callback: Arc<Mutex<Option<Waker>>>,
}

impl WakerSlot {
    pub(crate) fn set(&self, callback: Option<Waker>) {
        if let Ok(mut slot) = self.callback.lock() {
            *slot = callback;
        }
    }

    fn call(&self) {
        let callback = self.callback.lock().ok().and_then(|slot| slot.clone());
        if let Some(callback) = callback {
            callback();
        }
    }
}

enum WorkerCommand {
    FetchDocument {
        job_id: u64,
        url: Url,
        context: CookieContext,
        post_body: Option<Vec<u8>>,
    },
    FetchResources {
        job_id: u64,
        plan: ResourcePlan,
    },
    Shutdown,
}

/// Message sent from the worker thread to the UI thread.
pub(crate) enum WorkerEvent {
    DocumentFetched {
        job_id: u64,
        result: Box<Result<FetchedDocument, NetworkError>>,
    },
    ResourcesFetched {
        job_id: u64,
        outcomes: Vec<FetchOutcome>,
    },
}

/// Handle to the worker thread.
pub(crate) struct NavigationWorker {
    commands: Sender<WorkerCommand>,
    events: Receiver<WorkerEvent>,
    _handle: JoinHandle<()>,
}

impl NavigationWorker {
    /// Spawns the worker thread.
    ///
    /// # Errors
    /// Returns an OS thread creation error message when spawning fails.
    pub(crate) fn spawn(waker: WakerSlot) -> Result<Self, String> {
        let (command_sender, command_receiver) = channel();
        let (event_sender, event_receiver) = channel();
        let handle = thread::Builder::new()
            .name("vanta-navigation".to_string())
            .spawn(move || worker_main(&command_receiver, &event_sender, &waker))
            .map_err(|error| format!("cannot start navigation worker: {error}"))?;
        Ok(Self {
            commands: command_sender,
            events: event_receiver,
            _handle: handle,
        })
    }

    pub(crate) fn fetch_document(
        &self,
        job_id: u64,
        url: Url,
        context: CookieContext,
        post_body: Option<Vec<u8>>,
    ) -> Result<(), String> {
        self.commands
            .send(WorkerCommand::FetchDocument {
                job_id,
                url,
                context,
                post_body,
            })
            .map_err(|_| "navigation worker is not running".to_string())
    }

    pub(crate) fn fetch_resources(&self, job_id: u64, plan: ResourcePlan) -> Result<(), String> {
        self.commands
            .send(WorkerCommand::FetchResources { job_id, plan })
            .map_err(|_| "navigation worker is not running".to_string())
    }

    /// Drains queued worker events without blocking.
    pub(crate) fn drain(&self) -> Vec<WorkerEvent> {
        let mut events = Vec::new();
        while let Ok(event) = self.events.try_recv() {
            events.push(event);
        }
        events
    }
}

impl Drop for NavigationWorker {
    fn drop(&mut self) {
        let _ = self.commands.send(WorkerCommand::Shutdown);
    }
}

fn fetch_document_post(
    loader: &mut PageLoader,
    url: Url,
    context: CookieContext,
    body: Vec<u8>,
) -> Result<FetchedDocument, NetworkError> {
    let request = Request::new(Method::Post, &url.as_string())?
        .cookie_context(context)
        .header("Content-Type", "application/x-www-form-urlencoded")?
        .body(body);
    let response = loader.client_mut().request(request)?;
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

fn worker_main(
    commands: &Receiver<WorkerCommand>,
    events: &Sender<WorkerEvent>,
    waker: &WakerSlot,
) {
    // Initialize once and keep the typed error so the error page shows the
    // real reason instead of a generic placeholder.
    let mut loader = PageLoader::new();
    while let Ok(command) = commands.recv() {
        match command {
            WorkerCommand::Shutdown => break,
            WorkerCommand::FetchDocument {
                job_id,
                url,
                context,
                post_body,
            } => {
                let result = match loader.as_mut() {
                    Ok(active) => match post_body {
                        Some(body) => fetch_document_post(active, url, context, body),
                        None => active.fetch_document_with_context(url, context),
                    },
                    Err(error) => Err(error.clone()),
                };
                if events
                    .send(WorkerEvent::DocumentFetched {
                        job_id,
                        result: Box::new(result),
                    })
                    .is_err()
                {
                    break;
                }
                waker.call();
            }
            WorkerCommand::FetchResources { job_id, plan } => {
                let outcomes = match loader.as_mut() {
                    Ok(active) => active.fetch_resources(&plan),
                    Err(error) => plan
                        .fetches
                        .iter()
                        .map(|fetch| FetchOutcome::Network {
                            url: fetch.url.clone(),
                            error: error.clone(),
                        })
                        .collect(),
                };
                if events
                    .send(WorkerEvent::ResourcesFetched { job_id, outcomes })
                    .is_err()
                {
                    break;
                }
                waker.call();
            }
        }
    }
}
