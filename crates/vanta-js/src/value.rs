//! JavaScript values, objects, properties, and functions.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

use vanta_dom::{Document, NodeId};

use crate::ast::{Expr, Param, Stmt};
use crate::dom::EventData;
use crate::env::EnvRef;
use crate::error::JsError;
use crate::runtime::Runtime;
use crate::source::{SourceFile, Span};

/// Shared reference to a JavaScript object.
pub type ObjRef = Rc<RefCell<Object>>;

/// A JavaScript value for the Phase 6 subset.
///
/// Numbers are IEEE-754 doubles. Strings are immutable UTF-8 strings behind an
/// `Rc`. Object identity is reference identity of the `Rc`.
#[derive(Clone)]
pub enum Value {
    /// `undefined`
    Undefined,
    /// `null`
    Null,
    /// Boolean.
    Bool(bool),
    /// IEEE-754 double.
    Number(f64),
    /// String value.
    String(Rc<str>),
    /// Object, array, function, host wrapper, or promise.
    Object(ObjRef),
}

impl Value {
    /// Creates a string value.
    #[must_use]
    pub fn string(value: impl Into<String>) -> Self {
        Self::String(Rc::from(value.into()))
    }

    /// Returns true for `undefined`.
    #[must_use]
    pub const fn is_undefined(&self) -> bool {
        matches!(self, Self::Undefined)
    }

    /// Returns true for `null`.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Returns true for `null` or `undefined`.
    #[must_use]
    pub const fn is_nullish(&self) -> bool {
        matches!(self, Self::Null | Self::Undefined)
    }

    /// Returns true for objects (including arrays, functions, and wrappers).
    #[must_use]
    pub const fn is_object(&self) -> bool {
        matches!(self, Self::Object(_))
    }

    /// Returns the object reference, if this is an object.
    #[must_use]
    pub fn as_object(&self) -> Option<&ObjRef> {
        match self {
            Self::Object(obj) => Some(obj),
            _ => None,
        }
    }

    /// Returns true when this value can be called as a function.
    #[must_use]
    pub fn is_callable(&self) -> bool {
        match self {
            Self::Object(obj) => {
                let borrow = obj.borrow();
                matches!(
                    borrow.kind,
                    ObjectKind::Native(_) | ObjectKind::Function(_) | ObjectKind::Bound(_)
                )
            }
            _ => false,
        }
    }

    /// ECMAScript ToBoolean for supported values.
    #[must_use]
    pub fn truthy(&self) -> bool {
        match self {
            Self::Undefined | Self::Null => false,
            Self::Bool(value) => *value,
            Self::Number(value) => *value != 0.0 && !value.is_nan(),
            Self::String(value) => !value.is_empty(),
            Self::Object(_) => true,
        }
    }

    /// Returns the `typeof` string.
    #[must_use]
    pub fn type_of(&self) -> &'static str {
        match self {
            Self::Undefined => "undefined",
            Self::Null => "object",
            Self::Bool(_) => "boolean",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Object(obj) => {
                if obj.borrow().is_callable() {
                    "function"
                } else {
                    "object"
                }
            }
        }
    }

    /// Formats a primitive value as a string. Objects are formatted by the
    /// runtime (this returns `[object Object]`).
    #[must_use]
    pub fn primitive_to_string(&self) -> String {
        match self {
            Self::Undefined => "undefined".to_string(),
            Self::Null => "null".to_string(),
            Self::Bool(value) => if *value { "true" } else { "false" }.to_string(),
            Self::Number(value) => number_to_string(*value),
            Self::String(value) => value.to_string(),
            Self::Object(_) => "[object Object]".to_string(),
        }
    }

    /// Strict identity for object values; used by listener removal and tests.
    #[must_use]
    pub fn same_object(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Object(a), Self::Object(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Undefined => write!(f, "undefined"),
            Self::Null => write!(f, "null"),
            Self::Bool(value) => write!(f, "{value}"),
            Self::Number(value) => write!(f, "{}", number_to_string(*value)),
            Self::String(value) => write!(f, "{value:?}"),
            Self::Object(_) => write!(f, "[object]"),
        }
    }
}

/// Converts a number to an ECMAScript-style decimal string for common magnitudes.
///
/// Uses Rust's shortest round-trip formatter and ECMAScript's exponent
/// thresholds (`>= 1e21` or `< 1e-6`). Negative zero prints as `"0"`.
#[must_use]
pub fn number_to_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".to_string();
    }
    if value == 0.0 {
        return "0".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.to_string();
    }
    let abs = value.abs();
    if abs >= 1e21 || abs < 1e-6 {
        let raw = format!("{value:e}");
        if let Some((mantissa, exponent)) = raw.split_once('e') {
            let exp: i32 = exponent.parse().unwrap_or(0);
            let sign = if exp >= 0 { "+" } else { "-" };
            return format!("{mantissa}e{sign}{}", exp.abs());
        }
        return raw;
    }
    format!("{value}")
}

/// A property descriptor in the Phase 6 object model.
#[derive(Clone)]
pub struct Property {
    /// Value or accessor pair.
    pub kind: PropertyKind,
    /// Enumerable flag (used by `Object.keys`, `JSON.stringify`, `for...of` helpers).
    pub enumerable: bool,
    /// Configurable flag (delete and re-declaration).
    pub configurable: bool,
}

/// Property value kind.
#[derive(Clone)]
pub enum PropertyKind {
    /// Data property.
    Data {
        /// Current value.
        value: Value,
        /// Whether assignment replaces the value.
        writable: bool,
    },
    /// Accessor property.
    Accessor {
        /// Getter function.
        get: Option<Value>,
        /// Setter function.
        set: Option<Value>,
    },
}

impl Property {
    /// Creates a writable, enumerable, configurable data property.
    #[must_use]
    pub fn data(value: Value) -> Self {
        Self {
            kind: PropertyKind::Data {
                value,
                writable: true,
            },
            enumerable: true,
            configurable: true,
        }
    }

    /// Creates a data property with explicit attributes.
    #[must_use]
    pub fn data_with(value: Value, writable: bool, enumerable: bool, configurable: bool) -> Self {
        Self {
            kind: PropertyKind::Data { value, writable },
            enumerable,
            configurable,
        }
    }

    /// Creates an accessor property.
    #[must_use]
    pub fn accessor(get: Option<Value>, set: Option<Value>, enumerable: bool) -> Self {
        Self {
            kind: PropertyKind::Accessor { get, set },
            enumerable,
            configurable: true,
        }
    }
}

/// A native function callback.
pub type NativeFn =
    Rc<dyn Fn(&mut Runtime, &mut Document, Value, &[Value]) -> Result<Value, JsError>>;

/// A native function description.
#[derive(Clone)]
pub struct NativeFunction {
    /// Function name.
    pub name: String,
    /// Declared arity (exposed as `.length`).
    pub length: usize,
    /// Callback.
    pub func: NativeFn,
}

/// Function body representation for interpreted functions.
#[derive(Clone)]
pub enum FunctionBody {
    /// Block statements.
    Block(Vec<Stmt>),
    /// Concise arrow expression.
    Expr(Box<Expr>),
}

/// Interpreted user function data.
#[derive(Clone)]
pub struct FunctionData {
    /// Function name.
    pub name: Option<String>,
    /// Parameter list.
    pub params: Vec<Param>,
    /// Body.
    pub body: FunctionBody,
    /// Captured lexical environment.
    pub env: EnvRef,
    /// Strict mode flag.
    pub strict: bool,
    /// Source file for diagnostics and stack traces.
    pub source: Rc<SourceFile>,
    /// Definition span.
    pub span: Span,
    /// True for arrow functions.
    pub is_arrow: bool,
    /// True for `async function`/`async () =>` functions.
    pub is_async: bool,
    /// True for `function*` generator functions.
    pub is_generator: bool,
    /// Lexical `this` captured by arrow functions.
    pub lexical_this: Option<Value>,
    /// Home object for `super` property lookup (class methods).
    pub home_object: Option<ObjRef>,
    /// Superclass constructor for `super(...)` calls.
    pub super_constructor: Option<ObjRef>,
}

/// Bound function data (`Function.prototype.bind`).
#[derive(Clone)]
pub struct BoundData {
    /// Target function.
    pub target: Value,
    /// Bound `this`.
    pub this: Value,
    /// Prefix arguments.
    pub args: Vec<Value>,
}

/// Promise settlement state.
#[derive(Clone)]
pub enum PromiseStatus {
    /// Not settled.
    Pending,
    /// Fulfilled with a value.
    Fulfilled(Value),
    /// Rejected with a reason.
    Rejected(Value),
}

/// A pending or settled promise.
#[derive(Clone)]
pub struct PromiseData {
    /// Current status.
    pub status: PromiseStatus,
    /// Reactions attached while pending (or already ready).
    pub reactions: Vec<PromiseReaction>,
    /// True when a rejection reaction has been attached (for reporting).
    pub handled: bool,
}

/// One `.then` reaction.
#[derive(Clone)]
pub struct PromiseReaction {
    /// Fulfillment handler.
    pub on_fulfilled: Option<Value>,
    /// Rejection handler.
    pub on_rejected: Option<Value>,
    /// Promise returned by `.then`.
    pub result: ObjRef,
}

/// Object kind-specific payloads.
pub enum ObjectKind {
    /// Ordinary object.
    Ordinary,
    /// Array with a magic `length` property (u32 per ECMAScript length range).
    Array {
        /// Array length.
        length: u32,
    },
    /// Native built-in function.
    Native(NativeFunction),
    /// Interpreted function.
    Function(FunctionData),
    /// Bound function.
    Bound(BoundData),
    /// Promise object.
    Promise(Rc<RefCell<PromiseData>>),
    /// Host wrapper object (DOM node, document, style, class list, event).
    Host(HostObject),
}

/// Host wrapper payloads. Scripts cannot construct these directly; access is
/// through validated methods on the wrapper.
#[derive(Clone)]
pub enum HostObject {
    /// Document wrapper for one document id.
    Document {
        /// DOM document id.
        document_id: u32,
    },
    /// Element/node wrapper.
    Node(NodeId),
    /// Inline style wrapper for an element.
    Style(NodeId),
    /// `classList` wrapper for an element.
    ClassList(NodeId),
    /// Event object.
    Event(Rc<RefCell<EventData>>),
}

/// A JavaScript object with insertion-ordered properties and a prototype.
pub struct Object {
    /// Class label for diagnostics (`Object`, `Array`, `Function`, ...).
    pub class: String,
    /// Prototype object, if any.
    pub prototype: Option<ObjRef>,
    /// Own properties in insertion order.
    pub properties: Vec<(String, Property)>,
    /// True after `Object.freeze`; own properties are non-writable and new
    /// own properties are rejected.
    pub frozen: bool,
    /// Kind-specific data.
    pub kind: ObjectKind,
}

impl Object {
    /// Creates an ordinary object.
    #[must_use]
    pub fn new(prototype: Option<ObjRef>) -> Self {
        Self {
            class: "Object".to_string(),
            prototype,
            properties: Vec::new(),
            frozen: false,
            kind: ObjectKind::Ordinary,
        }
    }

    /// Creates an array object with the given prototype and length.
    #[must_use]
    pub fn array(prototype: Option<ObjRef>, length: u32) -> Self {
        Self {
            class: "Array".to_string(),
            prototype,
            properties: Vec::new(),
            frozen: false,
            kind: ObjectKind::Array { length },
        }
    }

    /// Returns true when this is a callable object.
    #[must_use]
    pub fn is_callable(&self) -> bool {
        matches!(
            self.kind,
            ObjectKind::Native(_) | ObjectKind::Function(_) | ObjectKind::Bound(_)
        )
    }

    /// Returns the own property entry by name.
    #[must_use]
    pub fn own_property(&self, key: &str) -> Option<&Property> {
        self.properties
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, property)| property)
    }

    /// Returns the own property entry mutably by name.
    #[must_use]
    pub fn own_property_mut(&mut self, key: &str) -> Option<&mut Property> {
        self.properties
            .iter_mut()
            .find(|(name, _)| name == key)
            .map(|(_, property)| property)
    }

    /// Inserts or replaces an own property, preserving insertion order for
    /// existing names.
    pub fn define_property(&mut self, key: impl Into<String>, property: Property) {
        let key = key.into();
        if let Some((_, existing)) = self.properties.iter_mut().find(|(name, _)| *name == key) {
            *existing = property;
        } else {
            self.properties.push((key, property));
        }
    }

    /// Defines a data property value with default attributes.
    pub fn set_data(&mut self, key: impl Into<String>, value: Value) {
        self.define_property(key, Property::data(value));
    }

    /// Removes an own property; returns true when it existed.
    pub fn remove_own(&mut self, key: &str) -> bool {
        let before = self.properties.len();
        self.properties.retain(|(name, _)| name != key);
        self.properties.len() != before
    }
}

/// Prototype references cached by the runtime.
#[derive(Clone)]
pub struct Intrinsics {
    /// `Object.prototype`
    pub object_proto: ObjRef,
    /// `Function.prototype` (holds `call`, `apply`, `bind`)
    pub function_proto: ObjRef,
    /// `Array.prototype`
    pub array_proto: ObjRef,
    /// `String.prototype`
    pub string_proto: ObjRef,
    /// `Number.prototype`
    pub number_proto: ObjRef,
    /// `Boolean.prototype`
    pub boolean_proto: ObjRef,
    /// `Promise.prototype`
    pub promise_proto: ObjRef,
    /// `Error.prototype`
    pub error_proto: ObjRef,
    /// `TypeError.prototype`
    pub type_error_proto: ObjRef,
    /// `ReferenceError.prototype`
    pub reference_error_proto: ObjRef,
    /// `RangeError.prototype`
    pub range_error_proto: ObjRef,
    /// `SyntaxError.prototype`
    pub syntax_error_proto: ObjRef,
    /// `URIError.prototype`
    pub uri_error_proto: ObjRef,
    /// `EvalError.prototype`
    pub eval_error_proto: ObjRef,
    /// Shared prototype for Event wrappers.
    pub event_proto: ObjRef,
    /// Shared prototype for Node wrappers.
    pub node_proto: ObjRef,
    /// Shared prototype for the Document wrapper.
    pub document_proto: ObjRef,
    /// `RegExp.prototype`
    pub regexp_proto: ObjRef,
}

/// Helper to create a plain native function object with a prototype.
#[must_use]
pub fn make_native(name: &str, length: usize, prototype: Option<ObjRef>, func: NativeFn) -> ObjRef {
    let mut object = Object::new(prototype);
    object.class = "Function".to_string();
    object.kind = ObjectKind::Native(NativeFunction {
        name: name.to_string(),
        length,
        func,
    });
    object.set_data("name", Value::string(name));
    object.set_data("length", Value::Number(length as f64));
    Rc::new(RefCell::new(object))
}
