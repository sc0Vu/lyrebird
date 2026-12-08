use crate::Diagnostic;
use crate::diagnostics::Span;
use crate::ir::{Module, Stmt};
use crate::runtime::python::{is_reserved, type_supported};

/// Reject what Python cannot express: keyword names, unmappable annotations.
pub fn check(module: &Module, source: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut flag = |name: &str, span: Span| {
        if is_reserved(name) {
            out.push(Diagnostic::error(
                source,
                span,
                format!("unsupported: `{name}` is reserved in python"),
            ));
        }
    };
    for class in &module.classes {
        for method in &class.methods {
            for p in &method.params {
                flag(&p.name, p.span);
            }
            walk(&method.body, &mut flag);
        }
    }
    for class in &module.classes {
        for method in &class.methods {
            for p in &method.params {
                if p.ty.as_ref().is_some_and(|t| !type_supported(t)) {
                    out.push(Diagnostic::error(
                        source,
                        p.span,
                        "unsupported: parameter type has no python annotation",
                    ));
                }
            }
        }
    }
    out
}

fn walk(stmts: &[Stmt], flag: &mut impl FnMut(&str, Span)) {
    for s in stmts {
        match s {
            Stmt::Let { name, span, .. } => flag(name, *span),
            Stmt::If {
                branches,
                otherwise,
            } => {
                for (_, body) in branches {
                    walk(body, flag);
                }
                if let Some(body) = otherwise {
                    walk(body, flag);
                }
            }
            Stmt::ForRange { body, .. } | Stmt::While { body, .. } => walk(body, flag),
            Stmt::Try { body, handler, .. } => {
                walk(body, flag);
                walk(handler, flag);
            }
            _ => {}
        }
    }
}
