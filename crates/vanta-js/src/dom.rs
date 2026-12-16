//! DOM bindings and event dispatch over the Phase 2 DOM.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_css::{MatchContext, matches_selector_list, parse_selector_list};
use vanta_dom::{Document, DomError, Namespace, NodeId, NodeType};
use vanta_html::{FragmentContext, HtmlMutationError, ParseOptions};

use crate::error::JsError;
use crate::runtime::Runtime;
use crate::value::{
    HostObject, NativeFn, ObjRef, Object, ObjectKind, Property, PropertyKind, Value,
};

/// State of a JavaScript Event object.
pub struct EventData {
    pub(crate) type_name: String,
    pub(crate) bubbles: bool,
    pub(crate) cancelable: bool,
    pub(crate) target: Option<NodeId>,
    pub(crate) current_target: Option<NodeId>,
    pub(crate) event_phase: u16,
    pub(crate) canceled: bool,
    pub(crate) stop_propagation: bool,
    pub(crate) stop_immediate: bool,
    pub(crate) dispatching: bool,
    pub(crate) in_passive: bool,
}

/// A registered JavaScript event listener.
#[derive(Clone)]
pub(crate) struct ListenerEntry {
    pub(crate) id: u64,
    pub(crate) capture: bool,
    pub(crate) once: bool,
    pub(crate) passive: bool,
    pub(crate) callback: Value,
}

/// Inline style properties exposed through `element.style`.
const STYLE_PROPERTIES: &[(&str, &str)] = &[
    ("color", "color"),
    ("backgroundColor", "background-color"),
    ("width", "width"),
    ("height", "height"),
    ("display", "display"),
    ("fontSize", "font-size"),
    ("fontWeight", "font-weight"),
    ("fontFamily", "font-family"),
    ("margin", "margin"),
    ("padding", "padding"),
    ("border", "border"),
    ("textAlign", "text-align"),
    ("position", "position"),
    ("top", "top"),
    ("left", "left"),
    ("opacity", "opacity"),
];

fn dom_error(rt: &mut Runtime, error: DomError) -> JsError {
    rt.type_error(format!("DOM error: {error}"))
}

fn selector_error(rt: &mut Runtime, selector: &str, error: &str) -> JsError {
    rt.syntax_error(format!("'{selector}' is not a valid selector ({error})"))
}

/// Installs Node/Document/Event prototype methods and accessors.
pub(crate) fn init_prototypes(rt: &mut Runtime) {
    install_event_proto(rt);
    install_node_proto(rt);
    install_document_proto(rt);
}

fn method_value(rt: &Runtime, name: &str, length: usize, func: NativeFn) -> Value {
    rt.make_native_function(name, length, func)
}

fn define_method(rt: &Runtime, target: &ObjRef, name: &str, length: usize, func: NativeFn) {
    let value = method_value(rt, name, length, func);
    target
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_accessor(
    rt: &Runtime,
    target: &ObjRef,
    name: &str,
    getter: Option<NativeFn>,
    setter: Option<NativeFn>,
) {
    let get = getter.map(|func| method_value(rt, &format!("get {name}"), 0, func));
    let set = setter.map(|func| method_value(rt, &format!("set {name}"), 1, func));
    target
        .borrow_mut()
        .define_property(name, Property::accessor(get, set, true));
}

fn extract_node(rt: &mut Runtime, value: &Value) -> Result<NodeId, JsError> {
    if let Value::Object(object) = value {
        let borrow = object.borrow();
        if let ObjectKind::Host(HostObject::Node(id)) = borrow.kind {
            return Ok(id);
        }
    }
    Err(rt.type_error("value is not a Node"))
}

fn extract_event(value: &Value) -> Option<Rc<RefCell<EventData>>> {
    if let Value::Object(object) = value {
        let borrow = object.borrow();
        if let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind {
            return Some(data.clone());
        }
    }
    None
}

fn extract_document_id(value: &Value) -> Option<u32> {
    if let Value::Object(object) = value {
        let borrow = object.borrow();
        if let ObjectKind::Host(HostObject::Document { document_id }) = borrow.kind {
            return Some(document_id);
        }
    }
    None
}

fn text_from_value(rt: &mut Runtime, doc: &mut Document, value: &Value) -> Result<String, JsError> {
    rt.js_to_string(doc, value)
}

fn html_mutation_error(rt: &mut Runtime, error: HtmlMutationError) -> JsError {
    match error {
        HtmlMutationError::Dom(error) => dom_error(rt, error),
        HtmlMutationError::ParseFailure { errors, .. } => rt.type_error(format!(
            "HTML fragment parsing failed with {} diagnostic(s)",
            errors.len()
        )),
    }
}

fn camel_to_data(key: &str) -> String {
    let mut out = String::from("data-");
    for ch in key.chars() {
        if ch.is_ascii_uppercase() {
            out.push('-');
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn data_to_camel(name: &str) -> Option<String> {
    let rest = name.strip_prefix("data-")?;
    let mut out = String::new();
    let mut upper = false;
    for ch in rest.chars() {
        if ch == '-' {
            upper = true;
        } else if upper {
            out.extend(ch.to_uppercase());
            upper = false;
        } else {
            out.push(ch);
        }
    }
    Some(out)
}

fn define_dataset_accessor(
    rt: &mut Runtime,
    id: NodeId,
    object: &ObjRef,
    key: &str,
    attribute: &str,
) {
    let getter: NativeFn = {
        let attribute = attribute.to_string();
        Rc::new(move |rt, doc, _this, _args| {
            match doc
                .get_attribute(id, &attribute)
                .map_err(|e| dom_error(rt, e))?
            {
                Some(value) => Ok(Value::string(value)),
                None => Ok(Value::Undefined),
            }
        })
    };
    let setter: NativeFn = {
        let attribute = attribute.to_string();
        Rc::new(move |rt, doc, _this, args| {
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            doc.set_attribute(id, &attribute, text)
                .map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        })
    };
    let get = rt.make_native_function(&format!("get {key}"), 0, getter);
    let set = rt.make_native_function(&format!("set {key}"), 1, setter);
    object
        .borrow_mut()
        .define_property(key, Property::accessor(Some(get), Some(set), true));
}

fn sync_dataset(rt: &mut Runtime, doc: &mut Document, id: NodeId) -> Result<(), JsError> {
    let node = node_wrapper_rc(rt, id);
    let dataset = {
        let borrow = node.borrow();
        match borrow.own_property("__vanta_dataset") {
            Some(Property {
                kind:
                    PropertyKind::Data {
                        value: Value::Object(object),
                        ..
                    },
                ..
            }) => Some(object.clone()),
            _ => None,
        }
    };
    let Some(object) = dataset else {
        return Ok(());
    };
    let pending: Vec<(String, Value)> = object
        .borrow()
        .properties
        .iter()
        .filter_map(|(key, property)| {
            if key.starts_with("__") {
                return None;
            }
            match &property.kind {
                PropertyKind::Data { value, .. } => Some((key.clone(), value.clone())),
                PropertyKind::Accessor { .. } => None,
            }
        })
        .collect();
    for (key, value) in pending {
        let attribute = camel_to_data(&key);
        let text = rt.js_to_string(doc, &value)?;
        doc.set_attribute(id, &attribute, text)
            .map_err(|e| dom_error(rt, e))?;
        object.borrow_mut().remove_own(&key);
        define_dataset_accessor(rt, id, &object, &key, &attribute);
    }
    Ok(())
}

fn refresh_dataset_accessors(
    rt: &mut Runtime,
    doc: &Document,
    id: NodeId,
    object: &ObjRef,
) -> Result<(), JsError> {
    let names = doc.attribute_names(id).map_err(|e| dom_error(rt, e))?;
    for name in names {
        let Some(key) = data_to_camel(&name) else {
            continue;
        };
        let exists = object.borrow().own_property(&key).is_some();
        if !exists {
            define_dataset_accessor(rt, id, object, &key, &name);
        }
    }
    Ok(())
}

fn dataset_wrapper(rt: &mut Runtime, doc: &mut Document, id: NodeId) -> Result<ObjRef, JsError> {
    sync_dataset(rt, doc, id)?;
    let node = node_wrapper_rc(rt, id);
    let existing = {
        let borrow = node.borrow();
        match borrow.own_property("__vanta_dataset") {
            Some(Property {
                kind:
                    PropertyKind::Data {
                        value: Value::Object(object),
                        ..
                    },
                ..
            }) => Some(object.clone()),
            _ => None,
        }
    };
    let object = if let Some(object) = existing {
        object
    } else {
        let mut object = Object::new(Some(rt.intrinsics.object_proto.clone()));
        object.class = "DOMStringMap".to_string();
        let object = Rc::new(RefCell::new(object));
        node.borrow_mut().define_property(
            "__vanta_dataset",
            Property::data_with(Value::Object(object.clone()), true, false, true),
        );
        object
    };
    refresh_dataset_accessors(rt, doc, id, &object)?;
    Ok(object)
}

fn node_hidden_property(rt: &mut Runtime, id: NodeId, key: &str) -> Option<Value> {
    let wrapper = node_wrapper_rc(rt, id);
    let borrow = wrapper.borrow();
    match borrow.own_property(key) {
        Some(Property {
            kind: PropertyKind::Data { value, .. },
            ..
        }) => Some(value.clone()),
        _ => None,
    }
}

fn set_node_hidden_property(rt: &mut Runtime, id: NodeId, key: &str, value: Value) {
    let wrapper = node_wrapper_rc(rt, id);
    wrapper
        .borrow_mut()
        .define_property(key, Property::data_with(value, true, false, true));
}

fn element_tag_name(doc: &Document, id: NodeId) -> String {
    doc.element(id)
        .map(|element| element.local_name().to_ascii_lowercase())
        .unwrap_or_default()
}

fn find_ancestor_form(doc: &Document, id: NodeId) -> Option<NodeId> {
    let mut current = doc.parent(id);
    while let Some(node) = current {
        if doc.is_element_named(node, Namespace::Html, "form") {
            return Some(node);
        }
        current = doc.parent(node);
    }
    None
}

fn is_form_control(doc: &Document, id: NodeId) -> bool {
    let tag = element_tag_name(doc, id);
    matches!(
        tag.as_str(),
        "input" | "select" | "textarea" | "button" | "fieldset" | "output"
    )
}

fn form_controls(doc: &Document, form: NodeId) -> Vec<NodeId> {
    doc.descendants(form)
        .filter(|node| is_form_control(doc, *node))
        .collect()
}

fn read_control_value(rt: &mut Runtime, doc: &Document, id: NodeId) -> Result<Value, JsError> {
    if let Some(value) = node_hidden_property(rt, id, "__vanta_value") {
        return Ok(value);
    }
    let tag = element_tag_name(doc, id);
    let value = match tag.as_str() {
        "textarea" => doc.text_content(id).ok().flatten().unwrap_or_default(),
        "select" => {
            let mut selected = None;
            let mut first = None;
            for node in doc.descendants(id) {
                if doc.is_element_named(node, Namespace::Html, "option") {
                    if first.is_none() {
                        first = Some(node);
                    }
                    let is_selected = node_hidden_property(rt, node, "__vanta_selected")
                        .map(|value| value.truthy())
                        .unwrap_or_else(|| {
                            doc.get_attribute(node, "selected").ok().flatten().is_some()
                        });
                    if is_selected {
                        selected = Some(node);
                        break;
                    }
                }
            }
            match selected.or(first) {
                Some(option) => doc
                    .get_attribute(option, "value")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| doc.text_content(option).ok().flatten().unwrap_or_default()),
                None => String::new(),
            }
        }
        "option" => doc
            .get_attribute(id, "value")
            .ok()
            .flatten()
            .unwrap_or_else(|| doc.text_content(id).ok().flatten().unwrap_or_default()),
        _ => doc
            .get_attribute(id, "value")
            .ok()
            .flatten()
            .unwrap_or_default(),
    };
    Ok(Value::string(value))
}

fn read_checked(rt: &mut Runtime, doc: &Document, id: NodeId) -> bool {
    if let Some(value) = node_hidden_property(rt, id, "__vanta_checked") {
        return value.truthy();
    }
    doc.get_attribute(id, "checked").ok().flatten().is_some()
}

fn read_selected(rt: &mut Runtime, doc: &Document, id: NodeId) -> bool {
    if let Some(value) = node_hidden_property(rt, id, "__vanta_selected") {
        return value.truthy();
    }
    doc.get_attribute(id, "selected").ok().flatten().is_some()
}

fn input_type(doc: &Document, id: NodeId) -> Option<String> {
    if !doc.is_element_named(id, Namespace::Html, "input") {
        return None;
    }
    Some(
        doc.get_attribute(id, "type")
            .ok()
            .flatten()
            .unwrap_or_else(|| "text".to_string())
            .to_ascii_lowercase(),
    )
}

fn radio_scope(doc: &Document, id: NodeId) -> NodeId {
    find_ancestor_form(doc, id).unwrap_or_else(|| doc.root())
}

fn set_radio_group(rt: &mut Runtime, doc: &Document, target: NodeId, checked: bool) {
    if checked
        && let Some(name) = doc
            .get_attribute(target, "name")
            .ok()
            .flatten()
            .filter(|name| !name.is_empty())
    {
        let scope = radio_scope(doc, target);
        let siblings: Vec<NodeId> = doc
            .descendants(scope)
            .filter(|node| {
                *node != target
                    && input_type(doc, *node).as_deref() == Some("radio")
                    && doc.get_attribute(*node, "name").ok().flatten().as_deref()
                        == Some(name.as_str())
            })
            .collect();
        for sibling in siblings {
            set_node_hidden_property(rt, sibling, "__vanta_checked", Value::Bool(false));
        }
    }
    set_node_hidden_property(rt, target, "__vanta_checked", Value::Bool(checked));
}

fn submit_control_form(doc: &Document, id: NodeId) -> Option<NodeId> {
    let tag = element_tag_name(doc, id);
    let is_submit = match tag.as_str() {
        "button" => {
            let kind = doc
                .get_attribute(id, "type")
                .ok()
                .flatten()
                .unwrap_or_else(|| "submit".to_string())
                .to_ascii_lowercase();
            kind.is_empty() || kind == "submit"
        }
        "input" => doc
            .get_attribute(id, "type")
            .ok()
            .flatten()
            .is_some_and(|kind| {
                kind.eq_ignore_ascii_case("submit") || kind.eq_ignore_ascii_case("image")
            }),
        _ => false,
    };
    if is_submit {
        find_ancestor_form(doc, id)
    } else {
        None
    }
}

fn dispatch_submit(rt: &mut Runtime, doc: &mut Document, form: NodeId) -> Result<bool, JsError> {
    let not_canceled = rt.dispatch_event(doc, form, "submit", true, true)?;
    if not_canceled {
        let value = Value::Object(node_wrapper_rc(rt, form));
        let document = rt.document_object(doc);
        document.borrow_mut().define_property(
            "__vanta_pending_submit_form",
            Property::data_with(value, true, false, true),
        );
    }
    Ok(not_canceled)
}

fn set_active_element(rt: &mut Runtime, doc: &Document, value: Value) {
    let document = rt.document_object(doc);
    document.borrow_mut().define_property(
        "__vanta_active_element",
        Property::data_with(value, true, false, true),
    );
}

fn parse_listener_options(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
) -> Result<(bool, bool, bool), JsError> {
    match value {
        Value::Undefined | Value::Null => Ok((false, false, false)),
        Value::Bool(capture) => Ok((*capture, false, false)),
        Value::Object(_) => {
            let capture = rt.get_property(doc, value, "capture")?.truthy();
            let once = rt.get_property(doc, value, "once")?.truthy();
            let passive = rt.get_property(doc, value, "passive")?.truthy();
            Ok((capture, once, passive))
        }
        other => Ok((other.truthy(), false, false)),
    }
}

/// Creates a JavaScript Event object backed by the shared Event prototype.
pub(crate) fn new_event_object(
    rt: &Runtime,
    type_name: String,
    bubbles: bool,
    cancelable: bool,
) -> ObjRef {
    new_event_object_with_proto(
        rt,
        rt.intrinsics.event_proto.clone(),
        "Event",
        type_name,
        bubbles,
        cancelable,
    )
}

fn new_event_object_with_proto(
    _rt: &Runtime,
    proto: ObjRef,
    class: &str,
    type_name: String,
    bubbles: bool,
    cancelable: bool,
) -> ObjRef {
    let mut object = Object::new(Some(proto));
    object.class = class.to_string();
    object.kind = ObjectKind::Host(HostObject::Event(Rc::new(RefCell::new(EventData {
        type_name,
        bubbles,
        cancelable,
        target: None,
        current_target: None,
        event_phase: 0,
        canceled: false,
        stop_propagation: false,
        stop_immediate: false,
        dispatching: false,
        in_passive: false,
    }))));
    Rc::new(RefCell::new(object))
}

fn install_event_proto(rt: &mut Runtime) {
    let proto = rt.intrinsics.event_proto.clone();
    define_accessor(
        rt,
        &proto,
        "type",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let borrow = object.borrow();
            if let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind {
                Ok(Value::string(data.borrow().type_name.clone()))
            } else {
                Err(rt.type_error("Illegal invocation"))
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "bubbles",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            event_flag(&object, |data| data.bubbles, rt)
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "cancelable",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            event_flag(&object, |data| data.cancelable, rt)
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "defaultPrevented",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            event_flag(&object, |data| data.canceled, rt)
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "eventPhase",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let borrow = object.borrow();
            let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
                return Err(rt.type_error("Illegal invocation"));
            };
            let phase = data.borrow().event_phase;
            Ok(Value::Number(f64::from(phase)))
        })),
        None,
    );
    let proto_clone = proto.clone();
    define_accessor(
        rt,
        &proto_clone,
        "target",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let target = {
                let borrow = object.borrow();
                let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
                    return Err(rt.type_error("Illegal invocation"));
                };
                data.borrow().target
            };
            match target {
                Some(id) => Ok(Value::Object(node_wrapper_rc(rt, id))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "currentTarget",
        Some(Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let target = {
                let borrow = object.borrow();
                let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
                    return Err(rt.type_error("Illegal invocation"));
                };
                data.borrow().current_target
            };
            match target {
                Some(id) => Ok(Value::Object(node_wrapper_rc(rt, id))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_method(
        rt,
        &proto,
        "preventDefault",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let borrow = object.borrow();
            let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
                return Err(rt.type_error("Illegal invocation"));
            };
            let mut data = data.borrow_mut();
            if data.cancelable && !data.in_passive {
                data.canceled = true;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "stopPropagation",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let borrow = object.borrow();
            let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
                return Err(rt.type_error("Illegal invocation"));
            };
            data.borrow_mut().stop_propagation = true;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "stopImmediatePropagation",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let object = this
                .as_object()
                .cloned()
                .ok_or_else(|| rt.type_error("Illegal invocation"))?;
            let borrow = object.borrow();
            let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
                return Err(rt.type_error("Illegal invocation"));
            };
            let mut data = data.borrow_mut();
            data.stop_propagation = true;
            data.stop_immediate = true;
            Ok(Value::Undefined)
        }),
    );
    install_event_subclasses(rt, &proto);
}

fn event_option_bool(
    rt: &mut Runtime,
    doc: &mut Document,
    options: &Value,
    key: &str,
) -> Result<bool, JsError> {
    if options.is_object() {
        Ok(rt.get_property(doc, options, key)?.truthy())
    } else {
        Ok(false)
    }
}

fn event_option_number(
    rt: &mut Runtime,
    doc: &mut Document,
    options: &Value,
    key: &str,
) -> Result<f64, JsError> {
    if options.is_object() {
        let value = rt.get_property(doc, options, key)?;
        let number = rt.js_to_number(doc, &value)?;
        Ok(if number.is_finite() { number } else { 0.0 })
    } else {
        Ok(0.0)
    }
}

fn event_option_string(
    rt: &mut Runtime,
    doc: &mut Document,
    options: &Value,
    key: &str,
) -> Result<String, JsError> {
    if options.is_object() {
        let value = rt.get_property(doc, options, key)?;
        if value.is_undefined() {
            Ok(String::new())
        } else {
            rt.js_to_string(doc, &value)
        }
    } else {
        Ok(String::new())
    }
}

fn install_event_subclasses(rt: &mut Runtime, event_proto: &ObjRef) {
    for (name, length, is_keyboard) in [("MouseEvent", 1, false), ("KeyboardEvent", 1, true)] {
        let proto = Rc::new(RefCell::new(Object::new(Some(event_proto.clone()))));
        proto.borrow_mut().class = name.to_string();
        let ctor_proto = proto.clone();
        let ctor_name = name.to_string();
        let ctor: NativeFn = Rc::new(move |rt, doc, _this, args| {
            let type_value = args.first().cloned().unwrap_or(Value::Undefined);
            let type_name = rt.js_to_string(doc, &type_value)?;
            let options = args.get(1).cloned().unwrap_or(Value::Undefined);
            let mut bubbles = false;
            let mut cancelable = false;
            if options.is_object() {
                bubbles = rt.get_property(doc, &options, "bubbles")?.truthy();
                cancelable = rt.get_property(doc, &options, "cancelable")?.truthy();
            }
            let object = new_event_object_with_proto(
                rt,
                ctor_proto.clone(),
                &ctor_name,
                type_name,
                bubbles,
                cancelable,
            );
            if is_keyboard {
                let key = event_option_string(rt, doc, &options, "key")?;
                let code = event_option_string(rt, doc, &options, "code")?;
                let alt = event_option_bool(rt, doc, &options, "altKey")?;
                let ctrl = event_option_bool(rt, doc, &options, "ctrlKey")?;
                let shift = event_option_bool(rt, doc, &options, "shiftKey")?;
                let meta = event_option_bool(rt, doc, &options, "metaKey")?;
                let repeat = event_option_bool(rt, doc, &options, "repeat")?;
                let key_code = event_option_number(rt, doc, &options, "keyCode")?;
                let which = event_option_number(rt, doc, &options, "which")?;
                let mut borrow = object.borrow_mut();
                borrow.set_data("key", Value::string(key));
                borrow.set_data("code", Value::string(code));
                borrow.set_data("altKey", Value::Bool(alt));
                borrow.set_data("ctrlKey", Value::Bool(ctrl));
                borrow.set_data("shiftKey", Value::Bool(shift));
                borrow.set_data("metaKey", Value::Bool(meta));
                borrow.set_data("repeat", Value::Bool(repeat));
                borrow.set_data("keyCode", Value::Number(key_code));
                borrow.set_data("which", Value::Number(which));
            } else {
                let client_x = event_option_number(rt, doc, &options, "clientX")?;
                let client_y = event_option_number(rt, doc, &options, "clientY")?;
                let screen_x = event_option_number(rt, doc, &options, "screenX")?;
                let screen_y = event_option_number(rt, doc, &options, "screenY")?;
                let button = event_option_number(rt, doc, &options, "button")?;
                let buttons = event_option_number(rt, doc, &options, "buttons")?;
                let alt = event_option_bool(rt, doc, &options, "altKey")?;
                let ctrl = event_option_bool(rt, doc, &options, "ctrlKey")?;
                let shift = event_option_bool(rt, doc, &options, "shiftKey")?;
                let meta = event_option_bool(rt, doc, &options, "metaKey")?;
                let related = if options.is_object() {
                    rt.get_property(doc, &options, "relatedTarget")?
                } else {
                    Value::Null
                };
                let mut borrow = object.borrow_mut();
                borrow.set_data("clientX", Value::Number(client_x));
                borrow.set_data("clientY", Value::Number(client_y));
                borrow.set_data("screenX", Value::Number(screen_x));
                borrow.set_data("screenY", Value::Number(screen_y));
                borrow.set_data("button", Value::Number(button));
                borrow.set_data("buttons", Value::Number(buttons));
                borrow.set_data("altKey", Value::Bool(alt));
                borrow.set_data("ctrlKey", Value::Bool(ctrl));
                borrow.set_data("shiftKey", Value::Bool(shift));
                borrow.set_data("metaKey", Value::Bool(meta));
                borrow.set_data("relatedTarget", related);
            }
            Ok(Value::Object(object))
        });
        let constructor = rt.make_native_function(name, length, ctor);
        if let Value::Object(object) = &constructor {
            object.borrow_mut().define_property(
                "prototype",
                Property::data_with(Value::Object(proto.clone()), false, false, false),
            );
        }
        proto.borrow_mut().define_property(
            "constructor",
            Property::data_with(constructor.clone(), true, false, true),
        );
        rt.global
            .borrow_mut()
            .define_property(name, Property::data_with(constructor, true, false, true));
    }
}

fn event_flag(
    object: &ObjRef,
    flag: impl Fn(&EventData) -> bool,
    rt: &mut Runtime,
) -> Result<Value, JsError> {
    let borrow = object.borrow();
    let ObjectKind::Host(HostObject::Event(data)) = &borrow.kind else {
        return Err(rt.type_error("Illegal invocation"));
    };
    let value = flag(&data.borrow());
    Ok(Value::Bool(value))
}

#[derive(Clone)]
enum LiveQuery {
    ClassTokens(Vec<String>),
    TagName(String),
    Children,
    ChildNodes,
}

fn live_nodes(doc: &Document, root: NodeId, query: &LiveQuery) -> Vec<NodeId> {
    match query {
        LiveQuery::ClassTokens(tokens) => {
            if tokens.is_empty() {
                return Vec::new();
            }
            doc.descendants(root)
                .filter(|node| {
                    doc.element_node(*node).is_some_and(|element| {
                        let class = element.get_attribute("class").unwrap_or_default();
                        tokens
                            .iter()
                            .all(|token| class.split_whitespace().any(|name| name == token))
                    })
                })
                .collect()
        }
        LiveQuery::TagName(wanted) => doc
            .descendants(root)
            .filter(|node| {
                doc.element_node(*node).is_some_and(|element| {
                    wanted == "*" || element.local_name().eq_ignore_ascii_case(wanted)
                })
            })
            .collect(),
        LiveQuery::Children => doc.element_children(root).collect(),
        LiveQuery::ChildNodes => doc.children(root).collect(),
    }
}

fn live_collection(rt: &mut Runtime, root: NodeId, query: LiveQuery, class: &'static str) -> Value {
    let query = Rc::new(query);
    let target = rt.new_object();
    target.borrow_mut().class = class.to_string();

    let item_query = query.clone();
    let item: NativeFn = Rc::new(move |rt, doc, _this, args| {
        let index_value = args.first().cloned().unwrap_or(Value::Undefined);
        let number = rt.js_to_number(doc, &index_value)?;
        if !number.is_finite() || number < 0.0 {
            return Ok(Value::Null);
        }
        let nodes = live_nodes(doc, root, &item_query);
        Ok(nodes
            .get(number.trunc() as usize)
            .map_or(Value::Null, |node| {
                Value::Object(node_wrapper_rc(rt, *node))
            }))
    });
    let item_value = rt.make_native_function("item", 1, item);
    target
        .borrow_mut()
        .define_property("item", Property::data_with(item_value, true, false, true));

    if class == "HTMLCollection" {
        let named_query = query.clone();
        let named: NativeFn = Rc::new(move |rt, doc, _this, args| {
            let name_value = args.first().cloned().unwrap_or(Value::Undefined);
            let name = rt.js_to_string(doc, &name_value)?;
            let nodes = live_nodes(doc, root, &named_query);
            let by_id = nodes.iter().copied().find(|node| {
                doc.element_node(*node).is_some_and(|element| {
                    element.get_attribute("id").as_deref() == Some(name.as_str())
                })
            });
            let found = by_id.or_else(|| {
                nodes.iter().copied().find(|node| {
                    doc.element_node(*node).is_some_and(|element| {
                        element.get_attribute("name").as_deref() == Some(name.as_str())
                    })
                })
            });
            Ok(found.map_or(Value::Null, |node| Value::Object(node_wrapper_rc(rt, node))))
        });
        let named_value = rt.make_native_function("namedItem", 1, named);
        target.borrow_mut().define_property(
            "namedItem",
            Property::data_with(named_value, true, false, true),
        );
    }

    let each_query = query.clone();
    let for_each: NativeFn = Rc::new(move |rt, doc, this, args| {
        let callback = args.first().cloned().unwrap_or(Value::Undefined);
        if !callback.is_callable() {
            return Err(rt.type_error("forEach callback is not a function"));
        }
        let nodes = live_nodes(doc, root, &each_query);
        for (index, node) in nodes.iter().enumerate() {
            let value = Value::Object(node_wrapper_rc(rt, *node));
            rt.call_value(
                doc,
                &callback,
                Value::Undefined,
                &[value, Value::Number(index as f64), this.clone()],
            )?;
        }
        Ok(Value::Undefined)
    });
    let for_each_value = rt.make_native_function("forEach", 1, for_each);
    target.borrow_mut().define_property(
        "forEach",
        Property::data_with(for_each_value, true, false, true),
    );

    let iter_query = query.clone();
    let iterator: NativeFn = Rc::new(move |rt, doc, _this, _args| {
        let items: Vec<Value> = live_nodes(doc, root, &iter_query)
            .into_iter()
            .map(|node| Value::Object(node_wrapper_rc(rt, node)))
            .collect();
        Ok(rt.make_iterator_value(items))
    });
    let iterator_value = rt.make_native_function("@@iterator", 0, iterator);
    target.borrow_mut().define_property(
        "@@iterator",
        Property::data_with(iterator_value, true, false, true),
    );

    let get_query = query;
    let get_trap: NativeFn = Rc::new(move |rt, doc, _this, args| {
        let key_value = args.get(1).cloned().unwrap_or(Value::Undefined);
        let key = rt.js_to_string(doc, &key_value)?;
        if key == "length" {
            let length = live_nodes(doc, root, &get_query).len();
            return Ok(Value::Number(length as f64));
        }
        if let Ok(index) = key.parse::<usize>() {
            let nodes = live_nodes(doc, root, &get_query);
            if let Some(node) = nodes.get(index) {
                return Ok(Value::Object(node_wrapper_rc(rt, *node)));
            }
        }
        Ok(Value::Undefined)
    });
    let get_value = rt.make_native_function("get", 2, get_trap);
    let mut handler = Object::new(Some(rt.object_proto()));
    handler.set_data("get", get_value);
    let mut proxy = Object::new(Some(rt.object_proto()));
    proxy.class = class.to_string();
    proxy.kind = ObjectKind::Proxy {
        target,
        handler: Rc::new(RefCell::new(handler)),
    };
    Value::Object(Rc::new(RefCell::new(proxy)))
}

fn install_node_proto(rt: &mut Runtime) {
    let proto = rt.intrinsics.node_proto.clone();
    define_accessor(
        rt,
        &proto,
        "nodeType",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let node = doc
                .node(id)
                .ok_or_else(|| rt.type_error("node is not in this document"))?;
            Ok(Value::Number(f64::from(node.node_type_value())))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "nodeName",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let node = doc
                .node(id)
                .ok_or_else(|| rt.type_error("node is not in this document"))?;
            Ok(Value::string(node.node_name()))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "tagName",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.element_node(id) {
                Some(element) => Ok(Value::string(element.tag_name())),
                None => Ok(Value::Undefined),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "textContent",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.text_content(id).map_err(|e| dom_error(rt, e))? {
                Some(text) => Ok(Value::string(text)),
                None => Ok(Value::Null),
            }
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = if value.is_null() || value.is_undefined() {
                None
            } else {
                Some(text_from_value(rt, doc, &value)?)
            };
            doc.set_text_content(id, text.as_deref())
                .map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "id",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let value = doc
                .get_attribute(id, "id")
                .map_err(|e| dom_error(rt, e))?
                .unwrap_or_default();
            Ok(Value::string(value))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            doc.set_attribute(id, "id", text)
                .map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "className",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let value = doc
                .get_attribute(id, "class")
                .map_err(|e| dom_error(rt, e))?
                .unwrap_or_default();
            Ok(Value::string(value))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            if text.is_empty() {
                doc.remove_attribute(id, "class")
                    .map_err(|e| dom_error(rt, e))?;
            } else {
                doc.set_attribute(id, "class", text)
                    .map_err(|e| dom_error(rt, e))?;
            }
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "parentNode",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.parent(id) {
                Some(parent) => Ok(Value::Object(node_wrapper_rc(rt, parent))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "parentElement",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc
                .parent(id)
                .filter(|parent| doc.element(*parent).is_some())
            {
                Some(parent) => Ok(Value::Object(node_wrapper_rc(rt, parent))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "firstChild",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.first_child(id) {
                Some(child) => Ok(Value::Object(node_wrapper_rc(rt, child))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "lastChild",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.last_child(id) {
                Some(child) => Ok(Value::Object(node_wrapper_rc(rt, child))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "nextSibling",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.next_sibling(id) {
                Some(child) => Ok(Value::Object(node_wrapper_rc(rt, child))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "previousSibling",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match doc.previous_sibling(id) {
                Some(child) => Ok(Value::Object(node_wrapper_rc(rt, child))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "children",
        Some(Rc::new(|rt, _doc, this, _args| {
            let id = extract_node(rt, &this)?;
            Ok(live_collection(
                rt,
                id,
                LiveQuery::Children,
                "HTMLCollection",
            ))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "childNodes",
        Some(Rc::new(|rt, _doc, this, _args| {
            let id = extract_node(rt, &this)?;
            Ok(live_collection(rt, id, LiveQuery::ChildNodes, "NodeList"))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "style",
        Some(Rc::new(|rt, _doc, this, _args| {
            let id = extract_node(rt, &this)?;
            Ok(Value::Object(style_wrapper(rt, id)))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "classList",
        Some(Rc::new(|rt, _doc, this, _args| {
            let id = extract_node(rt, &this)?;
            Ok(Value::Object(classlist_wrapper(rt, id)))
        })),
        None,
    );
    define_method(
        rt,
        &proto,
        "getAttribute",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let name_value = args.first().cloned().unwrap_or(Value::Undefined);
            let name = text_from_value(rt, doc, &name_value)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            sync_dataset(rt, doc, id)?;
            match doc.get_attribute(id, &name).map_err(|e| dom_error(rt, e))? {
                Some(value) => Ok(Value::string(value)),
                None => Ok(Value::Null),
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "hasAttribute",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let name_value = args.first().cloned().unwrap_or(Value::Undefined);
            let name = text_from_value(rt, doc, &name_value)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            sync_dataset(rt, doc, id)?;
            let has = doc.has_attribute(id, &name).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Bool(has))
        }),
    );
    define_method(
        rt,
        &proto,
        "setAttribute",
        2,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let name_value = args.first().cloned().unwrap_or(Value::Undefined);
            let value = args.get(1).cloned().unwrap_or(Value::Undefined);
            let name = text_from_value(rt, doc, &name_value)?;
            let text = text_from_value(rt, doc, &value)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            doc.set_attribute(id, &name, text)
                .map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "removeAttribute",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let name_value = args.first().cloned().unwrap_or(Value::Undefined);
            let name = text_from_value(rt, doc, &name_value)?;
            if doc.element(id).is_none() {
                let _ = name;
                return Ok(Value::Undefined);
            }
            doc.remove_attribute(id, &name)
                .map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "appendChild",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let child_value = args.first().cloned().unwrap_or(Value::Undefined);
            let child = extract_node(rt, &child_value)?;
            doc.append_child(id, child).map_err(|e| dom_error(rt, e))?;
            Ok(child_value)
        }),
    );
    define_method(
        rt,
        &proto,
        "removeChild",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let child_value = args.first().cloned().unwrap_or(Value::Undefined);
            let child = extract_node(rt, &child_value)?;
            doc.remove_child(id, child).map_err(|e| dom_error(rt, e))?;
            Ok(child_value)
        }),
    );
    define_method(
        rt,
        &proto,
        "insertBefore",
        2,
        Rc::new(|rt, doc, this, args| {
            let parent = extract_node(rt, &this)?;
            let new_value = args.first().cloned().unwrap_or(Value::Undefined);
            let new_child = extract_node(rt, &new_value)?;
            let reference_value = args.get(1).cloned().unwrap_or(Value::Undefined);
            if reference_value.is_null() || reference_value.is_undefined() {
                doc.append_child(parent, new_child)
                    .map_err(|e| dom_error(rt, e))?;
            } else {
                let reference = extract_node(rt, &reference_value)?;
                doc.insert_before(parent, new_child, reference)
                    .map_err(|e| dom_error(rt, e))?;
            }
            Ok(new_value)
        }),
    );
    define_method(
        rt,
        &proto,
        "replaceChild",
        2,
        Rc::new(|rt, doc, this, args| {
            let parent = extract_node(rt, &this)?;
            let new_value = args.first().cloned().unwrap_or(Value::Undefined);
            let new_child = extract_node(rt, &new_value)?;
            let old_value = args.get(1).cloned().unwrap_or(Value::Undefined);
            let old_child = extract_node(rt, &old_value)?;
            doc.replace_child(parent, new_child, old_child)
                .map_err(|e| dom_error(rt, e))?;
            Ok(old_value)
        }),
    );
    define_method(
        rt,
        &proto,
        "remove",
        0,
        Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            doc.remove_from_parent(id).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "cloneNode",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let deep = args.first().cloned().unwrap_or(Value::Undefined).truthy();
            let clone = doc.clone_node(id, deep).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Object(node_wrapper_rc(rt, clone)))
        }),
    );
    define_method(
        rt,
        &proto,
        "contains",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            if value.is_null() || value.is_undefined() {
                return Ok(Value::Bool(false));
            }
            let other = extract_node(rt, &value)?;
            let contains = doc.contains_node(id, other).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Bool(contains))
        }),
    );
    define_method(
        rt,
        &proto,
        "matches",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("matches() called on a non-element"));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let selector = text_from_value(rt, doc, &value)?;
            Ok(Value::Bool(matches_selector(doc, id, &selector, rt)?))
        }),
    );
    define_method(
        rt,
        &proto,
        "closest",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let selector = text_from_value(rt, doc, &value)?;
            let mut current = Some(id);
            while let Some(node) = current {
                if doc.element(node).is_some() && matches_selector(doc, node, &selector, rt)? {
                    return Ok(Value::Object(node_wrapper_rc(rt, node)));
                }
                current = doc.parent(node);
            }
            Ok(Value::Null)
        }),
    );
    define_method(
        rt,
        &proto,
        "scrollIntoView",
        0,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.node(id).is_none() {
                return Err(rt.type_error("node is not in a document"));
            }
            let block = match args.first() {
                None | Some(Value::Undefined) | Some(Value::Null) => "start".to_string(),
                Some(Value::Bool(true)) => "start".to_string(),
                Some(Value::Bool(false)) => "end".to_string(),
                Some(Value::Object(_)) => {
                    let block_value = rt.get_property(doc, &args[0], "block")?;
                    if block_value.is_undefined() {
                        "start".to_string()
                    } else {
                        rt.js_to_string(doc, &block_value)?.to_ascii_lowercase()
                    }
                }
                Some(_) => "start".to_string(),
            };
            let block = match block.as_str() {
                "center" | "end" | "nearest" | "start" => block,
                _ => "start".to_string(),
            };
            let request = rt.new_object();
            request
                .borrow_mut()
                .set_data("node", Value::Object(node_wrapper_rc(rt, id)));
            request.borrow_mut().set_data("block", Value::string(block));
            let document = rt.document_object(doc);
            document.borrow_mut().define_property(
                "__vanta_pending_scroll_into_view",
                Property::data_with(Value::Object(request), true, false, true),
            );
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "append",
        0,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            for arg in args {
                let node = if arg.is_object()
                    && arg.as_object().is_some_and(|object| {
                        matches!(object.borrow().kind, ObjectKind::Host(HostObject::Node(_)))
                    }) {
                    extract_node(rt, arg)?
                } else {
                    let text = text_from_value(rt, doc, arg)?;
                    doc.create_text(text).map_err(|e| dom_error(rt, e))?
                };
                doc.append_child(id, node).map_err(|e| dom_error(rt, e))?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "prepend",
        0,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let first = doc.first_child(id);
            for arg in args {
                let node = if arg.is_object()
                    && arg.as_object().is_some_and(|object| {
                        matches!(object.borrow().kind, ObjectKind::Host(HostObject::Node(_)))
                    }) {
                    extract_node(rt, arg)?
                } else {
                    let text = text_from_value(rt, doc, arg)?;
                    doc.create_text(text).map_err(|e| dom_error(rt, e))?
                };
                if let Some(reference) = first {
                    doc.insert_before(id, node, reference)
                        .map_err(|e| dom_error(rt, e))?;
                } else {
                    doc.append_child(id, node).map_err(|e| dom_error(rt, e))?;
                }
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "before",
        0,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let Some(parent) = doc.parent(id) else {
                return Ok(Value::Undefined);
            };
            for arg in args {
                let node = if arg.is_object()
                    && arg.as_object().is_some_and(|object| {
                        matches!(object.borrow().kind, ObjectKind::Host(HostObject::Node(_)))
                    }) {
                    extract_node(rt, arg)?
                } else {
                    let text = text_from_value(rt, doc, arg)?;
                    doc.create_text(text).map_err(|e| dom_error(rt, e))?
                };
                if node == id {
                    continue;
                }
                doc.insert_before(parent, node, id)
                    .map_err(|e| dom_error(rt, e))?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "after",
        0,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let Some(parent) = doc.parent(id) else {
                return Ok(Value::Undefined);
            };
            let reference = doc.next_sibling(id);
            for arg in args {
                let node = if arg.is_object()
                    && arg.as_object().is_some_and(|object| {
                        matches!(object.borrow().kind, ObjectKind::Host(HostObject::Node(_)))
                    }) {
                    extract_node(rt, arg)?
                } else {
                    let text = text_from_value(rt, doc, arg)?;
                    doc.create_text(text).map_err(|e| dom_error(rt, e))?
                };
                if node == id {
                    continue;
                }
                if let Some(reference) = reference {
                    doc.insert_before(parent, node, reference)
                        .map_err(|e| dom_error(rt, e))?;
                } else {
                    doc.append_child(parent, node)
                        .map_err(|e| dom_error(rt, e))?;
                }
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "replaceWith",
        0,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let Some(parent) = doc.parent(id) else {
                return Ok(Value::Undefined);
            };
            for arg in args {
                let node = if arg.is_object()
                    && arg.as_object().is_some_and(|object| {
                        matches!(object.borrow().kind, ObjectKind::Host(HostObject::Node(_)))
                    }) {
                    extract_node(rt, arg)?
                } else {
                    let text = text_from_value(rt, doc, arg)?;
                    doc.create_text(text).map_err(|e| dom_error(rt, e))?
                };
                if node == id {
                    continue;
                }
                doc.insert_before(parent, node, id)
                    .map_err(|e| dom_error(rt, e))?;
            }
            doc.remove_from_parent(id).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "getElementsByClassName",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let wanted = text_from_value(rt, doc, &value)?;
            let tokens: Vec<String> = wanted.split_whitespace().map(str::to_string).collect();
            Ok(live_collection(
                rt,
                id,
                LiveQuery::ClassTokens(tokens),
                "HTMLCollection",
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "getElementsByTagName",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let wanted = text_from_value(rt, doc, &value)?.to_ascii_lowercase();
            Ok(live_collection(
                rt,
                id,
                LiveQuery::TagName(wanted),
                "HTMLCollection",
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "querySelector",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let selector_value = args.first().cloned().unwrap_or(Value::Undefined);
            let selector = text_from_value(rt, doc, &selector_value)?;
            match query_selector(doc, id, &selector, rt)? {
                Some(node) => Ok(Value::Object(node_wrapper_rc(rt, node))),
                None => Ok(Value::Null),
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "querySelectorAll",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let selector_value = args.first().cloned().unwrap_or(Value::Undefined);
            let selector = text_from_value(rt, doc, &selector_value)?;
            let nodes = query_selector_all(doc, id, &selector, rt)?;
            let items: Vec<Value> = nodes
                .into_iter()
                .map(|node| Value::Object(node_wrapper_rc(rt, node)))
                .collect();
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "addEventListener",
        2,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let type_value = args.first().cloned().unwrap_or(Value::Undefined);
            let event_type = text_from_value(rt, doc, &type_value)?;
            let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !callback.is_callable() {
                return Err(rt.type_error("event listener must be a function"));
            }
            let options = args.get(2).cloned().unwrap_or(Value::Undefined);
            let (capture, once, passive) = parse_listener_options(rt, doc, &options)?;
            add_listener(rt, id, &event_type, callback, capture, once, passive);
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "removeEventListener",
        2,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let type_value = args.first().cloned().unwrap_or(Value::Undefined);
            let event_type = text_from_value(rt, doc, &type_value)?;
            let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
            let options = args.get(2).cloned().unwrap_or(Value::Undefined);
            let (capture, _, _) = parse_listener_options(rt, doc, &options)?;
            remove_listener(rt, id, &event_type, &callback, capture);
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "dispatchEvent",
        1,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            let event_value = args.first().cloned().unwrap_or(Value::Undefined);
            let not_canceled = dispatch_event_with_object(rt, doc, id, &event_value)?;
            Ok(Value::Bool(not_canceled))
        }),
    );
    define_accessor(
        rt,
        &proto,
        "innerHTML",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            sync_dataset(rt, doc, id)?;
            let html = vanta_html::inner_html(doc, id).map_err(|e| dom_error(rt, e))?;
            Ok(Value::string(html))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let html = text_from_value(rt, doc, &value)?;
            vanta_html::set_inner_html(doc, id, &html, ParseOptions::default())
                .map_err(|e| html_mutation_error(rt, e))?;
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "outerHTML",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            sync_dataset(rt, doc, id)?;
            let html = vanta_html::outer_html(doc, id).map_err(|e| dom_error(rt, e))?;
            Ok(Value::string(html))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let html = text_from_value(rt, doc, &value)?;
            vanta_html::set_outer_html(doc, id, &html, ParseOptions::default())
                .map_err(|e| html_mutation_error(rt, e))?;
            Ok(Value::Undefined)
        })),
    );
    define_method(
        rt,
        &proto,
        "insertAdjacentHTML",
        2,
        Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let position_value = args.first().cloned().unwrap_or(Value::Undefined);
            let position = text_from_value(rt, doc, &position_value)?.to_ascii_lowercase();
            let html_value = args.get(1).cloned().unwrap_or(Value::Undefined);
            let html = text_from_value(rt, doc, &html_value)?;
            let (context_id, reference, append) = match position.as_str() {
                "beforebegin" => {
                    let parent = doc
                        .parent(id)
                        .ok_or_else(|| rt.type_error("element has no parent"))?;
                    if doc
                        .node(parent)
                        .is_some_and(|node| node.node_type() == NodeType::Document)
                    {
                        return Err(rt.type_error("cannot insert before the document element"));
                    }
                    (parent, Some(id), false)
                }
                "afterbegin" => (id, doc.first_child(id), false),
                "beforeend" => (id, None, true),
                "afterend" => {
                    let parent = doc
                        .parent(id)
                        .ok_or_else(|| rt.type_error("element has no parent"))?;
                    if doc
                        .node(parent)
                        .is_some_and(|node| node.node_type() == NodeType::Document)
                    {
                        return Err(rt.type_error("cannot insert after the document element"));
                    }
                    (parent, doc.next_sibling(id), false)
                }
                _ => {
                    return Err(
                        rt.type_error(format!("invalid insertAdjacentHTML position '{position}'"))
                    );
                }
            };
            let context = if doc.element(context_id).is_some() {
                FragmentContext::from_element(doc, context_id).map_err(|e| dom_error(rt, e))?
            } else {
                FragmentContext::html("body")
            };
            let parsed = vanta_html::parse_fragment(&html, &context);
            if !parsed.is_complete() {
                return Err(rt.type_error("HTML fragment parsing failed"));
            }
            let source_children: Vec<NodeId> = parsed.document.children(parsed.fragment).collect();
            let mut imported = Vec::with_capacity(source_children.len());
            for child in source_children {
                let node = doc
                    .import_node(&parsed.document, child)
                    .map_err(|e| dom_error(rt, e))?;
                imported.push(node);
            }
            for node in imported {
                if append {
                    doc.append_child(context_id, node)
                        .map_err(|e| dom_error(rt, e))?;
                } else if let Some(reference) = reference {
                    doc.insert_before(context_id, node, reference)
                        .map_err(|e| dom_error(rt, e))?;
                } else {
                    doc.append_child(context_id, node)
                        .map_err(|e| dom_error(rt, e))?;
                }
            }
            Ok(Value::Undefined)
        }),
    );
    define_accessor(
        rt,
        &proto,
        "nextElementSibling",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let mut current = doc.next_sibling(id);
            while let Some(node) = current {
                if doc.element(node).is_some() {
                    return Ok(Value::Object(node_wrapper_rc(rt, node)));
                }
                current = doc.next_sibling(node);
            }
            Ok(Value::Null)
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "previousElementSibling",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let mut current = doc.previous_sibling(id);
            while let Some(node) = current {
                if doc.element(node).is_some() {
                    return Ok(Value::Object(node_wrapper_rc(rt, node)));
                }
                current = doc.previous_sibling(node);
            }
            Ok(Value::Null)
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "dataset",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let object = dataset_wrapper(rt, doc, id)?;
            Ok(Value::Object(object))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "attributes",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            sync_dataset(rt, doc, id)?;
            let names = doc.attribute_names(id).map_err(|e| dom_error(rt, e))?;
            let mut items = Vec::with_capacity(names.len());
            for name in names {
                let value = doc
                    .get_attribute(id, &name)
                    .map_err(|e| dom_error(rt, e))?
                    .unwrap_or_default();
                let object = rt.new_object();
                object
                    .borrow_mut()
                    .set_data("name", Value::string(name.clone()));
                object
                    .borrow_mut()
                    .set_data("nodeName", Value::string(name));
                object
                    .borrow_mut()
                    .set_data("value", Value::string(value.clone()));
                object
                    .borrow_mut()
                    .set_data("nodeValue", Value::string(value));
                items.push(Value::Object(object));
            }
            Ok(rt.new_array_value(items))
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "value",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            read_control_value(rt, doc, id)
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = if value.is_null() || value.is_undefined() {
                String::new()
            } else {
                text_from_value(rt, doc, &value)?
            };
            set_node_hidden_property(rt, id, "__vanta_value", Value::string(text));
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "checked",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            Ok(Value::Bool(read_checked(rt, doc, id)))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            if input_type(doc, id).as_deref() == Some("radio") && value.truthy() {
                set_radio_group(rt, doc, id, true);
            } else {
                set_node_hidden_property(rt, id, "__vanta_checked", Value::Bool(value.truthy()));
            }
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "selected",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            Ok(Value::Bool(read_selected(rt, doc, id)))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            let id = extract_node(rt, &this)?;
            if doc.element(id).is_none() {
                return Err(rt.type_error("not an element"));
            }
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            set_node_hidden_property(rt, id, "__vanta_selected", Value::Bool(value.truthy()));
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "form",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            match find_ancestor_form(doc, id) {
                Some(form) => Ok(Value::Object(node_wrapper_rc(rt, form))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "elements",
        Some(Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let items: Vec<Value> = form_controls(doc, id)
                .into_iter()
                .map(|node| Value::Object(node_wrapper_rc(rt, node)))
                .collect();
            Ok(rt.new_array_value(items))
        })),
        None,
    );
    define_method(
        rt,
        &proto,
        "click",
        0,
        Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let not_canceled = rt.dispatch_event(doc, id, "click", true, true)?;
            if not_canceled {
                rt.default_click_action(doc, id)?;
                if let Some(form) = submit_control_form(doc, id) {
                    let _ = dispatch_submit(rt, doc, form)?;
                }
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "submit",
        0,
        Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if !doc.is_element_named(id, Namespace::Html, "form") {
                return Err(rt.type_error("submit() called on a non-form element"));
            }
            let _ = dispatch_submit(rt, doc, id)?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "requestSubmit",
        0,
        Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            if !doc.is_element_named(id, Namespace::Html, "form") {
                return Err(rt.type_error("requestSubmit() called on a non-form element"));
            }
            let _ = dispatch_submit(rt, doc, id)?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "focus",
        0,
        Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            let wrapper = node_wrapper_rc(rt, id);
            set_active_element(rt, doc, Value::Object(wrapper));
            let _ = rt.dispatch_event(doc, id, "focus", false, false)?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "blur",
        0,
        Rc::new(|rt, doc, this, _args| {
            let id = extract_node(rt, &this)?;
            set_active_element(rt, doc, Value::Null);
            let _ = rt.dispatch_event(doc, id, "blur", false, false)?;
            Ok(Value::Undefined)
        }),
    );
}

fn install_document_proto(rt: &mut Runtime) {
    let proto = rt.intrinsics.document_proto.clone();
    define_accessor(
        rt,
        &proto,
        "documentElement",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            match doc.document_element() {
                Some(element) => Ok(Value::Object(node_wrapper_rc(rt, element))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "body",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            match find_body(doc) {
                Some(body) => Ok(Value::Object(node_wrapper_rc(rt, body))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "head",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            match find_head(doc) {
                Some(head) => Ok(Value::Object(node_wrapper_rc(rt, head))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_accessor(
        rt,
        &proto,
        "title",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            Ok(Value::string(doc.title()))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            doc.set_title(&text).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "cookie",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            let document = rt.document_object(doc);
            let value = {
                let borrow = document.borrow();
                match borrow.own_property("__vanta_cookie") {
                    Some(Property {
                        kind: PropertyKind::Data { value, .. },
                        ..
                    }) => value.primitive_to_string(),
                    _ => String::new(),
                }
            };
            Ok(Value::string(value))
        })),
        Some(Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            let document = rt.document_object(doc);
            document
                .borrow_mut()
                .set_data("__vanta_cookie", Value::string(text));
            Ok(Value::Undefined)
        })),
    );
    define_accessor(
        rt,
        &proto,
        "URL",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            Ok(Value::string(doc.url().to_string()))
        })),
        None,
    );
    define_method(
        rt,
        &proto,
        "getElementById",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let id_value = args.first().cloned().unwrap_or(Value::Undefined);
            let wanted = text_from_value(rt, doc, &id_value)?;
            let found = doc.descendants(doc.root()).find(|node| {
                doc.element_node(*node).is_some_and(|element| {
                    element.get_attribute("id").as_deref() == Some(wanted.as_str())
                })
            });
            match found {
                Some(node) => Ok(Value::Object(node_wrapper_rc(rt, node))),
                None => Ok(Value::Null),
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "getElementsByClassName",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let wanted = text_from_value(rt, doc, &value)?;
            let tokens: Vec<String> = wanted.split_whitespace().map(str::to_string).collect();
            Ok(live_collection(
                rt,
                doc.root(),
                LiveQuery::ClassTokens(tokens),
                "HTMLCollection",
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "getElementsByTagName",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let wanted = text_from_value(rt, doc, &value)?.to_ascii_lowercase();
            Ok(live_collection(
                rt,
                doc.root(),
                LiveQuery::TagName(wanted),
                "HTMLCollection",
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "querySelector",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let selector_value = args.first().cloned().unwrap_or(Value::Undefined);
            let selector = text_from_value(rt, doc, &selector_value)?;
            match query_selector(doc, doc.root(), &selector, rt)? {
                Some(node) => Ok(Value::Object(node_wrapper_rc(rt, node))),
                None => Ok(Value::Null),
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "querySelectorAll",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let selector_value = args.first().cloned().unwrap_or(Value::Undefined);
            let selector = text_from_value(rt, doc, &selector_value)?;
            let nodes = query_selector_all(doc, doc.root(), &selector, rt)?;
            let items: Vec<Value> = nodes
                .into_iter()
                .map(|node| Value::Object(node_wrapper_rc(rt, node)))
                .collect();
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "createElement",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let name_value = args.first().cloned().unwrap_or(Value::Undefined);
            let name = text_from_value(rt, doc, &name_value)?.to_ascii_lowercase();
            if name.is_empty() || name.chars().any(|ch| ch.is_whitespace()) {
                return Err(rt.type_error("invalid element tag name"));
            }
            let node = doc
                .create_element(Namespace::Html, name, Vec::new())
                .map_err(|e| dom_error(rt, e))?;
            Ok(Value::Object(node_wrapper_rc(rt, node)))
        }),
    );
    define_method(
        rt,
        &proto,
        "createDocumentFragment",
        0,
        Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            let node = doc.create_fragment().map_err(|e| dom_error(rt, e))?;
            Ok(Value::Object(node_wrapper_rc(rt, node)))
        }),
    );
    define_method(
        rt,
        &proto,
        "createTextNode",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            let node = doc.create_text(text).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Object(node_wrapper_rc(rt, node)))
        }),
    );
    define_method(
        rt,
        &proto,
        "addEventListener",
        2,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let event_type_value = args.first().cloned().unwrap_or(Value::Undefined);
            let event_type = text_from_value(rt, doc, &event_type_value)?;
            let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
            if !callback.is_callable() {
                return Err(rt.type_error("event listener must be a function"));
            }
            let options = args.get(2).cloned().unwrap_or(Value::Undefined);
            let (capture, once, passive) = parse_listener_options(rt, doc, &options)?;
            add_listener(
                rt,
                doc.root(),
                &event_type,
                callback,
                capture,
                once,
                passive,
            );
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "removeEventListener",
        2,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let event_type_value = args.first().cloned().unwrap_or(Value::Undefined);
            let event_type = text_from_value(rt, doc, &event_type_value)?;
            let callback = args.get(1).cloned().unwrap_or(Value::Undefined);
            let options = args.get(2).cloned().unwrap_or(Value::Undefined);
            let (capture, _, _) = parse_listener_options(rt, doc, &options)?;
            remove_listener(rt, doc.root(), &event_type, &callback, capture);
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "dispatchEvent",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let event_value = args.first().cloned().unwrap_or(Value::Undefined);
            let root = doc.root();
            let not_canceled = dispatch_event_with_object(rt, doc, root, &event_value)?;
            Ok(Value::Bool(not_canceled))
        }),
    );
    define_accessor(
        rt,
        &proto,
        "activeElement",
        Some(Rc::new(|rt, doc, this, _args| {
            validate_document_receiver(rt, doc, &this)?;
            let document = rt.document_object(doc);
            let active = {
                let borrow = document.borrow();
                match borrow.own_property("__vanta_active_element") {
                    Some(Property {
                        kind: PropertyKind::Data { value, .. },
                        ..
                    }) => Some(value.clone()),
                    _ => None,
                }
            };
            if let Some(value) = active {
                return Ok(value);
            }
            match find_body(doc) {
                Some(body) => Ok(Value::Object(node_wrapper_rc(rt, body))),
                None => Ok(Value::Null),
            }
        })),
        None,
    );
    define_method(
        rt,
        &proto,
        "createComment",
        1,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            let node = doc.create_comment(text).map_err(|e| dom_error(rt, e))?;
            Ok(Value::Object(node_wrapper_rc(rt, node)))
        }),
    );
    define_method(
        rt,
        &proto,
        "write",
        0,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let mut html = String::new();
            for arg in args {
                html.push_str(&rt.js_to_string(doc, arg)?);
            }
            document_write_fragment(rt, doc, &html)?;
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "writeln",
        0,
        Rc::new(|rt, doc, this, args| {
            validate_document_receiver(rt, doc, &this)?;
            let mut html = String::new();
            for arg in args {
                html.push_str(&rt.js_to_string(doc, arg)?);
            }
            html.push('\n');
            document_write_fragment(rt, doc, &html)?;
            Ok(Value::Undefined)
        }),
    );
}

fn document_write_fragment(
    rt: &mut Runtime,
    doc: &mut Document,
    html: &str,
) -> Result<(), JsError> {
    let Some(body) = find_body(doc) else {
        return Ok(());
    };
    let context = FragmentContext::from_element(doc, body)
        .or_else(|_| Ok::<_, DomError>(FragmentContext::html("body")))
        .map_err(|e| dom_error(rt, e))?;
    let parsed = vanta_html::parse_fragment(html, &context);
    if !parsed.is_complete() {
        return Err(rt.type_error("document.write fragment parsing failed"));
    }
    let children: Vec<NodeId> = parsed.document.children(parsed.fragment).collect();
    for child in children {
        let imported = doc
            .import_node(&parsed.document, child)
            .map_err(|e| dom_error(rt, e))?;
        doc.append_child(body, imported)
            .map_err(|e| dom_error(rt, e))?;
    }
    Ok(())
}

fn validate_document_receiver(
    rt: &mut Runtime,
    doc: &Document,
    this: &Value,
) -> Result<(), JsError> {
    match extract_document_id(this) {
        Some(id) if id == doc.document_id() => Ok(()),
        _ => Err(rt.type_error("Illegal invocation")),
    }
}

fn find_body(doc: &Document) -> Option<NodeId> {
    let html = doc.document_element()?;
    doc.descendants(html)
        .find(|node| doc.is_element_named(*node, Namespace::Html, "body"))
}

fn find_head(doc: &Document) -> Option<NodeId> {
    let html = doc.document_element()?;
    doc.descendants(html)
        .find(|node| doc.is_element_named(*node, Namespace::Html, "head"))
}

fn matches_selector(
    doc: &Document,
    node: NodeId,
    selector: &str,
    rt: &mut Runtime,
) -> Result<bool, JsError> {
    let list = parse_selector_list(selector)
        .map_err(|error| selector_error(rt, selector, &format!("{error:?}")))?;
    let context = MatchContext::new();
    matches_selector_list(doc, node, &list, &context)
        .map_err(|error| rt.type_error(format!("selector matching failed: {error}")))
}

fn query_selector(
    doc: &Document,
    scope: NodeId,
    selector: &str,
    rt: &mut Runtime,
) -> Result<Option<NodeId>, JsError> {
    let list = parse_selector_list(selector)
        .map_err(|error| selector_error(rt, selector, &format!("{error:?}")))?;
    let context = MatchContext::new();
    for node in doc.descendants(scope) {
        if doc.element(node).is_none() {
            continue;
        }
        let matched = matches_selector_list(doc, node, &list, &context)
            .map_err(|error| rt.type_error(format!("selector matching failed: {error}")))?;
        if matched {
            return Ok(Some(node));
        }
    }
    Ok(None)
}

fn query_selector_all(
    doc: &Document,
    scope: NodeId,
    selector: &str,
    rt: &mut Runtime,
) -> Result<Vec<NodeId>, JsError> {
    let list = parse_selector_list(selector)
        .map_err(|error| selector_error(rt, selector, &format!("{error:?}")))?;
    let context = MatchContext::new();
    let mut found = Vec::new();
    for node in doc.descendants(scope) {
        if doc.element(node).is_none() {
            continue;
        }
        let matched = matches_selector_list(doc, node, &list, &context)
            .map_err(|error| rt.type_error(format!("selector matching failed: {error}")))?;
        if matched {
            found.push(node);
        }
    }
    Ok(found)
}

/// Returns the cached node wrapper, creating one if needed.
pub(crate) fn node_wrapper_rc(rt: &mut Runtime, id: NodeId) -> ObjRef {
    if let Some(existing) = rt.node_cache.get(&id) {
        return existing.clone();
    }
    let mut object = Object::new(Some(rt.intrinsics.node_proto.clone()));
    object.class = "Node".to_string();
    object.kind = ObjectKind::Host(HostObject::Node(id));
    let rc = Rc::new(RefCell::new(object));
    rt.node_cache.insert(id, rc.clone());
    rc
}

fn node_wrapper(rt: &mut Runtime, id: NodeId) -> ObjRef {
    node_wrapper_rc(rt, id)
}

fn style_wrapper(rt: &mut Runtime, id: NodeId) -> ObjRef {
    if let Some(existing) = rt.style_cache.get(&id) {
        return existing.clone();
    }
    let mut object = Object::new(Some(rt.intrinsics.object_proto.clone()));
    object.class = "CSSStyleDeclaration".to_string();
    object.kind = ObjectKind::Host(HostObject::Style(id));
    for &(js_name, css_name) in STYLE_PROPERTIES {
        let get_css = css_name;
        let set_css = css_name;
        let getter: NativeFn = Rc::new(move |rt, doc, this, _args| {
            let id = extract_style_node(rt, &this)?;
            Ok(Value::string(read_style_property(doc, id, get_css)))
        });
        let setter: NativeFn = Rc::new(move |rt, doc, this, args| {
            let id = extract_style_node(rt, &this)?;
            let value = args.first().cloned().unwrap_or(Value::Undefined);
            let text = text_from_value(rt, doc, &value)?;
            write_style_property(rt, doc, id, set_css, &text)?;
            Ok(Value::Undefined)
        });
        let get = rt.make_native_function(&format!("get {js_name}"), 0, getter);
        let set = rt.make_native_function(&format!("set {js_name}"), 1, setter);
        object.define_property(js_name, Property::accessor(Some(get), Some(set), true));
    }
    let object = Rc::new(RefCell::new(object));
    rt.style_cache.insert(id, object.clone());
    // Define prototype-style methods on the wrapper itself.
    define_style_methods(rt, &object);
    object
}

fn define_style_methods(rt: &mut Runtime, wrapper: &ObjRef) {
    let get_value: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_style_node(rt, &this)?;
        let name_value = args.first().cloned().unwrap_or(Value::Undefined);
        let name = text_from_value(rt, doc, &name_value)?;
        Ok(Value::string(read_style_property(doc, id, &name)))
    });
    let set_property: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_style_node(rt, &this)?;
        let name_value = args.first().cloned().unwrap_or(Value::Undefined);
        let value = args.get(1).cloned().unwrap_or(Value::Undefined);
        let name = text_from_value(rt, doc, &name_value)?;
        let text = if value.is_null() || value.is_undefined() {
            String::new()
        } else {
            text_from_value(rt, doc, &value)?
        };
        write_style_property(rt, doc, id, &name, &text)?;
        Ok(Value::Undefined)
    });
    let remove_property: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_style_node(rt, &this)?;
        let name_value = args.first().cloned().unwrap_or(Value::Undefined);
        let name = text_from_value(rt, doc, &name_value)?;
        let old = read_style_property(doc, id, &name);
        write_style_property(rt, doc, id, &name, "")?;
        Ok(Value::string(old))
    });
    let target = wrapper.clone();
    let methods: [(&str, usize, NativeFn); 3] = [
        ("getPropertyValue", 1, get_value),
        ("setProperty", 2, set_property),
        ("removeProperty", 1, remove_property),
    ];
    // The methods are installed on the prototype shared by all style wrappers
    // would be cleaner; instead install on this wrapper with non-enumerable data.
    let method_values: Vec<(&str, Value)> = methods
        .iter()
        .map(|(name, length, func)| (*name, rt.make_native_function(name, *length, func.clone())))
        .collect();
    {
        let mut borrow = target.borrow_mut();
        for (name, value) in method_values {
            borrow.define_property(name, Property::data_with(value, true, false, true));
        }
    }
}

fn extract_style_node(rt: &mut Runtime, this: &Value) -> Result<NodeId, JsError> {
    if let Value::Object(object) = this {
        let borrow = object.borrow();
        if let ObjectKind::Host(HostObject::Style(id)) = borrow.kind {
            return Ok(id);
        }
    }
    Err(rt.type_error("Illegal invocation"))
}

fn parse_inline_declarations(raw: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for piece in raw.split(';') {
        let Some((name, value)) = piece.split_once(':') else {
            continue;
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        if name.is_empty() {
            continue;
        }
        if let Some(existing) = out
            .iter_mut()
            .find(|(key, _): &&mut (String, String)| *key == name)
        {
            existing.1 = value;
        } else {
            out.push((name, value));
        }
    }
    out
}

fn serialize_inline_declarations(declarations: &[(String, String)]) -> String {
    declarations
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn read_style_property(doc: &Document, id: NodeId, name: &str) -> String {
    let name = name.to_ascii_lowercase();
    let raw = doc
        .get_attribute(id, "style")
        .ok()
        .flatten()
        .unwrap_or_default();
    parse_inline_declarations(&raw)
        .into_iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value)
        .unwrap_or_default()
}

fn write_style_property(
    rt: &mut Runtime,
    doc: &mut Document,
    id: NodeId,
    name: &str,
    value: &str,
) -> Result<(), JsError> {
    if doc.element(id).is_none() {
        return Err(rt.type_error("not an element"));
    }
    let name = name.trim().to_ascii_lowercase();
    if name.is_empty() {
        return Err(rt.type_error("invalid style property name"));
    }
    let raw = doc
        .get_attribute(id, "style")
        .map_err(|e| dom_error(rt, e))?
        .unwrap_or_default();
    let mut declarations = parse_inline_declarations(&raw);
    let trimmed = value.trim();
    if trimmed.is_empty() {
        declarations.retain(|(key, _)| *key != name);
    } else if let Some(existing) = declarations.iter_mut().find(|(key, _)| *key == name) {
        existing.1 = trimmed.to_string();
    } else {
        declarations.push((name, trimmed.to_string()));
    }
    if declarations.is_empty() {
        doc.remove_attribute(id, "style")
            .map_err(|e| dom_error(rt, e))?;
    } else {
        doc.set_attribute(id, "style", serialize_inline_declarations(&declarations))
            .map_err(|e| dom_error(rt, e))?;
    }
    Ok(())
}

fn classlist_wrapper(rt: &mut Runtime, id: NodeId) -> ObjRef {
    if let Some(existing) = rt.classlist_cache.get(&id) {
        return existing.clone();
    }
    let mut object = Object::new(Some(rt.intrinsics.object_proto.clone()));
    object.class = "DOMTokenList".to_string();
    object.kind = ObjectKind::Host(HostObject::ClassList(id));
    let object = Rc::new(RefCell::new(object));
    rt.classlist_cache.insert(id, object.clone());
    install_classlist_members(rt, &object);
    object
}

fn install_classlist_members(rt: &mut Runtime, wrapper: &ObjRef) {
    let get_length: NativeFn = Rc::new(|rt, doc, this, _args| {
        let id = extract_classlist_node(rt, &this)?;
        let length = doc
            .class_list(id)
            .and_then(|list| list.length())
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Number(length as f64))
    });
    let get_value: NativeFn = Rc::new(|rt, doc, this, _args| {
        let id = extract_classlist_node(rt, &this)?;
        let value = doc
            .class_list(id)
            .and_then(|list| list.value())
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::string(value))
    });
    let set_value: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let value = args.first().cloned().unwrap_or(Value::Undefined);
        let text = text_from_value(rt, doc, &value)?;
        doc.class_list(id)
            .and_then(|mut list| list.set_value(&text))
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Undefined)
    });
    let add: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let mut tokens = Vec::new();
        for arg in args {
            tokens.push(text_from_value(rt, doc, arg)?);
        }
        let refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
        doc.class_list(id)
            .and_then(|mut list| list.add(&refs))
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Undefined)
    });
    let remove: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let mut tokens = Vec::new();
        for arg in args {
            tokens.push(text_from_value(rt, doc, arg)?);
        }
        let refs: Vec<&str> = tokens.iter().map(String::as_str).collect();
        doc.class_list(id)
            .and_then(|mut list| list.remove(&refs))
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Undefined)
    });
    let toggle: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let token_value = args.first().cloned().unwrap_or(Value::Undefined);
        let token = text_from_value(rt, doc, &token_value)?;
        let force = match args.get(1) {
            None | Some(Value::Undefined) => None,
            Some(value) => Some(value.truthy()),
        };
        let present = doc
            .class_list(id)
            .and_then(|mut list| list.toggle(&token, force))
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Bool(present))
    });
    let contains: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let token_value = args.first().cloned().unwrap_or(Value::Undefined);
        let token = text_from_value(rt, doc, &token_value)?;
        let present = doc
            .class_list(id)
            .and_then(|list| list.contains(&token))
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Bool(present))
    });
    let replace: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let old_value = args.first().cloned().unwrap_or(Value::Undefined);
        let new_value = args.get(1).cloned().unwrap_or(Value::Undefined);
        let old_token = text_from_value(rt, doc, &old_value)?;
        let new_token = text_from_value(rt, doc, &new_value)?;
        let replaced = doc
            .class_list(id)
            .and_then(|mut list| list.replace(&old_token, &new_token))
            .map_err(|e| dom_error(rt, e))?;
        Ok(Value::Bool(replaced))
    });
    let item: NativeFn = Rc::new(|rt, doc, this, args| {
        let id = extract_classlist_node(rt, &this)?;
        let index_value = args.first().cloned().unwrap_or(Value::Undefined);
        let index = rt.js_to_number(doc, &index_value)?;
        if index < 0.0 || !index.is_finite() {
            return Ok(Value::Null);
        }
        let index = index as usize;
        let token = doc
            .class_list(id)
            .and_then(|list| list.item(index))
            .map_err(|e| dom_error(rt, e))?;
        Ok(match token {
            Some(token) => Value::string(token),
            None => Value::Null,
        })
    });
    let getter = rt.make_native_function("get length", 0, get_length);
    let value_get = rt.make_native_function("get value", 0, get_value);
    let value_set = rt.make_native_function("set value", 1, set_value);
    let mut borrow = wrapper.borrow_mut();
    borrow.define_property("length", Property::accessor(Some(getter), None, false));
    borrow.define_property(
        "value",
        Property::accessor(Some(value_get), Some(value_set), true),
    );
    for (name, length, func) in [
        ("add", 0, add),
        ("remove", 0, remove),
        ("toggle", 1, toggle),
        ("contains", 1, contains),
        ("replace", 2, replace),
        ("item", 1, item),
    ] {
        let value = rt.make_native_function(name, length, func);
        borrow.define_property(name, Property::data_with(value, true, false, true));
    }
}

fn extract_classlist_node(rt: &mut Runtime, this: &Value) -> Result<NodeId, JsError> {
    if let Value::Object(object) = this {
        let borrow = object.borrow();
        if let ObjectKind::Host(HostObject::ClassList(id)) = borrow.kind {
            return Ok(id);
        }
    }
    Err(rt.type_error("Illegal invocation"))
}

/// Adds a listener to the runtime registry for `target`.
pub(crate) fn add_listener(
    rt: &mut Runtime,
    target: NodeId,
    event_type: &str,
    callback: Value,
    capture: bool,
    once: bool,
    passive: bool,
) {
    let entries = rt
        .listeners
        .entry((target, event_type.to_string()))
        .or_default();
    let duplicate = entries
        .iter()
        .any(|entry| entry.capture == capture && entry.callback.same_object(&callback));
    if duplicate {
        return;
    }
    let id = rt.next_listener_id;
    rt.next_listener_id = rt.next_listener_id.wrapping_add(1).max(1);
    entries.push(ListenerEntry {
        id,
        capture,
        once,
        passive,
        callback,
    });
}

pub(crate) fn remove_listener(
    rt: &mut Runtime,
    target: NodeId,
    event_type: &str,
    callback: &Value,
    capture: bool,
) {
    let key = (target, event_type.to_string());
    let remove_key = if let Some(entries) = rt.listeners.get_mut(&key) {
        entries.retain(|entry| !(entry.capture == capture && entry.callback.same_object(callback)));
        entries.is_empty()
    } else {
        false
    };
    if remove_key {
        rt.listeners.remove(&key);
    }
}

fn remove_listener_by_id(rt: &mut Runtime, target: NodeId, event_type: &str, id: u64) {
    let key = (target, event_type.to_string());
    let remove_key = if let Some(entries) = rt.listeners.get_mut(&key) {
        entries.retain(|entry| entry.id != id);
        entries.is_empty()
    } else {
        false
    };
    if remove_key {
        rt.listeners.remove(&key);
    }
}

/// Dispatches the Event object `event_value` at `target`.
pub(crate) fn dispatch_event_with_object(
    rt: &mut Runtime,
    doc: &mut Document,
    target: NodeId,
    event_value: &Value,
) -> Result<bool, JsError> {
    let Some(event) = extract_event(event_value) else {
        return Err(rt.type_error("argument is not an Event"));
    };
    let Some(event_object) = event_value.as_object().cloned() else {
        return Err(rt.type_error("argument is not an Event"));
    };
    dispatch_event_inner(rt, doc, target, event, event_object)
}

pub(crate) fn invoke_listeners(
    rt: &mut Runtime,
    doc: &mut Document,
    node: NodeId,
    event: &Rc<RefCell<EventData>>,
    event_value: &Value,
    event_type: &str,
    capture: bool,
) -> Result<(), JsError> {
    let key = (node, event_type.to_string());
    let entries: Vec<ListenerEntry> = rt
        .listeners
        .get(&key)
        .map(|list| {
            list.iter()
                .filter(|entry| entry.capture == capture)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    for entry in entries {
        if event.borrow().stop_immediate {
            break;
        }
        if entry.once {
            remove_listener_by_id(rt, node, event_type, entry.id);
        }
        let this = if node == doc.root() {
            Value::Object(rt.document_object(doc))
        } else {
            Value::Object(node_wrapper(rt, node))
        };
        event.borrow_mut().in_passive = entry.passive;
        let result = rt.call_value(
            doc,
            &entry.callback,
            this,
            std::slice::from_ref(event_value),
        );
        event.borrow_mut().in_passive = false;
        if let Err(error) = result {
            rt.report_uncaught(error);
        }
    }
    if !capture && !event.borrow().stop_immediate {
        let handler_key = format!("on{event_type}");
        let wrapper = if node == doc.root() {
            rt.document_object(doc)
        } else {
            node_wrapper(rt, node)
        };
        let handler = {
            let borrow = wrapper.borrow();
            match borrow.own_property(&handler_key) {
                Some(Property {
                    kind: PropertyKind::Data { value, .. },
                    ..
                }) => Some(value.clone()),
                _ => None,
            }
        };
        if let Some(handler) = handler
            && handler.is_callable()
        {
            let this = Value::Object(wrapper);
            let result = rt.call_value(doc, &handler, this, std::slice::from_ref(event_value));
            if let Err(error) = result {
                rt.report_uncaught(error);
            }
        }
    }
    Ok(())
}

impl Runtime {
    /// Returns the cached document wrapper, creating it lazily.
    pub(crate) fn document_object(&mut self, doc: &Document) -> ObjRef {
        let doc_id = doc.document_id();
        if let Some((cached_id, object)) = &self.document_cache
            && *cached_id == doc_id
        {
            return object.clone();
        }
        let mut object = Object::new(Some(self.intrinsics.document_proto.clone()));
        object.class = "Document".to_string();
        object.kind = ObjectKind::Host(HostObject::Document {
            document_id: doc_id,
        });
        let object = Rc::new(RefCell::new(object));
        self.document_cache = Some((doc_id, object.clone()));
        object
    }

    /// Dispatches an event of `event_type` at `target` from the host.
    ///
    /// Returns `true` when the event was not canceled. Listener exceptions are
    /// recorded as uncaught errors and do not stop dispatch.
    ///
    /// # Errors
    /// Returns a `TypeError` when `target` is not in `doc`.
    pub fn dispatch_event(
        &mut self,
        doc: &mut Document,
        target: NodeId,
        event_type: &str,
        bubbles: bool,
        cancelable: bool,
    ) -> Result<bool, JsError> {
        let event_object = new_event_object(self, event_type.to_string(), bubbles, cancelable);
        let handle = {
            let borrow = event_object.borrow();
            match &borrow.kind {
                ObjectKind::Host(HostObject::Event(data)) => data.clone(),
                _ => return Err(self.type_error("internal event wrapper error")),
            }
        };
        dispatch_event_inner(self, doc, target, handle, event_object)
    }
}

fn dispatch_event_inner(
    rt: &mut Runtime,
    doc: &mut Document,
    target: NodeId,
    event: Rc<RefCell<EventData>>,
    event_object: ObjRef,
) -> Result<bool, JsError> {
    if doc.node(target).is_none() {
        return Err(rt.type_error("event target is not in this document"));
    }
    if event.borrow().dispatching {
        return Err(rt.type_error("event dispatch is already in progress"));
    }
    let event_type = event.borrow().type_name.clone();
    let bubbles = event.borrow().bubbles;
    {
        let mut data = event.borrow_mut();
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
    let event_value = Value::Object(event_object);
    for &node in path.iter().skip(1).rev() {
        if event.borrow().stop_propagation {
            break;
        }
        event.borrow_mut().current_target = Some(node);
        event.borrow_mut().event_phase = 1;
        invoke_listeners(rt, doc, node, &event, &event_value, &event_type, true)?;
    }
    if !event.borrow().stop_propagation && !event.borrow().stop_immediate {
        event.borrow_mut().current_target = Some(target);
        event.borrow_mut().event_phase = 2;
        invoke_listeners(rt, doc, target, &event, &event_value, &event_type, true)?;
        if !event.borrow().stop_immediate {
            invoke_listeners(rt, doc, target, &event, &event_value, &event_type, false)?;
        }
    }
    if bubbles && !event.borrow().stop_propagation {
        event.borrow_mut().event_phase = 3;
        for &node in path.iter().skip(1) {
            if event.borrow().stop_propagation {
                break;
            }
            event.borrow_mut().current_target = Some(node);
            invoke_listeners(rt, doc, node, &event, &event_value, &event_type, false)?;
        }
    }
    {
        let mut data = event.borrow_mut();
        data.event_phase = 0;
        data.current_target = None;
        data.stop_propagation = false;
        data.stop_immediate = false;
        data.dispatching = false;
    }
    Ok(!event.borrow().canceled)
}

impl Runtime {
    /// Reads the current form-control value for a node, when it is an input,
    /// textarea, or select element.
    pub fn control_value(&mut self, doc: &Document, node: NodeId) -> Option<String> {
        let tag = element_tag_name(doc, node);
        if !matches!(tag.as_str(), "input" | "textarea" | "select") {
            return None;
        }
        read_control_value(self, doc, node)
            .ok()
            .map(|value| match value {
                Value::String(text) => text.to_string(),
                other => other.primitive_to_string(),
            })
    }

    /// Stores a live form-control value without changing the `value` attribute.
    pub fn set_control_value(&mut self, _doc: &Document, node: NodeId, value: String) {
        set_node_hidden_property(self, node, "__vanta_value", Value::string(value));
    }
}

impl Runtime {
    /// Flushes lazy DOM wrappers (such as `dataset` writes) into the document.
    pub fn sync_dom_attributes(&mut self, doc: &mut Document) {
        let root = doc.root();
        let elements: Vec<NodeId> = doc
            .descendants(root)
            .filter(|node| doc.element(*node).is_some())
            .collect();
        for id in elements {
            let _ = sync_dataset(self, doc, id);
        }
    }
}

impl Runtime {
    /// Applies the browser default action for a click when the click was not
    /// canceled: checkbox/radio toggling plus `input` and `change` events.
    pub fn default_click_action(
        &mut self,
        doc: &mut Document,
        target: NodeId,
    ) -> Result<bool, JsError> {
        let Some(kind) = input_type(doc, target) else {
            return Ok(false);
        };
        match kind.as_str() {
            "checkbox" => {
                let next = !read_checked(self, doc, target);
                set_node_hidden_property(self, target, "__vanta_checked", Value::Bool(next));
            }
            "radio" => {
                set_radio_group(self, doc, target, true);
            }
            _ => return Ok(false),
        }
        let _ = self.dispatch_event(doc, target, "input", true, false)?;
        let _ = self.dispatch_event(doc, target, "change", true, false)?;
        Ok(true)
    }

    /// Reads the live checked state of a checkbox or radio input.
    pub fn control_checked(&mut self, doc: &Document, node: NodeId) -> bool {
        read_checked(self, doc, node)
    }

    /// Collects successful form control name/value pairs in document order.
    pub fn form_pairs(&mut self, doc: &Document, form: NodeId) -> Vec<(String, String)> {
        let mut pairs = Vec::new();
        for node in form_controls(doc, form) {
            let tag = element_tag_name(doc, node);
            if !matches!(tag.as_str(), "input" | "textarea" | "select") {
                continue;
            }
            if doc.has_attribute(node, "disabled").unwrap_or(false) {
                continue;
            }
            let Some(name) = doc
                .get_attribute(node, "name")
                .ok()
                .flatten()
                .filter(|name| !name.is_empty())
            else {
                continue;
            };
            let kind = if tag == "input" {
                doc.get_attribute(node, "type")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "text".to_string())
                    .to_ascii_lowercase()
            } else {
                tag.clone()
            };
            if matches!(
                kind.as_str(),
                "submit" | "button" | "reset" | "file" | "image"
            ) {
                continue;
            }
            let value = if matches!(kind.as_str(), "checkbox" | "radio") {
                if !self.control_checked(doc, node) {
                    continue;
                }
                doc.get_attribute(node, "value")
                    .ok()
                    .flatten()
                    .unwrap_or_else(|| "on".to_string())
            } else {
                self.control_value(doc, node).unwrap_or_default()
            };
            pairs.push((name, value));
        }
        pairs
    }

    /// Resolves a `FormData(form)` argument into name/value pairs.
    pub fn form_data_entries(
        &mut self,
        doc: &Document,
        value: &Value,
    ) -> Result<Vec<(String, String)>, JsError> {
        if value.is_null() || value.is_undefined() {
            return Ok(Vec::new());
        }
        let node = extract_node(self, value)?;
        if !doc.is_element_named(node, Namespace::Html, "form") {
            return Err(self.type_error("FormData argument must be a form element"));
        }
        Ok(self.form_pairs(doc, node))
    }

    /// Takes a queued `scrollIntoView` request, if any.
    pub fn take_pending_scroll_into_view(&mut self, doc: &Document) -> Option<(NodeId, String)> {
        let document = self.document_object(doc);
        let pending = {
            let mut borrow = document.borrow_mut();
            let value = match borrow.own_property("__vanta_pending_scroll_into_view") {
                Some(Property {
                    kind: PropertyKind::Data { value, .. },
                    ..
                }) => Some(value.clone()),
                _ => None,
            };
            if value.is_some() {
                borrow.remove_own("__vanta_pending_scroll_into_view");
            }
            value
        }?;
        let Value::Object(request) = pending else {
            return None;
        };
        let (node_value, block) = {
            let borrow = request.borrow();
            let node_value = match borrow.own_property("node") {
                Some(Property {
                    kind: PropertyKind::Data { value, .. },
                    ..
                }) => value.clone(),
                _ => return None,
            };
            let block = match borrow.own_property("block") {
                Some(Property {
                    kind: PropertyKind::Data { value, .. },
                    ..
                }) => value.primitive_to_string(),
                _ => "start".to_string(),
            };
            (node_value, block)
        };
        let node = extract_node(self, &node_value).ok()?;
        Some((node, block))
    }

    /// Takes the form queued by an un-prevented `submit` event, if any.
    /// The browser uses this to navigate to the form's action URL.
    pub fn take_pending_form_navigation(&mut self, doc: &Document) -> Option<NodeId> {
        let document = self.document_object(doc);
        let pending = {
            let mut borrow = document.borrow_mut();
            let value = match borrow.own_property("__vanta_pending_submit_form") {
                Some(Property {
                    kind: PropertyKind::Data { value, .. },
                    ..
                }) => Some(value.clone()),
                _ => None,
            };
            if value.is_some() {
                borrow.remove_own("__vanta_pending_submit_form");
            }
            value
        }?;
        extract_node(self, &pending).ok()
    }
}
