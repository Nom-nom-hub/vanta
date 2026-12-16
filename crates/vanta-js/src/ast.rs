//! Abstract syntax tree for the Phase 6 JavaScript subset.

use crate::source::Span;

/// A parsed program.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// Top-level statements.
    pub body: Vec<Stmt>,
    /// True when the program has a `"use strict"` directive.
    pub strict: bool,
}

/// A statement with its source span.
#[derive(Debug, Clone)]
pub struct Stmt {
    /// Statement payload.
    pub kind: StmtKind,
    /// Source span.
    pub span: Span,
}

/// Statement kinds.
#[derive(Debug, Clone)]
pub enum StmtKind {
    /// Empty statement.
    Empty,
    /// Expression statement.
    Expr(Expr),
    /// Block of statements with its own lexical scope.
    Block(Vec<Stmt>),
    /// `var`, `let`, or `const` declaration.
    VarDecl {
        /// Declaration kind.
        kind: VarKind,
        /// Declarators: name, optional initializer, name span.
        decls: Vec<VarDeclarator>,
    },
    /// Function declaration.
    Function(FunctionNode),
    /// `if` statement.
    If {
        /// Condition.
        test: Expr,
        /// Then branch.
        consequent: Box<Stmt>,
        /// Optional else branch.
        alternate: Option<Box<Stmt>>,
    },
    /// `while` loop.
    While {
        /// Condition.
        test: Expr,
        /// Loop body.
        body: Box<Stmt>,
    },
    /// `do ... while` loop.
    DoWhile {
        /// Loop body.
        body: Box<Stmt>,
        /// Condition.
        test: Expr,
    },
    /// C-style `for` loop.
    For {
        /// Initializer.
        init: Option<ForInit>,
        /// Test expression.
        test: Option<Expr>,
        /// Update expression.
        update: Option<Expr>,
        /// Loop body.
        body: Box<Stmt>,
    },
    /// `for (let x of iterable)` loop (arrays and strings).
    ForOf {
        /// Declaration kind or `None` for an assignment target.
        kind: Option<VarKind>,
        /// Binding name or assignment target expression.
        target: ForOfTarget,
        /// Iterable expression.
        iterable: Expr,
        /// Loop body.
        body: Box<Stmt>,
    },
    /// `for (let x in object)` loop.
    ForIn {
        /// Declaration kind or `None` for an assignment target.
        kind: Option<VarKind>,
        /// Binding pattern or assignment target expression.
        target: ForInTarget,
        /// Object expression.
        object: Expr,
        /// Loop body.
        body: Box<Stmt>,
    },
    /// Class declaration.
    Class(ClassNode),
    /// `break` statement.
    Break(Option<String>),
    /// `continue` statement.
    Continue(Option<String>),
    /// `return` statement.
    Return(Option<Expr>),
    /// `throw` statement.
    Throw(Expr),
    /// `try`/`catch`/`finally`.
    Try {
        /// Try block.
        block: Vec<Stmt>,
        /// Optional catch parameter pattern and block.
        catch: Option<(Option<Pattern>, Vec<Stmt>)>,
        /// Optional finally block.
        finally: Option<Vec<Stmt>>,
    },
    /// `switch` statement.
    Switch {
        /// Discriminant expression.
        discriminant: Expr,
        /// Cases in source order; `None` test is `default`.
        cases: Vec<SwitchCase>,
    },
    /// Labelled statement.
    Labeled {
        /// Label name.
        label: String,
        /// Labelled body.
        body: Box<Stmt>,
    },
    /// `debugger` statement (no-op).
    Debugger,
}

/// A `var`/`let`/`const` declarator.
#[derive(Debug, Clone)]
pub struct VarDeclarator {
    /// Binding pattern.
    pub pattern: Pattern,
    /// Initializer expression.
    pub init: Option<Expr>,
    /// Pattern span.
    pub span: Span,
}

/// Declaration kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarKind {
    /// Function-scoped `var`.
    Var,
    /// Block-scoped mutable `let`.
    Let,
    /// Block-scoped immutable `const`.
    Const,
}

/// `for` loop initializer.
#[derive(Debug, Clone)]
pub enum ForInit {
    /// Variable declaration.
    Var {
        /// Declaration kind.
        kind: VarKind,
        /// Declarators.
        decls: Vec<VarDeclarator>,
    },
    /// Expression initializer.
    Expr(Expr),
}

/// `for...of` loop target.
#[derive(Debug, Clone)]
pub enum ForOfTarget {
    /// Identifier assignment target (also used for declarations).
    Name { name: String, span: Span },
    /// Destructuring binding pattern.
    Pattern(Pattern),
    /// General assignment target expression.
    Expr(Expr),
}

/// `for...in` loop target.
#[derive(Debug, Clone)]
pub enum ForInTarget {
    /// Identifier binding/assignment target.
    Name { name: String, span: Span },
    /// Destructuring binding pattern.
    Pattern(Pattern),
    /// General assignment target expression.
    Expr(Expr),
}

/// A switch case.
#[derive(Debug, Clone)]
pub struct SwitchCase {
    /// Test expression, or `None` for `default`.
    pub test: Option<Expr>,
    /// Statements in the case.
    pub body: Vec<Stmt>,
}

/// A function declaration or expression body.
#[derive(Debug, Clone)]
pub struct FunctionNode {
    /// Function name (required for declarations, optional for expressions).
    pub name: Option<String>,
    /// Parameters in order.
    pub params: Vec<Param>,
    /// Function body statements.
    pub body: Vec<Stmt>,
    /// True when the function body has a `"use strict"` directive.
    pub strict: bool,
    /// True for `async function` declarations/expressions.
    pub is_async: bool,
    /// True for `function*` generator declarations/expressions.
    pub is_generator: bool,
    /// Full span.
    pub span: Span,
}

/// A function parameter.
#[derive(Debug, Clone)]
pub struct Param {
    /// Parameter binding pattern.
    pub pattern: Pattern,
    /// Optional default value expression.
    pub default: Option<Expr>,
    /// Parameter span.
    pub span: Span,
}

/// Binding pattern used by declarations, parameters, and destructuring.
#[derive(Debug, Clone)]
pub enum Pattern {
    /// Simple identifier binding.
    Ident {
        /// Binding name.
        name: String,
        /// Span.
        span: Span,
    },
    /// Array destructuring pattern; `None` entries are holes.
    Array {
        /// Element patterns.
        elements: Vec<Option<Pattern>>,
        /// Span.
        span: Span,
    },
    /// Object destructuring pattern.
    Object {
        /// Properties in source order.
        properties: Vec<PatternProperty>,
        /// Span.
        span: Span,
    },
    /// Pattern with a default value (`x = 1`).
    Default {
        /// Target pattern.
        target: Box<Pattern>,
        /// Default expression.
        default: Box<Expr>,
        /// Span.
        span: Span,
    },
    /// Rest pattern (`...rest`).
    Rest {
        /// Target pattern.
        target: Box<Pattern>,
        /// Span.
        span: Span,
    },
}

/// One property in an object destructuring pattern.
#[derive(Debug, Clone)]
pub enum PatternProperty {
    /// Named or computed property.
    Key {
        /// Static property key (empty for computed keys).
        key: String,
        /// Computed key expression, if any.
        computed: Option<Expr>,
        /// Binding pattern for the value.
        pattern: Pattern,
        /// Span.
        span: Span,
    },
    /// Rest property (`...rest`).
    Rest {
        /// Binding pattern.
        pattern: Pattern,
        /// Span.
        span: Span,
    },
}

/// A class declaration or expression.
#[derive(Debug, Clone)]
pub struct ClassNode {
    /// Class name (required for declarations).
    pub name: Option<String>,
    /// Optional `extends` expression.
    pub super_class: Option<Box<Expr>>,
    /// Methods in source order.
    pub methods: Vec<ClassMethod>,
    /// Class fields (instance or static).
    pub fields: Vec<ClassField>,
    /// Static initialization blocks (`static { ... }`).
    pub static_blocks: Vec<Vec<Stmt>>,
    /// Full span.
    pub span: Span,
}

/// One class field declaration.
#[derive(Debug, Clone)]
pub struct ClassField {
    /// Static field name or empty for computed keys.
    pub key: String,
    /// Computed key expression, if any.
    pub computed: Option<Expr>,
    /// Optional initializer expression.
    pub value: Option<Expr>,
    /// True for `static` fields.
    pub is_static: bool,
    /// Field span.
    pub span: Span,
}

/// Class method kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MethodKind {
    /// `constructor`
    Constructor,
    /// Instance method.
    Method,
    /// `static` method.
    StaticMethod,
    /// Getter.
    Getter,
    /// Setter.
    Setter,
}

/// One class method.
#[derive(Debug, Clone)]
pub struct ClassMethod {
    /// Method name.
    pub key: String,
    /// Computed key expression, if any.
    pub computed: Option<Expr>,
    /// Method kind.
    pub kind: MethodKind,
    /// Function body and parameters.
    pub function: FunctionNode,
    /// Span.
    pub span: Span,
}

/// An expression with its source span.
#[derive(Debug, Clone)]
pub struct Expr {
    /// Expression payload.
    pub kind: ExprKind,
    /// Source span.
    pub span: Span,
}

/// Expression kinds.
#[derive(Debug, Clone)]
pub enum ExprKind {
    /// Numeric literal.
    Number(f64),
    /// BigInt literal.
    BigInt(i128),
    /// String literal.
    String(String),
    /// Regular-expression literal.
    RegExp {
        /// Pattern source.
        pattern: String,
        /// Flag letters.
        flags: String,
    },
    /// Boolean literal.
    Bool(bool),
    /// `null` literal.
    Null,
    /// `this` expression.
    This,
    /// Identifier reference.
    Ident(String),
    /// Array literal; `None` entries are holes.
    Array(Vec<Option<Expr>>),
    /// Object literal.
    Object(Vec<ObjectProperty>),
    /// Function expression.
    Function(FunctionNode),
    /// Arrow function.
    Arrow(ArrowFunction),
    /// Unary operator.
    Unary {
        /// Operator.
        op: UnaryOp,
        /// Operand.
        expr: Box<Expr>,
    },
    /// Prefix or postfix increment/decrement.
    Update {
        /// Operator.
        op: UpdateOp,
        /// True for prefix form.
        prefix: bool,
        /// Operand.
        target: Box<Expr>,
    },
    /// Binary operator.
    Binary {
        /// Operator.
        op: BinaryOp,
        /// Left operand.
        left: Box<Expr>,
        /// Right operand.
        right: Box<Expr>,
    },
    /// Logical operator with short-circuit evaluation.
    Logical {
        /// Operator.
        op: LogicalOp,
        /// Left operand.
        left: Box<Expr>,
        /// Right operand.
        right: Box<Expr>,
    },
    /// Conditional operator.
    Conditional {
        /// Condition.
        test: Box<Expr>,
        /// True branch.
        consequent: Box<Expr>,
        /// False branch.
        alternate: Box<Expr>,
    },
    /// Assignment.
    Assign {
        /// Assignment operator.
        op: AssignOp,
        /// Assignment target (identifier or member expression).
        target: Box<Expr>,
        /// Assigned value.
        value: Box<Expr>,
    },
    /// Member access.
    Member {
        /// Base object.
        object: Box<Expr>,
        /// Property name or computed key expression.
        property: MemberProperty,
    },
    /// Call expression.
    Call {
        /// Callee.
        callee: Box<Expr>,
        /// Arguments.
        args: Vec<Expr>,
    },
    /// `new` expression.
    New {
        /// Constructor expression.
        callee: Box<Expr>,
        /// Arguments.
        args: Vec<Expr>,
    },
    /// Spread element (`...expr`) inside an array, call, or object literal.
    Spread(Box<Expr>),
    /// Destructuring assignment (`[a, b] = value`).
    DestructureAssign {
        /// Assignment pattern.
        pattern: Pattern,
        /// Right-hand side expression.
        value: Box<Expr>,
    },
    /// Optional/member/call chain (`a?.b.c()`).
    Chain {
        /// Base expression.
        base: Box<Expr>,
        /// Chain operations.
        ops: Vec<ChainOp>,
    },
    /// Template literal.
    Template {
        /// Cooked text chunks (one more than expressions).
        quasis: Vec<String>,
        /// Interpolated expressions.
        exprs: Vec<Expr>,
    },
    /// Tagged template literal (`tag\`...\``).
    TaggedTemplate {
        /// Tag expression.
        tag: Box<Expr>,
        /// Cooked text chunks (one more than expressions).
        quasis: Vec<String>,
        /// Interpolated expressions.
        exprs: Vec<Expr>,
    },
    /// `await expr` inside an async function.
    Await(Box<Expr>),
    /// `yield expr` or `yield* expr` inside a generator.
    Yield {
        /// Optional yielded value.
        argument: Option<Box<Expr>>,
        /// True for `yield*` delegation.
        delegate: bool,
    },
    /// Class expression.
    Class(ClassNode),
    /// `super` reference.
    Super,
    /// Comma/sequence expression.
    Sequence(Vec<Expr>),
}

/// One operation in a member/call chain.
#[derive(Debug, Clone)]
pub enum ChainOp {
    /// Property access.
    Member {
        /// Property name or computed key.
        property: MemberProperty,
        /// True when written with `?.`.
        optional: bool,
        /// Span.
        span: Span,
    },
    /// Call.
    Call {
        /// Arguments.
        args: Vec<Expr>,
        /// True when written with `?.(`.
        optional: bool,
        /// Span.
        span: Span,
    },
}

/// Object literal property.
#[derive(Debug, Clone)]
pub struct ObjectProperty {
    /// Static property key (literal converted to string), or `None` for spread.
    pub key: Option<String>,
    /// Computed property key expression, if any.
    pub computed: Option<Expr>,
    /// Property value (or method function).
    pub value: Expr,
    /// True for `...expr` spread properties.
    pub spread: bool,
    /// True for getter properties.
    pub getter: bool,
    /// True for setter properties.
    pub setter: bool,
}

/// Member property.
#[derive(Debug, Clone)]
pub enum MemberProperty {
    /// Static property name.
    Named(String),
    /// Computed property expression.
    Computed(Box<Expr>),
}

/// Arrow function.
#[derive(Debug, Clone)]
pub struct ArrowFunction {
    /// Parameters.
    pub params: Vec<Param>,
    /// Body: either a block or an expression.
    pub body: ArrowBody,
    /// True when the body uses strict mode (block directive).
    pub strict: bool,
    /// True for `async (...) => ...` arrows.
    pub is_async: bool,
    /// Full span.
    pub span: Span,
}

/// Arrow function body.
#[derive(Debug, Clone)]
pub enum ArrowBody {
    /// Block body.
    Block(Vec<Stmt>),
    /// Concise expression body.
    Expr(Box<Expr>),
}

/// Unary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `!`
    Not,
    /// `~`
    BitNot,
    /// `typeof`
    Typeof,
    /// `void`
    Void,
    /// `delete`
    Delete,
}

/// Update operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateOp {
    /// `++`
    Increment,
    /// `--`
    Decrement,
}

/// Binary operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Eq,
    NotEq,
    StrictEq,
    StrictNotEq,
    Lt,
    Le,
    Gt,
    Ge,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    UShr,
    In,
    Instanceof,
}

/// Logical operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicalOp {
    And,
    Or,
    Nullish,
}

/// Assignment operators.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssignOp {
    Assign,
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Pow,
    Shl,
    Shr,
    UShr,
    BitAnd,
    BitOr,
    BitXor,
    And,
    Or,
    Nullish,
}
