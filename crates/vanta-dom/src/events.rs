use std::fmt;

use crate::document::Document;
use crate::error::DomError;
use crate::node::NodeId;

/// The phase of an event during dispatch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventPhase {
    /// The event is not being dispatched.
    None,
    /// The event is propagating down through ancestors.
    Capturing,
    /// The event has reached its target.
    AtTarget,
    /// The event is propagating up through ancestors.
    Bubbling,
}

impl EventPhase {
    /// Returns the numeric DOM eventPhase value.
    #[must_use]
    pub const fn as_u16(self) -> u16 {
        match self {
            Self::None => 0,
            Self::Capturing => 1,
            Self::AtTarget => 2,
            Self::Bubbling => 3,
        }
    }
}

/// Event initialization options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EventInit {
    /// Whether the event bubbles through ancestors.
    pub bubbles: bool,
    /// Whether `prevent_default` can cancel the event.
    pub cancelable: bool,
    /// Whether the event crosses shadow-root boundaries. Recorded for future
    /// shadow DOM support.
    pub composed: bool,
}

/// A DOM event.
#[derive(Debug, Clone)]
pub struct Event {
    event_type: String,
    bubbles: bool,
    cancelable: bool,
    composed: bool,
    target: Option<NodeId>,
    current_target: Option<NodeId>,
    event_phase: EventPhase,
    canceled: bool,
    stop_propagation: bool,
    stop_immediate_propagation: bool,
    in_passive_listener: bool,
    dispatching: bool,
}

impl Event {
    /// Creates an event with the given type and initialization options.
    #[must_use]
    pub fn new(event_type: impl Into<String>, init: EventInit) -> Self {
        Self {
            event_type: event_type.into(),
            bubbles: init.bubbles,
            cancelable: init.cancelable,
            composed: init.composed,
            target: None,
            current_target: None,
            event_phase: EventPhase::None,
            canceled: false,
            stop_propagation: false,
            stop_immediate_propagation: false,
            in_passive_listener: false,
            dispatching: false,
        }
    }

    /// Returns the event type.
    #[must_use]
    pub fn event_type(&self) -> &str {
        &self.event_type
    }

    /// Returns true when the event bubbles.
    #[must_use]
    pub fn bubbles(&self) -> bool {
        self.bubbles
    }

    /// Returns true when the event is cancelable.
    #[must_use]
    pub fn cancelable(&self) -> bool {
        self.cancelable
    }

    /// Returns true when the event is composed.
    #[must_use]
    pub fn composed(&self) -> bool {
        self.composed
    }

    /// Returns the dispatch target while dispatching or after dispatch.
    #[must_use]
    pub fn target(&self) -> Option<NodeId> {
        self.target
    }

    /// Returns the node whose listener is currently running.
    #[must_use]
    pub fn current_target(&self) -> Option<NodeId> {
        self.current_target
    }

    /// Returns the current event phase.
    #[must_use]
    pub fn event_phase(&self) -> EventPhase {
        self.event_phase
    }

    /// Returns the numeric eventPhase value.
    #[must_use]
    pub fn event_phase_value(&self) -> u16 {
        self.event_phase.as_u16()
    }

    /// Stops propagation to later nodes. Other listeners on the current node
    /// still run unless [`Event::stop_immediate_propagation`] is also called.
    pub fn stop_propagation(&mut self) {
        self.stop_propagation = true;
    }

    /// Stops propagation and prevents remaining listeners on the current node
    /// from running.
    pub fn stop_immediate_propagation(&mut self) {
        self.stop_propagation = true;
        self.stop_immediate_propagation = true;
    }

    /// Cancels the event when it is cancelable and not in a passive listener.
    pub fn prevent_default(&mut self) {
        if self.cancelable && !self.in_passive_listener {
            self.canceled = true;
        }
    }

    /// Returns true when the event was canceled.
    #[must_use]
    pub fn default_prevented(&self) -> bool {
        self.canceled
    }

    /// Returns true when propagation was stopped.
    #[must_use]
    pub fn is_propagation_stopped(&self) -> bool {
        self.stop_propagation
    }

    /// Returns true when immediate propagation was stopped.
    #[must_use]
    pub fn is_immediate_propagation_stopped(&self) -> bool {
        self.stop_immediate_propagation
    }

    /// Returns whether the event is currently dispatching.
    #[must_use]
    pub fn is_dispatching(&self) -> bool {
        self.dispatching
    }

    /// Sets target and current target state for host-coordinated dispatch.
    ///
    /// This is used by higher-level event systems that dispatch to both Rust
    /// DOM listeners and JavaScript listeners along one shared event path.
    pub fn set_host_dispatch_state(
        &mut self,
        target: NodeId,
        current_target: Option<NodeId>,
        phase: EventPhase,
    ) {
        if self.target.is_none() {
            self.target = Some(target);
        }
        self.current_target = current_target;
        self.event_phase = phase;
    }

    /// Marks a cancelable event as canceled by a peer listener.
    ///
    /// Host-coordinated dispatch uses this to share `preventDefault()` state
    /// between Rust DOM listeners and JavaScript listeners.
    pub fn mark_canceled(&mut self) {
        if self.cancelable && !self.in_passive_listener {
            self.canceled = true;
        }
    }

    /// Resets transient per-dispatch state after host-coordinated dispatch.
    pub fn finish_host_dispatch(&mut self) {
        self.event_phase = EventPhase::None;
        self.current_target = None;
        self.in_passive_listener = false;
        self.stop_propagation = false;
        self.stop_immediate_propagation = false;
        self.dispatching = false;
    }
}

/// Listener registration options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AddEventListenerOptions {
    /// Run during the capture phase.
    pub capture: bool,
    /// Remove the listener after its first call.
    pub once: bool,
    /// Do not let `prevent_default` cancel the event while this listener runs.
    pub passive: bool,
}

impl AddEventListenerOptions {
    /// Capture-only options.
    #[must_use]
    pub const fn capture() -> Self {
        Self {
            capture: true,
            once: false,
            passive: false,
        }
    }
}

/// Opaque listener identifier returned by `add_event_listener`.
pub type EventListenerId = u64;

pub(crate) type EventCallback = Box<dyn FnMut(&mut Event)>;

pub(crate) struct ListenerEntry {
    pub(crate) id: EventListenerId,
    pub(crate) event_type: String,
    pub(crate) capture: bool,
    pub(crate) once: bool,
    pub(crate) passive: bool,
    pub(crate) callback: EventCallback,
}

impl fmt::Debug for ListenerEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ListenerEntry")
            .field("id", &self.id)
            .field("event_type", &self.event_type)
            .field("capture", &self.capture)
            .field("once", &self.once)
            .field("passive", &self.passive)
            .finish_non_exhaustive()
    }
}

impl Document {
    /// Registers an event listener on `target`. Returns an identifier that
    /// can be passed to [`Document::remove_event_listener`].
    pub fn add_event_listener<F>(
        &mut self,
        target: NodeId,
        event_type: impl Into<String>,
        options: AddEventListenerOptions,
        listener: F,
    ) -> Result<EventListenerId, DomError>
    where
        F: FnMut(&mut Event) + 'static,
    {
        if self.record(target).is_none() {
            return Err(self.error_for(target));
        }
        let id = self
            .next_listener_id
            .checked_add(1)
            .ok_or(DomError::TooManyListeners)?;
        self.next_listener_id = id;
        self.listeners
            .entry(target)
            .or_default()
            .push(ListenerEntry {
                id,
                event_type: event_type.into(),
                capture: options.capture,
                once: options.once,
                passive: options.passive,
                callback: Box::new(listener),
            });
        Ok(id)
    }

    /// Removes a listener previously registered with
    /// [`Document::add_event_listener`]. Removing an absent listener is a
    /// no-op.
    pub fn remove_event_listener(
        &mut self,
        target: NodeId,
        event_type: &str,
        listener: EventListenerId,
    ) -> Result<(), DomError> {
        if self.record(target).is_none() {
            return Err(self.error_for(target));
        }
        let mut empty = false;
        if let Some(entries) = self.listeners.get_mut(&target) {
            entries.retain(|entry| !(entry.id == listener && entry.event_type == event_type));
            empty = entries.is_empty();
        }
        if empty {
            self.listeners.remove(&target);
        }
        Ok(())
    }

    /// Dispatches `event` at `target`.
    ///
    /// Returns `Ok(true)` when the event was not canceled and `Ok(false)`
    /// when a cancelable event was canceled with `prevent_default`. Dispatch
    /// order is capture from the root down (capture listeners only), then the
    /// target (capture listeners before non-capture listeners), then bubble
    /// from the parent up when `bubbles` is true. The event path is fixed
    /// before any listener runs.
    pub fn dispatch_event(&mut self, target: NodeId, event: &mut Event) -> Result<bool, DomError> {
        if self.record(target).is_none() {
            return Err(self.error_for(target));
        }
        if event.dispatching {
            return Err(DomError::EventDispatchInProgress);
        }
        event.dispatching = true;
        event.target = Some(target);
        event.stop_propagation = false;
        event.stop_immediate_propagation = false;
        event.in_passive_listener = false;

        let mut path = Vec::new();
        let mut current = Some(target);
        while let Some(id) = current {
            path.push(id);
            current = self.parent(id);
        }

        // Capture phase: root down to the target's parent.
        event.event_phase = EventPhase::Capturing;
        for &node in path.iter().skip(1).rev() {
            if event.stop_propagation {
                break;
            }
            event.current_target = Some(node);
            self.invoke_listeners(node, event, true);
        }

        // At target: capture listeners first, then non-capture listeners,
        // regardless of registration order.
        if !event.stop_propagation && !event.stop_immediate_propagation {
            event.current_target = Some(target);
            event.event_phase = EventPhase::AtTarget;
            self.invoke_listeners(target, event, true);
            if !event.stop_immediate_propagation {
                self.invoke_listeners(target, event, false);
            }
        }

        // Bubble phase: target's parent up to the root.
        if event.bubbles && !event.stop_propagation {
            event.event_phase = EventPhase::Bubbling;
            for &node in path.iter().skip(1) {
                if event.stop_propagation {
                    break;
                }
                event.current_target = Some(node);
                self.invoke_listeners(node, event, false);
            }
        }

        event.event_phase = EventPhase::None;
        event.current_target = None;
        event.in_passive_listener = false;
        event.stop_propagation = false;
        event.stop_immediate_propagation = false;
        event.dispatching = false;
        Ok(!event.default_prevented())
    }

    /// Invokes Rust DOM listeners on one node for one phase.
    ///
    /// This low-level entry point exists for unified host dispatch, which
    /// traverses the event path once and coordinates Rust listeners with
    /// JavaScript listeners. Normal callers should use
    /// [`Document::dispatch_event`]. The caller must set the event phase and
    /// current target with [`Event::set_host_dispatch_state`].
    ///
    /// # Errors
    /// Returns [`DomError::ForeignNode`] or [`DomError::UnknownNode`] when
    /// `target` is not in this document.
    pub fn invoke_event_listeners_at(
        &mut self,
        target: NodeId,
        event: &mut Event,
        capture: bool,
    ) -> Result<(), DomError> {
        if self.record(target).is_none() {
            return Err(self.error_for(target));
        }
        self.invoke_listeners(target, event, capture);
        Ok(())
    }

    fn invoke_listeners(&mut self, node: NodeId, event: &mut Event, capture: bool) {
        let Some(mut entries) = self.listeners.remove(&node) else {
            return;
        };
        let mut index = 0;
        while index < entries.len() {
            if event.stop_immediate_propagation {
                break;
            }
            let entry = &entries[index];
            let matches = entry.event_type == event.event_type && entry.capture == capture;
            if !matches {
                index += 1;
                continue;
            }
            let once = entries[index].once;
            let passive = entries[index].passive;
            event.in_passive_listener = passive;
            (entries[index].callback)(event);
            event.in_passive_listener = false;
            if once {
                entries.remove(index);
            } else {
                index += 1;
            }
        }
        if !entries.is_empty() {
            self.listeners.insert(node, entries);
        }
    }
}
