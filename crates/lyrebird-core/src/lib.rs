//! Lyrebird engine: restricted TypeScript in, target source out. Pure: no I/O.

mod diagnostics;
mod emit;
mod ir;
mod parse;
mod runtime;

pub use diagnostics::{Diagnostic, Diagnostics, Severity, Span};

/// A target language.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Target {
    Python,
    Php,
    CSharp,
    Go,
    Java,
    Rust,
}

impl Target {
    pub const ALL: &'static [Target] = &[
        Target::Python,
        Target::Php,
        Target::CSharp,
        Target::Go,
        Target::Java,
        Target::Rust,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Target::Python => "python",
            Target::Php => "php",
            Target::CSharp => "csharp",
            Target::Go => "go",
            Target::Java => "java",
            Target::Rust => "rust",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Target::Python => "py",
            Target::Php => "php",
            Target::CSharp => "cs",
            Target::Go => "go",
            Target::Java => "java",
            Target::Rust => "rs",
        }
    }

    pub fn from_name(name: &str) -> Option<Target> {
        Target::ALL.iter().copied().find(|t| t.name() == name)
    }
}

/// Transpiled source for one target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Output {
    pub target: Target,
    pub code: String,
}

/// Context beyond the source file itself.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Method names of the base class (e.g. CCXT's `Exchange`); see [`base_methods`].
    pub base_methods: Vec<String>,
    /// Base-class method parameters (does each have a default?); see [`base_params`].
    pub base_params: Vec<(String, Vec<bool>)>,
    /// Emit a CCXT exchange module: generated header, imports and `ImplicitAPI` mixin.
    pub ccxt: bool,
    /// Typed output where a target has it (C#: CCXT master's typed signatures); untyped otherwise.
    pub typed: bool,
    /// TS sources of the parent classes, nearest first (Rust: inherited arities and async).
    pub parents: Vec<String>,
    /// A CCXT WS (`pro/`) exchange, even if its imports do not show it (`myokx`).
    pub ws: bool,
    /// Implicit API methods and their `Promise<T>` result `T` (see [`api_returns`]).
    pub api_returns: Vec<(String, String)>,
}

/// Collect function-valued member names from a base-class source file.
pub fn base_methods(source: &str) -> Result<Vec<String>, Diagnostics> {
    parse::base_methods(source)
}

/// Collect each base-class method's parameters (whether each has a default).
pub fn base_params(source: &str) -> Result<Vec<(String, Vec<bool>)>, Diagnostics> {
    parse::base_params(source)
}

/// Implicit API methods of a CCXT `abstract/<exchange>.ts` and their `Promise<T>` result `T`.
pub fn api_returns(source: &str) -> Result<Vec<(String, String)>, Diagnostics> {
    parse::api_returns(source)
}

/// The class `source` extends and the module path it is imported from, if any.
pub fn parent_import(source: &str) -> Option<(String, Option<String>)> {
    parse::parent_import(source)
}

/// The class `source` extends, if any (`class X extends Y` gives `Y`).
pub fn parent_class(source: &str) -> Option<String> {
    let module = parse::parse(source).ok()?;
    module.classes.first()?.extends.clone()
}

/// Transpile `source` to one target.
pub fn transpile(source: &str, target: Target) -> Result<Output, Diagnostics> {
    transpile_with(source, &[target], &Options::default()).map(|mut v| v.remove(0))
}

/// Parse and lower once, then emit every requested target.
pub fn transpile_many(source: &str, targets: &[Target]) -> Result<Vec<Output>, Diagnostics> {
    transpile_with(source, targets, &Options::default())
}

/// [`transpile_many`] with explicit [`Options`].
pub fn transpile_with(
    source: &str,
    targets: &[Target],
    options: &Options,
) -> Result<Vec<Output>, Diagnostics> {
    let mut module = parse::parse(source)?;
    module.ws |= options.ws;
    let parents: Vec<ir::Module> = options
        .parents
        .iter()
        .filter_map(|p| parse::parse(p).ok())
        .collect();
    ir::passes::resolve_methods(&mut module, options, &parents);
    let mut uncast = None;
    let mut implicit = None;
    let mut diags = Diagnostics::default();
    let mut outputs = Vec::with_capacity(targets.len());
    for &target in targets {
        let found = ir::passes::check(&module, target, source);
        if !found.is_empty() {
            diags.extend(found);
            continue;
        }
        let code = match target {
            Target::CSharp | Target::Go | Target::Java => {
                let typed = implicit.get_or_insert_with(|| {
                    let mut m = module.clone();
                    ir::passes::implicit_async(&mut m);
                    m
                });
                match target {
                    Target::CSharp => emit::csharp::emit(typed, options, &parents),
                    Target::Go => emit::go::emit(typed, options),
                    _ => emit::java::emit(typed, options),
                }
            }
            Target::Rust => emit::rust::emit(&module, options, &parents),
            Target::Python | Target::Php => {
                let erased = uncast.get_or_insert_with(|| {
                    let mut m = module.clone();
                    ir::passes::dynamic(&mut m, options);
                    m
                });
                match target {
                    Target::Python => emit::python::emit(erased, options),
                    _ => emit::php::emit(erased, options),
                }
            }
        };
        outputs.push(Output { target, code });
    }
    if diags.is_empty() {
        Ok(outputs)
    } else {
        Err(diags)
    }
}

/// Parse and validate against the subset without emitting.
pub fn check(source: &str) -> Result<(), Diagnostics> {
    parse::parse(source).map(|_| ())
}
