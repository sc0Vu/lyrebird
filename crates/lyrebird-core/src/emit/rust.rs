//! Untyped Rust, as CCXT v4.5.78 generates `rust/ccxt-base/src/exchanges/<ex>.rs`: every value
//! is a `Value`, base helpers are `ExchangeBase` trait methods, optional parameters travel in an
//! `optional_args: &[Value]` slice, and a subclass embeds its parent Core (Go-style).

use std::collections::{HashMap, HashSet};

use crate::Options;
use crate::ir::*;
use crate::runtime::{Builtin, js_number_text, js_string_value, rust as rt};

pub fn emit(module: &Module, options: &Options, parents: &[Module]) -> String {
    module
        .classes
        .iter()
        .map(|c| Rust::new(c, options, parents).file(c))
        .collect::<Vec<_>>()
        .join("\n")
}

const IND: &str = "    ";

fn pad(level: usize) -> String {
    IND.repeat(level)
}

/// A printed method's dispatch shape (`collectExchangeMethodSignatures`).
struct Sig {
    name: String,
    is_async: bool,
    /// Fixed `Value` params, then whether an `optional_args` slice follows.
    fixed: usize,
    slice: bool,
    returns_value: bool,
}

struct Rust<'a> {
    #[allow(dead_code)]
    options: &'a Options,
    core: String,
    /// `crate::exchanges::<p>::<P>Core` for a subclass of another exchange.
    parent: Option<String>,
    /// Methods with an optional parameter, the parents' first: name → required count. CCXT's
    /// printer keeps this table (`methodSignatures`) across files, so a parent's entries apply.
    own_optional: HashMap<String, usize>,
    /// Snake names of the class's own methods.
    own_names: HashSet<String>,
    /// Methods each parent level defines, nearest first (`parentChainHops`).
    parent_hops: Vec<HashSet<String>>,
    /// Async methods, base and own, after propagation.
    asyncs: HashSet<String>,
    for_counter: usize,
    ws_counter: usize,
    /// Sync methods that need `&mut self` (`promoteSelfMutMethods`).
    muts: HashSet<String>,
}

/// `p = default` or `p?`.
fn is_optional(p: &Param) -> bool {
    p.default.is_some() || p.optional
}

fn has_value_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Return(Some(_)) => true,
        Stmt::If {
            branches,
            otherwise,
        } => {
            branches.iter().any(|(_, b)| has_value_return(b))
                || otherwise.as_deref().is_some_and(has_value_return)
        }
        Stmt::ForRange { body, .. } | Stmt::While { body, .. } => has_value_return(body),
        Stmt::Try { body, handler, .. } => has_value_return(body) || has_value_return(handler),
        _ => false,
    })
}

/// Whether the printed body awaits: an `await`, or a call to an async method.
fn awaits(stmts: &[Stmt], asyncs: &HashSet<String>) -> bool {
    let mut found = false;
    let mut body = stmts.to_vec();
    walk_exprs_mut(&mut body, &mut |e| match e {
        Expr::Await(..) => found = true,
        Expr::Call { callee, .. } => {
            if let Expr::ThisMember(m) = &**callee
                && asyncs.contains(&rt::snake(&m.name))
            {
                found = true;
            }
        }
        _ => {}
    });
    found
}

impl<'a> Rust<'a> {
    fn new(class: &Class, options: &'a Options, parents: &[Module]) -> Self {
        let parent = class
            .extends
            .as_deref()
            .filter(|p| *p != "Exchange")
            .map(|p| {
                format!(
                    "crate::exchanges::{}::{}Core",
                    p.to_lowercase(),
                    rt::capitalize(p)
                )
            });
        let parent_classes: Vec<&Class> =
            parents.iter().filter_map(|m| m.classes.first()).collect();
        let mut own_optional = HashMap::new();
        for c in parent_classes.iter().rev().copied().chain([class]) {
            for m in &c.methods {
                if m.params.iter().any(is_optional) {
                    let required = m.params.iter().filter(|p| !is_optional(p)).count();
                    own_optional.insert(m.name.clone(), required);
                }
            }
        }
        let parent_hops = parent_classes
            .iter()
            .map(|c| c.methods.iter().map(|m| rt::snake(&m.name)).collect())
            .collect();
        let own_names = class.methods.iter().map(|m| rt::snake(&m.name)).collect();
        let mut asyncs: HashSet<String> = crate::runtime::rust::base_asyncs();
        for n in ["call_method", "fetch", "load_markets", "throttle"] {
            asyncs.insert(n.into());
        }
        for m in class.methods.iter().filter(|m| m.is_async) {
            asyncs.insert(rt::snake(&m.name));
        }
        loop {
            let before = asyncs.len();
            for m in &class.methods {
                let name = rt::snake(&m.name);
                if !asyncs.contains(&name) && awaits(&m.body, &asyncs) {
                    asyncs.insert(name);
                }
            }
            if asyncs.len() == before {
                break;
            }
        }
        Rust {
            options,
            core: format!("{}Core", rt::capitalize(&class.name)),
            parent,
            own_optional,
            own_names,
            parent_hops,
            asyncs,
            for_counter: 0,
            ws_counter: 0,
            muts: mut_methods(class),
        }
    }

    fn sig(&self, m: &Method) -> Sig {
        let name = rt::snake(&m.name);
        let is_async = self.asyncs.contains(&name);
        let returns_value = m.is_async
            || !matches!(&m.ret, Some(Type::Name(n)) if n == "void") && has_value_return(&m.body);
        Sig {
            name,
            is_async,
            fixed: m.params.iter().filter(|p| !is_optional(p)).count(),
            slice: m.params.iter().any(is_optional),
            returns_value,
        }
    }

    fn file(&mut self, class: &Class) -> String {
        let sigs: Vec<Sig> = class.methods.iter().map(|m| self.sig(m)).collect();
        let methods: Vec<String> = class.methods.iter().map(|m| self.method(m)).collect();
        let core = &self.core;
        let (field, init, deref, deref_mut) = match &self.parent {
            Some(p) => (
                format!("    pub parent: {p},"),
                format!("Self {{ parent: {p}::new(config) }}"),
                "std::ops::Deref::deref(&self.parent)".to_string(),
                "std::ops::DerefMut::deref_mut(&mut self.parent)".to_string(),
            ),
            None => (
                "    pub exchange: crate::exchange::Exchange,".to_string(),
                "Self { exchange: crate::exchange::Exchange::new(config) }".to_string(),
                "&self.exchange".to_string(),
                "&mut self.exchange".to_string(),
            ),
        };
        let header = "// PLEASE DO NOT EDIT THIS FILE, IT IS GENERATED AND WILL BE OVERWRITTEN:
// https://github.com/ccxt/ccxt/blob/master/CONTRIBUTING.md#how-to-contribute-code
";
        let uses = "#![allow(unused, non_snake_case, clippy::all)]
use crate::Value;
use crate::get_value;
use crate::runtime::*;
// Base methods are now trait methods (review #1: static dispatch). Bring the
// traits into scope so `self.market(...)`, `self.safe_market(...)`,
// `self.load_markets(...)`, … on this Core resolve to the base defaults.
use crate::exchange_generated::ExchangeBase;
use crate::exchange::ExchangeRuntime;
";
        let derived = self.derived_impl(&sigs);
        let dispatch = self.dispatch_impl(&sigs);
        let struct_decl = format!(
            "
pub struct {core} {{
{field}
}}

impl {core} {{
    pub fn new(config: Option<crate::Value>) -> Self {{
        let mut s = {init};
        s.init();
        s
    }}

    pub fn init(&mut self) {{
        let described = {core}::describe(self);
        self.initialize_properties(described);
        <Self as crate::exchange_generated::ExchangeBase>::after_construct(self);
    }}

    /// Compatibility no-op. The old pointer-based dispatch needed a post-move
    /// `bind()`; static trait dispatch (review #1) needs no binding, so this
    /// just exists so callers that still call it keep compiling.
    #[inline]
    pub fn bind(&mut self) {{}}
}}

{derived}

{dispatch}

impl std::ops::Deref for {core} {{
    type Target = crate::exchange::Exchange;
    fn deref(&self) -> &crate::exchange::Exchange {{ {deref} }}
}}

impl std::ops::DerefMut for {core} {{
    fn deref_mut(&mut self) -> &mut crate::exchange::Exchange {{ {deref_mut} }}
}}
"
        );
        let content = format!("impl {core} {{\n{}\n}}\n", methods.join("\n\n"));
        [header, uses, &struct_decl, &content].join("\n")
    }

    /// `impl DerivedExchange`: a subclass forwards every slot it does not define to its parent.
    fn derived_impl(&self, sigs: &[Sig]) -> String {
        let core = &self.core;
        let mut out = vec![format!(
            "impl crate::exchange::DerivedExchange for {core} {{"
        )];
        for (name, args) in rt::TRAIT_SLOTS {
            let params: Vec<String> = args.iter().map(|a| format!("{a}: crate::Value")).collect();
            let params = params.join(", ");
            let own = sigs
                .iter()
                .find(|s| s.name == *name && !s.is_async && s.returns_value);
            let Some(own) = own else {
                if self.parent.is_some() {
                    let fwd = args.join(", ");
                    let sep = if fwd.is_empty() { "" } else { ", " };
                    out.push(format!("    fn {name}(&self, {params}) -> crate::Value {{"));
                    out.push(format!(
                        "        crate::exchange::DerivedExchange::{name}(&self.parent{sep}{fwd})"
                    ));
                    out.push("    }".into());
                }
                continue;
            };
            let mut call: Vec<String> = Vec::new();
            for i in 0..own.fixed {
                call.push(
                    args.get(i)
                        .map_or("crate::Value::Null".into(), |a| a.to_string()),
                );
            }
            if own.slice {
                let rest: Vec<String> = args
                    .iter()
                    .skip(own.fixed)
                    .map(|a| format!("{a}.clone()"))
                    .collect();
                call.push(format!("&[{}]", rest.join(", ")));
            }
            out.push(format!("    fn {name}(&self, {params}) -> crate::Value {{"));
            out.push(format!(
                "        // Forward to the inherent method on {core}."
            ));
            out.push(format!("        {core}::{name}(self, {})", call.join(", ")));
            out.push("    }".into());
        }
        out.push("}".into());
        out.join("\n")
    }

    /// `impl ExchangeBase { call_dynamic }`: one sorted arm per dispatchable method.
    fn dispatch_impl(&self, sigs: &[Sig]) -> String {
        let mut arms: Vec<String> = Vec::new();
        for s in sigs {
            if !s.returns_value && !s.is_async || s.name == "describe" {
                continue;
            }
            let mut args: Vec<String> = (0..s.fixed)
                .map(|i| format!("args.get({i}).cloned().unwrap_or(crate::Value::Null)"))
                .collect();
            if s.slice {
                args.push(format!(
                    "&args.get({}..).unwrap_or(&[]).to_vec()[..]",
                    s.fixed
                ));
            }
            let call = format!(
                "self.{}({}){}",
                s.name,
                args.join(", "),
                if s.is_async { ".await" } else { "" }
            );
            let arm = if s.returns_value {
                call
            } else {
                format!("{{ {call}; crate::Value::Null }}")
            };
            arms.push(format!("                \"{}\" => {arm},", s.name));
        }
        arms.sort();
        let fallthrough = if self.parent.is_some() {
            "                // Go-style inheritance: an un-overridden method dispatches to the parent core.\n                _ => crate::exchange_generated::ExchangeBase::call_dynamic(&mut self.parent, method, args).await,"
        } else {
            "                // Fall through to the base-only methods (cancelOrderWithClientOrderId, …).\n                _ => self.call_dynamic_base(method, args).await,"
        };
        format!(
            "impl crate::exchange_generated::ExchangeBase for {} {{
    fn call_dynamic<'a>(&'a mut self, method: &'a str, args: Vec<crate::Value>)
        -> std::pin::Pin<Box<dyn std::future::Future<Output = crate::Value> + Send + 'a>>
    {{
        Box::pin(async move {{
            match method {{
{}
{fallthrough}
            }}
        }})
    }}
}}",
            self.core,
            arms.join("\n")
        )
    }

    fn method(&mut self, m: &Method) -> String {
        let sig = self.sig(m);
        let recv = if sig.is_async || self.muts.contains(&sig.name) {
            "&mut self"
        } else {
            "&self"
        };
        let mut params = vec![recv.to_string()];
        for p in m.params.iter().filter(|p| !is_optional(p)) {
            params.push(format!("mut {}: Value", rt::ident(&p.name)));
        }
        if sig.slice {
            params.push("optional_args: &[Value]".into());
        }
        let ret = if sig.returns_value { " -> Value" } else { "" };
        let asyn = if sig.is_async { "async " } else { "" };
        let mut out = String::new();
        if !m.doc_inside {
            for l in &m.doc {
                let l = l.trim().replacen("/**", "/*", 1);
                out += &if l.starts_with('*') {
                    format!(" {l}\n")
                } else {
                    format!("{l}\n")
                };
            }
        }
        out += &format!(
            "{IND}pub {asyn}fn {}({}){ret} {{\n",
            sig.name,
            params.join(", ")
        );
        for (i, p) in m.params.iter().filter(|p| is_optional(p)).enumerate() {
            let d = p
                .default
                .as_ref()
                .map_or("Value::Null".into(), |d| self.expr(d, 0));
            out += &format!(
                "{}let mut {} = get_arg(optional_args, {i}, {d});\n",
                pad(2),
                rt::ident(&p.name)
            );
        }
        out += &self.block(&m.body, 2).join("\n");
        if sig.returns_value {
            out += &format!("\n\n{IND}Value::Null");
        }
        out += "\n}";
        out
    }

    /// Statements of a block at `level`, with the comments CCXT's printer keeps: leading and
    /// trailing comments of `let`, expression and `if` statements only.
    fn block(&mut self, stmts: &[Stmt], level: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut pending: Vec<String> = Vec::new();
        let mut keeps = false;
        for s in stmts {
            match s {
                Stmt::Comment(c) => {
                    match c.trailing {
                        Some(_) => {
                            if keeps && let Some(last) = out.last_mut() {
                                last.push_str(&format!(" //{}", c.text));
                            }
                        }
                        None => pending.push(format!("{}//{}", pad(level), c.text)),
                    }
                    continue;
                }
                Stmt::Doc(lines) => {
                    for l in lines {
                        let l = l.trim().replacen("/**", "/*", 1);
                        let line = if l.starts_with('*') {
                            format!("{} {l}", pad(level))
                        } else {
                            format!("{}{l}", pad(level))
                        };
                        pending.push(line);
                    }
                    continue;
                }
                _ => {}
            }
            keeps = matches!(
                s,
                Stmt::Let { .. }
                    | Stmt::Destructure { .. }
                    | Stmt::Expr(..)
                    | Stmt::Assign { .. }
                    | Stmt::Delete(_)
                    | Stmt::If { .. }
            );
            let text = self.stmt(s, level);
            if keeps && !pending.is_empty() {
                out.push(format!("{}\n{text}", pending.join("\n")));
            } else {
                out.push(text);
            }
            pending.clear();
        }
        out
    }

    fn body(&mut self, stmts: &[Stmt], level: usize) -> String {
        format!(
            " {{\n{}\n{}}}",
            self.block(stmts, level + 1).join("\n"),
            pad(level)
        )
    }

    /// `hoistSelfArgFromMutCall`: on a line naming one of a few methods, the `self` calls (and
    /// `get_value(&self.x, ..)` reads) inside the first `self` call's arguments move into
    /// `let __ws_arg_N` temporaries.
    fn stmt(&mut self, s: &Stmt, level: usize) -> String {
        let mut s = s.clone();
        let target = match &mut s {
            Stmt::Let { init: Some(e), .. } | Stmt::Expr(e, _) | Stmt::Return(Some(e)) => Some(e),
            Stmt::Assign { value, .. } => Some(value),
            _ => None,
        };
        let mut lets = Vec::new();
        if let Some(e) = target
            && first_line_triggers(e)
            && let Some(args) = first_self_call_args(e)
        {
            let mut found = Vec::new();
            for a in args.iter_mut() {
                collect_hoists(a, &mut found);
            }
            for h in found {
                let printed = self.value(h, 0);
                let name = format!("__ws_arg_{}", self.ws_counter);
                self.ws_counter += 1;
                lets.push(format!("{}let {name} = {};", pad(level), printed.trim()));
                *h = Expr::Ident(name);
            }
        }
        let text = self.stmt_inner(&s, level);
        if lets.is_empty() {
            text
        } else {
            format!("{}\n{text}", lets.join("\n"))
        }
    }

    fn stmt_inner(&mut self, s: &Stmt, level: usize) -> String {
        let p = pad(level);
        match s {
            Stmt::Let { name, init, .. } => {
                let n = rt::ident(name);
                match init {
                    None => format!("{p}let mut {n}: Value = Value::Null;"),
                    Some(e) => {
                        let v = self.value(e, level);
                        let v = if matches!(e, Expr::Ident(_)) {
                            format!("{v}.clone()")
                        } else {
                            v
                        };
                        format!("{p}let mut {n}: Value = {};", v.trim())
                    }
                }
            }
            Stmt::Destructure {
                names,
                init,
                declare: true,
            } => {
                let names: Vec<String> = names
                    .iter()
                    .map(|n| n.as_deref().map_or(String::new(), rt::ident))
                    .collect();
                let tmp = format!("{}Variable", names.concat());
                let mut out = format!("{p}let mut {tmp} = {};", self.expr(init, 0));
                for (i, n) in names.iter().enumerate() {
                    out +=
                        &format!("\n{p}let mut {n}: Value = get_value(&{tmp}, &Value::Int({i}));");
                }
                out
            }
            Stmt::Expr(e, _) => format!("{p}{};", self.expr(e, level)),
            Stmt::Assign { target, op, value } => {
                format!("{p}{};", self.assign(target, *op, value, level))
            }
            Stmt::Return(Some(e)) => format!("{p}return {};", self.value(e, 0).trim()),
            Stmt::Return(None) => format!("{p}return;"),
            Stmt::If {
                branches,
                otherwise,
            } => {
                let mut out = String::new();
                for (i, (test, body)) in branches.iter().enumerate() {
                    let cond = self.cond(test);
                    if i == 0 {
                        out += &format!("{p}if {cond}");
                    } else {
                        out += &format!("  else if {cond}");
                    }
                    out += &self.body(body, level);
                }
                if let Some(body) = otherwise {
                    out += "  else";
                    out += &self.body(body, level);
                }
                out
            }
            Stmt::ForRange {
                var,
                start,
                end,
                inclusive,
                body,
            } => {
                let v = rt::ident(var);
                let p1 = pad(level + 1);
                let flag = format!("__for_first_{}", self.for_counter);
                self.for_counter += 1;
                let start = self.value(start, level + 1);
                let cmp = if *inclusive {
                    "is_less_than_or_equal"
                } else {
                    "is_less_than"
                };
                let end = self.reference(end);
                let body = self.block(body, level + 1).join("\n");
                format!(
                    "{p}{{\n{p1}{p1}let mut {v}: Value = {};\n{p1}let mut {flag}: bool = true;\n{p1}while {{ if !{flag} {{ {v} = add(&{v}, &Value::Int(1)); }} {flag} = false; {cmp}(&{v}, {end}) }} {{\n{body}\n{p}}}\n{p}}}",
                    start.trim()
                )
            }
            Stmt::While { test, body } => {
                let cond = self.cond(test);
                format!("{p}while {cond}{}", self.body(body, level))
            }
            Stmt::Break => format!("{p}break;"),
            Stmt::Continue => format!("{p}continue;"),
            Stmt::Throw { class, args } => {
                let e = self.new_expr(class, args, 0);
                format!("{p}panic!(\"{{}}\", {e});")
            }
            Stmt::Delete(e) => match e {
                Expr::Index { object, index } => {
                    let o = self.expr(object, 0);
                    let k = self.expr(index, 0);
                    format!("{p}remove(&mut {o}, &{k});")
                }
                _ => format!("{p}/* unsupported delete */"),
            },
            Stmt::Try {
                body,
                catch_var,
                handler,
            } => {
                let b = self.block(body, level + 1).join("\n");
                let h = self.block(handler, level + 1).join("\n");
                format!(
                    "{p}let _try_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {{\n{b}\n{p}}}));\n{p}if let Err(_{catch_var}) = _try_result {{\n{h}\n{p}}}"
                )
            }
            _ => format!("{p}/* unsupported statement */"),
        }
    }

    fn assign(&mut self, target: &Expr, op: AssignOp, value: &Expr, level: usize) -> String {
        let v = self.value(value, level);
        let v = if matches!(value, Expr::Ident(_)) {
            format!("{v}.clone()")
        } else {
            v
        };
        let v = v.trim().to_string();
        if let Expr::Index { .. } = target
            && matches!(op, AssignOp::Set)
        {
            let mut keys = Vec::new();
            let mut cur = target;
            while let Expr::Index { object, index } = cur {
                keys.push(&**index);
                cur = object;
            }
            keys.reverse();
            let mut acc = format!("&mut {}", self.place(cur));
            for k in &keys[..keys.len() - 1] {
                acc = format!("get_value_mut({acc}, &{})", self.expr(k, 0));
            }
            let last = self.expr(keys[keys.len() - 1], 0);
            return format!("add_element_to_object({acc}, &{last}, {v})");
        }
        let t = self.place(target);
        match op {
            AssignOp::Set => {
                if t.starts_with("self.") && v.starts_with("self.") {
                    return format!("{{ let __t = {v}; {t} = __t; }}");
                }
                format!("{t} = {v}")
            }
            AssignOp::Add => format!("{t} = add(&{t}, &{v})"),
            AssignOp::Sub => format!("{t} = subtract(&{t}, &{v})"),
            AssignOp::Mul => format!("{t} = multiply(&{t}, &{v})"),
            AssignOp::Div => format!("{t} = divide(&{t}, &{v})"),
        }
    }

    /// An assignment target or `&mut` place: fields stay uncloned.
    fn place(&mut self, e: &Expr) -> String {
        match e {
            Expr::ThisMember(m) => format!("self.{}", m.name),
            _ => self.expr(e, 0),
        }
    }

    /// `&e` for a helper's by-reference argument (`ensureRef`).
    fn reference(&mut self, e: &Expr) -> String {
        let s = match e {
            Expr::ThisMember(m) if !m.is_method => format!("self.{}", m.name),
            _ => self.value(e, 0),
        };
        if s.starts_with('&') {
            s
        } else {
            format!("&{s}")
        }
    }

    /// `printCondition`: comparisons and `&&`/`||` are already `bool`; anything else is
    /// tested with `is_true`.
    fn cond(&mut self, e: &Expr) -> String {
        match e {
            Expr::Binary { op, .. } if is_comparison(*op) => self.expr(e, 0),
            Expr::Logical { .. } | Expr::TypeIs { .. } => self.expr(e, 0),
            Expr::Unary {
                op: UnaryOp::Not,
                operand,
            } => format!("!{}", self.cond(operand)),
            _ => format!("is_true(&{})", self.expr(e, 0)),
        }
    }

    /// An expression in a `Value` position: a `bool` is boxed.
    fn value(&mut self, e: &Expr, level: usize) -> String {
        let s = self.expr(e, level);
        if is_bool(e) {
            format!("Value::Bool({s})")
        } else {
            s
        }
    }

    /// A call argument: bare identifiers are cloned and `bool`s boxed.
    fn arg(&mut self, e: &Expr, level: usize) -> String {
        let s = self.value(e, level);
        if matches!(e, Expr::Ident(n) if !is_constant(n) && !n.starts_with("__ws_arg_")) {
            format!("{s}.clone()")
        } else {
            s.trim().to_string()
        }
    }

    fn call_args(&mut self, name: &str, args: &[Expr], level: usize) -> String {
        let split = self
            .own_optional
            .get(name)
            .copied()
            .or_else(|| rt::variadic(&rt::snake(name)));
        let Some(fixed) = split.filter(|f| args.len() >= *f) else {
            let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
            return a.join(", ");
        };
        let mut out: Vec<String> = args[..fixed].iter().map(|a| self.arg(a, level)).collect();
        let rest: Vec<String> = args[fixed..].iter().map(|a| self.arg(a, level)).collect();
        out.push(format!("&[{}]", rest.join(", ")));
        out.join(", ")
    }

    fn new_expr(&mut self, class: &Expr, args: &[Expr], level: usize) -> String {
        let a: Vec<String> = args.iter().map(|a| self.expr(a, level)).collect();
        let a = a.join(", ");
        match class {
            Expr::Ident(c) if c == "Error" => {
                if a.is_empty() {
                    "Value::Null".into()
                } else {
                    a
                }
            }
            Expr::Ident(c) if rt::error_class_name(c) || is_error_class(c) => {
                format!("crate::exchange_errors::{}({a})", rt::snake(c))
            }
            other => format!("create_error({}, {a})", self.expr(other, 0)),
        }
    }

    fn method_call(&mut self, name: &str, args: &[Expr], level: usize) -> String {
        let snake = rt::snake(name);
        let known = self.own_names.contains(&snake)
            || rt::base_name(&snake)
            || self.parent_hops.iter().any(|h| h.contains(&snake));
        let a = if !known {
            // An implicit API endpoint: every argument travels in the slice.
            let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
            format!("&[{}]", a.join(", "))
        } else {
            self.call_args(name, args, level)
        };
        // `rewriteLiteralKeySafeCalls`: a literal key goes as a `&str`.
        let safe_k = [
            "value", "string", "integer", "float", "number", "bool", "dict", "list",
        ];
        if let Some(kind) = snake.strip_prefix("safe_")
            && safe_k.contains(&kind)
            && let [obj, Expr::Str(raw), rest @ ..] = args
            && !raw.contains('\\')
            && !raw.contains('"')
        {
            let obj = self.arg(obj, level);
            let rest: Vec<String> = rest.iter().map(|a| self.arg(a, level)).collect();
            let key = js_string_value(raw);
            return format!(
                "self.safe_{kind}_k({obj}, \"{key}\", &[{}])",
                rest.join(", ")
            );
        }
        let routed = if self.own_names.contains(&snake) || rt::base_name(&snake) {
            format!("self.{snake}({a})")
        } else {
            let depth = self
                .parent_hops
                .iter()
                .position(|h| h.contains(&snake))
                .map_or(1, |d| d + 1);
            if self.parent.is_some() {
                format!("self.{}{snake}({a})", "parent.".repeat(depth))
            } else {
                format!("self.{snake}({a})")
            }
        };
        if self.asyncs.contains(&snake) {
            format!("{routed}.await")
        } else {
            routed
        }
    }

    fn expr(&mut self, e: &Expr, level: usize) -> String {
        match e {
            Expr::Undefined | Expr::Null => "Value::Null".into(),
            Expr::Bool(b) => format!("Value::Bool({b})"),
            Expr::Num(raw) => {
                let t = js_number_text(raw);
                if t.contains(['.', 'e', 'E']) {
                    format!("Value::Float({t})")
                } else {
                    format!("Value::Int({t})")
                }
            }
            Expr::Str(raw) => format!(
                "Value::Str(\"{}\".to_string())",
                rt::str_body(&js_string_value(raw))
            ),
            Expr::Ident(n) if is_error_class(n) => format!("Value::Str(\"{n}\".to_string())"),
            Expr::Ident(n) if is_hash(n) => format!("Value::Str(\"{n}\".to_string())"),
            Expr::Ident(n) if is_constant(n) => format!("Value::Int(crate::runtime::{n})"),
            Expr::Ident(n) => rt::ident(n),
            Expr::This => "self".into(),
            Expr::ThisMember(m) => format!("self.{}.clone()", m.name),
            Expr::ThisIndex(k) => format!("self.prop(&{})", self.expr(k, 0)),
            Expr::Paren(x) => format!("({})", self.expr(x, level)),
            Expr::Cast { expr, .. } => self.expr(expr, level),
            Expr::Await(x, _) => {
                let s = self.expr(x, level);
                if s.ends_with(".await") {
                    s
                } else {
                    format!("{s}.await")
                }
            }
            Expr::Index { .. } => {
                let mut keys = Vec::new();
                let mut cur = e;
                while let Expr::Index { object, index } = cur {
                    keys.push(&**index);
                    cur = object;
                }
                keys.reverse();
                let mut acc = match cur {
                    Expr::ThisMember(m) => format!("self.{}", m.name),
                    _ => self.expr(cur, 0),
                };
                for k in keys {
                    acc = format!("get_value(&{acc}, &{})", self.expr(k, 0));
                }
                acc
            }
            Expr::Array { items, .. } => {
                let parts: Vec<String> = items
                    .iter()
                    .filter_map(|i| match i {
                        Elem::Item(x) => Some(self.arg(x, 0)),
                        Elem::Comment(_) => None,
                    })
                    .collect();
                format!("Value::List(vec![{}])", parts.join(", "))
            }
            Expr::Object { entries, .. } => self.object(entries, level),
            Expr::New { class, args } => self.new_expr(&Expr::Ident(class.clone()), args, level),
            Expr::Unary { op, operand } => match op {
                UnaryOp::Not => format!("!{}", self.cond(operand)),
                UnaryOp::Neg => format!("negate(&{})", self.expr(operand, 0)),
                UnaryOp::Plus => format!("+{}", self.expr(operand, 0)),
            },
            Expr::Binary { op, left, right } => self.binary(*op, left, right),
            Expr::Logical { op, left, right } => {
                let o = match op {
                    LogicalOp::And => "&&",
                    LogicalOp::Or => "||",
                };
                format!("{} {o} {}", self.cond(left), self.cond(right))
            }
            Expr::Conditional {
                test,
                then,
                otherwise,
            } => {
                let c = self.cond(test);
                let t = self.value(then, 0);
                let mut o = self.value(otherwise, 0);
                if matches!(&**otherwise, Expr::Ident(_)) {
                    o = format!("{o}.clone()");
                }
                format!("ternary({c}, {t}, {o})")
            }
            Expr::TypeIs {
                operand,
                name,
                negated,
            } => {
                let f = match name.as_str() {
                    "string" => "is_string",
                    "number" => "is_number",
                    "boolean" => "is_bool",
                    "object" => "is_object",
                    _ => "is_function",
                };
                let not = if *negated { "!" } else { "" };
                format!("{not}{f}(&{})", self.expr(operand, 0))
            }
            Expr::Builtin { builtin, args } => self.builtin(builtin, args, level),
            Expr::Call { callee, args, .. } => match &**callee {
                Expr::ThisMember(m) => self.method_call(&m.name, args, level),
                Expr::SuperMember(m) => {
                    let a = self.call_args(&m.name, args, level);
                    match &self.parent {
                        Some(_) => format!("self.parent.{}({a})", rt::snake(&m.name)),
                        None => format!("self.super_{}({a})", rt::snake(&m.name)),
                    }
                }
                Expr::Ident(n) => {
                    let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                    format!("{}({})", rt::snake(n), a.join(", "))
                }
                _ => "/* unsupported call */".into(),
            },
            _ => "/* unsupported expression */".into(),
        }
    }

    fn binary(&mut self, op: BinaryOp, left: &Expr, right: &Expr) -> String {
        let f = match op {
            BinaryOp::In => {
                let r = self.expr(right, 0);
                let l = self.expr(left, 0);
                return format!("Value::Bool(in_op(&{r}, &{l}))");
            }
            BinaryOp::InstanceOf => {
                let l = self.expr(left, 0);
                let r = self.expr(right, 0);
                return format!("is_instance(&{l}, &{r})");
            }
            BinaryOp::LooseEq | BinaryOp::StrictEq => "is_equal(",
            BinaryOp::LooseNe | BinaryOp::StrictNe => "!is_equal(",
            BinaryOp::Gt => "is_greater_than(",
            BinaryOp::Ge => "is_greater_than_or_equal(",
            BinaryOp::Lt => "is_less_than(",
            BinaryOp::Le => "is_less_than_or_equal(",
            BinaryOp::Add => "add(",
            BinaryOp::Sub => "subtract(",
            BinaryOp::Mul => "multiply(",
            BinaryOp::Div => "divide(",
            BinaryOp::Mod => "mod_val(",
        };
        let l = self.reference(left);
        let r = self.reference(right);
        format!("{f}{l}, {r})")
    }

    fn builtin(&mut self, b: &Builtin, args: &[Expr], level: usize) -> String {
        use Builtin::*;
        let mut a: Vec<String> = args
            .iter()
            .map(|x| match x {
                Expr::ThisMember(m) if !m.is_method => format!("self.{}", m.name),
                _ => self.expr(x, level),
            })
            .collect();
        if a.is_empty() {
            a.push(String::new());
        }
        let x = a[0].clone();
        let arg = |i: usize| a.get(i).cloned().unwrap_or_else(|| "Value::Null".into());
        match b {
            Length => format!("get_array_length(&{x})"),
            ArrayPush => {
                let v = if matches!(args.get(1), Some(Expr::Ident(_))) {
                    format!("{}.clone()", arg(1))
                } else {
                    arg(1)
                };
                format!("append_to_array(&mut {x}, {v})")
            }
            Upper => format!("to_upper(&{x})"),
            Lower => format!("to_lower(&{x})"),
            StartsWith => format!("Value::Bool(starts_with(&{x}, &{}))", arg(1)),
            EndsWith => format!("Value::Bool(ends_with(&{x}, &{}))", arg(1)),
            Trim => format!("trim(&{x})"),
            IndexOf => format!("get_index_of(&{x}, &{})", arg(1)),
            Slice => format!("slice(&{x}, &{}, &{})", arg(1), arg(2)),
            Join => format!("join(&{x}, &{})", arg(1)),
            Split => format!("split(&{x}, &{})", arg(1)),
            Replace => format!("replace_str(&{x}, &{}, &{})", arg(1), arg(2)),
            ReplaceAll => format!("replace_all_str(&{x}, &{}, &{})", arg(1), arg(2)),
            ToString => format!("to_string_val(&{x})"),
            Shift => format!("shift({x}.clone())"),
            ToFixed => format!("to_fixed(&{x}, &{})", arg(1)),
            PadStart => format!("pad_start(&{x}, &{}, &{})", arg(1), arg(2)),
            PadEnd => format!("pad_end(&{x}, &{}, &{})", arg(1), arg(2)),
            MathFloor => format!("math_floor(&{x})"),
            MathCeil => format!("math_ceil(&{x})"),
            MathRound => format!("math_round(&{x})"),
            MathAbs => format!("crate::runtime::Math::abs(&{x})"),
            MathPow => format!("crate::runtime::Math::pow(&{x}, &{})", arg(1)),
            MathMin => format!("crate::runtime::Math::min(&{x}, &{})", arg(1)),
            MathMax => format!("crate::runtime::Math::max(&{x}, &{})", arg(1)),
            MathLog => format!("crate::runtime::Math::log(&{x})"),
            ObjectKeys => format!("object_keys(&{x})"),
            ObjectValues => format!("object_values(&{x})"),
            JsonStringify => format!("json_stringify(&{x})"),
            JsonParse => format!("json_parse(&{x})"),
            IsArray => format!("Value::Bool(is_array(&{x}))"),
            IsInteger => format!("is_integer(&{x})"),
            ParseFloat => format!("crate::runtime::parse_float(&{x})"),
            ParseInt => format!("crate::runtime::parse_int(&{x})"),
            PromiseAll => format!("promise_all(&{x})"),
            Precise(m) => {
                let refs: Vec<String> = a.iter().map(|x| format!("&{x}")).collect();
                format!("crate::precise::Precise::{m}({})", refs.join(", "))
            }
        }
    }

    fn object(&mut self, entries: &[Elem<(Key, Expr)>], level: usize) -> String {
        let mut lines = Vec::new();
        for entry in entries {
            let Elem::Item((key, value)) = entry else {
                continue;
            };
            let k = match key {
                Key::Quoted(raw) => js_string_value(raw),
                Key::Ident(n) => n.clone(),
            };
            let mut v = self.value(value, 0);
            if matches!(value, Expr::Ident(n) if !is_constant(n) && !n.starts_with("__ws_arg_")) {
                v = format!("{v}.clone()");
            }
            lines.push(format!(
                "{}m.insert(\"{}\".to_string(), {v});",
                pad(level + 2),
                rt::str_body(&k)
            ));
        }
        let mut out = format!(
            "Value::Map({{\n{}let mut m = indexmap::IndexMap::new();\n",
            pad(level + 1)
        );
        if !lines.is_empty() {
            out += &lines.join("\n");
            out.push('\n');
        }
        out += &format!("{}m\n{}}})", pad(level + 1), pad(level));
        out
    }
}

fn is_comparison(op: BinaryOp) -> bool {
    matches!(
        op,
        BinaryOp::LooseEq
            | BinaryOp::StrictEq
            | BinaryOp::LooseNe
            | BinaryOp::StrictNe
            | BinaryOp::Lt
            | BinaryOp::Le
            | BinaryOp::Gt
            | BinaryOp::Ge
    )
}

/// The printed form is a Rust `bool`.
fn is_bool(e: &Expr) -> bool {
    match e {
        Expr::Binary { op, .. } => is_comparison(*op) || *op == BinaryOp::InstanceOf,
        Expr::Logical { .. } | Expr::TypeIs { .. } => true,
        Expr::Unary {
            op: UnaryOp::Not, ..
        } => true,
        Expr::Builtin {
            builtin: Builtin::IsInteger,
            ..
        } => true,
        Expr::Paren(x) => is_bool(x),
        _ => false,
    }
}

fn is_error_class(name: &str) -> bool {
    rt::ERRORS.contains(&name)
}

fn is_hash(name: &str) -> bool {
    matches!(
        name,
        "sha256"
            | "sha512"
            | "sha384"
            | "sha224"
            | "sha3"
            | "sha1"
            | "md5"
            | "keccak"
            | "ed25519"
            | "ripemd160"
            | "secp256k1"
            | "p256"
    )
}

fn is_constant(name: &str) -> bool {
    matches!(
        name,
        "TICK_SIZE"
            | "TRUNCATE"
            | "ROUND"
            | "ROUND_UP"
            | "ROUND_DOWN"
            | "NO_PADDING"
            | "PAD_WITH_ZERO"
            | "SIGNIFICANT_DIGITS"
            | "DECIMAL_PLACES"
    )
}

const HOIST_TRIGGERS: &[&str] = &[
    "watch",
    "watch_multiple",
    "fetch_order_book_snapshot",
    "un_watch",
    "client",
    "spawn",
    "delay",
    "fetch_tickers",
    "extend",
    "fetch",
    "send_evm_transaction",
];

/// A call to a trigger method outside object literals (which print on later lines).
fn first_line_triggers(e: &Expr) -> bool {
    match e {
        Expr::Object { .. } => false,
        Expr::Call { callee, args, .. } => {
            matches!(&**callee, Expr::ThisMember(m) | Expr::SuperMember(m)
                if HOIST_TRIGGERS.contains(&rt::snake(&m.name).as_str()))
                || first_line_triggers(callee)
                || args.iter().any(first_line_triggers)
        }
        Expr::Await(x, _) | Expr::Paren(x) | Expr::Cast { expr: x, .. } => first_line_triggers(x),
        Expr::Unary { operand, .. } => first_line_triggers(operand),
        Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
            first_line_triggers(left) || first_line_triggers(right)
        }
        Expr::Index { object, index } => first_line_triggers(object) || first_line_triggers(index),
        Expr::Builtin { args, .. } => args.iter().any(first_line_triggers),
        Expr::Array { items, .. } => items
            .iter()
            .any(|i| matches!(i, Elem::Item(x) if first_line_triggers(x))),
        _ => false,
    }
}

/// The arguments of the leftmost `self.<method>(..)` call.
fn first_self_call_args(e: &mut Expr) -> Option<&mut Vec<Expr>> {
    let is_self_call =
        matches!(&*e, Expr::Call { callee, .. } if matches!(&**callee, Expr::ThisMember(_)));
    if is_self_call {
        return match e {
            Expr::Call { args, .. } => Some(args),
            _ => None,
        };
    }
    match e {
        Expr::Call { args, .. } | Expr::Builtin { args, .. } => {
            args.iter_mut().find_map(first_self_call_args)
        }
        Expr::Await(x, _) | Expr::Paren(x) | Expr::Cast { expr: x, .. } => first_self_call_args(x),
        Expr::Unary { operand, .. } => first_self_call_args(operand),
        Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
            if let Some(a) = first_self_call_args(left) {
                return Some(a);
            }
            first_self_call_args(right)
        }
        _ => None,
    }
}

/// Outermost `self` calls and `this.x[..]` reads, left to right.
fn collect_hoists<'e>(e: &'e mut Expr, out: &mut Vec<&'e mut Expr>) {
    let hoist = match &*e {
        Expr::Call { callee, .. } => matches!(&**callee, Expr::ThisMember(_)),
        Expr::Await(x, _) => {
            matches!(&**x, Expr::Call { callee, .. } if matches!(&**callee, Expr::ThisMember(_)))
        }
        Expr::Index { .. } => {
            let mut cur = &*e;
            while let Expr::Index { object, .. } = cur {
                cur = object;
            }
            matches!(cur, Expr::ThisMember(m) if !m.is_method)
        }
        _ => false,
    };
    if hoist {
        out.push(e);
        return;
    }
    match e {
        Expr::Call { callee, args, .. } => {
            collect_hoists(callee, out);
            args.iter_mut().for_each(|a| collect_hoists(a, out));
        }
        Expr::Builtin { args, .. } | Expr::New { args, .. } => {
            args.iter_mut().for_each(|a| collect_hoists(a, out))
        }
        Expr::Array { items, .. } => items.iter_mut().for_each(|i| {
            if let Elem::Item(x) = i {
                collect_hoists(x, out)
            }
        }),
        Expr::Object { entries, .. } => entries.iter_mut().for_each(|i| {
            if let Elem::Item((_, x)) = i {
                collect_hoists(x, out)
            }
        }),
        Expr::Await(x, _)
        | Expr::Paren(x)
        | Expr::Cast { expr: x, .. }
        | Expr::Unary { operand: x, .. }
        | Expr::TypeIs { operand: x, .. } => collect_hoists(x, out),
        Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
            collect_hoists(left, out);
            collect_hoists(right, out);
        }
        Expr::Index { object, index } => {
            collect_hoists(object, out);
            collect_hoists(index, out);
        }
        Expr::Conditional {
            test,
            then,
            otherwise,
        } => {
            collect_hoists(test, out);
            collect_hoists(then, out);
            collect_hoists(otherwise, out);
        }
        _ => {}
    }
}

/// Methods that write a field of `this` or call a method that does, to a fixpoint.
fn mut_methods(class: &Class) -> HashSet<String> {
    let mut muts: HashSet<String> = HashSet::new();
    loop {
        let before = muts.len();
        for m in &class.methods {
            let name = rt::snake(&m.name);
            if muts.contains(&name) {
                continue;
            }
            let mut found = writes_field(&m.body);
            let mut body = m.body.clone();
            walk_exprs_mut(&mut body, &mut |e| {
                if let Expr::Call { callee, .. } = e
                    && let Expr::ThisMember(c) = &**callee
                {
                    let n = rt::snake(&c.name);
                    if rt::mut_seed(&n) || muts.contains(&n) {
                        found = true;
                    }
                }
            });
            if found {
                muts.insert(name);
            }
        }
        if muts.len() == before {
            return muts;
        }
    }
}

fn writes_field(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Assign { target, .. } => {
            let mut cur = target;
            while let Expr::Index { object, .. } = cur {
                cur = object;
            }
            matches!(cur, Expr::ThisMember(_))
        }
        Stmt::If {
            branches,
            otherwise,
        } => {
            branches.iter().any(|(_, b)| writes_field(b))
                || otherwise.as_deref().is_some_and(writes_field)
        }
        Stmt::ForRange { body, .. } | Stmt::While { body, .. } => writes_field(body),
        Stmt::Try { body, handler, .. } => writes_field(body) || writes_field(handler),
        _ => false,
    })
}
