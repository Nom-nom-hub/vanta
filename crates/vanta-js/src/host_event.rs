//! Host input event dispatch shared by Rust DOM listeners and JavaScript
//! listeners.
//!
//! Browser input uses this path so one host event traverses the DOM path once.
//! Rust listeners registered on `vanta-dom` and JavaScript listeners registered
//! through `addEventListener` both receive the event with shared target,
//! phase, cancellation, and propagation-stop state.

use vanta_dom::{Document, Event, EventInit, EventPhase, NodeId};

use crate::dom::{EventData, invoke_listeners, new_event_object};
use crate::error::JsError;
use crate::runtime::Runtime;
use crate::value::Value;

/// Initialization data for a host-dispatched event.
#[derive(Debug, Clone, Copy)]
pub struct HostEventInit<'a> {
    /// Event type name such as `click` or `keydown`.
    pub event_type: &'a str,
    /// Whether the event bubbles.
    pub bubbles: bool,
    /// Whether the event can be canceled with `preventDefault`.
    pub cancelable: bool,
    /// Pointer x coordinate in viewport CSS pixels, when applicable.
    pub client_x: Option<f64>,
    /// Pointer y coordinate in viewport CSS pixels, when applicable.
    pub client_y: Option<f64>,
    /// Wheel delta in CSS pixels, when applicable.
    pub delta_y: Option<f64>,
    /// Keyboard key name, when applicable.
    pub key: Option<&'a str>,
    /// Text data for input events, when applicable.
    pub data: Option<&'a str>,
    /// Mouse button index (0 = primary, 1 = middle, 2 = secondary).
    pub button: Option<i16>,
    /// Bitmask of buttons held during a pointer event.
    pub buttons: Option<u16>,
    /// Physical key code for keyboard events.
    pub code: Option<&'a str>,
    /// Alt/Option modifier held.
    pub alt_key: bool,
    /// Control modifier held.
    pub ctrl_key: bool,
    /// Shift modifier held.
    pub shift_key: bool,
    /// Meta/Super modifier held.
    pub meta_key: bool,
}

impl<'a> HostEventInit<'a> {
    /// Creates a host event with only type, bubbles, and cancelable set.
    #[must_use]
    pub const fn new(event_type: &'a str, bubbles: bool, cancelable: bool) -> Self {
        Self {
            event_type,
            bubbles,
            cancelable,
            client_x: None,
            client_y: None,
            delta_y: None,
            key: None,
            data: None,
            button: None,
            buttons: None,
            code: None,
            alt_key: false,
            ctrl_key: false,
            shift_key: false,
            meta_key: false,
        }
    }

    /// Adds pointer coordinates.
    #[must_use]
    pub const fn with_pointer(mut self, x: f64, y: f64) -> Self {
        self.client_x = Some(x);
        self.client_y = Some(y);
        self
    }

    /// Adds a wheel delta.
    #[must_use]
    pub const fn with_wheel_delta(mut self, delta_y: f64) -> Self {
        self.delta_y = Some(delta_y);
        self
    }

    /// Adds a keyboard key name.
    #[must_use]
    pub const fn with_key(mut self, key: &'a str) -> Self {
        self.key = Some(key);
        self
    }

    /// Adds text input data.
    #[must_use]
    pub const fn with_data(mut self, data: &'a str) -> Self {
        self.data = Some(data);
        self
    }

    /// Adds mouse button information.
    #[must_use]
    pub const fn with_mouse_button(mut self, button: i16, buttons: u16) -> Self {
        self.button = Some(button);
        self.buttons = Some(buttons);
        self
    }

    /// Adds keyboard code and modifier flags.
    #[must_use]
    pub const fn with_keyboard(
        mut self,
        code: Option<&'a str>,
        alt: bool,
        ctrl: bool,
        shift: bool,
        meta: bool,
    ) -> Self {
        self.code = code;
        self.alt_key = alt;
        self.ctrl_key = ctrl;
        self.shift_key = shift;
        self.meta_key = meta;
        self
    }
}

impl Runtime {
    /// Dispatches one host event to both Rust DOM listeners and JavaScript
    /// listeners along the same event path.
    ///
    /// Capture listeners run root-to-target, then target listeners (capture
    /// then non-capture), then bubble listeners when `bubbles` is true. Within
    /// each capture/non-capture group at one node, Rust listeners run before
    /// JavaScript listeners because the two listener stores are separate.
    /// Cancellation and stop flags are synchronized across both stores.
    ///
    /// Returns `true` when the event was not canceled.
    ///
    /// # Errors
    /// Returns a `TypeError` when `target` is not in `doc` or DOM listener
    /// invocation fails.
    pub fn dispatch_host_event(
        &mut self,
        doc: &mut Document,
        target: NodeId,
        init: &HostEventInit<'_>,
    ) -> Result<bool, JsError> {
        if doc.node(target).is_none() {
            return Err(self.type_error("event target is not in this document"));
        }
        let mut dom_event = Event::new(
            init.event_type,
            EventInit {
                bubbles: init.bubbles,
                cancelable: init.cancelable,
                composed: false,
            },
        );
        let event_object = new_event_object(
            self,
            init.event_type.to_string(),
            init.bubbles,
            init.cancelable,
        );
        if let Some(x) = init.client_x {
            event_object
                .borrow_mut()
                .set_data("clientX", Value::Number(x));
        }
        if let Some(y) = init.client_y {
            event_object
                .borrow_mut()
                .set_data("clientY", Value::Number(y));
        }
        if let Some(delta) = init.delta_y {
            event_object
                .borrow_mut()
                .set_data("deltaY", Value::Number(delta));
        }
        if let Some(key) = init.key {
            event_object
                .borrow_mut()
                .set_data("key", Value::string(key));
        }
        if let Some(data) = init.data {
            event_object
                .borrow_mut()
                .set_data("data", Value::string(data));
        }
        if let Some(button) = init.button {
            event_object
                .borrow_mut()
                .set_data("button", Value::Number(f64::from(button)));
        }
        if let Some(buttons) = init.buttons {
            event_object
                .borrow_mut()
                .set_data("buttons", Value::Number(f64::from(buttons)));
        }
        if let Some(code) = init.code {
            event_object
                .borrow_mut()
                .set_data("code", Value::string(code));
        }
        {
            let mut borrow = event_object.borrow_mut();
            borrow.set_data("altKey", Value::Bool(init.alt_key));
            borrow.set_data("ctrlKey", Value::Bool(init.ctrl_key));
            borrow.set_data("shiftKey", Value::Bool(init.shift_key));
            borrow.set_data("metaKey", Value::Bool(init.meta_key));
        }
        let event_data = {
            let borrow = event_object.borrow();
            match &borrow.kind {
                crate::value::ObjectKind::Host(crate::value::HostObject::Event(data)) => {
                    data.clone()
                }
                _ => return Err(self.type_error("internal event wrapper error")),
            }
        };
        if event_data.borrow().dispatching {
            return Err(self.type_error("event dispatch is already in progress"));
        }
        {
            let mut data = event_data.borrow_mut();
            data.dispatching = true;
            data.target = Some(target);
            data.stop_propagation = false;
            data.stop_immediate = false;
        }
        let mut path = Vec::new();
        let mut current = Some(target);
        while let Some(node) = current {
            path.push(node);
            current = doc.parent(node);
        }
        let event_value = Value::Object(event_object.clone());
        let event_type = init.event_type;

        // Capture: ancestors from root down to target's parent.
        for &node in path.iter().skip(1).rev() {
            if dom_event.is_propagation_stopped() || event_data.borrow().stop_propagation {
                break;
            }
            self.invoke_unified_node(
                doc,
                node,
                target,
                EventPhase::Capturing,
                true,
                &mut dom_event,
                &event_data,
                &event_value,
                event_type,
            )?;
        }
        // Target: capture listeners, then non-capture listeners.
        if !dom_event.is_propagation_stopped() && !event_data.borrow().stop_propagation {
            self.invoke_unified_node(
                doc,
                target,
                target,
                EventPhase::AtTarget,
                true,
                &mut dom_event,
                &event_data,
                &event_value,
                event_type,
            )?;
            if !dom_event.is_immediate_propagation_stopped() && !event_data.borrow().stop_immediate
            {
                self.invoke_unified_node(
                    doc,
                    target,
                    target,
                    EventPhase::AtTarget,
                    false,
                    &mut dom_event,
                    &event_data,
                    &event_value,
                    event_type,
                )?;
            }
        }
        // Bubble from target's parent up to root.
        if init.bubbles
            && !dom_event.is_propagation_stopped()
            && !event_data.borrow().stop_propagation
        {
            for &node in path.iter().skip(1) {
                if dom_event.is_propagation_stopped() || event_data.borrow().stop_propagation {
                    break;
                }
                self.invoke_unified_node(
                    doc,
                    node,
                    target,
                    EventPhase::Bubbling,
                    false,
                    &mut dom_event,
                    &event_data,
                    &event_value,
                    event_type,
                )?;
            }
        }
        dom_event.finish_host_dispatch();
        let canceled = dom_event.default_prevented();
        {
            let mut data = event_data.borrow_mut();
            data.event_phase = 0;
            data.current_target = None;
            data.stop_propagation = false;
            data.stop_immediate = false;
            data.dispatching = false;
        }
        Ok(!canceled)
    }

    #[allow(clippy::too_many_arguments)]
    fn invoke_unified_node(
        &mut self,
        doc: &mut Document,
        node: NodeId,
        target: NodeId,
        phase: EventPhase,
        capture: bool,
        dom_event: &mut Event,
        event_data: &std::rc::Rc<std::cell::RefCell<EventData>>,
        event_value: &Value,
        event_type: &str,
    ) -> Result<(), JsError> {
        dom_event.set_host_dispatch_state(target, Some(node), phase);
        doc.invoke_event_listeners_at(node, dom_event, capture)
            .map_err(|error| self.type_error(format!("DOM error: {error}")))?;
        {
            let mut data = event_data.borrow_mut();
            data.current_target = Some(node);
            data.event_phase = match phase {
                EventPhase::None => 0,
                EventPhase::Capturing => 1,
                EventPhase::AtTarget => 2,
                EventPhase::Bubbling => 3,
            };
        }
        if dom_event.default_prevented() {
            event_data.borrow_mut().canceled = true;
        }
        if dom_event.is_propagation_stopped() {
            event_data.borrow_mut().stop_propagation = true;
        }
        if dom_event.is_immediate_propagation_stopped() {
            event_data.borrow_mut().stop_immediate = true;
        }
        invoke_listeners(
            self,
            doc,
            node,
            event_data,
            event_value,
            event_type,
            capture,
        )?;
        {
            let data = event_data.borrow();
            if data.canceled {
                dom_event.mark_canceled();
            }
            if data.stop_propagation {
                dom_event.stop_propagation();
            }
            if data.stop_immediate {
                dom_event.stop_immediate_propagation();
            }
        }
        Ok(())
    }
}
