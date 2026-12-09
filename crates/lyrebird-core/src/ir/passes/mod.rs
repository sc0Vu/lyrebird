//! Per-target passes over the IR, run before emission.

mod python;

use super::{Expr, Module, walk_exprs_mut};
use crate::{Diagnostic, Options, Target};

/// Shared pass: mark `this.x` / `super.x` that name a method of the class or base class.
/// CCXT renames exactly these per target; properties and implicit API methods keep their names.
pub fn resolve_methods(module: &mut Module, options: &Options) {
    for class in &mut module.classes {
        let own: Vec<String> = class.methods.iter().map(|m| m.name.clone()).collect();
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
pub fn dynamic(module: &mut Module) {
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
