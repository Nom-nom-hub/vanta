//! `Map` and `Set` collections with iterable `keys`, `values`, `entries`,
//! and `forEach` support. Stored as ordinary objects with non-enumerable
//! internal arrays so they work with the existing property model.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;

use crate::error::JsError;
use crate::runtime::Runtime;
use crate::value::{NativeFn, Object, ObjectKind, Property, Value};

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
}

fn this_object(rt: &mut Runtime, this: &Value) -> Result<crate::value::ObjRef, JsError> {
    match this {
        Value::Object(object) => Ok(object.clone()),
        _ => Err(rt.type_error("collection method called on a non-object receiver")),
    }
}

fn require_callable(rt: &mut Runtime, value: &Value, what: &str) -> Result<Value, JsError> {
    if value.is_callable() {
        Ok(value.clone())
    } else {
        Err(rt.type_error(format!("{what} is not a function")))
    }
}

fn define_method(
    rt: &Runtime,
    target: &crate::value::ObjRef,
    name: &str,
    length: usize,
    func: NativeFn,
) {
    let value = rt.make_native_function(name, length, func);
    target
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn define_accessor(rt: &Runtime, target: &crate::value::ObjRef, name: &str, getter: NativeFn) {
    let get = rt.make_native_function(&format!("get {name}"), 0, getter);
    target
        .borrow_mut()
        .define_property(name, Property::accessor(Some(get), None, false));
}

fn define_global(rt: &Runtime, name: &str, value: Value) {
    rt.global
        .borrow_mut()
        .define_property(name, Property::data_with(value, true, false, true));
}

fn install_collection_constructor(
    rt: &mut Runtime,
    name: &str,
    proto: &crate::value::ObjRef,
    func: NativeFn,
) -> Value {
    let value = rt.make_native_function(name, 1, func);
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

fn same_value_zero(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Undefined, Value::Undefined) => true,
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => {
            if x.is_nan() && y.is_nan() {
                true
            } else {
                x == y
            }
        }
        (Value::String(x), Value::String(y)) => x == y,
        (Value::Object(x), Value::Object(y)) => Rc::ptr_eq(x, y),
        _ => false,
    }
}

fn array_len(value: &Value) -> usize {
    match value {
        Value::Object(object) => match object.borrow().kind {
            ObjectKind::Array { length } => length as usize,
            _ => 0,
        },
        _ => 0,
    }
}

pub(crate) fn init(rt: &mut Runtime) {
    install_map(rt);
    install_set(rt);
    install_weak_map(rt);
    install_weak_set(rt);
}

fn install_map(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let ctor = install_collection_constructor(
        rt,
        "Map",
        &proto,
        Rc::new(move |rt, doc, _this, args| {
            let object = rt.new_object_with_proto(Some(ctor_proto.clone()));
            object.borrow_mut().class = "Map".to_string();
            let entries = rt.new_array_value(Vec::new());
            rt.set_hidden_property(&object, "__vanta_map_entries", entries.clone());
            if let Some(iterable) = args.first().filter(|value| !value.is_undefined()) {
                let items = rt.iterable_values(doc, iterable)?;
                for item in items {
                    let key = rt.get_property(doc, &item, "0")?;
                    let value = rt.get_property(doc, &item, "1")?;
                    map_set(rt, doc, &entries, key, value)?;
                }
            }
            Ok(Value::Object(object))
        }),
    );
    let _ = ctor;

    define_accessor(
        rt,
        &proto,
        "size",
        Rc::new(|rt, _doc, this, _args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            Ok(Value::Number(array_len(&entries) as f64))
        }),
    );
    define_method(
        rt,
        &proto,
        "set",
        2,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            map_set(rt, doc, &entries, arg(args, 0), arg(args, 1))?;
            Ok(Value::Object(map))
        }),
    );
    define_method(
        rt,
        &proto,
        "get",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            map_get(rt, doc, &entries, &arg(args, 0))
        }),
    );
    define_method(
        rt,
        &proto,
        "has",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            let found = map_find(rt, doc, &entries, &arg(args, 0))?.is_some();
            Ok(Value::Bool(found))
        }),
    );
    define_method(
        rt,
        &proto,
        "delete",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            let deleted = map_delete(rt, doc, &entries, &arg(args, 0))?;
            Ok(Value::Bool(deleted))
        }),
    );
    define_method(
        rt,
        &proto,
        "clear",
        0,
        Rc::new(|rt, doc, this, _args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            if let Value::Object(object) = &entries {
                rt.set_property(
                    doc,
                    &Value::Object(object.clone()),
                    "length",
                    Value::Number(0.0),
                    true,
                )?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "forEach",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let entries = rt.hidden_property_value(&map, "__vanta_map_entries");
            let entries = entries.unwrap_or(Value::Undefined);
            let mut snapshot = Vec::new();
            for index in 0..array_len(&entries) {
                snapshot.push(rt.get_property(doc, &entries, &index.to_string())?);
            }
            for pair in snapshot {
                let key = rt.get_property(doc, &pair, "0")?;
                let value = rt.get_property(doc, &pair, "1")?;
                rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[value, key, Value::Object(map.clone())],
                )?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "keys",
        0,
        Rc::new(|rt, doc, this, _args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            let mut keys = Vec::new();
            for index in 0..array_len(&entries) {
                let pair = rt.get_property(doc, &entries, &index.to_string())?;
                keys.push(rt.get_property(doc, &pair, "0")?);
            }
            Ok(rt.make_iterator_value(keys))
        }),
    );
    define_method(
        rt,
        &proto,
        "values",
        0,
        Rc::new(|rt, doc, this, _args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            let mut values = Vec::new();
            for index in 0..array_len(&entries) {
                let pair = rt.get_property(doc, &entries, &index.to_string())?;
                values.push(rt.get_property(doc, &pair, "1")?);
            }
            Ok(rt.make_iterator_value(values))
        }),
    );
    define_method(
        rt,
        &proto,
        "entries",
        0,
        Rc::new(|rt, doc, this, _args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            let mut items = Vec::new();
            for index in 0..array_len(&entries) {
                items.push(rt.get_property(doc, &entries, &index.to_string())?);
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "@@iterator",
        0,
        Rc::new(|rt, doc, this, _args| {
            let map = this_object(rt, &this)?;
            let entries = rt
                .hidden_property_value(&map, "__vanta_map_entries")
                .unwrap_or(Value::Undefined);
            let mut items = Vec::new();
            for index in 0..array_len(&entries) {
                items.push(rt.get_property(doc, &entries, &index.to_string())?);
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
}

fn map_find(
    rt: &mut Runtime,
    doc: &mut Document,
    entries: &Value,
    key: &Value,
) -> Result<Option<usize>, JsError> {
    for index in 0..array_len(entries) {
        let pair = rt.get_property(doc, entries, &index.to_string())?;
        let existing = rt.get_property(doc, &pair, "0")?;
        if same_value_zero(&existing, key) {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

fn map_set(
    rt: &mut Runtime,
    doc: &mut Document,
    entries: &Value,
    key: Value,
    value: Value,
) -> Result<(), JsError> {
    if let Some(index) = map_find(rt, doc, entries, &key)? {
        let pair = rt.get_property(doc, entries, &index.to_string())?;
        rt.set_property(doc, &pair, "1", value, true)?;
    } else {
        let index = array_len(entries);
        let pair = rt.new_array_value(vec![key, value]);
        rt.set_property(doc, entries, &index.to_string(), pair, true)?;
    }
    Ok(())
}

fn map_get(
    rt: &mut Runtime,
    doc: &mut Document,
    entries: &Value,
    key: &Value,
) -> Result<Value, JsError> {
    if let Some(index) = map_find(rt, doc, entries, key)? {
        let pair = rt.get_property(doc, entries, &index.to_string())?;
        rt.get_property(doc, &pair, "1")
    } else {
        Ok(Value::Undefined)
    }
}

fn map_delete(
    rt: &mut Runtime,
    doc: &mut Document,
    entries: &Value,
    key: &Value,
) -> Result<bool, JsError> {
    let Some(index) = map_find(rt, doc, entries, key)? else {
        return Ok(false);
    };
    let length = array_len(entries);
    for current in index..length.saturating_sub(1) {
        let next = rt.get_property(doc, entries, &(current + 1).to_string())?;
        rt.set_property(doc, entries, &current.to_string(), next, true)?;
    }
    if let Value::Object(object) = entries {
        rt.set_property(
            doc,
            &Value::Object(object.clone()),
            "length",
            Value::Number((length - 1) as f64),
            true,
        )?;
    }
    Ok(true)
}

fn install_set(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let ctor = install_collection_constructor(
        rt,
        "Set",
        &proto,
        Rc::new(move |rt, doc, _this, args| {
            let object = rt.new_object_with_proto(Some(ctor_proto.clone()));
            object.borrow_mut().class = "Set".to_string();
            let values = rt.new_array_value(Vec::new());
            rt.set_hidden_property(&object, "__vanta_set_values", values.clone());
            if let Some(iterable) = args.first().filter(|value| !value.is_undefined()) {
                let items = rt.iterable_values(doc, iterable)?;
                for item in items {
                    set_add(rt, doc, &values, item)?;
                }
            }
            Ok(Value::Object(object))
        }),
    );
    let _ = ctor;

    define_accessor(
        rt,
        &proto,
        "size",
        Rc::new(|rt, _doc, this, _args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            Ok(Value::Number(array_len(&values) as f64))
        }),
    );
    define_method(
        rt,
        &proto,
        "add",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            set_add(rt, doc, &values, arg(args, 0))?;
            Ok(Value::Object(set))
        }),
    );
    define_method(
        rt,
        &proto,
        "has",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let wanted = arg(args, 0);
            let mut found = false;
            for index in 0..array_len(&values) {
                let item = rt.get_property(doc, &values, &index.to_string())?;
                if same_value_zero(&item, &wanted) {
                    found = true;
                    break;
                }
            }
            Ok(Value::Bool(found))
        }),
    );
    define_method(
        rt,
        &proto,
        "delete",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let wanted = arg(args, 0);
            let mut found = None;
            for index in 0..array_len(&values) {
                let item = rt.get_property(doc, &values, &index.to_string())?;
                if same_value_zero(&item, &wanted) {
                    found = Some(index);
                    break;
                }
            }
            let Some(index) = found else {
                return Ok(Value::Bool(false));
            };
            let length = array_len(&values);
            for current in index..length.saturating_sub(1) {
                let next = rt.get_property(doc, &values, &(current + 1).to_string())?;
                rt.set_property(doc, &values, &current.to_string(), next, true)?;
            }
            if let Value::Object(object) = &values {
                rt.set_property(
                    doc,
                    &Value::Object(object.clone()),
                    "length",
                    Value::Number((length - 1) as f64),
                    true,
                )?;
            }
            Ok(Value::Bool(true))
        }),
    );
    define_method(
        rt,
        &proto,
        "clear",
        0,
        Rc::new(|rt, doc, this, _args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            if let Value::Object(object) = &values {
                rt.set_property(
                    doc,
                    &Value::Object(object.clone()),
                    "length",
                    Value::Number(0.0),
                    true,
                )?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "forEach",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let callback = require_callable(rt, &arg(args, 0), "callback")?;
            let this_arg = arg(args, 1);
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let mut snapshot = Vec::new();
            for index in 0..array_len(&values) {
                snapshot.push(rt.get_property(doc, &values, &index.to_string())?);
            }
            for item in snapshot {
                rt.call_value(
                    doc,
                    &callback,
                    this_arg.clone(),
                    &[item.clone(), item, Value::Object(set.clone())],
                )?;
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "values",
        0,
        Rc::new(|rt, doc, this, _args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let mut items = Vec::new();
            for index in 0..array_len(&values) {
                items.push(rt.get_property(doc, &values, &index.to_string())?);
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "keys",
        0,
        Rc::new(|rt, doc, this, _args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let mut items = Vec::new();
            for index in 0..array_len(&values) {
                items.push(rt.get_property(doc, &values, &index.to_string())?);
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "entries",
        0,
        Rc::new(|rt, doc, this, _args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let mut items = Vec::new();
            for index in 0..array_len(&values) {
                let value = rt.get_property(doc, &values, &index.to_string())?;
                items.push(rt.new_array_value(vec![value.clone(), value]));
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
    define_method(
        rt,
        &proto,
        "@@iterator",
        0,
        Rc::new(|rt, doc, this, _args| {
            let set = this_object(rt, &this)?;
            let values = rt
                .hidden_property_value(&set, "__vanta_set_values")
                .unwrap_or(Value::Undefined);
            let mut items = Vec::new();
            for index in 0..array_len(&values) {
                items.push(rt.get_property(doc, &values, &index.to_string())?);
            }
            Ok(rt.make_iterator_value(items))
        }),
    );
}

fn set_add(
    rt: &mut Runtime,
    doc: &mut Document,
    values: &Value,
    value: Value,
) -> Result<(), JsError> {
    for index in 0..array_len(values) {
        let item = rt.get_property(doc, values, &index.to_string())?;
        if same_value_zero(&item, &value) {
            return Ok(());
        }
    }
    let index = array_len(values);
    rt.set_property(doc, values, &index.to_string(), value, true)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// WeakMap / WeakSet
//
// Phase 17 approximation: the interpreter has no tracing garbage collector,
// so entries are held strongly for the lifetime of the runtime. Key validation,
// get/set/has/delete/add semantics, identity comparison, and non-iterability
// match WeakMap/WeakSet; entries are never observed to disappear.
// ---------------------------------------------------------------------------

fn is_weak_key(value: &Value) -> bool {
    matches!(
        value,
        Value::Object(object) if !matches!(object.borrow().kind, crate::value::ObjectKind::BigInt(_))
    )
}

fn weak_find(
    rt: &mut Runtime,
    doc: &mut Document,
    keys: &Value,
    key: &Value,
) -> Result<Option<usize>, JsError> {
    for index in 0..array_len(keys) {
        let item = rt.get_property(doc, keys, &index.to_string())?;
        if let (Value::Object(a), Value::Object(b)) = (&item, key)
            && Rc::ptr_eq(a, b)
        {
            return Ok(Some(index));
        }
    }
    Ok(None)
}

fn install_weak_map(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let _ = install_collection_constructor(
        rt,
        "WeakMap",
        &proto,
        Rc::new(move |rt, doc, _this, args| {
            let object = rt.new_object_with_proto(Some(ctor_proto.clone()));
            object.borrow_mut().class = "WeakMap".to_string();
            let keys = rt.new_array_value(Vec::new());
            let values = rt.new_array_value(Vec::new());
            rt.set_hidden_property(&object, "__vanta_weak_keys", keys.clone());
            rt.set_hidden_property(&object, "__vanta_weak_values", values.clone());
            if let Some(iterable) = args.first().filter(|value| !value.is_undefined()) {
                let items = rt.iterable_values(doc, iterable)?;
                for item in items {
                    let key = rt.get_property(doc, &item, "0")?;
                    let value = rt.get_property(doc, &item, "1")?;
                    if !is_weak_key(&key) {
                        return Err(rt.type_error("Invalid value used as weak map key"));
                    }
                    if let Some(index) = weak_find(rt, doc, &keys, &key)? {
                        rt.set_property(doc, &values, &index.to_string(), value, true)?;
                    } else {
                        let index = array_len(&keys);
                        rt.set_property(doc, &keys, &index.to_string(), key, true)?;
                        rt.set_property(doc, &values, &index.to_string(), value, true)?;
                    }
                }
            }
            Ok(Value::Object(object))
        }),
    );
    define_method(
        rt,
        &proto,
        "get",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let key = arg(args, 0);
            let Some(keys) = rt.hidden_property_value(&map, "__vanta_weak_keys") else {
                return Ok(Value::Undefined);
            };
            let values = rt
                .hidden_property_value(&map, "__vanta_weak_values")
                .unwrap_or(Value::Undefined);
            if let Some(index) = weak_find(rt, doc, &keys, &key)? {
                return rt.get_property(doc, &values, &index.to_string());
            }
            Ok(Value::Undefined)
        }),
    );
    define_method(
        rt,
        &proto,
        "set",
        2,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let key = arg(args, 0);
            if !is_weak_key(&key) {
                return Err(rt.type_error("Invalid value used as weak map key"));
            }
            let value = arg(args, 1);
            let keys = rt
                .hidden_property_value(&map, "__vanta_weak_keys")
                .unwrap_or(Value::Undefined);
            let values = rt
                .hidden_property_value(&map, "__vanta_weak_values")
                .unwrap_or(Value::Undefined);
            if let Some(index) = weak_find(rt, doc, &keys, &key)? {
                rt.set_property(doc, &values, &index.to_string(), value, true)?;
            } else {
                let index = array_len(&keys);
                rt.set_property(doc, &keys, &index.to_string(), key, true)?;
                rt.set_property(doc, &values, &index.to_string(), value, true)?;
            }
            Ok(Value::Object(map))
        }),
    );
    define_method(
        rt,
        &proto,
        "has",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let key = arg(args, 0);
            let Some(keys) = rt.hidden_property_value(&map, "__vanta_weak_keys") else {
                return Ok(Value::Bool(false));
            };
            Ok(Value::Bool(weak_find(rt, doc, &keys, &key)?.is_some()))
        }),
    );
    define_method(
        rt,
        &proto,
        "delete",
        1,
        Rc::new(|rt, doc, this, args| {
            let map = this_object(rt, &this)?;
            let key = arg(args, 0);
            let Some(keys) = rt.hidden_property_value(&map, "__vanta_weak_keys") else {
                return Ok(Value::Bool(false));
            };
            let values = rt
                .hidden_property_value(&map, "__vanta_weak_values")
                .unwrap_or(Value::Undefined);
            if let Some(index) = weak_find(rt, doc, &keys, &key)? {
                let new_keys = rt.new_array_value(Vec::new());
                let new_values = rt.new_array_value(Vec::new());
                let mut out_index = 0usize;
                for old in 0..array_len(&keys) {
                    if old == index {
                        continue;
                    }
                    let old_key = rt.get_property(doc, &keys, &old.to_string())?;
                    let old_value = rt.get_property(doc, &values, &old.to_string())?;
                    rt.set_property(doc, &new_keys, &out_index.to_string(), old_key, true)?;
                    rt.set_property(doc, &new_values, &out_index.to_string(), old_value, true)?;
                    out_index += 1;
                }
                rt.set_hidden_property(&map, "__vanta_weak_keys", new_keys);
                rt.set_hidden_property(&map, "__vanta_weak_values", new_values);
                return Ok(Value::Bool(true));
            }
            Ok(Value::Bool(false))
        }),
    );
}

fn install_weak_set(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let _ = install_collection_constructor(
        rt,
        "WeakSet",
        &proto,
        Rc::new(move |rt, doc, _this, args| {
            let object = rt.new_object_with_proto(Some(ctor_proto.clone()));
            object.borrow_mut().class = "WeakSet".to_string();
            let values = rt.new_array_value(Vec::new());
            rt.set_hidden_property(&object, "__vanta_weak_values", values.clone());
            if let Some(iterable) = args.first().filter(|value| !value.is_undefined()) {
                let items = rt.iterable_values(doc, iterable)?;
                for item in items {
                    if !is_weak_key(&item) {
                        return Err(rt.type_error("Invalid value used in weak set"));
                    }
                    if weak_find(rt, doc, &values, &item)?.is_none() {
                        let index = array_len(&values);
                        rt.set_property(doc, &values, &index.to_string(), item, true)?;
                    }
                }
            }
            Ok(Value::Object(object))
        }),
    );
    define_method(
        rt,
        &proto,
        "add",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let value = arg(args, 0);
            if !is_weak_key(&value) {
                return Err(rt.type_error("Invalid value used in weak set"));
            }
            let values = rt
                .hidden_property_value(&set, "__vanta_weak_values")
                .unwrap_or(Value::Undefined);
            if weak_find(rt, doc, &values, &value)?.is_none() {
                let index = array_len(&values);
                rt.set_property(doc, &values, &index.to_string(), value, true)?;
            }
            Ok(Value::Object(set))
        }),
    );
    define_method(
        rt,
        &proto,
        "has",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let value = arg(args, 0);
            let Some(values) = rt.hidden_property_value(&set, "__vanta_weak_values") else {
                return Ok(Value::Bool(false));
            };
            Ok(Value::Bool(weak_find(rt, doc, &values, &value)?.is_some()))
        }),
    );
    define_method(
        rt,
        &proto,
        "delete",
        1,
        Rc::new(|rt, doc, this, args| {
            let set = this_object(rt, &this)?;
            let value = arg(args, 0);
            let Some(values) = rt.hidden_property_value(&set, "__vanta_weak_values") else {
                return Ok(Value::Bool(false));
            };
            if let Some(index) = weak_find(rt, doc, &values, &value)? {
                let new_values = rt.new_array_value(Vec::new());
                let mut out_index = 0usize;
                for old in 0..array_len(&values) {
                    if old == index {
                        continue;
                    }
                    let item = rt.get_property(doc, &values, &old.to_string())?;
                    rt.set_property(doc, &new_values, &out_index.to_string(), item, true)?;
                    out_index += 1;
                }
                rt.set_hidden_property(&set, "__vanta_weak_values", new_values);
                return Ok(Value::Bool(true));
            }
            Ok(Value::Bool(false))
        }),
    );
}
