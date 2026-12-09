//! Runtime/builtin mapping: TS builtins recognized by lowering, rendered per target.

pub mod csharp;
mod csharp_tables;
pub mod csharp_typed_tables;
pub mod go;
mod go_tables;
pub mod java;
mod java_tables;
pub mod php;
pub mod python;
pub mod rust;
mod rust_tables;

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
    /// `replaceAll`: printed like `replace` except in Java.
    ReplaceAll,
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

/// Methods of CCXT's WS objects (`Client`, `Future`, order books, caches), called on any value:
/// `client.resolve (x, hash)`, `orderbook.limit ()`.
pub fn is_ws_method(name: &str) -> bool {
    matches!(
        name,
        "resolve"
            | "reject"
            | "append"
            | "getLimit"
            | "limit"
            | "future"
            | "reusableFuture"
            | "reset"
            | "store"
            | "storeArray"
            | "send"
            | "onPong"
    )
}

/// Fields of CCXT's WS objects, read or written on any value: `client.subscriptions`.
pub fn is_ws_property(name: &str) -> bool {
    matches!(
        name,
        "subscriptions"
            | "futures"
            | "url"
            | "lastPong"
            | "cache"
            | "hashmap"
            | "rejections"
            | "keepAlive"
    )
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
        ("replaceAll", 2) => ReplaceAll,
        _ => return None,
    })
}

/// Imported hash functions CCXT passes by name (its common `sha256` -> `'sha256'` rules).
pub fn is_hash_algorithm(name: &str) -> bool {
    matches!(
        name,
        "sha1" | "sha256" | "sha384" | "sha512" | "md5" | "secp256k1" | "ed25519" | "keccak"
    )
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

/// Inherited methods CCXT's Python/PHP transpiler always snake_cases (`getCommonRegexes`).
pub const CCXT_RENAMED: &[&str] = &[
    "featuresGenerator",
    "featuresMapper",
    "exceptionMessage",
    "fetchOHLCVS",
    "fetchOHLCVWs",
    "parseOHLCVS",
    "buildOHLCVC",
    "intToBase16",
    "parseDate",
    "urlencodeBase64",
    "parseOrderStatusByType",
    "parseOrderStatus",
    "handleTriggerPrices",
    "customParseBidAsk",
    "customParseOrderBook",
    "createOrderRequest",
    "editOrderRequest",
    "cancelOrderRequest",
    "createAuthToken",
    "parsePositionRisk",
    "parseTimeInForce",
    "parseTradingFees",
    "describeData",
    "removeRepeatedElementsFromArray",
    "prioritizedNetworkAliases",
    "initThrottler",
    "randNumber",
];

/// Snake_case a method name; mirrors CCXT's `unCamelCase` (ast-transpiler `utils.ts`).
pub fn member_name(name: &str) -> String {
    if name == "fetchOHLCVWs" {
        return "fetch_ohlcv_ws".into();
    }
    if !name.bytes().any(|b| b.is_ascii_uppercase()) {
        return name.to_string();
    }
    let lower_digit = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit();
    let upper_digit = |c: u8| c.is_ascii_uppercase() || c.is_ascii_digit();
    // [a-z0-9][A-Z] -> x_Y
    let s = name.as_bytes();
    let mut a = Vec::with_capacity(s.len() + 4);
    let mut i = 0;
    while i < s.len() {
        if i + 1 < s.len() && lower_digit(s[i]) && s[i + 1].is_ascii_uppercase() {
            a.extend_from_slice(&[s[i], b'_', s[i + 1]]);
            i += 2;
        } else {
            a.push(s[i]);
            i += 1;
        }
    }
    // [A-Z0-9][A-Z0-9][a-z][^$] -> X_Yz.
    let mut b = Vec::with_capacity(a.len() + 4);
    let mut i = 0;
    while i < a.len() {
        if i + 3 < a.len()
            && upper_digit(a[i])
            && upper_digit(a[i + 1])
            && a[i + 2].is_ascii_lowercase()
            && a[i + 3] != b'$'
        {
            b.extend_from_slice(&[a[i], b'_', a[i + 1], a[i + 2], a[i + 3]]);
            i += 4;
        } else {
            b.push(a[i]);
            i += 1;
        }
    }
    // [a-z][0-9]$ -> x_0
    let n = b.len();
    if n >= 2 && b[n - 2].is_ascii_lowercase() && b[n - 1].is_ascii_digit() {
        b.insert(n - 1, b'_');
    }
    String::from_utf8(b)
        .expect("ascii edits keep utf-8")
        .to_ascii_lowercase()
}

/// CCXT error classes, in `ts/src/base/errors.ts` export order.
pub const ERRORS: &[&str] = &[
    "BaseError",
    "ExchangeError",
    "AuthenticationError",
    "PermissionDenied",
    "AccountNotEnabled",
    "AccountSuspended",
    "ArgumentsRequired",
    "BadRequest",
    "BadSymbol",
    "OperationRejected",
    "NoChange",
    "MarginModeAlreadySet",
    "MarketClosed",
    "ManualInteractionNeeded",
    "RestrictedLocation",
    "InsufficientFunds",
    "InvalidAddress",
    "AddressPending",
    "InvalidOrder",
    "OrderNotFound",
    "OrderNotCached",
    "OrderImmediatelyFillable",
    "OrderNotFillable",
    "DuplicateOrderId",
    "ContractUnavailable",
    "NotSupported",
    "InvalidProxySettings",
    "ExchangeClosedByUser",
    "OperationFailed",
    "NetworkError",
    "DDoSProtection",
    "RateLimitExceeded",
    "ExchangeNotAvailable",
    "OnMaintenance",
    "InvalidNonce",
    "ChecksumError",
    "RequestTimeout",
    "BadResponse",
    "NullResponse",
    "CancelPending",
    "UnsubscribeError",
];

// ---- CCXT text rewrites shared by its Python and PHP rule lists ----------------------

const CAST_KEYWORDS: &[&str] = &[
    "any", "number", "string", "boolean", "bigint", "unknown", "object", "never", "void", "symbol",
];

/// CCXT's cast stripper: `\sas T` -> ``, for `T` capitalized or a TS keyword type,
/// optionally `Dictionary<..>`-wrapped and `[]`-suffixed.
pub fn drop_casts(text: &str) -> String {
    let word = |s: &str| {
        s.bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count()
    };
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let ws = text[i..].starts_with([' ', '\t', '\n']);
        if ws && text[i + 1..].starts_with("as ") {
            let mut j = i + 4;
            if text[j..].starts_with("Dictionary<") {
                j += "Dictionary<".len();
            }
            let n = word(&text[j..]);
            let ty = &text[j..j + n];
            let ok =
                ty.starts_with(|c: char| c.is_ascii_uppercase()) || CAST_KEYWORDS.contains(&ty);
            if n > 0 && ok && !text[j + n..].starts_with('<') {
                j += n;
                if text[j..].starts_with("[]") {
                    j += 2;
                }
                if text[j..].starts_with('>') {
                    j += 1;
                }
                i = j;
                continue;
            }
        }
        let ch = text[i..].chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `let `/`const `/`var ` not inside a word -> ``.
pub fn keyword_decls(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let boundary = i == 0
            || !text[..i]
                .bytes()
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_');
        if boundary {
            let kw = ["let", "const", "var"].into_iter().find(|k| {
                text[i..].starts_with(k)
                    && text[i + k.len()..].starts_with(|c: char| c.is_whitespace())
            });
            if let Some(k) = kw {
                let ws = text[i + k.len()..].chars().next().expect("checked");
                i += k.len() + ws.len_utf8();
                continue;
            }
        }
        let ch = text[i..].chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `word in this` + a non-`.` char -> `render(word)` (CCXT's per-language `in this` rule).
pub fn in_this(text: &str, render: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(" in this") {
        let after = &rest[i + 8..];
        let start = rest[..i]
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .map_or(0, |p| p + 1);
        let next = after.strip_prefix(':').unwrap_or(after).chars().next();
        if start < i && next.is_some_and(|c| c != '.') {
            out.push_str(&rest[..start]);
            out.push_str(&render(&rest[start..i]));
        } else {
            out.push_str(&rest[..i + 8]);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// The value of a JS string literal given as raw source text, quotes included.
pub fn js_string_value(raw: &str) -> String {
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
    value
}

/// A numeric literal's text as TypeScript reports it (`node.text`): decimals and exponents
/// normalised JS-style, integers and prefixed literals as written.
pub fn js_number_text(raw: &str) -> String {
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

// Checker facts about the base Exchange's TypeScript (no strictNullChecks), shared by the
// targets that pick helpers by type (C#, Go). Tables are generated into `csharp_tables.rs`.

/// `this.<name>(..)` of the base Exchange returns a string (for `.length`).
pub fn string_method(name: &str) -> bool {
    csharp_tables::STRING_METHODS.contains(&name)
}

/// `this.<name>` of the base Exchange is a string property.
pub fn string_property(name: &str) -> bool {
    csharp_tables::STRING_PROPERTIES.contains(&name)
}

/// A TypeScript annotation the checker reads as `string` (no strictNullChecks in CCXT).
pub fn string_annotation(name: &str) -> bool {
    matches!(name, "string" | "Str" | "OrderSide" | "OrderType")
}
