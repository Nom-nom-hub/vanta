use std::cell::RefCell;
use std::rc::Rc;

use vanta::dom::{
    AddEventListenerOptions, Document, DomError, Event, EventInit, EventPhase, Namespace, NodeId,
};

type Log = Rc<RefCell<Vec<String>>>;

fn element(document: &mut Document, name: &str) -> NodeId {
    document
        .create_element(Namespace::Html, name, Vec::new())
        .expect("create element")
}

fn record(log: &Log, message: impl Into<String>) -> impl FnMut(&mut Event) + 'static {
    let log = Rc::clone(log);
    let message = message.into();
    move |_event| log.borrow_mut().push(message.clone())
}

#[test]
fn should_dispatch_capture_target_and_bubble_in_standard_order() {
    let mut document = Document::new();
    let root = document.root();
    let html = element(&mut document, "html");
    let body = element(&mut document, "body");
    let div = element(&mut document, "div");
    let span = element(&mut document, "span");
    document.append_child(root, html).unwrap();
    document.append_child(html, body).unwrap();
    document.append_child(body, div).unwrap();
    document.append_child(div, span).unwrap();

    let log = Log::new(RefCell::new(Vec::new()));
    let capture = AddEventListenerOptions::capture();
    let bubble = AddEventListenerOptions::default();
    // Register target bubble before target capture to verify capture-first
    // ordering at the target regardless of registration order.
    document
        .add_event_listener(span, "click", bubble, record(&log, "target:bubble"))
        .unwrap();
    document
        .add_event_listener(span, "click", capture, record(&log, "target:capture"))
        .unwrap();
    document
        .add_event_listener(div, "click", bubble, record(&log, "div:bubble"))
        .unwrap();
    document
        .add_event_listener(div, "click", capture, record(&log, "div:capture"))
        .unwrap();
    document
        .add_event_listener(body, "click", bubble, record(&log, "body:bubble"))
        .unwrap();
    document
        .add_event_listener(body, "click", capture, record(&log, "body:capture"))
        .unwrap();
    document
        .add_event_listener(root, "click", bubble, record(&log, "root:bubble"))
        .unwrap();
    document
        .add_event_listener(root, "click", capture, record(&log, "root:capture"))
        .unwrap();

    let mut event = Event::new(
        "click",
        EventInit {
            bubbles: true,
            cancelable: true,
            composed: false,
        },
    );
    let not_canceled = document.dispatch_event(span, &mut event).unwrap();
    assert!(not_canceled);
    assert_eq!(
        *log.borrow(),
        vec![
            "root:capture",
            "body:capture",
            "div:capture",
            "target:capture",
            "target:bubble",
            "div:bubble",
            "body:bubble",
            "root:bubble",
        ]
    );
    assert_eq!(event.target(), Some(span));
    assert_eq!(event.current_target(), None);
    assert_eq!(event.event_phase(), EventPhase::None);
    assert_eq!(event.event_phase_value(), 0);
    assert!(!event.default_prevented());
    assert!(!event.is_dispatching());
}

#[test]
fn should_record_phase_current_target_and_target_for_each_listener() {
    let mut document = Document::new();
    let root = document.root();
    let div = element(&mut document, "div");
    let span = element(&mut document, "span");
    document.append_child(root, div).unwrap();
    document.append_child(div, span).unwrap();
    let log = Log::new(RefCell::new(Vec::new()));

    let push = |log: &Log, label: &'static str| {
        let log = Rc::clone(log);
        move |event: &mut Event| {
            log.borrow_mut().push(format!(
                "{label}:phase={}:target={}:current={}",
                event.event_phase_value(),
                event.target().is_some(),
                event.current_target().is_some()
            ));
        }
    };
    document
        .add_event_listener(
            div,
            "x",
            AddEventListenerOptions::capture(),
            push(&log, "div-capture"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "x",
            AddEventListenerOptions::capture(),
            push(&log, "target-capture"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "x",
            AddEventListenerOptions::default(),
            push(&log, "target-bubble"),
        )
        .unwrap();
    document
        .add_event_listener(
            div,
            "x",
            AddEventListenerOptions::default(),
            push(&log, "div-bubble"),
        )
        .unwrap();

    let mut event = Event::new(
        "x",
        EventInit {
            bubbles: true,
            cancelable: false,
            composed: false,
        },
    );
    assert!(document.dispatch_event(span, &mut event).unwrap());
    let entries = log.borrow();
    assert_eq!(entries.len(), 4);
    assert!(entries[0].starts_with("div-capture:phase=1:"));
    assert!(entries[1].starts_with("target-capture:phase=2:"));
    assert!(entries[2].starts_with("target-bubble:phase=2:"));
    assert!(entries[3].starts_with("div-bubble:phase=3:"));
    for entry in entries.iter() {
        assert!(entry.contains(":target=true:current=true"));
    }
}

#[test]
fn should_still_capture_non_bubbling_events_without_bubbling() {
    let mut document = Document::new();
    let root = document.root();
    let div = element(&mut document, "div");
    let span = element(&mut document, "span");
    document.append_child(root, div).unwrap();
    document.append_child(div, span).unwrap();
    let log = Log::new(RefCell::new(Vec::new()));
    document
        .add_event_listener(
            div,
            "focus",
            AddEventListenerOptions::capture(),
            record(&log, "capture"),
        )
        .unwrap();
    document
        .add_event_listener(
            div,
            "focus",
            AddEventListenerOptions::default(),
            record(&log, "bubble"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "focus",
            AddEventListenerOptions::capture(),
            record(&log, "target-capture"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "focus",
            AddEventListenerOptions::default(),
            record(&log, "target-bubble"),
        )
        .unwrap();

    let mut event = Event::new("focus", EventInit::default());
    assert!(document.dispatch_event(span, &mut event).unwrap());
    assert_eq!(
        *log.borrow(),
        vec!["capture", "target-capture", "target-bubble"]
    );
}

#[test]
fn should_honor_stop_propagation_and_stop_immediate_propagation() {
    let mut document = Document::new();
    let root = document.root();
    let body = element(&mut document, "body");
    let div = element(&mut document, "div");
    let span = element(&mut document, "span");
    document.append_child(root, body).unwrap();
    document.append_child(body, div).unwrap();
    document.append_child(div, span).unwrap();

    // stopPropagation in an ancestor capture listener prevents target and
    // bubble phases.
    let log = Log::new(RefCell::new(Vec::new()));
    {
        let log = Rc::clone(&log);
        document
            .add_event_listener(div, "a", AddEventListenerOptions::capture(), move |event| {
                log.borrow_mut().push("div-capture".to_string());
                event.stop_propagation();
            })
            .unwrap();
    }
    document
        .add_event_listener(
            div,
            "a",
            AddEventListenerOptions::default(),
            record(&log, "div-bubble"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "a",
            AddEventListenerOptions::capture(),
            record(&log, "target-capture"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "a",
            AddEventListenerOptions::default(),
            record(&log, "target-bubble"),
        )
        .unwrap();
    let mut event = Event::new(
        "a",
        EventInit {
            bubbles: true,
            cancelable: false,
            composed: false,
        },
    );
    document.dispatch_event(span, &mut event).unwrap();
    assert_eq!(*log.borrow(), vec!["div-capture"]);

    // stopPropagation on the target keeps other target listeners but stops
    // ancestors during bubbling.
    let log = Log::new(RefCell::new(Vec::new()));
    {
        let log = Rc::clone(&log);
        document
            .add_event_listener(
                span,
                "b",
                AddEventListenerOptions::capture(),
                move |event| {
                    log.borrow_mut().push("target-capture".to_string());
                    event.stop_propagation();
                },
            )
            .unwrap();
    }
    document
        .add_event_listener(
            span,
            "b",
            AddEventListenerOptions::default(),
            record(&log, "target-bubble"),
        )
        .unwrap();
    document
        .add_event_listener(
            div,
            "b",
            AddEventListenerOptions::default(),
            record(&log, "div-bubble"),
        )
        .unwrap();
    document
        .add_event_listener(
            div,
            "b",
            AddEventListenerOptions::capture(),
            record(&log, "div-capture"),
        )
        .unwrap();
    let mut event = Event::new(
        "b",
        EventInit {
            bubbles: true,
            cancelable: false,
            composed: false,
        },
    );
    document.dispatch_event(span, &mut event).unwrap();
    assert_eq!(
        *log.borrow(),
        vec!["div-capture", "target-capture", "target-bubble"]
    );

    // stopImmediatePropagation prevents remaining listeners at the same node
    // and all later phases.
    let log = Log::new(RefCell::new(Vec::new()));
    {
        let log = Rc::clone(&log);
        document
            .add_event_listener(
                span,
                "c",
                AddEventListenerOptions::capture(),
                move |event| {
                    log.borrow_mut().push("target-first".to_string());
                    event.stop_immediate_propagation();
                },
            )
            .unwrap();
    }
    document
        .add_event_listener(
            span,
            "c",
            AddEventListenerOptions::capture(),
            record(&log, "target-second"),
        )
        .unwrap();
    document
        .add_event_listener(
            span,
            "c",
            AddEventListenerOptions::default(),
            record(&log, "target-bubble"),
        )
        .unwrap();
    document
        .add_event_listener(
            div,
            "c",
            AddEventListenerOptions::default(),
            record(&log, "div-bubble"),
        )
        .unwrap();
    let mut event = Event::new(
        "c",
        EventInit {
            bubbles: true,
            cancelable: false,
            composed: false,
        },
    );
    document.dispatch_event(span, &mut event).unwrap();
    assert_eq!(*log.borrow(), vec!["target-first"]);
}

#[test]
fn should_handle_prevent_default_cancelable_passive_and_non_cancelable_events() {
    let mut document = Document::new();
    let root = document.root();
    let div = element(&mut document, "div");
    document.append_child(root, div).unwrap();

    let should_cancel = Rc::new(RefCell::new(true));
    {
        let should_cancel = Rc::clone(&should_cancel);
        document
            .add_event_listener(
                div,
                "cancel",
                AddEventListenerOptions::default(),
                move |event| {
                    if *should_cancel.borrow() {
                        event.prevent_default();
                    }
                },
            )
            .unwrap();
    }
    let mut event = Event::new(
        "cancel",
        EventInit {
            bubbles: true,
            cancelable: true,
            composed: false,
        },
    );
    assert!(!(document.dispatch_event(div, &mut event).unwrap()));
    assert!(event.default_prevented());

    // Non-cancelable events ignore preventDefault.
    *should_cancel.borrow_mut() = true;
    let mut event = Event::new(
        "cancel",
        EventInit {
            bubbles: true,
            cancelable: false,
            composed: false,
        },
    );
    assert!(document.dispatch_event(div, &mut event).unwrap());
    assert!(!event.default_prevented());

    // Passive listeners cannot cancel.
    let passive = AddEventListenerOptions {
        capture: false,
        once: false,
        passive: true,
    };
    document
        .add_event_listener(div, "passive", passive, |event| event.prevent_default())
        .unwrap();
    let mut event = Event::new(
        "passive",
        EventInit {
            bubbles: true,
            cancelable: true,
            composed: false,
        },
    );
    assert!(document.dispatch_event(div, &mut event).unwrap());
    assert!(!event.default_prevented());
}

#[test]
fn should_support_once_removal_and_listener_ids() {
    let mut document = Document::new();
    let root = document.root();
    let div = element(&mut document, "div");
    document.append_child(root, div).unwrap();
    let log = Log::new(RefCell::new(Vec::new()));
    let once_options = AddEventListenerOptions {
        capture: false,
        once: true,
        passive: false,
    };
    document
        .add_event_listener(div, "once", once_options, record(&log, "once"))
        .unwrap();
    let removable = document
        .add_event_listener(
            div,
            "click",
            AddEventListenerOptions::default(),
            record(&log, "remove-me"),
        )
        .unwrap();
    document
        .add_event_listener(
            div,
            "click",
            AddEventListenerOptions::default(),
            record(&log, "stay"),
        )
        .unwrap();

    let mut event = Event::new("once", EventInit::default());
    document.dispatch_event(div, &mut event).unwrap();
    document.dispatch_event(div, &mut event).unwrap();
    assert_eq!(*log.borrow(), vec!["once"]);

    document
        .remove_event_listener(div, "click", removable)
        .unwrap();
    // Removing an absent listener is a no-op.
    document.remove_event_listener(div, "click", 9_999).unwrap();
    let mut click = Event::new("click", EventInit::default());
    document.dispatch_event(div, &mut click).unwrap();
    document.dispatch_event(div, &mut click).unwrap();
    assert_eq!(*log.borrow(), vec!["once", "stay", "stay"]);
}

#[test]
fn should_validate_event_targets_and_allow_sequential_dispatch() {
    let mut document = Document::new();
    let other = Document::new();
    let div = element(&mut document, "div");
    document.append_child(document.root(), div).unwrap();
    let foreign = other.root();
    let mut event = Event::new("e", EventInit::default());
    assert_eq!(
        document.dispatch_event(foreign, &mut event),
        Err(DomError::ForeignNode)
    );
    assert!(document.dispatch_event(div, &mut event).unwrap());
    assert_eq!(event.target(), Some(div));
    // The same event can be dispatched again.
    assert!(document.dispatch_event(div, &mut event).unwrap());
    assert_eq!(
        document
            .add_event_listener(foreign, "x", Default::default(), |_| {})
            .err(),
        Some(DomError::ForeignNode)
    );
    assert_eq!(
        document.remove_event_listener(foreign, "x", 1),
        Err(DomError::ForeignNode)
    );
    let detached = element(&mut document, "span");
    assert!(document.dispatch_event(detached, &mut event).unwrap());
    assert_eq!(EventPhase::AtTarget.as_u16(), 2);
    assert_eq!(Event::new("x", EventInit::default()).event_type(), "x");
    assert!(!(Event::new("x", EventInit::default()).bubbles()));
    assert!(!(Event::new("x", EventInit::default()).cancelable()));
    assert!(!(Event::new("x", EventInit::default()).composed()));
}
