//! Runtime/builtin mapping: TS builtins recognized by lowering, rendered per target.

pub mod python;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Builtin {
    // Value properties and methods; receiver first.
    Length,
    ArrayPush,
    Upper,
    Lower,
    StartsWith,
    EndsWith,
    Trim,
    IndexOf,
    Slice,
    Join,
    Split,
    Replace,
    ToString,
    Shift,
    ToFixed,
    PadStart,
    PadEnd,
    // Static namespaces and globals.
    MathFloor,
    MathCeil,
    MathRound,
    MathAbs,
    MathPow,
    MathMin,
    MathMax,
    MathLog,
    ObjectKeys,
    ObjectValues,
    JsonStringify,
    JsonParse,
    IsArray,
    IsInteger,
    ParseFloat,
    ParseInt,
    PromiseAll,
    /// `Precise.<method>(..)`: CCXT's string-math helper class.
    Precise(String),
}

/// Builtin for a non-call property access `x.<name>`.
pub fn property(name: &str) -> Option<Builtin> {
    match name {
        "length" => Some(Builtin::Length),
        _ => None,
    }
}

/// Builtin for a method call `x.<name>(..)` with `argc` arguments.
pub fn method(name: &str, argc: usize) -> Option<Builtin> {
    use Builtin::*;
    Some(match (name, argc) {
        ("push", 1) => ArrayPush,
        ("toUpperCase", 0) => Upper,
        ("toLowerCase", 0) => Lower,
        ("startsWith", 1) => StartsWith,
        ("endsWith", 1) => EndsWith,
        ("trim", 0) => Trim,
        ("indexOf", 1) => IndexOf,
        ("slice", 1 | 2) => Slice,
        ("join", 1) => Join,
        ("split", 1) => Split,
        ("replace", 2) => Replace,
        ("toString", 0) => ToString,
        ("shift", 0) => Shift,
        ("toFixed", 1) => ToFixed,
        ("padStart", 2) => PadStart,
        ("padEnd", 2) => PadEnd,
        ("replaceAll", 2) => Replace,
        _ => return None,
    })
}

/// Imported crypto helpers that CCXT calls as exchange methods.
pub fn is_base_function(name: &str) -> bool {
    matches!(name, "rsa" | "ecdsa" | "eddsa" | "jwt" | "totp" | "inflate")
}

/// Namespaces whose static calls are builtins.
pub fn is_static_namespace(name: &str) -> bool {
    matches!(
        name,
        "Math" | "Object" | "JSON" | "Array" | "Number" | "Promise" | "Precise"
    )
}

pub fn static_call(namespace: &str, name: &str, argc: usize) -> Option<Builtin> {
    use Builtin::*;
    Some(match (namespace, name, argc) {
        ("Math", "floor", 1) => MathFloor,
        ("Math", "ceil", 1) => MathCeil,
        ("Math", "round", 1) => MathRound,
        ("Math", "abs", 1) => MathAbs,
        ("Math", "pow", 2) => MathPow,
        ("Math", "min", 2) => MathMin,
        ("Math", "max", 2) => MathMax,
        ("Math", "log", 1) => MathLog,
        ("Object", "keys", 1) => ObjectKeys,
        ("Object", "values", 1) => ObjectValues,
        ("JSON", "stringify", 1) => JsonStringify,
        ("JSON", "parse", 1) => JsonParse,
        ("Array", "isArray", 1) => IsArray,
        ("Number", "isInteger", 1) => IsInteger,
        ("Promise", "all", 1) => PromiseAll,
        ("Precise", m, _) => Precise(m.to_string()),
        _ => return None,
    })
}

pub fn global_call(name: &str, argc: usize) -> Option<Builtin> {
    match (name, argc) {
        ("parseFloat", 1) => Some(Builtin::ParseFloat),
        ("parseInt", 1) => Some(Builtin::ParseInt),
        _ => None,
    }
}
