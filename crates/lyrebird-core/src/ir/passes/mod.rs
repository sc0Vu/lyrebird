//! Per-target passes over the IR, run before emission.

mod python;

use super::{Expr, Module, Stmt, Type, walk_exprs_mut};
use crate::{Diagnostic, Options, Target};

/// Shared pass: mark `this.x` / `super.x` that name a method of the class or base class.
/// CCXT renames exactly these per target; properties and implicit API methods keep their names.
pub fn resolve_methods(module: &mut Module, options: &Options, parents: &[Module]) {
    let inherited: Vec<String> = parents
        .iter()
        .flat_map(|p| &p.classes)
        .flat_map(|c| c.methods.iter().map(|m| m.name.clone()))
        .collect();
    for class in &mut module.classes {
        let own: Vec<String> = class
            .methods
            .iter()
            .map(|m| m.name.clone())
            .chain(inherited.iter().cloned())
            .collect();
        let known = |name: &str| {
            own.iter().any(|m| m == name) || options.base_methods.iter().any(|m| m == name)
        };
        for method in &mut class.methods {
            walk_exprs_mut(&mut method.body, &mut |e| {
                if let Expr::ThisMember(m) | Expr::SuperMember(m) = e {
                    m.is_method = known(&m.name);
                }
            });
        }
    }
}

/// Per-target pass for the dynamic targets (Python, PHP), as CCXT's regex transpiler sees the
/// source: `x as T` is just `x`, and imported crypto helpers (`eddsa (..)`) are exchange methods.
///
/// CCXT snake_cases `this.f` only for the class's own methods, the base class's and a fixed list
/// (`getCommonRegexes`); other inherited methods keep their names (Python and PHP alias them).
pub fn dynamic(module: &mut Module, options: &Options) {
    for class in &mut module.classes {
        let own: Vec<String> = class.methods.iter().map(|m| m.name.clone()).collect();
        // Base methods match case-insensitively (`trimmedUnCamelCase`).
        let base = |name: &str| {
            options
                .base_methods
                .iter()
                .any(|m| m.eq_ignore_ascii_case(name))
        };
        let known = |name: &str| {
            own.iter().any(|m| m == name) || crate::runtime::CCXT_RENAMED.contains(&name)
        };
        for method in &mut class.methods {
            walk_exprs_mut(&mut method.body, &mut |e| {
                if let Expr::ThisMember(m) | Expr::SuperMember(m) = e {
                    m.is_method = (m.is_method && known(&m.name)) || base(&m.name);
                }
            });
        }
    }
    let mut f = |e: &mut Expr| match e {
        Expr::Cast { expr, .. } => {
            let inner = std::mem::replace(&mut **expr, Expr::Null);
            *e = inner;
        }
        Expr::Call { callee, .. } => {
            if let Expr::Ident(name) = &**callee
                && crate::runtime::is_base_function(name)
            {
                **callee = Expr::ThisMember(super::Member::new(name.as_str()));
            }
        }
        _ => {}
    };
    for class in &mut module.classes {
        for method in &mut class.methods {
            walk_exprs_mut(&mut method.body, &mut f);
            for p in &mut method.params {
                if let Some(d) = &mut p.default {
                    super::walk_expr_mut(d, &mut f);
                }
            }
        }
    }
}

/// Target-specific validation; empty means the module is emittable.
pub fn check(module: &Module, target: Target, source: &str) -> Vec<Diagnostic> {
    match target {
        Target::Python => python::check(module, source),
        // PHP takes every construct of the subset.
        Target::Php => Vec::new(),
        Target::CSharp | Target::Go | Target::Java | Target::Rust => Vec::new(),
    }
}

/// Per-target pass for C#, Java and Go, after ast-transpiler's `implicitAsyncTranspiling`: a
/// method that is not `async` but is declared to return a `Promise` is printed as `async`, and
/// a `this.f (..)` / `super.f (..)` call it returns is awaited.
pub fn implicit_async(module: &mut Module) {
    fn returns(stmts: &mut [Stmt]) {
        for s in stmts {
            match s {
                Stmt::Return(Some(e)) => {
                    if let Expr::Call { callee, layout, .. } = e
                        && matches!(**callee, Expr::ThisMember(_) | Expr::SuperMember(_))
                    {
                        let pos = layout.start;
                        let inner = std::mem::replace(e, Expr::Null);
                        *e = Expr::Await(Box::new(inner), pos);
                    }
                }
                Stmt::If {
                    branches,
                    otherwise,
                } => {
                    branches.iter_mut().for_each(|(_, b)| returns(b));
                    if let Some(b) = otherwise {
                        returns(b);
                    }
                }
                Stmt::ForRange { body, .. } | Stmt::While { body, .. } => returns(body),
                Stmt::Try { body, handler, .. } => {
                    returns(body);
                    returns(handler);
                }
                _ => {}
            }
        }
    }
    for class in &mut module.classes {
        for m in &mut class.methods {
            let promise = matches!(&m.ret, Some(Type::Generic(n, _)) if n == "Promise");
            if !m.is_async && promise {
                m.is_async = true;
                returns(&mut m.body);
            }
        }
    }
}
