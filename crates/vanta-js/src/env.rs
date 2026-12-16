//! Lexical environments for the interpreter.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::value::{ObjRef, Value};

/// A variable binding.
#[derive(Clone)]
pub struct Binding {
    /// Current value.
    pub value: Value,
    /// False for `const`.
    pub mutable: bool,
    /// False during the temporal dead zone.
    pub initialized: bool,
}

/// A lexical environment.
pub struct Env {
    /// Parent environment.
    pub parent: Option<EnvRef>,
    /// Bindings declared in this environment.
    pub bindings: HashMap<String, Binding>,
    /// True for function environments (`var` target) and the global env.
    pub is_function: bool,
    /// True for the global environment.
    pub is_global: bool,
    /// Global object backing for global `var`/function declarations and
    /// implicit sloppy assignments.
    pub global: Option<ObjRef>,
}

/// Shared environment reference.
pub type EnvRef = Rc<RefCell<Env>>;

impl Env {
    /// Creates an environment.
    #[must_use]
    pub fn new(parent: Option<EnvRef>, is_function: bool, is_global: bool) -> EnvRef {
        Rc::new(RefCell::new(Self {
            parent,
            bindings: HashMap::new(),
            is_function,
            is_global,
            global: None,
        }))
    }

    /// Creates a block environment.
    #[must_use]
    pub fn block(parent: EnvRef) -> EnvRef {
        Self::new(Some(parent), false, false)
    }

    /// Creates a function environment.
    #[must_use]
    pub fn function(parent: EnvRef) -> EnvRef {
        Self::new(Some(parent), true, false)
    }

    /// Creates the global environment backed by the global object.
    #[must_use]
    pub fn global(global: ObjRef) -> EnvRef {
        let env = Self::new(None, true, true);
        env.borrow_mut().global = Some(global);
        env
    }
}
