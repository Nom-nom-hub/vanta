//! Basic `ArrayBuffer`, `DataView`, and typed-array built-ins.
//!
//! Supported views: `Uint8Array`, `Int32Array`, and `Float64Array`, backed by
//! shared little-endian byte storage. Indexed reads/writes, `length`,
//! `byteLength`, `byteOffset`, `buffer`, `subarray`, `slice`, `set`, static
//! `from`/`of`, and `DataView` numeric get/set methods are implemented.

use std::cell::RefCell;
use std::rc::Rc;

use vanta_dom::Document;

use crate::error::JsError;
use crate::eval::{to_int32, to_uint32};
use crate::runtime::Runtime;
use crate::value::{NativeFn, Object, ObjectKind, TypedArrayKind, Value};

use super::{arg, define_method, install_constructor};

const MAX_ARRAY_BUFFER_BYTES: usize = 64 * 1024 * 1024;

type BufferRef = Rc<RefCell<Object>>;
type ByteStore = Rc<RefCell<Vec<u8>>>;

fn to_index(rt: &mut Runtime, doc: &mut Document, value: &Value) -> Result<usize, JsError> {
    let number = rt.js_to_number(doc, value)?;
    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 {
        return Err(rt.range_error("Invalid typed array length or offset"));
    }
    if number > MAX_ARRAY_BUFFER_BYTES as f64 {
        return Err(rt.range_error("ArrayBuffer allocation exceeds the supported limit"));
    }
    Ok(number as usize)
}

fn normalize_index(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
    len: usize,
) -> Result<usize, JsError> {
    if value.is_undefined() {
        return Ok(len);
    }
    let number = rt.js_to_number(doc, value)?;
    if number.is_nan() {
        return Ok(0);
    }
    if number.is_infinite() {
        return Ok(if number < 0.0 { 0 } else { len });
    }
    let int = number.trunc();
    if int < 0.0 {
        Ok(((len as f64) + int).max(0.0) as usize)
    } else {
        Ok((int as usize).min(len))
    }
}

fn new_buffer_object(
    rt: &mut Runtime,
    length: usize,
    proto: &Rc<RefCell<Object>>,
) -> Result<Value, JsError> {
    if length > MAX_ARRAY_BUFFER_BYTES {
        return Err(rt.range_error("ArrayBuffer allocation exceeds the supported limit"));
    }
    let mut object = Object::new(Some(proto.clone()));
    object.class = "ArrayBuffer".to_string();
    object.kind = ObjectKind::ArrayBuffer {
        data: Rc::new(RefCell::new(vec![0u8; length])),
    };
    Ok(Value::Object(Rc::new(RefCell::new(object))))
}

fn buffer_length(
    rt: &mut Runtime,
    buffer: &Value,
    what: &str,
) -> Result<(ByteStore, usize), JsError> {
    let Some(object) = buffer.as_object() else {
        return Err(rt.type_error(format!("{what} requires an ArrayBuffer")));
    };
    let Some(data) = rt.array_buffer_data(object) else {
        return Err(rt.type_error(format!("{what} requires an ArrayBuffer")));
    };
    let len = data.borrow().len();
    Ok((data, len))
}

fn typed_view(
    rt: &mut Runtime,
    this: &Value,
) -> Result<(TypedArrayKind, BufferRef, usize, usize), JsError> {
    let Some(object) = this.as_object() else {
        return Err(rt.type_error("TypedArray method called on incompatible receiver"));
    };
    match &object.borrow().kind {
        ObjectKind::TypedArray {
            kind,
            buffer,
            byte_offset,
            length,
        } => Ok((*kind, buffer.clone(), *byte_offset, *length)),
        _ => Err(rt.type_error("TypedArray method called on incompatible receiver")),
    }
}

fn make_view(
    rt: &mut Runtime,
    kind: TypedArrayKind,
    buffer: &Rc<RefCell<Object>>,
    byte_offset: usize,
    length: usize,
    proto: &Rc<RefCell<Object>>,
) -> Result<Value, JsError> {
    let Some(data) = rt.array_buffer_data(buffer) else {
        return Err(rt.type_error("typed array requires an ArrayBuffer"));
    };
    let total = data.borrow().len();
    let byte_length = length
        .checked_mul(kind.element_size())
        .ok_or_else(|| rt.range_error("typed array view exceeds buffer bounds"))?;
    let end = byte_offset
        .checked_add(byte_length)
        .ok_or_else(|| rt.range_error("typed array view exceeds buffer bounds"))?;
    if end > total {
        return Err(rt.range_error("typed array view exceeds buffer bounds"));
    }
    Ok(rt.new_typed_array_value(kind, buffer.clone(), byte_offset, length, proto.clone()))
}

fn typed_array_values(
    rt: &mut Runtime,
    doc: &mut Document,
    source: &Value,
) -> Result<Vec<Value>, JsError> {
    if let Value::Object(object) = source {
        if let ObjectKind::TypedArray { length, .. } = &object.borrow().kind {
            let length = *length;
            let mut out = Vec::with_capacity(length.min(4096));
            for index in 0..length {
                out.push(rt.get_property(doc, source, &index.to_string())?);
            }
            return Ok(out);
        }
        if matches!(&object.borrow().kind, ObjectKind::Array { .. }) {
            let length_value = rt.get_property(doc, source, "length")?;
            let length = rt.js_to_number(doc, &length_value)?;
            if !length.is_finite() || length < 0.0 {
                return Err(rt.range_error("Invalid array length"));
            }
            let count = (length as usize).min(MAX_ARRAY_BUFFER_BYTES);
            let mut out = Vec::with_capacity(count.min(4096));
            for index in 0..count {
                out.push(rt.get_property(doc, source, &index.to_string())?);
            }
            return Ok(out);
        }
    }
    let items = rt.iterable_values(doc, source)?;
    Ok(items)
}

fn make_typed_from_values(
    rt: &mut Runtime,
    doc: &mut Document,
    kind: TypedArrayKind,
    values: &[Value],
    buffer_proto: &Rc<RefCell<Object>>,
    proto: &Rc<RefCell<Object>>,
) -> Result<Value, JsError> {
    if values.len() > MAX_ARRAY_BUFFER_BYTES / kind.element_size() {
        return Err(rt.range_error("Typed array length exceeds the supported limit"));
    }
    let buffer_value = new_buffer_object(rt, values.len() * kind.element_size(), buffer_proto)?;
    let Some(buffer_obj) = buffer_value.as_object().cloned() else {
        return Err(rt.type_error("internal ArrayBuffer error"));
    };
    for (index, value) in values.iter().enumerate() {
        let number = rt.js_to_number(doc, value)?;
        rt.typed_array_write_index(&buffer_obj, kind, index, number);
    }
    make_view(rt, kind, &buffer_obj, 0, values.len(), proto)
}

fn install_typed_kind(
    rt: &mut Runtime,
    kind: TypedArrayKind,
    base_proto: &Rc<RefCell<Object>>,
    buffer_proto: &Rc<RefCell<Object>>,
) -> Rc<RefCell<Object>> {
    let proto = Rc::new(RefCell::new(Object::new(Some(base_proto.clone()))));
    proto.borrow_mut().class = kind.name().to_string();
    proto.borrow_mut().set_data(
        "BYTES_PER_ELEMENT",
        Value::Number(kind.element_size() as f64),
    );

    let ctor_proto = proto.clone();
    let ctor_buffer_proto = buffer_proto.clone();
    let ctor = install_constructor(
        rt,
        kind.name(),
        3,
        &proto.clone(),
        Rc::new(move |rt, doc, _this, args| {
            let first = arg(args, 0);
            match first {
                Value::Undefined => {
                    make_typed_from_values(rt, doc, kind, &[], &ctor_buffer_proto, &ctor_proto)
                }
                Value::Number(length) => {
                    let number = rt.js_to_number(doc, &Value::Number(length))?;
                    if !number.is_finite() || number < 0.0 || number.fract() != 0.0 {
                        return Err(rt.range_error("Invalid typed array length"));
                    }
                    let count = number as usize;
                    if count > MAX_ARRAY_BUFFER_BYTES / kind.element_size() {
                        return Err(
                            rt.range_error("Typed array length exceeds the supported limit")
                        );
                    }
                    let buffer_value =
                        new_buffer_object(rt, count * kind.element_size(), &ctor_buffer_proto)?;
                    let Some(buffer_obj) = buffer_value.as_object().cloned() else {
                        return Err(rt.type_error("internal ArrayBuffer error"));
                    };
                    make_view(rt, kind, &buffer_obj, 0, count, &ctor_proto)
                }
                Value::Object(ref object)
                    if matches!(object.borrow().kind, ObjectKind::ArrayBuffer { .. }) =>
                {
                    let Some(buffer_obj) = first.as_object().cloned() else {
                        return Err(rt.type_error("internal ArrayBuffer error"));
                    };
                    let (_, total) = buffer_length(rt, &first, "typed array")?;
                    let offset = if args.len() > 1 && !args[1].is_undefined() {
                        to_index(rt, doc, &args[1])?
                    } else {
                        0
                    };
                    if offset % kind.element_size() != 0 || offset > total {
                        return Err(rt.range_error("Invalid typed array byteOffset"));
                    }
                    let available = total - offset;
                    let length = if args.len() > 2 && !args[2].is_undefined() {
                        to_index(rt, doc, &args[2])?
                    } else {
                        available / kind.element_size()
                    };
                    make_view(rt, kind, &buffer_obj, offset, length, &ctor_proto)
                }
                Value::Object(_) => {
                    let values = typed_array_values(rt, doc, &first)?;
                    make_typed_from_values(rt, doc, kind, &values, &ctor_buffer_proto, &ctor_proto)
                }
                _ => Err(rt.type_error(format!(
                    "First argument to {} must be a number, ArrayBuffer, or array-like object",
                    kind.name()
                ))),
            }
        }),
    );
    if let Some(ctor_obj) = ctor.as_object().cloned() {
        ctor_obj.borrow_mut().set_data(
            "BYTES_PER_ELEMENT",
            Value::Number(kind.element_size() as f64),
        );
        let from_proto = proto.clone();
        let from_buffer = buffer_proto.clone();
        define_method(
            rt,
            &ctor_obj,
            "from",
            1,
            Rc::new(move |rt, doc, _this, args| {
                let source = arg(args, 0);
                let mut values = typed_array_values(rt, doc, &source)?;
                let mapper = arg(args, 1);
                if mapper.is_callable() {
                    let mut mapped = Vec::with_capacity(values.len());
                    for (index, value) in values.iter().enumerate() {
                        mapped.push(rt.call_value(
                            doc,
                            &mapper,
                            Value::Undefined,
                            &[value.clone(), Value::Number(index as f64)],
                        )?);
                    }
                    values = mapped;
                }
                make_typed_from_values(rt, doc, kind, &values, &from_buffer, &from_proto)
            }),
        );
        let of_proto = proto.clone();
        let of_buffer = buffer_proto.clone();
        define_method(
            rt,
            &ctor_obj,
            "of",
            0,
            Rc::new(move |rt, doc, _this, args| {
                make_typed_from_values(rt, doc, kind, args, &of_buffer, &of_proto)
            }),
        );
    }
    proto
}

fn install_base_methods(rt: &mut Runtime, base: &Rc<RefCell<Object>>) {
    // Prototype marker so `subarray` can return the concrete prototype.
    define_method(
        rt,
        base,
        "subarray",
        2,
        Rc::new(|rt, doc, this, args| {
            let (kind, buffer, byte_offset, length) = typed_view(rt, &this)?;
            let start = normalize_index(rt, doc, &arg(args, 0), length)?;
            let end = normalize_index(rt, doc, &arg(args, 1), length)?;
            let new_length = end.saturating_sub(start);
            let new_offset = byte_offset + start * kind.element_size();
            let proto = match &this {
                Value::Object(object) => object
                    .borrow()
                    .prototype
                    .clone()
                    .unwrap_or_else(|| rt.intrinsics.object_proto.clone()),
                _ => rt.intrinsics.object_proto.clone(),
            };
            let mut object = Object::new(Some(proto));
            object.class = kind.name().to_string();
            object.kind = ObjectKind::TypedArray {
                kind,
                buffer,
                byte_offset: new_offset,
                length: new_length,
            };
            Ok(Value::Object(Rc::new(RefCell::new(object))))
        }),
    );
    define_method(
        rt,
        base,
        "slice",
        2,
        Rc::new(|rt, doc, this, args| {
            let (kind, buffer, byte_offset, length) = typed_view(rt, &this)?;
            let start = normalize_index(rt, doc, &arg(args, 0), length)?;
            let end = normalize_index(rt, doc, &arg(args, 1), length)?;
            let count = end.saturating_sub(start);
            let proto = match &this {
                Value::Object(object) => object
                    .borrow()
                    .prototype
                    .clone()
                    .unwrap_or_else(|| rt.intrinsics.object_proto.clone()),
                _ => rt.intrinsics.object_proto.clone(),
            };
            let mut object = Object::new(Some(proto));
            object.class = kind.name().to_string();
            // Allocate through a temporary ArrayBuffer-like object using the
            // root ArrayBuffer prototype from the buffer chain.
            let buffer_proto = buffer
                .borrow()
                .prototype
                .clone()
                .unwrap_or_else(|| rt.intrinsics.object_proto.clone());
            let new_bytes = count * kind.element_size();
            let mut data = vec![0u8; new_bytes];
            {
                let source = rt
                    .array_buffer_data(&buffer)
                    .ok_or_else(|| rt.type_error("invalid typed array buffer"))?;
                let source = source.borrow();
                let from = byte_offset + start * kind.element_size();
                if let Some(slice) = source.get(from..from + new_bytes) {
                    data.copy_from_slice(slice);
                }
            }
            let mut backing = Object::new(Some(buffer_proto));
            backing.class = "ArrayBuffer".to_string();
            backing.kind = ObjectKind::ArrayBuffer {
                data: Rc::new(RefCell::new(data)),
            };
            let backing = Rc::new(RefCell::new(backing));
            let proto = object
                .prototype
                .clone()
                .unwrap_or_else(|| rt.intrinsics.object_proto.clone());
            make_view(rt, kind, &backing, 0, count, &proto)
        }),
    );
    define_method(
        rt,
        base,
        "set",
        1,
        Rc::new(|rt, doc, this, args| {
            let (kind, buffer, byte_offset, length) = typed_view(rt, &this)?;
            let source = arg(args, 0);
            let target_offset = if args.len() > 1 && !args[1].is_undefined() {
                to_index(rt, doc, &args[1])?
            } else {
                0
            };
            let values = typed_array_values(rt, doc, &source)?;
            if target_offset + values.len() > length {
                return Err(rt.type_error("offset is out of bounds for typed array set"));
            }
            let mut numbers = Vec::with_capacity(values.len());
            for value in &values {
                numbers.push(rt.js_to_number(doc, value)?);
            }
            for (index, number) in numbers.into_iter().enumerate() {
                let byte_index = (byte_offset / kind.element_size()) + target_offset + index;
                let _ = rt.typed_array_write_index(&buffer, kind, byte_index, number);
            }
            Ok(Value::Undefined)
        }),
    );
}

fn install_array_buffer(rt: &mut Runtime) -> Rc<RefCell<Object>> {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let ctor_bytes_proto = proto.clone();
    let ctor = install_constructor(
        rt,
        "ArrayBuffer",
        1,
        &proto.clone(),
        Rc::new(move |rt, doc, _this, args| {
            let length = if args.first().is_none_or(Value::is_undefined) {
                0
            } else {
                to_index(rt, doc, &arg(args, 0))?
            };
            new_buffer_object(rt, length, &ctor_bytes_proto)
        }),
    );
    let _ = ctor_proto;
    if let Some(ctor_obj) = ctor.as_object().cloned() {
        define_method(
            rt,
            &ctor_obj,
            "isView",
            1,
            Rc::new(|_rt, _doc, _this, args| {
                let is_view = matches!(
                    arg(args, 0),
                    Value::Object(object)
                        if matches!(
                            object.borrow().kind,
                            ObjectKind::TypedArray { .. } | ObjectKind::DataView { .. }
                        )
                );
                Ok(Value::Bool(is_view))
            }),
        );
    }
    define_method(
        rt,
        &proto,
        "slice",
        2,
        Rc::new(|rt, doc, this, args| {
            let (data, total) = buffer_length(rt, &this, "ArrayBuffer.prototype.slice")?;
            let start = normalize_index(rt, doc, &arg(args, 0), total)?;
            let end = normalize_index(rt, doc, &arg(args, 1), total)?;
            let count = end.saturating_sub(start);
            let mut out = vec![0u8; count];
            out.copy_from_slice(&data.borrow()[start..start + count]);
            let proto = match &this {
                Value::Object(object) => object
                    .borrow()
                    .prototype
                    .clone()
                    .unwrap_or_else(|| rt.intrinsics.object_proto.clone()),
                _ => rt.intrinsics.object_proto.clone(),
            };
            let mut object = Object::new(Some(proto));
            object.class = "ArrayBuffer".to_string();
            object.kind = ObjectKind::ArrayBuffer {
                data: Rc::new(RefCell::new(out)),
            };
            Ok(Value::Object(Rc::new(RefCell::new(object))))
        }),
    );
    proto
}

fn view_parts(rt: &mut Runtime, this: &Value) -> Result<(ByteStore, usize, usize), JsError> {
    let Some(object) = this.as_object() else {
        return Err(rt.type_error("DataView method called on incompatible receiver"));
    };
    let (buffer, byte_offset, byte_length) = match &object.borrow().kind {
        ObjectKind::DataView {
            buffer,
            byte_offset,
            byte_length,
        } => (buffer.clone(), *byte_offset, *byte_length),
        _ => return Err(rt.type_error("DataView method called on incompatible receiver")),
    };
    let data = rt
        .array_buffer_data(&buffer)
        .ok_or_else(|| rt.type_error("DataView has invalid buffer"))?;
    Ok((data, byte_offset, byte_length))
}

fn view_read(
    rt: &mut Runtime,
    doc: &mut Document,
    this: &Value,
    args: &[Value],
    size: usize,
    little_endian: bool,
) -> Result<[u8; 8], JsError> {
    let (data, byte_offset, byte_length) = view_parts(rt, this)?;
    let offset = to_index(rt, doc, &arg(args, 0))?;
    if offset + size > byte_length {
        return Err(rt.range_error("DataView read is outside the view bounds"));
    }
    let start = byte_offset + offset;
    let mut bytes = [0u8; 8];
    let borrow = data.borrow();
    let source = borrow
        .get(start..start + size)
        .ok_or_else(|| rt.range_error("DataView read is outside the buffer bounds"))?;
    bytes[..size].copy_from_slice(source);
    if little_endian && size > 1 {
        bytes[..size].reverse();
    }
    Ok(bytes)
}

fn view_write(
    rt: &mut Runtime,
    doc: &mut Document,
    this: &Value,
    args: &[Value],
    bytes: &[u8],
    little_endian: bool,
) -> Result<(), JsError> {
    let (data, byte_offset, byte_length) = view_parts(rt, this)?;
    let offset = to_index(rt, doc, &arg(args, 0))?;
    if offset + bytes.len() > byte_length {
        return Err(rt.range_error("DataView write is outside the view bounds"));
    }
    let start = byte_offset + offset;
    let mut payload = bytes.to_vec();
    if little_endian && bytes.len() > 1 {
        payload.reverse();
    }
    let mut borrow = data.borrow_mut();
    let Some(target) = borrow.get_mut(start..start + payload.len()) else {
        return Err(rt.range_error("DataView write is outside the buffer bounds"));
    };
    target.copy_from_slice(&payload);
    Ok(())
}

fn install_data_view(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let _ = install_constructor(
        rt,
        "DataView",
        3,
        &proto.clone(),
        Rc::new(move |rt, doc, _this, args| {
            let buffer_value = arg(args, 0);
            let Some(buffer) = buffer_value.as_object().cloned() else {
                return Err(rt.type_error("DataView requires an ArrayBuffer"));
            };
            let (_, total) = buffer_length(rt, &buffer_value, "DataView")?;
            let byte_offset = if args.len() > 1 && !args[1].is_undefined() {
                to_index(rt, doc, &args[1])?
            } else {
                0
            };
            if byte_offset > total {
                return Err(rt.range_error("DataView byteOffset is outside the buffer"));
            }
            let byte_length = if args.len() > 2 && !args[2].is_undefined() {
                to_index(rt, doc, &args[2])?
            } else {
                total - byte_offset
            };
            if byte_offset + byte_length > total {
                return Err(rt.range_error("DataView byteLength is outside the buffer"));
            }
            let mut object = Object::new(Some(ctor_proto.clone()));
            object.class = "DataView".to_string();
            object.kind = ObjectKind::DataView {
                buffer,
                byte_offset,
                byte_length,
            };
            Ok(Value::Object(Rc::new(RefCell::new(object))))
        }),
    );

    let getters: &[(&str, usize)] = &[
        ("getUint8", 1),
        ("getInt8", 1),
        ("getUint16", 2),
        ("getInt16", 2),
        ("getUint32", 4),
        ("getInt32", 4),
        ("getFloat32", 4),
        ("getFloat64", 8),
    ];
    for (name, size) in getters {
        let name_owned = *name;
        let size = *size;
        let func: NativeFn = Rc::new(move |rt, doc, this, args| {
            let little = if size == 1 {
                true
            } else if args.len() > 1 {
                args[1].truthy()
            } else {
                false
            };
            let bytes = view_read(rt, doc, &this, args, size, little)?;
            let value = match name_owned {
                "getUint8" => f64::from(bytes[0]),
                "getInt8" => f64::from(bytes[0] as i8),
                "getUint16" => f64::from(u16::from_be_bytes([bytes[0], bytes[1]])),
                "getInt16" => f64::from(i16::from_be_bytes([bytes[0], bytes[1]])),
                "getUint32" => {
                    f64::from(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                }
                "getInt32" => {
                    f64::from(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                }
                "getFloat32" => {
                    f64::from(f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
                }
                "getFloat64" => f64::from_be_bytes([
                    bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
                ]),
                _ => f64::NAN,
            };
            Ok(Value::Number(value))
        });
        define_method(rt, &proto, name, 1, func);
    }
    let setters: &[(&str, usize)] = &[
        ("setUint8", 1),
        ("setInt8", 1),
        ("setUint16", 2),
        ("setInt16", 2),
        ("setUint32", 4),
        ("setInt32", 4),
        ("setFloat32", 4),
        ("setFloat64", 8),
    ];
    for (name, size) in setters {
        let name_owned = *name;
        let size = *size;
        let func: NativeFn = Rc::new(move |rt, doc, this, args| {
            let little = if size == 1 {
                true
            } else if args.len() > 2 {
                args[2].truthy()
            } else {
                false
            };
            let number = rt.js_to_number(doc, &arg(args, 1))?;
            let bytes: Vec<u8> = match name_owned {
                "setUint8" => vec![to_uint32(number) as u8],
                "setInt8" => vec![(to_int32(number) as i8) as u8],
                "setUint16" => (to_uint32(number) as u16).to_be_bytes().to_vec(),
                "setInt16" => (to_int32(number) as i16).to_be_bytes().to_vec(),
                "setUint32" => to_uint32(number).to_be_bytes().to_vec(),
                "setInt32" => to_int32(number).to_be_bytes().to_vec(),
                "setFloat32" => (number as f32).to_be_bytes().to_vec(),
                "setFloat64" => number.to_be_bytes().to_vec(),
                _ => Vec::new(),
            };
            view_write(rt, doc, &this, args, &bytes, little)?;
            Ok(Value::Undefined)
        });
        define_method(rt, &proto, name, 2, func);
    }
}

pub(super) fn install(rt: &mut Runtime) {
    let buffer_proto = install_array_buffer(rt);
    let base = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    install_base_methods(rt, &base);
    let _uint8 = install_typed_kind(rt, TypedArrayKind::Uint8, &base, &buffer_proto);
    let _int32 = install_typed_kind(rt, TypedArrayKind::Int32, &base, &buffer_proto);
    let _float64 = install_typed_kind(rt, TypedArrayKind::Float64, &base, &buffer_proto);
    install_data_view(rt);
}
