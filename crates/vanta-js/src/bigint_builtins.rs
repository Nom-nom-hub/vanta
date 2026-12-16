//! `BigInt` global, prototype methods, and `BigInt.asIntN`/`asUintN`.
//!
//! Values are stored in a 128-bit signed range. Operations that overflow this
//! range throw a `RangeError`; this is a documented Phase 17 limitation.

use std::rc::Rc;

use crate::error::JsError;
use crate::runtime::Runtime;
use crate::value::{Value, bigint_as_int_n, bigint_as_uint_n, format_bigint, parse_bigint_text};

use super::{arg, define_method, install_constructor};

fn this_bigint(rt: &mut Runtime, this: &Value) -> Result<i128, JsError> {
    this.as_bigint()
        .ok_or_else(|| rt.type_error("BigInt method called on a non-BigInt receiver"))
}

fn require_bigint_arg(rt: &mut Runtime, value: &Value) -> Result<i128, JsError> {
    value
        .as_bigint()
        .ok_or_else(|| rt.type_error("BigInt argument expected"))
}

fn bits_argument(
    rt: &mut Runtime,
    doc: &mut vanta_dom::Document,
    value: &Value,
) -> Result<u32, JsError> {
    let number = rt.js_to_number(doc, value)?;
    if !number.is_finite() || number < 0.0 {
        return Err(rt.range_error("BigInt bit count must be a non-negative finite number"));
    }
    let truncated = number.trunc();
    if truncated > 128.0 {
        Ok(128)
    } else {
        Ok(truncated as u32)
    }
}

pub(super) fn install(rt: &mut Runtime) {
    let proto = rt.intrinsics.bigint_proto.clone();
    let ctor = install_constructor(
        rt,
        "BigInt",
        1,
        &proto.clone(),
        Rc::new(|rt, doc, _this, args| {
            let value = arg(args, 0);
            if let Some(bigint) = value.as_bigint() {
                return Ok(rt.new_bigint_value(bigint));
            }
            match value {
                Value::Bool(flag) => Ok(rt.new_bigint_value(i128::from(flag))),
                Value::Number(number) => {
                    if !number.is_finite() || number.fract() != 0.0 {
                        return Err(rt.range_error(
                            "The number passed to BigInt() cannot be converted to a BigInt because it is not an integer",
                        ));
                    }
                    if number < i128::MIN as f64 || number > i128::MAX as f64 {
                        return Err(
                            rt.range_error("BigInt value exceeds the supported 128-bit range")
                        );
                    }
                    Ok(rt.new_bigint_value(number as i128))
                }
                Value::String(text) => match parse_bigint_text(&text) {
                    Ok(value) => Ok(rt.new_bigint_value(value)),
                    Err(message) => Err(rt.syntax_error(message)),
                },
                Value::Undefined | Value::Null => {
                    Err(rt.type_error("Cannot convert undefined or null to a BigInt"))
                }
                Value::Object(_) => {
                    let primitive =
                        rt.js_to_primitive(doc, &value, crate::eval::ToPrimitiveHint::Default)?;
                    if let Some(bigint) = primitive.as_bigint() {
                        Ok(rt.new_bigint_value(bigint))
                    } else {
                        Err(rt.type_error("Cannot convert object to a BigInt"))
                    }
                }
            }
        }),
    );
    if let Some(ctor_obj) = ctor.as_object().cloned() {
        define_method(
            rt,
            &ctor_obj,
            "asIntN",
            2,
            Rc::new(|rt, doc, _this, args| {
                let bits = bits_argument(rt, doc, &arg(args, 0))?;
                let value = require_bigint_arg(rt, &arg(args, 1))?;
                Ok(rt.new_bigint_value(bigint_as_int_n(bits, value)))
            }),
        );
        define_method(
            rt,
            &ctor_obj,
            "asUintN",
            2,
            Rc::new(|rt, doc, _this, args| {
                let bits = bits_argument(rt, doc, &arg(args, 0))?;
                let value = require_bigint_arg(rt, &arg(args, 1))?;
                if bits >= 127 && value < 0 {
                    return Err(rt.range_error(
                        "BigInt.asUintN result exceeds the supported 128-bit signed range",
                    ));
                }
                Ok(rt.new_bigint_value(bigint_as_uint_n(bits, value)))
            }),
        );
    }
    define_method(
        rt,
        &proto,
        "toString",
        1,
        Rc::new(|rt, doc, this, args| {
            let value = this_bigint(rt, &this)?;
            let radix_value = arg(args, 0);
            let radix = if radix_value.is_undefined() {
                10u32
            } else {
                let number = rt.js_to_number(doc, &radix_value)?;
                if !(2.0..=36.0).contains(&number) || number.fract() != 0.0 {
                    return Err(
                        rt.range_error("toString() radix argument must be between 2 and 36")
                    );
                }
                number as u32
            };
            let text = format_bigint(value, radix).ok_or_else(|| {
                rt.range_error("toString() radix argument must be between 2 and 36")
            })?;
            Ok(Value::string(text))
        }),
    );
    define_method(
        rt,
        &proto,
        "valueOf",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let value = this_bigint(rt, &this)?;
            Ok(rt.new_bigint_value(value))
        }),
    );
    define_method(
        rt,
        &proto,
        "toJSON",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let value = this_bigint(rt, &this)?;
            Ok(Value::string(value.to_string()))
        }),
    );
}
