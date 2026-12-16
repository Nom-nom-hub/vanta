//! Tree-walking interpreter: statements, expressions, operators, and conversions.

use std::rc::Rc;

use vanta_dom::Document;

use crate::ast::*;
use crate::env::{Binding, Env, EnvRef};
use crate::error::JsError;
use crate::parser::parse_script;
use crate::runtime::{Control, Runtime};
use crate::source::{SourceFile, Span};
use crate::value::{ObjRef, Object, ObjectKind, Property, PropertyKind, Value};

/// Hint for `ToPrimitive`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ToPrimitiveHint {
    Default,
    String,
}

pub(crate) enum Reference {
    Binding { env: EnvRef, name: String },
    Global { name: String },
    Property { base: Value, key: String },
    Unresolved(String),
}

impl Runtime {
    /// Parses and runs a script, then drains microtasks.
    ///
    /// Returns the script completion value, or the syntax/runtime error. Errors
    /// thrown by microtasks are recorded in [`Runtime::uncaught_errors`].
    ///
    /// # Errors
    /// Returns a `JsError` when parsing fails or the script throws an
    /// uncaught exception.
    pub fn run_script(
        &mut self,
        doc: &mut Document,
        source_text: &str,
        origin: &str,
    ) -> Result<Value, JsError> {
        let source = Rc::new(SourceFile::new(origin, source_text));
        let program = match parse_script(&source) {
            Ok(program) => program,
            Err(error) => {
                let message = format!(
                    "{} ({}:{}:{})",
                    error.message, error.source, error.line, error.column
                );
                let object =
                    self.new_error_object(crate::runtime::ErrorKind::SyntaxError, &error.message);
                return Err(JsError::new(
                    Value::Object(object),
                    format!("SyntaxError: {message}"),
                    Vec::new(),
                ));
            }
        };
        self.reset_step_budget();
        let global_env = self.global_env.clone();
        let saved_env = self.env.clone();
        self.env = global_env.clone();
        self.push_frame(
            None,
            source.clone(),
            Span::new(0, source.text().len()),
            Value::Object(self.global.clone()),
            program.strict,
        );
        let result = (|| -> Result<Value, JsError> {
            self.hoist_block(doc, &program.body, &global_env)?;
            match self.exec_statements(doc, &program.body)? {
                Control::Normal(value) | Control::Return(value) => Ok(value),
                Control::Break(_) | Control::Continue(_) => Ok(Value::Undefined),
            }
        })();
        self.pop_frame();
        self.env = saved_env;
        if !self.budget_exhausted {
            self.drain_microtasks(doc);
        }
        result
    }

    /// Hoists `var` declarations and function declarations into `env`.
    pub(crate) fn hoist_block(
        &mut self,
        _doc: &mut Document,
        stmts: &[Stmt],
        env: &EnvRef,
    ) -> Result<(), JsError> {
        let saved_env = self.env.clone();
        self.env = env.clone();
        let mut var_names = Vec::new();
        for stmt in stmts {
            collect_var_names(stmt, &mut var_names);
        }
        for name in var_names {
            self.declare_var(&name, None);
        }
        for stmt in stmts {
            if let StmtKind::Function(function) = &stmt.kind {
                let source = self
                    .current_source()
                    .unwrap_or_else(|| Rc::new(SourceFile::new("<script>", "")));
                let value = self.create_function_value(function, env.clone(), source);
                if let Some(name) = &function.name {
                    self.declare_hoisted_function(env, name, value);
                }
            }
        }
        self.env = saved_env;
        Ok(())
    }

    fn declare_hoisted_function(&mut self, env: &EnvRef, name: &str, value: Value) {
        env.borrow_mut().bindings.insert(
            name.to_string(),
            Binding {
                value: value.clone(),
                mutable: true,
                initialized: true,
            },
        );
        let global = {
            let borrow = env.borrow();
            if borrow.is_global {
                borrow.global.clone()
            } else {
                None
            }
        };
        if let Some(global) = global {
            global.borrow_mut().set_data(name.to_string(), value);
        }
    }

    pub(crate) fn exec_statements(
        &mut self,
        doc: &mut Document,
        stmts: &[Stmt],
    ) -> Result<Control, JsError> {
        let mut last = Value::Undefined;
        for stmt in stmts {
            match self.exec_stmt(doc, stmt)? {
                Control::Normal(value) => last = value,
                other => return Ok(other),
            }
        }
        Ok(Control::Normal(last))
    }

    fn exec_block(&mut self, doc: &mut Document, stmts: &[Stmt]) -> Result<Control, JsError> {
        let saved_env = self.env.clone();
        let block_env = Env::block(saved_env.clone());
        self.env = block_env.clone();
        let result = (|| -> Result<Control, JsError> {
            self.hoist_block(doc, stmts, &block_env)?;
            self.exec_statements(doc, stmts)
        })();
        self.env = saved_env;
        result
    }

    pub(crate) fn exec_stmt(
        &mut self,
        doc: &mut Document,
        stmt: &Stmt,
    ) -> Result<Control, JsError> {
        self.consume_step()?;
        self.set_span(stmt.span);
        match &stmt.kind {
            StmtKind::Empty | StmtKind::Debugger => Ok(Control::Normal(Value::Undefined)),
            StmtKind::Expr(expr) => {
                let value = self.eval_expr(doc, expr)?;
                Ok(Control::Normal(value))
            }
            StmtKind::Block(stmts) => self.exec_block(doc, stmts),
            StmtKind::VarDecl { kind, decls } => {
                self.exec_var_decl(doc, *kind, decls)?;
                Ok(Control::Normal(Value::Undefined))
            }
            StmtKind::Function(_) => Ok(Control::Normal(Value::Undefined)),
            StmtKind::If {
                test,
                consequent,
                alternate,
            } => {
                let condition = self.eval_expr(doc, test)?;
                if condition.truthy() {
                    self.exec_stmt(doc, consequent)
                } else if let Some(alternate) = alternate {
                    self.exec_stmt(doc, alternate)
                } else {
                    Ok(Control::Normal(Value::Undefined))
                }
            }
            StmtKind::While { test, body } => self.exec_while(doc, test, body, None),
            StmtKind::DoWhile { body, test } => self.exec_do_while(doc, body, test, None),
            StmtKind::For {
                init,
                test,
                update,
                body,
            } => self.exec_for(
                doc,
                init.as_ref(),
                test.as_ref(),
                update.as_ref(),
                body,
                None,
            ),
            StmtKind::ForOf {
                kind,
                target,
                iterable,
                body,
            } => self.exec_for_of(doc, *kind, target, iterable, body, None),
            StmtKind::ForIn {
                kind,
                target,
                object,
                body,
            } => self.exec_for_in(doc, *kind, target, object, body, None),
            StmtKind::Class(class) => {
                let value = self.eval_class(doc, class)?;
                if let Some(name) = &class.name {
                    self.declare_lexical(&self.env.clone(), name, value, true);
                }
                Ok(Control::Normal(Value::Undefined))
            }
            StmtKind::Break(label) => Ok(Control::Break(label.clone())),
            StmtKind::Continue(label) => Ok(Control::Continue(label.clone())),
            StmtKind::Return(argument) => {
                let value = match argument {
                    Some(expr) => self.eval_expr(doc, expr)?,
                    None => Value::Undefined,
                };
                Ok(Control::Return(value))
            }
            StmtKind::Throw(expr) => {
                let value = self.eval_expr(doc, expr)?;
                self.set_span(expr.span);
                Err(self.error_from_thrown(value))
            }
            StmtKind::Try {
                block,
                catch,
                finally,
            } => self.exec_try(doc, block, catch.as_ref(), finally.as_deref()),
            StmtKind::Switch {
                discriminant,
                cases,
            } => self.exec_switch(doc, discriminant, cases),
            StmtKind::Labeled { label, body } => {
                if matches!(
                    body.kind,
                    StmtKind::While { .. }
                        | StmtKind::DoWhile { .. }
                        | StmtKind::For { .. }
                        | StmtKind::ForOf { .. }
                        | StmtKind::ForIn { .. }
                ) {
                    self.exec_labeled_loop(doc, label, body)
                } else {
                    match self.exec_stmt(doc, body)? {
                        Control::Break(Some(target)) if &target == label => {
                            Ok(Control::Normal(Value::Undefined))
                        }
                        other => Ok(other),
                    }
                }
            }
        }
    }

    fn exec_labeled_loop(
        &mut self,
        doc: &mut Document,
        label: &str,
        body: &Stmt,
    ) -> Result<Control, JsError> {
        let result = match &body.kind {
            StmtKind::While { test, body } => self.exec_while(doc, test, body, Some(label)),
            StmtKind::DoWhile { body, test } => self.exec_do_while(doc, body, test, Some(label)),
            StmtKind::For {
                init,
                test,
                update,
                body,
            } => self.exec_for(
                doc,
                init.as_ref(),
                test.as_ref(),
                update.as_ref(),
                body,
                Some(label),
            ),
            StmtKind::ForOf {
                kind,
                target,
                iterable,
                body,
            } => self.exec_for_of(doc, *kind, target, iterable, body, Some(label)),
            StmtKind::ForIn {
                kind,
                target,
                object,
                body,
            } => self.exec_for_in(doc, *kind, target, object, body, Some(label)),
            _ => self.exec_stmt(doc, body),
        };
        match result? {
            Control::Break(Some(target)) if target == label => {
                Ok(Control::Normal(Value::Undefined))
            }
            other => Ok(other),
        }
    }

    fn exec_var_decl(
        &mut self,
        doc: &mut Document,
        kind: VarKind,
        decls: &[VarDeclarator],
    ) -> Result<(), JsError> {
        match kind {
            VarKind::Var => {
                for declarator in decls {
                    let value = match &declarator.init {
                        Some(init) => self.eval_expr(doc, init)?,
                        None => Value::Undefined,
                    };
                    self.bind_pattern_var(doc, &declarator.pattern, value)?;
                }
            }
            VarKind::Let | VarKind::Const => {
                let mutable = kind == VarKind::Let;
                for declarator in decls {
                    for name in pattern_names(&declarator.pattern) {
                        self.env.borrow_mut().bindings.insert(
                            name,
                            Binding {
                                value: Value::Undefined,
                                mutable,
                                initialized: false,
                            },
                        );
                    }
                }
                for declarator in decls {
                    let value = match &declarator.init {
                        Some(init) => self.eval_expr(doc, init)?,
                        None => Value::Undefined,
                    };
                    let env = self.env.clone();
                    self.bind_pattern_lexical(doc, &declarator.pattern, value, &env, mutable)?;
                }
            }
        }
        Ok(())
    }

    pub(crate) fn bind_pattern_var(
        &mut self,
        doc: &mut Document,
        pattern: &Pattern,
        value: Value,
    ) -> Result<(), JsError> {
        match pattern {
            Pattern::Ident { name, .. } => {
                self.declare_var(name, Some(value));
                Ok(())
            }
            Pattern::Default {
                target, default, ..
            } => {
                let value = if value.is_undefined() {
                    self.eval_expr(doc, default)?
                } else {
                    value
                };
                self.bind_pattern_var(doc, target, value)
            }
            Pattern::Rest { target, .. } => self.bind_pattern_var(doc, target, value),
            Pattern::Array { elements, .. } => {
                let items = self.iterable_values(doc, &value)?;
                for (index, element) in elements.iter().enumerate() {
                    let Some(element) = element else {
                        continue;
                    };
                    if let Pattern::Rest { target, .. } = element {
                        let rest = items.get(index..).unwrap_or(&[]).to_vec();
                        let rest_value = self.new_array_value(rest);
                        self.bind_pattern_var(doc, target, rest_value)?;
                        break;
                    }
                    let item = items.get(index).cloned().unwrap_or(Value::Undefined);
                    self.bind_pattern_var(doc, element, item)?;
                }
                Ok(())
            }
            Pattern::Object { properties, .. } => {
                let mut excluded = Vec::new();
                for property in properties {
                    match property {
                        PatternProperty::Key {
                            key,
                            computed,
                            pattern,
                            ..
                        } => {
                            let key = if let Some(expr) = computed {
                                let key_value = self.eval_expr(doc, expr)?;
                                self.js_to_string(doc, &key_value)?
                            } else {
                                key.clone()
                            };
                            excluded.push(key.clone());
                            let item = self.get_property(doc, &value, &key)?;
                            self.bind_pattern_var(doc, pattern, item)?;
                        }
                        PatternProperty::Rest { pattern, .. } => {
                            let rest = self.object_rest(doc, &value, &excluded)?;
                            self.bind_pattern_var(doc, pattern, rest)?;
                        }
                    }
                }
                Ok(())
            }
        }
    }

    pub(crate) fn bind_pattern_lexical(
        &mut self,
        doc: &mut Document,
        pattern: &Pattern,
        value: Value,
        env: &EnvRef,
        mutable: bool,
    ) -> Result<(), JsError> {
        match pattern {
            Pattern::Ident { name, .. } => {
                env.borrow_mut().bindings.insert(
                    name.clone(),
                    Binding {
                        value,
                        mutable,
                        initialized: true,
                    },
                );
                Ok(())
            }
            Pattern::Default {
                target, default, ..
            } => {
                let value = if value.is_undefined() {
                    self.eval_expr(doc, default)?
                } else {
                    value
                };
                self.bind_pattern_lexical(doc, target, value, env, mutable)
            }
            Pattern::Rest { target, .. } => {
                self.bind_pattern_lexical(doc, target, value, env, mutable)
            }
            Pattern::Array { elements, .. } => {
                let items = self.iterable_values(doc, &value)?;
                for (index, element) in elements.iter().enumerate() {
                    let Some(element) = element else {
                        continue;
                    };
                    if let Pattern::Rest { target, .. } = element {
                        let rest = items.get(index..).unwrap_or(&[]).to_vec();
                        let rest_value = self.new_array_value(rest);
                        self.bind_pattern_lexical(doc, target, rest_value, env, mutable)?;
                        break;
                    }
                    let item = items.get(index).cloned().unwrap_or(Value::Undefined);
                    self.bind_pattern_lexical(doc, element, item, env, mutable)?;
                }
                Ok(())
            }
            Pattern::Object { properties, .. } => {
                let mut excluded = Vec::new();
                for property in properties {
                    match property {
                        PatternProperty::Key {
                            key,
                            computed,
                            pattern,
                            ..
                        } => {
                            let key = if let Some(expr) = computed {
                                let key_value = self.eval_expr(doc, expr)?;
                                self.js_to_string(doc, &key_value)?
                            } else {
                                key.clone()
                            };
                            excluded.push(key.clone());
                            let item = self.get_property(doc, &value, &key)?;
                            self.bind_pattern_lexical(doc, pattern, item, env, mutable)?;
                        }
                        PatternProperty::Rest { pattern, .. } => {
                            let rest = self.object_rest(doc, &value, &excluded)?;
                            self.bind_pattern_lexical(doc, pattern, rest, env, mutable)?;
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn assign_pattern(
        &mut self,
        doc: &mut Document,
        pattern: &Pattern,
        value: Value,
    ) -> Result<(), JsError> {
        match pattern {
            Pattern::Ident { name, span } => {
                let expr = Expr {
                    kind: ExprKind::Ident(name.clone()),
                    span: *span,
                };
                let reference = self.eval_reference(doc, &expr)?;
                let strict = self.current_strict();
                self.set_reference(doc, &reference, value, strict)
            }
            Pattern::Default {
                target, default, ..
            } => {
                let value = if value.is_undefined() {
                    self.eval_expr(doc, default)?
                } else {
                    value
                };
                self.assign_pattern(doc, target, value)
            }
            Pattern::Rest { target, .. } => self.assign_pattern(doc, target, value),
            Pattern::Array { elements, .. } => {
                let items = self.iterable_values(doc, &value)?;
                for (index, element) in elements.iter().enumerate() {
                    let Some(element) = element else {
                        continue;
                    };
                    if let Pattern::Rest { target, .. } = element {
                        let rest = items.get(index..).unwrap_or(&[]).to_vec();
                        let rest_value = self.new_array_value(rest);
                        self.assign_pattern(doc, target, rest_value)?;
                        break;
                    }
                    let item = items.get(index).cloned().unwrap_or(Value::Undefined);
                    self.assign_pattern(doc, element, item)?;
                }
                Ok(())
            }
            Pattern::Object { properties, .. } => {
                let mut excluded = Vec::new();
                for property in properties {
                    match property {
                        PatternProperty::Key {
                            key,
                            computed,
                            pattern,
                            ..
                        } => {
                            let key = if let Some(expr) = computed {
                                let key_value = self.eval_expr(doc, expr)?;
                                self.js_to_string(doc, &key_value)?
                            } else {
                                key.clone()
                            };
                            excluded.push(key.clone());
                            let item = self.get_property(doc, &value, &key)?;
                            self.assign_pattern(doc, pattern, item)?;
                        }
                        PatternProperty::Rest { pattern, .. } => {
                            let rest = self.object_rest(doc, &value, &excluded)?;
                            self.assign_pattern(doc, pattern, rest)?;
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn object_rest(
        &mut self,
        doc: &mut Document,
        value: &Value,
        excluded: &[String],
    ) -> Result<Value, JsError> {
        let object = self.new_object();
        let keys: Vec<String> = match value {
            Value::Object(source) => source
                .borrow()
                .properties
                .iter()
                .filter(|(name, property)| property.enumerable && !excluded.contains(name))
                .map(|(name, _)| name.clone())
                .collect(),
            Value::String(text) => (0..text.chars().count())
                .map(|index| index.to_string())
                .filter(|name| !excluded.contains(name))
                .collect(),
            Value::Null | Value::Undefined => {
                return Err(self.type_error("Cannot destructure null or undefined"));
            }
            _ => Vec::new(),
        };
        for key in keys {
            let item = self.get_property(doc, value, &key)?;
            object.borrow_mut().set_data(key, item);
        }
        Ok(Value::Object(object))
    }

    fn loop_flow(
        &self,
        control: Control,
        loop_label: Option<&str>,
    ) -> Result<Option<Control>, JsError> {
        match control {
            Control::Normal(_) => Ok(None),
            Control::Break(None) => Ok(Some(Control::Normal(Value::Undefined))),
            Control::Break(Some(label)) if loop_label == Some(label.as_str()) => {
                Ok(Some(Control::Normal(Value::Undefined)))
            }
            Control::Continue(None) => Ok(Some(Control::Continue(None))),
            Control::Continue(Some(label)) if loop_label == Some(label.as_str()) => {
                Ok(Some(Control::Continue(None)))
            }
            other => Ok(Some(other)),
        }
    }

    fn exec_while(
        &mut self,
        doc: &mut Document,
        test: &Expr,
        body: &Stmt,
        label: Option<&str>,
    ) -> Result<Control, JsError> {
        loop {
            self.consume_step()?;
            let condition = self.eval_expr(doc, test)?;
            if !condition.truthy() {
                break;
            }
            let flow = self.exec_stmt(doc, body)?;
            match self.loop_flow(flow, label)? {
                None => {}
                Some(Control::Continue(None)) => continue,
                Some(other) => return Ok(other),
            }
        }
        Ok(Control::Normal(Value::Undefined))
    }

    fn exec_do_while(
        &mut self,
        doc: &mut Document,
        body: &Stmt,
        test: &Expr,
        label: Option<&str>,
    ) -> Result<Control, JsError> {
        loop {
            self.consume_step()?;
            let flow = self.exec_stmt(doc, body)?;
            match self.loop_flow(flow, label)? {
                None => {}
                Some(Control::Continue(None)) => {}
                Some(other) => return Ok(other),
            }
            let condition = self.eval_expr(doc, test)?;
            if !condition.truthy() {
                break;
            }
        }
        Ok(Control::Normal(Value::Undefined))
    }

    fn exec_for(
        &mut self,
        doc: &mut Document,
        init: Option<&ForInit>,
        test: Option<&Expr>,
        update: Option<&Expr>,
        body: &Stmt,
        label: Option<&str>,
    ) -> Result<Control, JsError> {
        let saved_env = self.env.clone();
        let mut lexical_names: Vec<String> = Vec::new();
        let mut lexical_mutable = true;
        let mut per_iteration = false;
        let mut current_env = saved_env.clone();
        if let Some(init) = init {
            match init {
                ForInit::Expr(expr) => {
                    self.eval_expr(doc, expr)?;
                }
                ForInit::Var { kind, decls } => {
                    if *kind == VarKind::Var {
                        self.exec_var_decl(doc, VarKind::Var, decls)?;
                    } else {
                        per_iteration = true;
                        lexical_mutable = *kind == VarKind::Let;
                        let loop_env = Env::block(saved_env.clone());
                        self.env = loop_env.clone();
                        for declarator in decls {
                            for name in pattern_names(&declarator.pattern) {
                                lexical_names.push(name.clone());
                                self.env.borrow_mut().bindings.insert(
                                    name,
                                    Binding {
                                        value: Value::Undefined,
                                        mutable: lexical_mutable,
                                        initialized: false,
                                    },
                                );
                            }
                        }
                        for declarator in decls {
                            let value = match &declarator.init {
                                Some(expr) => self.eval_expr(doc, expr)?,
                                None => Value::Undefined,
                            };
                            let env = self.env.clone();
                            self.bind_pattern_lexical(
                                doc,
                                &declarator.pattern,
                                value,
                                &env,
                                lexical_mutable,
                            )?;
                        }
                        current_env = loop_env;
                    }
                }
            }
        }
        self.env = current_env.clone();
        let result = (|| -> Result<Control, JsError> {
            loop {
                self.consume_step()?;
                if let Some(test) = test {
                    let condition = self.eval_expr(doc, test)?;
                    if !condition.truthy() {
                        break;
                    }
                }
                let flow = self.exec_stmt(doc, body)?;
                match self.loop_flow(flow, label)? {
                    None => {}
                    Some(Control::Continue(None)) => {}
                    Some(other) => return Ok(other),
                }
                if per_iteration {
                    let next = Env::block(saved_env.clone());
                    {
                        let old = current_env.borrow();
                        let mut new_borrow = next.borrow_mut();
                        for name in &lexical_names {
                            if let Some(binding) = old.bindings.get(name) {
                                new_borrow.bindings.insert(
                                    name.clone(),
                                    Binding {
                                        value: binding.value.clone(),
                                        mutable: lexical_mutable,
                                        initialized: true,
                                    },
                                );
                            }
                        }
                    }
                    current_env = next;
                    self.env = current_env.clone();
                }
                if let Some(update) = update {
                    self.eval_expr(doc, update)?;
                }
            }
            Ok(Control::Normal(Value::Undefined))
        })();
        self.env = saved_env;
        result
    }

    fn exec_for_of(
        &mut self,
        doc: &mut Document,
        kind: Option<VarKind>,
        target: &ForOfTarget,
        iterable: &Expr,
        body: &Stmt,
        label: Option<&str>,
    ) -> Result<Control, JsError> {
        let value = self.eval_expr(doc, iterable)?;
        let items = self.iterable_values(doc, &value)?;
        let saved_env = self.env.clone();
        let result = (|| -> Result<Control, JsError> {
            for item in items {
                self.consume_step()?;
                let iteration_env = match kind {
                    Some(VarKind::Let) | Some(VarKind::Const) => {
                        let env = Env::block(saved_env.clone());
                        self.env = env.clone();
                        match target {
                            ForOfTarget::Name { name, .. } => {
                                env.borrow_mut().bindings.insert(
                                    name.clone(),
                                    Binding {
                                        value: item.clone(),
                                        mutable: kind == Some(VarKind::Let),
                                        initialized: true,
                                    },
                                );
                            }
                            ForOfTarget::Pattern(pattern) => {
                                self.bind_pattern_lexical(
                                    doc,
                                    pattern,
                                    item.clone(),
                                    &env,
                                    kind == Some(VarKind::Let),
                                )?;
                            }
                            ForOfTarget::Expr(_) => {}
                        }
                        Some(env)
                    }
                    Some(VarKind::Var) => {
                        match target {
                            ForOfTarget::Name { name, .. } => {
                                self.declare_var(name, Some(item.clone()));
                            }
                            ForOfTarget::Pattern(pattern) => {
                                self.bind_pattern_var(doc, pattern, item.clone())?;
                            }
                            ForOfTarget::Expr(_) => {}
                        }
                        None
                    }
                    None => {
                        match target {
                            ForOfTarget::Name { name, .. } => {
                                let expr = Expr {
                                    kind: ExprKind::Ident(name.clone()),
                                    span: Span::default(),
                                };
                                let reference = self.eval_reference(doc, &expr)?;
                                let strict = self.current_strict();
                                self.set_reference(doc, &reference, item.clone(), strict)?;
                            }
                            ForOfTarget::Pattern(pattern) => {
                                self.assign_pattern(doc, pattern, item.clone())?;
                            }
                            ForOfTarget::Expr(expr) => {
                                let reference = self.eval_reference(doc, expr)?;
                                let strict = self.current_strict();
                                self.set_reference(doc, &reference, item.clone(), strict)?;
                            }
                        }
                        None
                    }
                };
                let statement_control = self.exec_stmt(doc, body)?;
                let flow = self.loop_flow(statement_control, label)?;
                if let Some(env) = iteration_env {
                    self.env = saved_env.clone();
                    drop(env);
                }
                match flow {
                    None => {}
                    Some(Control::Continue(None)) => continue,
                    Some(other) => return Ok(other),
                }
            }
            Ok(Control::Normal(Value::Undefined))
        })();
        self.env = saved_env;
        result
    }

    fn exec_for_in(
        &mut self,
        doc: &mut Document,
        kind: Option<VarKind>,
        target: &ForInTarget,
        object: &Expr,
        body: &Stmt,
        label: Option<&str>,
    ) -> Result<Control, JsError> {
        let value = self.eval_expr(doc, object)?;
        let keys: Vec<String> = match &value {
            Value::Object(obj) => {
                let borrow = obj.borrow();
                let mut keys: Vec<String> = borrow
                    .properties
                    .iter()
                    .filter(|(_, property)| property.enumerable)
                    .map(|(name, _)| name.clone())
                    .collect();
                if let ObjectKind::Array { length } = borrow.kind {
                    let mut indices: Vec<String> = (0..length).map(|i| i.to_string()).collect();
                    indices.retain(|key| !keys.contains(key));
                    indices.extend(keys);
                    keys = indices;
                }
                keys
            }
            Value::String(text) => (0..text.chars().count()).map(|i| i.to_string()).collect(),
            _ => Vec::new(),
        };
        let saved_env = self.env.clone();
        let result = (|| -> Result<Control, JsError> {
            for key in keys {
                self.consume_step()?;
                let item = Value::string(key);
                let iteration_env = match kind {
                    Some(VarKind::Let) | Some(VarKind::Const) => {
                        let env = Env::block(saved_env.clone());
                        self.env = env.clone();
                        match target {
                            ForInTarget::Name { name, .. } => {
                                env.borrow_mut().bindings.insert(
                                    name.clone(),
                                    Binding {
                                        value: item.clone(),
                                        mutable: kind == Some(VarKind::Let),
                                        initialized: true,
                                    },
                                );
                            }
                            ForInTarget::Pattern(pattern) => {
                                self.bind_pattern_lexical(
                                    doc,
                                    pattern,
                                    item.clone(),
                                    &env,
                                    kind == Some(VarKind::Let),
                                )?;
                            }
                            ForInTarget::Expr(_) => {}
                        }
                        Some(env)
                    }
                    Some(VarKind::Var) => {
                        match target {
                            ForInTarget::Name { name, .. } => {
                                self.declare_var(name, Some(item.clone()));
                            }
                            ForInTarget::Pattern(pattern) => {
                                self.bind_pattern_var(doc, pattern, item.clone())?;
                            }
                            ForInTarget::Expr(_) => {}
                        }
                        None
                    }
                    None => {
                        match target {
                            ForInTarget::Name { name, .. } => {
                                let expr = Expr {
                                    kind: ExprKind::Ident(name.clone()),
                                    span: Span::default(),
                                };
                                let reference = self.eval_reference(doc, &expr)?;
                                let strict = self.current_strict();
                                self.set_reference(doc, &reference, item.clone(), strict)?;
                            }
                            ForInTarget::Pattern(pattern) => {
                                self.assign_pattern(doc, pattern, item.clone())?;
                            }
                            ForInTarget::Expr(expr) => {
                                let reference = self.eval_reference(doc, expr)?;
                                let strict = self.current_strict();
                                self.set_reference(doc, &reference, item.clone(), strict)?;
                            }
                        }
                        None
                    }
                };
                let statement_control = self.exec_stmt(doc, body)?;
                let flow = self.loop_flow(statement_control, label)?;
                if let Some(env) = iteration_env {
                    self.env = saved_env.clone();
                    drop(env);
                }
                match flow {
                    None => {}
                    Some(Control::Continue(None)) => continue,
                    Some(other) => return Ok(other),
                }
            }
            Ok(Control::Normal(Value::Undefined))
        })();
        self.env = saved_env;
        result
    }

    fn exec_try(
        &mut self,
        doc: &mut Document,
        block: &[Stmt],
        catch: Option<&(Option<Pattern>, Vec<Stmt>)>,
        finally: Option<&[Stmt]>,
    ) -> Result<Control, JsError> {
        let mut outcome = match self.exec_block(doc, block) {
            Ok(control) => Ok(control),
            Err(error) => {
                // The step-budget error is uncatchable so a thrown budget
                // cannot be swallowed and looped on by hostile script code.
                if self.budget_exhausted {
                    Err(error)
                } else if let Some((param, catch_body)) = catch {
                    let saved_env = self.env.clone();
                    let catch_env = Env::block(saved_env.clone());
                    if let Some(pattern) = param {
                        self.bind_pattern_lexical(
                            doc,
                            pattern,
                            error.value.clone(),
                            &catch_env,
                            true,
                        )?;
                    }
                    self.env = catch_env.clone();
                    let result = (|| -> Result<Control, JsError> {
                        self.hoist_block(doc, catch_body, &catch_env)?;
                        self.exec_statements(doc, catch_body)
                    })();
                    self.env = saved_env;
                    result
                } else {
                    Err(error)
                }
            }
        };
        if let Some(finally) = finally {
            let finally_outcome = self.exec_block(doc, finally);
            match finally_outcome {
                Ok(Control::Normal(_)) => {}
                Ok(control) => outcome = Ok(control),
                Err(error) => outcome = Err(error),
            }
        }
        outcome
    }

    fn exec_switch(
        &mut self,
        doc: &mut Document,
        discriminant: &Expr,
        cases: &[SwitchCase],
    ) -> Result<Control, JsError> {
        let value = self.eval_expr(doc, discriminant)?;
        let saved_env = self.env.clone();
        let switch_env = Env::block(saved_env.clone());
        self.env = switch_env.clone();
        let result = (|| -> Result<Control, JsError> {
            let mut all_stmts = Vec::new();
            for case in cases {
                all_stmts.extend(case.body.iter().cloned());
            }
            self.hoist_block(doc, &all_stmts, &switch_env)?;
            let mut start_index = None;
            let mut default_index = None;
            for (index, case) in cases.iter().enumerate() {
                match &case.test {
                    Some(test) => {
                        let test_value = self.eval_expr(doc, test)?;
                        if self.strict_equal(&value, &test_value) {
                            start_index = Some(index);
                            break;
                        }
                    }
                    None => default_index = Some(index),
                }
            }
            let Some(start) = start_index.or(default_index) else {
                return Ok(Control::Normal(Value::Undefined));
            };
            let mut last = Value::Undefined;
            for case in &cases[start..] {
                for stmt in &case.body {
                    match self.exec_stmt(doc, stmt)? {
                        Control::Normal(value) => last = value,
                        Control::Break(None) => return Ok(Control::Normal(last)),
                        other => return Ok(other),
                    }
                }
            }
            Ok(Control::Normal(last))
        })();
        self.env = saved_env;
        result
    }

    pub(crate) fn eval_expr(&mut self, doc: &mut Document, expr: &Expr) -> Result<Value, JsError> {
        self.consume_step()?;
        self.set_span(expr.span);
        match &expr.kind {
            ExprKind::Number(value) => Ok(Value::Number(*value)),
            ExprKind::BigInt(value) => Ok(self.new_bigint_value(*value)),
            ExprKind::String(value) => Ok(Value::string(value.clone())),
            ExprKind::RegExp { pattern, flags } => {
                if let Err(error) = crate::regex::compile(pattern, flags) {
                    return Err(self.syntax_error(error.message()));
                }
                Ok(Value::Object(self.new_regexp_object(pattern, flags)))
            }
            ExprKind::Bool(value) => Ok(Value::Bool(*value)),
            ExprKind::Null => Ok(Value::Null),
            ExprKind::This => Ok(self.current_this()),
            ExprKind::Super => {
                let parent = self.super_prototype()?;
                Ok(Value::Object(parent))
            }
            ExprKind::Ident(name) => self.get_identifier(doc, name),
            ExprKind::Array(elements) => {
                let array_proto = self.intrinsics.array_proto.clone();
                let mut object = Object::array(Some(array_proto), 0);
                let mut index = 0usize;
                for element in elements {
                    if let Some(element) = element {
                        if let ExprKind::Spread(inner) = &element.kind {
                            let spread = self.eval_expr(doc, inner)?;
                            let items = self.iterable_values(doc, &spread)?;
                            for item in items {
                                if index >= crate::runtime::MAX_ARRAY_LENGTH as usize {
                                    return Err(self
                                        .range_error("array length exceeds the supported limit"));
                                }
                                object.set_data(index.to_string(), item);
                                index += 1;
                            }
                            continue;
                        }
                        if index >= crate::runtime::MAX_ARRAY_LENGTH as usize {
                            return Err(
                                self.range_error("array length exceeds the supported limit")
                            );
                        }
                        let value = self.eval_expr(doc, element)?;
                        object.set_data(index.to_string(), value);
                    }
                    index += 1;
                }
                if let ObjectKind::Array { length } = &mut object.kind {
                    *length = index as u32;
                }
                Ok(Value::Object(Rc::new(std::cell::RefCell::new(object))))
            }
            ExprKind::Object(properties) => {
                let object = self.new_object();
                for property in properties {
                    if property.spread {
                        let ExprKind::Spread(inner) = &property.value.kind else {
                            continue;
                        };
                        let source = self.eval_expr(doc, inner)?;
                        if let Value::Object(source_obj) = &source {
                            let keys: Vec<String> = source_obj
                                .borrow()
                                .properties
                                .iter()
                                .filter(|(_, p)| p.enumerable)
                                .map(|(name, _)| name.clone())
                                .collect();
                            for key in keys {
                                let value = self.get_property(doc, &source, &key)?;
                                object.borrow_mut().set_data(key, value);
                            }
                        }
                        continue;
                    }
                    let key = if let Some(computed) = &property.computed {
                        let key_value = self.eval_expr(doc, computed)?;
                        self.js_to_string(doc, &key_value)?
                    } else {
                        property.key.clone().unwrap_or_default()
                    };
                    let value = self.eval_expr(doc, &property.value)?;
                    if property.getter || property.setter {
                        let existing = object.borrow().own_property(&key).cloned();
                        let (mut get, mut set) = match existing {
                            Some(Property {
                                kind: PropertyKind::Accessor { get, set },
                                ..
                            }) => (get, set),
                            _ => (None, None),
                        };
                        if property.getter {
                            get = Some(value);
                        } else {
                            set = Some(value);
                        }
                        object
                            .borrow_mut()
                            .define_property(key, Property::accessor(get, set, true));
                    } else if key == "__proto__" && property.computed.is_none() {
                        if value.is_null() {
                            object.borrow_mut().prototype = None;
                        } else if let Some(proto) = value.as_object() {
                            object.borrow_mut().prototype = Some(proto.clone());
                        } else {
                            object.borrow_mut().set_data(key, value);
                        }
                    } else {
                        object
                            .borrow_mut()
                            .define_property(key, Property::data(value));
                    }
                }
                Ok(Value::Object(object))
            }
            ExprKind::Function(function) => {
                let source = self
                    .current_source()
                    .unwrap_or_else(|| Rc::new(SourceFile::new("<script>", "")));
                let env = self.env.clone();
                Ok(self.create_function_value(function, env, source))
            }
            ExprKind::Arrow(arrow) => {
                let source = self
                    .current_source()
                    .unwrap_or_else(|| Rc::new(SourceFile::new("<script>", "")));
                let env = self.env.clone();
                let lexical_this = self.current_this();
                Ok(self.create_arrow_value(arrow, env, source, lexical_this))
            }
            ExprKind::Class(class) => self.eval_class(doc, class),
            ExprKind::Template { quasis, exprs } => {
                let mut out = String::new();
                for (index, quasi) in quasis.iter().enumerate() {
                    out.push_str(quasi);
                    if let Some(expr) = exprs.get(index) {
                        let value = self.eval_expr(doc, expr)?;
                        let text = self.js_to_string(doc, &value)?;
                        out.push_str(&text);
                    }
                }
                Ok(Value::string(out))
            }
            ExprKind::Spread(_) => Err(self.syntax_error("unexpected spread element")),
            ExprKind::DestructureAssign { pattern, value } => {
                let value = self.eval_expr(doc, value)?;
                self.assign_pattern(doc, pattern, value.clone())?;
                Ok(value)
            }
            ExprKind::Unary { op, expr: operand } => {
                if matches!(op, UnaryOp::Typeof)
                    && let ExprKind::Ident(name) = &operand.kind
                {
                    if !self.has_identifier(name) {
                        return Ok(Value::string("undefined"));
                    }
                    let value = self.get_identifier(doc, name)?;
                    return Ok(Value::string(value.type_of()));
                }
                if matches!(op, UnaryOp::Delete) {
                    return self.eval_delete(doc, operand);
                }
                let value = self.eval_expr(doc, operand)?;
                match op {
                    UnaryOp::Plus => {
                        if value.as_bigint().is_some() {
                            return Err(
                                self.type_error("Cannot convert a BigInt value to a number")
                            );
                        }
                        Ok(Value::Number(self.js_to_number(doc, &value)?))
                    }
                    UnaryOp::Minus => {
                        if let Some(bigint) = value.as_bigint() {
                            let negated = bigint.checked_neg().ok_or_else(|| {
                                self.range_error("BigInt value exceeds the supported 128-bit range")
                            })?;
                            return Ok(self.new_bigint_value(negated));
                        }
                        Ok(Value::Number(-self.js_to_number(doc, &value)?))
                    }
                    UnaryOp::Not => Ok(Value::Bool(!value.truthy())),
                    UnaryOp::BitNot => {
                        if let Some(bigint) = value.as_bigint() {
                            return Ok(self.new_bigint_value(!bigint));
                        }
                        let number = self.js_to_number(doc, &value)?;
                        Ok(Value::Number((!to_int32(number)) as f64))
                    }
                    UnaryOp::Typeof => Ok(Value::string(value.type_of())),
                    UnaryOp::Void => Ok(Value::Undefined),
                    UnaryOp::Delete => Ok(Value::Bool(true)),
                }
            }
            ExprKind::Update { op, prefix, target } => {
                let reference = self.eval_reference(doc, target)?;
                let old = self.get_reference(doc, &reference)?;
                if let Some(bigint) = old.as_bigint() {
                    let new_bigint = match op {
                        UpdateOp::Increment => bigint.checked_add(1),
                        UpdateOp::Decrement => bigint.checked_sub(1),
                    }
                    .ok_or_else(|| {
                        self.range_error("BigInt value exceeds the supported 128-bit range")
                    })?;
                    let new_value = self.new_bigint_value(new_bigint);
                    let strict = self.current_strict();
                    self.set_reference(doc, &reference, new_value.clone(), strict)?;
                    return Ok(if *prefix { new_value } else { old });
                }
                let old_number = self.js_to_number(doc, &old)?;
                let new_number = match op {
                    UpdateOp::Increment => old_number + 1.0,
                    UpdateOp::Decrement => old_number - 1.0,
                };
                let strict = self.current_strict();
                self.set_reference(doc, &reference, Value::Number(new_number), strict)?;
                Ok(Value::Number(if *prefix { new_number } else { old_number }))
            }
            ExprKind::Binary { op, left, right } => {
                let left_value = self.eval_expr(doc, left)?;
                let right_value = self.eval_expr(doc, right)?;
                self.apply_binary(doc, *op, &left_value, &right_value)
            }
            ExprKind::Logical { op, left, right } => {
                let left_value = self.eval_expr(doc, left)?;
                match op {
                    LogicalOp::And => {
                        if left_value.truthy() {
                            self.eval_expr(doc, right)
                        } else {
                            Ok(left_value)
                        }
                    }
                    LogicalOp::Or => {
                        if left_value.truthy() {
                            Ok(left_value)
                        } else {
                            self.eval_expr(doc, right)
                        }
                    }
                    LogicalOp::Nullish => {
                        if left_value.is_nullish() {
                            self.eval_expr(doc, right)
                        } else {
                            Ok(left_value)
                        }
                    }
                }
            }
            ExprKind::Conditional {
                test,
                consequent,
                alternate,
            } => {
                let condition = self.eval_expr(doc, test)?;
                if condition.truthy() {
                    self.eval_expr(doc, consequent)
                } else {
                    self.eval_expr(doc, alternate)
                }
            }
            ExprKind::Assign { op, target, value } => {
                let reference = self.eval_reference(doc, target)?;
                let strict = self.current_strict();
                let new_value = match op {
                    AssignOp::Assign => self.eval_expr(doc, value)?,
                    AssignOp::And => {
                        let old = self.get_reference(doc, &reference)?;
                        if !old.truthy() {
                            old
                        } else {
                            self.eval_expr(doc, value)?
                        }
                    }
                    AssignOp::Or => {
                        let old = self.get_reference(doc, &reference)?;
                        if old.truthy() {
                            old
                        } else {
                            self.eval_expr(doc, value)?
                        }
                    }
                    AssignOp::Nullish => {
                        let old = self.get_reference(doc, &reference)?;
                        if old.is_nullish() {
                            self.eval_expr(doc, value)?
                        } else {
                            old
                        }
                    }
                    _ => {
                        let old = self.get_reference(doc, &reference)?;
                        let right = self.eval_expr(doc, value)?;
                        let binary = match op {
                            AssignOp::Add => BinaryOp::Add,
                            AssignOp::Sub => BinaryOp::Sub,
                            AssignOp::Mul => BinaryOp::Mul,
                            AssignOp::Div => BinaryOp::Div,
                            AssignOp::Rem => BinaryOp::Rem,
                            AssignOp::Pow => BinaryOp::Pow,
                            AssignOp::Shl => BinaryOp::Shl,
                            AssignOp::Shr => BinaryOp::Shr,
                            AssignOp::UShr => BinaryOp::UShr,
                            AssignOp::BitAnd => BinaryOp::BitAnd,
                            AssignOp::BitOr => BinaryOp::BitOr,
                            AssignOp::BitXor => BinaryOp::BitXor,
                            AssignOp::Assign | AssignOp::And | AssignOp::Or | AssignOp::Nullish => {
                                unreachable!()
                            }
                        };
                        self.apply_binary(doc, binary, &old, &right)?
                    }
                };
                self.set_reference(doc, &reference, new_value.clone(), strict)?;
                Ok(new_value)
            }
            ExprKind::Member { object, property } => {
                if matches!(object.kind, ExprKind::Super) {
                    let parent = self.super_prototype()?;
                    let key = self.eval_member_key(doc, property)?;
                    return self.get_property(doc, &Value::Object(parent), &key);
                }
                let base = self.eval_expr(doc, object)?;
                let key = self.eval_member_key(doc, property)?;
                self.get_property(doc, &base, &key)
            }
            ExprKind::Call { callee, args } => {
                if let ExprKind::Member { object, property } = &callee.kind {
                    if matches!(object.kind, ExprKind::Super) {
                        let parent = self.super_prototype()?;
                        let key = self.eval_member_key(doc, property)?;
                        let function = self.get_property(doc, &Value::Object(parent), &key)?;
                        let arg_values = self.eval_arguments(doc, args)?;
                        self.set_span(expr.span);
                        return self.call_value(doc, &function, self.current_this(), &arg_values);
                    }
                    let base = self.eval_expr(doc, object)?;
                    let key = self.eval_member_key(doc, property)?;
                    let function = self.get_property(doc, &base, &key)?;
                    let arg_values = self.eval_arguments(doc, args)?;
                    self.set_span(expr.span);
                    self.call_value(doc, &function, base, &arg_values)
                } else if matches!(callee.kind, ExprKind::Super) {
                    let Some(super_ctor) = self.current_super_constructor() else {
                        return Err(self.type_error("super() is only valid in a derived class"));
                    };
                    let arg_values = self.eval_arguments(doc, args)?;
                    self.set_span(expr.span);
                    let this = self.current_this();
                    let result = self.call_value(
                        doc,
                        &Value::Object(super_ctor),
                        this.clone(),
                        &arg_values,
                    )?;
                    if result.is_object() {
                        Ok(result)
                    } else {
                        Ok(this)
                    }
                } else {
                    let function = self.eval_expr(doc, callee)?;
                    let arg_values = self.eval_arguments(doc, args)?;
                    self.set_span(expr.span);
                    self.call_value(doc, &function, Value::Undefined, &arg_values)
                }
            }
            ExprKind::New { callee, args } => {
                let constructor = self.eval_expr(doc, callee)?;
                let arg_values = self.eval_arguments(doc, args)?;
                self.set_span(expr.span);
                self.construct_value(doc, &constructor, &arg_values)
            }
            ExprKind::TaggedTemplate { tag, quasis, exprs } => {
                let (function, this) = if let ExprKind::Member { object, property } = &tag.kind {
                    if matches!(object.kind, ExprKind::Super) {
                        let parent = self.super_prototype()?;
                        let key = self.eval_member_key(doc, property)?;
                        let function = self.get_property(doc, &Value::Object(parent), &key)?;
                        (function, self.current_this())
                    } else {
                        let base = self.eval_expr(doc, object)?;
                        let key = self.eval_member_key(doc, property)?;
                        let function = self.get_property(doc, &base, &key)?;
                        (function, base)
                    }
                } else {
                    (self.eval_expr(doc, tag)?, Value::Undefined)
                };
                let strings: Vec<Value> = quasis
                    .iter()
                    .map(|text| Value::string(text.clone()))
                    .collect();
                let strings_array = self.new_array_value(strings.clone());
                if let Value::Object(object) = &strings_array {
                    let raw = self.new_array_value(strings);
                    object.borrow_mut().set_data("raw", raw);
                }
                let mut call_args = vec![strings_array];
                for expr in exprs {
                    let value = self.eval_expr(doc, expr)?;
                    call_args.push(value);
                }
                self.set_span(expr.span);
                self.call_value(doc, &function, this, &call_args)
            }
            ExprKind::Await(inner) => {
                let value = self.eval_expr(doc, inner)?;
                self.await_value(doc, value)
            }
            ExprKind::Yield { argument, delegate } => {
                let value = match argument {
                    Some(argument) => self.eval_expr(doc, argument)?,
                    None => Value::Undefined,
                };
                let values = if *delegate {
                    self.iterable_values(doc, &value)?
                } else {
                    vec![value]
                };
                if let Some(collector) = self.yield_stack.last_mut() {
                    collector.extend(values);
                    Ok(Value::Undefined)
                } else {
                    Err(self.type_error("yield is only valid inside a generator"))
                }
            }
            ExprKind::Chain { base, ops } => self.eval_chain(doc, base, ops),
            ExprKind::Sequence(items) => {
                let mut last = Value::Undefined;
                for item in items {
                    last = self.eval_expr(doc, item)?;
                }
                Ok(last)
            }
        }
    }

    fn eval_arguments(&mut self, doc: &mut Document, args: &[Expr]) -> Result<Vec<Value>, JsError> {
        let mut out = Vec::with_capacity(args.len());
        for arg in args {
            if let ExprKind::Spread(inner) = &arg.kind {
                let value = self.eval_expr(doc, inner)?;
                let items = self.iterable_values(doc, &value)?;
                out.extend(items);
            } else {
                out.push(self.eval_expr(doc, arg)?);
            }
        }
        Ok(out)
    }

    fn eval_chain(
        &mut self,
        doc: &mut Document,
        base: &Expr,
        ops: &[ChainOp],
    ) -> Result<Value, JsError> {
        let mut current = self.eval_expr(doc, base)?;
        let mut receiver = Value::Undefined;
        for op in ops {
            match op {
                ChainOp::Member {
                    property, optional, ..
                } => {
                    if current.is_nullish() {
                        if *optional {
                            return Ok(Value::Undefined);
                        }
                        let name = if current.is_null() {
                            "null"
                        } else {
                            "undefined"
                        };
                        return Err(self.type_error(format!("Cannot read properties of {name}")));
                    }
                    let key = self.eval_member_key(doc, property)?;
                    receiver = current.clone();
                    current = self.get_property(doc, &current, &key)?;
                }
                ChainOp::Call { args, optional, .. } => {
                    if current.is_nullish() {
                        if *optional {
                            return Ok(Value::Undefined);
                        }
                        return Err(self.type_error("value is not a function"));
                    }
                    let arg_values = self.eval_arguments(doc, args)?;
                    current = self.call_value(doc, &current, receiver.clone(), &arg_values)?;
                    receiver = Value::Undefined;
                }
            }
        }
        Ok(current)
    }

    fn super_prototype(&mut self) -> Result<ObjRef, JsError> {
        let Some(home) = self.current_home_object() else {
            return Err(self.type_error("super is only valid inside a class method"));
        };
        let parent = home.borrow().prototype.clone();
        parent.ok_or_else(|| self.type_error("super has no prototype"))
    }

    fn eval_field_expr(
        &mut self,
        doc: &mut Document,
        this: ObjRef,
        expr: &Expr,
    ) -> Result<Value, JsError> {
        let source = self
            .current_source()
            .unwrap_or_else(|| Rc::new(SourceFile::new("<script>", "")));
        self.push_frame(None, source, expr.span, Value::Object(this), true);
        let result = self.eval_expr(doc, expr);
        self.pop_frame();
        result
    }

    fn exec_static_block(
        &mut self,
        doc: &mut Document,
        this: ObjRef,
        block: &[Stmt],
    ) -> Result<(), JsError> {
        let source = self
            .current_source()
            .unwrap_or_else(|| Rc::new(SourceFile::new("<script>", "")));
        let span = block.first().map_or(Span::default(), |stmt| stmt.span);
        self.push_frame(None, source, span, Value::Object(this), true);
        let saved_env = self.env.clone();
        let env = Env::block(saved_env.clone());
        self.env = env.clone();
        let result = (|| -> Result<(), JsError> {
            self.hoist_block(doc, block, &env)?;
            self.exec_statements(doc, block)?;
            Ok(())
        })();
        self.env = saved_env;
        self.pop_frame();
        result
    }

    fn eval_class(&mut self, doc: &mut Document, class: &ClassNode) -> Result<Value, JsError> {
        let source = self
            .current_source()
            .unwrap_or_else(|| Rc::new(SourceFile::new("<script>", "")));
        let env = self.env.clone();
        let super_ctor = if let Some(super_expr) = &class.super_class {
            let value = self.eval_expr(doc, super_expr)?;
            match value {
                Value::Object(obj) if obj.borrow().is_callable() => Some(obj),
                _ => return Err(self.type_error("class extends value is not a constructor")),
            }
        } else {
            None
        };
        let super_proto = if let Some(super_ctor) = &super_ctor {
            let proto = self.get_property(doc, &Value::Object(super_ctor.clone()), "prototype")?;
            match proto {
                Value::Object(obj) => Some(obj),
                _ => None,
            }
        } else {
            None
        };
        let proto = self.new_object_with_proto(Some(
            super_proto.unwrap_or_else(|| self.intrinsics.object_proto.clone()),
        ));
        let constructor_method = class
            .methods
            .iter()
            .find(|method| method.kind == MethodKind::Constructor);
        let mut ctor_node = if let Some(method) = constructor_method {
            method.function.clone()
        } else {
            let span = class.span;
            let body = if super_ctor.is_some() {
                let super_expr = Expr {
                    kind: ExprKind::Super,
                    span,
                };
                let arguments = Expr {
                    kind: ExprKind::Ident("arguments".to_string()),
                    span,
                };
                let spread = Expr {
                    kind: ExprKind::Spread(Box::new(arguments)),
                    span,
                };
                let call = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(super_expr),
                        args: vec![spread],
                    },
                    span,
                };
                vec![Stmt {
                    kind: StmtKind::Expr(call),
                    span,
                }]
            } else {
                Vec::new()
            };
            FunctionNode {
                name: class.name.clone(),
                params: Vec::new(),
                body,
                strict: true,
                is_async: false,
                is_generator: false,
                span,
            }
        };
        let mut field_statements = Vec::new();
        for field in class.fields.iter().filter(|field| !field.is_static) {
            let key = if let Some(computed) = &field.computed {
                let key_value = self.eval_expr(doc, computed)?;
                self.js_to_string(doc, &key_value)?
            } else {
                field.key.clone()
            };
            let value = field.value.clone().unwrap_or(Expr {
                kind: ExprKind::Ident("undefined".to_string()),
                span: field.span,
            });
            let target = Expr {
                kind: ExprKind::Member {
                    object: Box::new(Expr {
                        kind: ExprKind::This,
                        span: field.span,
                    }),
                    property: MemberProperty::Named(key),
                },
                span: field.span,
            };
            field_statements.push(Stmt {
                kind: StmtKind::Expr(Expr {
                    kind: ExprKind::Assign {
                        op: AssignOp::Assign,
                        target: Box::new(target),
                        value: Box::new(value),
                    },
                    span: field.span,
                }),
                span: field.span,
            });
        }
        if !field_statements.is_empty() {
            if super_ctor.is_some() {
                let insert_at = ctor_node
                    .body
                    .iter()
                    .position(|stmt| match &stmt.kind {
                        StmtKind::Expr(Expr {
                            kind: ExprKind::Call { callee, .. },
                            ..
                        }) => matches!(callee.kind, ExprKind::Super),
                        _ => false,
                    })
                    .map_or(0, |index| index + 1);
                for (offset, stmt) in field_statements.into_iter().enumerate() {
                    ctor_node.body.insert(insert_at + offset, stmt);
                }
            } else {
                for (offset, stmt) in field_statements.into_iter().enumerate() {
                    ctor_node.body.insert(offset, stmt);
                }
            }
        }
        let ctor_value = self.create_function_value(&ctor_node, env.clone(), source.clone());
        let Value::Object(ctor_obj) = ctor_value.clone() else {
            return Err(self.type_error("class constructor creation failed"));
        };
        if let Some(name) = &class.name {
            ctor_obj
                .borrow_mut()
                .set_data("name", Value::string(name.clone()));
        }
        ctor_obj.borrow_mut().define_property(
            "prototype",
            Property::data_with(Value::Object(proto.clone()), false, false, false),
        );
        proto
            .borrow_mut()
            .set_data("constructor", ctor_value.clone());
        if let Some(super_ctor) = &super_ctor {
            ctor_obj.borrow_mut().prototype = Some(super_ctor.clone());
        }
        {
            let mut borrow = ctor_obj.borrow_mut();
            if let ObjectKind::Function(function) = &mut borrow.kind {
                function.home_object = Some(proto.clone());
                function.super_constructor = super_ctor.clone();
            }
        }
        for method in &class.methods {
            if method.kind == MethodKind::Constructor {
                continue;
            }
            let key = if let Some(computed) = &method.computed {
                let key_value = self.eval_expr(doc, computed)?;
                self.js_to_string(doc, &key_value)?
            } else {
                method.key.clone()
            };
            let method_value =
                self.create_function_value(&method.function, env.clone(), source.clone());
            let target = if method.kind == MethodKind::StaticMethod {
                ctor_obj.clone()
            } else {
                proto.clone()
            };
            if let Value::Object(method_obj) = &method_value {
                let mut borrow = method_obj.borrow_mut();
                if let ObjectKind::Function(function) = &mut borrow.kind {
                    function.home_object = Some(target.clone());
                    function.super_constructor = super_ctor.clone();
                }
            }
            match method.kind {
                MethodKind::Getter | MethodKind::Setter => {
                    let existing = target.borrow().own_property(&key).cloned();
                    let (mut get, mut set) = match existing {
                        Some(Property {
                            kind: PropertyKind::Accessor { get, set },
                            ..
                        }) => (get, set),
                        _ => (None, None),
                    };
                    if method.kind == MethodKind::Getter {
                        get = Some(method_value);
                    } else {
                        set = Some(method_value);
                    }
                    target
                        .borrow_mut()
                        .define_property(key, Property::accessor(get, set, false));
                }
                _ => {
                    target
                        .borrow_mut()
                        .define_property(key, Property::data_with(method_value, true, false, true));
                }
            }
        }
        for field in class.fields.iter().filter(|field| field.is_static) {
            let key = if let Some(computed) = &field.computed {
                let key_value = self.eval_field_expr(doc, ctor_obj.clone(), computed)?;
                self.js_to_string(doc, &key_value)?
            } else {
                field.key.clone()
            };
            let value = match &field.value {
                Some(expr) => self.eval_field_expr(doc, ctor_obj.clone(), expr)?,
                None => Value::Undefined,
            };
            ctor_obj.borrow_mut().set_data(key, value);
        }
        for block in &class.static_blocks {
            self.exec_static_block(doc, ctor_obj.clone(), block)?;
        }
        Ok(ctor_value)
    }

    fn eval_member_key(
        &mut self,
        doc: &mut Document,
        property: &MemberProperty,
    ) -> Result<String, JsError> {
        match property {
            MemberProperty::Named(name) => Ok(name.clone()),
            MemberProperty::Computed(expr) => {
                let value = self.eval_expr(doc, expr)?;
                self.js_to_string(doc, &value)
            }
        }
    }

    fn eval_delete(&mut self, doc: &mut Document, operand: &Expr) -> Result<Value, JsError> {
        match &operand.kind {
            ExprKind::Ident(name) => {
                let reference = self.eval_reference(doc, operand)?;
                let strict = self.current_strict();
                let deleted = match reference {
                    Reference::Unresolved(_) => true,
                    Reference::Binding { .. } => false,
                    Reference::Global { .. } | Reference::Property { .. } => {
                        self.delete_reference(doc, &reference, strict)?
                    }
                };
                let _ = name;
                Ok(Value::Bool(deleted))
            }
            ExprKind::Member { .. } => {
                let reference = self.eval_reference(doc, operand)?;
                let strict = self.current_strict();
                Ok(Value::Bool(self.delete_reference(doc, &reference, strict)?))
            }
            _ => {
                self.eval_expr(doc, operand)?;
                Ok(Value::Bool(true))
            }
        }
    }

    pub(crate) fn eval_reference(
        &mut self,
        doc: &mut Document,
        expr: &Expr,
    ) -> Result<Reference, JsError> {
        match &expr.kind {
            ExprKind::Ident(name) => {
                let mut current = Some(self.env.clone());
                while let Some(env) = current {
                    let (has_binding, is_global, global, parent) = {
                        let borrow = env.borrow();
                        (
                            borrow.bindings.contains_key(name),
                            borrow.is_global,
                            borrow.global.clone(),
                            borrow.parent.clone(),
                        )
                    };
                    if has_binding {
                        return Ok(Reference::Binding {
                            env: env.clone(),
                            name: name.clone(),
                        });
                    }
                    if is_global && let Some(global) = global {
                        let has_property = global.borrow().own_property(name).is_some();
                        if has_property {
                            return Ok(Reference::Global { name: name.clone() });
                        }
                        return Ok(Reference::Unresolved(name.clone()));
                    }
                    current = parent;
                }
                Ok(Reference::Unresolved(name.clone()))
            }
            ExprKind::Member { object, property } => {
                let base = self.eval_expr(doc, object)?;
                let key = self.eval_member_key(doc, property)?;
                Ok(Reference::Property { base, key })
            }
            _ => Err(self.reference_error("invalid assignment target")),
        }
    }

    pub(crate) fn get_reference(
        &mut self,
        doc: &mut Document,
        reference: &Reference,
    ) -> Result<Value, JsError> {
        match reference {
            Reference::Binding { env, name } => {
                let binding = env.borrow().bindings.get(name).cloned();
                match binding {
                    Some(binding) if binding.initialized => Ok(binding.value),
                    Some(_) => Err(self
                        .reference_error(format!("Cannot access '{name}' before initialization"))),
                    None => Err(self.reference_error(format!("{name} is not defined"))),
                }
            }
            Reference::Global { name } => {
                let global = self.global.clone();
                self.get_property(doc, &Value::Object(global), name)
            }
            Reference::Property { base, key } => self.get_property(doc, base, key),
            Reference::Unresolved(name) => {
                Err(self.reference_error(format!("{name} is not defined")))
            }
        }
    }

    pub(crate) fn set_reference(
        &mut self,
        doc: &mut Document,
        reference: &Reference,
        value: Value,
        strict: bool,
    ) -> Result<(), JsError> {
        match reference {
            Reference::Binding { env, name } => {
                let mut borrow = env.borrow_mut();
                match borrow.bindings.get_mut(name) {
                    Some(binding) => {
                        if !binding.initialized {
                            return Err(self.reference_error(format!(
                                "Cannot access '{name}' before initialization"
                            )));
                        }
                        if !binding.mutable {
                            return Err(self
                                .type_error(format!("Assignment to constant variable '{name}'")));
                        }
                        binding.value = value;
                        Ok(())
                    }
                    None => Err(self.reference_error(format!("{name} is not defined"))),
                }
            }
            Reference::Global { name } => {
                let global = self.global.clone();
                self.set_property(doc, &Value::Object(global), name, value, strict)
            }
            Reference::Property { base, key } => self.set_property(doc, base, key, value, strict),
            Reference::Unresolved(name) => {
                if strict {
                    Err(self.reference_error(format!("{name} is not defined")))
                } else {
                    let global = self.global.clone();
                    self.set_property(doc, &Value::Object(global), name, value, false)
                }
            }
        }
    }

    pub(crate) fn delete_reference(
        &mut self,
        _doc: &mut Document,
        reference: &Reference,
        strict: bool,
    ) -> Result<bool, JsError> {
        match reference {
            Reference::Binding { .. } => Ok(false),
            Reference::Global { name } => {
                let global = self.global.clone();
                self.delete_property(_doc, &Value::Object(global), name, strict)
            }
            Reference::Property { base, key } => self.delete_property(_doc, base, key, strict),
            Reference::Unresolved(_) => Ok(true),
        }
    }

    /// Converts a value to a primitive (`ToPrimitive`).
    pub(crate) fn js_to_primitive(
        &mut self,
        doc: &mut Document,
        value: &Value,
        hint: ToPrimitiveHint,
    ) -> Result<Value, JsError> {
        if value.as_bigint().is_some() {
            return Ok(value.clone());
        }
        let Value::Object(object) = value else {
            return Ok(value.clone());
        };
        let methods: [&str; 2] = match hint {
            ToPrimitiveHint::String => ["toString", "valueOf"],
            ToPrimitiveHint::Default => ["valueOf", "toString"],
        };
        for method_name in methods {
            let method = self.get_property(doc, &Value::Object(object.clone()), method_name)?;
            if method.is_callable() {
                let result = self.call_value(doc, &method, Value::Object(object.clone()), &[])?;
                if !result.is_object() {
                    return Ok(result);
                }
            }
        }
        Err(self.type_error("Cannot convert object to primitive value"))
    }

    /// ECMAScript `ToString`.
    pub(crate) fn js_to_string(
        &mut self,
        doc: &mut Document,
        value: &Value,
    ) -> Result<String, JsError> {
        if let Some(bigint) = value.as_bigint() {
            return Ok(bigint.to_string());
        }
        match value {
            Value::String(text) => Ok(text.to_string()),
            Value::Object(_) => {
                let primitive = self.js_to_primitive(doc, value, ToPrimitiveHint::String)?;
                Ok(primitive.primitive_to_string())
            }
            other => Ok(other.primitive_to_string()),
        }
    }

    /// ECMAScript `ToNumber`.
    pub(crate) fn js_to_number(
        &mut self,
        doc: &mut Document,
        value: &Value,
    ) -> Result<f64, JsError> {
        if value.as_bigint().is_some() {
            return Err(self.type_error("Cannot convert a BigInt value to a number"));
        }
        match value {
            Value::Undefined => Ok(f64::NAN),
            Value::Null => Ok(0.0),
            Value::Bool(value) => Ok(if *value { 1.0 } else { 0.0 }),
            Value::Number(value) => Ok(*value),
            Value::String(text) => Ok(string_to_number(text)),
            Value::Object(_) => {
                let primitive = self.js_to_primitive(doc, value, ToPrimitiveHint::Default)?;
                self.js_to_number(doc, &primitive)
            }
        }
    }

    pub(crate) fn apply_binary(
        &mut self,
        doc: &mut Document,
        op: BinaryOp,
        left: &Value,
        right: &Value,
    ) -> Result<Value, JsError> {
        use BinaryOp::*;
        match op {
            Add => {
                let left_prim = self.js_to_primitive(doc, left, ToPrimitiveHint::Default)?;
                let right_prim = self.js_to_primitive(doc, right, ToPrimitiveHint::Default)?;
                let left_big = left_prim.as_bigint();
                let right_big = right_prim.as_bigint();
                if left_big.is_some() || right_big.is_some() {
                    if matches!(left_prim, Value::String(_))
                        || matches!(right_prim, Value::String(_))
                    {
                        let left_string = self.js_to_string(doc, &left_prim)?;
                        let right_string = self.js_to_string(doc, &right_prim)?;
                        return Ok(Value::string(format!("{left_string}{right_string}")));
                    }
                    if let (Some(a), Some(b)) = (left_big, right_big) {
                        let result = a.checked_add(b).ok_or_else(|| {
                            self.range_error("BigInt value exceeds the supported 128-bit range")
                        })?;
                        return Ok(self.new_bigint_value(result));
                    }
                    return Err(rt_mix_error(self));
                }
                if matches!(left_prim, Value::String(_)) || matches!(right_prim, Value::String(_)) {
                    let left_string = self.js_to_string(doc, &left_prim)?;
                    let right_string = self.js_to_string(doc, &right_prim)?;
                    Ok(Value::string(format!("{left_string}{right_string}")))
                } else {
                    let left_number = self.js_to_number(doc, &left_prim)?;
                    let right_number = self.js_to_number(doc, &right_prim)?;
                    Ok(Value::Number(left_number + right_number))
                }
            }
            Sub | Mul | Div | Rem | Pow => {
                if let Some(a) = left.as_bigint() {
                    let Some(b) = right.as_bigint() else {
                        return Err(rt_mix_error(self));
                    };
                    let result = match op {
                        Sub => a.checked_sub(b),
                        Mul => a.checked_mul(b),
                        Div => {
                            if b == 0 {
                                return Err(self.range_error("Division by zero"));
                            }
                            a.checked_div(b)
                        }
                        Rem => {
                            if b == 0 {
                                return Err(self.range_error("Division by zero"));
                            }
                            a.checked_rem(b)
                        }
                        Pow => bigint_pow(a, b),
                        _ => None,
                    }
                    .ok_or_else(|| {
                        self.range_error("BigInt value exceeds the supported 128-bit range")
                    })?;
                    return Ok(self.new_bigint_value(result));
                }
                if right.as_bigint().is_some() {
                    return Err(rt_mix_error(self));
                }
                let left_number = self.js_to_number(doc, left)?;
                let right_number = self.js_to_number(doc, right)?;
                let result = match op {
                    Sub => left_number - right_number,
                    Mul => left_number * right_number,
                    Div => left_number / right_number,
                    Rem => left_number % right_number,
                    Pow => left_number.powf(right_number),
                    _ => unreachable!(),
                };
                Ok(Value::Number(result))
            }
            BitAnd | BitOr | BitXor | Shl | Shr | UShr => {
                if let Some(a) = left.as_bigint() {
                    let Some(b) = right.as_bigint() else {
                        return Err(rt_mix_error(self));
                    };
                    if matches!(op, UShr) {
                        return Err(
                            self.type_error("BigInts have no unsigned right shift, use >> instead")
                        );
                    }
                    let result = match op {
                        BitAnd => Some(a & b),
                        BitOr => Some(a | b),
                        BitXor => Some(a ^ b),
                        Shl | Shr => {
                            let shift = if b < 0 { -b } else { b };
                            let left_shift = matches!(op, Shl) ^ (b < 0);
                            let Ok(amount) = u32::try_from(shift) else {
                                return Err(self.range_error("BigInt shift amount is out of range"));
                            };
                            if amount >= 128 {
                                if left_shift {
                                    if a == 0 { Some(0) } else { None }
                                } else if a < 0 {
                                    Some(-1)
                                } else {
                                    Some(0)
                                }
                            } else if left_shift {
                                a.checked_shl(amount).filter(|_| {
                                    // checked_shl only checks shift width, not value overflow.
                                    if a == 0 {
                                        true
                                    } else {
                                        let bits = 128 - a.unsigned_abs().leading_zeros();
                                        bits + amount <= 127
                                    }
                                })
                            } else {
                                Some(a >> amount)
                            }
                        }
                        _ => None,
                    }
                    .ok_or_else(|| {
                        self.range_error("BigInt value exceeds the supported 128-bit range")
                    })?;
                    return Ok(self.new_bigint_value(result));
                }
                if right.as_bigint().is_some() {
                    return Err(rt_mix_error(self));
                }
                let left_number = self.js_to_number(doc, left)?;
                let right_number = self.js_to_number(doc, right)?;
                let result = match op {
                    BitAnd => (to_int32(left_number) & to_int32(right_number)) as f64,
                    BitOr => (to_int32(left_number) | to_int32(right_number)) as f64,
                    BitXor => (to_int32(left_number) ^ to_int32(right_number)) as f64,
                    Shl => {
                        let shift = to_uint32(right_number) & 0x1F;
                        (to_int32(left_number).wrapping_shl(shift)) as f64
                    }
                    Shr => {
                        let shift = to_uint32(right_number) & 0x1F;
                        (to_int32(left_number).wrapping_shr(shift)) as f64
                    }
                    UShr => {
                        let shift = to_uint32(right_number) & 0x1F;
                        (to_uint32(left_number).wrapping_shr(shift)) as f64
                    }
                    _ => unreachable!(),
                };
                Ok(Value::Number(result))
            }
            StrictEq => Ok(Value::Bool(self.strict_equal(left, right))),
            StrictNotEq => Ok(Value::Bool(!self.strict_equal(left, right))),
            Eq => Ok(Value::Bool(self.abstract_equal(doc, left, right)?)),
            NotEq => Ok(Value::Bool(!self.abstract_equal(doc, left, right)?)),
            Lt => Ok(Value::Bool(
                self.is_less_than(doc, left, right)?.unwrap_or(false),
            )),
            Gt => Ok(Value::Bool(
                self.is_less_than(doc, right, left)?.unwrap_or(false),
            )),
            Le => Ok(Value::Bool(match self.is_less_than(doc, right, left)? {
                Some(value) => !value,
                None => false,
            })),
            Ge => Ok(Value::Bool(match self.is_less_than(doc, left, right)? {
                Some(value) => !value,
                None => false,
            })),
            In => {
                let key = self.js_to_string(doc, left)?;
                let found = self.has_property(doc, right, &key)?;
                Ok(Value::Bool(found))
            }
            Instanceof => {
                if !right.is_callable() {
                    return Err(self.type_error("right-hand side of 'instanceof' is not callable"));
                }
                let prototype = self.get_property(doc, right, "prototype")?;
                let Value::Object(prototype) = prototype else {
                    return Err(self.type_error("function has non-object prototype in instanceof"));
                };
                let Value::Object(mut current) = left.clone() else {
                    return Ok(Value::Bool(false));
                };
                let mut guard = 0;
                loop {
                    guard += 1;
                    if guard > 10_000 {
                        return Err(self.range_error("prototype chain is too deep"));
                    }
                    let next = current.borrow().prototype.clone();
                    match next {
                        Some(next) => {
                            if Rc::ptr_eq(&next, &prototype) {
                                return Ok(Value::Bool(true));
                            }
                            current = next;
                        }
                        None => return Ok(Value::Bool(false)),
                    }
                }
            }
        }
    }

    pub(crate) fn strict_equal(&self, left: &Value, right: &Value) -> bool {
        if let (Some(a), Some(b)) = (left.as_bigint(), right.as_bigint()) {
            return a == b;
        }
        match (left, right) {
            (Value::Undefined, Value::Undefined) => true,
            (Value::Null, Value::Null) => true,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Number(a), Value::Number(b)) => a == b && !a.is_nan(),
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Object(a), Value::Object(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    pub(crate) fn abstract_equal(
        &mut self,
        doc: &mut Document,
        left: &Value,
        right: &Value,
    ) -> Result<bool, JsError> {
        if let (Some(a), Some(b)) = (left.as_bigint(), right.as_bigint()) {
            return Ok(a == b);
        }
        if let Some(bigint) = left.as_bigint() {
            return bigint_equals_value(self, doc, bigint, right);
        }
        if let Some(bigint) = right.as_bigint() {
            return bigint_equals_value(self, doc, bigint, left);
        }
        match (left, right) {
            (Value::Undefined | Value::Null, Value::Undefined | Value::Null) => Ok(true),
            (Value::Number(a), Value::Number(b)) => Ok(a == b),
            (Value::String(a), Value::String(b)) => Ok(a == b),
            (Value::Bool(a), Value::Bool(b)) => Ok(a == b),
            (Value::Object(a), Value::Object(b)) => Ok(Rc::ptr_eq(a, b)),
            (Value::Number(a), Value::String(b)) => Ok(*a == string_to_number(b)),
            (Value::String(a), Value::Number(b)) => Ok(string_to_number(a) == *b),
            (Value::Bool(a), other) => {
                let left_number = Value::Number(if *a { 1.0 } else { 0.0 });
                self.abstract_equal(doc, &left_number, other)
            }
            (other, Value::Bool(b)) => {
                let right_number = Value::Number(if *b { 1.0 } else { 0.0 });
                self.abstract_equal(doc, other, &right_number)
            }
            (Value::Object(_), primitive) if !primitive.is_object() => {
                let converted = self.js_to_primitive(doc, left, ToPrimitiveHint::Default)?;
                self.abstract_equal(doc, &converted, right)
            }
            (primitive, Value::Object(_)) if !primitive.is_object() => {
                let converted = self.js_to_primitive(doc, right, ToPrimitiveHint::Default)?;
                self.abstract_equal(doc, left, &converted)
            }
            _ => Ok(false),
        }
    }

    /// Abstract relational comparison (`left < right`). Returns `None` for NaN.
    fn is_less_than(
        &mut self,
        doc: &mut Document,
        left: &Value,
        right: &Value,
    ) -> Result<Option<bool>, JsError> {
        let left_prim = self.js_to_primitive(doc, left, ToPrimitiveHint::Default)?;
        let right_prim = self.js_to_primitive(doc, right, ToPrimitiveHint::Default)?;
        if let (Value::String(a), Value::String(b)) = (&left_prim, &right_prim) {
            return Ok(Some(a < b));
        }
        let left_big = left_prim.as_bigint();
        let right_big = right_prim.as_bigint();
        if left_big.is_some() || right_big.is_some() {
            return match (left_big, right_big) {
                (Some(a), Some(b)) => Ok(Some(a < b)),
                (Some(a), None) => {
                    if let Value::String(text) = &right_prim {
                        return Ok(vanta_parse_bigint(text).map(|b| a < b));
                    }
                    let right_number = self.js_to_number(doc, &right_prim)?;
                    if right_number.is_nan() {
                        Ok(None)
                    } else {
                        Ok(Some((a as f64) < right_number))
                    }
                }
                (None, Some(b)) => {
                    if let Value::String(text) = &left_prim {
                        return Ok(vanta_parse_bigint(text).map(|a| a < b));
                    }
                    let left_number = self.js_to_number(doc, &left_prim)?;
                    if left_number.is_nan() {
                        Ok(None)
                    } else {
                        Ok(Some(left_number < (b as f64)))
                    }
                }
                (None, None) => unreachable!(),
            };
        }
        let left_number = self.js_to_number(doc, &left_prim)?;
        let right_number = self.js_to_number(doc, &right_prim)?;
        if left_number.is_nan() || right_number.is_nan() {
            return Ok(None);
        }
        Ok(Some(left_number < right_number))
    }
}

fn vanta_parse_bigint(text: &str) -> Option<i128> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Some(0);
    }
    let (negative, rest) = match trimmed.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, trimmed.strip_prefix('+').unwrap_or(trimmed)),
    };
    let (radix, digits) = if let Some(rest) = rest.strip_prefix("0x").or(rest.strip_prefix("0X")) {
        (16, rest)
    } else if let Some(rest) = rest.strip_prefix("0b").or(rest.strip_prefix("0B")) {
        (2, rest)
    } else if let Some(rest) = rest.strip_prefix("0o").or(rest.strip_prefix("0O")) {
        (8, rest)
    } else {
        (10, rest)
    };
    if digits.is_empty() {
        return None;
    }
    let magnitude = i128::from_str_radix(digits, radix).ok()?;
    if negative {
        magnitude.checked_neg()
    } else {
        Some(magnitude)
    }
}

fn bigint_equals_value(
    rt: &mut Runtime,
    doc: &mut Document,
    bigint: i128,
    other: &Value,
) -> Result<bool, JsError> {
    if let Some(number_bigint) = other.as_bigint() {
        return Ok(bigint == number_bigint);
    }
    match other {
        Value::Number(number) => {
            if !number.is_finite() || number.fract() != 0.0 {
                return Ok(false);
            }
            Ok((bigint as f64) == *number)
        }
        Value::String(text) => Ok(vanta_parse_bigint(text).is_some_and(|value| value == bigint)),
        Value::Bool(flag) => Ok(bigint == i128::from(*flag)),
        Value::Null | Value::Undefined => Ok(false),
        Value::Object(_) => {
            let primitive = rt.js_to_primitive(doc, other, ToPrimitiveHint::Default)?;
            if primitive.as_bigint().is_some() || !primitive.is_object() {
                bigint_equals_value(rt, doc, bigint, &primitive)
            } else {
                Ok(false)
            }
        }
    }
}

fn rt_mix_error(rt: &mut Runtime) -> JsError {
    rt.type_error("Cannot mix BigInt and other types, use explicit conversions")
}

fn bigint_pow(base: i128, exponent: i128) -> Option<i128> {
    let mut exp = u32::try_from(exponent).ok()?;
    let mut result = 1i128;
    let mut factor = base;
    while exp > 0 {
        if exp & 1 == 1 {
            result = result.checked_mul(factor)?;
        }
        exp >>= 1;
        if exp > 0 {
            factor = factor.checked_mul(factor)?;
        }
    }
    Some(result)
}

fn string_to_number(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    if trimmed == "Infinity" || trimmed == "+Infinity" {
        return f64::INFINITY;
    }
    if trimmed == "-Infinity" {
        return f64::NEG_INFINITY;
    }
    let (sign, rest) = if let Some(rest) = trimmed.strip_prefix('-') {
        (-1.0, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (1.0, rest)
    } else {
        (1.0, trimmed)
    };
    if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
        return u128::from_str_radix(hex, 16)
            .map(|value| (value as f64) * sign)
            .unwrap_or(f64::NAN);
    }
    if let Some(bin) = rest.strip_prefix("0b").or_else(|| rest.strip_prefix("0B")) {
        return u128::from_str_radix(bin, 2)
            .map(|value| (value as f64) * sign)
            .unwrap_or(f64::NAN);
    }
    if let Some(oct) = rest.strip_prefix("0o").or_else(|| rest.strip_prefix("0O")) {
        return u128::from_str_radix(oct, 8)
            .map(|value| (value as f64) * sign)
            .unwrap_or(f64::NAN);
    }
    rest.parse::<f64>()
        .map(|value| value * sign)
        .unwrap_or(f64::NAN)
}

pub(crate) fn to_int32(value: f64) -> i32 {
    if !value.is_finite() || value == 0.0 {
        return 0;
    }
    let truncated = value.trunc();
    let modulo = truncated.rem_euclid(4_294_967_296.0);
    let unsigned = modulo as u32;
    unsigned as i32
}

pub(crate) fn to_uint32(value: f64) -> u32 {
    if !value.is_finite() || value == 0.0 {
        return 0;
    }
    let truncated = value.trunc();
    let modulo = truncated.rem_euclid(4_294_967_296.0);
    modulo as u32
}

fn collect_var_names(stmt: &Stmt, out: &mut Vec<String>) {
    match &stmt.kind {
        StmtKind::VarDecl {
            kind: VarKind::Var,
            decls,
        } => {
            for declarator in decls {
                out.extend(pattern_names(&declarator.pattern));
            }
        }
        StmtKind::Block(stmts) => {
            for stmt in stmts {
                collect_var_names(stmt, out);
            }
        }
        StmtKind::If {
            consequent,
            alternate,
            ..
        } => {
            collect_var_names(consequent, out);
            if let Some(alternate) = alternate {
                collect_var_names(alternate, out);
            }
        }
        StmtKind::While { body, .. }
        | StmtKind::DoWhile { body, .. }
        | StmtKind::Labeled { body, .. } => collect_var_names(body, out),
        StmtKind::For { init, body, .. } => {
            if let Some(ForInit::Var {
                kind: VarKind::Var,
                decls,
            }) = init
            {
                for declarator in decls {
                    out.extend(pattern_names(&declarator.pattern));
                }
            }
            collect_var_names(body, out);
        }
        StmtKind::ForOf {
            kind: Some(VarKind::Var),
            target,
            body,
            ..
        } => {
            match target {
                ForOfTarget::Name { name, .. } => out.push(name.clone()),
                ForOfTarget::Pattern(pattern) => out.extend(pattern_names(pattern)),
                ForOfTarget::Expr(_) => {}
            }
            collect_var_names(body, out);
        }
        StmtKind::ForOf { body, .. } => collect_var_names(body, out),
        StmtKind::ForIn {
            kind: Some(VarKind::Var),
            target,
            body,
            ..
        } => {
            match target {
                ForInTarget::Name { name, .. } => out.push(name.clone()),
                ForInTarget::Pattern(pattern) => out.extend(pattern_names(pattern)),
                ForInTarget::Expr(_) => {}
            }
            collect_var_names(body, out);
        }
        StmtKind::ForIn { body, .. } => collect_var_names(body, out),
        StmtKind::Try {
            block,
            catch,
            finally,
        } => {
            for stmt in block {
                collect_var_names(stmt, out);
            }
            if let Some((_, stmts)) = catch {
                for stmt in stmts {
                    collect_var_names(stmt, out);
                }
            }
            if let Some(stmts) = finally {
                for stmt in stmts {
                    collect_var_names(stmt, out);
                }
            }
        }
        StmtKind::Switch { cases, .. } => {
            for case in cases {
                for stmt in &case.body {
                    collect_var_names(stmt, out);
                }
            }
        }
        StmtKind::Function(_)
        | StmtKind::Class(_)
        | StmtKind::Empty
        | StmtKind::Expr(_)
        | StmtKind::Break(_)
        | StmtKind::Continue(_)
        | StmtKind::Return(_)
        | StmtKind::Throw(_)
        | StmtKind::Debugger => {}
        StmtKind::VarDecl {
            kind: VarKind::Let | VarKind::Const,
            ..
        } => {}
    }
}

fn pattern_names(pattern: &Pattern) -> Vec<String> {
    let mut out = Vec::new();
    collect_pattern_names(pattern, &mut out);
    out
}

fn collect_pattern_names(pattern: &Pattern, out: &mut Vec<String>) {
    match pattern {
        Pattern::Ident { name, .. } => out.push(name.clone()),
        Pattern::Array { elements, .. } => {
            for element in elements.iter().flatten() {
                collect_pattern_names(element, out);
            }
        }
        Pattern::Object { properties, .. } => {
            for property in properties {
                match property {
                    PatternProperty::Key { pattern, .. }
                    | PatternProperty::Rest { pattern, .. } => {
                        collect_pattern_names(pattern, out);
                    }
                }
            }
        }
        Pattern::Default { target, .. } | Pattern::Rest { target, .. } => {
            collect_pattern_names(target, out);
        }
    }
}
