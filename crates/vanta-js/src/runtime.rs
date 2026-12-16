//! Core JavaScript runtime: values, objects, environments, calls, and errors.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

use vanta_dom::{Document, NodeId};

use crate::ast::{ArrowBody, ArrowFunction, FunctionNode, Pattern};
use crate::dom::ListenerEntry;
use crate::env::{Binding, Env, EnvRef};
use crate::error::{JsError, StackFrame};
use crate::event_loop::{Job, TimerEntry};
use crate::net::{FetchRequest, FetchResponse, NetworkHostRef};
use crate::source::{SourceFile, Span};
use crate::value::{
    BoundData, FunctionBody, FunctionData, Intrinsics, NativeFn, ObjRef, Object, ObjectKind,
    PromiseData, PromiseStatus, Property, PropertyKind, Value, make_native,
};

/// Console message level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConsoleLevel {
    /// `console.log`
    Log,
    /// `console.info`
    Info,
    /// `console.warn`
    Warn,
    /// `console.error`
    Error,
}

/// One captured console message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsoleEntry {
    /// Severity.
    pub level: ConsoleLevel,
    /// Formatted message line (arguments joined with spaces).
    pub text: String,
}

/// Error constructor kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// `Error`
    Error,
    /// `TypeError`
    TypeError,
    /// `ReferenceError`
    ReferenceError,
    /// `RangeError`
    RangeError,
    /// `SyntaxError`
    SyntaxError,
    /// `URIError`
    UriError,
    /// `EvalError`
    EvalError,
}

impl ErrorKind {
    /// Constructor name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Error => "Error",
            Self::TypeError => "TypeError",
            Self::ReferenceError => "ReferenceError",
            Self::RangeError => "RangeError",
            Self::SyntaxError => "SyntaxError",
            Self::UriError => "URIError",
            Self::EvalError => "EvalError",
        }
    }
}

/// Statement completion or control-flow transfer.
#[derive(Debug, Clone)]
pub(crate) enum Control {
    /// Normal completion with a value.
    Normal(Value),
    /// `return` completion.
    Return(Value),
    /// `break` with optional label.
    Break(Option<String>),
    /// `continue` with optional label.
    Continue(Option<String>),
}

/// One active call frame used for `this` and stack traces.
#[derive(Clone)]
pub(crate) struct CallFrame {
    pub(crate) name: Option<String>,
    pub(crate) source: Rc<SourceFile>,
    pub(crate) span: Span,
    pub(crate) this: Value,
    pub(crate) strict: bool,
    pub(crate) home_object: Option<ObjRef>,
    pub(crate) super_constructor: Option<ObjRef>,
}

/// Default maximum interpreter steps per top-level script or event-loop task.
pub const DEFAULT_STEP_LIMIT: u64 = 2_000_000;

/// Maximum number of elements accepted for an array length.
pub const MAX_ARRAY_LENGTH: u32 = 1_000_000;

/// Maximum captured console entries.
pub const MAX_CONSOLE_ENTRIES: usize = 10_000;

/// Maximum total UTF-8 bytes kept in captured console entries.
pub const MAX_CONSOLE_BYTES: usize = 1024 * 1024;

/// Maximum UTF-8 bytes stored for one captured console entry.
pub const MAX_CONSOLE_ENTRY_BYTES: usize = 4096;

/// The JavaScript runtime and event loop state.
pub struct Runtime {
    pub(crate) global: ObjRef,
    pub(crate) global_env: EnvRef,
    pub(crate) intrinsics: Intrinsics,
    pub(crate) call_stack: Vec<CallFrame>,
    pub(crate) max_call_depth: usize,
    pub(crate) max_microtasks_per_checkpoint: usize,
    pub(crate) max_timer_tasks: usize,
    pub(crate) step_limit: u64,
    pub(crate) steps_remaining: u64,
    pub(crate) budget_exhausted: bool,
    pub(crate) console: Vec<ConsoleEntry>,
    pub(crate) console_bytes: usize,
    pub(crate) dropped_console_entries: u64,
    pub(crate) uncaught_errors: Vec<JsError>,
    pub(crate) node_cache: HashMap<NodeId, ObjRef>,
    pub(crate) style_cache: HashMap<NodeId, ObjRef>,
    pub(crate) classlist_cache: HashMap<NodeId, ObjRef>,
    pub(crate) document_cache: Option<(u32, ObjRef)>,
    pub(crate) listeners: HashMap<(NodeId, String), Vec<ListenerEntry>>,
    pub(crate) next_listener_id: u64,
    pub(crate) timers: Vec<TimerEntry>,
    pub(crate) next_timer_id: u32,
    pub(crate) now_ms: f64,
    pub(crate) microtasks: VecDeque<Job>,
    pub(crate) rng_state: u64,
    pub(crate) env: EnvRef,
    pub(crate) network_host: Option<NetworkHostRef>,
    /// Active generator yield collectors (innermost last).
    pub(crate) yield_stack: Vec<Vec<Value>>,
}

impl Default for Runtime {
    fn default() -> Self {
        Self::new()
    }
}

impl Runtime {
    /// Creates a new runtime with built-ins, DOM bindings, and an empty event loop.
    #[must_use]
    pub fn new() -> Self {
        let object_proto = Rc::new(RefCell::new(Object::new(None)));
        let function_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "Function".to_string();
            obj
        }));
        let array_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "Array".to_string();
            obj.kind = ObjectKind::Array { length: 0 };
            obj.remove_own("length");
            obj
        }));
        let string_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "String".to_string();
            obj
        }));
        let number_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "Number".to_string();
            obj
        }));
        let boolean_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "Boolean".to_string();
            obj
        }));
        let promise_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "Promise".to_string();
            obj
        }));
        let error_proto = Rc::new(RefCell::new(Object::new(Some(object_proto.clone()))));
        let type_error_proto = Rc::new(RefCell::new(Object::new(Some(error_proto.clone()))));
        let reference_error_proto = Rc::new(RefCell::new(Object::new(Some(error_proto.clone()))));
        let range_error_proto = Rc::new(RefCell::new(Object::new(Some(error_proto.clone()))));
        let syntax_error_proto = Rc::new(RefCell::new(Object::new(Some(error_proto.clone()))));
        let uri_error_proto = Rc::new(RefCell::new(Object::new(Some(error_proto.clone()))));
        let eval_error_proto = Rc::new(RefCell::new(Object::new(Some(error_proto.clone()))));
        let event_proto = Rc::new(RefCell::new(Object::new(Some(object_proto.clone()))));
        let node_proto = Rc::new(RefCell::new(Object::new(Some(object_proto.clone()))));
        let document_proto = Rc::new(RefCell::new(Object::new(Some(object_proto.clone()))));
        let regexp_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "RegExp".to_string();
            obj
        }));
        let bigint_proto = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "BigInt".to_string();
            obj
        }));
        let global = Rc::new(RefCell::new({
            let mut obj = Object::new(Some(object_proto.clone()));
            obj.class = "Window".to_string();
            obj
        }));
        let intrinsics = Intrinsics {
            object_proto,
            function_proto,
            array_proto,
            string_proto,
            number_proto,
            boolean_proto,
            promise_proto,
            error_proto,
            type_error_proto,
            reference_error_proto,
            range_error_proto,
            syntax_error_proto,
            uri_error_proto,
            eval_error_proto,
            event_proto,
            node_proto,
            document_proto,
            regexp_proto,
            bigint_proto,
        };
        let global_env = Env::global(global.clone());
        let mut runtime = Self {
            global,
            global_env: global_env.clone(),
            intrinsics,
            call_stack: Vec::new(),
            max_call_depth: 256,
            max_microtasks_per_checkpoint: 10_000,
            max_timer_tasks: 10_000,
            step_limit: DEFAULT_STEP_LIMIT,
            steps_remaining: DEFAULT_STEP_LIMIT,
            budget_exhausted: false,
            console: Vec::new(),
            console_bytes: 0,
            dropped_console_entries: 0,
            uncaught_errors: Vec::new(),
            node_cache: HashMap::new(),
            style_cache: HashMap::new(),
            classlist_cache: HashMap::new(),
            document_cache: None,
            listeners: HashMap::new(),
            next_listener_id: 1,
            timers: Vec::new(),
            next_timer_id: 1,
            now_ms: 0.0,
            microtasks: VecDeque::new(),
            rng_state: 0x9E37_79B9_7F4A_7C15,
            env: global_env,
            network_host: None,
            yield_stack: Vec::new(),
        };
        crate::builtins::init(&mut runtime);
        crate::dom::init_prototypes(&mut runtime);
        runtime
    }

    /// Returns captured console entries in order.
    #[must_use]
    pub fn console_entries(&self) -> &[ConsoleEntry] {
        &self.console
    }

    /// Returns console output as joined lines.
    #[must_use]
    pub fn console_output(&self) -> String {
        self.console
            .iter()
            .map(|entry| entry.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Returns uncaught exceptions reported by event/timer/microtask callbacks.
    #[must_use]
    pub fn uncaught_errors(&self) -> &[JsError] {
        &self.uncaught_errors
    }

    /// Sets the interpreter step budget used for each top-level script or
    /// event-loop task. The budget is reset at the start of each task; a value
    /// of zero makes the next task fail immediately with a `RangeError`.
    pub fn set_step_limit(&mut self, limit: u64) {
        self.step_limit = limit;
        self.steps_remaining = limit;
        self.budget_exhausted = false;
    }

    /// Returns the configured interpreter step budget.
    #[must_use]
    pub const fn step_limit(&self) -> u64 {
        self.step_limit
    }

    /// Returns console entries dropped because a capture limit was reached.
    #[must_use]
    pub const fn dropped_console_entries(&self) -> u64 {
        self.dropped_console_entries
    }

    /// Returns total UTF-8 bytes currently retained for captured console output.
    #[must_use]
    pub const fn console_bytes(&self) -> usize {
        self.console_bytes
    }

    /// Returns true when the current task stopped because its step budget ran out.
    #[must_use]
    pub const fn budget_exhausted(&self) -> bool {
        self.budget_exhausted
    }

    /// Appends a host-originated console message (for example a CSP
    /// violation). Still subject to the console entry/byte caps.
    pub fn report_console(&mut self, level: ConsoleLevel, text: impl Into<String>) {
        self.record_console(level, text.into());
    }

    /// Clears captured console entries and reset capture counters.
    pub fn clear_console(&mut self) {
        self.console.clear();
        self.console_bytes = 0;
        self.dropped_console_entries = 0;
    }

    /// Clears recorded uncaught errors.
    pub fn clear_uncaught_errors(&mut self) {
        self.uncaught_errors.clear();
    }

    /// Returns virtual event-loop time in milliseconds.
    #[must_use]
    pub fn now_ms(&self) -> f64 {
        self.now_ms
    }

    pub(crate) fn record_console(&mut self, level: ConsoleLevel, mut text: String) {
        if self.console.len() >= MAX_CONSOLE_ENTRIES {
            self.dropped_console_entries = self.dropped_console_entries.saturating_add(1);
            return;
        }
        if text.len() > MAX_CONSOLE_ENTRY_BYTES {
            let mut end = MAX_CONSOLE_ENTRY_BYTES;
            while end > 0 && !text.is_char_boundary(end) {
                end -= 1;
            }
            text.truncate(end);
            text.push_str("...");
        }
        if self
            .console_bytes
            .saturating_add(text.len())
            .saturating_add(1)
            > MAX_CONSOLE_BYTES
        {
            self.dropped_console_entries = self.dropped_console_entries.saturating_add(1);
            return;
        }
        self.console_bytes = self.console_bytes.saturating_add(text.len() + 1);
        self.console.push(ConsoleEntry { level, text });
    }

    pub(crate) fn reset_step_budget(&mut self) {
        self.steps_remaining = self.step_limit;
        self.budget_exhausted = false;
    }

    pub(crate) fn consume_step(&mut self) -> Result<(), JsError> {
        if self.budget_exhausted {
            return Err(self.make_error(ErrorKind::RangeError, "execution step limit exceeded"));
        }
        if self.steps_remaining == 0 {
            self.budget_exhausted = true;
            return Err(self.make_error(ErrorKind::RangeError, "execution step limit exceeded"));
        }
        self.steps_remaining -= 1;
        Ok(())
    }

    pub(crate) fn report_uncaught(&mut self, error: JsError) {
        self.uncaught_errors.push(error);
    }

    pub(crate) fn next_rng(&mut self) -> f64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        // 53 random bits mapped into [0, 1).
        let bits = x >> 11;
        (bits as f64) * (1.0 / ((1u64 << 53) as f64))
    }

    pub(crate) fn set_span(&mut self, span: Span) {
        if let Some(frame) = self.call_stack.last_mut() {
            frame.span = span;
        }
    }

    pub(crate) fn push_frame(
        &mut self,
        name: Option<String>,
        source: Rc<SourceFile>,
        span: Span,
        this: Value,
        strict: bool,
    ) {
        self.call_stack.push(CallFrame {
            name,
            source,
            span,
            this,
            strict,
            home_object: None,
            super_constructor: None,
        });
    }

    pub(crate) fn pop_frame(&mut self) {
        self.call_stack.pop();
    }

    pub(crate) fn current_strict(&self) -> bool {
        self.call_stack.last().is_some_and(|frame| frame.strict)
    }

    pub(crate) fn current_this(&self) -> Value {
        self.call_stack
            .last()
            .map(|frame| frame.this.clone())
            .unwrap_or(Value::Undefined)
    }

    pub(crate) fn current_source(&self) -> Option<Rc<SourceFile>> {
        self.call_stack.last().map(|frame| frame.source.clone())
    }

    pub(crate) fn current_home_object(&self) -> Option<ObjRef> {
        self.call_stack
            .last()
            .and_then(|frame| frame.home_object.clone())
    }

    pub(crate) fn current_super_constructor(&self) -> Option<ObjRef> {
        self.call_stack
            .last()
            .and_then(|frame| frame.super_constructor.clone())
    }

    /// Installs the host network implementation used by script requests.
    pub fn install_network_host(&mut self, host: NetworkHostRef) {
        self.network_host = Some(host);
    }

    /// Performs a script-initiated request through the installed host.
    pub(crate) fn network_fetch(&mut self, request: FetchRequest) -> Result<FetchResponse, String> {
        let Some(host) = self.network_host.clone() else {
            return Err("network access is not available in this context".to_string());
        };
        host.borrow_mut().fetch(request)
    }

    /// Captures the current call stack, innermost frame first.
    #[must_use]
    pub fn frames_now(&self) -> Vec<StackFrame> {
        self.call_stack
            .iter()
            .rev()
            .map(|frame| {
                let is_top_level = frame.name.is_none();
                let (line, column) = frame.source.line_col(frame.span.start);
                StackFrame {
                    function: if is_top_level {
                        None
                    } else {
                        frame.name.clone()
                    },
                    source: frame.source.name().to_string(),
                    line,
                    column,
                }
            })
            .collect()
    }

    pub(crate) fn error_proto_for(&self, kind: ErrorKind) -> ObjRef {
        match kind {
            ErrorKind::Error => self.intrinsics.error_proto.clone(),
            ErrorKind::TypeError => self.intrinsics.type_error_proto.clone(),
            ErrorKind::ReferenceError => self.intrinsics.reference_error_proto.clone(),
            ErrorKind::RangeError => self.intrinsics.range_error_proto.clone(),
            ErrorKind::SyntaxError => self.intrinsics.syntax_error_proto.clone(),
            ErrorKind::UriError => self.intrinsics.uri_error_proto.clone(),
            ErrorKind::EvalError => self.intrinsics.eval_error_proto.clone(),
        }
    }

    /// Creates an Error object with `name`, `message`, and `stack` data properties.
    pub(crate) fn new_error_object(&mut self, kind: ErrorKind, message: &str) -> ObjRef {
        let proto = self.error_proto_for(kind);
        let mut object = Object::new(Some(proto));
        object.class = "Error".to_string();
        let frames = self.frames_now();
        let summary = if message.is_empty() {
            kind.name().to_string()
        } else {
            format!("{}: {message}", kind.name())
        };
        let mut stack = summary.clone();
        for frame in &frames {
            stack.push('\n');
            stack.push_str(&frame.to_string());
        }
        object.set_data("name", Value::string(kind.name()));
        object.set_data("message", Value::string(message));
        object.define_property(
            "stack",
            Property::data_with(Value::string(stack), true, false, true),
        );
        Rc::new(RefCell::new(object))
    }

    /// Creates a catchable/uncatchable `JsError` of a given kind at the current location.
    pub(crate) fn make_error(&mut self, kind: ErrorKind, message: impl Into<String>) -> JsError {
        let message = message.into();
        let frames = self.frames_now();
        let object = self.new_error_object_with_frames(kind, &message, &frames);
        let summary = if message.is_empty() {
            kind.name().to_string()
        } else {
            format!("{}: {message}", kind.name())
        };
        JsError::new(Value::Object(object), summary, frames)
    }

    fn new_error_object_with_frames(
        &self,
        kind: ErrorKind,
        message: &str,
        frames: &[StackFrame],
    ) -> ObjRef {
        let proto = self.error_proto_for(kind);
        let mut object = Object::new(Some(proto));
        object.class = "Error".to_string();
        let summary = if message.is_empty() {
            kind.name().to_string()
        } else {
            format!("{}: {message}", kind.name())
        };
        let mut stack = summary.clone();
        for frame in frames {
            stack.push('\n');
            stack.push_str(&frame.to_string());
        }
        object.set_data("name", Value::string(kind.name()));
        object.set_data("message", Value::string(message));
        object.define_property(
            "stack",
            Property::data_with(Value::string(stack), true, false, true),
        );
        Rc::new(RefCell::new(object))
    }

    pub(crate) fn type_error(&mut self, message: impl Into<String>) -> JsError {
        self.make_error(ErrorKind::TypeError, message)
    }

    pub(crate) fn range_error(&mut self, message: impl Into<String>) -> JsError {
        self.make_error(ErrorKind::RangeError, message)
    }

    pub(crate) fn reference_error(&mut self, message: impl Into<String>) -> JsError {
        self.make_error(ErrorKind::ReferenceError, message)
    }

    pub(crate) fn syntax_error(&mut self, message: impl Into<String>) -> JsError {
        self.make_error(ErrorKind::SyntaxError, message)
    }

    /// Converts an arbitrary thrown value into a `JsError` with the current stack.
    pub(crate) fn error_from_thrown(&mut self, value: Value) -> JsError {
        let frames = self.frames_now();
        let summary = self.summarize_thrown(&value);
        JsError::new(value, summary, frames)
    }

    pub(crate) fn summarize_thrown(&self, value: &Value) -> String {
        match value {
            Value::String(text) => format!("Uncaught {text}"),
            Value::Object(obj) => {
                let borrow = obj.borrow();
                let name = own_data_string(&borrow, "name");
                let message = own_data_string(&borrow, "message");
                match (name, message) {
                    (Some(name), Some(message)) if !message.is_empty() => {
                        format!("{name}: {message}")
                    }
                    (Some(name), _) => name,
                    _ => {
                        drop(borrow);
                        format!("Uncaught {}", self.preview_value(value))
                    }
                }
            }
            other => format!("Uncaught {}", other.primitive_to_string()),
        }
    }

    /// Produces a short diagnostic representation of a value for console output.
    pub(crate) fn preview_value(&self, value: &Value) -> String {
        match value {
            Value::Undefined => "undefined".to_string(),
            Value::Null => "null".to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Number(value) => crate::value::number_to_string(*value),
            Value::String(value) => value.to_string(),
            Value::Object(obj) => {
                let borrow = obj.borrow();
                match &borrow.kind {
                    ObjectKind::Array { length } => {
                        let length = *length;
                        let mut parts = Vec::new();
                        for index in 0..length.min(100) {
                            let key = index.to_string();
                            let item =
                                borrow.own_property(&key).and_then(|property| {
                                    match &property.kind {
                                        PropertyKind::Data { value, .. } => Some(value.clone()),
                                        PropertyKind::Accessor { .. } => None,
                                    }
                                });
                            match item {
                                Some(item) => parts.push(format_value_preview(&item)),
                                None => parts.push(String::new()),
                            }
                        }
                        if length > 100 {
                            parts.push("...".to_string());
                        }
                        format!("[ {} ]", parts.join(", "))
                    }
                    ObjectKind::Native(native) => format!("[Function: {}]", native.name),
                    ObjectKind::Function(func) => {
                        format!(
                            "[Function: {}]",
                            func.name.as_deref().unwrap_or("anonymous")
                        )
                    }
                    ObjectKind::Bound(_) => "[Function: bound]".to_string(),
                    ObjectKind::Promise(_) => "Promise {}".to_string(),
                    ObjectKind::Host(_) => "[object Host]".to_string(),
                    ObjectKind::BigInt(value) => format!("{value}n"),
                    ObjectKind::ArrayBuffer { data } => {
                        format!("ArrayBuffer({})", data.borrow().len())
                    }
                    ObjectKind::TypedArray {
                        kind,
                        length,
                        byte_offset,
                        ..
                    } => format!("{}({} @ {})", kind.name(), length, byte_offset),
                    ObjectKind::DataView { byte_length, .. } => {
                        format!("DataView({byte_length})")
                    }
                    ObjectKind::Proxy { .. } => "[object Proxy]".to_string(),
                    ObjectKind::Ordinary => {
                        if borrow.class == "Error" {
                            let name = own_data_string(&borrow, "name")
                                .unwrap_or_else(|| "Error".to_string());
                            let message = own_data_string(&borrow, "message").unwrap_or_default();
                            if message.is_empty() {
                                name
                            } else {
                                format!("{name}: {message}")
                            }
                        } else if borrow.class == "Object" {
                            let entries: Vec<String> = borrow
                                .properties
                                .iter()
                                .filter(|(_, prop)| prop.enumerable)
                                .filter_map(|(key, prop)| match &prop.kind {
                                    PropertyKind::Data { value, .. } => {
                                        Some(format!("{key}: {}", format_value_preview(value)))
                                    }
                                    PropertyKind::Accessor { .. } => None,
                                })
                                .take(50)
                                .collect();
                            format!("{{ {} }}", entries.join(", "))
                        } else {
                            format!("[object {}]", borrow.class)
                        }
                    }
                }
            }
        }
    }

    /// Returns the shared empty object prototype.
    #[must_use]
    pub fn object_proto(&self) -> ObjRef {
        self.intrinsics.object_proto.clone()
    }

    pub(crate) fn new_object(&self) -> ObjRef {
        Rc::new(RefCell::new(Object::new(Some(
            self.intrinsics.object_proto.clone(),
        ))))
    }

    /// Creates a primitive-like `BigInt` wrapper value.
    pub(crate) fn new_bigint_value(&self, value: i128) -> Value {
        let mut object = Object::new(Some(self.intrinsics.bigint_proto.clone()));
        object.class = "BigInt".to_string();
        object.kind = ObjectKind::BigInt(value);
        Value::Object(Rc::new(RefCell::new(object)))
    }

    /// Creates a typed-array view value over an existing `ArrayBuffer` object.
    pub(crate) fn new_typed_array_value(
        &self,
        kind: crate::value::TypedArrayKind,
        buffer: ObjRef,
        byte_offset: usize,
        length: usize,
        proto: ObjRef,
    ) -> Value {
        let mut object = Object::new(Some(proto));
        object.class = kind.name().to_string();
        object.kind = ObjectKind::TypedArray {
            kind,
            buffer,
            byte_offset,
            length,
        };
        Value::Object(Rc::new(RefCell::new(object)))
    }

    /// Returns the shared byte storage and byte length of an `ArrayBuffer`.
    pub(crate) fn array_buffer_data(&self, buffer: &ObjRef) -> Option<Rc<RefCell<Vec<u8>>>> {
        match &buffer.borrow().kind {
            ObjectKind::ArrayBuffer { data } => Some(data.clone()),
            _ => None,
        }
    }

    pub(crate) fn new_object_with_proto(&self, proto: Option<ObjRef>) -> ObjRef {
        Rc::new(RefCell::new(Object::new(proto)))
    }

    pub(crate) fn new_regexp_object(&self, source: &str, flags: &str) -> ObjRef {
        let mut object = Object::new(Some(self.intrinsics.regexp_proto.clone()));
        object.class = "RegExp".to_string();
        object.set_data("source", Value::string(source));
        object.set_data("flags", Value::string(flags));
        object.set_data("global", Value::Bool(flags.contains('g')));
        object.set_data("ignoreCase", Value::Bool(flags.contains('i')));
        object.set_data("multiline", Value::Bool(flags.contains('m')));
        object.set_data("dotAll", Value::Bool(flags.contains('s')));
        object.set_data("sticky", Value::Bool(flags.contains('y')));
        object.set_data("lastIndex", Value::Number(0.0));
        Rc::new(RefCell::new(object))
    }

    pub(crate) fn new_array(&self, items: Vec<Value>) -> ObjRef {
        let length = items.len() as u32;
        let mut object = Object::array(Some(self.intrinsics.array_proto.clone()), length);
        for (index, item) in items.into_iter().enumerate() {
            object.set_data(index.to_string(), item);
        }
        Rc::new(RefCell::new(object))
    }

    pub(crate) fn new_array_value(&self, items: Vec<Value>) -> Value {
        Value::Object(self.new_array(items))
    }

    /// Collects elements from an array, string, Map, Set, generator, iterator
    /// object, or an object exposing a callable `Symbol.iterator` key.
    pub(crate) fn iterable_values(
        &mut self,
        doc: &mut Document,
        value: &Value,
    ) -> Result<Vec<Value>, JsError> {
        match value {
            Value::String(text) => Ok(text.chars().map(|c| Value::string(c.to_string())).collect()),
            Value::Object(obj) => {
                let (class, array_length, typed_length) = {
                    let borrow = obj.borrow();
                    let length = match &borrow.kind {
                        ObjectKind::Array { length } => Some(*length as usize),
                        _ => None,
                    };
                    let typed = match &borrow.kind {
                        ObjectKind::TypedArray { length, .. } => Some(*length),
                        _ => None,
                    };
                    (borrow.class.clone(), length, typed)
                };
                if let Some(length) = typed_length {
                    let mut out = Vec::with_capacity(length.min(4096));
                    for index in 0..length {
                        self.consume_step()?;
                        out.push(self.get_property(doc, value, &index.to_string())?);
                    }
                    return Ok(out);
                }
                if let Some(length) = array_length {
                    let mut out = Vec::with_capacity(length);
                    for index in 0..length {
                        self.consume_step()?;
                        let key = index.to_string();
                        let item = self.get_property(doc, value, &key)?;
                        out.push(item);
                    }
                    return Ok(out);
                }
                if class == "Map" {
                    if let Some(entries) = self.hidden_property_value(obj, "__vanta_map_entries") {
                        return self.iterable_values(doc, &entries);
                    }
                    return Ok(Vec::new());
                }
                if class == "Set" {
                    if let Some(items) = self.hidden_property_value(obj, "__vanta_set_values") {
                        return self.iterable_values(doc, &items);
                    }
                    return Ok(Vec::new());
                }
                if class == "Generator" || class == "Iterator" {
                    return self.iterate_next_object(doc, value);
                }
                let iterator_key = self.get_property(doc, value, "@@iterator")?;
                if iterator_key.is_callable() {
                    let iterator = self.call_value(doc, &iterator_key, value.clone(), &[])?;
                    return self.iterate_next_object(doc, &iterator);
                }
                Err(self
                    .type_error("value is not iterable (only arrays, strings, Map, Set, iterators, and Symbol.iterator objects are supported)"))
            }
            _ => Err(self.type_error("value is not iterable")),
        }
    }

    pub(crate) fn hidden_property_value(&self, object: &ObjRef, key: &str) -> Option<Value> {
        let borrow = object.borrow();
        match borrow.own_property(key) {
            Some(Property {
                kind: PropertyKind::Data { value, .. },
                ..
            }) => Some(value.clone()),
            _ => None,
        }
    }

    pub(crate) fn set_hidden_property(&self, object: &ObjRef, key: &str, value: Value) {
        object
            .borrow_mut()
            .define_property(key, Property::data_with(value, true, false, true));
    }

    fn iterate_next_object(
        &mut self,
        doc: &mut Document,
        iterator: &Value,
    ) -> Result<Vec<Value>, JsError> {
        let mut out = Vec::new();
        for _ in 0..MAX_ARRAY_LENGTH {
            self.consume_step()?;
            let next = self.get_property(doc, iterator, "next")?;
            if !next.is_callable() {
                return Err(self.type_error("iterator has no callable next method"));
            }
            let result = self.call_value(doc, &next, iterator.clone(), &[])?;
            let done = self.get_property(doc, &result, "done")?.truthy();
            let value = self.get_property(doc, &result, "value")?;
            if done {
                return Ok(out);
            }
            out.push(value);
        }
        Err(self.range_error("iterator exceeded the supported element limit"))
    }

    /// Builds an iterator object with `next()` over a fixed list of values.
    pub(crate) fn make_iterator_value(&self, items: Vec<Value>) -> Value {
        let state = Rc::new(RefCell::new((items, 0usize)));
        let next_state = state.clone();
        let next = self.make_native_function(
            "next",
            0,
            Rc::new(move |rt, _doc, _this, _args| {
                let mut borrow = next_state.borrow_mut();
                if borrow.1 < borrow.0.len() {
                    let value = borrow.0[borrow.1].clone();
                    borrow.1 += 1;
                    Ok(iteration_result(rt, value, false))
                } else {
                    Ok(iteration_result(rt, Value::Undefined, true))
                }
            }),
        );
        let returned = state;
        let return_fn = self.make_native_function(
            "return",
            0,
            Rc::new(move |rt, _doc, _this, _args| {
                let mut borrow = returned.borrow_mut();
                borrow.1 = borrow.0.len();
                Ok(iteration_result(rt, Value::Undefined, true))
            }),
        );
        let mut object = Object::new(Some(self.intrinsics.object_proto.clone()));
        object.class = "Iterator".to_string();
        object.set_data("next", next);
        object.set_data("return", return_fn);
        Value::Object(Rc::new(RefCell::new(object)))
    }

    /// Reads one typed-array element from an `ArrayBuffer`.
    pub(crate) fn typed_array_read_index(
        &self,
        buffer: &ObjRef,
        kind: crate::value::TypedArrayKind,
        index: usize,
    ) -> Option<Value> {
        let data = self.array_buffer_data(buffer)?;
        let borrow = data.borrow();
        let offset = index.checked_mul(kind.element_size())?;
        let bytes = borrow.get(offset..offset + kind.element_size())?;
        let value = match (kind, bytes) {
            (crate::value::TypedArrayKind::Uint8, [b]) => Value::Number(f64::from(*b)),
            (crate::value::TypedArrayKind::Int32, bytes) => {
                let arr: [u8; 4] = bytes.try_into().ok()?;
                Value::Number(f64::from(i32::from_le_bytes(arr)))
            }
            (crate::value::TypedArrayKind::Float64, bytes) => {
                let arr: [u8; 8] = bytes.try_into().ok()?;
                Value::Number(f64::from_le_bytes(arr))
            }
            _ => return None,
        };
        Some(value)
    }

    /// Writes one typed-array element into an `ArrayBuffer`.
    pub(crate) fn typed_array_write_index(
        &self,
        buffer: &ObjRef,
        kind: crate::value::TypedArrayKind,
        index: usize,
        number: f64,
    ) -> bool {
        let Some(data) = self.array_buffer_data(buffer) else {
            return false;
        };
        let mut borrow = data.borrow_mut();
        let Some(offset) = index.checked_mul(kind.element_size()) else {
            return false;
        };
        if offset + kind.element_size() > borrow.len() {
            return false;
        }
        match kind {
            crate::value::TypedArrayKind::Uint8 => {
                borrow[offset] = crate::eval::to_uint32(number) as u8;
            }
            crate::value::TypedArrayKind::Int32 => {
                borrow[offset..offset + 4]
                    .copy_from_slice(&(crate::eval::to_int32(number)).to_le_bytes());
            }
            crate::value::TypedArrayKind::Float64 => {
                borrow[offset..offset + 8].copy_from_slice(&number.to_le_bytes());
            }
        }
        true
    }

    /// Checks whether a property exists without reading its value.
    pub(crate) fn has_property(
        &mut self,
        doc: &mut Document,
        value: &Value,
        key: &str,
    ) -> Result<bool, JsError> {
        let Value::Object(obj) = value else {
            return Err(self.type_error("right-hand side of 'in' is not an object"));
        };
        let proxy = match &obj.borrow().kind {
            ObjectKind::Proxy { target, handler } => Some((target.clone(), handler.clone())),
            _ => None,
        };
        if let Some((target, handler)) = proxy {
            let trap = self.get_property(doc, &Value::Object(handler.clone()), "has")?;
            if trap.is_callable() {
                let result = self.call_value(
                    doc,
                    &trap,
                    Value::Object(handler),
                    &[
                        Value::Object(target.clone()),
                        Value::string(key.to_string()),
                    ],
                )?;
                return Ok(result.truthy());
            }
            return self.has_property(doc, &Value::Object(target), key);
        }
        let mut current = Some(obj.clone());
        let mut guard = 0usize;
        while let Some(cursor) = current {
            guard += 1;
            if guard > 10_000 {
                return Err(self.range_error("prototype chain is too deep"));
            }
            let found = {
                let borrow = cursor.borrow();
                match &borrow.kind {
                    ObjectKind::Array { .. } if key == "length" => true,
                    ObjectKind::ArrayBuffer { .. } if key == "byteLength" => true,
                    ObjectKind::TypedArray {
                        kind: _, length, ..
                    } => {
                        if key == "length"
                            || key == "byteLength"
                            || key == "byteOffset"
                            || key == "buffer"
                        {
                            true
                        } else if let Some(index) = parse_array_index(key) {
                            index < *length as u32
                        } else {
                            borrow.own_property(key).is_some()
                        }
                    }
                    ObjectKind::DataView { .. }
                        if matches!(key, "byteLength" | "byteOffset" | "buffer") =>
                    {
                        true
                    }
                    _ => borrow.own_property(key).is_some(),
                }
            };
            if found {
                return Ok(true);
            }
            current = cursor.borrow().prototype.clone();
        }
        Ok(false)
    }

    /// Returns own property keys, honoring `Proxy` `ownKeys` traps and
    /// synthetic typed-array indices.
    pub(crate) fn own_property_keys(
        &mut self,
        doc: &mut Document,
        value: &Value,
    ) -> Result<Vec<String>, JsError> {
        let Value::Object(obj) = value else {
            return Ok(Vec::new());
        };
        let proxy = match &obj.borrow().kind {
            ObjectKind::Proxy { target, handler } => Some((target.clone(), handler.clone())),
            _ => None,
        };
        if let Some((target, handler)) = proxy {
            let trap = self.get_property(doc, &Value::Object(handler.clone()), "ownKeys")?;
            if trap.is_callable() {
                let result = self.call_value(
                    doc,
                    &trap,
                    Value::Object(handler),
                    &[Value::Object(target.clone())],
                )?;
                let items = self.iterable_values(doc, &result)?;
                let mut keys = Vec::with_capacity(items.len());
                for item in items {
                    keys.push(self.js_to_string(doc, &item)?);
                }
                return Ok(keys);
            }
            return self.own_property_keys(doc, &Value::Object(target));
        }
        let borrow = obj.borrow();
        if let ObjectKind::TypedArray { length, .. } = &borrow.kind {
            let mut keys = Vec::with_capacity(*length);
            for index in 0..*length {
                keys.push(index.to_string());
            }
            return Ok(keys);
        }
        if matches!(
            &borrow.kind,
            ObjectKind::ArrayBuffer { .. } | ObjectKind::DataView { .. }
        ) {
            return Ok(Vec::new());
        }
        if matches!(borrow.kind, ObjectKind::BigInt(_)) {
            return Ok(Vec::new());
        }
        Ok(borrow
            .properties
            .iter()
            .map(|(name, _)| name.clone())
            .collect())
    }

    pub(crate) fn get_property(
        &mut self,
        doc: &mut Document,
        value: &Value,
        key: &str,
    ) -> Result<Value, JsError> {
        self.consume_step()?;
        match value {
            Value::Null | Value::Undefined => {
                let name = if value.is_null() { "null" } else { "undefined" };
                Err(self.type_error(format!(
                    "Cannot read properties of {name} (reading '{key}')"
                )))
            }
            Value::String(text) => {
                if key == "length" {
                    return Ok(Value::Number(text.chars().count() as f64));
                }
                if let Some(index) = parse_array_index(key) {
                    if let Some(ch) = text.chars().nth(index as usize) {
                        return Ok(Value::string(ch.to_string()));
                    }
                    return Ok(Value::Undefined);
                }
                self.get_from_proto(
                    doc,
                    &Value::Object(self.intrinsics.string_proto.clone()),
                    key,
                    value.clone(),
                )
            }
            Value::Number(_) => self.get_from_proto(
                doc,
                &Value::Object(self.intrinsics.number_proto.clone()),
                key,
                value.clone(),
            ),
            Value::Bool(_) => self.get_from_proto(
                doc,
                &Value::Object(self.intrinsics.boolean_proto.clone()),
                key,
                value.clone(),
            ),
            Value::Object(obj) => {
                let proxy = match &obj.borrow().kind {
                    ObjectKind::Proxy { target, handler } => {
                        Some((target.clone(), handler.clone()))
                    }
                    _ => None,
                };
                if let Some((target, handler)) = proxy {
                    let trap = self.get_property(doc, &Value::Object(handler.clone()), "get")?;
                    if trap.is_callable() {
                        let result = self.call_value(
                            doc,
                            &trap,
                            Value::Object(handler),
                            &[
                                Value::Object(target.clone()),
                                Value::string(key.to_string()),
                                Value::Object(obj.clone()),
                            ],
                        )?;
                        if !result.is_undefined() {
                            return Ok(result);
                        }
                    }
                    return self.get_property(doc, &Value::Object(target), key);
                }
                let mut current = Some(obj.clone());
                let mut guard = 0usize;
                while let Some(cursor) = current {
                    guard += 1;
                    if guard > 10_000 {
                        return Err(self.range_error("prototype chain is too deep"));
                    }
                    let (own, synthetic) = {
                        let borrow = cursor.borrow();
                        match &borrow.kind {
                            ObjectKind::Array { length } if key == "length" => {
                                (Some(Property::data(Value::Number(*length as f64))), None)
                            }
                            ObjectKind::ArrayBuffer { data } if key == "byteLength" => (
                                Some(Property::data(Value::Number(data.borrow().len() as f64))),
                                None,
                            ),
                            ObjectKind::TypedArray {
                                kind,
                                buffer,
                                byte_offset,
                                length,
                            } => {
                                let direct = match key {
                                    "length" => Some(Property::data(Value::Number(*length as f64))),
                                    "byteLength" => Some(Property::data(Value::Number(
                                        (*length * kind.element_size()) as f64,
                                    ))),
                                    "byteOffset" => {
                                        Some(Property::data(Value::Number(*byte_offset as f64)))
                                    }
                                    "buffer" => Some(Property::data(Value::Object(buffer.clone()))),
                                    _ => None,
                                };
                                if direct.is_some() {
                                    (direct, None)
                                } else if let Some(index) = parse_array_index(key) {
                                    let value = if (index as usize) < *length {
                                        let physical =
                                            byte_offset / kind.element_size() + index as usize;
                                        self.typed_array_read_index(buffer, *kind, physical)
                                            .unwrap_or(Value::Undefined)
                                    } else {
                                        Value::Undefined
                                    };
                                    (None, Some(value))
                                } else {
                                    (borrow.own_property(key).cloned(), None)
                                }
                            }
                            ObjectKind::DataView {
                                buffer,
                                byte_offset,
                                byte_length,
                            } => {
                                let direct = match key {
                                    "byteLength" => {
                                        Some(Property::data(Value::Number(*byte_length as f64)))
                                    }
                                    "byteOffset" => {
                                        Some(Property::data(Value::Number(*byte_offset as f64)))
                                    }
                                    "buffer" => Some(Property::data(Value::Object(buffer.clone()))),
                                    _ => None,
                                };
                                (direct, None)
                            }
                            _ => (borrow.own_property(key).cloned(), None),
                        }
                    };
                    if let Some(synthetic) = synthetic {
                        return Ok(synthetic);
                    }
                    if let Some(property) = own {
                        return self.read_property(doc, &property, value.clone());
                    }
                    current = cursor.borrow().prototype.clone();
                }
                Ok(Value::Undefined)
            }
        }
    }

    fn get_from_proto(
        &mut self,
        doc: &mut Document,
        proto_value: &Value,
        key: &str,
        receiver: Value,
    ) -> Result<Value, JsError> {
        let Some(obj) = proto_value.as_object() else {
            return Ok(Value::Undefined);
        };
        let mut current = Some(obj.clone());
        let mut guard = 0;
        while let Some(cursor) = current {
            guard += 1;
            if guard > 10_000 {
                return Err(self.range_error("prototype chain is too deep"));
            }
            let own = cursor.borrow().own_property(key).cloned();
            if let Some(property) = own {
                return self.read_property(doc, &property, receiver);
            }
            current = cursor.borrow().prototype.clone();
        }
        Ok(Value::Undefined)
    }

    fn read_property(
        &mut self,
        doc: &mut Document,
        property: &Property,
        receiver: Value,
    ) -> Result<Value, JsError> {
        match &property.kind {
            PropertyKind::Data { value, .. } => Ok(value.clone()),
            PropertyKind::Accessor { get, .. } => match get {
                Some(getter) => self.call_value(doc, getter, receiver, &[]),
                None => Ok(Value::Undefined),
            },
        }
    }

    pub(crate) fn set_property(
        &mut self,
        doc: &mut Document,
        base: &Value,
        key: &str,
        value: Value,
        strict: bool,
    ) -> Result<(), JsError> {
        self.consume_step()?;
        let Value::Object(obj) = base else {
            if strict {
                return Err(self.type_error(format!(
                    "Cannot create property '{key}' on {}",
                    base.type_of()
                )));
            }
            return Ok(());
        };
        let proxy = match &obj.borrow().kind {
            ObjectKind::Proxy { target, handler } => Some((target.clone(), handler.clone())),
            _ => None,
        };
        if let Some((target, handler)) = proxy {
            let trap = self.get_property(doc, &Value::Object(handler.clone()), "set")?;
            if trap.is_callable() {
                let result = self.call_value(
                    doc,
                    &trap,
                    Value::Object(handler),
                    &[
                        Value::Object(target.clone()),
                        Value::string(key.to_string()),
                        value.clone(),
                        base.clone(),
                    ],
                )?;
                if !result.truthy() && strict {
                    return Err(self.type_error(format!(
                        "'set' on proxy: trap returned falsish for property '{key}'"
                    )));
                }
                return Ok(());
            }
            return self.set_property(doc, &Value::Object(target), key, value, strict);
        }
        let typed_target = {
            let borrow = obj.borrow();
            match &borrow.kind {
                ObjectKind::TypedArray {
                    kind,
                    buffer,
                    byte_offset,
                    length,
                } => {
                    if let Some(index) = parse_array_index(key) {
                        Some((*kind, buffer.clone(), index as usize, *length, *byte_offset))
                    } else if matches!(key, "length" | "byteLength" | "byteOffset" | "buffer") {
                        if strict {
                            return Err(self.type_error(format!(
                                "Cannot assign to read only property '{key}'"
                            )));
                        }
                        return Ok(());
                    } else {
                        None
                    }
                }
                ObjectKind::ArrayBuffer { .. } if key == "byteLength" => {
                    if strict {
                        return Err(
                            self.type_error("Cannot assign to read only property 'byteLength'")
                        );
                    }
                    return Ok(());
                }
                ObjectKind::DataView { .. }
                    if matches!(key, "byteLength" | "byteOffset" | "buffer") =>
                {
                    if strict {
                        return Err(
                            self.type_error(format!("Cannot assign to read only property '{key}'"))
                        );
                    }
                    return Ok(());
                }
                _ => None,
            }
        };
        if let Some((kind, buffer, index, length, byte_offset)) = typed_target {
            if index >= length {
                return Ok(());
            }
            let number = self.js_to_number(doc, &value)?;
            let physical = byte_offset / kind.element_size() + index;
            let _ = self.typed_array_write_index(&buffer, kind, physical, number);
            return Ok(());
        }
        {
            let mut borrow = obj.borrow_mut();
            if let ObjectKind::Array { length: _ } = borrow.kind {
                if key == "length" {
                    let new_len = match &value {
                        Value::Number(number) if number.is_finite() && *number >= 0.0 => {
                            let floor = number.trunc();
                            if floor > f64::from(MAX_ARRAY_LENGTH) {
                                return Err(self.range_error("Invalid array length"));
                            }
                            floor as u32
                        }
                        _ => return Err(self.range_error("Invalid array length")),
                    };
                    borrow.properties.retain(|(name, _)| {
                        parse_array_index(name).is_none_or(|index| index < new_len)
                    });
                    if let ObjectKind::Array { length } = &mut borrow.kind {
                        *length = new_len;
                    }
                    return Ok(());
                }
                if let Some(index) = parse_array_index(key) {
                    let new_len = index
                        .checked_add(1)
                        .ok_or_else(|| self.range_error("Invalid array length"))?;
                    if new_len > MAX_ARRAY_LENGTH {
                        return Err(self.range_error("Invalid array length"));
                    }
                    if key != "0" && key.starts_with('0') {
                        // non-canonical indices are ordinary string properties
                    } else {
                        borrow.define_property(key, Property::data(value));
                        if let ObjectKind::Array { length } = &mut borrow.kind
                            && new_len > *length
                        {
                            *length = new_len;
                        }
                        return Ok(());
                    }
                }
            }
        }
        let own = {
            let mut borrow = obj.borrow_mut();
            if let Some(property) = borrow.own_property_mut(key) {
                match &mut property.kind {
                    PropertyKind::Data {
                        value: slot,
                        writable,
                    } => {
                        if *writable {
                            *slot = value.clone();
                            true
                        } else {
                            return if strict {
                                Err(self.type_error(format!(
                                    "Cannot assign to read only property '{key}'"
                                )))
                            } else {
                                Ok(())
                            };
                        }
                    }
                    PropertyKind::Accessor { set, .. } => {
                        let setter = set.clone();
                        drop(borrow);
                        if let Some(setter) = setter {
                            self.call_value(doc, &setter, base.clone(), &[value])?;
                            return Ok(());
                        }
                        return if strict {
                            Err(self.type_error(format!(
                                "Cannot set property '{key}' which has only a getter"
                            )))
                        } else {
                            Ok(())
                        };
                    }
                }
            } else {
                false
            }
        };
        if own {
            return Ok(());
        }
        // Look for an inherited accessor setter or non-writable property.
        let mut proto = obj.borrow().prototype.clone();
        let mut guard = 0;
        while let Some(cursor) = proto {
            guard += 1;
            if guard > 10_000 {
                return Err(self.range_error("prototype chain is too deep"));
            }
            let found = {
                let borrow = cursor.borrow();
                borrow.own_property(key).cloned()
            };
            if let Some(property) = found {
                match property.kind {
                    PropertyKind::Accessor { set, .. } => {
                        if let Some(setter) = set {
                            self.call_value(doc, &setter, base.clone(), &[value])?;
                            return Ok(());
                        }
                        return if strict {
                            Err(self.type_error(format!(
                                "Cannot set property '{key}' which has only a getter"
                            )))
                        } else {
                            Ok(())
                        };
                    }
                    PropertyKind::Data {
                        writable: false, ..
                    } => {
                        return if strict {
                            Err(self
                                .type_error(format!("Cannot assign to read only property '{key}'")))
                        } else {
                            Ok(())
                        };
                    }
                    PropertyKind::Data { writable: true, .. } => break,
                }
            }
            proto = cursor.borrow().prototype.clone();
        }
        if obj.borrow().frozen {
            return if strict {
                Err(self.type_error(format!(
                    "Cannot add property '{key}', object is not extensible"
                )))
            } else {
                Ok(())
            };
        }
        obj.borrow_mut().define_property(key, Property::data(value));
        Ok(())
    }

    pub(crate) fn delete_property(
        &mut self,
        doc: &mut Document,
        base: &Value,
        key: &str,
        strict: bool,
    ) -> Result<bool, JsError> {
        let Value::Object(obj) = base else {
            return Ok(true);
        };
        let proxy = match &obj.borrow().kind {
            ObjectKind::Proxy { target, handler } => Some((target.clone(), handler.clone())),
            _ => None,
        };
        if let Some((target, handler)) = proxy {
            let trap = self.get_property(doc, &Value::Object(handler.clone()), "deleteProperty")?;
            if trap.is_callable() {
                let result = self.call_value(
                    doc,
                    &trap,
                    Value::Object(handler),
                    &[
                        Value::Object(target.clone()),
                        Value::string(key.to_string()),
                    ],
                )?;
                if !result.truthy() && strict {
                    return Err(self.type_error(format!(
                        "'deleteProperty' on proxy: trap returned falsish for property '{key}'"
                    )));
                }
                return Ok(result.truthy());
            }
            return self.delete_property(doc, &Value::Object(target), key, strict);
        }
        {
            let borrow = obj.borrow();
            if let ObjectKind::TypedArray { length, .. } = &borrow.kind
                && let Some(index) = parse_array_index(key)
                && (index as usize) < *length
            {
                return if strict {
                    Err(self.type_error(format!("Cannot delete property '{key}' of typed array")))
                } else {
                    Ok(false)
                };
            }
            if matches!(
                &borrow.kind,
                ObjectKind::TypedArray { .. }
                    | ObjectKind::DataView { .. }
                    | ObjectKind::ArrayBuffer { .. }
            ) && matches!(key, "length" | "byteLength" | "byteOffset" | "buffer")
            {
                return if strict {
                    Err(self.type_error(format!("Cannot delete property '{key}' of typed array")))
                } else {
                    Ok(false)
                };
            }
        }
        let mut borrow = obj.borrow_mut();
        if let ObjectKind::Array { .. } = borrow.kind
            && key == "length"
        {
            return if strict {
                Err(self.type_error("Cannot delete property 'length' of array"))
            } else {
                Ok(false)
            };
        }
        let existing = borrow.own_property(key).cloned();
        match existing {
            None => Ok(true),
            Some(property) if property.configurable => {
                borrow.remove_own(key);
                Ok(true)
            }
            Some(_) => {
                if strict {
                    Err(self.type_error(format!("Cannot delete property '{key}'")))
                } else {
                    Ok(false)
                }
            }
        }
    }

    pub(crate) fn get_identifier(
        &mut self,
        doc: &mut Document,
        name: &str,
    ) -> Result<Value, JsError> {
        let mut current = Some(self.env.clone());
        while let Some(env) = current {
            let (binding, global) = {
                let borrow = env.borrow();
                (
                    borrow.bindings.get(name).cloned(),
                    if borrow.is_global {
                        borrow.global.clone()
                    } else {
                        None
                    },
                )
            };
            if let Some(binding) = binding {
                if !binding.initialized {
                    return Err(self
                        .reference_error(format!("Cannot access '{name}' before initialization")));
                }
                return Ok(binding.value);
            }
            if let Some(global) = global {
                let has = {
                    let borrow = global.borrow();
                    borrow.own_property(name).is_some()
                };
                if has {
                    return self.get_property(doc, &Value::Object(global), name);
                }
            }
            current = env.borrow().parent.clone();
        }
        Err(self.reference_error(format!("{name} is not defined")))
    }

    pub(crate) fn has_identifier(&self, name: &str) -> bool {
        let mut current = Some(self.env.clone());
        while let Some(env) = current {
            let borrow = env.borrow();
            if borrow.bindings.contains_key(name) {
                return true;
            }
            if borrow.is_global
                && let Some(global) = &borrow.global
                && global.borrow().own_property(name).is_some()
            {
                return true;
            }
            current = borrow.parent.clone();
        }
        false
    }

    pub(crate) fn declare_lexical(
        &mut self,
        env: &EnvRef,
        name: &str,
        value: Value,
        mutable: bool,
    ) {
        env.borrow_mut().bindings.insert(
            name.to_string(),
            Binding {
                value,
                mutable,
                initialized: true,
            },
        );
    }

    pub(crate) fn declare_var(&mut self, name: &str, value: Option<Value>) -> EnvRef {
        let mut current = self.env.clone();
        loop {
            let (is_function, is_global, parent, exists) = {
                let borrow = current.borrow();
                (
                    borrow.is_function,
                    borrow.is_global,
                    borrow.parent.clone(),
                    borrow.bindings.contains_key(name),
                )
            };
            if is_function {
                if is_global {
                    let has_property = {
                        let borrow = current.borrow();
                        borrow
                            .global
                            .as_ref()
                            .is_some_and(|global| global.borrow().own_property(name).is_some())
                    };
                    if let Some(value) = value
                        && let Some(global) = current.borrow().global.clone()
                    {
                        let mut global_borrow = global.borrow_mut();
                        match global_borrow.own_property_mut(name) {
                            Some(property) => {
                                if let PropertyKind::Data { value: slot, .. } = &mut property.kind {
                                    *slot = value;
                                }
                            }
                            None => global_borrow.set_data(name.to_string(), value),
                        }
                    } else if !exists
                        && !has_property
                        && let Some(global) = current.borrow().global.clone()
                    {
                        global
                            .borrow_mut()
                            .set_data(name.to_string(), Value::Undefined);
                    }
                } else if !exists {
                    current.borrow_mut().bindings.insert(
                        name.to_string(),
                        Binding {
                            value: value.unwrap_or(Value::Undefined),
                            mutable: true,
                            initialized: true,
                        },
                    );
                } else if let Some(value) = value
                    && let Some(binding) = current.borrow_mut().bindings.get_mut(name)
                {
                    binding.value = value;
                }
                return current;
            }
            let Some(parent) = parent else {
                return current;
            };
            current = parent;
        }
    }

    pub(crate) fn create_function_value(
        &mut self,
        node: &FunctionNode,
        env: EnvRef,
        source: Rc<SourceFile>,
    ) -> Value {
        let function = FunctionData {
            name: node.name.clone(),
            params: node.params.clone(),
            body: FunctionBody::Block(node.body.clone()),
            env,
            strict: node.strict,
            source,
            span: node.span,
            is_arrow: false,
            is_async: node.is_async,
            is_generator: node.is_generator,
            lexical_this: None,
            home_object: None,
            super_constructor: None,
        };
        let (obj, _) = self.make_function_object(function);
        Value::Object(obj)
    }

    pub(crate) fn create_arrow_value(
        &mut self,
        arrow: &ArrowFunction,
        env: EnvRef,
        source: Rc<SourceFile>,
        lexical_this: Value,
    ) -> Value {
        let body = match &arrow.body {
            ArrowBody::Block(stmts) => FunctionBody::Block(stmts.clone()),
            ArrowBody::Expr(expr) => FunctionBody::Expr(expr.clone()),
        };
        let function = FunctionData {
            name: None,
            params: arrow.params.clone(),
            body,
            env,
            strict: arrow.strict,
            source,
            span: arrow.span,
            is_arrow: true,
            is_async: arrow.is_async,
            is_generator: false,
            lexical_this: Some(lexical_this),
            home_object: None,
            super_constructor: None,
        };
        let (obj, _) = self.make_function_object(function);
        Value::Object(obj)
    }

    /// Creates a function object and its `.prototype` object.
    pub(crate) fn make_function_object(&self, function: FunctionData) -> (ObjRef, ObjRef) {
        let prototype_prop = Rc::new(RefCell::new(Object::new(Some(
            self.intrinsics.object_proto.clone(),
        ))));
        let mut object = Object::new(Some(self.intrinsics.function_proto.clone()));
        object.class = "Function".to_string();
        let name = function.name.clone();
        let param_count = function.params.len();
        let is_arrow = function.is_arrow;
        object.kind = ObjectKind::Function(function);
        object.set_data("name", Value::string(name.unwrap_or_default()));
        object.define_property(
            "length",
            Property::data_with(Value::Number(param_count as f64), false, false, true),
        );
        if !is_arrow {
            object.define_property(
                "prototype",
                Property::data_with(Value::Object(prototype_prop.clone()), true, false, false),
            );
        }
        let object = Rc::new(RefCell::new(object));
        if !is_arrow {
            prototype_prop
                .borrow_mut()
                .set_data("constructor", Value::Object(object.clone()));
        }
        (object, prototype_prop)
    }

    pub(crate) fn make_native_function(&self, name: &str, length: usize, func: NativeFn) -> Value {
        Value::Object(make_native(
            name,
            length,
            Some(self.intrinsics.function_proto.clone()),
            func,
        ))
    }

    pub(crate) fn new_promise(&self) -> (ObjRef, Rc<RefCell<PromiseData>>) {
        let data = Rc::new(RefCell::new(PromiseData {
            status: PromiseStatus::Pending,
            reactions: Vec::new(),
            handled: false,
        }));
        let mut object = Object::new(Some(self.intrinsics.promise_proto.clone()));
        object.class = "Promise".to_string();
        object.kind = ObjectKind::Promise(data.clone());
        (Rc::new(RefCell::new(object)), data)
    }

    /// Invokes a generator function eagerly, collecting its yielded values.
    fn call_generator_function(
        &mut self,
        doc: &mut Document,
        function: FunctionData,
        callee_object: Option<ObjRef>,
        this: Value,
        args: &[Value],
    ) -> Result<Value, JsError> {
        self.yield_stack.push(Vec::new());
        let execution = self.invoke_user_function(doc, function, callee_object, this, args);
        let yields = self.yield_stack.pop().unwrap_or_default();
        let (return_value, error) = match execution {
            Ok(value) => (value, None),
            Err(error) => (Value::Undefined, Some(error)),
        };
        let state = Rc::new(RefCell::new(GeneratorState {
            yields,
            index: 0,
            done: false,
            return_value,
            error,
        }));
        let mut object = Object::new(Some(self.intrinsics.object_proto.clone()));
        object.class = "Generator".to_string();
        let next_state = state.clone();
        let next = self.make_native_function(
            "next",
            1,
            Rc::new(move |rt, _doc, _this, _args| {
                let mut borrow = next_state.borrow_mut();
                if borrow.done {
                    return Ok(iteration_result(rt, Value::Undefined, true));
                }
                if let Some(error) = borrow.error.take() {
                    borrow.done = true;
                    return Err(error);
                }
                if borrow.index < borrow.yields.len() {
                    let value = borrow.yields[borrow.index].clone();
                    borrow.index += 1;
                    return Ok(iteration_result(rt, value, false));
                }
                borrow.done = true;
                let value = borrow.return_value.clone();
                Ok(iteration_result(rt, value, true))
            }),
        );
        let return_state = state.clone();
        let return_fn = self.make_native_function(
            "return",
            1,
            Rc::new(move |rt, _doc, _this, args| {
                let mut borrow = return_state.borrow_mut();
                borrow.done = true;
                let value = args.first().cloned().unwrap_or(Value::Undefined);
                Ok(iteration_result(rt, value, true))
            }),
        );
        let throw_state = state;
        let throw_fn = self.make_native_function(
            "throw",
            1,
            Rc::new(move |rt, _doc, _this, args| {
                throw_state.borrow_mut().done = true;
                let value = args.first().cloned().unwrap_or(Value::Undefined);
                Err(rt.error_from_thrown(value))
            }),
        );
        object.set_data("next", next);
        object.set_data("return", return_fn);
        object.set_data("throw", throw_fn);
        Ok(Value::Object(Rc::new(RefCell::new(object))))
    }

    /// Invokes an async function and returns a Promise settled by its result.
    fn call_async_function(
        &mut self,
        doc: &mut Document,
        function: FunctionData,
        callee_object: Option<ObjRef>,
        this: Value,
        args: &[Value],
    ) -> Result<Value, JsError> {
        let (promise, data) = self.new_promise();
        let execution = self.invoke_user_function(doc, function, callee_object, this, args);
        match execution {
            Ok(value) => self.settle_with_value(&data, value),
            Err(error) => {
                if self.budget_exhausted {
                    return Err(error);
                }
                self.reject_promise(&data, error.value);
            }
        }
        Ok(Value::Object(promise))
    }

    /// Resolves an `await` operand, driving microtasks and timers until a
    /// pending Promise settles or no runnable work remains.
    pub(crate) fn await_value(
        &mut self,
        doc: &mut Document,
        value: Value,
    ) -> Result<Value, JsError> {
        let mut rounds = 0usize;
        loop {
            let data = match &value {
                Value::Object(object) => match &object.borrow().kind {
                    ObjectKind::Promise(data) => Some(data.clone()),
                    _ => None,
                },
                _ => None,
            };
            let Some(data) = data else {
                return Ok(value);
            };
            let status = data.borrow().status.clone();
            match status {
                PromiseStatus::Fulfilled(value) => return Ok(value),
                PromiseStatus::Rejected(reason) => return Err(self.error_from_thrown(reason)),
                PromiseStatus::Pending => {
                    rounds += 1;
                    if rounds > self.max_timer_tasks {
                        return Err(self.range_error("await exceeded its pending task limit"));
                    }
                    if !self.microtasks.is_empty() {
                        self.drain_microtasks(doc);
                        if self.budget_exhausted {
                            return Err(self.range_error("execution step limit exceeded"));
                        }
                        continue;
                    }
                    let next_due = self
                        .timers
                        .iter()
                        .filter(|timer| !timer.cancelled)
                        .map(|timer| timer.due_ms)
                        .fold(None, |current: Option<f64>, due| {
                            Some(current.map_or(due, |value| value.min(due)))
                        });
                    if let Some(due) = next_due {
                        let delta = (due - self.now_ms).max(0.0);
                        self.advance_time(doc, delta);
                        if self.budget_exhausted {
                            return Err(self.range_error("execution step limit exceeded"));
                        }
                        continue;
                    }
                    return Err(
                        self.type_error("await on a pending Promise with no runnable tasks")
                    );
                }
            }
        }
    }

    /// Calls a callable value.
    pub(crate) fn call_value(
        &mut self,
        doc: &mut Document,
        callee: &Value,
        this: Value,
        args: &[Value],
    ) -> Result<Value, JsError> {
        let Value::Object(object) = callee else {
            return Err(self.type_error("value is not a function"));
        };
        let proxy = match &object.borrow().kind {
            ObjectKind::Proxy { target, handler } => Some((target.clone(), handler.clone())),
            _ => None,
        };
        if let Some((target, handler)) = proxy {
            let trap = self.get_property(doc, &Value::Object(handler.clone()), "apply")?;
            if trap.is_callable() {
                let arg_array = self.new_array_value(args.to_vec());
                return self.call_value(
                    doc,
                    &trap,
                    Value::Object(handler),
                    &[Value::Object(target), this, arg_array],
                );
            }
            return self.call_value(doc, &Value::Object(target), this, args);
        }
        enum Callable {
            Native(crate::value::NativeFunction),
            Function(FunctionData),
            Bound(BoundData),
            None,
        }
        let callable = {
            let borrow = object.borrow();
            match &borrow.kind {
                ObjectKind::Native(native) => Callable::Native(native.clone()),
                ObjectKind::Function(function) => Callable::Function(function.clone()),
                ObjectKind::Bound(bound) => Callable::Bound(bound.clone()),
                _ => Callable::None,
            }
        };
        match callable {
            Callable::Native(native) => (native.func)(self, doc, this, args),
            Callable::Function(function) => {
                if function.is_generator {
                    self.call_generator_function(doc, function, Some(object.clone()), this, args)
                } else if function.is_async {
                    self.call_async_function(doc, function, Some(object.clone()), this, args)
                } else {
                    self.invoke_user_function(doc, function, Some(object.clone()), this, args)
                }
            }
            Callable::Bound(bound) => {
                let mut combined = bound.args.clone();
                combined.extend_from_slice(args);
                self.call_value(doc, &bound.target, bound.this.clone(), &combined)
            }
            Callable::None => Err(self.type_error("value is not a function")),
        }
    }

    pub(crate) fn invoke_user_function(
        &mut self,
        doc: &mut Document,
        function: FunctionData,
        callee_object: Option<ObjRef>,
        this: Value,
        args: &[Value],
    ) -> Result<Value, JsError> {
        if self.call_stack.len() >= self.max_call_depth {
            return Err(self.range_error("Maximum call stack size exceeded"));
        }
        let this_binding = if function.is_arrow {
            function.lexical_this.clone().unwrap_or(Value::Undefined)
        } else if function.strict {
            this
        } else if this.is_nullish() {
            Value::Object(self.global.clone())
        } else {
            this
        };
        let name = function.name.clone();
        let source = function.source.clone();
        let def_span = function.span;
        self.push_frame(
            name.clone(),
            source,
            def_span,
            this_binding,
            function.strict,
        );
        if let Some(frame) = self.call_stack.last_mut() {
            frame.home_object = function.home_object.clone();
            frame.super_constructor = function.super_constructor.clone();
        }
        let saved_env = self.env.clone();
        let env = Env::function(function.env.clone());
        self.env = env.clone();
        let result = (|| -> Result<Value, JsError> {
            if !function.is_arrow {
                let arguments = self.new_array_value(args.to_vec());
                self.declare_lexical(&env, "arguments", arguments, true);
            }
            if let (Some(fname), Some(callee)) = (&function.name, &callee_object)
                && !env.borrow().bindings.contains_key(fname)
            {
                self.declare_lexical(&env, fname, Value::Object(callee.clone()), true);
            }
            for (index, param) in function.params.iter().enumerate() {
                if let Pattern::Rest { target, .. } = &param.pattern {
                    let rest = args.get(index..).unwrap_or(&[]).to_vec();
                    let value = self.new_array_value(rest);
                    self.bind_pattern_lexical(doc, target, value, &env, true)?;
                    break;
                }
                let mut value = args.get(index).cloned().unwrap_or(Value::Undefined);
                if value.is_undefined()
                    && let Some(default) = &param.default
                {
                    value = self.eval_expr(doc, default)?;
                }
                self.bind_pattern_lexical(doc, &param.pattern, value, &env, true)?;
            }
            match &function.body {
                FunctionBody::Block(body) => {
                    self.hoist_block(doc, body, &env)?;
                    match self.exec_statements(doc, body)? {
                        Control::Return(value) => Ok(value),
                        _ => Ok(Value::Undefined),
                    }
                }
                FunctionBody::Expr(expr) => self.eval_expr(doc, expr),
            }
        })();
        self.env = saved_env;
        self.pop_frame();
        result
    }

    /// Constructs an object with `new`.
    pub(crate) fn construct_value(
        &mut self,
        doc: &mut Document,
        callee: &Value,
        args: &[Value],
    ) -> Result<Value, JsError> {
        let Value::Object(object) = callee else {
            return Err(self.type_error("value is not a constructor"));
        };
        let proxy = match &object.borrow().kind {
            ObjectKind::Proxy { target, handler } => Some((target.clone(), handler.clone())),
            _ => None,
        };
        if let Some((target, handler)) = proxy {
            let trap = self.get_property(doc, &Value::Object(handler.clone()), "construct")?;
            if trap.is_callable() {
                let arg_array = self.new_array_value(args.to_vec());
                let result = self.call_value(
                    doc,
                    &trap,
                    Value::Object(handler),
                    &[
                        Value::Object(target),
                        arg_array,
                        Value::Object(object.clone()),
                    ],
                )?;
                if !result.is_object() {
                    return Err(self.type_error("proxy 'construct' trap must return an object"));
                }
                return Ok(result);
            }
            return self.construct_value(doc, &Value::Object(target), args);
        }
        let bound = match &object.borrow().kind {
            ObjectKind::Bound(bound) => Some(bound.clone()),
            _ => None,
        };
        if let Some(bound) = bound {
            let mut combined = bound.args.clone();
            combined.extend_from_slice(args);
            return self.construct_value(doc, &bound.target, &combined);
        }
        enum Callable {
            Native(crate::value::NativeFunction),
            Function(FunctionData),
            None,
        }
        let callable = {
            let borrow = object.borrow();
            match &borrow.kind {
                ObjectKind::Native(native) => Callable::Native(native.clone()),
                ObjectKind::Function(function) => {
                    if function.is_arrow {
                        Callable::None
                    } else {
                        Callable::Function(function.clone())
                    }
                }
                _ => Callable::None,
            }
        };
        match callable {
            Callable::Native(native) => {
                let proto = self
                    .get_property(doc, callee, "prototype")
                    .ok()
                    .and_then(|value| value.as_object().cloned())
                    .unwrap_or_else(|| self.intrinsics.object_proto.clone());
                let this = self.new_object_with_proto(Some(proto));
                let this_value = Value::Object(this.clone());
                let result = (native.func)(self, doc, this_value.clone(), args)?;
                if result.is_object() {
                    Ok(result)
                } else {
                    Ok(this_value)
                }
            }
            Callable::Function(function) => {
                let proto = self
                    .get_property(doc, callee, "prototype")
                    .ok()
                    .and_then(|value| value.as_object().cloned())
                    .unwrap_or_else(|| self.intrinsics.object_proto.clone());
                let this = self.new_object_with_proto(Some(proto));
                let this_value = Value::Object(this.clone());
                let result = self.invoke_user_function(
                    doc,
                    function,
                    Some(object.clone()),
                    this_value.clone(),
                    args,
                )?;
                if result.is_object() {
                    Ok(result)
                } else {
                    Ok(this_value)
                }
            }
            Callable::None => Err(self.type_error("value is not a constructor")),
        }
    }
}

struct GeneratorState {
    yields: Vec<Value>,
    index: usize,
    done: bool,
    return_value: Value,
    error: Option<JsError>,
}

fn iteration_result(rt: &Runtime, value: Value, done: bool) -> Value {
    let mut object = Object::new(Some(rt.intrinsics.object_proto.clone()));
    object.set_data("value", value);
    object.set_data("done", Value::Bool(done));
    Value::Object(Rc::new(RefCell::new(object)))
}

fn own_data_string(object: &Object, key: &str) -> Option<String> {
    match &object.own_property(key)?.kind {
        PropertyKind::Data { value, .. } => match value {
            Value::String(text) => Some(text.to_string()),
            Value::Number(number) => Some(crate::value::number_to_string(*number)),
            Value::Bool(value) => Some(value.to_string()),
            Value::Null => Some("null".to_string()),
            Value::Undefined => Some("undefined".to_string()),
            Value::Object(obj) => match obj.borrow().kind {
                ObjectKind::BigInt(value) => Some(value.to_string()),
                _ => None,
            },
        },
        PropertyKind::Accessor { .. } => None,
    }
}

fn format_value_preview(value: &Value) -> String {
    match value {
        Value::String(text) => format!("'{text}'"),
        Value::Undefined => "undefined".to_string(),
        Value::Null => "null".to_string(),
        Value::Bool(value) => value.to_string(),
        Value::Number(value) => crate::value::number_to_string(*value),
        Value::Object(obj) => {
            let borrow = obj.borrow();
            if let ObjectKind::BigInt(value) = borrow.kind {
                return format!("{value}n");
            }
            if let ObjectKind::Array { length } = borrow.kind {
                return format!("[Array({length})]");
            }
            if borrow.class == "Function" {
                return "[Function]".to_string();
            }
            "[Object]".to_string()
        }
    }
}

fn parse_array_index(key: &str) -> Option<u32> {
    if key.is_empty() || key.len() > 10 {
        return None;
    }
    if !key.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    if key.len() > 1 && key.starts_with('0') {
        return None;
    }
    let index: u32 = key.parse().ok()?;
    if index == u32::MAX {
        return None;
    }
    Some(index)
}
