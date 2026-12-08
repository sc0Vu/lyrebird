//! C# runtime mapping, as CCXT v4.5.78 generates `cs/ccxt/exchanges/<exchange>.cs`: the
//! ast-transpiler C# printer plus CCXT's typed-core and local-type tables.

use super::Builtin;
use super::csharp_tables as t;

/// TS identifiers the printer renames: C# keywords and CCXT's own clashes.
pub fn ident(name: &str) -> String {
    match name {
        "string" => "str".into(),
        "object" => "obj".into(),
        "params" => "parameters".into(),
        "base" => "bs".into(),
        "internal" => "intern".into(),
        "event" => "eventVar".into(),
        "fixed" => "fixedVar".into(),
        // Any other C# keyword stays the same name as a verbatim identifier.
        other if KEYWORDS.contains(&other) => format!("@{other}"),
        other => other.into(),
    }
}

/// C# reserved keywords a TypeScript identifier can spell.
const KEYWORDS: &[&str] = &[
    "abstract",
    "as",
    "bool",
    "byte",
    "char",
    "checked",
    "decimal",
    "delegate",
    "double",
    "explicit",
    "extern",
    "float",
    "goto",
    "implicit",
    "int",
    "interface",
    "is",
    "lock",
    "long",
    "namespace",
    "operator",
    "out",
    "override",
    "private",
    "protected",
    "public",
    "readonly",
    "ref",
    "sbyte",
    "sealed",
    "short",
    "sizeof",
    "stackalloc",
    "static",
    "struct",
    "uint",
    "ulong",
    "unchecked",
    "unsafe",
    "ushort",
    "using",
    "virtual",
    "volatile",
];

/// A builtin call with its printed arguments, receiver first.
pub fn builtin(b: &Builtin, args: &[String]) -> String {
    use Builtin::*;
    let a = |i: usize| args[i].as_str();
    match b {
        Length => format!("getArrayLength({})", a(0)),
        ArrayPush => format!("((IList<object>){}).Add({})", a(0), a(1)),
        Upper => format!("((string){}).ToUpper()", a(0)),
        Lower => format!("((string){}).ToLower()", a(0)),
        StartsWith => format!("((string){}).StartsWith(((string){}))", a(0), a(1)),
        EndsWith => format!("((string){}).EndsWith(((string){}))", a(0), a(1)),
        Trim => format!("((string){}).Trim()", a(0)),
        IndexOf => format!("getIndexOf({}, {})", a(0), a(1)),
        Slice if args.len() == 2 => format!("slice({}, {}, null)", a(0), a(1)),
        Slice => format!("slice({}, {}, {})", a(0), a(1), a(2)),
        Join => format!("String.Join({}, ((IList<object>){}).ToArray())", a(1), a(0)),
        Split => format!(
            "((string){}).Split(new [] {{((string){})}}, StringSplitOptions.None).ToList<object>()",
            a(0),
            a(1)
        ),
        Replace => format!(
            "((string){}).Replace((string){}, (string){})",
            a(0),
            a(1),
            a(2)
        ),
        ToString => format!("((object){}).ToString()", a(0)),
        Shift => format!("((IList<object>){}).First()", a(0)),
        ToFixed => format!("toFixed({}, {})", a(0), a(1)),
        PadStart => format!(
            "({} as String).PadLeft(Convert.ToInt32({}), Convert.ToChar({}))",
            a(0),
            a(1),
            a(2)
        ),
        PadEnd => format!(
            "({} as String).PadRight(Convert.ToInt32({}), Convert.ToChar({}))",
            a(0),
            a(1),
            a(2)
        ),
        MathFloor => format!("(Math.Floor(Double.Parse(({}).ToString())))", a(0)),
        MathCeil => format!("Math.Ceiling(Convert.ToDouble({}))", a(0)),
        MathRound => format!("Math.Round(Convert.ToDouble({}))", a(0)),
        MathAbs => format!("Math.Abs(Convert.ToDouble({}))", a(0)),
        MathPow => format!(
            "Math.Pow(Convert.ToDouble({}), Convert.ToDouble({}))",
            a(0),
            a(1)
        ),
        MathMin => format!("mathMin({}, {})", a(0), a(1)),
        MathMax => format!("mathMax({}, {})", a(0), a(1)),
        MathLog => format!("Math.Log({})", a(0)),
        ObjectKeys => format!(
            "new List<object>(((IDictionary<string,object>){}).Keys)",
            a(0)
        ),
        ObjectValues => format!(
            "new List<object>(((IDictionary<string,object>){}).Values)",
            a(0)
        ),
        JsonStringify => format!("json({})", a(0)),
        JsonParse => format!("parseJson({})", a(0)),
        IsArray => format!(
            "(({0} is IList<object>) || ({0}.GetType().IsGenericType && {0}.GetType().GetGenericTypeDefinition().IsAssignableFrom(typeof(List<>))))",
            a(0)
        ),
        IsInteger => format!(
            "(({0} is int) || ({0} is long) || ({0} is Int32) || ({0} is Int64))",
            a(0)
        ),
        ParseFloat => format!("parseFloat({})", a(0)),
        ParseInt => format!("parseInt({})", a(0)),
        PromiseAll => format!("promiseAll({})", a(0)),
        Precise(m) => format!("Precise.{m}({})", args.join(", ")),
    }
}

/// `typeof x === 'name'` -> C# type test.
pub fn type_is(operand: &str, name: &str, negated: bool) -> Option<String> {
    let test = match name {
        "string" => format!("({operand} is string)"),
        "number" => format!(
            "({operand} is Int64 || {operand} is int || {operand} is float || {operand} is double)"
        ),
        "boolean" => format!("({operand} is bool)"),
        "object" => format!("({operand} is IDictionary<string, object>)"),
        "function" => format!("({operand} is Delegate)"),
        _ => return None,
    };
    Some(if negated { format!("!{test}") } else { test })
}

/// The printer's own local types: the C# type a builtin call already produces.
pub fn builtin_type(b: &Builtin) -> Option<&'static str> {
    use Builtin::*;
    Some(match b {
        Length | IndexOf => "int",
        Upper | Lower | ToString | Trim | Join | Replace | JsonStringify => "string",
        Split | ObjectKeys | ObjectValues => "List<object>",
        StartsWith | EndsWith | IsArray | IsInteger => "bool",
        MathFloor | MathCeil | MathRound => "double",
        _ => return None,
    })
}

/// The printer's `this.<name>(..)` table (base helpers with a concrete C# signature).
pub fn printer_this_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "extend" | "deepExtend" | "indexBy" | "groupBy" => "Dictionary<string, object>",
        "milliseconds" | "seconds" | "microseconds" => "Int64",
        "uuid" | "hmac" | "capitalize" | "ymdhms" | "yyyymmdd" | "json" => "string",
        "inArray" | "valueIsDefined" => "bool",
        _ => return None,
    })
}

/// CCXT's local-type table for `this.<name>(..)`.
pub fn local_this_type(name: &str) -> Option<&'static str> {
    lookup(t::LOCAL_THIS_RETURN_TYPES, name)
}

/// CCXT's local-type table for `Precise.<name>(..)`.
pub fn local_precise_type(name: &str) -> Option<&'static str> {
    let key = format!("Precise.{name}");
    lookup(t::LOCAL_STATIC_RETURN_TYPES, &key)
}

/// `let x: <alias> = undefined` -> nullable C# type.
pub fn annotation_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "Str" | "string" => "string?",
        "Int" => "Int64?",
        "Num" | "number" => "double?",
        "Bool" | "boolean" => "bool?",
        "Dict" => "Dictionary<string, object>",
        "List" => "List<object>",
        _ => return None,
    })
}

fn lookup(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

const OHLCV_DICT: &str = "Dictionary<string, Dictionary<string, List<OHLCV>>>";

/// The typed return of a core method on `venues` (the class, then its parents), or None.
pub fn typed_core(name: &str, venues: &[&str]) -> Option<&'static str> {
    for v in venues {
        if let Some((_, _, ty)) = t::VENUE_TYPED_CORES
            .iter()
            .find(|(venue, m, _)| venue == v && *m == name)
        {
            return Some(ty);
        }
    }
    if let Some((_, ty, _)) = t::SNAPSHOT_CORES.iter().find(|(m, _, _)| *m == name) {
        return Some(ty);
    }
    lookup(t::TYPED_CORES, name)
}

/// `List<Order>` -> `List<ccxt.Order>`.
pub fn qualify(ty: &str) -> String {
    if ty.starts_with("ccxt.")
        || matches!(
            ty,
            "Int64"
                | "string"
                | "List<string>"
                | "Dictionary<string, object>"
                | "List<Dictionary<string, object>>"
        )
    {
        return ty.to_string();
    }
    if ty == OHLCV_DICT {
        return "Dictionary<string, Dictionary<string, List<ccxt.OHLCV>>>".into();
    }
    match ty.strip_prefix("List<").and_then(|r| r.strip_suffix('>')) {
        Some(inner) => format!("List<ccxt.{inner}>"),
        None => format!("ccxt.{ty}"),
    }
}

fn suffix(ty: &str) -> String {
    match ty.strip_prefix("List<").and_then(|r| r.strip_suffix('>')) {
        Some(inner) => format!("{inner}List"),
        None => ty.to_string(),
    }
}

/// The `To*` helper that materialises a typed core's return.
pub fn to_helper(name: &str, ty: &str) -> String {
    if let Some((_, _, helper)) = t::SNAPSHOT_CORES.iter().find(|(m, _, _)| *m == name) {
        return helper.to_string();
    }
    let base = "ccxt.BaseExchange.";
    match ty {
        "Dictionary<string, object>" => format!("{base}ToDict"),
        "List<Dictionary<string, object>>" => format!("{base}ToDictList"),
        OHLCV_DICT => format!("{base}ToOHLCVDict"),
        "Int64" => format!("{base}ToInt64Value"),
        "string" => format!("{base}ToStringValue"),
        "List<string>" => format!("{base}ToStringList"),
        _ => format!("{base}To{}", suffix(ty)),
    }
}

/// The reverse `From*` helper, or None when the family is not invertible.
pub fn from_helper(ty: &str) -> Option<String> {
    let base = "ccxt.BaseExchange.";
    Some(match ty {
        "Dictionary<string, object>" => format!("{base}FromDict"),
        "List<Dictionary<string, object>>" => format!("{base}FromDictList"),
        OHLCV_DICT => format!("{base}FromOHLCVDict"),
        "Int64" => format!("{base}FromInt64"),
        "string" => format!("{base}FromStringValue"),
        "List<string>" => format!("{base}FromStringList"),
        _ => {
            let family = ty
                .strip_prefix("List<")
                .and_then(|r| r.strip_suffix('>'))
                .unwrap_or(ty);
            if !t::REVERSIBLE_FAMILIES.contains(&family) {
                return None;
            }
            format!("{base}From{}", suffix(ty))
        }
    })
}

/// The narrowed C# type of argument `pos` of core method `name`.
pub fn core_arg(name: &str, pos: usize) -> Option<&'static str> {
    if let Some((_, _, ty)) = t::CORE_NUMERIC_ARGS
        .iter()
        .find(|(m, p, _)| *m == name && *p == pos)
    {
        return Some(ty);
    }
    t::CORE_STRING_ARGS
        .iter()
        .any(|(m, p)| *m == name && *p == pos)
        .then_some("string")
}

/// `createOrder` -> `CreateOrder`.
pub fn pascal(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A JS string literal's raw source (quotes included) as a C# string literal.
pub fn string_literal(raw: &str) -> String {
    let inner = &raw[1..raw.len() - 1];
    let mut value = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            value.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => value.push('\n'),
            Some('t') => value.push('\t'),
            Some('r') => value.push('\r'),
            Some('b') => value.push('\u{8}'),
            Some('f') => value.push('\u{c}'),
            Some('v') => value.push('\u{b}'),
            Some('0') => value.push('\0'),
            Some('x') => {
                let hex: String = chars.by_ref().take(2).collect();
                value.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                value.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some('\n') => {}
            Some(other) => value.push(other),
            None => {}
        }
    }
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            '\0' => out.push_str("\\0"),
            '\u{b}' => out.push_str("\\v"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A numeric literal as TypeScript's scanner normalises it (`60000.0` -> `60000`): the JS
/// `Number#toString` of a decimal literal; hex, octal and binary literals stay as written.
pub fn number(raw: &str) -> String {
    let clean: String = raw.chars().filter(|c| *c != '_').collect();
    if clean.len() > 1
        && clean.starts_with('0')
        && clean[1..2].chars().any(|c| "xXoObB".contains(c))
    {
        return raw.to_string();
    }
    if !clean.contains(['.', 'e', 'E']) {
        return raw.to_string();
    }
    let Ok(v) = clean.parse::<f64>() else {
        return raw.to_string();
    };
    js_number(v)
}

fn js_number(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    // Shortest round-trip digits and decimal exponent, as `d.ddde<exp>`.
    let sci = format!("{v:e}");
    let (mantissa, exp) = sci.split_once('e').expect("scientific");
    let exp: i32 = exp.parse().expect("exponent");
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let k = digits.len() as i32;
    let n = exp + 1;
    if k <= n && n <= 21 {
        return format!("{digits}{}", "0".repeat((n - k) as usize));
    }
    if 0 < n && n <= 21 {
        return format!("{}.{}", &digits[..n as usize], &digits[n as usize..]);
    }
    if -6 < n && n <= 0 {
        return format!("0.{}{digits}", "0".repeat((-n) as usize));
    }
    let sign = if n - 1 < 0 { '-' } else { '+' };
    let e = (n - 1).abs();
    if k == 1 {
        format!("{digits}e{sign}{e}")
    } else {
        format!("{}.{}e{sign}{e}", &digits[..1], &digits[1..])
    }
}

/// `this.<name>(..)` of the base Exchange returns a string (for `.length`).
pub fn string_method(name: &str) -> bool {
    t::STRING_METHODS.contains(&name)
}

/// `this.<name>` of the base Exchange is a string property.
pub fn string_property(name: &str) -> bool {
    t::STRING_PROPERTIES.contains(&name)
}

/// A TypeScript annotation the checker reads as `string` (no strictNullChecks in CCXT).
pub fn string_annotation(name: &str) -> bool {
    matches!(name, "string" | "Str" | "OrderSide" | "OrderType")
}
