//! Drive oxc to a TS AST, then lower to IR.

mod lower;

use oxc_allocator::Allocator;
use oxc_ast::ast as js;
use oxc_parser::Parser;
use oxc_span::{GetSpan, SourceType};

use crate::diagnostics::{Diagnostic, Diagnostics, Span};
use crate::ir::Module;

pub fn parse(source: &str) -> Result<Module, Diagnostics> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::ts()).parse();
    if ret.diagnostics.has_errors() {
        return Err(parse_errors(source, &ret.diagnostics));
    }
    lower::lower(&ret.program, source)
}

/// The first class's parent and the module its default import comes from
/// (`import bitoproRest from '../bitopro.js'` gives `../bitopro.js`). Lenient: no subset check.
pub fn parent_import(source: &str) -> Option<(String, Option<String>)> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::ts()).parse();
    let mut parent = None;
    for stmt in &ret.program.body {
        let class = match stmt {
            js::Statement::ClassDeclaration(c) => c,
            js::Statement::ExportDefaultDeclaration(d) => match &d.declaration {
                js::ExportDefaultDeclarationKind::ClassDeclaration(c) => c,
                _ => continue,
            },
            _ => continue,
        };
        if let Some(h) = &class.heritage
            && let js::Expression::Identifier(id) = &h.expression
        {
            parent = Some(id.name.to_string());
            break;
        }
    }
    let parent = parent?;
    let from = ret.program.body.iter().find_map(|stmt| {
        let js::Statement::ImportDeclaration(i) = stmt else {
            return None;
        };
        i.specifiers.as_ref()?.iter().find_map(|s| match s {
            js::ImportDeclarationSpecifier::ImportDefaultSpecifier(d)
                if d.local.name.as_str() == parent =>
            {
                i.source.value.as_str().map(str::to_string)
            }
            _ => None,
        })
    });
    Some((parent, from))
}

/// Names of function-valued members of every class in `source`: methods, plus fields
/// initialized with an identifier or function (CCXT's `safeString = safeString;`).
/// Lenient: the base file need not be in the subset.
pub fn base_methods(source: &str) -> Result<Vec<String>, Diagnostics> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::ts()).parse();
    if ret.diagnostics.has_errors() {
        return Err(parse_errors(source, &ret.diagnostics));
    }
    let mut names = Vec::new();
    for stmt in &ret.program.body {
        let class = match stmt {
            js::Statement::ClassDeclaration(c) => c,
            js::Statement::ExportDefaultDeclaration(d) => match &d.declaration {
                js::ExportDefaultDeclarationKind::ClassDeclaration(c) => c,
                _ => continue,
            },
            js::Statement::ExportDeclaration(d) => match &d.declaration {
                js::Declaration::ClassDeclaration(c) => c,
                _ => continue,
            },
            _ => continue,
        };
        for elem in &class.body.body {
            let (key, is_fn) = match elem {
                js::ClassElement::MethodDefinition(m) => (&m.key, true),
                js::ClassElement::PropertyDefinition(p) => {
                    (&p.key, is_function_value(p.value.as_ref()))
                }
                _ => continue,
            };
            if let (js::PropertyKey::StaticIdentifier(id), true) = (key, is_fn) {
                names.push(id.name.to_string());
            }
        }
    }
    Ok(names)
}

/// Each base-class method's parameters: whether each one has a default.
pub fn base_params(source: &str) -> Result<Vec<(String, Vec<bool>)>, Diagnostics> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::ts()).parse();
    if ret.diagnostics.has_errors() {
        return Err(parse_errors(source, &ret.diagnostics));
    }
    let mut out = Vec::new();
    for stmt in &ret.program.body {
        let class = match stmt {
            js::Statement::ClassDeclaration(c) => c,
            js::Statement::ExportDefaultDeclaration(d) => match &d.declaration {
                js::ExportDefaultDeclarationKind::ClassDeclaration(c) => c,
                _ => continue,
            },
            js::Statement::ExportDeclaration(d) => match &d.declaration {
                js::Declaration::ClassDeclaration(c) => c,
                _ => continue,
            },
            _ => continue,
        };
        for elem in &class.body.body {
            if let js::ClassElement::MethodDefinition(m) = elem
                && let js::PropertyKey::StaticIdentifier(id) = &m.key
            {
                let params = m.value.params.items.iter();
                let defaults = params
                    .map(|p| p.initializer.is_some() || p.optional)
                    .collect();
                out.push((id.name.to_string(), defaults));
            }
        }
    }
    Ok(out)
}

/// Each method's declared `Promise<T>` return, as `T`'s source text (CCXT's
/// `ts/src/abstract/<exchange>.ts`: `publicGetTime (params = {}): Promise<Dict>`).
pub fn api_returns(source: &str) -> Result<Vec<(String, String)>, Diagnostics> {
    let allocator = Allocator::default();
    let ret = Parser::new(&allocator, source, SourceType::ts()).parse();
    if ret.diagnostics.has_errors() {
        return Err(parse_errors(source, &ret.diagnostics));
    }
    let mut out = Vec::new();
    for stmt in &ret.program.body {
        let js::Statement::ClassDeclaration(class) = stmt else {
            continue;
        };
        for elem in &class.body.body {
            if let js::ClassElement::MethodDefinition(m) = elem
                && let js::PropertyKey::StaticIdentifier(id) = &m.key
                && let Some(t) = &m.value.return_type
                && let js::TSType::TSTypeReference(r) = &t.type_annotation
                && let Some(args) = &r.type_arguments
                && let [arg] = args.params.as_slice()
            {
                let span = arg.span();
                let text = &source[span.start as usize..span.end as usize];
                out.push((id.name.to_string(), text.to_string()));
            }
        }
    }
    Ok(out)
}

fn is_function_value(value: Option<&js::Expression>) -> bool {
    match value {
        Some(js::Expression::Identifier(i)) => i.name != "undefined",
        Some(
            js::Expression::ArrowFunctionExpression(_) | js::Expression::FunctionExpression(_),
        ) => true,
        _ => false,
    }
}

fn parse_errors(source: &str, diagnostics: &oxc_diagnostics::Diagnostics) -> Diagnostics {
    Diagnostics(
        diagnostics
            .errors()
            .map(|d| {
                let span = d.labels.first().map_or(Span::default(), |l| Span {
                    start: l.offset(),
                    end: l.offset() + l.len(),
                });
                Diagnostic::error(source, span, format!("parse error: {}", d.message))
            })
            .collect(),
    )
}
