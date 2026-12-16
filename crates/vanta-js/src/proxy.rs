//! `Proxy` and `Reflect` basics.
//!
//! `Proxy` supports the `get`, `set`, `has`, `deleteProperty`, `ownKeys`,
//! `apply`, and `construct` traps, delegating to the target when no trap is
//! present. `Reflect` exposes the matching reflective operations. Symbol keys
//! are not part of the Phase 6 value model.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;

use crate::error::JsError;
use crate::runtime::Runtime;
use crate::value::{Object, ObjectKind, Property, PropertyKind, Value};

use super::{arg, define_global, define_method};

fn object_argument(
    rt: &mut Runtime,
    value: &Value,
    what: &str,
) -> Result<Rc<RefCell<Object>>, JsError> {
    match value {
        Value::Object(object) if !matches!(object.borrow().kind, ObjectKind::BigInt(_)) => {
            Ok(object.clone())
        }
        _ => Err(rt.type_error(format!("{what} must be an object"))),
    }
}

fn array_like_values(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
) -> Result<Vec<Value>, JsError> {
    let Value::Object(object) = value else {
        return Err(rt.type_error("Reflect argument list must be an object"));
    };
    if matches!(
        object.borrow().kind,
        ObjectKind::Array { .. } | ObjectKind::TypedArray { .. }
    ) {
        return rt.iterable_values(doc, value);
    }
    let length_value = rt.get_property(doc, value, "length")?;
    let length = rt.js_to_number(doc, &length_value)?;
    if !length.is_finite() || length < 0.0 {
        return Err(rt.type_error("invalid arguments length"));
    }
    let count = (length as usize).min(1_000_000);
    let mut out = Vec::with_capacity(count.min(4096));
    for index in 0..count {
        out.push(rt.get_property(doc, value, &index.to_string())?);
    }
    Ok(out)
}

fn install_proxy(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let constructor = rt.make_native_function(
        "Proxy",
        2,
        Rc::new(move |rt, _doc, _this, args| {
            let target_value = arg(args, 0);
            let handler_value = arg(args, 1);
            let target = object_argument(rt, &target_value, "Proxy target")?;
            let handler = object_argument(rt, &handler_value, "Proxy handler")?;
            let mut object = Object::new(Some(ctor_proto.clone()));
            object.class = "Proxy".to_string();
            object.kind = ObjectKind::Proxy { target, handler };
            Ok(Value::Object(Rc::new(RefCell::new(object))))
        }),
    );
    if let Value::Object(constructor_obj) = &constructor {
        constructor_obj.borrow_mut().define_property(
            "prototype",
            Property::data_with(Value::Object(proto.clone()), false, false, false),
        );
    }
    proto.borrow_mut().define_property(
        "constructor",
        Property::data_with(constructor.clone(), true, false, true),
    );
    define_global(rt, "Proxy", constructor);
}

fn define_reflect_method(
    rt: &Runtime,
    target: &Rc<RefCell<Object>>,
    name: &str,
    length: usize,
    func: crate::value::NativeFn,
) {
    define_method(rt, target, name, length, func);
}

fn install_reflect(rt: &mut Runtime) {
    let reflect = rt.new_object();
    define_reflect_method(
        rt,
        &reflect,
        "get",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let _ = object_argument(rt, &target, "Reflect.get target")?;
            let key_value = arg(args, 1);
            let key = rt.js_to_string(doc, &key_value)?;
            rt.get_property(doc, &target, &key)
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "set",
        3,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let _ = object_argument(rt, &target, "Reflect.set target")?;
            let key = rt.js_to_string(doc, &arg(args, 1))?;
            rt.set_property(doc, &target, &key, arg(args, 2), false)?;
            Ok(Value::Bool(true))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "has",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let _ = object_argument(rt, &target, "Reflect.has target")?;
            let key = rt.js_to_string(doc, &arg(args, 1))?;
            Ok(Value::Bool(rt.has_property(doc, &target, &key)?))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "deleteProperty",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let _ = object_argument(rt, &target, "Reflect.deleteProperty target")?;
            let key = rt.js_to_string(doc, &arg(args, 1))?;
            Ok(Value::Bool(rt.delete_property(doc, &target, &key, false)?))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "ownKeys",
        1,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            let _ = object_argument(rt, &target, "Reflect.ownKeys target")?;
            let keys = rt
                .own_property_keys(doc, &target)?
                .into_iter()
                .map(Value::string)
                .collect();
            Ok(rt.new_array_value(keys))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "apply",
        3,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            if !target.is_callable() {
                return Err(rt.type_error("Reflect.apply target is not callable"));
            }
            let this_arg = arg(args, 1);
            let arg_list = array_like_values(rt, doc, &arg(args, 2))?;
            rt.call_value(doc, &target, this_arg, &arg_list)
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "construct",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target = arg(args, 0);
            if !target.is_callable() {
                return Err(rt.type_error("Reflect.construct target is not a constructor"));
            }
            let arg_list = array_like_values(rt, doc, &arg(args, 1))?;
            if args.len() > 2 && !args[2].is_undefined() {
                let new_target = arg(args, 2);
                if !new_target.is_callable() {
                    return Err(rt.type_error("Reflect.construct newTarget is not a constructor"));
                }
                rt.construct_value(doc, &new_target, &arg_list)
            } else {
                rt.construct_value(doc, &target, &arg_list)
            }
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "getPrototypeOf",
        1,
        Rc::new(|rt, _doc, _this, args| {
            let target = object_argument(rt, &arg(args, 0), "Reflect.getPrototypeOf target")?;
            let proto = target.borrow().prototype.clone();
            Ok(match proto {
                Some(proto) => Value::Object(proto),
                None => Value::Null,
            })
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "setPrototypeOf",
        2,
        Rc::new(|rt, _doc, _this, args| {
            let target = object_argument(rt, &arg(args, 0), "Reflect.setPrototypeOf target")?;
            let proto_value = arg(args, 1);
            let new_proto = match proto_value {
                Value::Null => None,
                Value::Object(object) => Some(object),
                _ => {
                    return Err(
                        rt.type_error("Reflect.setPrototypeOf prototype must be an object or null")
                    );
                }
            };
            target.borrow_mut().prototype = new_proto;
            Ok(Value::Bool(true))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "defineProperty",
        3,
        Rc::new(|rt, doc, _this, args| {
            let target = object_argument(rt, &arg(args, 0), "Reflect.defineProperty target")?;
            let key = rt.js_to_string(doc, &arg(args, 1))?;
            let descriptor = arg(args, 2);
            let Value::Object(desc_obj) = &descriptor else {
                return Err(rt.type_error("Property description must be an object"));
            };
            let desc = desc_obj.borrow();
            if desc.own_property("get").is_some() || desc.own_property("set").is_some() {
                let get = match desc.own_property("get").and_then(|p| match &p.kind {
                    PropertyKind::Data { value, .. } => Some(value.clone()),
                    _ => None,
                }) {
                    Some(Value::Undefined) | None => None,
                    Some(value) if value.is_callable() => Some(value),
                    Some(_) => return Err(rt.type_error("Getter must be a function")),
                };
                let set = match desc.own_property("set").and_then(|p| match &p.kind {
                    PropertyKind::Data { value, .. } => Some(value.clone()),
                    _ => None,
                }) {
                    Some(Value::Undefined) | None => None,
                    Some(value) if value.is_callable() => Some(value),
                    Some(_) => return Err(rt.type_error("Setter must be a function")),
                };
                let enumerable = desc
                    .own_property("enumerable")
                    .and_then(|p| match &p.kind {
                        PropertyKind::Data { value, .. } => Some(value.truthy()),
                        _ => None,
                    })
                    .unwrap_or(false);
                drop(desc);
                if target.borrow().frozen {
                    return Ok(Value::Bool(false));
                }
                target
                    .borrow_mut()
                    .define_property(key, Property::accessor(get, set, enumerable));
                return Ok(Value::Bool(true));
            }
            let value = desc
                .own_property("value")
                .and_then(|property| match &property.kind {
                    PropertyKind::Data { value, .. } => Some(value.clone()),
                    _ => None,
                })
                .unwrap_or(Value::Undefined);
            let flag = |name: &str| {
                desc.own_property(name)
                    .and_then(|property| match &property.kind {
                        PropertyKind::Data { value, .. } => Some(value.truthy()),
                        _ => None,
                    })
                    .unwrap_or(false)
            };
            let writable = flag("writable");
            let enumerable = flag("enumerable");
            let configurable = flag("configurable");
            drop(desc);
            if target.borrow().frozen {
                return Ok(Value::Bool(false));
            }
            target.borrow_mut().define_property(
                key,
                Property {
                    kind: PropertyKind::Data { value, writable },
                    enumerable,
                    configurable,
                },
            );
            Ok(Value::Bool(true))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "getOwnPropertyDescriptor",
        2,
        Rc::new(|rt, doc, _this, args| {
            let target =
                object_argument(rt, &arg(args, 0), "Reflect.getOwnPropertyDescriptor target")?;
            let key = rt.js_to_string(doc, &arg(args, 1))?;
            let Some(property) = target.borrow().own_property(&key).cloned() else {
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
    define_reflect_method(
        rt,
        &reflect,
        "isExtensible",
        1,
        Rc::new(|rt, _doc, _this, args| {
            let target = object_argument(rt, &arg(args, 0), "Reflect.isExtensible target")?;
            let extensible = !target.borrow().frozen;
            Ok(Value::Bool(extensible))
        }),
    );
    define_reflect_method(
        rt,
        &reflect,
        "preventExtensions",
        1,
        Rc::new(|rt, _doc, _this, args| {
            let target = object_argument(rt, &arg(args, 0), "Reflect.preventExtensions target")?;
            target.borrow_mut().frozen = true;
            Ok(Value::Bool(true))
        }),
    );
    define_global(rt, "Reflect", Value::Object(reflect));
}

pub(super) fn install(rt: &mut Runtime) {
    install_proxy(rt);
    install_reflect(rt);
}
