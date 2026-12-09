//! Language-neutral IR for the supported subset.

pub mod passes;

use crate::diagnostics::Span;
use crate::runtime::Builtin;

#[derive(Debug, Clone)]
pub struct Module {
    pub classes: Vec<Class>,
    /// A CCXT WS (`pro/`) module: it imports from `../`.
    pub ws: bool,
    /// Exchanges imported as `<name>Rest` from `..` (a WS module's REST classes).
    pub rest_imports: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Class {
    pub name: String,
    pub extends: Option<String>,
    pub methods: Vec<Method>,
}

#[derive(Debug, Clone)]
pub struct Method {
    pub name: String,
    pub is_async: bool,
    /// Declared with TypeScript's `override` keyword.
    pub is_override: bool,
    pub params: Vec<Param>,
    pub ret: Option<Type>,
    /// JSDoc lines before the method, each trimmed, `/**` and `*/` included.
    pub doc: Vec<String>,
    /// The JSDoc opened the body rather than preceding the method.
    pub doc_inside: bool,
    pub body: Vec<Stmt>,
}

#[derive(Debug, Clone)]
pub struct Param {
    pub name: String,
    pub span: Span,
    pub ty: Option<Type>,
    pub default: Option<Expr>,
    /// Written `name?: T`.
    pub optional: bool,
}

/// A TS type annotation, as written.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// Keyword or type reference: `string`, `Dict`, `Int`.
    Name(String),
    Generic(String, Vec<Type>),
    Array(Box<Type>),
    Union(Vec<Type>),
    Tuple(Vec<Type>),
}

/// A source comment kept in the output: `text` follows the `//`.
#[derive(Debug, Clone)]
pub struct Comment {
    pub text: String,
    /// On the same line as the preceding code.
    pub trailing: Option<Trailing>,
    /// Source column of `//`; CCXT keeps comment lines where they were.
    pub column: usize,
}

/// Placement of a comment that follows code on its line.
#[derive(Debug, Clone, Copy)]
pub struct Trailing {
    /// Spaces between the code and `//`.
    pub gap: usize,
    /// The code before it ends with an opening `{` or `[`.
    pub after_opener: bool,
}

/// Source line breaks of a bracketed list, which CCXT's output preserves.
#[derive(Debug, Default, Clone)]
pub struct Layout {
    /// Per element: starts on a new line.
    pub breaks: Vec<bool>,
    /// The closing bracket starts on a new line.
    pub close_break: bool,
    /// A comma follows the last element.
    pub trailing_comma: bool,
    /// Whitespace right after the opening bracket / right before the closing one.
    pub pad_open: bool,
    pub pad_close: bool,
    /// Where a call starts (Go names an implicit await's result after it).
    pub start: Pos,
}

#[derive(Debug, Clone)]
pub enum Stmt {
    Comment(Comment),
    /// A `/** ... */` block inside a method body, one trimmed source line per entry.
    Doc(Vec<String>),
    /// `ty` is the annotation, if any (C# types locals from it).
    Let {
        name: String,
        span: Span,
        ty: Option<Type>,
        init: Option<Expr>,
    },
    /// `const [a, b] = e`
    Destructure {
        /// `None` is a skipped slot: `const [ , x ] = e`.
        names: Vec<Option<String>>,
        init: Expr,
        /// `const [a, b] = e` rather than `[a, b] = e`.
        declare: bool,
    },
    Assign {
        target: Expr,
        op: AssignOp,
        value: Expr,
    },
    /// An expression statement, at its start.
    Expr(Expr, Pos),
    Return(Option<Expr>),
    /// `if` / `else if` chain, then optional `else`.
    If {
        branches: Vec<(Expr, Vec<Stmt>)>,
        otherwise: Option<Vec<Stmt>>,
    },
    /// `for (let var = start; var < end; var++)`; `inclusive` for `<=`.
    ForRange {
        var: String,
        start: Expr,
        end: Expr,
        inclusive: bool,
        body: Vec<Stmt>,
    },
    While {
        test: Expr,
        body: Vec<Stmt>,
    },
    Try {
        body: Vec<Stmt>,
        catch_var: String,
        handler: Vec<Stmt>,
    },
    Break,
    Continue,
    /// `throw new class(args)`; `class` is an identifier or an index into a local table.
    Throw {
        class: Expr,
        args: Vec<Expr>,
    },
    /// `throw e`
    Rethrow(String),
    /// `delete target`
    Delete(Expr),
}

#[derive(Clone, Copy, Debug)]
pub enum AssignOp {
    Set,
    Add,
    Sub,
    Mul,
    Div,
}

/// An entry of a literal: an item or a comment between items.
#[derive(Debug, Clone)]
pub enum Elem<T> {
    Item(T),
    Comment(Comment),
}

#[derive(Debug, Clone)]
pub enum Key {
    /// `'id'` / `"id"`: raw source text.
    Quoted(String),
    /// `id`
    Ident(String),
}

#[derive(Debug, Clone)]
pub enum Expr {
    Undefined,
    Null,
    Bool(bool),
    /// Numeric literal, raw source text.
    Num(String),
    /// String literal, raw source text with its quotes.
    Str(String),
    Ident(String),
    This,
    ThisMember(Member),
    SuperMember(Member),
    /// `this[e]`
    ThisIndex(Box<Expr>),
    Index {
        object: Box<Expr>,
        index: Box<Expr>,
    },
    Call {
        callee: Box<Expr>,
        args: Vec<Expr>,
        layout: Layout,
    },
    /// Known runtime builtin; receiver (if any) first in `args`.
    Builtin {
        builtin: Builtin,
        args: Vec<Expr>,
    },
    /// `new Class(args)`
    New {
        class: String,
        args: Vec<Expr>,
    },
    /// `new table[key](args)`: a class looked up at runtime (CCXT's broad error tables).
    NewDynamic {
        class: Box<Expr>,
        args: Vec<Expr>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Logical {
        op: LogicalOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
    Conditional {
        test: Box<Expr>,
        then: Box<Expr>,
        otherwise: Box<Expr>,
    },
    /// `typeof operand === 'name'` (or `!==` when `negated`).
    TypeIs {
        operand: Box<Expr>,
        name: String,
        negated: bool,
    },
    Paren(Box<Expr>),
    Array {
        items: Vec<Elem<Expr>>,
        layout: Layout,
    },
    Object {
        entries: Vec<Elem<(Key, Expr)>>,
        layout: Layout,
    },
    /// `await e`, at the `await` keyword (Go names its temporaries after the position).
    Await(Box<Expr>, Pos),
    /// `expr as T`: erased by every target except C#, which casts to a few of them.
    Cast {
        expr: Box<Expr>,
        to: CastTo,
    },
    /// `obj.name` on a local bound to `new X(..)`.
    Member {
        object: Box<Expr>,
        name: String,
    },
}

/// A source position as TypeScript reports it: 0-based line, 0-based UTF-16 column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pos {
    pub line: u32,
    pub col: u32,
}

/// The target of a cast, as far as any emitter distinguishes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CastTo {
    Any,
    String,
    AnyArray,
    StringArray,
    Other,
}

/// `this.name` / `super.name`. `is_method` is set by the resolve pass when `name` is a
/// method of the class or of the configured base class.
#[derive(Debug, Clone)]
pub struct Member {
    pub name: String,
    pub is_method: bool,
}

impl Member {
    pub fn new(name: impl Into<String>) -> Self {
        Member {
            name: name.into(),
            is_method: false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum UnaryOp {
    Not,
    Neg,
    Plus,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BinaryOp {
    LooseEq,
    LooseNe,
    StrictEq,
    StrictNe,
    Lt,
    Le,
    Gt,
    Ge,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    In,
    InstanceOf,
}

#[derive(Clone, Copy, Debug)]
pub enum LogicalOp {
    And,
    Or,
}

/// Visit every expression in `stmts`, children before parents.
pub fn walk_exprs_mut(stmts: &mut [Stmt], f: &mut impl FnMut(&mut Expr)) {
    for s in stmts {
        match s {
            Stmt::Let { init: Some(e), .. }
            | Stmt::Expr(e, _)
            | Stmt::Return(Some(e))
            | Stmt::Delete(e)
            | Stmt::Destructure { init: e, .. } => walk_expr_mut(e, f),
            Stmt::Assign { target, value, .. } => {
                walk_expr_mut(target, f);
                walk_expr_mut(value, f);
            }
            Stmt::If {
                branches,
                otherwise,
            } => {
                for (test, body) in branches {
                    walk_expr_mut(test, f);
                    walk_exprs_mut(body, f);
                }
                if let Some(body) = otherwise {
                    walk_exprs_mut(body, f);
                }
            }
            Stmt::ForRange {
                start, end, body, ..
            } => {
                walk_expr_mut(start, f);
                walk_expr_mut(end, f);
                walk_exprs_mut(body, f);
            }
            Stmt::While { test, body } => {
                walk_expr_mut(test, f);
                walk_exprs_mut(body, f);
            }
            Stmt::Try { body, handler, .. } => {
                walk_exprs_mut(body, f);
                walk_exprs_mut(handler, f);
            }
            Stmt::Throw { class, args } => {
                walk_expr_mut(class, f);
                args.iter_mut().for_each(|e| walk_expr_mut(e, f));
            }
            Stmt::Comment(_)
            | Stmt::Doc(_)
            | Stmt::Let { init: None, .. }
            | Stmt::Return(None)
            | Stmt::Break
            | Stmt::Rethrow(_)
            | Stmt::Continue => {}
        }
    }
}

pub fn walk_expr_mut(e: &mut Expr, f: &mut impl FnMut(&mut Expr)) {
    match e {
        Expr::Index { object, index } => {
            walk_expr_mut(object, f);
            walk_expr_mut(index, f);
        }
        Expr::Call { callee, args, .. } => {
            walk_expr_mut(callee, f);
            args.iter_mut().for_each(|a| walk_expr_mut(a, f));
        }
        Expr::Builtin { args, .. } | Expr::New { args, .. } => {
            args.iter_mut().for_each(|a| walk_expr_mut(a, f))
        }
        Expr::NewDynamic { class, args } => {
            walk_expr_mut(class, f);
            args.iter_mut().for_each(|a| walk_expr_mut(a, f));
        }
        Expr::Array { items, .. } => items.iter_mut().for_each(|i| {
            if let Elem::Item(a) = i {
                walk_expr_mut(a, f)
            }
        }),
        Expr::Object { entries, .. } => entries.iter_mut().for_each(|i| {
            if let Elem::Item((_, v)) = i {
                walk_expr_mut(v, f)
            }
        }),
        Expr::Unary { operand: x, .. }
        | Expr::Paren(x)
        | Expr::Await(x, _)
        | Expr::ThisIndex(x)
        | Expr::TypeIs { operand: x, .. }
        | Expr::Cast { expr: x, .. }
        | Expr::Member { object: x, .. } => walk_expr_mut(x, f),
        Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
            walk_expr_mut(left, f);
            walk_expr_mut(right, f);
        }
        Expr::Conditional {
            test,
            then,
            otherwise,
        } => {
            walk_expr_mut(test, f);
            walk_expr_mut(then, f);
            walk_expr_mut(otherwise, f);
        }
        _ => {}
    }
    f(e);
}
