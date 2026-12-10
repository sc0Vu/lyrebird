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
        .map(|c| Rust::new(c, options, parents, module).file(c))
        .collect::<Vec<_>>()
        .join("\n")
}

const IND: &str = "    ";

/// The dispatch tables' `i`th argument.
fn nth_arg(i: usize) -> String {
    format!("args.get({i}).cloned().unwrap_or(crate::Value::Null)")
}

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
    /// WS: the REST parents' methods with optional parameters (snake name → required count),
    /// split by `wrapVariadicCalls` (`discoveredVariadicsFor`) rather than the printer.
    rest_variadic: HashMap<String, usize>,
    /// Snake names of the class's own methods.
    own_names: HashSet<String>,
    /// Methods each parent level defines, nearest first (`parentChainHops`).
    parent_hops: Vec<HashSet<String>>,
    /// The first REST level of the parent chain: it defines the implicit API (`<id>_api.rs`).
    api_hop: usize,
    /// Async methods, base and own, after propagation.
    asyncs: HashSet<String>,
    for_counter: usize,
    ws_counter: usize,
    /// `try` bodies being printed.
    try_depth: usize,
    /// Own async methods each own async method reaches by calls (`boxRecursiveAsyncCalls`).
    reach: HashMap<String, HashSet<String>>,
    /// The method being printed.
    current: String,
    /// Inside lines the hoisting pass already rewrote.
    line_consumed: bool,
    /// Leading arguments already dropped from the next `call_args` split.
    skip_fixed: usize,
    /// The next self-boxing helper prints without its `Value::Bool` box.
    unbox: bool,
    /// The last assignment printed as a `{ .. }` block.
    block_stmt: bool,
    /// `writeBackAliasedArrayMutations`: the request's `let` → its consuming statement and
    /// the `(key, local)` pairs to write back before it.
    /// Printing a `this.spawn (..)` statement (not a spawn used as a value).
    spawn_stmt: bool,
    /// The method uses a spawn as a value (`serializeAwaitedSpawns`).
    value_spawn: bool,
    /// Statements are keyed by their `Debug` text: nested blocks print from clones.
    write_backs: HashMap<String, (String, Vec<(String, String)>)>,
    /// Write-back lines due before a statement, at the `let`'s indentation.
    due: HashMap<String, Vec<String>>,
    /// The method being printed takes `&mut self`.
    mut_recv: bool,
    /// The method being printed has no `-> Value`.
    void_fn: bool,
    /// Inside a literal-key safe call's slice (see `method_call`).
    no_safe_k: bool,
    /// Bool locals narrowed to `bool`, innermost last.
    narrowed: Vec<String>,
    /// Sync methods that need `&mut self` (`promoteSelfMutMethods`).
    muts: HashSet<String>,
    /// A CCXT WS (`pro/`) class.
    ws: bool,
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
/// A call to an unknown method is an implicit API endpoint, which is async.
fn awaits(stmts: &[Stmt], asyncs: &HashSet<String>, known: &impl Fn(&str) -> bool) -> bool {
    let mut found = false;
    let mut body = stmts.to_vec();
    walk_exprs_mut(&mut body, &mut |e| match e {
        Expr::Await(..) => found = true,
        Expr::Call { callee, .. } => {
            if let Expr::ThisMember(m) = &**callee
                && (asyncs.contains(&rt::method_snake(&m.name))
                    || !known(&rt::method_snake(&m.name)))
            {
                found = true;
            }
        }
        _ => {}
    });
    found
}

impl<'a> Rust<'a> {
    fn new(class: &Class, options: &'a Options, parents: &[Module], module: &Module) -> Self {
        let ws = module.ws;
        let parent = class
            .extends
            .as_deref()
            .filter(|p| *p != "Exchange")
            .map(|p| match p.strip_suffix("Rest") {
                // A WS class extends its REST exchange (`<id>Rest`) or another WS exchange.
                Some(id) if ws => format!(
                    "crate::exchanges::{}::{}Core",
                    id.to_lowercase(),
                    rt::capitalize(id)
                ),
                _ => format!(
                    "crate::{}::{}::{}Core",
                    if ws { "pro" } else { "exchanges" },
                    p.to_lowercase(),
                    rt::capitalize(p)
                ),
            });
        let parent_classes: Vec<&Class> =
            parents.iter().filter_map(|m| m.classes.first()).collect();
        let mut own_optional = HashMap::new();
        // Exchange.ts is transpiled first in the same process, so its entries are there too
        // (the WS build does not transpile it).
        for (name, flags) in options.base_params.iter().filter(|_| !ws) {
            if flags.iter().any(|f| *f) {
                own_optional.insert(name.clone(), flags.iter().filter(|f| !**f).count());
            }
        }
        // The WS build's table has the WS classes only, not their REST parents.
        let table_classes: Vec<&Class> = parents
            .iter()
            .filter(|m| !ws || m.ws)
            .filter_map(|m| m.classes.first())
            .collect();
        for c in table_classes.iter().rev().copied().chain([class]) {
            for m in &c.methods {
                if m.params.iter().any(is_optional) {
                    let required = m.params.iter().filter(|p| !is_optional(p)).count();
                    own_optional.insert(m.name.clone(), required);
                }
            }
        }
        let mut rest_variadic = HashMap::new();
        for m in parents.iter().filter(|m| ws && !m.ws).rev() {
            if let Some(c) = m.classes.first() {
                for m in &c.methods {
                    if m.params.iter().any(is_optional) {
                        let required = m.params.iter().filter(|p| !is_optional(p)).count();
                        rest_variadic.insert(rt::snake(&m.name), required);
                    }
                }
            }
        }
        let parent_hops: Vec<HashSet<String>> = parent_classes
            .iter()
            .map(|c| c.methods.iter().map(|m| rt::snake(&m.name)).collect())
            .collect();
        let own_names: HashSet<String> = class.methods.iter().map(|m| rt::snake(&m.name)).collect();
        let mut asyncs: HashSet<String> = crate::runtime::rust::base_asyncs();
        for n in ["call_method", "fetch", "load_markets", "throttle"] {
            asyncs.insert(n.into());
        }
        for m in class.methods.iter().filter(|m| m.is_async) {
            asyncs.insert(rt::snake(&m.name));
        }
        let known = |n: &str| {
            own_names.contains(n)
                || rt::base_name(n)
                || parent_hops.iter().any(|h: &HashSet<String>| h.contains(n))
        };
        loop {
            let before = asyncs.len();
            for m in &class.methods {
                let name = rt::snake(&m.name);
                if !asyncs.contains(&name) && awaits(&m.body, &asyncs, &known) {
                    asyncs.insert(name);
                }
            }
            if asyncs.len() == before {
                break;
            }
        }
        let reach = async_reach(class, &asyncs);
        Rust {
            options,
            core: format!("{}Core", rt::capitalize(&class.name)),
            parent,
            own_optional,
            rest_variadic,
            own_names,
            parent_hops,
            api_hop: parents.iter().position(|m| !m.ws).map_or(1, |i| i + 1),
            asyncs,
            for_counter: 0,
            ws_counter: 0,
            narrowed: Vec::new(),
            no_safe_k: false,
            try_depth: 0,
            void_fn: false,
            mut_recv: false,
            block_stmt: false,
            unbox: false,
            skip_fixed: 0,
            line_consumed: false,
            reach,
            current: String::new(),
            muts: mut_methods(class, ws, &rest_muts(class, parents)),
            write_backs: HashMap::new(),
            spawn_stmt: false,
            value_spawn: false,
            due: HashMap::new(),
            ws,
        }
    }

    fn sig(&self, m: &Method) -> Sig {
        let name = rt::snake(&m.name);
        let is_async = self.asyncs.contains(&name);
        let returns_value = m.is_async
            || !matches!(&m.ret, Some(Type::Name(n)) if n == "void")
                && (has_value_return(&m.body) || m.ret.is_some());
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
        let uses = if self.ws {
            format!("{uses}use crate::pro::*;\n")
        } else {
            uses.to_string()
        };
        let derived = self.derived_impl(&sigs);
        let mut dispatch = self.dispatch_impl(&sigs, class);
        if self.ws {
            dispatch += &self.ws_dispatch(&sigs);
        }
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
        [header, &uses, &struct_decl, &content].join("\n")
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
    fn dispatch_impl(&self, sigs: &[Sig], class: &Class) -> String {
        let mut arms: Vec<String> = Vec::new();
        if class.methods.iter().any(|m| m.name == "handleMessage") {
            arms.push(format!("                \"handle_message\" => {{ self.handle_message({}, {}); crate::Value::Null }},", nth_arg(0), nth_arg(1)));
        }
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

    /// `emitWsHandlerDispatch`: a sync dispatch by handler name; async methods are spawned.
    fn ws_dispatch(&self, sigs: &[Sig]) -> String {
        let mut arms: Vec<String> = Vec::new();
        let mut seen = HashSet::new();
        for s in sigs {
            if s.name == "describe" || !seen.insert(s.name.clone()) {
                continue;
            }
            if s.is_async {
                arms.push(format!(
                    "            \"{0}\" => {{ crate::exchange_stubs::enqueue_spawn(\"{0}\", args.to_vec()); crate::Value::Null }},",
                    s.name
                ));
                continue;
            }
            let mut a: Vec<String> = (0..s.fixed).map(nth_arg).collect();
            if s.slice {
                a.push(format!(
                    "&args.get({}..).unwrap_or(&[]).to_vec()[..]",
                    s.fixed
                ));
            }
            let call = format!("self.{}({})", s.name, a.join(", "));
            arms.push(if s.returns_value {
                format!("            \"{}\" => {call},", s.name)
            } else {
                format!(
                    "            \"{}\" => {{ {call}; crate::Value::Null }},",
                    s.name
                )
            });
        }
        if arms.is_empty() {
            return String::new();
        }
        arms.sort();
        format!(
            "
impl {} {{
    /// Synchronous WS handler dispatch — routes a handler-name string (from the
    /// venue's handle_message dispatch table) to the real handler method.
    #[allow(dead_code, unreachable_patterns, clippy::all)]
    pub fn dispatch_ws_handler(&mut self, __name: &crate::Value, args: &[crate::Value]) -> crate::Value {{
        let __n = match __name {{ crate::Value::Str(s) => s.as_str(), _ => return crate::Value::Null }};
        match __n {{
{}
            _ => crate::Value::Null,
        }}
    }}
}}",
            self.core,
            arms.join("\n")
        )
    }

    fn method(&mut self, m: &Method) -> String {
        let sig = self.sig(m);
        self.current = sig.name.clone();
        self.write_backs = write_backs(&m.body);
        self.value_spawn = self.ws && value_spawn(&m.body);
        let recv = if sig.is_async || self.muts.contains(&sig.name) || rt::forced_mut(&sig.name) {
            "&mut self"
        } else {
            "&self"
        };
        self.mut_recv = recv == "&mut self";
        let mut params = vec![recv.to_string()];
        for p in m.params.iter().filter(|p| !is_optional(p)) {
            params.push(format!("mut {}: Value", rt::ident(&p.name)));
        }
        if sig.slice {
            params.push("optional_args: &[Value]".into());
        }
        let ret = if sig.returns_value { " -> Value" } else { "" };
        self.void_fn = !sig.returns_value;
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
        // A JSDoc inside the body leads the first statement, so it is kept where that
        // statement's comments are.
        let first = m.body.iter().find(|s| !matches!(s, Stmt::Comment(_)));
        if m.doc_inside && first.is_some_and(keeps_comments) {
            for l in &m.doc {
                let l = l.trim().replacen("/**", "/*", 1);
                let sp = if l.starts_with('*') { " " } else { "" };
                out += &format!("{}{sp}{l}\n", pad(2));
            }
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
        let mut narrowed_here = Vec::new();
        // `writeBackIndexedMutations`: (last mutation, write-back line).
        let mut write_back: Option<(usize, String)> = None;
        for (i, s) in stmts.iter().enumerate() {
            let trailing = matches!(s, Stmt::Comment(c) if c.trailing.is_some());
            if !trailing && let Some((_, line)) = write_back.take_if(|(end, _)| i > *end) {
                out.push(line);
            }
            if write_back.is_none()
                && let Some((end, line)) = index_write_back(stmts, i)
            {
                write_back = Some((end, format!("{}{line}", pad(level))));
            }
            // `narrowBoolLocals`: a boxed bool local used only by `is_true(&x)` and bool
            // reassignments in the rest of its block becomes a plain `bool`.
            if let Stmt::Let {
                name,
                init: Some(e),
                ..
            } = s
                && boxed_bool(unparen_comparison(e))
                && single_line(e)
                && narrowable(name, &stmts[i + 1..])
            {
                self.narrowed.push(name.clone());
                narrowed_here.push(name.clone());
            }
            match s {
                Stmt::Comment(c) => {
                    match c.trailing {
                        Some(_) => {
                            if keeps && let Some(last) = out.last_mut() {
                                // CCXT's `};\n` cleanup misses a `};` followed by a comment.
                                let prev = stmts[..i]
                                    .iter()
                                    .rev()
                                    .find(|s| !matches!(s, Stmt::Comment(_)));
                                if matches!(prev, Some(Stmt::Destructure { declare: false, .. }))
                                    && !last.ends_with(';')
                                {
                                    last.push(';');
                                }
                                last.push_str(&format!(" //{}", ccxt_comment(&c.text)));
                            }
                        }
                        None => pending.push(format!("{}//{}", pad(level), ccxt_comment(&c.text))),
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
            keeps = keeps_comments(s);
            let text = self.stmt(s, level);
            if keeps && !pending.is_empty() {
                out.push(format!("{}\n{text}", pending.join("\n")));
            } else {
                out.push(text);
            }
            pending.clear();
        }
        if let Some((_, line)) = write_back {
            out.push(line);
        }
        for n in narrowed_here {
            if let Some(k) = self.narrowed.iter().rposition(|x| *x == n) {
                self.narrowed.remove(k);
            }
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
        if self.write_backs.is_empty() && self.due.is_empty() {
            return self.stmt_body(s, level);
        }
        let key = format!("{s:?}");
        if let Some((consume, pairs)) = self.write_backs.get(&key).cloned()
            && let Stmt::Let { name, .. } = s
        {
            let req = rt::ident(name);
            let lines = pairs.iter().map(|(k, v)| {
                format!(
                    "{}crate::set_value(&mut {req}, &crate::Value::Str(\"{}\".to_string()), {v}.clone());",
                    pad(level),
                    rt::str_body(k)
                )
            });
            self.due.entry(consume).or_default().extend(lines);
        }
        let text = self.stmt_body(s, level);
        match self.due.remove(&key) {
            Some(lines) => format!("{}\n{text}", lines.join("\n")),
            None => text,
        }
    }

    fn stmt_body(&mut self, s: &Stmt, level: usize) -> String {
        let mut s = s.clone();
        // The line also shows the declared name or the assignment target.
        let words = match &s {
            Stmt::Let { name, .. } => trigger_word(&rt::ident(name)),
            Stmt::Assign { target, .. } => first_line_triggers(target),
            _ => false,
        };
        // An element write and a `return` print their value on the printer's level-0 path.
        let at = match &s {
            Stmt::Assign {
                target: Expr::Index { .. },
                ..
            }
            | Stmt::Return(Some(_))
                if self.ws =>
            {
                0
            }
            _ => level,
        };
        let target = match &mut s {
            Stmt::Let { init: Some(e), .. }
            | Stmt::Expr(e, _)
            | Stmt::Return(Some(e))
            | Stmt::Destructure { init: e, .. } => Some(e),
            Stmt::Assign { value, .. } => Some(value),
            _ => None,
        };
        let lets = match target {
            Some(e) => self.hoist(e, at, level, words),
            None => Vec::new(),
        };
        let outer = self.line_consumed;
        self.line_consumed |= !lets.is_empty();
        let spawn = std::mem::replace(&mut self.spawn_stmt, is_spawn_stmt(&s));
        let text = self.stmt_inner(&s, level);
        self.spawn_stmt = spawn;
        self.line_consumed = outer;
        if lets.is_empty() {
            text
        } else {
            format!("{}\n{text}", lets.join("\n"))
        }
    }

    /// The callee prints as `self.<name>(`: not routed through `self.parent`.
    fn prints_self_call(&self, callee: &Expr) -> bool {
        match callee {
            Expr::ThisMember(m) => {
                let n = rt::method_snake(&m.name);
                self.own_names.contains(&n)
                    || rt::base_name(&n)
                    || !self.parent_hops.iter().any(|h| h.contains(&n))
            }
            Expr::SuperMember(_) => self.parent.is_none(),
            Expr::ThisIndex(_) => true,
            _ => false,
        }
    }

    /// `hoistSelfArgFromMutCall` on one printed line: `e` starts the line, which is indented
    /// `line` and prints `e` at `level`.
    fn hoist(&mut self, e: &mut Expr, level: usize, line: usize, words: bool) -> Vec<String> {
        let mut lets = Vec::new();
        if !self.line_consumed
            && (words || first_line_triggers(e))
            && let Some((callee, zero, args)) =
                first_self_call_args(e, &|c| self.prints_self_call(c))
        {
            // Arguments print where the call prints them: level 0 on the out-of-order path.
            let at = match callee {
                _ if zero => 0,
                Some(c) if self.own_optional.contains_key(&c) => 0,
                _ => level,
            };
            let mut found = Vec::new();
            let selfish = |c: &Expr| self.prints_self_call(c);
            for a in args.iter_mut() {
                collect_hoists(a, &mut found, &selfish);
            }
            // Calls are numbered first, then field reads; the lets keep source order.
            let mut names = vec![String::new(); found.len()];
            for pass in [true, false] {
                for (k, h) in found.iter().enumerate() {
                    if matches!(&**h, Expr::Index { .. }) != pass {
                        names[k] = format!("__ws_arg_{}", self.ws_counter);
                        self.ws_counter += 1;
                    }
                }
            }
            // The pass consumed these lines: nothing inside is hoisted again.
            let outer = std::mem::replace(&mut self.line_consumed, true);
            for (h, name) in found.into_iter().zip(names) {
                let printed = self.value(h, at);
                lets.push(format!("{}let {name} = {};", pad(line), printed.trim()));
                *h = Expr::Ident(name);
            }
            self.line_consumed = outer;
        }
        lets
    }

    fn stmt_inner(&mut self, s: &Stmt, level: usize) -> String {
        let p = pad(level);
        match s {
            Stmt::Let { name, init, .. } => {
                let n = rt::ident(name);
                match init {
                    None => format!("{p}let mut {n}: Value = Value::Null;"),
                    Some(Expr::New { class, args }) if class == "Precise" => {
                        let a: Vec<String> = args.iter().map(|a| self.expr(a, level)).collect();
                        format!("{p}let mut {n} = Precise::new({});", a.join(", "))
                    }
                    // The printer leaves a `new X(..)` local untyped; an error is boxed.
                    Some(Expr::New { class, args }) if self.ws => {
                        let v = self.new_expr(&Expr::Ident(class.clone()), args, level);
                        if v.starts_with("crate::exchange_errors::") {
                            format!("{p}let mut {n} = Value::from({v});")
                        } else {
                            format!("{p}let mut {n} = {v};")
                        }
                    }
                    Some(e)
                        if self.narrowed.last() == Some(name)
                            && boxed_bool(unparen_comparison(e)) =>
                    {
                        let v = self.bool_text(unparen_comparison(e), level);
                        format!("{p}let mut {n}: bool = {};", v.trim())
                    }
                    Some(e) => {
                        let v = self.value(unparen_comparison(e), level);
                        let v = if early_ident(e) {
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
            Stmt::Destructure {
                names,
                init,
                declare: false,
            } => {
                let rhs = self.expr(init, 0);
                let sets: Vec<String> = names
                    .iter()
                    .enumerate()
                    .map(|(i, n)| {
                        let n = n.as_deref().map_or(String::new(), rt::ident);
                        format!("{n} = get_value(&__destr_tmp, &Value::Int({i}))")
                    })
                    .collect();
                format!("{p}{{ let __destr_tmp = {rhs}; {}; }}", sets.join("; "))
            }
            Stmt::Expr(e, _) => format!("{p}{};", self.expr(e, level)),
            Stmt::Assign { target, op, value } => {
                let a = self.assign(target, *op, value, level);
                // CCXT's `};` cleanup drops the `;` after a `{ let __t = ..; }` block.
                let semi = if std::mem::take(&mut self.block_stmt) {
                    ""
                } else {
                    ";"
                };
                format!("{p}{a}{semi}")
            }
            // Inside a `try` closure a returned local is cloned out of the borrow.
            Stmt::Return(Some(Expr::Ident(n)))
                if self.try_depth > 0 && !self.void_fn && !is_hash(n) && !is_error_class(n) =>
            {
                format!("{p}return {}.clone();", rt::ident(n))
            }
            // `(is_x(..))` loses its parentheses before the box (`return (is_X(...));` rule).
            Stmt::Return(Some(e)) => {
                format!("{p}return {};", self.value(unparen_comparison(e), 0).trim())
            }
            Stmt::Return(None) if self.try_depth > 0 && self.void_fn => format!("{p}return true;"),
            Stmt::Return(None) if self.void_fn => format!("{p}return;"),
            // `appendValueNullToVoidEnds`: a bare return in a `-> Value` fn.
            Stmt::Return(None) => format!("{p}return Value::Null;"),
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
            Stmt::Rethrow(n) => format!("{p}panic!(\"{{}}\", {});", rt::ident(n)),
            // `rewriteDynamicThrows`: a class held in a value is resolved at run time.
            Stmt::Throw { class, args } if !matches!(class, Expr::Ident(c) if c == "Error" || rt::error_class_name(c) || is_error_class(c)) =>
            {
                let c = self.expr(class, 0);
                let a: Vec<String> = args.iter().map(|a| self.expr(a, 0)).collect();
                format!(
                    "{p}panic!(\"{{}}\", crate::exchange_errors::create_error(&crate::runtime::stringify_param(&({c})), &crate::runtime::stringify_param(&({}))));",
                    a.join(", ")
                )
            }
            Stmt::Throw { class, args } => {
                let e = self.new_expr(class, args, 0);
                format!("{p}panic!(\"{{}}\", {e});")
            }
            Stmt::Delete(e) => match e {
                Expr::Index { object, index } => {
                    let o = self.place(object);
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
                // `rewriteTryCatchAsync`: the body runs under `catch_unwind`; a `return` inside
                // it travels out through the closure's result.
                let returns = has_return(body);
                let is_async = self.body_awaits(body);
                self.try_depth += 1;
                let b = self.block(body, level + 1).join("\n");
                self.try_depth -= 1;
                // A `break`/`continue` (even in a comment) would change target inside the
                // closure: CCXT keeps a plain block and drops the catch.
                if loop_exit_word(body) {
                    return format!("{p}{{\n{b}\n{p}}}");
                }
                let h = self.block(handler, level + 1).join("\n");
                let e = catch_var.strip_prefix('_').unwrap_or(catch_var);
                let (open, close) = if is_async {
                    (
                        "futures::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(async {",
                        ".await",
                    )
                } else {
                    (
                        "std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {",
                        "",
                    )
                };
                let fallthrough = if self.void_fn && returns {
                    "false"
                } else {
                    "Value::Null"
                };
                let head = format!(
                    "{p}let _try_result = {open}\n{b}\n{p} #[allow(unreachable_code)] {{ {fallthrough} }}}})){close};\n"
                );
                let caught = format!("let {e}: Value = panic_to_value(_try_err);");
                if !returns {
                    format!("{head}if let Err(_try_err) = _try_result {{ {caught}\n{h}\n{p}}}")
                } else if self.void_fn {
                    format!(
                        "{head}match _try_result {{ Ok(__try_ret) => {{ if __try_ret {{ return; }} }} Err(_try_err) => {{ {caught} \n{h}\n{p} }} }}"
                    )
                } else {
                    format!(
                        "{head}match _try_result {{ Ok(__try_ok) => {{ if !matches!(__try_ok, Value::Null) {{ return __try_ok; }} }} Err(_try_err) => {{ {caught} \n{h}\n{p} }} }}"
                    )
                }
            }
            _ => format!("{p}/* unsupported statement */"),
        }
    }

    fn assign(&mut self, target: &Expr, op: AssignOp, value: &Expr, level: usize) -> String {
        // `a[k] = v` is the printer's own form, which prints `v` at level 0.
        let (level, value) = if matches!(target, Expr::Index { .. }) {
            (0, value)
        } else {
            (level, unparen_comparison(value))
        };
        let v = self.value(value, level);
        let v = if matches!(op, AssignOp::Set) && bare_local(value) {
            format!("{v}.clone()")
        } else {
            v
        };
        let v = v.trim().to_string();
        // `x = new SomeError(..)`: the error is boxed into a `Value`.
        let v = if self.ws
            && matches!(target, Expr::Ident(_))
            && v.starts_with("crate::exchange_errors::")
        {
            format!("Value::from({v})")
        } else {
            v
        };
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
            // In a `&self` method CCXT writes into a clone of the field (the write is lost;
            // `sign` is `&self` in the trait).
            // A nested write reaches the field through `coerce_value_to_mut`
            // (`rewriteSelfFieldMutCloneCast`).
            let mut acc = match cur {
                // In WS the cast lands before the `&mut self` promotion: only async fns escape it.
                Expr::ThisMember(m)
                    if keys.len() > 1
                        && if self.ws {
                            !self.asyncs.contains(&self.current)
                        } else {
                            !self.mut_recv
                        } =>
                {
                    format!(
                        "unsafe {{ crate::runtime::coerce_value_to_mut(&self.{}) }}",
                        m.name
                    )
                }
                Expr::ThisMember(m) if !self.mut_recv => format!("&mut self.{}.clone()", m.name),
                _ => format!("&mut {}", self.place(cur)),
            };
            for k in &keys[..keys.len() - 1] {
                acc = format!("get_value_mut({acc}, &{})", self.expr(k, 0));
            }
            let last = self.expr(keys[keys.len() - 1], 0);
            // `splitAddElementBorrowConflicts`: a value reading the container is computed first.
            if mentions(value, cur) {
                return format!(
                    "{{ let __be_tmp = {v}; add_element_to_object({acc}, &{last}, __be_tmp); }}"
                );
            }
            return format!("add_element_to_object({acc}, &{last}, {v})");
        }
        // `rewriteGetValueAssignments`: `o.k = v` sets the entry.
        if let (AssignOp::Set, Expr::Member { object, name }) = (op, target) {
            let o = self.expr(object, 0);
            let k = format!("Value::Str(\"{name}\".to_string())");
            if mentions(value, object) {
                self.block_stmt = true;
                return format!(
                    "{{ let __sv_tmp = {v}; crate::set_value(&mut {o}, &{k}, __sv_tmp); }}"
                );
            }
            return format!("crate::set_value(&mut {o}, &{k}, {v})");
        }
        let t = self.place(target);
        if let (AssignOp::Set, Expr::Ident(n)) = (op, target)
            && self.narrowed.contains(n)
            && boxed_bool(unparen_comparison(value))
        {
            return format!(
                "{t} = {}",
                self.bool_text(unparen_comparison(value), level).trim()
            );
        }
        match op {
            AssignOp::Set => {
                if t.starts_with("self.") && v.starts_with("self.") {
                    self.block_stmt = true;
                    return format!("{{ let __t = {v}; {t} = __t; }}");
                }
                format!("{t} = {v}")
            }
            AssignOp::Add => format!("{t} = add(&{t}, {})", self.amp(value)),
            AssignOp::Sub => format!("{t} = subtract(&{t}, {})", self.amp(value)),
            AssignOp::Mul => format!("{t} = multiply(&{t}, {})", self.amp(value)),
            AssignOp::Div => format!("{t} = divide(&{t}, {})", self.amp(value)),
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
            _ => format!("is_true({})", self.amp(e)),
        }
    }

    /// The printed statements contain an `.await`.
    fn body_awaits(&self, stmts: &[Stmt]) -> bool {
        let known = |n: &str| {
            self.own_names.contains(n)
                || rt::base_name(n)
                || self.parent_hops.iter().any(|h| h.contains(n))
        };
        let mut dynamic = false;
        let mut body = stmts.to_vec();
        walk_exprs_mut(&mut body, &mut |e| {
            if matches!(e, Expr::Call { callee, .. } if matches!(&**callee, Expr::ThisIndex(_))) {
                dynamic = true;
            }
        });
        dynamic || awaits(stmts, &self.asyncs, &known)
    }

    /// A narrowed bool's value: the expression without its `Value::Bool` box.
    fn bool_text(&mut self, e: &Expr, level: usize) -> String {
        match e {
            Expr::Bool(b) => b.to_string(),
            _ if self_boxed(e) => {
                self.unbox = true;
                self.expr(e, level)
            }
            _ => self.expr(e, level),
        }
    }

    /// `&e`; a field behind `&` is not cloned.
    fn amp(&mut self, e: &Expr) -> String {
        match e {
            Expr::ThisMember(m) if !m.is_method => format!("&self.{}", m.name),
            _ => format!("&{}", self.expr(e, 0)),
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
        if bare_local(e) {
            format!("{s}.clone()")
        } else {
            s.trim().to_string()
        }
    }

    /// Arguments of `this.<name>(..)`. The printer splits a method with optional parameters
    /// (printing every argument at level 0); otherwise CCXT's `wrapVariadicCalls` splits a base
    /// method that takes `optional_args`.
    fn call_args(&mut self, name: &str, args: &[Expr], level: usize) -> String {
        let skip = std::mem::take(&mut self.skip_fixed);
        if let Some(&fixed) = self.own_optional.get(name) {
            let fixed = fixed.saturating_sub(skip).min(args.len());
            let mut out: Vec<String> = args[..fixed].iter().map(|a| self.arg(a, 0)).collect();
            let rest: Vec<String> = args[fixed..].iter().map(|a| self.arg(a, 0)).collect();
            out.push(format!("&[{}]", rest.join(", ")));
            return out.join(", ");
        }
        self.variadic_args(name, args, level)
    }

    fn variadic_args(&mut self, name: &str, args: &[Expr], level: usize) -> String {
        let snake = rt::method_snake(name);
        let split = self
            .rest_variadic
            .get(&snake)
            .copied()
            .or_else(|| rt::variadic(&snake));
        // `splitArgs("")` is one empty argument: a no-argument call of a one-fixed method
        // fills it with `Value::Null`.
        if args.is_empty() && split == Some(1) {
            return "Value::Null, &[]".into();
        }
        let Some(fixed) = split.filter(|f| args.len() >= *f) else {
            let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
            return a.join(", ");
        };
        let mut out: Vec<String> = args[..fixed].iter().map(|a| self.arg(a, level)).collect();
        let rest: Vec<String> = args[fixed..].iter().map(|a| self.arg(a, level)).collect();
        out.push(format!("&[{}]", rest.join(", ")));
        out.join(", ")
    }

    /// How a WS `await x` prints: `Some(true)` waits on a client flight
    /// (`lowerAwaitedFlights`), `Some(false)` drops the await (`stripAwaitFromMethods`).
    fn ws_await(&self, x: &Expr) -> Option<bool> {
        match x {
            // In a method that runs a spawn inline, the awaited value is plain.
            Expr::Ident(_) => Some(!self.value_spawn),
            Expr::Call { callee, .. } => match &**callee {
                Expr::Member { name, .. } => match rt::snake(name).as_str() {
                    "future" | "reusable_future" => Some(true),
                    "send" | "on_pong" | "decode_proto_msg" => Some(false),
                    _ => None,
                },
                Expr::ThisMember(m) if rt::snake(&m.name) == "decode_proto_msg" => Some(false),
                _ => None,
            },
            _ => None,
        }
    }

    /// A name `rewriteMethodRefsAsNull` treats as a method.
    fn method_ref(&self, name: &str) -> bool {
        let n = rt::snake(name);
        self.own_names.contains(&n)
            || rt::variadic(&n).is_some()
            || matches!(
                n.as_str(),
                "load_order_book"
                    | "handle_order_book"
                    | "handle_trade"
                    | "handle_trades"
                    | "handle_my_trade"
                    | "handle_my_trades"
                    | "handle_ticker"
                    | "handle_ohlcv"
                    | "handle_order"
                    | "handle_orders"
                    | "handle_balance"
                    | "handle_positions"
                    | "handle_message"
                    | "handle_order_book_subscription"
                    | "handle_liquidation"
                    | "handle_my_liquidation"
                    | "ping"
                    | "pong"
                    | "auth"
            )
    }

    fn new_expr(&mut self, class: &Expr, args: &[Expr], level: usize) -> String {
        if self.ws
            && let Expr::Ident(c) = class
        {
            if let Some(id) = c.strip_suffix("Rest") {
                return format!(
                    "crate::exchanges::{}::{}Core::new(None)",
                    id.to_lowercase(),
                    rt::capitalize(id)
                );
            }
            if c.starts_with("ArrayCache") || c.ends_with("OrderBook") {
                let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                let a = if a.is_empty() && c.starts_with("ArrayCache") {
                    "Value::Null".into()
                } else {
                    a.join(", ")
                };
                return format!("{c}::new({a})");
            }
        }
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
        let snake = rt::method_snake(name);
        // `serializeAwaitedSpawns`: a spawn used as a value runs inline.
        if self.ws
            && snake == "spawn"
            && !self.spawn_stmt
            && let [Expr::ThisMember(f), rest @ ..] = args
            && self.method_ref(&f.name)
        {
            let a: Vec<String> = rest.iter().map(|a| self.arg(a, level)).collect();
            return format!(
                "self.call_dynamic(\"{}\", vec![{}]).await",
                rt::snake(&f.name),
                a.join(", ")
            );
        }
        // `self.set_property(self, ..)` loses its `self` (the base method mutates `self`) after
        // the split that counted it.
        let (args, skip) = match args {
            [Expr::This, rest @ ..] if snake == "set_property" => (rest, 1),
            _ => (args, 0),
        };
        self.skip_fixed = skip;
        let known = self.own_names.contains(&snake)
            || rt::base_name(&snake)
            || self.parent_hops.iter().any(|h| h.contains(&snake));
        // `rewriteLiteralKeySafeCalls`: a literal key goes as a `&str`.
        let safe_k = [
            "value", "string", "integer", "float", "number", "bool", "dict", "list",
        ];
        if let Some(kind) = snake.strip_prefix("safe_")
            && !self.no_safe_k
            && safe_k.contains(&kind)
            && let [obj, Expr::Str(raw), rest @ ..] = args
            && !raw.contains('\\')
            && !raw.contains('"')
        {
            let level = if self.own_optional.contains_key(name) {
                0
            } else {
                level
            };
            let obj = self.arg(obj, level);
            // The rewrite's object pattern allows one level of nested parentheses.
            if paren_depth(&obj) <= 1 {
                // The rewrite is one regex pass: a safe call inside the slice is consumed by this
                // match and keeps its long form.
                let outer = std::mem::replace(&mut self.no_safe_k, true);
                let rest: Vec<String> = rest.iter().map(|a| self.arg(a, level)).collect();
                self.no_safe_k = outer;
                let tail = rest.join(", ");
                // The slice pattern is `&\[[^\]]*\]\)`: its first `]` must close the call.
                let closes = tail
                    .find(']')
                    .is_none_or(|i| tail[i + 1..].starts_with(')'));
                if closes {
                    let key = js_string_value(raw);
                    return format!("self.safe_{kind}_k({obj}, \"{key}\", &[{tail}])");
                }
            }
        }
        let a = if !known {
            // An implicit API endpoint: every argument travels in the slice.
            let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
            format!("&[{}]", a.join(", "))
        } else {
            self.call_args(name, args, level)
        };
        let routed = if self.own_names.contains(&snake) || rt::base_name(&snake) {
            format!("self.{snake}({a})")
        } else {
            let depth = self
                .parent_hops
                .iter()
                .position(|h| h.contains(&snake))
                .map_or(self.api_hop, |d| d + 1);
            if self.parent.is_some() {
                format!("self.{}{snake}({a})", "parent.".repeat(depth))
            } else {
                format!("self.{snake}({a})")
            }
        };
        let closes_cycle = self.own_names.contains(&snake)
            && self
                .reach
                .get(&snake)
                .is_some_and(|r| r.contains(&self.current));
        if closes_cycle && self.asyncs.contains(&snake) {
            // A recursive async call needs a boxed future.
            format!("Box::pin({routed}).await")
        } else if !known || self.asyncs.contains(&snake) {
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
            // `rewriteMethodRefsAsNull`: a WS method passed as a value is its name.
            Expr::ThisMember(m) if self.ws && self.method_ref(&m.name) => {
                format!("Value::Str(\"{}\".to_string()).clone()", rt::snake(&m.name))
            }
            Expr::ThisMember(m) => format!("self.{}.clone()", m.name),
            Expr::Member { object, name } if self.ws && name == "hashmap" => match &**object {
                Expr::ThisMember(m) => format!("self.{}.hashmap()", m.name),
                o => format!("{}.hashmap()", self.expr(o, 0)),
            },
            Expr::ThisIndex(k) => format!("self.prop(&{})", self.expr(k, 0)),
            // `(x as T)` prints as `x`.
            Expr::Paren(x) if matches!(&**x, Expr::Cast { .. }) => self.expr(x, level),
            // A field of a local object (`new Precise(..)`) is a map entry.
            Expr::Member { object, name } => format!(
                "get_value(&{}, &Value::Str(\"{name}\".to_string()))",
                self.expr(object, 0)
            ),
            Expr::Paren(x) => format!("({})", self.expr(x, level)),
            Expr::Cast { expr, .. } => self.expr(expr, level),
            Expr::Await(x, _) if self.ws && self.ws_await(x).is_some() => {
                let s = self.expr(x, level);
                match self.ws_await(x) {
                    Some(true) => format!("crate::exchange_stubs::ws_await_flight(&{s}).await"),
                    _ => s,
                }
            }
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
                let mut acc = match strip_wrappers(cur) {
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
            Expr::NewDynamic { class, args } => {
                let a: Vec<String> = args
                    .iter()
                    .map(|a| {
                        format!(
                            "&crate::runtime::stringify_param(&({}))",
                            self.expr(a, level)
                        )
                    })
                    .collect();
                format!(
                    "Value::from(crate::exchange_errors::create_error(&crate::runtime::stringify_param(&({})), {}))",
                    self.expr(class, level),
                    a.join(", ")
                )
            }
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
                let mut t = self.value(then, 0);
                if bare_local(then) {
                    t = format!("{t}.clone()");
                }
                let mut o = self.value(otherwise, 0);
                if early_ident(otherwise) {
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
                Expr::SuperMember(m) => match &self.parent {
                    Some(_) => {
                        let a = self.variadic_args(&m.name, args, level);
                        format!("self.parent.{}({a})", rt::snake(&m.name))
                    }
                    None => {
                        // The printer's out-of-order path prints the arguments at level 0.
                        let level = if self.own_optional.contains_key(&m.name) {
                            0
                        } else {
                            level
                        };
                        let a = self.variadic_args(
                            &format!("super_{}", rt::snake(&m.name)),
                            args,
                            level,
                        );
                        format!("self.super_{}({a})", rt::snake(&m.name))
                    }
                },
                Expr::Member { object, name } if self.ws => {
                    let mut a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                    let o = match &**object {
                        Expr::ThisMember(m) => format!("self.{}", m.name),
                        _ => self.expr(object, 0),
                    };
                    let name = rt::snake(name);
                    match name.as_str() {
                        // The client's methods take a slice.
                        "resolve" | "reject" | "future" | "send" | "on_pong" => {
                            // `wrapInlineErrorsInValueSlices` and the `reject(error)` rewrite.
                            if a.first().is_some_and(|x| {
                                x.starts_with("crate::exchange_errors::")
                                    || name == "reject" && x == "error.clone()"
                            }) {
                                a[0] = format!("Value::from({})", a[0]);
                            }
                            format!("{o}.{name}(&[{}])", a.join(", "))
                        }
                        "reset" if a.is_empty() => format!("{o}.reset0()"),
                        _ => format!("{o}.{name}({})", a.join(", ")),
                    }
                }
                Expr::Member { object, name } => {
                    let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                    format!("{}.{name}({})", self.expr(object, 0), a.join(", "))
                }
                Expr::ThisIndex(k) => {
                    // `rewriteDynamicSelfCalls`: `this[name](..)` dispatches by name.
                    let name = self.arg(k, 0);
                    let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                    format!("self.call_method({name}, &[{}]).await", a.join(", "))
                }
                // `handler.call (this, ..)`: a handler held in a value.
                Expr::Ident(n) if self.ws && !crate::runtime::is_base_function(n) => {
                    let a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                    format!(
                        "self.dispatch_ws_handler(&{}, &[{}])",
                        rt::ident(n),
                        a.join(", ")
                    )
                }
                Expr::Ident(n) => {
                    let mut a: Vec<String> = args.iter().map(|a| self.arg(a, level)).collect();
                    if n == "jwt" {
                        // `normalizeJwtCalls`: the runtime `jwt` takes exactly five arguments.
                        let defaults = [
                            "Value::Null",
                            "Value::Null",
                            "Value::Null",
                            "Value::Bool(false)",
                            "Value::Null",
                        ];
                        a.truncate(5);
                        while a.len() < 5 {
                            a.push(defaults[a.len()].into());
                        }
                    }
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
                let unbox = std::mem::take(&mut self.unbox);
                let r = self.amp(right);
                let l = self.amp(left);
                let s = format!("in_op({r}, {l})");
                return if unbox {
                    s
                } else {
                    format!("Value::Bool({s})")
                };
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
        let bx = |s: String, unbox: bool| {
            if unbox {
                s
            } else {
                format!("Value::Bool({s})")
            }
        };
        let unbox = std::mem::take(&mut self.unbox);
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
                let v = if args.get(1).is_some_and(early_ident) {
                    format!("{}.clone()", arg(1))
                } else {
                    arg(1)
                };
                // `rewriteInlineFieldAppends`: `a[k].push(v)` appends in place.
                if let Some(Expr::Index { object, index }) = args.first() {
                    let o = self.amp(object);
                    let k = self.expr(index, 0);
                    return format!(
                        "crate::runtime::append_to_object_array(&mut {}, &{k}, {v})",
                        o.trim_start_matches('&')
                    );
                }
                // A WS field (`orderbook.cache`) prints as an index too.
                if let Some(Expr::Member { object, name }) = args.first().map(strip_wrappers) {
                    let o = self.amp(object);
                    return format!(
                        "crate::runtime::append_to_object_array(&mut {}, &Value::Str(\"{name}\".to_string()), {v})",
                        o.trim_start_matches('&')
                    );
                }
                format!("append_to_array(&mut {x}, {v})")
            }
            Upper => format!("to_upper(&{x})"),
            Lower => format!("to_lower(&{x})"),
            StartsWith => bx(format!("starts_with(&{x}, &{})", arg(1)), unbox),
            EndsWith => bx(format!("ends_with(&{x}, &{})", arg(1)), unbox),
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
            IsArray => bx(format!("is_array(&{x})"), unbox),
            IsInteger => format!("is_integer(&{x})"),
            ParseFloat => format!("crate::runtime::parse_float(&{x})"),
            ParseInt => format!("crate::runtime::parse_int(&{x})"),
            PromiseAll => format!("promise_all(&{x})"),
            Precise(m) => {
                // `dropExtraPreciseArgs`: a precision argument is dropped, except for division.
                let mut refs: Vec<String> = a.iter().map(|x| format!("&{x}")).collect();
                let mut name = m.clone();
                let two = [
                    "stringMul",
                    "stringAdd",
                    "stringSub",
                    "stringMod",
                    "stringEq",
                    "stringGt",
                    "stringGe",
                    "stringLt",
                    "stringLe",
                ];
                if m == "stringDiv" && refs.len() == 3 {
                    name = "stringDivPrec".into();
                } else if (m == "stringDiv" || two.contains(&m.as_str())) && refs.len() > 2 {
                    refs.truncate(2);
                }
                format!("crate::precise::Precise::{name}({})", refs.join(", "))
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
            // Each `m.insert` is its own line for the hoisting pass.
            let mut value = value.clone();
            let lets = self.hoist(&mut value, 0, level + 2, trigger_word(&k));
            let outer = self.line_consumed;
            self.line_consumed |= !lets.is_empty();
            lines.extend(lets);
            let value = &value;
            let mut v = self.value(value, 0);
            self.line_consumed = outer;
            // CCXT's clone regex reads the key as `[^,]+`.
            if early_ident(value) && !k.contains(',') {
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

/// `hoistSelfArgFromMutCall` tests the line for these words anywhere, not only as calls.
fn trigger_word(text: &str) -> bool {
    text.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
        .any(|w| HOIST_TRIGGERS.contains(&w))
}

/// A trigger word on the first line: a call, a name or a string outside object literals
/// (which print on later lines).
fn first_line_triggers(e: &Expr) -> bool {
    first_line_scan(e) == Some(true)
}

/// Scans `e` in print order: `Some(true)` at a trigger word, `Some(false)` where the first
/// line ends (an object literal opens), `None` to keep going.
fn first_line_scan(e: &Expr) -> Option<bool> {
    fn seq<'a>(es: impl IntoIterator<Item = &'a Expr>) -> Option<bool> {
        es.into_iter().find_map(first_line_scan)
    }
    let word = |t: &str| trigger_word(t).then_some(true);
    match e {
        Expr::Object { .. } => Some(false),
        Expr::Ident(n) => word(&rt::ident(n)),
        Expr::Str(raw) => word(&js_string_value(raw)),
        Expr::ThisMember(m) | Expr::SuperMember(m) => word(&m.name),
        Expr::Member { object, name } => first_line_scan(object).or_else(|| word(name)),
        Expr::Call { callee, args, .. } => {
            let named = match &**callee {
                Expr::ThisMember(m) | Expr::SuperMember(m) => {
                    HOIST_TRIGGERS.contains(&rt::snake(&m.name).as_str())
                }
                Expr::ThisIndex(_) => true,
                _ => false,
            };
            if named {
                return Some(true);
            }
            first_line_scan(callee).or_else(|| seq(args))
        }
        Expr::Await(x, _) | Expr::Paren(x) | Expr::Cast { expr: x, .. } => first_line_scan(x),
        Expr::Unary { operand, .. } => first_line_scan(operand),
        Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
            seq([&**left, &**right])
        }
        Expr::Conditional {
            test,
            then,
            otherwise,
        } => seq([&**test, &**then, &**otherwise]),
        Expr::Index { object, index } => seq([&**object, &**index]),
        Expr::Builtin { args, .. } => seq(args),
        Expr::Array { items, .. } => items.iter().find_map(|i| match i {
            Elem::Item(x) => first_line_scan(x),
            Elem::Comment(_) => None,
        }),
        _ => None,
    }
}

/// The arguments of the leftmost `self.<method>(..)` call.
/// Also the callee's name (`None` for `this[name](..)`) and whether the call prints inside a
/// level-0 context (an array item or an indexed object).
fn first_self_call_args<'e>(
    e: &'e mut Expr,
    selfish: &dyn Fn(&Expr) -> bool,
) -> Option<(Option<String>, bool, &'e mut Vec<Expr>)> {
    let is_self_call = matches!(&*e, Expr::Call { callee, .. } if selfish(callee));
    if is_self_call {
        return match e {
            Expr::Call { callee, args, .. } => {
                let name = match &**callee {
                    Expr::ThisMember(m) | Expr::SuperMember(m) => Some(m.name.clone()),
                    _ => None,
                };
                Some((name, false, args))
            }
            _ => None,
        };
    }
    let first_self_call_args = |x: &'e mut Expr| first_self_call_args(x, selfish);
    match e {
        Expr::Call { args, .. } | Expr::Builtin { args, .. } => {
            args.iter_mut().find_map(first_self_call_args)
        }
        Expr::Await(x, _) | Expr::Paren(x) | Expr::Cast { expr: x, .. } => first_self_call_args(x),
        Expr::Unary { operand, .. } => first_self_call_args(operand),
        // Array items and indexed objects print at level 0.
        Expr::Array { items, .. } => items
            .iter_mut()
            .find_map(|i| match i {
                Elem::Item(x) => first_self_call_args(x),
                _ => None,
            })
            .map(|(n, _, a)| (n, true, a)),
        Expr::Index { object, index } => first_self_call_args(object)
            .or_else(|| first_self_call_args(index))
            .map(|(n, _, a)| (n, true, a)),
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
fn collect_hoists<'e>(
    e: &'e mut Expr,
    out: &mut Vec<&'e mut Expr>,
    selfish: &dyn Fn(&Expr) -> bool,
) {
    let hoist = match &*e {
        Expr::Call { callee, .. } => selfish(callee) && !matches!(&**callee, Expr::ThisIndex(_)),
        Expr::Await(x, _) => matches!(&**x, Expr::Call { callee, .. }
            if selfish(callee) && !matches!(&**callee, Expr::ThisIndex(_))),
        // The pattern `get_value(&self.x` matches the innermost read of a chain.
        Expr::Index { object, .. } => {
            matches!(strip_wrappers(object), Expr::ThisMember(m) if !m.is_method)
        }
        _ => false,
    };
    if hoist {
        out.push(e);
        return;
    }
    match e {
        Expr::Call { callee, args, .. } => {
            collect_hoists(callee, out, selfish);
            args.iter_mut()
                .for_each(|a| collect_hoists(a, out, selfish));
        }
        Expr::Builtin { args, .. } | Expr::New { args, .. } => args
            .iter_mut()
            .for_each(|a| collect_hoists(a, out, selfish)),
        Expr::NewDynamic { class, args } => {
            collect_hoists(class, out, selfish);
            args.iter_mut()
                .for_each(|a| collect_hoists(a, out, selfish));
        }
        Expr::Array { items, .. } => items.iter_mut().for_each(|i| {
            if let Elem::Item(x) = i {
                collect_hoists(x, out, selfish)
            }
        }),
        Expr::Object { entries, .. } => entries.iter_mut().for_each(|i| {
            if let Elem::Item((_, x)) = i {
                collect_hoists(x, out, selfish)
            }
        }),
        Expr::Await(x, _)
        | Expr::Paren(x)
        | Expr::Cast { expr: x, .. }
        | Expr::Unary { operand: x, .. }
        | Expr::TypeIs { operand: x, .. } => collect_hoists(x, out, selfish),
        Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
            collect_hoists(left, out, selfish);
            collect_hoists(right, out, selfish);
        }
        Expr::Index { object, index } => {
            collect_hoists(object, out, selfish);
            collect_hoists(index, out, selfish);
        }
        Expr::Conditional {
            test,
            then,
            otherwise,
        } => {
            collect_hoists(test, out, selfish);
            collect_hoists(then, out, selfish);
            collect_hoists(otherwise, out, selfish);
        }
        _ => {}
    }
}

/// Methods that write a field of `this` or call a method that does, to a fixpoint.
/// The `&mut self` methods of a WS class's REST namesake: they seed the WS promotion.
fn rest_muts(class: &Class, parents: &[Module]) -> HashSet<String> {
    let Some(rest) = parents
        .iter()
        .filter(|m| !m.ws)
        .filter_map(|m| m.classes.first())
        .find(|c| c.name == class.name)
    else {
        return HashSet::new();
    };
    let mut out = mut_methods(rest, false, &HashSet::new());
    for m in &rest.methods {
        let n = rt::snake(&m.name);
        if m.is_async || rt::forced_mut(&n) {
            out.insert(n);
        }
    }
    out
}

/// `promoteSelfMutMethods`. In WS a write through `&mut self.<field>` or a handler dispatch
/// also promotes, and `seeds` are the REST namesake's `&mut self` methods.
fn mut_methods(class: &Class, ws: bool, seeds: &HashSet<String>) -> HashSet<String> {
    let mut muts: HashSet<String> = HashSet::new();
    loop {
        let before = muts.len();
        for m in &class.methods {
            let name = rt::snake(&m.name);
            if muts.contains(&name) {
                continue;
            }
            let mut found = writes_field(&m.body) || ws && ws_mut_seed(&m.body);
            let mut body = m.body.clone();
            walk_exprs_mut(&mut body, &mut |e| {
                if let Expr::Call { callee, .. } = e
                    && let Expr::ThisMember(c) | Expr::SuperMember(c) = &**callee
                {
                    let n = rt::snake(&c.name);
                    if rt::mut_seed(&n) || muts.contains(&n) || seeds.contains(&n) {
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

/// A WS body that prints `&mut self.<field>` (a one-key write into a field) or dispatches a
/// handler (`f.call (this, ..)`).
fn ws_mut_seed(stmts: &[Stmt]) -> bool {
    fn field_write(stmts: &[Stmt]) -> bool {
        stmts.iter().any(|s| match s {
            Stmt::Assign {
                target: Expr::Index { object, .. },
                op: AssignOp::Set,
                ..
            }
            | Stmt::Delete(Expr::Index { object, .. }) => matches!(&**object, Expr::ThisMember(_)),
            Stmt::If {
                branches,
                otherwise,
            } => {
                branches.iter().any(|(_, b)| field_write(b))
                    || otherwise.as_deref().is_some_and(field_write)
            }
            Stmt::ForRange { body, .. } | Stmt::While { body, .. } => field_write(body),
            Stmt::Try { body, handler, .. } => field_write(body) || field_write(handler),
            _ => false,
        })
    }
    let mut found = field_write(stmts);
    let mut body = stmts.to_vec();
    walk_exprs_mut(&mut body, &mut |e| {
        if let Expr::Call { callee, .. } = e
            && let Expr::Ident(n) = &**callee
            && !crate::runtime::is_base_function(n)
        {
            found = true;
        }
    });
    found
}

/// `writeBackAliasedArrayMutations`: `let req = {k: local, ..}`, then `local` mutated before
/// the first statement that passes `req` on. Keyed by statement address.
fn write_backs(body: &[Stmt]) -> HashMap<String, (String, Vec<(String, String)>)> {
    fn flatten<'a>(stmts: &'a [Stmt], out: &mut Vec<&'a Stmt>) {
        for s in stmts {
            out.push(s);
            match s {
                Stmt::If {
                    branches,
                    otherwise,
                } => {
                    for (_, b) in branches {
                        flatten(b, out);
                    }
                    if let Some(o) = otherwise {
                        flatten(o, out);
                    }
                }
                Stmt::ForRange { body, .. } | Stmt::While { body, .. } => flatten(body, out),
                Stmt::Try { body, handler, .. } => {
                    flatten(body, out);
                    flatten(handler, out);
                }
                _ => {}
            }
        }
    }
    fn aliases(entries: &[Elem<(Key, Expr)>], out: &mut Vec<(String, String)>) {
        for e in entries {
            let Elem::Item((k, v)) = e else { continue };
            match v {
                Expr::Ident(n) if early_ident(v) => {
                    let k = match k {
                        Key::Quoted(raw) => js_string_value(raw),
                        Key::Ident(n) => n.clone(),
                    };
                    out.push((k, rt::ident(n)));
                }
                Expr::Object { entries, .. } => aliases(entries, out),
                _ => {}
            }
        }
    }
    // A statement that writes into `v` through `&mut v`.
    fn mutates(s: &Stmt, v: &str) -> bool {
        let is_v = |e: &Expr| matches!(strip_wrappers(e), Expr::Ident(n) if rt::ident(n) == v);
        match s {
            Stmt::Expr(
                Expr::Builtin {
                    builtin: Builtin::ArrayPush,
                    args,
                },
                _,
            ) => args.first().is_some_and(is_v),
            Stmt::Assign {
                target: Expr::Index { object, .. },
                op: AssignOp::Set,
                ..
            } => is_v(object),
            _ => false,
        }
    }
    // The statement's own line passes `req` by value (`req.clone()`).
    fn passes(s: &Stmt, req: &str) -> bool {
        let is_req = |e: &Expr| matches!(strip_wrappers(e), Expr::Ident(n) if n == req);
        fn walk(e: &Expr, hit: &mut bool, is_req: &dyn Fn(&Expr) -> bool) {
            match e {
                Expr::Call { callee, args, .. } => {
                    *hit |= args.iter().any(is_req);
                    walk(callee, hit, is_req);
                    args.iter().for_each(|a| walk(a, hit, is_req));
                }
                Expr::Object { entries, .. } => {
                    for en in entries {
                        if let Elem::Item((_, v)) = en {
                            *hit |= is_req(v);
                            walk(v, hit, is_req);
                        }
                    }
                }
                Expr::Array { items, .. } => {
                    for i in items {
                        if let Elem::Item(x) = i {
                            *hit |= is_req(x);
                            walk(x, hit, is_req);
                        }
                    }
                }
                Expr::Await(x, _) | Expr::Paren(x) | Expr::Cast { expr: x, .. } => {
                    walk(x, hit, is_req)
                }
                Expr::Unary { operand, .. } => walk(operand, hit, is_req),
                Expr::Binary { left, right, .. } | Expr::Logical { left, right, .. } => {
                    walk(left, hit, is_req);
                    walk(right, hit, is_req);
                }
                Expr::Conditional {
                    test,
                    then,
                    otherwise,
                } => {
                    walk(test, hit, is_req);
                    walk(then, hit, is_req);
                    walk(otherwise, hit, is_req);
                }
                Expr::Builtin { args, .. } => args.iter().for_each(|a| walk(a, hit, is_req)),
                Expr::Index { object, index } => {
                    walk(object, hit, is_req);
                    walk(index, hit, is_req);
                }
                _ => {}
            }
        }
        let mut hit = false;
        match s {
            Stmt::Let { init: Some(e), .. } => {
                hit = is_req(e);
                walk(e, &mut hit, &is_req);
            }
            Stmt::Assign { value, .. } => {
                hit = is_req(value);
                walk(value, &mut hit, &is_req);
            }
            Stmt::Expr(e, _) | Stmt::Return(Some(e)) | Stmt::Destructure { init: e, .. } => {
                walk(e, &mut hit, &is_req)
            }
            Stmt::If { branches, .. } => walk(&branches[0].0, &mut hit, &is_req),
            _ => {}
        }
        hit
    }
    let mut flat = Vec::new();
    flatten(body, &mut flat);
    let mut out = HashMap::new();
    for (i, s) in flat.iter().enumerate() {
        let Stmt::Let {
            name,
            init: Some(Expr::Object { entries, .. }),
            ..
        } = s
        else {
            continue;
        };
        let mut pairs = Vec::new();
        aliases(entries, &mut pairs);
        if pairs.is_empty() {
            continue;
        }
        let mut mutated: HashSet<String> = HashSet::new();
        for t in &flat[i + 1..] {
            for (_, v) in &pairs {
                if mutates(t, v) {
                    mutated.insert(v.clone());
                }
            }
            if passes(t, name) {
                let due: Vec<(String, String)> = pairs
                    .iter()
                    .filter(|(_, v)| mutated.contains(v))
                    .cloned()
                    .collect();
                if !due.is_empty() {
                    out.insert(format!("{s:?}"), (format!("{t:?}"), due));
                }
                break;
            }
        }
    }
    out
}

/// `rewriteTryCatchAsync` tests the try body's text for the words `break`/`continue`.
fn loop_exit_word(stmts: &[Stmt]) -> bool {
    let word = |t: &str| {
        t.split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .any(|w| w == "break" || w == "continue")
    };
    stmts.iter().any(|s| match s {
        Stmt::Break | Stmt::Continue => true,
        Stmt::Comment(c) => word(&c.text),
        Stmt::If {
            branches,
            otherwise,
        } => {
            branches.iter().any(|(_, b)| loop_exit_word(b))
                || otherwise.as_deref().is_some_and(loop_exit_word)
        }
        Stmt::ForRange { body, .. } | Stmt::While { body, .. } => loop_exit_word(body),
        Stmt::Try { body, handler, .. } => loop_exit_word(body) || loop_exit_word(handler),
        _ => false,
    })
}

fn is_spawn(e: &Expr) -> bool {
    matches!(e, Expr::Call { callee, .. }
        if matches!(&**callee, Expr::ThisMember(m) if m.name == "spawn"))
}

fn is_spawn_stmt(s: &Stmt) -> bool {
    matches!(s, Stmt::Expr(e, _) if is_spawn(e))
}

/// A spawn whose result is used: anywhere but as its own statement.
fn value_spawn(stmts: &[Stmt]) -> bool {
    let mut body: Vec<Stmt> = stmts.to_vec();
    // Statement spawns are taken out first; any spawn left is a value.
    fn drop_stmt_spawns(stmts: &mut Vec<Stmt>) {
        stmts.retain(|s| !is_spawn_stmt(s));
        for s in stmts.iter_mut() {
            match s {
                Stmt::If {
                    branches,
                    otherwise,
                } => {
                    for (_, b) in branches.iter_mut() {
                        drop_stmt_spawns(b);
                    }
                    if let Some(o) = otherwise {
                        drop_stmt_spawns(o);
                    }
                }
                Stmt::ForRange { body, .. } | Stmt::While { body, .. } => drop_stmt_spawns(body),
                Stmt::Try { body, handler, .. } => {
                    drop_stmt_spawns(body);
                    drop_stmt_spawns(handler);
                }
                _ => {}
            }
        }
    }
    drop_stmt_spawns(&mut body);
    let mut found = false;
    walk_exprs_mut(&mut body, &mut |e| found |= is_spawn(e));
    found
}

fn writes_field(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        // Only `this.x = ..`: an element write into a field does not promote the receiver.
        Stmt::Assign { target, .. } => matches!(target, Expr::ThisMember(_)),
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

/// A bare local in the printed text: CCXT clones it in a by-value position. Casts print as
/// their operand; constants, hash names and error classes print as literals.
fn bare_local(e: &Expr) -> bool {
    match e {
        Expr::Cast { expr, .. } => bare_local(expr),
        Expr::Ident(n) => {
            !is_constant(n) && !is_hash(n) && !is_error_class(n) && !n.starts_with("__ws_arg_")
        }
        _ => false,
    }
}

/// An identifier as CCXT's early regex pass sees it (before hash names and error classes
/// become literals): `m.insert(.., x)` and `let mut y: Value = x;` clone it.
fn early_ident(e: &Expr) -> bool {
    match e {
        Expr::Cast { expr, .. } => early_ident(expr),
        Expr::Ident(n) => !is_constant(n) && !n.starts_with("__ws_arg_"),
        _ => false,
    }
}

/// `(a == b)` prints without its parentheses in a value position.
fn unparen_comparison(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(x) if is_bool(x) => x,
        _ => e,
    }
}

/// The printed expression stays on one line (no object literal).
fn single_line(e: &Expr) -> bool {
    let mut ok = true;
    let mut x = e.clone();
    walk_expr_mut(&mut x, &mut |e| {
        if matches!(e, Expr::Object { .. }) {
            ok = false;
        }
    });
    ok
}

/// Every later use of `name` in the block prints as `is_true(&name)` or a bool reassignment.
fn narrowable(name: &str, rest: &[Stmt]) -> bool {
    rest.iter().all(|s| stmt_uses_ok(name, s))
}

fn stmt_uses_ok(name: &str, s: &Stmt) -> bool {
    let e_ok = |e: &Expr| uses_ok(name, e, false);
    match s {
        Stmt::Let { name: n, init, .. } => n != name && init.as_ref().is_none_or(e_ok),
        Stmt::Destructure { names, init, .. } => {
            !names.iter().any(|n| n.as_deref() == Some(name)) && e_ok(init)
        }
        Stmt::Assign { target, op, value } => {
            if let Expr::Ident(n) = target
                && n == name
            {
                return matches!(op, AssignOp::Set)
                    && boxed_bool(unparen_comparison(value))
                    && single_line(value)
                    && e_ok(value);
            }
            e_ok(target) && e_ok(value)
        }
        Stmt::Expr(e, _) | Stmt::Return(Some(e)) | Stmt::Delete(e) => e_ok(e),
        Stmt::If {
            branches,
            otherwise,
        } => {
            branches
                .iter()
                .all(|(t, b)| uses_ok(name, t, true) && narrowable(name, b))
                && otherwise.as_deref().is_none_or(|b| narrowable(name, b))
        }
        Stmt::ForRange {
            var,
            start,
            end,
            body,
            ..
        } => var != name && e_ok(start) && e_ok(end) && narrowable(name, body),
        Stmt::While { test, body } => uses_ok(name, test, true) && narrowable(name, body),
        Stmt::Try {
            body,
            catch_var,
            handler,
        } => catch_var != name && narrowable(name, body) && narrowable(name, handler),
        Stmt::Throw { class, args } => e_ok(class) && args.iter().all(e_ok),
        Stmt::Rethrow(n) => n != name,
        _ => true,
    }
}

/// `cond`: `e` is printed through `printCondition`, where a bare `name` is `is_true(&name)`.
fn uses_ok(name: &str, e: &Expr, cond: bool) -> bool {
    let sub = |x: &Expr| uses_ok(name, x, false);
    let c = |x: &Expr| uses_ok(name, x, true);
    match e {
        Expr::Ident(n) => n != name || cond,
        Expr::Unary {
            op: UnaryOp::Not,
            operand,
        } => c(operand),
        Expr::Logical { left, right, .. } => c(left) && c(right),
        Expr::Conditional {
            test,
            then,
            otherwise,
        } => c(test) && sub(then) && sub(otherwise),
        Expr::Binary { left, right, .. } => sub(left) && sub(right),
        Expr::Unary { operand, .. } | Expr::TypeIs { operand, .. } => sub(operand),
        Expr::Paren(x) | Expr::Await(x, _) | Expr::Cast { expr: x, .. } | Expr::ThisIndex(x) => {
            sub(x)
        }
        Expr::Member { object, .. } => sub(object),
        Expr::Index { object, index } => sub(object) && sub(index),
        Expr::Call { callee, args, .. } => sub(callee) && args.iter().all(sub),
        Expr::Builtin { args, .. } | Expr::New { args, .. } => args.iter().all(sub),
        Expr::NewDynamic { class, args } => sub(class) && args.iter().all(sub),
        Expr::Array { items, .. } => items.iter().all(|i| !matches!(i, Elem::Item(x) if !sub(x))),
        Expr::Object { entries, .. } => entries
            .iter()
            .all(|i| !matches!(i, Elem::Item((_, x)) if !sub(x))),
        _ => true,
    }
}

/// `value` reads the container `c` of an element assignment (by name, or `self` for a field).
fn mentions(value: &Expr, c: &Expr) -> bool {
    let mut found = false;
    let mut v = value.clone();
    walk_expr_mut(&mut v, &mut |e| match (c, &*e) {
        (Expr::Ident(n), Expr::Ident(m)) if n == m => found = true,
        (Expr::ThisMember(_), Expr::This | Expr::ThisMember(_) | Expr::ThisIndex(_)) => {
            found = true
        }
        _ => {}
    });
    found
}

/// Deepest parenthesis nesting outside string literals.
fn paren_depth(text: &str) -> usize {
    let (mut depth, mut max, mut in_str, mut esc) = (0usize, 0usize, false, false);
    for c in text.chars() {
        if in_str {
            match c {
                _ if esc => esc = false,
                '\\' => esc = true,
                '"' => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' => {
                depth += 1;
                max = max.max(depth);
            }
            ')' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    max
}

/// Printed as `Value::Bool(..)`: a bool expression or literal.
fn boxed_bool(e: &Expr) -> bool {
    matches!(e, Expr::Bool(_)) || is_bool(e) || self_boxed(e)
}

/// Helpers whose printed form carries its own `Value::Bool(..)` box.
fn self_boxed(e: &Expr) -> bool {
    matches!(
        e,
        Expr::Builtin {
            builtin: Builtin::IsArray | Builtin::StartsWith | Builtin::EndsWith,
            ..
        } | Expr::Binary {
            op: BinaryOp::In,
            ..
        }
    )
}

/// A `return` anywhere in the statements.
fn has_return(stmts: &[Stmt]) -> bool {
    stmts.iter().any(|s| match s {
        Stmt::Return(_) => true,
        Stmt::If {
            branches,
            otherwise,
        } => {
            branches.iter().any(|(_, b)| has_return(b))
                || otherwise.as_deref().is_some_and(has_return)
        }
        Stmt::ForRange { body, .. } | Stmt::While { body, .. } => has_return(body),
        Stmt::Try { body, handler, .. } => has_return(body) || has_return(handler),
        _ => false,
    })
}

/// The printer keeps leading comments only on these statements.
fn keeps_comments(s: &Stmt) -> bool {
    matches!(
        s,
        Stmt::Let { .. }
            | Stmt::Destructure { .. }
            | Stmt::Expr(..)
            | Stmt::Assign { .. }
            | Stmt::Delete(_)
            | Stmt::If { .. }
    )
}

/// CCXT's `};` → `}` cleanup also rewrites comment text ending in `};`.
fn ccxt_comment(text: &str) -> String {
    match text.strip_suffix("};") {
        Some(t) => format!("{t}}}"),
        None => text.to_string(),
    }
}

/// `(x as T)` and `x as T` read as `x`.
fn strip_wrappers(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(x) | Expr::Cast { expr: x, .. } => strip_wrappers(x),
        _ => e,
    }
}

/// `let x = a[k];` followed directly by in-place mutations of `x` writes `x` back to `a[k]`,
/// since `get_value` returns a copy. Returns the last mutation's index and the write-back.
fn index_write_back(stmts: &[Stmt], i: usize) -> Option<(usize, String)> {
    let Stmt::Let {
        name,
        init: Some(init),
        ..
    } = &stmts[i]
    else {
        return None;
    };
    let Expr::Index { object, index } = strip_wrappers(init) else {
        return None;
    };
    let (Expr::Ident(arr), Expr::Ident(key)) = (strip_wrappers(object), strip_wrappers(index))
    else {
        return None;
    };
    let local = Expr::Ident(name.clone());
    let mutates = |s: &Stmt| match s {
        Stmt::Assign {
            target: Expr::Index { object, .. },
            op: AssignOp::Set,
            value,
        } => matches!(&**object, Expr::Ident(n) if n == name) && !mentions(value, &local),
        Stmt::Expr(
            Expr::Builtin {
                builtin: Builtin::ArrayPush,
                args,
            },
            _,
        ) => matches!(args.first(), Some(Expr::Ident(n)) if n == name),
        _ => false,
    };
    let mut last = None;
    for (j, s) in stmts.iter().enumerate().skip(i + 1) {
        match s {
            // A trailing comment on the `let` line itself breaks CCXT's line pattern.
            Stmt::Comment(c) if c.trailing.is_some() && last.is_some() => continue,
            s if mutates(s) => last = Some(j),
            _ => break,
        }
    }
    let name = rt::ident(name);
    last.map(|j| {
        (
            j,
            format!(
                "crate::set_value(&mut {}, &{}, {name}.clone());",
                rt::ident(arr),
                rt::ident(key)
            ),
        )
    })
}

/// For each own async method, the own async methods its calls reach.
fn async_reach(class: &Class, asyncs: &HashSet<String>) -> HashMap<String, HashSet<String>> {
    let own: HashSet<String> = class
        .methods
        .iter()
        .map(|m| rt::snake(&m.name))
        .filter(|n| asyncs.contains(n))
        .collect();
    let mut graph: HashMap<String, HashSet<String>> = HashMap::new();
    for m in &class.methods {
        let name = rt::snake(&m.name);
        if !own.contains(&name) {
            continue;
        }
        let mut callees = HashSet::new();
        let mut body = m.body.clone();
        walk_exprs_mut(&mut body, &mut |e| {
            if let Expr::Call { callee, .. } = e
                && let Expr::ThisMember(c) = &**callee
            {
                let n = rt::method_snake(&c.name);
                if own.contains(&n) {
                    callees.insert(n);
                }
            }
        });
        graph.insert(name, callees);
    }
    let mut reach = HashMap::new();
    for start in &own {
        let mut seen = HashSet::new();
        let mut stack: Vec<String> = graph.get(start).into_iter().flatten().cloned().collect();
        while let Some(n) = stack.pop() {
            if seen.insert(n.clone()) {
                stack.extend(graph.get(&n).into_iter().flatten().cloned());
            }
        }
        reach.insert(start.clone(), seen);
    }
    reach
}
