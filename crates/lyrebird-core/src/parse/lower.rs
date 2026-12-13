//! TS AST -> IR. Subset gate: anything unrepresentable becomes a diagnostic.

use oxc_ast::ast as js;
use oxc_span::GetSpan;

use crate::diagnostics::{Diagnostic, Diagnostics, Span};
use crate::ir::*;
use crate::runtime::{self, Builtin};

pub fn lower(program: &js::Program, source: &str) -> Result<Module, Diagnostics> {
    let comments = program
        .comments
        .iter()
        .map(|c| (c.span.start, c.span.end))
        .collect();
    let mut l = Lower {
        source,
        diags: Vec::new(),
        comments,
        next_comment: 0,
        last_end: 0,
        instances: Vec::new(),
        depth: 0,
        loops: 0,
        try_loops: None,
        line_starts: std::iter::once(0)
            .chain(source.match_indices('\n').map(|(i, _)| i as u32 + 1))
            .collect(),
    };
    if let Some(d) = program.directives.first() {
        l.err(d.span, "unsupported: directive");
    }
    let mut classes = Vec::new();
    let (mut ws, mut rest_imports) = (false, Vec::new());
    for stmt in &program.body {
        if let js::Statement::ImportDeclaration(i) = stmt {
            let from = i.source.value.as_str().unwrap_or_default();
            if from.starts_with("../") {
                ws = true;
                for s in i.specifiers.iter().flatten() {
                    if let js::ImportDeclarationSpecifier::ImportDefaultSpecifier(d) = s
                        && let Some(name) = d.local.name.as_str().strip_suffix("Rest")
                    {
                        rest_imports.push(name.to_string());
                    }
                }
            }
        }
        let class = match stmt {
            js::Statement::ClassDeclaration(c) => Some(&**c),
            js::Statement::ExportDefaultDeclaration(d) => match &d.declaration {
                js::ExportDefaultDeclarationKind::ClassDeclaration(c) => Some(&**c),
                _ => None,
            },
            js::Statement::ExportDeclaration(d) => match &d.declaration {
                js::Declaration::ClassDeclaration(c) => Some(&**c),
                _ => None,
            },
            // Module wiring is regenerated per target from what the code uses.
            js::Statement::ImportDeclaration(_) => continue,
            js::Statement::EmptyStatement(_) => continue,
            _ => None,
        };
        match class {
            Some(c) => classes.extend(l.class(c)),
            None => l.err(
                stmt.span(),
                "unsupported: top-level statement (only class declarations and imports)",
            ),
        }
    }
    if l.diags.is_empty() {
        Ok(Module {
            classes,
            ws,
            rest_imports,
        })
    } else {
        Err(Diagnostics(l.diags))
    }
}

struct Lower<'s> {
    source: &'s str,
    diags: Vec<Diagnostic>,
    /// Comment spans in source order; `next_comment` is the first not yet consumed.
    comments: Vec<(u32, u32)>,
    next_comment: usize,
    /// End of the last lowered statement or literal entry, for trailing comments.
    last_end: u32,
    /// Locals of the current method bound to `new X(..)`: their members pass through.
    instances: Vec<String>,
    /// Nesting of statement blocks; 1 is a method body.
    depth: usize,
    /// Byte offset of each line start, for [`Pos`].
    line_starts: Vec<u32>,
    /// Loops entered so far, and the loop count at the innermost enclosing `try`.
    loops: usize,
    try_loops: Option<usize>,
}

fn span(s: oxc_span::Span) -> Span {
    Span {
        start: s.start,
        end: s.end,
    }
}

impl Lower<'_> {
    /// TypeScript's position of a byte offset: 0-based line, UTF-16 column.
    fn pos(&self, offset: u32) -> Pos {
        let line = self.line_starts.partition_point(|s| *s <= offset) - 1;
        let start = self.line_starts[line] as usize;
        let col = self.source[start..offset as usize].encode_utf16().count();
        Pos {
            line: line as u32,
            col: col as u32,
        }
    }

    fn err(&mut self, s: oxc_span::Span, msg: impl Into<String>) {
        self.diags
            .push(Diagnostic::error(self.source, span(s), msg));
    }

    /// Record a diagnostic and yield `None`.
    fn fail<T>(&mut self, s: oxc_span::Span, msg: impl Into<String>) -> Option<T> {
        self.err(s, msg);
        None
    }

    fn text(&self, start: u32, end: u32) -> &str {
        &self.source[start as usize..end as usize]
    }

    /// Consume comments starting before `pos`; returns `(start, end)` spans.
    fn take_comments(&mut self, pos: u32) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        while let Some(&(s, e)) = self.comments.get(self.next_comment) {
            if s >= pos {
                break;
            }
            out.push((s, e));
            self.next_comment += 1;
        }
        out
    }

    /// Line comments before `pos`, as IR comments (trailing when on the last code line).
    fn comments_before(&mut self, pos: u32) -> Vec<Comment> {
        let mut out = Vec::new();
        for (s, e) in self.take_comments(pos) {
            let raw = self.text(s, e);
            let Some(text) = raw.strip_prefix("//") else {
                self.err(
                    oxc_span::Span::new(s, e),
                    "unsupported: block comment inside a method",
                );
                continue;
            };
            let text = text.to_string();
            let line_start = self.source[..s as usize].rfind('\n').map_or(0, |i| i + 1);
            let column = self.source[line_start..s as usize].chars().count();
            let between = self.text(self.last_end.min(s), s);
            let trailing = (self.last_end > 0 && !between.contains('\n')).then(|| {
                let code = between.trim_end_matches([' ', '\t']);
                Trailing {
                    gap: between.len() - code.len(),
                    after_opener: code.is_empty()
                        && matches!(self.text(self.last_end - 1, self.last_end), "{" | "["),
                }
            });
            out.push(Comment {
                text,
                trailing,
                column,
            });
            self.last_end = e;
        }
        out
    }

    /// Line breaks of a list opening at `open` and closing at `close` (the bracket offsets).
    fn layout(&self, open: u32, items: &[Option<(u32, u32)>], close: u32) -> Layout {
        let mut prev = open + 1;
        let mut breaks = Vec::with_capacity(items.len());
        for item in items {
            match item {
                Some((s, e)) => {
                    breaks.push(self.text(prev, *s).contains('\n'));
                    prev = *e;
                }
                // A comment element: own-line comments break, trailing ones do not.
                None => breaks.push(true),
            }
        }
        let tail = self.text(prev.min(close), close);
        let inner = self.text(open + 1, close);
        Layout {
            breaks,
            close_break: tail.contains('\n'),
            trailing_comma: tail.trim_start().starts_with(','),
            pad_open: inner.starts_with([' ', '\t']),
            pad_close: inner.ends_with([' ', '\t']),
            start: Pos::default(),
        }
    }

    fn class(&mut self, c: &js::Class) -> Option<Class> {
        if !c.decorators.is_empty()
            || c.type_parameters.is_some()
            || !c.implements.is_empty()
            || c.r#abstract
        {
            return self.fail(
                c.span,
                "unsupported: class decorators, generics, implements or abstract",
            );
        }
        let Some(id) = &c.id else {
            return self.fail(c.span, "unsupported: anonymous class");
        };
        let extends = match &c.heritage {
            None => None,
            Some(h) => match &h.expression {
                js::Expression::Identifier(i) => Some(i.name.to_string()),
                e => return self.fail(e.span(), "unsupported: class extends non-identifier"),
            },
        };
        let mut methods = Vec::new();
        for elem in &c.body.body {
            match elem {
                js::ClassElement::MethodDefinition(m) => methods.extend(self.method(m)),
                e => self.err(e.span(), "unsupported: class member (only methods)"),
            }
        }
        self.take_comments(c.span.end);
        Some(Class {
            name: id.name.to_string(),
            extends,
            methods,
        })
    }

    /// The JSDoc block directly before `pos`, one trimmed string per line.
    fn jsdoc(&mut self, pos: u32) -> Vec<String> {
        let taken = self.take_comments(pos);
        match taken.last() {
            Some(&(s, e))
                if self.text(s, e).starts_with("/**") && self.text(e, pos).trim().is_empty() =>
            {
                self.text(s, e)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    fn method(&mut self, m: &js::MethodDefinition) -> Option<Method> {
        let doc = self.jsdoc(m.span.start);
        if m.kind != js::MethodDefinitionKind::Method {
            return self.fail(m.span, "unsupported: constructor, getter or setter");
        }
        if m.r#static || m.optional || !m.decorators.is_empty() {
            return self.fail(m.span, "unsupported: static, optional or decorated method");
        }
        let js::PropertyKey::StaticIdentifier(key) = &m.key else {
            return self.fail(m.key.span(), "unsupported: computed method name");
        };
        let f = &m.value;
        if f.generator || f.type_parameters.is_some() {
            return self.fail(f.span, "unsupported: generator or generic method");
        }
        if let Some(rest) = &f.params.rest {
            return self.fail(rest.span(), "unsupported: rest parameter");
        }
        let mut params = Vec::new();
        for p in &f.params.items {
            let js::BindingPattern::BindingIdentifier(id) = &p.pattern else {
                self.err(p.span, "unsupported: destructured parameter");
                continue;
            };
            let ty = match &p.type_annotation {
                Some(t) => Some(self.ty(&t.type_annotation)?),
                None => None,
            };
            let default = match &p.initializer {
                Some(e) => Some(self.expr(e)?),
                None => None,
            };
            params.push(Param {
                name: id.name.to_string(),
                span: span(id.span),
                ty,
                default,
                optional: p.optional,
            });
        }
        let ret = match &f.return_type {
            Some(t) => Some(self.ty(&t.type_annotation)?),
            None => None,
        };
        // An overload signature has no runtime behavior; CCXT drops it too.
        let body = f.body.as_ref()?;
        self.instances.clear();
        if let Some(d) = body.directives.first() {
            return self.fail(d.span, "unsupported: directive");
        }
        // Comments between the signature and the body's first token belong to no statement.
        // So does one trailing the body's `{`: CCXT's signature rewrite consumes that line.
        let eol = self.source[body.span.start as usize..]
            .find('\n')
            .map_or(body.span.end, |n| body.span.start + n as u32);
        self.take_comments(eol);
        self.last_end = body.span.start + 1;
        // A JSDoc opening the body documents the method, like one placed before it.
        let first = body
            .statements
            .first()
            .map_or(body.span.end, |s| s.span().start);
        let (doc, doc_inside) = match self.comments.get(self.next_comment) {
            Some(&(s, _)) if doc.is_empty() && s < first && self.text(s, s + 3) == "/**" => {
                let (s, e) = self.comments[self.next_comment];
                self.next_comment += 1;
                let lines = self
                    .text(s, e)
                    .lines()
                    .map(|l| l.trim().to_string())
                    .collect();
                (lines, true)
            }
            _ => (doc, false),
        };
        let body = self.block(&body.statements, body.span.end);
        Some(Method {
            name: key.name.to_string(),
            is_async: f.r#async,
            is_override: m.r#override,
            params,
            ret,
            doc,
            doc_inside,
            body,
        })
    }

    fn cast(&mut self, a: &js::TSAsExpression) -> Option<Expr> {
        use js::TSType as T;
        let to = match &a.type_annotation {
            T::TSAnyKeyword(_) => CastTo::Any,
            T::TSStringKeyword(_) => CastTo::String,
            T::TSArrayType(arr) => match arr.element_type {
                T::TSAnyKeyword(_) => CastTo::AnyArray,
                T::TSStringKeyword(_) => CastTo::StringArray,
                _ => CastTo::Other,
            },
            _ => CastTo::Other,
        };
        Some(Expr::Cast {
            expr: Box::new(self.expr(&a.expression)?),
            to,
        })
    }

    /// A simple annotation (`Str`, `string`, `Dict`) without diagnostics; None otherwise.
    fn ty_quiet(&self, t: &js::TSType) -> Option<Type> {
        use js::TSType as T;
        let name = match t {
            T::TSStringKeyword(_) => "string",
            T::TSNumberKeyword(_) => "number",
            T::TSBooleanKeyword(_) => "boolean",
            T::TSTypeReference(r) if r.type_arguments.is_none() => match &r.type_name {
                js::TSTypeName::IdentifierReference(id) => id.name.as_str(),
                _ => return None,
            },
            _ => return None,
        };
        Some(Type::Name(name.to_string()))
    }

    fn ty(&mut self, t: &js::TSType) -> Option<Type> {
        use js::TSType as T;
        let keyword = |name: &str| Some(Type::Name(name.to_string()));
        match t {
            T::TSAnyKeyword(_) => keyword("any"),
            T::TSBooleanKeyword(_) => keyword("boolean"),
            T::TSNumberKeyword(_) => keyword("number"),
            T::TSStringKeyword(_) => keyword("string"),
            T::TSObjectKeyword(_) => keyword("object"),
            T::TSUndefinedKeyword(_) => keyword("undefined"),
            T::TSNullKeyword(_) => keyword("null"),
            T::TSUnknownKeyword(_) => keyword("unknown"),
            T::TSVoidKeyword(_) => keyword("void"),
            T::TSArrayType(a) => Some(Type::Array(Box::new(self.ty(&a.element_type)?))),
            T::TSUnionType(u) => {
                let mut types = Vec::new();
                for t in &u.types {
                    types.push(self.ty(t)?);
                }
                Some(Type::Union(types))
            }
            T::TSTupleType(tt) => {
                let mut types = Vec::new();
                for el in &tt.element_types {
                    match el.as_ts_type() {
                        Some(t) => types.push(self.ty(t)?),
                        None => {
                            return self
                                .fail(el.span(), "unsupported: optional or rest tuple element");
                        }
                    }
                }
                Some(Type::Tuple(types))
            }
            T::TSTypeReference(r) => {
                let js::TSTypeName::IdentifierReference(name) = &r.type_name else {
                    return self.fail(r.span, "unsupported: qualified type name");
                };
                let name = name.name.to_string();
                match &r.type_arguments {
                    None => Some(Type::Name(name)),
                    Some(args) => {
                        let mut types = Vec::new();
                        for t in &args.params {
                            types.push(self.ty(t)?);
                        }
                        Some(Type::Generic(name, types))
                    }
                }
            }
            t => self.fail(t.span(), "unsupported: type annotation"),
        }
    }

    /// Statements of a block ending at `end`, with their comments.
    fn block(&mut self, stmts: &[js::Statement], end: u32) -> Vec<Stmt> {
        self.depth += 1;
        let mut out = Vec::new();
        for s in stmts {
            self.block_comments(s.span().start, &mut out);
            self.stmt(s, &mut out);
            self.last_end = s.span().end;
        }
        self.block_comments(end, &mut out);
        self.depth -= 1;
        out
    }

    /// Comments before `pos` in a block; a JSDoc in a method body becomes a `Doc`.
    fn block_comments(&mut self, pos: u32, out: &mut Vec<Stmt>) {
        while let Some(&(s, e)) = self.comments.get(self.next_comment) {
            if s >= pos {
                break;
            }
            if self.depth == 1 && self.text(s, s + 3) == "/**" {
                self.next_comment += 1;
                self.last_end = e;
                let raw = self.text(s, e);
                if raw.contains("null") {
                    self.err(
                        oxc_span::Span::new(s, e),
                        "unsupported: `null` in a block comment inside a method",
                    );
                    continue;
                }
                let lines = raw.lines().map(|l| l.trim().to_string()).collect();
                out.push(Stmt::Doc(lines));
            } else {
                out.extend(self.comments_before(s + 1).into_iter().map(Stmt::Comment));
            }
        }
    }

    /// Body of `if`/`else`/loops: a block or a single statement.
    fn body(&mut self, s: &js::Statement) -> Vec<Stmt> {
        match s {
            js::Statement::BlockStatement(b) => {
                self.last_end = b.span.start + 1;
                self.block(&b.body, b.span.end)
            }
            s => self.block(std::slice::from_ref(s), s.span().end),
        }
    }

    fn opt_expr(&mut self, e: Option<&js::Expression>) -> Result<Option<Expr>, ()> {
        match e {
            Some(e) => self.expr(e).map(Some).ok_or(()),
            None => Ok(None),
        }
    }

    fn stmt(&mut self, s: &js::Statement, out: &mut Vec<Stmt>) {
        match s {
            js::Statement::VariableDeclaration(v) => self.declaration(v, out),
            js::Statement::ExpressionStatement(e) => {
                if let Some(s) = self.expr_stmt(&e.expression) {
                    out.push(s);
                }
            }
            js::Statement::ReturnStatement(r) => {
                if let Ok(value) = self.opt_expr(r.argument.as_ref()) {
                    out.push(Stmt::Return(value));
                }
            }
            js::Statement::IfStatement(i) => {
                let mut branches = Vec::new();
                let mut cur = &**i;
                let otherwise = loop {
                    let test = self.expr(&cur.test);
                    let body = self.body(&cur.consequent);
                    if let Some(test) = test {
                        branches.push((test, body));
                    }
                    match &cur.alternate {
                        Some(js::Statement::IfStatement(next)) => cur = next,
                        Some(s) => break Some(self.body(s)),
                        None => break None,
                    }
                };
                out.push(Stmt::If {
                    branches,
                    otherwise,
                });
            }
            js::Statement::ForStatement(f) => {
                if let Some(s) = self.for_range(f) {
                    out.push(s);
                }
            }
            js::Statement::WhileStatement(w) => {
                let test = self.expr(&w.test);
                self.loops += 1;
                let body = self.body(&w.body);
                self.loops -= 1;
                if let Some(test) = test {
                    out.push(Stmt::While { test, body });
                }
            }
            js::Statement::TryStatement(t) => {
                let (Some(h), None) = (&t.handler, &t.finalizer) else {
                    return self.err(t.span, "unsupported: try without catch, or with finally");
                };
                let Some(js::BindingPattern::BindingIdentifier(var)) =
                    h.param.as_ref().map(|p| &p.pattern)
                else {
                    return self.err(h.span, "unsupported: catch without a plain binding");
                };
                self.last_end = t.block.span.start + 1;
                let outer = self.try_loops.replace(self.loops);
                let body = self.block(&t.block.body, t.block.span.end);
                self.try_loops = outer;
                self.last_end = h.body.span.start + 1;
                let handler = self.block(&h.body.body, h.body.span.end);
                out.push(Stmt::Try {
                    body,
                    catch_var: var.name.to_string(),
                    handler,
                });
            }
            js::Statement::EmptyStatement(_) => {}
            // Rust runs a `try` body in a closure, which a loop exit cannot leave.
            js::Statement::BreakStatement(b) if self.try_loops == Some(self.loops) => {
                self.err(b.span, "unsupported: break out of a try block")
            }
            js::Statement::ContinueStatement(c) if self.try_loops == Some(self.loops) => {
                self.err(c.span, "unsupported: continue out of a try block")
            }
            js::Statement::BreakStatement(b) if b.label.is_none() => out.push(Stmt::Break),
            js::Statement::ContinueStatement(c) if c.label.is_none() => out.push(Stmt::Continue),
            js::Statement::ThrowStatement(t) => {
                let js::Expression::NewExpression(n) = &t.argument else {
                    if let js::Expression::Identifier(e) = &t.argument {
                        out.push(Stmt::Rethrow(e.name.to_string()));
                        return;
                    }
                    return self.err(
                        t.span,
                        "unsupported: throw of non-`new`, non-identifier expression",
                    );
                };
                // `new E(..)`, or `new errors[k](..)` from a local table of classes.
                let class = match &n.callee {
                    js::Expression::Identifier(c) => Some(Expr::Ident(c.name.to_string())),
                    js::Expression::ComputedMemberExpression(m)
                        if matches!(m.object, js::Expression::Identifier(_)) =>
                    {
                        self.expr(&n.callee)
                    }
                    _ => {
                        return self.err(n.callee.span(), "unsupported: `new` of non-identifier");
                    }
                };
                if let (Some(class), Some(args)) = (class, self.args(&n.arguments)) {
                    out.push(Stmt::Throw { class, args });
                }
            }
            s => self.err(s.span(), format!("unsupported: {}", statement_kind(s))),
        }
    }

    fn declaration(&mut self, v: &js::VariableDeclaration, out: &mut Vec<Stmt>) {
        if v.kind == js::VariableDeclarationKind::Var || v.kind.is_using() {
            return self.err(
                v.span,
                "unsupported: `var`/`using` declaration (use const or let)",
            );
        }
        for d in &v.declarations {
            let Ok(init) = self.opt_expr(d.init.as_ref()) else {
                continue;
            };
            match (&d.id, init) {
                (js::BindingPattern::BindingIdentifier(id), init) => {
                    if let Some(Expr::New { .. }) = init {
                        self.instances.push(id.name.to_string());
                    }
                    let ty = match (&init, &d.type_annotation) {
                        (None, Some(t)) => match self.ty(&t.type_annotation) {
                            Some(t) => Some(t),
                            None => continue,
                        },
                        (Some(_), Some(t)) => self.ty_quiet(&t.type_annotation),
                        _ => None,
                    };
                    out.push(Stmt::Let {
                        name: id.name.to_string(),
                        span: span(id.span),
                        ty,
                        init,
                    })
                }
                (js::BindingPattern::ArrayPattern(p), Some(init)) if p.rest.is_none() => {
                    let mut names = Vec::new();
                    for el in &p.elements {
                        match el {
                            js::ArrayPatternElement::BindingIdentifier(id) => {
                                names.push(Some(id.name.to_string()))
                            }
                            js::ArrayPatternElement::Elision(_) => names.push(None),
                            _ => return self.err(p.span, "unsupported: array pattern element"),
                        }
                    }
                    out.push(Stmt::Destructure {
                        names,
                        init,
                        declare: true,
                    });
                }
                _ => self.err(d.span, "unsupported: destructuring declaration"),
            }
        }
    }

    /// `for (let i = start; i < end; i++)` only.
    fn for_range(&mut self, f: &js::ForStatement) -> Option<Stmt> {
        let unsupported = "unsupported: for loop (only `for (let i = a; i < b; i++)`)";
        let Some(js::ForStatementInit::VariableDeclaration(v)) = &f.init else {
            return self.fail(f.span, unsupported);
        };
        let [d] = v.declarations.as_slice() else {
            return self.fail(f.span, unsupported);
        };
        let (js::BindingPattern::BindingIdentifier(id), Some(init)) = (&d.id, &d.init) else {
            return self.fail(f.span, unsupported);
        };
        let var = id.name.as_str();
        let Some(js::Expression::BinaryExpression(test)) = &f.test else {
            return self.fail(f.span, unsupported);
        };
        let inclusive = match test.operator {
            js::BinaryOperator::LessThan => false,
            js::BinaryOperator::LessEqualThan => true,
            _ => return self.fail(f.span, unsupported),
        };
        let counts_up = match &f.update {
            Some(js::Expression::UpdateExpression(u)) => {
                u.operator == js::UpdateOperator::Increment
                    && matches!(&u.argument, js::SimpleAssignmentTarget::AssignmentTargetIdentifier(i) if i.name == var)
            }
            _ => false,
        };
        let tests_var = matches!(&test.left, js::Expression::Identifier(i) if i.name == var);
        if !counts_up || !tests_var {
            return self.fail(f.span, unsupported);
        }
        let start = self.expr(init)?;
        let end = self.expr(&test.right)?;
        self.loops += 1;
        let body = self.body(&f.body);
        self.loops -= 1;
        Some(Stmt::ForRange {
            var: var.to_string(),
            start,
            end,
            inclusive,
            body,
        })
    }

    fn expr_stmt(&mut self, e: &js::Expression) -> Option<Stmt> {
        match e {
            js::Expression::AssignmentExpression(a) => {
                use js::AssignmentOperator as A;
                let op = match a.operator {
                    A::Assign => AssignOp::Set,
                    A::Addition => AssignOp::Add,
                    A::Subtraction => AssignOp::Sub,
                    A::Multiplication => AssignOp::Mul,
                    A::Division => AssignOp::Div,
                    _ => {
                        return self.fail(
                            a.span,
                            format!("unsupported: assignment operator `{}`", a.operator.as_str()),
                        );
                    }
                };
                let target = match &a.left {
                    js::AssignmentTarget::AssignmentTargetIdentifier(i) => {
                        Expr::Ident(i.name.to_string())
                    }
                    js::AssignmentTarget::ArrayAssignmentTarget(p)
                        if p.rest.is_none() && a.operator == A::Assign =>
                    {
                        let mut names = Vec::new();
                        for el in &p.elements {
                            match el {
                                js::ArrayAssignmentTargetElement::AssignmentTargetIdentifier(i) => {
                                    names.push(Some(i.name.to_string()))
                                }
                                js::ArrayAssignmentTargetElement::Elision(_) => names.push(None),
                                _ => {
                                    return self
                                        .fail(p.span, "unsupported: array assignment element");
                                }
                            }
                        }
                        return Some(Stmt::Destructure {
                            names,
                            init: self.expr(&a.right)?,
                            declare: false,
                        });
                    }
                    t => match t.as_member_expression() {
                        Some(m) => self.member(m)?,
                        None => return self.fail(a.left.span(), "unsupported: assignment target"),
                    },
                };
                let value = self.expr(&a.right)?;
                Some(Stmt::Assign { target, op, value })
            }
            js::Expression::UpdateExpression(u) => {
                let js::SimpleAssignmentTarget::AssignmentTargetIdentifier(i) = &u.argument else {
                    return self.fail(u.span, "unsupported: update of non-identifier");
                };
                let op = match u.operator {
                    js::UpdateOperator::Increment => AssignOp::Add,
                    js::UpdateOperator::Decrement => AssignOp::Sub,
                };
                Some(Stmt::Assign {
                    target: Expr::Ident(i.name.to_string()),
                    op,
                    value: Expr::Num("1".into()),
                })
            }
            js::Expression::UnaryExpression(u) if u.operator == js::UnaryOperator::Delete => {
                Some(Stmt::Delete(self.expr(&u.argument)?))
            }
            e => Some(Stmt::Expr(self.expr(e)?, self.pos(e.span().start))),
        }
    }

    fn args(&mut self, args: &[js::Argument]) -> Option<Vec<Expr>> {
        let mut out = Vec::with_capacity(args.len());
        for a in args {
            match a.as_expression() {
                Some(e) => out.push(self.expr(e)?),
                None => return self.fail(a.span(), "unsupported: spread argument"),
            }
        }
        Some(out)
    }

    fn member(&mut self, m: &js::MemberExpression) -> Option<Expr> {
        match m {
            js::MemberExpression::StaticMemberExpression(s) => {
                if s.optional {
                    return self.fail(s.span, "unsupported: optional chaining");
                }
                let name = s.property.name.to_string();
                match &s.object {
                    js::Expression::ThisExpression(_) => Some(Expr::ThisMember(Member::new(name))),
                    js::Expression::Super(_) => Some(Expr::SuperMember(Member::new(name))),
                    js::Expression::Identifier(i) if self.instances.iter().any(|v| v == i.name.as_str()) => {
                        Some(Expr::Member { object: Box::new(Expr::Ident(i.name.to_string())), name })
                    }
                    obj if runtime::is_ws_property(&name) => {
                        Some(Expr::Member { object: Box::new(self.expr(obj)?), name })
                    }
                    obj => match runtime::property(&name) {
                        Some(builtin) => Some(Expr::Builtin { builtin, args: vec![self.expr(obj)?] }),
                        None => self.fail(
                            s.span,
                            format!("unsupported: property `.{name}` on non-`this` value (use bracket access)"),
                        ),
                    },
                }
            }
            js::MemberExpression::ComputedMemberExpression(c) => {
                if c.optional {
                    return self.fail(c.span, "unsupported: optional chaining");
                }
                let index = Box::new(self.expr(&c.expression)?);
                if let js::Expression::ThisExpression(_) = &c.object {
                    return Some(Expr::ThisIndex(index));
                }
                let object = Box::new(self.expr(&c.object)?);
                Some(Expr::Index { object, index })
            }
            js::MemberExpression::PrivateFieldExpression(p) => {
                self.fail(p.span, "unsupported: private field")
            }
        }
    }

    fn call(&mut self, c: &js::CallExpression) -> Option<Expr> {
        let mut e = self.call_inner(c)?;
        if let Expr::Call { layout, .. } = &mut e {
            // `f.call (this, ..)` drops its `this` argument.
            let bound = matches!(&c.callee, js::Expression::StaticMemberExpression(m) if m.property.name == "call")
                && matches!(c.arguments.first(), Some(js::Argument::ThisExpression(_)));
            let spans: Vec<_> = c
                .arguments
                .iter()
                .skip(usize::from(bound))
                .map(|a| Some((a.span().start, a.span().end)))
                .collect();
            // The `(` follows the callee.
            *layout = self.layout(c.callee.span().end, &spans, c.span.end - 1);
            layout.start = self.pos(c.span.start);
        }
        Some(e)
    }

    fn call_inner(&mut self, c: &js::CallExpression) -> Option<Expr> {
        if c.optional || c.type_arguments.is_some() {
            return self.fail(c.span, "unsupported: optional call or type arguments");
        }
        let args = self.args(&c.arguments)?;
        let builtin = |builtin: Builtin, args: Vec<Expr>| Some(Expr::Builtin { builtin, args });
        match &c.callee {
            // Imported crypto helpers: a plain call (Python and PHP route it through `this`).
            js::Expression::Identifier(f) if runtime::is_base_function(&f.name) => {
                Some(Expr::Call {
                    callee: Box::new(Expr::Ident(f.name.to_string())),
                    args,
                    layout: Layout::default(),
                })
            }
            js::Expression::Identifier(f) => match runtime::global_call(&f.name, args.len()) {
                Some(b) => builtin(b, args),
                None => self.fail(
                    c.callee.span(),
                    format!("unsupported: call of function `{}`", f.name),
                ),
            },
            js::Expression::StaticMemberExpression(m) => {
                let name = m.property.name.as_str();
                match &m.object {
                    js::Expression::ThisExpression(_) => Some(Expr::Call {
                        callee: Box::new(Expr::ThisMember(Member::new(name))),
                        args,
                        layout: Layout::default(),
                    }),
                    js::Expression::Super(_) => Some(Expr::Call {
                        callee: Box::new(Expr::SuperMember(Member::new(name))),
                        args,
                        layout: Layout::default(),
                    }),
                    // Builtins (e.g. `toString`) win over instance passthrough.
                    js::Expression::Identifier(i)
                        if self.instances.iter().any(|v| v == i.name.as_str())
                            && runtime::method(name, args.len()).is_none() =>
                    {
                        let object = Box::new(Expr::Ident(i.name.to_string()));
                        let callee = Box::new(Expr::Member {
                            object,
                            name: name.to_string(),
                        });
                        Some(Expr::Call {
                            callee,
                            args,
                            layout: Layout::default(),
                        })
                    }
                    js::Expression::Identifier(class)
                        if runtime::is_static_namespace(&class.name) =>
                    {
                        match runtime::static_call(&class.name, name, args.len()) {
                            Some(b) => builtin(b, args),
                            None => self.fail(
                                m.span,
                                format!(
                                    "unsupported: `{}.{name}` with {} argument(s)",
                                    class.name,
                                    args.len()
                                ),
                            ),
                        }
                    }
                    // `handler.call (this, a, b)`: call a method value bound to `this`.
                    js::Expression::Identifier(f)
                        if name == "call"
                            && matches!(
                                c.arguments.first(),
                                Some(js::Argument::ThisExpression(_))
                            ) =>
                    {
                        Some(Expr::Call {
                            callee: Box::new(Expr::Ident(f.name.to_string())),
                            args: args.into_iter().skip(1).collect(),
                            layout: Layout::default(),
                        })
                    }
                    obj if runtime::method(name, args.len()).is_none()
                        && runtime::is_ws_method(name) =>
                    {
                        let callee = Box::new(Expr::Member {
                            object: Box::new(self.expr(obj)?),
                            name: name.to_string(),
                        });
                        Some(Expr::Call { callee, args, layout: Layout::default() })
                    }
                    obj => match runtime::method(name, args.len()) {
                        Some(b) => {
                            let mut all = vec![self.expr(obj)?];
                            all.extend(args);
                            builtin(b, all)
                        }
                        None => self.fail(
                            m.span,
                            format!(
                                "unsupported: method `.{name}()` with {} argument(s)",
                                args.len()
                            ),
                        ),
                    },
                }
            }
            // `this[name](..)`: a method chosen at runtime.
            js::Expression::ComputedMemberExpression(m)
                if matches!(m.object, js::Expression::ThisExpression(_)) && !m.optional =>
            {
                let name = Box::new(self.expr(&m.expression)?);
                Some(Expr::Call {
                    callee: Box::new(Expr::ThisIndex(name)),
                    args,
                    layout: Layout::default(),
                })
            }
            e => self.fail(
                e.span(),
                "unsupported: call of non-method (only `this.f()`, `this[k]()`, `super.f()`, known builtins)",
            ),
        }
    }

    fn literal_str(&mut self, s: &js::StringLiteral) -> Option<String> {
        Some(self.text(s.span.start, s.span.end).to_string())
    }

    fn object(&mut self, o: &js::ObjectExpression) -> Option<Expr> {
        let mut entries = Vec::with_capacity(o.properties.len());
        let mut spans = Vec::with_capacity(o.properties.len());
        self.last_end = o.span.start + 1;
        for p in &o.properties {
            for c in self.comments_before(p.span().start) {
                entries.push(Elem::Comment(c));
                spans.push(None);
            }
            let js::ObjectPropertyKind::ObjectProperty(p) = p else {
                return self.fail(p.span(), "unsupported: object spread or method");
            };
            if p.shorthand {
                return self.fail(p.span, "unsupported: shorthand property");
            }
            let key = match &p.key {
                js::PropertyKey::StaticIdentifier(i) => Key::Ident(i.name.to_string()),
                js::PropertyKey::StaticStringLiteral(s) => Key::Quoted(self.literal_str(s)?),
                k => return self.fail(k.span(), "unsupported: computed or numeric object key"),
            };
            entries.push(Elem::Item((key, self.expr(&p.value)?)));
            spans.push(Some((p.span.start, p.span.end)));
            self.last_end = p.span.end;
        }
        let end = o.span.end - 1;
        let mut layout = self.layout(o.span.start, &spans, end);
        for c in self.comments_before(o.span.end) {
            entries.push(Elem::Comment(c));
            layout.breaks.push(true);
        }
        Some(Expr::Object { entries, layout })
    }

    fn array(&mut self, a: &js::ArrayExpression) -> Option<Expr> {
        let mut items = Vec::with_capacity(a.elements.len());
        let mut spans = Vec::with_capacity(a.elements.len());
        self.last_end = a.span.start + 1;
        for el in &a.elements {
            for c in self.comments_before(el.span().start) {
                items.push(Elem::Comment(c));
                spans.push(None);
            }
            match el.as_expression() {
                Some(e) => items.push(Elem::Item(self.expr(e)?)),
                None => return self.fail(el.span(), "unsupported: array spread or hole"),
            }
            spans.push(Some((el.span().start, el.span().end)));
            self.last_end = el.span().end;
        }
        let mut layout = self.layout(a.span.start, &spans, a.span.end - 1);
        for c in self.comments_before(a.span.end) {
            items.push(Elem::Comment(c));
            layout.breaks.push(true);
        }
        Some(Expr::Array { items, layout })
    }

    /// `typeof x === 'name'` / `!==`.
    fn type_is(&mut self, b: &js::BinaryExpression) -> Option<Option<Expr>> {
        let (js::Expression::UnaryExpression(u), js::Expression::StringLiteral(name)) =
            (&b.left, &b.right)
        else {
            return Some(None);
        };
        if u.operator != js::UnaryOperator::Typeof {
            return Some(None);
        }
        use js::BinaryOperator as B;
        let negated = match b.operator {
            B::StrictEquality | B::Equality => false,
            B::StrictInequality | B::Inequality => true,
            _ => return self.fail(b.span, "unsupported: `typeof` outside an equality test"),
        };
        let name = name.value.as_str().unwrap_or_default().to_string();
        if ![
            "undefined",
            "number",
            "boolean",
            "string",
            "object",
            "function",
        ]
        .contains(&name.as_str())
        {
            return self.fail(
                b.right.span(),
                format!("unsupported: typeof check for '{name}'"),
            );
        }
        Some(Some(Expr::TypeIs {
            operand: Box::new(self.expr(&u.argument)?),
            name,
            negated,
        }))
    }

    fn expr(&mut self, e: &js::Expression) -> Option<Expr> {
        use js::Expression as E;
        Some(match e {
            E::BooleanLiteral(b) => Expr::Bool(b.value),
            E::NullLiteral(_) => Expr::Null,
            E::NumericLiteral(n) => Expr::Num(self.text(n.span.start, n.span.end).to_string()),
            E::StringLiteral(s) => Expr::Str(self.literal_str(s)?),
            E::Identifier(i) if i.name == "undefined" => Expr::Undefined,
            E::Identifier(i) => Expr::Ident(i.name.to_string()),
            E::ThisExpression(_) => Expr::This,
            E::ParenthesizedExpression(p) => match &p.expression {
                // `(x as T)` -> `x`, as CCXT drops the parentheses of a bare cast to a one-word
                // type; `(x as T[])` keeps them.
                E::TSAsExpression(a)
                    if matches!(a.expression, E::Identifier(_))
                        && !matches!(a.type_annotation, js::TSType::TSArrayType(_)) =>
                {
                    self.cast(a)?
                }
                inner => Expr::Paren(Box::new(self.expr(inner)?)),
            },
            E::TSAsExpression(a) => self.cast(a)?,
            E::TSNonNullExpression(a) => self.expr(&a.expression)?,
            E::AwaitExpression(a) => {
                Expr::Await(Box::new(self.expr(&a.argument)?), self.pos(a.span.start))
            }
            E::ArrayExpression(a) => self.array(a)?,
            E::ObjectExpression(o) => self.object(o)?,
            E::ConditionalExpression(c) => Expr::Conditional {
                test: Box::new(self.expr(&c.test)?),
                then: Box::new(self.expr(&c.consequent)?),
                otherwise: Box::new(self.expr(&c.alternate)?),
            },
            E::NewExpression(n) => {
                let E::Identifier(class) = &n.callee else {
                    if let E::ComputedMemberExpression(m) = &n.callee
                        && matches!(m.object, E::Identifier(_))
                    {
                        return Some(Expr::NewDynamic {
                            class: Box::new(self.expr(&n.callee)?),
                            args: self.args(&n.arguments)?,
                        });
                    }
                    return self.fail(n.callee.span(), "unsupported: `new` of non-identifier");
                };
                Expr::New {
                    class: class.name.to_string(),
                    args: self.args(&n.arguments)?,
                }
            }
            E::UnaryExpression(u) => {
                let op = match u.operator {
                    js::UnaryOperator::LogicalNot => UnaryOp::Not,
                    js::UnaryOperator::UnaryNegation => UnaryOp::Neg,
                    js::UnaryOperator::UnaryPlus => UnaryOp::Plus,
                    op => {
                        return self.fail(
                            u.span,
                            format!("unsupported: unary operator `{}`", op.as_str()),
                        );
                    }
                };
                Expr::Unary {
                    op,
                    operand: Box::new(self.expr(&u.argument)?),
                }
            }
            E::BinaryExpression(b) => {
                if let Some(t) = self.type_is(b)? {
                    return Some(t);
                }
                use js::BinaryOperator as B;
                let op = match b.operator {
                    B::Equality => BinaryOp::LooseEq,
                    B::Inequality => BinaryOp::LooseNe,
                    B::StrictEquality => BinaryOp::StrictEq,
                    B::StrictInequality => BinaryOp::StrictNe,
                    B::LessThan => BinaryOp::Lt,
                    B::LessEqualThan => BinaryOp::Le,
                    B::GreaterThan => BinaryOp::Gt,
                    B::GreaterEqualThan => BinaryOp::Ge,
                    B::Addition => BinaryOp::Add,
                    B::Subtraction => BinaryOp::Sub,
                    B::Multiplication => BinaryOp::Mul,
                    B::Division => BinaryOp::Div,
                    B::Remainder => BinaryOp::Mod,
                    B::In => BinaryOp::In,
                    B::Instanceof => BinaryOp::InstanceOf,
                    op => {
                        return self.fail(
                            b.span,
                            format!("unsupported: binary operator `{}`", op.as_str()),
                        );
                    }
                };
                let left = Box::new(self.expr(&b.left)?);
                let right = Box::new(self.expr(&b.right)?);
                Expr::Binary { op, left, right }
            }
            E::LogicalExpression(l) => {
                let op = match l.operator {
                    js::LogicalOperator::And => LogicalOp::And,
                    js::LogicalOperator::Or => LogicalOp::Or,
                    js::LogicalOperator::Coalesce => return self.fail(l.span, "unsupported: `??`"),
                };
                let left = Box::new(self.expr(&l.left)?);
                let right = Box::new(self.expr(&l.right)?);
                Expr::Logical { op, left, right }
            }
            E::CallExpression(c) => self.call(c)?,
            e => match e.as_member_expression() {
                Some(m) => self.member(m)?,
                None => return self.fail(e.span(), "unsupported: expression"),
            },
        })
    }
}

fn statement_kind(s: &js::Statement) -> &'static str {
    use js::Statement as S;
    match s {
        S::BlockStatement(_) => "bare block",
        S::BreakStatement(_) | S::ContinueStatement(_) => "labeled break/continue",
        S::DoWhileStatement(_) => "do-while",
        S::ForInStatement(_) => "for-in",
        S::ForOfStatement(_) => "for-of",
        S::SwitchStatement(_) => "switch",
        S::LabeledStatement(_) => "labeled statement",
        S::FunctionDeclaration(_) => "nested function",
        S::ClassDeclaration(_) => "nested class",
        _ => "statement",
    }
}
