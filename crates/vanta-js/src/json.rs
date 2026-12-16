//! JSON.parse and JSON.stringify for the Phase 6 subset.

use std::rc::Rc;

use vanta_dom::Document;

use crate::error::JsError;
use crate::runtime::Runtime;
use crate::value::{ObjRef, ObjectKind, Value};

const MAX_JSON_DEPTH: usize = 256;

/// Parses JSON text into a JavaScript value.
pub(crate) fn parse_json(rt: &mut Runtime, text: &str) -> Result<Value, JsError> {
    let mut parser = JsonParser {
        rt,
        chars: text.chars().collect(),
        pos: 0,
        depth: 0,
    };
    parser.skip_ws();
    let value = parser.parse_value()?;
    parser.skip_ws();
    if parser.pos != parser.chars.len() {
        return Err(parser.rt.syntax_error(format!(
            "JSON.parse: unexpected character at position {}",
            parser.pos
        )));
    }
    Ok(value)
}

struct JsonParser<'a> {
    rt: &'a mut Runtime,
    chars: Vec<char>,
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\t' | '\n' | '\r')) {
            self.pos += 1;
        }
    }

    fn error(&mut self, message: &str) -> JsError {
        self.rt
            .syntax_error(format!("JSON.parse: {message} at position {}", self.pos))
    }

    fn parse_value(&mut self) -> Result<Value, JsError> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => Ok(Value::string(self.parse_string()?)),
            Some('t') => {
                self.expect_word("true")?;
                Ok(Value::Bool(true))
            }
            Some('f') => {
                self.expect_word("false")?;
                Ok(Value::Bool(false))
            }
            Some('n') => {
                self.expect_word("null")?;
                Ok(Value::Null)
            }
            Some(ch) if ch == '-' || ch.is_ascii_digit() => self.parse_number(),
            Some(_) => Err(self.error("unexpected token")),
            None => Err(self.error("unexpected end of input")),
        }
    }

    fn expect_word(&mut self, word: &str) -> Result<(), JsError> {
        for expected in word.chars() {
            if self.bump() != Some(expected) {
                return Err(self.error("invalid literal"));
            }
        }
        Ok(())
    }

    fn parse_object(&mut self) -> Result<Value, JsError> {
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(self.error("maximum nesting depth exceeded"));
        }
        self.bump();
        let object = self.rt.new_object();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.bump();
            self.depth -= 1;
            return Ok(Value::Object(object));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(self.error("expected string key"));
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.bump() != Some(':') {
                return Err(self.error("expected ':'"));
            }
            let value = self.parse_value()?;
            object.borrow_mut().set_data(key, value);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => break,
                _ => return Err(self.error("expected ',' or '}'")),
            }
        }
        self.depth -= 1;
        Ok(Value::Object(object))
    }

    fn parse_array(&mut self) -> Result<Value, JsError> {
        self.depth += 1;
        if self.depth > MAX_JSON_DEPTH {
            return Err(self.error("maximum nesting depth exceeded"));
        }
        self.bump();
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.bump();
            self.depth -= 1;
            return Ok(self.rt.new_array_value(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => break,
                _ => return Err(self.error("expected ',' or ']'")),
            }
        }
        self.depth -= 1;
        Ok(self.rt.new_array_value(items))
    }

    fn parse_string(&mut self) -> Result<String, JsError> {
        if self.bump() != Some('"') {
            return Err(self.error("expected '\"'"));
        }
        let mut out = String::new();
        loop {
            let Some(ch) = self.bump() else {
                return Err(self.error("unterminated string"));
            };
            match ch {
                '"' => return Ok(out),
                '\\' => {
                    let Some(esc) = self.bump() else {
                        return Err(self.error("unterminated escape"));
                    };
                    match esc {
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        '/' => out.push('/'),
                        'b' => out.push('\u{0008}'),
                        'f' => out.push('\u{000C}'),
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        'u' => {
                            let first = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&first) {
                                if self.peek() == Some('\\') {
                                    let save = self.pos;
                                    self.pos += 1;
                                    if self.peek() == Some('u') {
                                        self.pos += 1;
                                        let second = self.parse_hex4()?;
                                        if (0xDC00..=0xDFFF).contains(&second) {
                                            let combined = 0x10000
                                                + ((first - 0xD800) << 10)
                                                + (second - 0xDC00);
                                            if let Some(chr) = char::from_u32(combined) {
                                                out.push(chr);
                                                continue;
                                            }
                                        }
                                    }
                                    self.pos = save;
                                }
                                return Err(self.error("lone surrogate escape is not supported"));
                            }
                            let Some(chr) = char::from_u32(first) else {
                                return Err(self.error("invalid unicode escape"));
                            };
                            out.push(chr);
                        }
                        _ => return Err(self.error("invalid escape")),
                    }
                }
                c if (c as u32) < 0x20 => {
                    return Err(self.error("control character in string"));
                }
                other => out.push(other),
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u32, JsError> {
        let mut value = 0u32;
        for _ in 0..4 {
            let Some(ch) = self.bump() else {
                return Err(self.error("incomplete unicode escape"));
            };
            let Some(digit) = ch.to_digit(16) else {
                return Err(self.error("invalid unicode escape"));
            };
            value = value * 16 + digit;
        }
        Ok(value)
    }

    fn parse_number(&mut self) -> Result<Value, JsError> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.pos += 1;
        }
        match self.peek() {
            Some('0') => {
                self.pos += 1;
                if self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    return Err(self.error("leading zeros are not allowed"));
                }
            }
            Some('1'..='9') => {
                while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return Err(self.error("invalid number")),
        }
        if self.peek() == Some('.') {
            self.pos += 1;
            if !self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                return Err(self.error("missing digits after decimal point"));
            }
            while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some('+' | '-')) {
                self.pos += 1;
            }
            if !self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                return Err(self.error("missing exponent digits"));
            }
            while self.peek().is_some_and(|ch| ch.is_ascii_digit()) {
                self.pos += 1;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        let value: f64 = text.parse().map_err(|_| self.error("invalid number"))?;
        Ok(Value::Number(value))
    }
}

/// Serializes a value as JSON. Returns `None` when the top-level value is not
/// serializable (`undefined` or a function).
pub(crate) fn stringify_json(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
    space: Option<String>,
) -> Result<Option<String>, JsError> {
    let mut stack = Vec::new();
    serialize_value(rt, doc, value, space.as_deref(), 0, &mut stack, "")
}

fn serialize_value(
    rt: &mut Runtime,
    doc: &mut Document,
    value: &Value,
    space: Option<&str>,
    depth: usize,
    stack: &mut Vec<ObjRef>,
    key: &str,
) -> Result<Option<String>, JsError> {
    if value.is_object() {
        let to_json = rt.get_property(doc, value, "toJSON")?;
        if to_json.is_callable() {
            let result = rt.call_value(doc, &to_json, value.clone(), &[Value::string(key)])?;
            return serialize_value(rt, doc, &result, space, depth, stack, key);
        }
    }
    match value {
        Value::Null => Ok(Some("null".to_string())),
        Value::Bool(value) => Ok(Some(value.to_string())),
        Value::Number(number) => {
            if number.is_finite() {
                Ok(Some(crate::value::number_to_string(*number)))
            } else {
                Ok(Some("null".to_string()))
            }
        }
        Value::String(text) => Ok(Some(escape_json_string(text))),
        Value::Undefined => Ok(None),
        Value::Object(object) => {
            if object.borrow().is_callable() {
                return Ok(None);
            }
            if stack.iter().any(|item| Rc::ptr_eq(item, object)) {
                return Err(rt.type_error("Converting circular structure to JSON"));
            }
            if depth > MAX_JSON_DEPTH {
                return Err(rt.type_error("JSON.stringify nesting depth exceeded"));
            }
            stack.push(object.clone());
            let result = serialize_object(rt, doc, object, space, depth, stack);
            stack.pop();
            result
        }
    }
}

fn serialize_object(
    rt: &mut Runtime,
    doc: &mut Document,
    object: &ObjRef,
    space: Option<&str>,
    depth: usize,
    stack: &mut Vec<ObjRef>,
) -> Result<Option<String>, JsError> {
    let is_array = matches!(object.borrow().kind, ObjectKind::Array { .. });
    let indent_unit = space.unwrap_or("");
    if is_array {
        let length = match object.borrow().kind {
            ObjectKind::Array { length } => length as usize,
            _ => 0,
        };
        let mut parts = Vec::new();
        for index in 0..length {
            let item = rt.get_property(doc, &Value::Object(object.clone()), &index.to_string())?;
            let serialized =
                serialize_value(rt, doc, &item, space, depth + 1, stack, &index.to_string())?;
            parts.push(serialized.unwrap_or_else(|| "null".to_string()));
        }
        if parts.is_empty() {
            return Ok(Some("[]".to_string()));
        }
        if indent_unit.is_empty() {
            return Ok(Some(format!("[{}]", parts.join(","))));
        }
        let inner_indent = indent_unit.repeat(depth + 1);
        let outer_indent = indent_unit.repeat(depth);
        let joined = parts
            .into_iter()
            .map(|part| format!("{inner_indent}{part}"))
            .collect::<Vec<_>>()
            .join(",\n");
        Ok(Some(format!("[\n{joined}\n{outer_indent}]")))
    } else {
        let keys: Vec<String> = object
            .borrow()
            .properties
            .iter()
            .filter(|(_, property)| property.enumerable)
            .map(|(name, _)| name.clone())
            .collect();
        let mut parts = Vec::new();
        for key in keys {
            let item = rt.get_property(doc, &Value::Object(object.clone()), &key)?;
            let serialized = serialize_value(rt, doc, &item, space, depth + 1, stack, &key)?;
            let Some(serialized) = serialized else {
                continue;
            };
            if indent_unit.is_empty() {
                parts.push(format!("{}:{serialized}", escape_json_string(&key)));
            } else {
                let inner_indent = indent_unit.repeat(depth + 1);
                parts.push(format!(
                    "{inner_indent}{}: {serialized}",
                    escape_json_string(&key)
                ));
            }
        }
        if parts.is_empty() {
            return Ok(Some("{}".to_string()));
        }
        if indent_unit.is_empty() {
            return Ok(Some(format!("{{{}}}", parts.join(","))));
        }
        let outer_indent = indent_unit.repeat(depth);
        Ok(Some(format!("{{\n{}\n{outer_indent}}}", parts.join(",\n"))))
    }
}

fn escape_json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
