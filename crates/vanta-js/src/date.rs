//! Basic `Date` support: wall-clock `now`, ISO parsing, UTC getters, common
//! setters, `toISOString`, `toJSON`, and string formatting.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::error::JsError;
use crate::runtime::{ErrorKind, Runtime};
use crate::value::{NativeFn, ObjRef, Object, Property, Value};

const MS_PER_DAY: f64 = 86_400_000.0;

fn arg(args: &[Value], index: usize) -> Value {
    args.get(index).cloned().unwrap_or(Value::Undefined)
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

fn system_now_ms() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as f64)
        .unwrap_or(0.0)
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = year - if month <= 2 { 1 } else { 0 };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let shifted_month = month + if month > 2 { -3 } else { 9 };
    let doy = (153 * shifted_month + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    (
        year + if month <= 2 { 1 } else { 0 },
        month as u32,
        day as u32,
    )
}

fn make_utc_ms(
    year: i64,
    month0: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
    ms: i64,
) -> f64 {
    let mut normalized_year = year;
    let mut normalized_month = month0;
    while normalized_month < 0 {
        normalized_month += 12;
        normalized_year -= 1;
    }
    while normalized_month >= 12 {
        normalized_month -= 12;
        normalized_year += 1;
    }
    let days = days_from_civil(normalized_year, normalized_month + 1, day);
    (days as f64) * MS_PER_DAY
        + (hour as f64) * 3_600_000.0
        + (minute as f64) * 60_000.0
        + (second as f64) * 1000.0
        + ms as f64
}

fn parse_date_string(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return f64::NAN;
    }
    // ISO date / datetime: YYYY-MM-DD[THH:MM[:SS[.sss]]][Z|+HH:MM|-HH:MM]
    let (date_part, time_zone_part) = match trimmed.find(['T', 't', ' ']) {
        Some(index) => (&trimmed[..index], Some(&trimmed[index + 1..])),
        None => (trimmed, None),
    };
    let date_bits: Vec<&str> = date_part.split('-').collect();
    if date_bits.len() == 3
        && let (Ok(year), Ok(month), Ok(day)) = (
            date_bits[0].parse::<i64>(),
            date_bits[1].parse::<i64>(),
            date_bits[2].parse::<i64>(),
        )
        && (1..=12).contains(&month)
        && (1..=31).contains(&day)
    {
        let mut hour = 0i64;
        let mut minute = 0i64;
        let mut second = 0i64;
        let mut millis = 0i64;
        let mut offset_ms = 0i64;
        if let Some(mut time) = time_zone_part {
            if let Some(stripped) = time.strip_suffix('Z').or_else(|| time.strip_suffix('z')) {
                time = stripped;
            } else if let Some(index) = time.rfind(['+', '-']) {
                let zone = &time[index..];
                time = &time[..index];
                let sign = if zone.starts_with('-') { -1 } else { 1 };
                let parts: Vec<&str> = zone[1..].split(':').collect();
                if let (Some(h), Some(m)) = (parts.first(), parts.get(1))
                    && let (Ok(zh), Ok(zm)) = (h.parse::<i64>(), m.parse::<i64>())
                {
                    offset_ms = sign * (zh * 3_600_000 + zm * 60_000);
                } else if let Ok(zh) = zone[1..].parse::<i64>() {
                    offset_ms = sign * zh * 3_600_000;
                }
            }
            let (hms, frac) = match time.split_once('.') {
                Some((hms, frac)) => (hms, Some(frac)),
                None => (time, None),
            };
            let time_bits: Vec<&str> = hms.split(':').collect();
            if let Some(h) = time_bits.first()
                && let Ok(value) = h.parse::<i64>()
            {
                hour = value;
            }
            if let Some(m) = time_bits.get(1)
                && let Ok(value) = m.parse::<i64>()
            {
                minute = value;
            }
            if let Some(s) = time_bits.get(2)
                && let Ok(value) = s.parse::<i64>()
            {
                second = value;
            }
            if let Some(frac) = frac {
                let mut digits = frac.chars().take(3).collect::<String>();
                while digits.len() < 3 {
                    digits.push('0');
                }
                millis = digits.parse::<i64>().unwrap_or(0);
            }
        }
        return make_utc_ms(year, month - 1, day, hour, minute, second, millis) - offset_ms as f64;
    }
    // RFC 2822-ish: "Thu, 01 Jan 1970 00:00:00 GMT"
    let cleaned = trimmed.replace(',', " ");
    let tokens: Vec<&str> = cleaned.split_whitespace().collect();
    if tokens.len() >= 5 {
        let month = match tokens[2].to_ascii_lowercase().as_str() {
            "jan" => Some(0),
            "feb" => Some(1),
            "mar" => Some(2),
            "apr" => Some(3),
            "may" => Some(4),
            "jun" => Some(5),
            "jul" => Some(6),
            "aug" => Some(7),
            "sep" => Some(8),
            "oct" => Some(9),
            "nov" => Some(10),
            "dec" => Some(11),
            _ => None,
        };
        if let (Ok(day), Some(month), Ok(year)) =
            (tokens[1].parse::<i64>(), month, tokens[3].parse::<i64>())
        {
            let time_bits: Vec<&str> = tokens[4].split(':').collect();
            let hour = time_bits
                .first()
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            let minute = time_bits
                .get(1)
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            let second = time_bits
                .get(2)
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            return make_utc_ms(year, month, day, hour, minute, second, 0);
        }
    }
    f64::NAN
}

fn format_iso(ms: f64) -> String {
    if !ms.is_finite() {
        return "Invalid Date".to_string();
    }
    let days = (ms / MS_PER_DAY).floor() as i64;
    let (year, month, day) = civil_from_days(days);
    let time_of_day = ms - (days as f64) * MS_PER_DAY;
    let total_ms = time_of_day.round() as i64;
    let millis = total_ms.rem_euclid(1000);
    let total_seconds = total_ms.div_euclid(1000);
    let second = total_seconds.rem_euclid(60);
    let total_minutes = total_seconds.div_euclid(60);
    let minute = total_minutes.rem_euclid(60);
    let hour = total_minutes.div_euclid(60).rem_euclid(24);
    let year_part = if (0..=9999).contains(&year) {
        format!("{year:04}")
    } else {
        format!("{year:+06}")
    };
    format!("{year_part}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn format_date(ms: f64) -> String {
    if !ms.is_finite() {
        return "Invalid Date".to_string();
    }
    let days = (ms / MS_PER_DAY).floor() as i64;
    let (year, month, day) = civil_from_days(days);
    let time_of_day = ms - (days as f64) * MS_PER_DAY;
    let total_ms = time_of_day.round() as i64;
    let total_seconds = total_ms.div_euclid(1000);
    let second = total_seconds.rem_euclid(60);
    let total_minutes = total_seconds.div_euclid(60);
    let minute = total_minutes.rem_euclid(60);
    let hour = total_minutes.div_euclid(60).rem_euclid(24);
    let weekday =
        ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][(days + 4).rem_euclid(7) as usize];
    let month_name = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ][(month - 1) as usize];
    format!("{weekday} {month_name} {day:02} {year:04} {hour:02}:{minute:02}:{second:02} GMT+0000")
}

fn get_time(rt: &mut Runtime, this: &Value) -> Result<f64, JsError> {
    let Some(object) = this.as_object() else {
        return Err(rt.type_error("Date method called on a non-Date receiver"));
    };
    let value = match rt.hidden_property_value(object, "__vanta_time") {
        Some(Value::Number(ms)) => ms,
        _ => return Err(rt.type_error("Date method called on a non-Date receiver")),
    };
    Ok(value)
}

fn set_time(rt: &Runtime, this: &Value, ms: f64) {
    if let Some(object) = this.as_object() {
        rt.set_hidden_property(object, "__vanta_time", Value::Number(ms));
    }
}

fn parts(ms: f64) -> (i64, i64, i64, i64, i64, i64, i64, i64) {
    // year, month0, day, hour, minute, second, millis, weekday
    let days = (ms / MS_PER_DAY).floor() as i64;
    let (year, month, day) = civil_from_days(days);
    let time_of_day = ms - (days as f64) * MS_PER_DAY;
    let total_ms = time_of_day.round() as i64;
    let millis = total_ms.rem_euclid(1000);
    let total_seconds = total_ms.div_euclid(1000);
    let second = total_seconds.rem_euclid(60);
    let total_minutes = total_seconds.div_euclid(60);
    let minute = total_minutes.rem_euclid(60);
    let hour = total_minutes.div_euclid(60).rem_euclid(24);
    let weekday = (days + 4).rem_euclid(7);
    (
        year,
        month as i64 - 1,
        day as i64,
        hour,
        minute,
        second,
        millis,
        weekday,
    )
}

fn current_or_epoch(ms: f64) -> f64 {
    if ms.is_finite() { ms } else { 0.0 }
}

pub(crate) fn init(rt: &mut Runtime) {
    let proto = Rc::new(RefCell::new(Object::new(Some(
        rt.intrinsics.object_proto.clone(),
    ))));
    let ctor_proto = proto.clone();
    let ctor = rt.make_native_function(
        "Date",
        7,
        Rc::new(move |rt, doc, this, args| {
            if !this.is_object() {
                return Ok(Value::string(format_date(system_now_ms())));
            }
            let ms = match args.len() {
                0 => system_now_ms(),
                1 => match &args[0] {
                    Value::Number(value) => *value,
                    Value::String(text) => parse_date_string(text),
                    Value::Undefined => f64::NAN,
                    other => rt.js_to_number(doc, other)?,
                },
                _ => {
                    let year = rt.js_to_number(doc, &arg(args, 0))?;
                    let month = rt.js_to_number(doc, &arg(args, 1))?;
                    let day = if args.len() > 2 {
                        rt.js_to_number(doc, &arg(args, 2))?
                    } else {
                        1.0
                    };
                    let hour = if args.len() > 3 {
                        rt.js_to_number(doc, &arg(args, 3))?
                    } else {
                        0.0
                    };
                    let minute = if args.len() > 4 {
                        rt.js_to_number(doc, &arg(args, 4))?
                    } else {
                        0.0
                    };
                    let second = if args.len() > 5 {
                        rt.js_to_number(doc, &arg(args, 5))?
                    } else {
                        0.0
                    };
                    let millis = if args.len() > 6 {
                        rt.js_to_number(doc, &arg(args, 6))?
                    } else {
                        0.0
                    };
                    make_utc_ms(
                        year.trunc() as i64,
                        month.trunc() as i64,
                        day.trunc() as i64,
                        hour.trunc() as i64,
                        minute.trunc() as i64,
                        second.trunc() as i64,
                        millis.trunc() as i64,
                    )
                }
            };
            let _ = ctor_proto;
            set_time(rt, &this, ms);
            Ok(Value::Undefined)
        }),
    );
    if let Value::Object(ctor_obj) = &ctor {
        ctor_obj.borrow_mut().define_property(
            "prototype",
            Property::data_with(Value::Object(proto.clone()), false, false, false),
        );
    }
    proto.borrow_mut().define_property(
        "constructor",
        Property::data_with(ctor.clone(), true, false, true),
    );
    define_global(rt, "Date", ctor.clone());

    if let Value::Object(ctor_obj) = &ctor {
        define_method(
            rt,
            ctor_obj,
            "now",
            0,
            Rc::new(|_rt, _doc, _this, _args| Ok(Value::Number(system_now_ms()))),
        );
        define_method(
            rt,
            ctor_obj,
            "parse",
            1,
            Rc::new(|rt, doc, _this, args| {
                let text = rt.js_to_string(doc, &arg(args, 0))?;
                Ok(Value::Number(parse_date_string(&text)))
            }),
        );
        define_method(
            rt,
            ctor_obj,
            "UTC",
            7,
            Rc::new(|rt, doc, _this, args| {
                let year = rt.js_to_number(doc, &arg(args, 0))?;
                let month = if args.len() > 1 {
                    rt.js_to_number(doc, &arg(args, 1))?
                } else {
                    0.0
                };
                let day = if args.len() > 2 {
                    rt.js_to_number(doc, &arg(args, 2))?
                } else {
                    1.0
                };
                let hour = if args.len() > 3 {
                    rt.js_to_number(doc, &arg(args, 3))?
                } else {
                    0.0
                };
                let minute = if args.len() > 4 {
                    rt.js_to_number(doc, &arg(args, 4))?
                } else {
                    0.0
                };
                let second = if args.len() > 5 {
                    rt.js_to_number(doc, &arg(args, 5))?
                } else {
                    0.0
                };
                let millis = if args.len() > 6 {
                    rt.js_to_number(doc, &arg(args, 6))?
                } else {
                    0.0
                };
                Ok(Value::Number(make_utc_ms(
                    year.trunc() as i64,
                    month.trunc() as i64,
                    day.trunc() as i64,
                    hour.trunc() as i64,
                    minute.trunc() as i64,
                    second.trunc() as i64,
                    millis.trunc() as i64,
                )))
            }),
        );
    }

    define_method(
        rt,
        &proto,
        "getTime",
        0,
        Rc::new(|rt, _doc, this, _args| Ok(Value::Number(get_time(rt, &this)?))),
    );
    define_method(
        rt,
        &proto,
        "valueOf",
        0,
        Rc::new(|rt, _doc, this, _args| Ok(Value::Number(get_time(rt, &this)?))),
    );
    let getter = |_name: &'static str, select: fn(f64) -> f64| {
        Rc::new(
            move |rt: &mut Runtime,
                  _doc: &mut vanta_dom::Document,
                  this: Value,
                  _args: &[Value]| {
                let ms = get_time(rt, &this)?;
                Ok(Value::Number(if ms.is_finite() {
                    select(ms)
                } else {
                    f64::NAN
                }))
            },
        )
    };
    define_method(
        rt,
        &proto,
        "getFullYear",
        0,
        getter("getFullYear", |ms| parts(ms).0 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCFullYear",
        0,
        getter("getUTCFullYear", |ms| parts(ms).0 as f64),
    );
    define_method(
        rt,
        &proto,
        "getMonth",
        0,
        getter("getMonth", |ms| parts(ms).1 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCMonth",
        0,
        getter("getUTCMonth", |ms| parts(ms).1 as f64),
    );
    define_method(
        rt,
        &proto,
        "getDate",
        0,
        getter("getDate", |ms| parts(ms).2 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCDate",
        0,
        getter("getUTCDate", |ms| parts(ms).2 as f64),
    );
    define_method(
        rt,
        &proto,
        "getDay",
        0,
        getter("getDay", |ms| parts(ms).7 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCDay",
        0,
        getter("getUTCDay", |ms| parts(ms).7 as f64),
    );
    define_method(
        rt,
        &proto,
        "getHours",
        0,
        getter("getHours", |ms| parts(ms).3 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCHours",
        0,
        getter("getUTCHours", |ms| parts(ms).3 as f64),
    );
    define_method(
        rt,
        &proto,
        "getMinutes",
        0,
        getter("getMinutes", |ms| parts(ms).4 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCMinutes",
        0,
        getter("getUTCMinutes", |ms| parts(ms).4 as f64),
    );
    define_method(
        rt,
        &proto,
        "getSeconds",
        0,
        getter("getSeconds", |ms| parts(ms).5 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCSeconds",
        0,
        getter("getUTCSeconds", |ms| parts(ms).5 as f64),
    );
    define_method(
        rt,
        &proto,
        "getMilliseconds",
        0,
        getter("getMilliseconds", |ms| parts(ms).6 as f64),
    );
    define_method(
        rt,
        &proto,
        "getUTCMilliseconds",
        0,
        getter("getUTCMilliseconds", |ms| parts(ms).6 as f64),
    );
    define_method(
        rt,
        &proto,
        "getTimezoneOffset",
        0,
        Rc::new(|_rt, _doc, _this, _args| Ok(Value::Number(0.0))),
    );
    define_method(
        rt,
        &proto,
        "toISOString",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let ms = get_time(rt, &this)?;
            if !ms.is_finite() {
                return Err(rt.make_error(ErrorKind::RangeError, "Invalid time value"));
            }
            Ok(Value::string(format_iso(ms)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toJSON",
        1,
        Rc::new(|rt, _doc, this, _args| {
            let ms = get_time(rt, &this)?;
            if !ms.is_finite() {
                return Ok(Value::Null);
            }
            Ok(Value::string(format_iso(ms)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toString",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let ms = get_time(rt, &this)?;
            Ok(Value::string(format_date(ms)))
        }),
    );
    define_method(
        rt,
        &proto,
        "toUTCString",
        0,
        Rc::new(|rt, _doc, this, _args| {
            let ms = get_time(rt, &this)?;
            Ok(Value::string(format_date(ms)))
        }),
    );
    define_method(
        rt,
        &proto,
        "setTime",
        1,
        Rc::new(|rt, doc, this, args| {
            let ms = rt.js_to_number(doc, &arg(args, 0))?;
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setFullYear",
        3,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (_, month, day, hour, minute, second, millis, _) = parts(current_or_epoch(current));
            let year = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let month = if args.len() > 1 {
                rt.js_to_number(doc, &arg(args, 1))?.trunc() as i64
            } else {
                month
            };
            let day = if args.len() > 2 {
                rt.js_to_number(doc, &arg(args, 2))?.trunc() as i64
            } else {
                day
            };
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setMonth",
        2,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (year, _, day, hour, minute, second, millis, _) = parts(current_or_epoch(current));
            let month = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let day = if args.len() > 1 {
                rt.js_to_number(doc, &arg(args, 1))?.trunc() as i64
            } else {
                day
            };
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setDate",
        1,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (year, month, _, hour, minute, second, millis, _) =
                parts(current_or_epoch(current));
            let day = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setHours",
        4,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (year, month, day, _, minute, second, millis, _) = parts(current_or_epoch(current));
            let hour = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let minute = if args.len() > 1 {
                rt.js_to_number(doc, &arg(args, 1))?.trunc() as i64
            } else {
                minute
            };
            let second = if args.len() > 2 {
                rt.js_to_number(doc, &arg(args, 2))?.trunc() as i64
            } else {
                second
            };
            let millis = if args.len() > 3 {
                rt.js_to_number(doc, &arg(args, 3))?.trunc() as i64
            } else {
                millis
            };
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setMinutes",
        3,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (year, month, day, hour, _, second, millis, _) = parts(current_or_epoch(current));
            let minute = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let second = if args.len() > 1 {
                rt.js_to_number(doc, &arg(args, 1))?.trunc() as i64
            } else {
                second
            };
            let millis = if args.len() > 2 {
                rt.js_to_number(doc, &arg(args, 2))?.trunc() as i64
            } else {
                millis
            };
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setSeconds",
        2,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (year, month, day, hour, minute, _, millis, _) = parts(current_or_epoch(current));
            let second = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let millis = if args.len() > 1 {
                rt.js_to_number(doc, &arg(args, 1))?.trunc() as i64
            } else {
                millis
            };
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
    define_method(
        rt,
        &proto,
        "setMilliseconds",
        1,
        Rc::new(|rt, doc, this, args| {
            let current = get_time(rt, &this)?;
            let (year, month, day, hour, minute, second, _, _) = parts(current_or_epoch(current));
            let millis = rt.js_to_number(doc, &arg(args, 0))?.trunc() as i64;
            let ms = make_utc_ms(year, month, day, hour, minute, second, millis);
            set_time(rt, &this, ms);
            Ok(Value::Number(ms))
        }),
    );
}
