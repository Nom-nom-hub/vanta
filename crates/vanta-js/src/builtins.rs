//! Built-in objects, functions, prototypes, and global properties.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;

use crate::dom;
use crate::error::JsError;
use crate::json;
use crate::regex::{CompiledRegex, RegexError, RegexMatch};
use crate::runtime::{ConsoleLevel, ErrorKind, MAX_ARRAY_LENGTH, Runtime};
use crate::value::{
    BoundData, HostObject, NativeFn, ObjRef, Object, ObjectKind, PromiseData, Property,
    PropertyKind, Value, number_to_string,
};

#[path = "bigint_builtins.rs"]
mod bigint_builtins;
#[path = "proxy.rs"]
mod proxy;
#[path = "typed_arrays.rs"]
mod typed_arrays;

pub(crate) fn init(rt: &mut Runtime) {
    install_object(rt);
    install_function(rt);
    install_array(rt);
    install_string(rt);
    install_regexp(rt);
    install_number(rt);
    install_boolean(rt);
    install_math(rt);
    install_json(rt);
    install_errors(rt);
    install_promise(rt);
    bigint_builtins::install(rt);
    typed_arrays::install(rt);
    proxy::install(rt);
    crate::collections::init(rt);
    crate::date::init(rt);
    install_console(rt);
    install_globals(rt);
    install_timers(rt);
    install_event(rt);
    install_window(rt);
    crate::web::init(rt);
}

fn define_method(rt: &Runtime, target: &ObjRef, name: &str, length: usize, func: NativeFn) {
    let value = rt.make_native_function(name, length, func);
    target
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_global(rt: &Runtime, name: &str, value: Value) {
    rt.global
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn install_constructor(
    rt: &mut Runtime,
    name: &str,
    length: usize,
    proto: &ObjRef,
    func: NativeFn,
) -> Value {
    let value = rt.make_native_function(name, length, func);
    if let Value::Object(object) = &value {
        object.borrow_mut().define_property(
            "prototype",
            Property::data_with(Value::Object(proto.clone()), false, false, false),
        );
    }
    proto.borrow_mut().define_property(
        "constructor",
        Property::data_with(value.clone(), true, false, true),
    );
    define_global(rt, name, value.clone());
    value
}

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

fn this_object(rt: &mut Runtime, this: &Value) -> Result<Value, JsError> {
    if this.is_object() {
        Ok(this.clone())
    } else {
        Err(rt.type_error("method called on a non-object receiver"))
    }
}

fn require_callable(rt: &mut Runtime, value: &Value, what: &str) -> Result<Value, JsError> {
    if value.is_callable() {
        Ok(value.clone())
    } else {
        Err(rt.type_error(format!("{what} is not a function")))
    }
}

fn own_enumerable_keys(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
) -> Result<Vec<String>, JsError> {
    let keys = rt.own_property_keys(doc, value)?;
    let Value::Object(object) = value else {
        return Ok(Vec::new());
    };
    let (is_proxy, is_typed) = {
        let borrow = object.borrow();
        (
            matches!(borrow.kind, ObjectKind::Proxy { .. }),
            matches!(borrow.kind, ObjectKind::TypedArray { .. }),
        )
    };
    if is_proxy || is_typed {
        return Ok(keys);
    }
    let borrow = object.borrow();
    Ok(keys
        .into_iter()
        .filter(|key| {
            borrow
                .own_property(key)
                .is_some_and(|property| property.enumerable)
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Object
// ---------------------------------------------------------------------------

fn install_object(rt: &mut Runtime) {
    let proto = rt.intrinsics.object_proto.clone();
    let ctor = install_constructor(
        rt,
        "Object",
        1,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            match value {
                Value::Object(_) => Ok(value),
                Value::Null | Value::Undefined => Ok(Value::Object(rt.new_object())),
                other => {
                    let _ = rt.js_to_string(doc, &other)?;
                    Ok(Value::Object(rt.new_object()))
                }
            }
        }),
    );
    let Some(ctor_obj) = ctor.as_object().cloned() else {
        return;
    };

    define_method(
        rt,
        &ctor_obj,
        "keys",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            if !value.is_object() {
                return Err(rt.type_error("Object.keys called on a non-object"));
            }
            let keys: Vec<Value> = own_enumerable_keys(rt, doc, &value)?
                .into_iter()
                .map(Value::string)
                .collect();
            Ok(rt.new_array_value(keys))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "values",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            if !value.is_object() {
                return Err(rt.type_error("Object.values called on a non-object"));
            }
            let mut values = Vec::new();
            for key in own_enumerable_keys(rt, doc, &value)? {
                values.push(rt.get_property(doc, &value, &key)?);
            }
            Ok(rt.new_array_value(values))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "entries",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            if !value.is_object() {
                return Err(rt.type_error("Object.entries called on a non-object"));
            }
            let mut entries = Vec::new();
            for key in own_enumerable_keys(rt, doc, &value)? {
                let item = rt.get_property(doc, &value, &key)?;
                entries.push(rt.new_array_value(vec![Value::string(key), item]));
            }
            Ok(rt.new_array_value(entries))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "assign",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            if !target.is_object() {
                return Err(rt.type_error("Object.assign target must be an object"));
            }
            for source in args.iter().skip(1) {
                let Value::Object(source_obj) = source else {
                    continue;
                };
                if source_obj.borrow().is_callable() {
                    continue;
                }
                for key in own_enumerable_keys(rt, doc, source)? {
                    let item = rt.get_property(doc, source, &key)?;
                    rt.set_property(doc, &target, &key, item, true)?;
                }
            }
            Ok(target)
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "fromEntries",
        1,
        Rc::new(|rt, doc, _this, args| {
            let iterable = arg(args, 0);
            let items = rt.iterable_values(doc, &iterable)?;
            let object = rt.new_object();
            for item in items {
                let key_value = rt.get_property(doc, &item, "0")?;
                let value = rt.get_property(doc, &item, "1")?;
                let key = rt.js_to_string(doc, &key_value)?;
                rt.set_property(doc, &Value::Object(object.clone()), &key, value, true)?;
            }
            Ok(Value::Object(object))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "create",
        2,
        Rc::new(|rt, _doc, _this, args| {
            let proto_value = arg(args, 0);
            let proto = match proto_value {
                Value::Null => None,
                Value::Object(object) => Some(object),
                _ => return Err(rt.type_error("Object prototype may only be an Object or null")),
            };
            Ok(Value::Object(rt.new_object_with_proto(proto)))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "getPrototypeOf",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            match value {
                Value::Object(object) => {
                    let prototype = object.borrow().prototype.clone();
                    Ok(match prototype {
                        Some(proto) => Value::Object(proto),
                        None => Value::Null,
                    })
                }
                Value::Null | Value::Undefined => {
                    Err(rt.type_error("Cannot convert undefined or null to object"))
                }
                _ => {
                    let _ = rt.js_to_string(doc, &value)?;
                    Ok(Value::Object(rt.intrinsics.object_proto.clone()))
                }
            }
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "setPrototypeOf",
        2,
        Rc::new(|rt, _doc, _this, args| {
            let target = arg(args, 0);
            let proto_value = arg(args, 1);
            let Value::Object(object) = &target else {
                return Err(rt.type_error("Object.setPrototypeOf called on a non-object"));
            };
            let proto = match proto_value {
                Value::Null => None,
                Value::Object(proto_obj) => Some(proto_obj),
                _ => return Err(rt.type_error("Object prototype may only be an Object or null")),
            };
            if proto
                .as_ref()
                .is_some_and(|candidate| Rc::ptr_eq(candidate, object))
            {
                return Err(rt.type_error("Cyclic __proto__ value"));
            }
            object.borrow_mut().prototype = proto;
            Ok(target)
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "hasOwn",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let key_value = arg(args, 1);
            let key = rt.js_to_string(doc, &key_value)?;
            let Value::Object(object) = target else {
                return Err(rt.type_error("Cannot convert undefined or null to object"));
            };
            let has = object.borrow().own_property(&key).is_some();
            Ok(Value::Bool(has))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "is",
        2,
        Rc::new(|_rt, _doc, _this, args| Ok(Value::Bool(same_value(&arg(args, 0), &arg(args, 1))))),
    );
    define_method(
        rt,
        &ctor_obj,
        "getOwnPropertyNames",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            if !value.is_object() {
                return Err(rt.type_error("Object.getOwnPropertyNames called on a non-object"));
            }
            let keys: Vec<Value> = rt
                .own_property_keys(doc, &value)?
                .into_iter()
                .map(Value::string)
                .collect();
            Ok(rt.new_array_value(keys))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "freeze",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            if let Value::Object(object) = &value {
                let mut borrow = object.borrow_mut();
                borrow.frozen = true;
                for (_, property) in &mut borrow.properties {
                    property.configurable = false;
                    if let PropertyKind::Data { writable, .. } = &mut property.kind {
                        *writable = false;
                    }
                }
                let _ = doc;
            } else if value.is_null() || value.is_undefined() {
                return Err(rt.type_error("Cannot convert undefined or null to object"));
            }
            Ok(value)
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "isFrozen",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            let _ = doc;
            if value.is_null() || value.is_undefined() {
                return Err(rt.type_error("Cannot convert undefined or null to object"));
            }
            let frozen = match &value {
                Value::Object(object) => object.borrow().frozen,
                _ => true,
            };
            Ok(Value::Bool(frozen))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "defineProperty",
        3,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let key_value = arg(args, 1);
            let descriptor = arg(args, 2);
            let Value::Object(object) = &target else {
                return Err(rt.type_error("Object.defineProperty called on a non-object"));
            };
            let Value::Object(descriptor_obj) = &descriptor else {
                return Err(rt.type_error("Property description must be an object"));
            };
            let key = rt.js_to_string(doc, &key_value)?;
            let has = |name: &str| descriptor_obj.borrow().own_property(name).is_some();
            let flag =
                |rt: &mut Runtime, doc: &mut Document, name: &str| -> Result<bool, JsError> {
                    if has(name) {
                        let value = rt.get_property(doc, &descriptor, name)?;
                        Ok(value.truthy())
                    } else {
                        Ok(false)
                    }
                };
            let existing = object.borrow().own_property(&key).cloned();
            let enumerable = if has("enumerable") {
                flag(rt, doc, "enumerable")?
            } else {
                existing
                    .as_ref()
                    .is_some_and(|property| property.enumerable)
            };
            let configurable = if has("configurable") {
                flag(rt, doc, "configurable")?
            } else {
                existing
                    .as_ref()
                    .is_some_and(|property| property.configurable)
            };
            if has("get") || has("set") {
                let (mut get, mut set) = match &existing {
                    Some(Property {
                        kind: crate::value::PropertyKind::Accessor { get, set },
                        ..
                    }) => (get.clone(), set.clone()),
                    _ => (None, None),
                };
                if has("get") {
                    let value = rt.get_property(doc, &descriptor, "get")?;
                    if value.is_undefined() {
                        get = None;
                    } else if value.is_callable() {
                        get = Some(value);
                    } else {
                        return Err(rt.type_error("Getter must be a function"));
                    }
                }
                if has("set") {
                    let value = rt.get_property(doc, &descriptor, "set")?;
                    if value.is_undefined() {
                        set = None;
                    } else if value.is_callable() {
                        set = Some(value);
                    } else {
                        return Err(rt.type_error("Setter must be a function"));
                    }
                }
                object.borrow_mut().define_property(
                    key,
                    Property {
                        kind: crate::value::PropertyKind::Accessor { get, set },
                        enumerable,
                        configurable,
                    },
                );
            } else if has("value") || has("writable") {
                let (old_value, old_writable) = match &existing {
                    Some(Property {
                        kind: crate::value::PropertyKind::Data { value, writable },
                        ..
                    }) => (Some(value.clone()), *writable),
                    _ => (None, false),
                };
                let value = if has("value") {
                    rt.get_property(doc, &descriptor, "value")?
                } else {
                    old_value.unwrap_or(Value::Undefined)
                };
                let writable = if has("writable") {
                    flag(rt, doc, "writable")?
                } else {
                    old_writable
                };
                object.borrow_mut().define_property(
                    key,
                    Property {
                        kind: crate::value::PropertyKind::Data { value, writable },
                        enumerable,
                        configurable,
                    },
                );
            } else if let Some(mut property) = existing {
                property.enumerable = enumerable;
                property.configurable = configurable;
                object.borrow_mut().define_property(key, property);
            } else {
                object.borrow_mut().define_property(
                    key,
                    Property {
                        kind: crate::value::PropertyKind::Data {
                            value: Value::Undefined,
                            writable: false,
                        },
                        enumerable,
                        configurable,
                    },
                );
            }
            Ok(target)
        }),
    );

    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|_rt, _doc, this, _args| Ok(Value::string(object_to_string_tag(&this)))),
    );
    define_method(
        rt,
        &proto,
        "valueOf",
        0,
        Rc::new(|_rt, _doc, this, _args| Ok(this)),
    );
    define_method(
        rt,
        &proto,
        "hasOwnProperty",
        1,
        Rc::new(|rt, doc, this, args| {
            let key_value = arg(args, 0);
            let key = rt.js_to_string(doc, &key_value)?;
            if let Value::Object(object) = &this {
                let has = object.borrow().own_property(&key).is_some();
                Ok(Value::Bool(has))
            } else {
                Ok(Value::Bool(false))
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "propertyIsEnumerable",
        1,
        Rc::new(|rt, doc, this, args| {
            let key_value = arg(args, 0);
            let key = rt.js_to_string(doc, &key_value)?;
            let enumerable = match &this {
                Value::Object(object) => object
                    .borrow()
                    .own_property(&key)
                    .is_some_and(|property| property.enumerable),
                _ => false,
            };
            Ok(Value::Bool(enumerable))
        }),
    );
    define_method(
        rt,
        &proto,
        "isPrototypeOf",
        1,
        Rc::new(|rt, _doc, this, args| {
            let Value::Object(prototype) = &this else {
                return Ok(Value::Bool(false));
            };
            let target = arg(args, 0);
            let Value::Object(mut current) = target else {
                let _ = rt;
                return Ok(Value::Bool(false));
            };
            let mut guard = 0usize;
            loop {
                guard += 1;
                if guard > 10_000 {
                    return Err(rt.range_error("prototype chain is too deep"));
                }
                let next = current.borrow().prototype.clone();
                match next {
                    Some(next) => {
                        if Rc::ptr_eq(&next, prototype) {
                            return Ok(Value::Bool(true));
                        }
                        current = next;
                    }
                    None => return Ok(Value::Bool(false)),
                }
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "toLocaleString",
        0,
        Rc::new(|rt, doc, this, _args| {
            let to_string = rt.get_property(doc, &this, "toString")?;
            if to_string.is_callable() {
                rt.call_value(doc, &to_string, this, &[])
            } else {
                Ok(Value::string("[object Object]"))
            }
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "getOwnPropertyDescriptor",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let key = rt.js_to_string(doc, &arg(args, 1))?;
            let Value::Object(object) = target else {
                return Ok(Value::Undefined);
            };
            let Some(property) = object.borrow().own_property(&key).cloned() else {
                return Ok(Value::Undefined);
            };
            let descriptor = rt.new_object();
            match property.kind {
                PropertyKind::Data { value, writable } => {
                    descriptor.borrow_mut().set_data("value", value);
                    descriptor
                        .borrow_mut()
                        .set_data("writable", Value::Bool(writable));
                }
                PropertyKind::Accessor { get, set } => {
                    descriptor
                        .borrow_mut()
                        .set_data("get", get.unwrap_or(Value::Undefined));
                    descriptor
                        .borrow_mut()
                        .set_data("set", set.unwrap_or(Value::Undefined));
                }
            }
            descriptor
                .borrow_mut()
                .set_data("enumerable", Value::Bool(property.enumerable));
            descriptor
                .borrow_mut()
                .set_data("configurable", Value::Bool(property.configurable));
            Ok(Value::Object(descriptor))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "getOwnPropertySymbols",
        1,
        Rc::new(|rt, _doc, _this, args| {
            let value = arg(args, 0);
            if !value.is_object() {
                return Err(rt.type_error("Object.getOwnPropertySymbols called on a non-object"));
            }
            Ok(rt.new_array_value(Vec::new()))
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "isExtensible",
        1,
        Rc::new(|_rt, _doc, _this, args| {
            let value = arg(args, 0);
            match value {
                Value::Object(object) => Ok(Value::Bool(!object.borrow().frozen)),
                _ => Ok(Value::Bool(false)),
            }
        }),
    );
    define_method(
        rt,
        &ctor_obj,
        "preventExtensions",
        1,
        Rc::new(|rt, _doc, _this, args| {
            let value = arg(args, 0);
            let Value::Object(object) = &value else {
                return Err(rt.type_error("Object.preventExtensions called on a non-object"));
            };
            object.borrow_mut().frozen = true;
            Ok(value)
        }),
    );
}

fn object_to_string_tag(value: &Value) -> String {
    let tag = match value {
        Value::Undefined => "Undefined",
        Value::Null => "Null",
        Value::Bool(_) => "Boolean",
        Value::Number(_) => "Number",
        Value::String(_) => "String",
        Value::Object(object) => {
            let borrow = object.borrow();
            match &borrow.kind {
                ObjectKind::Array { .. } => "Array",
                ObjectKind::Native(_) | ObjectKind::Function(_) | ObjectKind::Bound(_) => {
                    "Function"
                }
                _ => {
                    return format!("[object {}]", borrow.class);
                }
            }
        }
    };
    format!("[object {tag}]")
}

fn same_value(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Undefined, Value::Undefined) => true,
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => {
            if a.is_nan() && b.is_nan() {
                true
            } else if *a == 0.0 && *b == 0.0 {
                a.is_sign_positive() == b.is_sign_positive()
            } else {
                a == b
            }
        }
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Function.prototype
// ---------------------------------------------------------------------------

fn install_function(rt: &mut Runtime) {
    let proto = rt.intrinsics.function_proto.clone();
    define_method(
        rt,
        &proto,
        "call",
        1,
        Rc::new(|rt, doc, this, args| {
            let callee = require_callable(rt, &this, "Function.prototype.call target")?;
            let this_arg = arg(args, 0);
            let call_args = if args.len() > 1 { &args[1..] } else { &[] };
            rt.call_value(doc, &callee, this_arg, call_args)
        }),
    );
    define_method(
        rt,
        &proto,
        "apply",
        2,
        Rc::new(|rt, doc, this, args| {
            let callee = require_callable(rt, &this, "Function.prototype.apply target")?;
            let this_arg = arg(args, 0);
            let arg_array = arg(args, 1);
            let mut call_args = Vec::new();
            match arg_array {
                Value::Null | Value::Undefined => {}
                Value::Object(object) => {
                    let length_value =
                        rt.get_property(doc, &Value::Object(object.clone()), "length")?;
                    let length = rt.js_to_number(doc, &length_value)?;
                    if length.is_finite() && length > 0.0 {
                        let count = (length as usize).min(1_000_000);
                        for index in 0..count {
                            call_args.push(rt.get_property(
                                doc,
                                &Value::Object(object.clone()),
                                &index.to_string(),
                            )?);
                        }
                    }
                }
                _ => return Err(rt.type_error("CreateListFromArrayLike called on non-object")),
            }
            rt.call_value(doc, &callee, this_arg, &call_args)
        }),
    );
    define_method(
        rt,
        &proto,
        "bind",
        1,
        Rc::new(|rt, _doc, this, args| {
            let callee = require_callable(rt, &this, "Function.prototype.bind target")?;
            let bound_this = arg(args, 0);
            let prefix = if args.len() > 1 {
                args[1..].to_vec()
            } else {
                Vec::new()
            };
            let length = match &callee {
                Value::Object(object) => match &object.borrow().kind {
                    ObjectKind::Native(native) => native.length.saturating_sub(prefix.len()),
                    ObjectKind::Function(function) => {
                        function.params.len().saturating_sub(prefix.len())
                    }
                    ObjectKind::Bound(bound) => bound.args.len().saturating_sub(prefix.len()),
                    _ => 0,
                },
                _ => 0,
            };
            let mut object = Object::new(Some(rt.intrinsics.function_proto.clone()));
            object.class = "Function".to_string();
            object.kind = ObjectKind::Bound(BoundData {
                target: callee,
                this: bound_this,
                args: prefix,
            });
            object.set_data("length", Value::Number(length as f64));
            object.set_data("name", Value::string("bound"));
            Ok(Value::Object(Rc::new(RefCell::new(object))))
        }),
    );
    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|_rt, _doc, _this, _args| Ok(Value::string("function () { [native code] }"))),
    );
    let ctor_proto = proto.clone();
    let _ = install_constructor(
        rt,
        "Function",
        1,
        &ctor_proto,
        Rc::new(|rt, doc, _this, args| {
            let mut params = Vec::new();
            if args.len() > 1 {
                for value in &args[..args.len() - 1] {
                    let text = rt.js_to_string(doc, value)?;
                    if !text.trim().is_empty() {
                        params.push(text);
                    }
                }
            }
            let body = match args.last() {
                Some(value) => rt.js_to_string(doc, value)?,
                None => String::new(),
            };
            let source_text = format!(
                "function anonymous({}\n) {{\n{}\n}}",
                params.join(","),
                body
            );
            let source = Rc::new(crate::source::SourceFile::new("<Function>", source_text));
            let program = crate::parser::parse_script(&source)
                .map_err(|error| rt.syntax_error(error.message))?;
            for stmt in &program.body {
                if let crate::ast::StmtKind::Function(function) = &stmt.kind {
                    return Ok(rt.create_function_value(
                        function,
                        rt.global_env.clone(),
                        source.clone(),
                    ));
                }
            }
            Err(rt.syntax_error("Function constructor produced no function body"))
        }),
    );
}

// ---------------------------------------------------------------------------
// Array
// ---------------------------------------------------------------------------

fn array_length(rt: &mut Runtime, doc: &mut Document, value: &Value) -> Result<usize, JsError> {
    let length_value = rt.get_property(doc, value, "length")?;
    let length = rt.js_to_number(doc, &length_value)?;
    if !length.is_finite() || length <= 0.0 {
        return Ok(0);
    }
    if length > f64::from(MAX_ARRAY_LENGTH) {
        return Err(rt.range_error("array length exceeds the supported limit"));
    }
    Ok(length as usize)
}

fn normalize_index(index: i64, length: usize) -> usize {
    if index < 0 {
        let sum = length as i64 + index;
        if sum < 0 { 0 } else { sum as usize }
    } else {
        (index as usize).min(length)
    }
}

fn install_array(rt: &mut Runtime) {
    let proto = rt.intrinsics.array_proto.clone();
    let array_ctor = install_constructor(
        rt,
        "Array",
        1,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            if args.len() == 1
                && let Value::Number(number) = args[0]
            {
                if !number.is_finite()
                    || number < 0.0
                    || number.fract() != 0.0
                    || number > f64::from(MAX_ARRAY_LENGTH)
                {
                    return Err(rt.range_error("Invalid array length"));
                }
                let length = number as u32;
                let mut object = Object::array(Some(rt.intrinsics.array_proto.clone()), length);
                object.class = "Array".to_string();
                let _ = doc;
                return Ok(Value::Object(Rc::new(RefCell::new(object))));
            }
            Ok(rt.new_array_value(args.to_vec()))
        }),
    );
    if let Some(ctor_obj) = array_ctor.as_object().cloned() {
        define_method(
            rt,
            &ctor_obj,
            "isArray",
            1,
            Rc::new(|_rt, _doc, _this, args| {
                let is_array = matches!(
                    arg(args, 0),
                    Value::Object(object) if matches!(object.borrow().kind, ObjectKind::Array { .. })
                );
                Ok(Value::Bool(is_array))
            }),
        );
    }

    if let Some(ctor_obj) = array_ctor.as_object().cloned() {
        define_method(
            rt,
            &ctor_obj,
            "from",
            1,
            Rc::new(|rt, doc, _this, args| {
                let source = arg(args, 0);
                let map_fn = args.get(1).cloned().filter(|value| !value.is_undefined());
                if let Some(callback) = &map_fn
                    && !callback.is_callable()
                {
                    return Err(rt.type_error("Array.from mapFn is not a function"));
                }
                let this_arg = arg(args, 2);
                let items = match &source {
                    Value::String(text) => text
                        .chars()
                        .map(|c| Value::string(c.to_string()))
                        .collect::<Vec<_>>(),
                    Value::Object(obj) => {
                        let is_array = matches!(obj.borrow().kind, ObjectKind::Array { .. });
                        let class = obj.borrow().class.clone();
                        let iterator_key = rt.get_property(doc, &source, "@@iterator")?;
                        if is_array
                            || iterator_key.is_callable()
                            || matches!(class.as_str(), "Map" | "Set" | "Generator" | "Iterator")
                        {
                            rt.iterable_values(doc, &source)?
                        } else {
                            let length_value = rt.get_property(doc, &source, "length")?;
                            let length = rt.js_to_number(doc, &length_value)?;
                            let length = if !length.is_finite() || length <= 0.0 {
                                0
                            } else if length > f64::from(MAX_ARRAY_LENGTH) {
                                return Err(
                                    rt.range_error("array length exceeds the supported limit")
                                );
                            } else {
                                length.trunc() as usize
                            };
                            let mut items = Vec::with_capacity(length);
                            for index in 0..length {
                                items.push(rt.get_property(doc, &source, &index.to_string())?);
                            }
                            items
                        }
                    }
                    _ => Vec::new(),
                };
                let mut out = Vec::with_capacity(items.len());
                for (index, item) in items.into_iter().enumerate() {
                    if let Some(callback) = &map_fn {
                        let mapped = rt.call_value(
                            doc,
                            callback,
                            this_arg.clone(),
                            &[item, Value::Number(index as f64)],
                        )?;
                        out.push(mapped);
                    } else {
                        out.push(item);
                    }
                }
                Ok(rt.new_array_value(out))
            }),
        );
    }

    define_method(
        rt,
        &proto,
        "push",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let mut length = array_length(rt, doc, &target)?;
            for item in args {
                rt.set_property(doc, &target, &length.to_string(), item.clone(), true)?;
                length += 1;
            }
            rt.set_property(doc, &target, "length", Value::Number(length as f64), true)?;
            Ok(Value::Number(length as f64))
        }),
    );
    define_method(
        rt,
        &proto,
        "pop",
        0,
        Rc::new(|rt, doc, this, _args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            if length == 0 {
                rt.set_property(doc, &target, "length", Value::Number(0.0), true)?;
                return Ok(Value::Undefined);
            }
            let index = length - 1;
            let key = index.to_string();
            let item = rt.get_property(doc, &target, &key)?;
            rt.delete_property(doc, &target, &key, false)?;
            rt.set_property(doc, &target, "length", Value::Number(index as f64), true)?;
            Ok(item)
        }),
    );
    define_method(
        rt,
        &proto,
        "shift",
        0,
        Rc::new(|rt, doc, this, _args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            if length == 0 {
                rt.set_property(doc, &target, "length", Value::Number(0.0), true)?;
                return Ok(Value::Undefined);
            }
            let first = rt.get_property(doc, &target, "0")?;
            for index in 1..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                rt.set_property(doc, &target, &(index - 1).to_string(), item, true)?;
            }
            let last_key = (length - 1).to_string();
            rt.delete_property(doc, &target, &last_key, false)?;
            rt.set_property(
                doc,
                &target,
                "length",
                Value::Number((length - 1) as f64),
                true,
            )?;
            Ok(first)
        }),
    );
    define_method(
        rt,
        &proto,
        "indexOf",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let search = arg(args, 0);
            let from_value = arg(args, 1);
            let from_number = rt.js_to_number(doc, &from_value)?;
            let length = array_length(rt, doc, &target)?;
            let start = if from_number.is_nan() || from_number < 0.0 {
                0
            } else {
                (from_number as usize).min(length)
            };
            for index in start..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                if strict_equals(&item, &search) {
                    return Ok(Value::Number(index as f64));
                }
            }
            Ok(Value::Number(-1.0))
        }),
    );
    define_method(
        rt,
        &proto,
        "includes",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let search = arg(args, 0);
            let from_value = arg(args, 1);
            let from_number = rt.js_to_number(doc, &from_value)?;
            let length = array_length(rt, doc, &target)?;
            let start = if from_number.is_nan() || from_number < 0.0 {
                0
            } else {
                (from_number as usize).min(length)
            };
            for index in start..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                if strict_equals(&item, &search)
                    || (matches!(item, Value::Number(n) if n.is_nan())
                        && matches!(search, Value::Number(n) if n.is_nan()))
                {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }),
    );
    define_method(
        rt,
        &proto,
        "join",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let separator_value = arg(args, 0);
            let separator = if separator_value.is_undefined() {
                ",".to_string()
            } else {
                rt.js_to_string(doc, &separator_value)?
            };
            let length = array_length(rt, doc, &target)?;
            let mut parts = Vec::new();
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                if item.is_nullish() {
                    parts.push(String::new());
                } else {
                    parts.push(rt.js_to_string(doc, &item)?);
                }
            }
            Ok(Value::string(parts.join(&separator)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|rt, doc, this, _args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            let mut parts = Vec::new();
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                if item.is_nullish() {
                    parts.push(String::new());
                } else {
                    parts.push(rt.js_to_string(doc, &item)?);
                }
            }
            Ok(Value::string(parts.join(",")))
        }),
    );
    define_method(
        rt,
        &proto,
        "slice",
        2,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            let start_value = arg(args, 0);
            let start_number = if start_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &start_value)?
            };
            let end_value = arg(args, 1);
            let end_number = if end_value.is_undefined() {
                length as f64
            } else {
                rt.js_to_number(doc, &end_value)?
            };
            let start = normalize_index(to_integer(start_number), length);
            let end = normalize_index(to_integer(end_number), length);
            let mut items = Vec::new();
            if start < end {
                for index in start..end {
                    items.push(rt.get_property(doc, &target, &index.to_string())?);
                }
            }
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "concat",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let mut items = Vec::new();
            let mut append =
                |rt: &mut Runtime, value: &Value, items: &mut Vec<Value>| -> Result<(), JsError> {
                    if let Value::Object(object) = value
                        && matches!(object.borrow().kind, ObjectKind::Array { .. })
                    {
                        let length = array_length(rt, doc, value)?;
                        for index in 0..length {
                            items.push(rt.get_property(doc, value, &index.to_string())?);
                        }
                        return Ok(());
                    }
                    items.push(value.clone());
                    Ok(())
                };
            append(rt, &target, &mut items)?;
            for value in args {
                append(rt, value, &mut items)?;
            }
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "reverse",
        0,
        Rc::new(|rt, doc, this, _args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            for index in 0..length / 2 {
                let other = length - 1 - index;
                let left = rt.get_property(doc, &target, &index.to_string())?;
                let right = rt.get_property(doc, &target, &other.to_string())?;
                rt.set_property(doc, &target, &index.to_string(), right, true)?;
                rt.set_property(doc, &target, &other.to_string(), left, true)?;
            }
            Ok(target)
        }),
    );
    define_method(
        rt,
        &proto,
        "unshift",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            let count = args.len();
            let mut index = length;
            while index > 0 {
                index -= 1;
                let item = rt.get_property(doc, &target, &index.to_string())?;
                rt.set_property(doc, &target, &(index + count).to_string(), item, true)?;
            }
            for (offset, item) in args.iter().enumerate() {
                rt.set_property(doc, &target, &offset.to_string(), item.clone(), true)?;
            }
            rt.set_property(
                doc,
                &target,
                "length",
                Value::Number((length + count) as f64),
                true,
            )?;
            Ok(Value::Number((length + count) as f64))
        }),
    );
    define_method(
        rt,
        &proto,
        "splice",
        2,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            let start_number = rt.js_to_number(doc, &arg(args, 0))?;
            let start = if start_number.is_nan() {
                0
            } else if start_number < 0.0 {
                ((length as isize) + start_number.trunc() as isize).max(0) as usize
            } else {
                (start_number.trunc() as usize).min(length)
            };
            let delete_count = if args.len() < 2 {
                length - start
            } else {
                let n = rt.js_to_number(doc, &arg(args, 1))?;
                if n.is_nan() || n <= 0.0 {
                    0
                } else if n.is_infinite() {
                    length - start
                } else {
                    (n.trunc() as usize).min(length - start)
                }
            };
            let mut removed = Vec::with_capacity(delete_count);
            for i in 0..delete_count {
                removed.push(rt.get_property(doc, &target, &(start + i).to_string())?);
            }
            let items: Vec<Value> = if args.len() > 2 {
                args[2..].to_vec()
            } else {
                Vec::new()
            };
            let mut existing = Vec::with_capacity(length);
            for i in 0..length {
                existing.push(rt.get_property(doc, &target, &i.to_string())?);
            }
            let mut next = Vec::with_capacity(length - delete_count + items.len());
            next.extend(existing.drain(..start));
            next.extend(items.iter().cloned());
            next.extend(existing.drain(delete_count..));
            for i in 0..length {
                rt.delete_property(doc, &target, &i.to_string(), false)?;
            }
            for (i, item) in next.iter().enumerate() {
                rt.set_property(doc, &target, &i.to_string(), item.clone(), true)?;
            }
            rt.set_property(
                doc,
                &target,
                "length",
                Value::Number(next.len() as f64),
                true,
            )?;
            Ok(rt.new_array_value(removed))
        }),
    );
    define_method(
        rt,
        &proto,
        "forEach",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item, Value::Number(index as f64), target.clone()],
                )?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "map",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            let mut items = Vec::with_capacity(length);
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                items.push(rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item, Value::Number(index as f64), target.clone()],
                )?);
            }
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "filter",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            let mut items = Vec::new();
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                let keep = rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item.clone(), Value::Number(index as f64), target.clone()],
                )?;
                if keep.truthy() {
                    items.push(item);
                }
            }
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "reduce",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let length = array_length(rt, doc, &target)?;
            let mut index = 0usize;
            let mut acc = if args.len() >= 2 {
                args[1].clone()
            } else {
                if length == 0 {
                    return Err(rt.type_error("Reduce of empty array with no initial value"));
                }
                index = 1;
                rt.get_property(doc, &target, "0")?
            };
            while index < length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                acc = rt.call_value(
                    doc,
                    &callback,
                    Value::Undefined,
                    &[acc, item, Value::Number(index as f64), target.clone()],
                )?;
                index += 1;
            }
            Ok(acc)
        }),
    );
    define_method(
        rt,
        &proto,
        "some",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                let result = rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item, Value::Number(index as f64), target.clone()],
                )?;
                if result.truthy() {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }),
    );
    define_method(
        rt,
        &proto,
        "every",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                let result = rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item, Value::Number(index as f64), target.clone()],
                )?;
                if !result.truthy() {
                    return Ok(Value::Bool(false));
                }
            }
            Ok(Value::Bool(true))
        }),
    );
    define_method(
        rt,
        &proto,
        "find",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                let result = rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item.clone(), Value::Number(index as f64), target.clone()],
                )?;
                if result.truthy() {
                    return Ok(item);
                }
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "sort",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let compare = match arg(args, 0) {
                Value::Undefined => None,
                other => Some(require_callable(rt, &other, "comparefn")?),
            };
            let length = array_length(rt, doc, &target)?;
            let mut items = Vec::with_capacity(length);
            for index in 0..length {
                items.push(rt.get_property(doc, &target, &index.to_string())?);
            }
            // Stable O(n log n) merge sort; comparator errors propagate.
            merge_sort_values(rt, doc, &mut items, &compare)?;
            for (index, item) in items.into_iter().enumerate() {
                rt.set_property(doc, &target, &index.to_string(), item, true)?;
            }
            Ok(target)
        }),
    );
    define_method(
        rt,
        &proto,
        "findIndex",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                let result = rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item, Value::Number(index as f64), target.clone()],
                )?;
                if result.truthy() {
                    return Ok(Value::Number(index as f64));
                }
            }
            Ok(Value::Number(-1.0))
        }),
    );
    define_method(
        rt,
        &proto,
        "at",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            let index_value = rt.js_to_number(doc, &arg(args, 0))?;
            if index_value.is_nan() {
                return rt.get_property(doc, &target, "0");
            }
            let index = index_value.trunc() as i64;
            let index = if index < 0 {
                length as i64 + index
            } else {
                index
            };
            if index < 0 || index >= length as i64 {
                return Ok(Value::Undefined);
            }
            rt.get_property(doc, &target, &index.to_string())
        }),
    );
    define_method(
        rt,
        &proto,
        "flat",
        0,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let depth_value = arg(args, 0);
            let depth = if depth_value.is_undefined() {
                1i64
            } else {
                let number = rt.js_to_number(doc, &depth_value)?;
                if number.is_nan() || number <= 0.0 {
                    0
                } else if number.is_infinite() {
                    99
                } else {
                    number.trunc().min(99.0) as i64
                }
            };
            let items = flatten_array(rt, doc, &target, depth)?;
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "flatMap",
        1,
        Rc::new(|rt, doc, this, args| {
            let target = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let length = array_length(rt, doc, &target)?;
            let mut out = Vec::new();
            for index in 0..length {
                let item = rt.get_property(doc, &target, &index.to_string())?;
                let mapped = rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item, Value::Number(index as f64), target.clone()],
                )?;
                if let Value::Object(object) = &mapped
                    && matches!(object.borrow().kind, ObjectKind::Array { .. })
                {
                    let nested = flatten_array(rt, doc, &mapped, 1)?;
                    out.extend(nested);
                } else {
                    out.push(mapped);
                }
            }
            Ok(rt.new_array_value(out))
        }),
    );
    define_method(
        rt,
        &proto,
        "@@iterator",
        0,
        Rc::new(|rt, doc, this, _args| {
            let target = this_object(rt, &this)?;
            let length = array_length(rt, doc, &target)?;
            let mut items = Vec::with_capacity(length);
            for index in 0..length {
                items.push(rt.get_property(doc, &target, &index.to_string())?);
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
}

fn flatten_array(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
    depth: i64,
) -> Result<Vec<Value>, JsError> {
    let length = array_length(rt, doc, value)?;
    let mut out = Vec::new();
    for index in 0..length {
        rt.consume_step()?;
        let item = rt.get_property(doc, value, &index.to_string())?;
        if depth > 0
            && let Value::Object(object) = &item
            && matches!(object.borrow().kind, ObjectKind::Array { .. })
        {
            let nested = flatten_array(rt, doc, &item, depth - 1)?;
            out.extend(nested);
        } else {
            out.push(item);
        }
    }
    Ok(out)
}

fn merge_sort_values(
    rt: &mut Runtime,
    doc: &mut Document,
    items: &mut [Value],
    compare: &Option<Value>,
) -> Result<(), JsError> {
    if items.len() <= 1 {
        return Ok(());
    }
    let mid = items.len() / 2;
    merge_sort_values(rt, doc, &mut items[..mid], compare)?;
    merge_sort_values(rt, doc, &mut items[mid..], compare)?;
    let left = items[..mid].to_vec();
    let right = items[mid..].to_vec();
    let mut left_index = 0usize;
    let mut right_index = 0usize;
    let mut out_index = 0usize;
    while left_index < left.len() && right_index < right.len() {
        rt.consume_step()?;
        let order = compare_sort_values(rt, doc, &left[left_index], &right[right_index], compare)?;
        if order == std::cmp::Ordering::Greater {
            items[out_index] = right[right_index].clone();
            right_index += 1;
        } else {
            // Equal values take the left item first to keep the sort stable.
            items[out_index] = left[left_index].clone();
            left_index += 1;
        }
        out_index += 1;
    }
    if left_index < left.len() {
        items[out_index..].clone_from_slice(&left[left_index..]);
    } else if right_index < right.len() {
        items[out_index..].clone_from_slice(&right[right_index..]);
    }
    Ok(())
}

fn compare_sort_values(
    rt: &mut Runtime,
    doc: &mut Document,
    left: &Value,
    right: &Value,
    compare: &Option<Value>,
) -> Result<std::cmp::Ordering, JsError> {
    if let Some(callback) = compare {
        let result = rt.call_value(
            doc,
            callback,
            Value::Undefined,
            &[left.clone(), right.clone()],
        )?;
        let number = rt.js_to_number(doc, &result)?;
        if number < 0.0 {
            Ok(std::cmp::Ordering::Less)
        } else if number > 0.0 {
            Ok(std::cmp::Ordering::Greater)
        } else {
            Ok(std::cmp::Ordering::Equal)
        }
    } else {
        let left_key = string_sort_key(rt, doc, left)?;
        let right_key = string_sort_key(rt, doc, right)?;
        Ok(left_key.cmp(&right_key))
    }
}

fn string_sort_key(rt: &mut Runtime, doc: &mut Document, value: &Value) -> Result<String, JsError> {
    if value.is_undefined() {
        return Ok("\u{10FFFF}".to_string());
    }
    rt.js_to_string(doc, value)
}

fn to_integer(value: f64) -> i64 {
    if value.is_nan() {
        0
    } else if value >= i64::MAX as f64 {
        i64::MAX
    } else if value <= i64::MIN as f64 {
        i64::MIN
    } else {
        value.trunc() as i64
    }
}

fn strict_equals(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Undefined, Value::Undefined) => true,
        (Value::Null, Value::Null) => true,
        (Value::Bool(a), Value::Bool(b)) => a == b,
        (Value::Number(a), Value::Number(b)) => a == b,
        (Value::String(a), Value::String(b)) => a == b,
        (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// String
// ---------------------------------------------------------------------------

fn char_slice(chars: &[char], start: i64, end: i64) -> String {
    let length = chars.len() as i64;
    let norm = |index: i64| -> usize {
        if index < 0 {
            let sum = length + index;
            if sum < 0 { 0 } else { sum as usize }
        } else {
            (index as usize).min(chars.len())
        }
    };
    let start = norm(start);
    let end = norm(end);
    if start >= end {
        String::new()
    } else {
        chars[start..end].iter().collect()
    }
}

fn find_subsequence(haystack: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(haystack.len()));
    }
    if needle.len() > haystack.len() {
        return None;
    }
    let last_start = haystack.len() - needle.len();
    let mut index = from.min(last_start + 1);
    while index <= last_start {
        if haystack[index..index + needle.len()] == *needle {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn string_chars(rt: &mut Runtime, doc: &mut Document, this: &Value) -> Result<Vec<char>, JsError> {
    let text = rt.js_to_string(doc, this)?;
    Ok(text.chars().collect())
}

fn install_string(rt: &mut Runtime) {
    let proto = rt.intrinsics.string_proto.clone();
    let ctor = install_constructor(
        rt,
        "String",
        1,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            if args.is_empty() {
                return Ok(Value::string(""));
            }
            let text = rt.js_to_string(doc, &args[0])?;
            Ok(Value::string(text))
        }),
    );
    if let Some(ctor_obj) = ctor.as_object().cloned() {
        define_method(
            rt,
            &ctor_obj,
            "fromCharCode",
            1,
            Rc::new(|rt, doc, _this, args| {
                let mut out = String::new();
                for value in args {
                    let code = rt.js_to_number(doc, value)?;
                    let code = if code.is_finite() {
                        ((code.trunc() as i64) & 0xFFFF) as u32
                    } else {
                        0
                    };
                    out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                }
                Ok(Value::string(out))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "fromCodePoint",
            1,
            Rc::new(|rt, doc, _this, args| {
                let mut out = String::new();
                for value in args {
                    let code = rt.js_to_number(doc, value)?;
                    if !code.is_finite()
                        || code < 0.0
                        || code.fract() != 0.0
                        || code > 0x10FFFF as f64
                    {
                        return Err(rt.range_error("Invalid code point"));
                    }
                    out.push(char::from_u32(code as u32).unwrap_or('\u{FFFD}'));
                }
                Ok(Value::string(out))
            }),
        );
    }

    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|rt, doc, this, _args| Ok(Value::string(rt.js_to_string(doc, &this)?))),
    );
    define_method(
        rt,
        &proto,
        "valueOf",
        0,
        Rc::new(|rt, doc, this, _args| Ok(Value::string(rt.js_to_string(doc, &this)?))),
    );
    define_method(
        rt,
        &proto,
        "charAt",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let index_value = arg(args, 0);
            let index = rt.js_to_number(doc, &index_value)?;
            let index = to_integer(index);
            if index < 0 || index as usize >= chars.len() {
                return Ok(Value::string(""));
            }
            Ok(Value::string(chars[index as usize].to_string()))
        }),
    );
    define_method(
        rt,
        &proto,
        "charCodeAt",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let index_value = arg(args, 0);
            let index = rt.js_to_number(doc, &index_value)?;
            let index = to_integer(index);
            if index < 0 || index as usize >= chars.len() {
                return Ok(Value::Number(f64::NAN));
            }
            Ok(Value::Number(chars[index as usize] as u32 as f64))
        }),
    );
    define_method(
        rt,
        &proto,
        "codePointAt",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let index_value = arg(args, 0);
            let index = rt.js_to_number(doc, &index_value)?;
            let index = to_integer(index);
            if index < 0 || index as usize >= chars.len() {
                return Ok(Value::Undefined);
            }
            Ok(Value::Number(chars[index as usize] as u32 as f64))
        }),
    );
    define_method(
        rt,
        &proto,
        "at",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let index_value = arg(args, 0);
            let index = rt.js_to_number(doc, &index_value)?;
            let mut index = to_integer(index);
            if index < 0 {
                index += chars.len() as i64;
            }
            if index < 0 || index as usize >= chars.len() {
                return Ok(Value::Undefined);
            }
            Ok(Value::string(chars[index as usize].to_string()))
        }),
    );
    define_method(
        rt,
        &proto,
        "indexOf",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let search_value = arg(args, 0);
            let search_text = rt.js_to_string(doc, &search_value)?;
            let needle: Vec<char> = search_text.chars().collect();
            let from_value = arg(args, 1);
            let from_number = if from_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &from_value)?
            };
            let from = if from_number.is_nan() || from_number < 0.0 {
                0
            } else {
                (from_number as usize).min(chars.len())
            };
            match find_subsequence(&chars, &needle, from) {
                Some(index) => Ok(Value::Number(index as f64)),
                None => Ok(Value::Number(-1.0)),
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "lastIndexOf",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let search_value = arg(args, 0);
            let search_text = rt.js_to_string(doc, &search_value)?;
            let needle: Vec<char> = search_text.chars().collect();
            let mut best: Option<usize> = None;
            if needle.is_empty() {
                return Ok(Value::Number(chars.len() as f64));
            }
            let last_start = chars.len().saturating_sub(needle.len());
            let mut index = 0;
            while index <= last_start {
                if chars[index..index + needle.len()] == needle[..] {
                    best = Some(index);
                }
                index += 1;
            }
            match best {
                Some(index) => Ok(Value::Number(index as f64)),
                None => Ok(Value::Number(-1.0)),
            }
        }),
    );
    define_method(
        rt,
        &proto,
        "includes",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let search_value = arg(args, 0);
            let search_text = rt.js_to_string(doc, &search_value)?;
            let needle: Vec<char> = search_text.chars().collect();
            let from_value = arg(args, 1);
            let from_number = rt.js_to_number(doc, &from_value)?;
            let from = if from_number.is_nan() || from_number < 0.0 {
                0
            } else {
                (from_number as usize).min(chars.len())
            };
            Ok(Value::Bool(
                find_subsequence(&chars, &needle, from).is_some(),
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "startsWith",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let search_value = arg(args, 0);
            let search_text = rt.js_to_string(doc, &search_value)?;
            let needle: Vec<char> = search_text.chars().collect();
            let pos_value = arg(args, 1);
            let pos_number = rt.js_to_number(doc, &pos_value)?;
            let pos = if pos_number.is_nan() || pos_number < 0.0 {
                0
            } else {
                (pos_number as usize).min(chars.len())
            };
            Ok(Value::Bool(
                pos + needle.len() <= chars.len() && chars[pos..pos + needle.len()] == needle[..],
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "endsWith",
        1,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let search_value = arg(args, 0);
            let search_text = rt.js_to_string(doc, &search_value)?;
            let needle: Vec<char> = search_text.chars().collect();
            let end_value = arg(args, 1);
            let end_number = if end_value.is_undefined() {
                chars.len() as f64
            } else {
                rt.js_to_number(doc, &end_value)?
            };
            let end = if end_number.is_nan() || end_number < 0.0 {
                0
            } else {
                (end_number as usize).min(chars.len())
            };
            Ok(Value::Bool(
                needle.len() <= end && chars[end - needle.len()..end] == needle[..],
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "slice",
        2,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let start_value = arg(args, 0);
            let start_number = if start_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &start_value)?
            };
            let end_value = arg(args, 1);
            let end_number = if end_value.is_undefined() {
                chars.len() as f64
            } else {
                rt.js_to_number(doc, &end_value)?
            };
            Ok(Value::string(char_slice(
                &chars,
                to_integer(start_number),
                to_integer(end_number),
            )))
        }),
    );
    define_method(
        rt,
        &proto,
        "substr",
        2,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let length = chars.len() as f64;
            let start_value = arg(args, 0);
            let start_number = if start_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &start_value)?
            };
            let mut start = if start_number.is_nan() {
                0.0
            } else {
                start_number.trunc()
            };
            if start < 0.0 {
                start = (length + start).max(0.0);
            }
            let start = start.min(length) as usize;
            let count_value = arg(args, 1);
            let mut count = if count_value.is_undefined() {
                length - start as f64
            } else {
                let n = rt.js_to_number(doc, &count_value)?;
                if n.is_nan() { 0.0 } else { n.trunc() }
            };
            if count < 0.0 {
                count = 0.0;
            }
            let end = (start + count as usize).min(chars.len());
            Ok(Value::string(chars[start..end].iter().collect::<String>()))
        }),
    );
    define_method(
        rt,
        &proto,
        "substring",
        2,
        Rc::new(|rt, doc, this, args| {
            let chars = string_chars(rt, doc, &this)?;
            let start_value = arg(args, 0);
            let start = if start_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &start_value)?
            };
            let end_value = arg(args, 1);
            let end = if end_value.is_undefined() {
                chars.len() as f64
            } else {
                rt.js_to_number(doc, &end_value)?
            };
            let clamp = |value: f64| -> usize {
                if value.is_nan() || value < 0.0 {
                    0
                } else {
                    (value.trunc() as usize).min(chars.len())
                }
            };
            let mut start = clamp(start);
            let mut end = clamp(end);
            if start > end {
                std::mem::swap(&mut start, &mut end);
            }
            Ok(Value::string(chars[start..end].iter().collect::<String>()))
        }),
    );
    define_method(
        rt,
        &proto,
        "toUpperCase",
        0,
        Rc::new(|rt, doc, this, _args| {
            let text = rt.js_to_string(doc, &this)?;
            Ok(Value::string(text.to_uppercase()))
        }),
    );
    define_method(
        rt,
        &proto,
        "toLowerCase",
        0,
        Rc::new(|rt, doc, this, _args| {
            let text = rt.js_to_string(doc, &this)?;
            Ok(Value::string(text.to_lowercase()))
        }),
    );
    define_method(
        rt,
        &proto,
        "trim",
        0,
        Rc::new(|rt, doc, this, _args| {
            let text = rt.js_to_string(doc, &this)?;
            Ok(Value::string(text.trim().to_string()))
        }),
    );
    define_method(
        rt,
        &proto,
        "trimStart",
        0,
        Rc::new(|rt, doc, this, _args| {
            let text = rt.js_to_string(doc, &this)?;
            Ok(Value::string(text.trim_start().to_string()))
        }),
    );
    define_method(
        rt,
        &proto,
        "trimEnd",
        0,
        Rc::new(|rt, doc, this, _args| {
            let text = rt.js_to_string(doc, &this)?;
            Ok(Value::string(text.trim_end().to_string()))
        }),
    );
    define_method(
        rt,
        &proto,
        "concat",
        1,
        Rc::new(|rt, doc, this, args| {
            let mut text = rt.js_to_string(doc, &this)?;
            for value in args {
                text.push_str(&rt.js_to_string(doc, value)?);
            }
            Ok(Value::string(text))
        }),
    );
    define_method(
        rt,
        &proto,
        "repeat",
        1,
        Rc::new(|rt, doc, this, args| {
            let text = rt.js_to_string(doc, &this)?;
            let count_value = arg(args, 0);
            let count = rt.js_to_number(doc, &count_value)?;
            if count.is_nan() {
                return Ok(Value::string(""));
            }
            if count < 0.0 || !count.is_finite() {
                return Err(rt.range_error("Invalid count value"));
            }
            let count = count.trunc() as usize;
            if count.saturating_mul(text.len()) > 1_000_000 {
                return Err(rt.range_error("repeat result is too large"));
            }
            Ok(Value::string(text.repeat(count)))
        }),
    );
    define_method(
        rt,
        &proto,
        "split",
        2,
        Rc::new(|rt, doc, this, args| {
            let text = rt.js_to_string(doc, &this)?;
            let separator_value = arg(args, 0);
            let limit_value = arg(args, 1);
            let limit = if limit_value.is_undefined() {
                usize::MAX
            } else {
                let number = rt.js_to_number(doc, &limit_value)?;
                if number.is_nan() || number <= 0.0 {
                    0
                } else if !number.is_finite() {
                    usize::MAX
                } else {
                    number.trunc() as usize
                }
            };
            if limit == 0 {
                return Ok(rt.new_array_value(Vec::new()));
            }
            let parts: Vec<String> = if separator_value.is_undefined() {
                vec![text]
            } else if let Some((source, flags)) = regexp_info(&separator_value) {
                let regex = compile_regex(rt, &source, &flags)?;
                split_regex(rt, &regex, &text, limit)?
            } else {
                let separator = rt.js_to_string(doc, &separator_value)?;
                if separator.is_empty() {
                    text.chars().map(|ch| ch.to_string()).collect()
                } else {
                    text.split(&separator).map(str::to_string).collect()
                }
            };
            let items: Vec<Value> = parts.into_iter().take(limit).map(Value::string).collect();
            Ok(rt.new_array_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "replace",
        2,
        Rc::new(|rt, doc, this, args| replace_impl(rt, doc, &this, args, false)),
    );
    define_method(
        rt,
        &proto,
        "replaceAll",
        2,
        Rc::new(|rt, doc, this, args| replace_impl(rt, doc, &this, args, true)),
    );
    define_method(
        rt,
        &proto,
        "padStart",
        1,
        Rc::new(|rt, doc, this, args| pad_impl(rt, doc, &this, args, true)),
    );
    define_method(
        rt,
        &proto,
        "padEnd",
        1,
        Rc::new(|rt, doc, this, args| pad_impl(rt, doc, &this, args, false)),
    );
    define_method(
        rt,
        &proto,
        "match",
        1,
        Rc::new(|rt, doc, this, args| match_impl(rt, doc, &this, args)),
    );
}

fn regexp_info(value: &Value) -> Option<(String, String)> {
    let Value::Object(object) = value else {
        return None;
    };
    let borrow = object.borrow();
    if borrow.class != "RegExp" {
        return None;
    }
    let source = match borrow.own_property("source").map(|property| &property.kind) {
        Some(PropertyKind::Data {
            value: Value::String(text),
            ..
        }) => text.to_string(),
        _ => return None,
    };
    let flags = match borrow.own_property("flags").map(|property| &property.kind) {
        Some(PropertyKind::Data {
            value: Value::String(text),
            ..
        }) => text.to_string(),
        _ => String::new(),
    };
    Some((source, flags))
}

fn compile_regex(rt: &mut Runtime, source: &str, flags: &str) -> Result<CompiledRegex, JsError> {
    crate::regex::compile(source, flags).map_err(|error| match error {
        RegexError::Complexity => rt.range_error(error.message()),
        RegexError::Syntax(_) | RegexError::Unsupported(_) => rt.syntax_error(error.message()),
    })
}

fn find_regex(
    rt: &mut Runtime,
    regex: &CompiledRegex,
    text: &str,
    from: usize,
) -> Result<Option<RegexMatch>, JsError> {
    regex.find(text, from).map_err(|error| match error {
        RegexError::Complexity => rt.range_error(error.message()),
        RegexError::Syntax(_) | RegexError::Unsupported(_) => rt.syntax_error(error.message()),
    })
}

fn match_impl(
    rt: &mut Runtime,
    doc: &mut Document,
    this: &Value,
    args: &[Value],
) -> Result<Value, JsError> {
    let text = rt.js_to_string(doc, this)?;
    let pattern_value = arg(args, 0);
    let (source, flags) = if pattern_value.is_undefined() {
        (String::new(), String::new())
    } else if let Some((source, flags)) = regexp_info(&pattern_value) {
        (source, flags)
    } else {
        (rt.js_to_string(doc, &pattern_value)?, String::new())
    };
    let regex = compile_regex(rt, &source, &flags)?;
    let chars: Vec<char> = text.chars().collect();
    if regex.flags.global {
        let mut items = Vec::new();
        let mut cursor = 0usize;
        while cursor <= chars.len() {
            let Some(found) = find_regex(rt, &regex, &text, cursor)? else {
                break;
            };
            items.push(Value::string(
                chars[found.start..found.end].iter().collect::<String>(),
            ));
            if items.len() > 10_000 {
                return Err(rt.range_error("regular expression match limit exceeded"));
            }
            if found.end == found.start {
                cursor = found.end + 1;
            } else {
                cursor = found.end;
            }
        }
        if items.is_empty() {
            Ok(Value::Null)
        } else {
            Ok(rt.new_array_value(items))
        }
    } else {
        let Some(found) = find_regex(rt, &regex, &text, 0)? else {
            return Ok(Value::Null);
        };
        let mut items = Vec::with_capacity(found.captures.len());
        for capture in &found.captures {
            items.push(match capture {
                Some((start, end)) => Value::string(chars[*start..*end].iter().collect::<String>()),
                None => Value::Undefined,
            });
        }
        let array = rt.new_array(items);
        {
            let mut object = array.borrow_mut();
            object.set_data("index", Value::Number(found.start as f64));
            object.set_data("input", Value::string(text));
            object.set_data("groups", Value::Undefined);
        }
        Ok(Value::Object(array))
    }
}

fn regex_last_index(rt: &mut Runtime, doc: &mut Document, this: &Value) -> Result<usize, JsError> {
    let value = rt.get_property(doc, this, "lastIndex")?;
    let number = rt.js_to_number(doc, &value)?;
    if number.is_finite() && number > 0.0 {
        Ok(number.trunc() as usize)
    } else {
        Ok(0)
    }
}

fn regex_exec_impl(
    rt: &mut Runtime,
    doc: &mut Document,
    this: &Value,
    args: &[Value],
) -> Result<Option<Value>, JsError> {
    let Some((source, flags)) = regexp_info(this) else {
        return Err(rt.type_error("RegExp method called on a non-RegExp receiver"));
    };
    let regex = compile_regex(rt, &source, &flags)?;
    let input_value = arg(args, 0);
    let text = rt.js_to_string(doc, &input_value)?;
    let chars: Vec<char> = text.chars().collect();
    let start = if regex.flags.global || regex.flags.sticky {
        regex_last_index(rt, doc, this)?
    } else {
        0
    };
    let found = find_regex(rt, &regex, &text, start)?;
    if regex.flags.global || regex.flags.sticky {
        let next = found.as_ref().map_or(0, |found| found.end);
        if let Value::Object(object) = this {
            object
                .borrow_mut()
                .set_data("lastIndex", Value::Number(next as f64));
        }
    }
    let Some(found) = found else {
        return Ok(None);
    };
    let mut items = Vec::with_capacity(found.captures.len());
    for capture in &found.captures {
        items.push(match capture {
            Some((start, end)) => Value::string(chars[*start..*end].iter().collect::<String>()),
            None => Value::Undefined,
        });
    }
    let array = rt.new_array(items);
    {
        let mut object = array.borrow_mut();
        object.set_data("index", Value::Number(found.start as f64));
        object.set_data("input", Value::string(text));
        object.set_data("groups", Value::Undefined);
    }
    Ok(Some(Value::Object(array)))
}

fn install_regexp(rt: &mut Runtime) {
    let proto = rt.intrinsics.regexp_proto.clone();
    let _ = install_constructor(
        rt,
        "RegExp",
        2,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            let pattern_value = arg(args, 0);
            let flags_value = arg(args, 1);
            let (source, flags) =
                if let Some((source, existing_flags)) = regexp_info(&pattern_value) {
                    let flags = if flags_value.is_undefined() {
                        existing_flags
                    } else {
                        rt.js_to_string(doc, &flags_value)?
                    };
                    (source, flags)
                } else {
                    let source = if pattern_value.is_undefined() {
                        String::new()
                    } else {
                        rt.js_to_string(doc, &pattern_value)?
                    };
                    let flags = if flags_value.is_undefined() {
                        String::new()
                    } else {
                        rt.js_to_string(doc, &flags_value)?
                    };
                    (source, flags)
                };
            compile_regex(rt, &source, &flags)?;
            Ok(Value::Object(rt.new_regexp_object(&source, &flags)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|rt, doc, this, _args| {
            let Some((source, flags)) = regexp_info(&this) else {
                return Err(rt.type_error("RegExp.prototype.toString requires a RegExp receiver"));
            };
            let _ = doc;
            Ok(Value::string(format!("/{source}/{flags}")))
        }),
    );
    define_method(
        rt,
        &proto,
        "test",
        1,
        Rc::new(|rt, doc, this, args| {
            Ok(Value::Bool(
                regex_exec_impl(rt, doc, &this, args)?.is_some(),
            ))
        }),
    );
    define_method(
        rt,
        &proto,
        "exec",
        1,
        Rc::new(|rt, doc, this, args| {
            Ok(regex_exec_impl(rt, doc, &this, args)?.unwrap_or(Value::Null))
        }),
    );
}

fn replace_impl(
    rt: &mut Runtime,
    doc: &mut Document,
    this: &Value,
    args: &[Value],
    all: bool,
) -> Result<Value, JsError> {
    let text = rt.js_to_string(doc, this)?;
    let pattern_value = arg(args, 0);
    if let Some((source, flags)) = regexp_info(&pattern_value) {
        let regex = compile_regex(rt, &source, &flags)?;
        let global = regex.flags.global || all;
        return replace_regex_impl(rt, doc, &text, &regex, global, &arg(args, 1));
    }
    let chars: Vec<char> = text.chars().collect();
    let pattern = rt.js_to_string(doc, &pattern_value)?;
    let replacement = arg(args, 1);
    let replacement_is_fn = replacement.is_callable();
    let replacement_text = if replacement_is_fn {
        String::new()
    } else {
        rt.js_to_string(doc, &replacement)?
    };
    let needle: Vec<char> = pattern.chars().collect();
    let mut out = String::new();
    let mut cursor = 0usize;
    let mut replaced_any = false;
    loop {
        let found = if needle.is_empty() {
            if cursor <= chars.len() {
                Some(cursor)
            } else {
                None
            }
        } else {
            find_subsequence(&chars, &needle, cursor)
        };
        let Some(index) = found else {
            break;
        };
        for ch in &chars[cursor..index] {
            out.push(*ch);
        }
        let matched: String = if needle.is_empty() {
            String::new()
        } else {
            chars[index..index + needle.len()].iter().collect()
        };
        let inserted = if replacement_is_fn {
            let result = rt.call_value(
                doc,
                &replacement,
                Value::Undefined,
                &[
                    Value::string(matched.clone()),
                    Value::Number(index as f64),
                    Value::string(text.clone()),
                ],
            )?;
            rt.js_to_string(doc, &result)?
        } else {
            let mut result = String::new();
            let mut replacement_chars = replacement_text.chars().peekable();
            while let Some(ch) = replacement_chars.next() {
                if ch == '$' {
                    match replacement_chars.peek() {
                        Some('$') => {
                            replacement_chars.next();
                            result.push('$');
                        }
                        Some('&') => {
                            replacement_chars.next();
                            result.push_str(&matched);
                        }
                        _ => result.push('$'),
                    }
                } else {
                    result.push(ch);
                }
            }
            result
        };
        out.push_str(&inserted);
        replaced_any = true;
        if needle.is_empty() {
            if index < chars.len() {
                out.push(chars[index]);
            }
            cursor = index + 1;
            if cursor > chars.len() {
                break;
            }
        } else {
            cursor = index + needle.len();
        }
        if !all {
            break;
        }
    }
    if cursor <= chars.len() {
        for ch in &chars[cursor..] {
            out.push(*ch);
        }
    }
    let _ = replaced_any;
    Ok(Value::string(out))
}

fn split_regex(
    rt: &mut Runtime,
    regex: &CompiledRegex,
    text: &str,
    limit: usize,
) -> Result<Vec<String>, JsError> {
    let chars: Vec<char> = text.chars().collect();
    let mut parts = Vec::new();
    let mut cursor = 0usize;
    let mut search = 0usize;
    while search <= chars.len() && parts.len() < limit {
        let Some(found) = find_regex(rt, regex, text, search)? else {
            break;
        };
        if found.start == found.end {
            if found.start == 0 {
                search = 1;
                continue;
            }
            parts.push(chars[cursor..found.start].iter().collect());
            cursor = found.start;
            search = found.start + 1;
        } else {
            parts.push(chars[cursor..found.start].iter().collect());
            cursor = found.end;
            search = found.end;
        }
        if parts.len() >= 10_000 {
            break;
        }
    }
    if parts.len() < limit {
        parts.push(chars[cursor..].iter().collect());
    }
    Ok(parts)
}

fn replace_regex_impl(
    rt: &mut Runtime,
    doc: &mut Document,
    text: &str,
    regex: &CompiledRegex,
    global: bool,
    replacement: &Value,
) -> Result<Value, JsError> {
    let chars: Vec<char> = text.chars().collect();
    let replacement_is_fn = replacement.is_callable();
    let replacement_text = if replacement_is_fn {
        String::new()
    } else {
        rt.js_to_string(doc, replacement)?
    };
    let mut out = String::new();
    let mut cursor = 0usize;
    let mut search = 0usize;
    let mut count = 0usize;
    loop {
        let Some(found) = find_regex(rt, regex, text, search)? else {
            break;
        };
        if found.start < cursor {
            if found.end >= chars.len() {
                break;
            }
            search = found.end + 1;
            continue;
        }
        out.extend(chars[cursor..found.start].iter());
        let matched: String = chars[found.start..found.end].iter().collect();
        let inserted = if replacement_is_fn {
            let mut call_args = vec![Value::string(matched.clone())];
            for capture in found.captures.iter().skip(1) {
                call_args.push(match capture {
                    Some((start, end)) => {
                        Value::string(chars[*start..*end].iter().collect::<String>())
                    }
                    None => Value::Undefined,
                });
            }
            call_args.push(Value::Number(found.start as f64));
            call_args.push(Value::string(text.to_string()));
            let result = rt.call_value(doc, replacement, Value::Undefined, &call_args)?;
            rt.js_to_string(doc, &result)?
        } else {
            let mut result = String::new();
            let mut iter = replacement_text.chars().peekable();
            while let Some(ch) = iter.next() {
                if ch != '$' {
                    result.push(ch);
                    continue;
                }
                match iter.peek().copied() {
                    Some('$') => {
                        iter.next();
                        result.push('$');
                    }
                    Some('&') => {
                        iter.next();
                        result.push_str(&matched);
                    }
                    Some(d @ '0'..='9') => {
                        iter.next();
                        let idx = d.to_digit(10).unwrap_or(0) as usize;
                        if idx == 0 {
                            result.push_str(&matched);
                        } else if let Some(Some((s, e))) = found.captures.get(idx) {
                            result.extend(chars[*s..*e].iter());
                        }
                    }
                    _ => result.push('$'),
                }
            }
            result
        };
        out.push_str(&inserted);
        count += 1;
        cursor = found.end;
        if found.start == found.end {
            if found.end < chars.len() {
                out.push(chars[found.end]);
            }
            cursor = (found.end + 1).min(chars.len());
            search = found.end + 1;
        } else {
            search = found.end;
        }
        if !global || cursor > chars.len() || count > 100_000 {
            break;
        }
    }
    if cursor <= chars.len() {
        out.extend(chars[cursor..].iter());
    }
    let _ = search;
    Ok(Value::string(out))
}

fn pad_impl(
    rt: &mut Runtime,
    doc: &mut Document,
    this: &Value,
    args: &[Value],
    start: bool,
) -> Result<Value, JsError> {
    let text = rt.js_to_string(doc, this)?;
    let target_value = arg(args, 0);
    let target = rt.js_to_number(doc, &target_value)?;
    let target = if target.is_nan() || target <= 0.0 {
        0
    } else if !target.is_finite() {
        return Err(rt.range_error("pad length is too large"));
    } else {
        (target.trunc() as usize).min(1_000_000)
    };
    let current = text.chars().count();
    if target <= current {
        return Ok(Value::string(text));
    }
    let pad_value = arg(args, 1);
    let pad = if pad_value.is_undefined() {
        " ".to_string()
    } else {
        rt.js_to_string(doc, &pad_value)?
    };
    let pad_chars: Vec<char> = pad.chars().collect();
    if pad_chars.is_empty() {
        return Ok(Value::string(text));
    }
    let needed = target - current;
    let mut fill = String::new();
    let mut index = 0usize;
    while fill.chars().count() < needed {
        fill.push(pad_chars[index % pad_chars.len()]);
        index += 1;
    }
    let fill: String = fill.chars().take(needed).collect();
    if start {
        Ok(Value::string(format!("{fill}{text}")))
    } else {
        Ok(Value::string(format!("{text}{fill}")))
    }
}

// ---------------------------------------------------------------------------
// Number and Boolean
// ---------------------------------------------------------------------------

fn this_number(rt: &mut Runtime, this: &Value) -> Result<f64, JsError> {
    match this {
        Value::Number(number) => Ok(*number),
        _ => Err(rt.type_error("Number.prototype method requires a Number receiver")),
    }
}

fn number_radix_string(value: f64, radix: u32) -> String {
    if radix == 10 {
        return number_to_string(value);
    }
    if !value.is_finite() {
        return number_to_string(value);
    }
    if value == 0.0 {
        return "0".to_string();
    }
    const DIGITS: &[u8; 36] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let negative = value < 0.0;
    let abs = value.abs();
    let integer = abs.trunc();
    let fraction = abs - integer;
    let mut integer_part = if integer <= u64::MAX as f64 {
        let mut n = integer as u64;
        if n == 0 {
            "0".to_string()
        } else {
            let mut buffer = Vec::new();
            while n > 0 {
                buffer.push(DIGITS[(n % u64::from(radix)) as usize]);
                n /= u64::from(radix);
            }
            buffer.reverse();
            String::from_utf8(buffer).unwrap_or_default()
        }
    } else {
        number_to_string(integer)
    };
    if fraction > 0.0 {
        let mut fraction_part = String::new();
        let mut remaining = fraction;
        let mut steps = 0;
        while remaining > 0.0 && steps < 20 {
            remaining *= f64::from(radix);
            let digit = remaining.floor();
            let index = (digit as usize).min(35);
            fraction_part.push(DIGITS[index] as char);
            remaining -= digit;
            steps += 1;
        }
        while fraction_part.ends_with('0') {
            fraction_part.pop();
        }
        if !fraction_part.is_empty() {
            integer_part.push('.');
            integer_part.push_str(&fraction_part);
        }
    }
    if negative {
        format!("-{integer_part}")
    } else {
        integer_part
    }
}

fn install_number(rt: &mut Runtime) {
    let proto = rt.intrinsics.number_proto.clone();
    let ctor = install_constructor(
        rt,
        "Number",
        1,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            if args.is_empty() {
                return Ok(Value::Number(0.0));
            }
            let number = rt.js_to_number(doc, &args[0])?;
            Ok(Value::Number(number))
        }),
    );
    if let Some(ctor_obj) = ctor.as_object().cloned() {
        let constants: [(&str, f64); 8] = [
            ("MAX_VALUE", f64::MAX),
            ("MIN_VALUE", f64::from_bits(1)),
            ("NaN", f64::NAN),
            ("POSITIVE_INFINITY", f64::INFINITY),
            ("NEGATIVE_INFINITY", f64::NEG_INFINITY),
            ("MAX_SAFE_INTEGER", 9_007_199_254_740_991.0),
            ("MIN_SAFE_INTEGER", -9_007_199_254_740_991.0),
            ("EPSILON", f64::EPSILON),
        ];
        for (name, value) in constants {
            ctor_obj.borrow_mut().define_property(
                name,
                Property::data_with(Value::Number(value), false, false, false),
            );
        }
        define_method(
            rt,
            &ctor_obj,
            "isNaN",
            1,
            Rc::new(|_rt, _doc, _this, args| {
                Ok(Value::Bool(
                    matches!(arg(args, 0), Value::Number(n) if n.is_nan()),
                ))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "isFinite",
            1,
            Rc::new(|_rt, _doc, _this, args| {
                Ok(Value::Bool(
                    matches!(arg(args, 0), Value::Number(n) if n.is_finite()),
                ))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "isInteger",
            1,
            Rc::new(|_rt, _doc, _this, args| {
                let result =
                    matches!(arg(args, 0), Value::Number(n) if n.is_finite() && n.fract() == 0.0);
                Ok(Value::Bool(result))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "isSafeInteger",
            1,
            Rc::new(|_rt, _doc, _this, args| {
                let result = matches!(
                    arg(args, 0),
                    Value::Number(n) if n.is_finite() && n.fract() == 0.0 && n.abs() <= 9_007_199_254_740_991.0
                );
                Ok(Value::Bool(result))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "parseInt",
            2,
            Rc::new(|rt, doc, _this, args| parse_int_impl(rt, doc, args)),
        );
        define_method(
            rt,
            &ctor_obj,
            "parseFloat",
            1,
            Rc::new(|rt, doc, _this, args| {
                let value = arg(args, 0);
                let text = rt.js_to_string(doc, &value)?;
                Ok(Value::Number(parse_float_prefix(&text)))
            }),
        );
    }

    define_method(
        rt,
        &proto,
        "toString",
        1,
        Rc::new(|rt, doc, this, args| {
            let number = this_number(rt, &this)?;
            let radix_value = arg(args, 0);
            let radix = if radix_value.is_undefined() {
                10.0
            } else {
                rt.js_to_number(doc, &radix_value)?
            };
            if radix.is_nan() {
                return Err(rt.range_error("toString() radix argument must be between 2 and 36"));
            }
            let radix = radix.trunc();
            if !(2.0..=36.0).contains(&radix) {
                return Err(rt.range_error("toString() radix argument must be between 2 and 36"));
            }
            Ok(Value::string(number_radix_string(number, radix as u32)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toFixed",
        1,
        Rc::new(|rt, doc, this, args| {
            let number = this_number(rt, &this)?;
            let digits_value = arg(args, 0);
            let digits = if digits_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &digits_value)?
            };
            if digits.is_nan() || digits < 0.0 || digits > 100.0 {
                return Err(rt.range_error("toFixed() digits argument must be between 0 and 100"));
            }
            if !number.is_finite() {
                return Ok(Value::string(number_to_string(number)));
            }
            let digits = digits.trunc() as usize;
            let value = if number == 0.0 { 0.0 } else { number };
            Ok(Value::string(format!("{value:.digits$}")))
        }),
    );
    define_method(
        rt,
        &proto,
        "valueOf",
        0,
        Rc::new(|rt, _doc, this, _args| Ok(Value::Number(this_number(rt, &this)?))),
    );
}

fn parse_int_impl(rt: &mut Runtime, doc: &mut Document, args: &[Value]) -> Result<Value, JsError> {
    let value = arg(args, 0);
    let text = rt.js_to_string(doc, &value)?;
    let mut chars = text.trim_start().chars().peekable();
    let mut sign = 1.0f64;
    match chars.peek() {
        Some('-') => {
            sign = -1.0;
            chars.next();
        }
        Some('+') => {
            chars.next();
        }
        _ => {}
    }
    let radix_value = arg(args, 1);
    let mut radix = if radix_value.is_undefined() {
        0
    } else {
        let n = rt.js_to_number(doc, &radix_value)?;
        if n.is_nan() { 0 } else { n.trunc() as i64 }
    };
    if radix != 0 && !(2..=36).contains(&radix) {
        return Ok(Value::Number(f64::NAN));
    }
    if radix == 0 {
        if chars.peek() == Some(&'0') {
            let mut lookahead = chars.clone();
            lookahead.next();
            if matches!(lookahead.peek(), Some('x' | 'X')) {
                chars.next();
                chars.next();
                radix = 16;
            } else {
                radix = 10;
            }
        } else {
            radix = 10;
        }
    } else if radix == 16 && chars.peek() == Some(&'0') {
        let mut lookahead = chars.clone();
        lookahead.next();
        if matches!(lookahead.peek(), Some('x' | 'X')) {
            chars.next();
            chars.next();
        }
    }
    let radix_u = radix as u32;
    let mut any = false;
    let mut result = 0.0f64;
    for ch in chars {
        let Some(digit) = ch.to_digit(radix_u) else {
            break;
        };
        any = true;
        result = result * f64::from(radix_u) + f64::from(digit);
    }
    if !any {
        return Ok(Value::Number(f64::NAN));
    }
    Ok(Value::Number(result * sign))
}

fn parse_float_prefix(text: &str) -> f64 {
    let trimmed = text.trim_start();
    let mut chars = trimmed.chars().peekable();
    let mut end = 0usize;
    if matches!(chars.peek(), Some('+' | '-')) {
        end += 1;
        chars.next();
    }
    if trimmed[end..].starts_with("Infinity") {
        return if trimmed.starts_with('-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let mut digits = 0usize;
    while chars.peek().is_some_and(|ch| ch.is_ascii_digit()) {
        chars.next();
        end += 1;
        digits += 1;
    }
    if chars.peek() == Some(&'.') {
        let mut lookahead = chars.clone();
        lookahead.next();
        let mut fraction_digits = 0usize;
        let mut consumed = 0usize;
        while lookahead.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            lookahead.next();
            consumed += 1;
            fraction_digits += 1;
        }
        if digits > 0 || fraction_digits > 0 {
            end += 1 + consumed;
            for _ in 0..=consumed {
                chars.next();
            }
            digits += fraction_digits;
        }
    }
    if digits == 0 {
        return f64::NAN;
    }
    if matches!(chars.peek(), Some('e' | 'E')) {
        let mut lookahead = chars.clone();
        lookahead.next();
        let mut consumed = 1usize;
        if matches!(lookahead.peek(), Some('+' | '-')) {
            lookahead.next();
            consumed += 1;
        }
        let mut exponent_digits = 0usize;
        while lookahead.peek().is_some_and(|ch| ch.is_ascii_digit()) {
            lookahead.next();
            consumed += 1;
            exponent_digits += 1;
        }
        if exponent_digits > 0 {
            end += consumed;
        }
    }
    trimmed[..end].parse::<f64>().unwrap_or(f64::NAN)
}

fn install_boolean(rt: &mut Runtime) {
    let proto = rt.intrinsics.boolean_proto.clone();
    let _ = install_constructor(
        rt,
        "Boolean",
        1,
        &proto,
        Rc::new(|_rt, _doc, _this, args| Ok(Value::Bool(arg(args, 0).truthy()))),
    );
    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|rt, _doc, this, _args| match this {
            Value::Bool(value) => Ok(Value::string(if value { "true" } else { "false" })),
            _ => Err(rt.type_error("Boolean.prototype.toString requires a Boolean receiver")),
        }),
    );
    define_method(
        rt,
        &proto,
        "valueOf",
        0,
        Rc::new(|rt, _doc, this, _args| match this {
            Value::Bool(value) => Ok(Value::Bool(value)),
            _ => Err(rt.type_error("Boolean.prototype.valueOf requires a Boolean receiver")),
        }),
    );
}

// ---------------------------------------------------------------------------
// Math
// ---------------------------------------------------------------------------

fn math_arg(rt: &mut Runtime, doc: &mut Document, args: &[Value]) -> Result<f64, JsError> {
    match args.first() {
        None => Ok(f64::NAN),
        Some(value) => rt.js_to_number(doc, value),
    }
}

fn install_math(rt: &mut Runtime) {
    let math = rt.new_object();
    let constants: [(&str, f64); 8] = [
        ("E", std::f64::consts::E),
        ("LN2", std::f64::consts::LN_2),
        ("LN10", std::f64::consts::LN_10),
        ("LOG2E", std::f64::consts::LOG2_E),
        ("LOG10E", std::f64::consts::LOG10_E),
        ("PI", std::f64::consts::PI),
        ("SQRT1_2", std::f64::consts::FRAC_1_SQRT_2),
        ("SQRT2", std::f64::consts::SQRT_2),
    ];
    for (name, value) in constants {
        math.borrow_mut().define_property(
            name,
            Property::data_with(Value::Number(value), false, false, false),
        );
    }
    macro_rules! unary {
        ($name:literal, $func:expr) => {
            define_method(
                rt,
                &math,
                $name,
                1,
                Rc::new(|rt, doc, _this, args| {
                    let x = math_arg(rt, doc, args)?;
                    let f: fn(f64) -> f64 = $func;
                    Ok(Value::Number(f(x)))
                }),
            );
        };
    }
    unary!("abs", f64::abs);
    unary!("ceil", f64::ceil);
    unary!("floor", f64::floor);
    unary!("trunc", f64::trunc);
    unary!("sqrt", f64::sqrt);
    unary!("cbrt", f64::cbrt);
    unary!("exp", f64::exp);
    unary!("log", f64::ln);
    unary!("log2", f64::log2);
    unary!("log10", f64::log10);
    unary!("sin", f64::sin);
    unary!("cos", f64::cos);
    unary!("tan", f64::tan);
    unary!("asin", f64::asin);
    unary!("acos", f64::acos);
    unary!("atan", f64::atan);
    unary!("sign", |x| {
        if x.is_nan() || x == 0.0 {
            x
        } else if x > 0.0 {
            1.0
        } else {
            -1.0
        }
    });
    unary!("round", |x| {
        if x.is_nan() || x.is_infinite() || x == 0.0 {
            x
        } else {
            (x + 0.5).floor()
        }
    });
    define_method(
        rt,
        &math,
        "pow",
        2,
        Rc::new(|rt, doc, _this, args| {
            let base = match args.first() {
                Some(value) => rt.js_to_number(doc, value)?,
                None => f64::NAN,
            };
            let exponent = match args.get(1) {
                Some(value) => rt.js_to_number(doc, value)?,
                None => f64::NAN,
            };
            Ok(Value::Number(base.powf(exponent)))
        }),
    );
    define_method(
        rt,
        &math,
        "atan2",
        2,
        Rc::new(|rt, doc, _this, args| {
            let y = match args.first() {
                Some(value) => rt.js_to_number(doc, value)?,
                None => f64::NAN,
            };
            let x = match args.get(1) {
                Some(value) => rt.js_to_number(doc, value)?,
                None => f64::NAN,
            };
            Ok(Value::Number(y.atan2(x)))
        }),
    );
    for (name, is_max) in [("max", true), ("min", false)] {
        define_method(
            rt,
            &math,
            name,
            2,
            Rc::new(move |rt, doc, _this, args| {
                let mut numbers = Vec::with_capacity(args.len());
                for value in args {
                    numbers.push(rt.js_to_number(doc, value)?);
                }
                if numbers.is_empty() {
                    return Ok(Value::Number(if is_max {
                        f64::NEG_INFINITY
                    } else {
                        f64::INFINITY
                    }));
                }
                if numbers.iter().any(|n| n.is_nan()) {
                    return Ok(Value::Number(f64::NAN));
                }
                let mut best = numbers[0];
                for &number in &numbers[1..] {
                    if (is_max && number > best) || (!is_max && number < best) {
                        best = number;
                    }
                }
                Ok(Value::Number(best))
            }),
        );
    }
    define_method(
        rt,
        &math,
        "hypot",
        2,
        Rc::new(|rt, doc, _this, args| {
            let mut sum = 0.0f64;
            for value in args {
                let number = rt.js_to_number(doc, value)?;
                if number.is_infinite() {
                    return Ok(Value::Number(f64::INFINITY));
                }
                sum += number * number;
            }
            Ok(Value::Number(sum.sqrt()))
        }),
    );
    define_method(
        rt,
        &math,
        "random",
        0,
        Rc::new(|rt, _doc, _this, _args| Ok(Value::Number(rt.next_rng()))),
    );
    define_global(rt, "Math", Value::Object(math));
}

// ---------------------------------------------------------------------------
// JSON
// ---------------------------------------------------------------------------

fn install_json(rt: &mut Runtime) {
    let json_obj = rt.new_object();
    define_method(
        rt,
        &json_obj,
        "parse",
        2,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            let text = rt.js_to_string(doc, &value)?;
            json::parse_json(rt, &text)
        }),
    );
    define_method(
        rt,
        &json_obj,
        "stringify",
        3,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            let space_value = arg(args, 2);
            let space = match space_value {
                Value::Undefined | Value::Null => None,
                Value::Number(number) => {
                    let count = if number.is_finite() {
                        (number.trunc() as i64).clamp(0, 10) as usize
                    } else {
                        0
                    };
                    if count == 0 {
                        None
                    } else {
                        Some(" ".repeat(count))
                    }
                }
                Value::String(text) => {
                    let truncated: String = text.chars().take(10).collect();
                    if truncated.is_empty() {
                        None
                    } else {
                        Some(truncated)
                    }
                }
                other => {
                    let text = rt.js_to_string(doc, &other)?;
                    let truncated: String = text.chars().take(10).collect();
                    if truncated.is_empty() {
                        None
                    } else {
                        Some(truncated)
                    }
                }
            };
            match json::stringify_json(rt, doc, &value, space)? {
                Some(text) => Ok(Value::string(text)),
                None => Ok(Value::Undefined),
            }
        }),
    );
    define_global(rt, "JSON", Value::Object(json_obj));
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

fn install_errors(rt: &mut Runtime) {
    let error_proto = rt.intrinsics.error_proto.clone();
    let pairs: [(ErrorKind, ObjRef); 7] = [
        (ErrorKind::Error, error_proto.clone()),
        (ErrorKind::TypeError, rt.intrinsics.type_error_proto.clone()),
        (
            ErrorKind::ReferenceError,
            rt.intrinsics.reference_error_proto.clone(),
        ),
        (
            ErrorKind::RangeError,
            rt.intrinsics.range_error_proto.clone(),
        ),
        (
            ErrorKind::SyntaxError,
            rt.intrinsics.syntax_error_proto.clone(),
        ),
        (ErrorKind::UriError, rt.intrinsics.uri_error_proto.clone()),
        (ErrorKind::EvalError, rt.intrinsics.eval_error_proto.clone()),
    ];
    for (kind, proto) in pairs {
        proto.borrow_mut().define_property(
            "name",
            Property::data_with(Value::string(kind.name()), true, false, true),
        );
        if kind != ErrorKind::Error {
            proto.borrow_mut().define_property(
                "message",
                Property::data_with(Value::string(""), true, false, true),
            );
        }
        let name = kind.name();
        install_constructor(
            rt,
            name,
            1,
            &proto,
            Rc::new(move |rt, doc, _this, args| {
                let message_value = arg(args, 0);
                let message = if message_value.is_undefined() {
                    String::new()
                } else {
                    rt.js_to_string(doc, &message_value)?
                };
                Ok(Value::Object(rt.new_error_object(kind, &message)))
            }),
        );
    }
    define_method(
        rt,
        &error_proto,
        "toString",
        0,
        Rc::new(|rt, doc, this, _args| {
            let name_value = rt.get_property(doc, &this, "name")?;
            let name = if name_value.is_undefined() {
                "Error".to_string()
            } else {
                rt.js_to_string(doc, &name_value)?
            };
            let message_value = rt.get_property(doc, &this, "message")?;
            let message = if message_value.is_undefined() {
                String::new()
            } else {
                rt.js_to_string(doc, &message_value)?
            };
            if message.is_empty() {
                Ok(Value::string(name))
            } else if name.is_empty() {
                Ok(Value::string(message))
            } else {
                Ok(Value::string(format!("{name}: {message}")))
            }
        }),
    );
}

// ---------------------------------------------------------------------------
// Promise
// ---------------------------------------------------------------------------

fn promise_data_from_this(
    rt: &mut Runtime,
    this: &Value,
) -> Result<Rc<RefCell<PromiseData>>, JsError> {
    if let Value::Object(object) = this {
        let borrow = object.borrow();
        if let ObjectKind::Promise(data) = &borrow.kind {
            return Ok(data.clone());
        }
    }
    Err(rt.type_error("Promise method called on a non-Promise receiver"))
}

fn settled_promise(rt: &mut Runtime, value: Value, fulfilled: bool) -> Value {
    let (object, data) = rt.new_promise();
    if fulfilled {
        rt.resolve_promise(&data, value);
    } else {
        rt.reject_promise(&data, value);
    }
    Value::Object(object)
}

fn await_promise_value(
    rt: &mut Runtime,
    doc: &mut Document,
    value: Value,
) -> Result<Value, JsError> {
    rt.await_value(doc, value)
}

fn install_promise(rt: &mut Runtime) {
    let proto = rt.intrinsics.promise_proto.clone();
    let ctor = install_constructor(
        rt,
        "Promise",
        1,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            let executor = arg(args, 0);
            if !executor.is_callable() {
                return Err(rt.type_error("Promise executor is not a function"));
            }
            let (object, data) = rt.new_promise();
            let resolve_fn = rt.make_native_function(
                "resolve",
                1,
                Rc::new({
                    let data = data.clone();
                    move |rt, _doc, _this, args| {
                        let value = arg(args, 0);
                        rt.resolve_promise(&data, value);
                        Ok(Value::Undefined)
                    }
                }),
            );
            let reject_fn = rt.make_native_function(
                "reject",
                1,
                Rc::new({
                    let data = data.clone();
                    move |rt, _doc, _this, args| {
                        let reason = arg(args, 0);
                        rt.reject_promise(&data, reason);
                        Ok(Value::Undefined)
                    }
                }),
            );
            if let Err(error) =
                rt.call_value(doc, &executor, Value::Undefined, &[resolve_fn, reject_fn])
            {
                rt.reject_promise(&data, error.value);
            }
            Ok(Value::Object(object))
        }),
    );
    if let Some(ctor_obj) = ctor.as_object().cloned() {
        define_method(
            rt,
            &ctor_obj,
            "resolve",
            1,
            Rc::new(|rt, _doc, _this, args| {
                let value = arg(args, 0);
                let is_promise = matches!(
                    &value,
                    Value::Object(object) if matches!(object.borrow().kind, ObjectKind::Promise(_))
                );
                if is_promise {
                    Ok(value)
                } else {
                    Ok(settled_promise(rt, value, true))
                }
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "reject",
            1,
            Rc::new(|rt, _doc, _this, args| {
                let reason = arg(args, 0);
                Ok(settled_promise(rt, reason, false))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "all",
            1,
            Rc::new(|rt, doc, _this, args| {
                let items = rt.iterable_values(doc, &arg(args, 0))?;
                let mut results = Vec::with_capacity(items.len());
                for item in items {
                    results.push(await_promise_value(rt, doc, item)?);
                }
                Ok(settled_promise(rt, rt.new_array_value(results), true))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "allSettled",
            1,
            Rc::new(|rt, doc, _this, args| {
                let items = rt.iterable_values(doc, &arg(args, 0))?;
                let mut results = Vec::with_capacity(items.len());
                for item in items {
                    let status = match await_promise_value(rt, doc, item.clone()) {
                        Ok(value) => {
                            let object = rt.new_object();
                            object
                                .borrow_mut()
                                .set_data("status", Value::string("fulfilled"));
                            object.borrow_mut().set_data("value", value);
                            object
                        }
                        Err(error) => {
                            let object = rt.new_object();
                            object
                                .borrow_mut()
                                .set_data("status", Value::string("rejected"));
                            object.borrow_mut().set_data("reason", error.value);
                            object
                        }
                    };
                    results.push(Value::Object(status));
                }
                Ok(settled_promise(rt, rt.new_array_value(results), true))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "race",
            1,
            Rc::new(|rt, doc, _this, args| {
                let items = rt.iterable_values(doc, &arg(args, 0))?;
                let Some(item) = items.first().cloned() else {
                    let (object, _data) = rt.new_promise();
                    return Ok(Value::Object(object));
                };
                let value = await_promise_value(rt, doc, item)?;
                Ok(settled_promise(rt, value, true))
            }),
        );
    }

    define_method(
        rt,
        &proto,
        "then",
        2,
        Rc::new(|rt, _doc, this, args| {
            let source = promise_data_from_this(rt, &this)?;
            let on_fulfilled = args.first().filter(|value| value.is_callable()).cloned();
            let on_rejected = args.get(1).filter(|value| value.is_callable()).cloned();
            let (result_object, _result_data) = rt.new_promise();
            let _ = rt.promise_then(source, result_object.clone(), on_fulfilled, on_rejected);
            Ok(Value::Object(result_object))
        }),
    );
    define_method(
        rt,
        &proto,
        "catch",
        1,
        Rc::new(|rt, _doc, this, args| {
            let source = promise_data_from_this(rt, &this)?;
            let on_rejected = args.first().filter(|value| value.is_callable()).cloned();
            let (result_object, _result_data) = rt.new_promise();
            let _ = rt.promise_then(source, result_object.clone(), None, on_rejected);
            Ok(Value::Object(result_object))
        }),
    );
    define_method(
        rt,
        &proto,
        "finally",
        1,
        Rc::new(|rt, _doc, this, args| {
            let source_this = this.clone();
            let _ = source_this;
            let source = promise_data_from_this(rt, &this)?;
            let on_finally = args.first().filter(|value| value.is_callable()).cloned();
            let (result_object, _) = rt.new_promise();
            let Some(callback) = on_finally else {
                let _ = rt.promise_then(source, result_object.clone(), None, None);
                return Ok(Value::Object(result_object));
            };
            let fulfilled_handler = rt.make_native_function(
                "finally handler",
                1,
                Rc::new({
                    let callback = callback.clone();
                    let result_object = result_object.clone();
                    move |rt, doc, _this, args| {
                        rt.call_value(doc, &callback, Value::Undefined, &[])?;
                        let Some(result_data) = promise_data_of(&result_object) else {
                            return Ok(Value::Undefined);
                        };
                        let value = arg(args, 0);
                        rt.resolve_promise(&result_data, value.clone());
                        Ok(value)
                    }
                }),
            );
            let rejected_handler = rt.make_native_function(
                "finally handler",
                1,
                Rc::new({
                    let callback = callback.clone();
                    let result_object = result_object.clone();
                    move |rt, doc, _this, args| {
                        rt.call_value(doc, &callback, Value::Undefined, &[])?;
                        let Some(result_data) = promise_data_of(&result_object) else {
                            return Ok(Value::Undefined);
                        };
                        let reason = arg(args, 0);
                        rt.reject_promise(&result_data, reason.clone());
                        Err(crate::error::JsError::new(
                            reason.clone(),
                            "rejected",
                            Vec::new(),
                        ))
                    }
                }),
            );
            let _ = rt.promise_then(
                source,
                result_object.clone(),
                Some(fulfilled_handler),
                Some(rejected_handler),
            );
            Ok(Value::Object(result_object))
        }),
    );
}

fn promise_data_of(object: &ObjRef) -> Option<Rc<RefCell<PromiseData>>> {
    let borrow = object.borrow();
    if let ObjectKind::Promise(data) = &borrow.kind {
        Some(data.clone())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// console and global functions
// ---------------------------------------------------------------------------

fn format_console_argument(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
) -> Result<String, JsError> {
    match value {
        Value::String(text) => Ok(text.to_string()),
        _ => {
            let _ = doc;
            Ok(rt.preview_value(value))
        }
    }
}

fn install_console(rt: &mut Runtime) {
    let console = rt.new_object();
    for (name, level) in [
        ("log", ConsoleLevel::Log),
        ("info", ConsoleLevel::Info),
        ("warn", ConsoleLevel::Warn),
        ("error", ConsoleLevel::Error),
    ] {
        define_method(
            rt,
            &console,
            name,
            0,
            Rc::new(move |rt, doc, _this, args| {
                let mut parts = Vec::with_capacity(args.len());
                for value in args {
                    parts.push(format_console_argument(rt, doc, value)?);
                }
                rt.record_console(level, parts.join(" "));
                Ok(Value::Undefined)
            }),
        );
    }
    define_method(
        rt,
        &console,
        "debug",
        0,
        Rc::new(|rt, doc, _this, args| {
            let mut parts = Vec::with_capacity(args.len());
            for value in args {
                parts.push(format_console_argument(rt, doc, value)?);
            }
            rt.record_console(ConsoleLevel::Log, parts.join(" "));
            Ok(Value::Undefined)
        }),
    );
    define_global(rt, "console", Value::Object(console));
}

fn install_globals(rt: &mut Runtime) {
    define_global(rt, "NaN", Value::Number(f64::NAN));
    define_global(rt, "Infinity", Value::Number(f64::INFINITY));
    define_global(rt, "undefined", Value::Undefined);
    define_method(
        rt,
        &rt.global.clone(),
        "parseInt",
        2,
        Rc::new(|rt, doc, _this, args| parse_int_impl(rt, doc, args)),
    );
    define_method(
        rt,
        &rt.global.clone(),
        "parseFloat",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            let text = rt.js_to_string(doc, &value)?;
            Ok(Value::Number(parse_float_prefix(&text)))
        }),
    );
    let symbol_proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    symbol_proto.borrow_mut().class = "Symbol".to_string();
    let proto_for_new = symbol_proto.clone();
    let symbol_ctor = install_constructor(
        rt,
        "Symbol",
        1,
        &symbol_proto,
        Rc::new(move |rt, doc, _this, args| {
            let description = match args.first() {
                Some(value) if !value.is_undefined() => Some(rt.js_to_string(doc, value)?),
                _ => None,
            };
            let mut object = Object::new(Some(proto_for_new.clone()));
            object.class = "Symbol".to_string();
            if let Some(description) = description {
                object.set_data("description", Value::string(description));
            }
            let object = Rc::new(RefCell::new(object));
            let key_text = format!("@@symbol_{:x}", Rc::as_ptr(&object) as usize);
            let to_string = rt.make_native_function(
                "toString",
                0,
                Rc::new(move |_rt, _doc, _this, _args| Ok(Value::string(key_text.clone()))),
            );
            object.borrow_mut().set_data("toString", to_string);
            Ok(Value::Object(object))
        }),
    );
    define_method(
        rt,
        &symbol_proto,
        "toString",
        0,
        Rc::new(|rt, _doc, this, _args| {
            if let Some(object) = this.as_object()
                && let Some(Property {
                    kind: PropertyKind::Data { value, .. },
                    ..
                }) = object.borrow().own_property("description")
                && let Value::String(text) = value
            {
                return Ok(Value::string(format!("Symbol({text})")));
            }
            let _ = rt;
            Ok(Value::string("Symbol()"))
        }),
    );
    let symbol_keys = [
        ("iterator", "@@iterator"),
        ("asyncIterator", "@@asyncIterator"),
        ("toStringTag", "@@toStringTag"),
        ("hasInstance", "@@hasInstance"),
        ("toPrimitive", "@@toPrimitive"),
        ("species", "@@species"),
        ("match", "@@match"),
        ("replace", "@@replace"),
        ("search", "@@search"),
        ("split", "@@split"),
        ("unscopables", "@@unscopables"),
    ];
    let symbol_props: Vec<(Value, String)> = symbol_keys
        .iter()
        .map(|(name, key)| {
            let mut object = Object::new(Some(symbol_proto.clone()));
            object.class = "Symbol".to_string();
            object.set_data("description", Value::string(format!("Symbol.{name}")));
            let key_text = (*key).to_string();
            let to_string = rt.make_native_function(
                "toString",
                0,
                Rc::new(move |_rt, _doc, _this, _args| Ok(Value::string(key_text.clone()))),
            );
            object.set_data("toString", to_string);
            (
                Value::Object(Rc::new(RefCell::new(object))),
                (*name).to_string(),
            )
        })
        .collect();
    if let Some(symbol_fn) = symbol_ctor.as_object().cloned() {
        for (symbol_value, name) in symbol_props {
            symbol_fn
                .borrow_mut()
                .define_property(name, Property::data_with(symbol_value, true, false, true));
        }
    }
    let performance = rt.new_object();
    define_method(
        rt,
        &performance,
        "now",
        0,
        Rc::new(|rt, _doc, _this, _args| Ok(Value::Number(rt.now_ms()))),
    );
    define_global(rt, "performance", Value::Object(performance));
    define_method(
        rt,
        &rt.global.clone(),
        "isNaN",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            let number = rt.js_to_number(doc, &value)?;
            Ok(Value::Bool(number.is_nan()))
        }),
    );
    define_method(
        rt,
        &rt.global.clone(),
        "isFinite",
        1,
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            let number = rt.js_to_number(doc, &value)?;
            Ok(Value::Bool(number.is_finite()))
        }),
    );
    define_method(
        rt,
        &rt.global.clone(),
        "queueMicrotask",
        1,
        Rc::new(|rt, _doc, _this, args| {
            let callback = arg(args, 0);
            if !callback.is_callable() {
                return Err(rt.type_error("queueMicrotask callback is not a function"));
            }
            rt.enqueue_microtask_callback(callback);
            Ok(Value::Undefined)
        }),
    );
}

fn install_timers(rt: &mut Runtime) {
    let global = rt.global.clone();
    define_method(
        rt,
        &global,
        "setTimeout",
        2,
        Rc::new(|rt, doc, _this, args| {
            let callback = arg(args, 0);
            if !callback.is_callable() {
                return Err(rt.type_error("setTimeout callback is not a function"));
            }
            let delay_value = arg(args, 1);
            let delay = if delay_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &delay_value)?
            };
            let extra = if args.len() > 2 {
                args[2..].to_vec()
            } else {
                Vec::new()
            };
            let id = rt.schedule_timer(callback, delay, extra);
            Ok(Value::Number(f64::from(id)))
        }),
    );
    define_method(
        rt,
        &global,
        "setInterval",
        2,
        Rc::new(|rt, doc, _this, args| {
            let callback = arg(args, 0);
            if !callback.is_callable() {
                return Err(rt.type_error("setInterval callback is not a function"));
            }
            let delay_value = arg(args, 1);
            let delay = if delay_value.is_undefined() {
                0.0
            } else {
                rt.js_to_number(doc, &delay_value)?
            };
            let extra = if args.len() > 2 {
                args[2..].to_vec()
            } else {
                Vec::new()
            };
            let id = rt.schedule_interval(callback, delay, extra);
            Ok(Value::Number(f64::from(id)))
        }),
    );
    define_method(
        rt,
        &global,
        "clearTimeout",
        1,
        Rc::new(|rt, doc, _this, args| {
            let id_value = arg(args, 0);
            let number = rt.js_to_number(doc, &id_value)?;
            if number.is_finite() && number >= 0.0 && number <= f64::from(u32::MAX) {
                rt.clear_timer(number.trunc() as u32);
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &global,
        "clearInterval",
        1,
        Rc::new(|rt, doc, _this, args| {
            let id_value = arg(args, 0);
            let number = rt.js_to_number(doc, &id_value)?;
            if number.is_finite() && number >= 0.0 && number <= f64::from(u32::MAX) {
                rt.clear_timer(number.trunc() as u32);
            }
            Ok(Value::Undefined)
        }),
    );
}

fn install_event(rt: &mut Runtime) {
    let proto = rt.intrinsics.event_proto.clone();
    install_constructor(
        rt,
        "Event",
        1,
        &proto,
        Rc::new(|rt, doc, _this, args| {
            let type_value = arg(args, 0);
            let type_name = rt.js_to_string(doc, &type_value)?;
            let options = arg(args, 1);
            let mut bubbles = false;
            let mut cancelable = false;
            if options.is_object() {
                bubbles = rt.get_property(doc, &options, "bubbles")?.truthy();
                cancelable = rt.get_property(doc, &options, "cancelable")?.truthy();
            }
            let object = dom::new_event_object(rt, type_name, bubbles, cancelable);
            Ok(Value::Object(object))
        }),
    );
}

fn install_window(rt: &mut Runtime) {
    let global = rt.global.clone();
    let global_value = Value::Object(global.clone());
    define_global(rt, "window", global_value.clone());
    define_global(rt, "self", global_value.clone());
    define_global(rt, "globalThis", global_value);
    for (name, prototype) in [
        ("Node", rt.intrinsics.node_proto.clone()),
        ("Element", rt.intrinsics.node_proto.clone()),
        ("HTMLElement", rt.intrinsics.node_proto.clone()),
        ("Document", rt.intrinsics.document_proto.clone()),
    ] {
        let constructor = rt.make_native_function(
            name,
            0,
            Rc::new(|rt, _doc, _this, _args| Err(rt.type_error("Illegal constructor"))),
        );
        if let Value::Object(object) = &constructor {
            object.borrow_mut().define_property(
                "prototype",
                Property::data_with(Value::Object(prototype), false, false, false),
            );
        }
        define_global(rt, name, constructor);
    }
    let getter = rt.make_native_function(
        "get document",
        0,
        Rc::new(|rt, doc, _this, _args| {
            let object = rt.document_object(doc);
            let has_current_script = object.borrow().own_property("currentScript").is_some();
            if object.borrow().own_property("location").is_none() {
                let location_getter = rt.make_native_function(
                    "get location",
                    0,
                    Rc::new(|rt, doc, _this, _args| {
                        let object = rt.new_object();
                        let url = doc.url().to_string();
                        let (scheme, rest) = url.split_once("://").unwrap_or(("https", ""));
                        let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
                        let authority = &rest[..authority_end];
                        let remainder = &rest[authority_end..];
                        let (host, port) = match authority.rsplit_once(':') {
                            Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => {
                                (host, port.to_string())
                            }
                            _ => (authority, String::new()),
                        };
                        let (before_hash, hash) = match remainder.split_once('#') {
                            Some((before, hash)) => (before, format!("#{hash}")),
                            None => (remainder, String::new()),
                        };
                        let (pathname, search) = match before_hash.split_once('?') {
                            Some((path, query)) => (path.to_string(), format!("?{query}")),
                            None => (
                                if before_hash.is_empty() {
                                    "/".to_string()
                                } else {
                                    before_hash.to_string()
                                },
                                String::new(),
                            ),
                        };
                        let mut location = object.borrow_mut();
                        location.set_data("protocol", Value::string(format!("{scheme}:")));
                        location.set_data("hostname", Value::string(host));
                        location.set_data(
                            "host",
                            Value::string(if port.is_empty() {
                                host.to_string()
                            } else {
                                format!("{host}:{port}")
                            }),
                        );
                        location.set_data("port", Value::string(port));
                        location.set_data("pathname", Value::string(pathname));
                        location.set_data("search", Value::string(search));
                        location.set_data("hash", Value::string(hash));
                        location.set_data("href", Value::string(url.clone()));
                        location
                            .set_data("origin", Value::string(format!("{scheme}://{authority}")));
                        drop(location);
                        Ok(Value::Object(object))
                    }),
                );
                object.borrow_mut().define_property(
                    "location",
                    Property::accessor(Some(location_getter), None, true),
                );
            }
            if !has_current_script {
                let current_script_getter = rt.make_native_function(
                    "get currentScript",
                    0,
                    Rc::new(|rt, _doc, _this, _args| {
                        let Some(source) = rt.current_source() else {
                            return Ok(Value::Null);
                        };
                        let name = source.name().to_string();
                        if !name.starts_with("http://") && !name.starts_with("https://") {
                            return Ok(Value::Null);
                        }
                        let script = rt.new_object();
                        let url = name.clone();
                        let get_attribute = rt.make_native_function(
                            "getAttribute",
                            1,
                            Rc::new(move |rt, doc, _this, args| {
                                let key = rt.js_to_string(doc, &arg(args, 0))?;
                                if key.eq_ignore_ascii_case("src") {
                                    Ok(Value::string(url.clone()))
                                } else {
                                    Ok(Value::Null)
                                }
                            }),
                        );
                        script.borrow_mut().set_data("getAttribute", get_attribute);
                        script.borrow_mut().set_data("src", Value::string(name));
                        Ok(Value::Object(script))
                    }),
                );
                object.borrow_mut().define_property(
                    "currentScript",
                    Property::accessor(Some(current_script_getter), None, true),
                );
            }
            Ok(Value::Object(object))
        }),
    );
    global
        .borrow_mut()
        .define_property("document", Property::accessor(Some(getter), None, true));
    define_method(
        rt,
        &global,
        "addEventListener",
        2,
        Rc::new(|rt, doc, _this, args| {
            let type_value = arg(args, 0);
            let event_type = rt.js_to_string(doc, &type_value)?;
            let callback = arg(args, 1);
            if !callback.is_callable() {
                return Err(rt.type_error("event listener must be a function"));
            }
            let options = arg(args, 2);
            let (capture, once, passive) = if options.is_object() {
                (
                    rt.get_property(doc, &options, "capture")?.truthy(),
                    rt.get_property(doc, &options, "once")?.truthy(),
                    rt.get_property(doc, &options, "passive")?.truthy(),
                )
            } else {
                (options.truthy(), false, false)
            };
            dom::add_listener(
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
        &global,
        "removeEventListener",
        2,
        Rc::new(|rt, doc, _this, args| {
            let type_value = arg(args, 0);
            let event_type = rt.js_to_string(doc, &type_value)?;
            let callback = arg(args, 1);
            let options = arg(args, 2);
            let capture = if options.is_object() {
                rt.get_property(doc, &options, "capture")?.truthy()
            } else {
                options.truthy()
            };
            dom::remove_listener(rt, doc.root(), &event_type, &callback, capture);
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &global,
        "dispatchEvent",
        1,
        Rc::new(|rt, doc, _this, args| {
            let event_value = arg(args, 0);
            let root = doc.root();
            let not_canceled = dom::dispatch_event_with_object(rt, doc, root, &event_value)?;
            Ok(Value::Bool(not_canceled))
        }),
    );
    let navigator = rt.new_object();
    navigator
        .borrow_mut()
        .set_data("userAgent", Value::string("VANTA/0.1"));
    navigator
        .borrow_mut()
        .set_data("language", Value::string("en-US"));
    navigator.borrow_mut().set_data(
        "languages",
        rt.new_array_value(vec![Value::string("en-US"), Value::string("en")]),
    );
    navigator
        .borrow_mut()
        .set_data("platform", Value::string("Linux x86_64"));
    navigator.borrow_mut().set_data("onLine", Value::Bool(true));
    navigator
        .borrow_mut()
        .set_data("cookieEnabled", Value::Bool(true));
    define_global(rt, "navigator", Value::Object(navigator));
    // Keep the Promise status enum and host object type referenced for host
    // wrapper diagnostics.
    let _ = std::mem::size_of::<HostObject>();
}
