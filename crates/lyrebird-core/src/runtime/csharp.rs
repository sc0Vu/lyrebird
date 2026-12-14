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
        Replace | ReplaceAll => format!(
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
        Upper | Lower | ToString | Trim | Join | Replace | ReplaceAll | JsonStringify => "string",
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

/// Is `name` one of the venues' own typed cores?
pub fn venue_typed_core(name: &str, venues: &[&str]) -> bool {
    t::VENUE_TYPED_CORES
        .iter()
        .any(|(venue, m, _)| *m == name && venues.contains(venue))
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

/// Typed cores whose return master builds as `new ccxt.<Record>(..)` rather than through
/// the `To*` helper (its native-struct tables, read off its output).
pub const NEW_RECORDS: &[&str] = &[
    "ADL",
    "Account",
    "Conversion",
    "CrossBorrowRate",
    "CrossBorrowRates",
    "Currencies",
    "DepositAddress",
    "DepositAddresses",
    "DepositWithdrawFee",
    "DepositWithdrawFees",
    "FundingRate",
    "FundingRates",
    "Greeks",
    "IsolatedBorrowRate",
    "IsolatedBorrowRates",
    "LastPrices",
    "LedgerEntry",
    "Leverage",
    "LeverageTiers",
    "Leverages",
    "MarginMode",
    "MarginModes",
    "MarginModification",
    "MarketInterface",
    "OpenInterest",
    "OpenInterests",
    "Option",
    "OptionChain",
    "OrderBook",
    "OrderBooks",
    "Position",
    "PositionModeInfo",
    "Status",
    "Trade",
    "TradingFeeInterface",
    "TradingFees",
    "TransferEntry",
];

/// Own methods annotated with a TS tuple that master returns as a C# value tuple.
pub const OWN_VALUE_TUPLES: &[&str] = &[
    "getBybitType",
    "getMarginMode",
    "handleMarginModeAndParams",
    "handleProductTypeAndParams",
    "handleUTAAndParams",
    // gate's request builders.
    "multiOrderSpotPrepareRequest",
    "prepareOrdersByStatusRequest",
    "prepareRequest",
    "spotOrderPrepareRequest",
];

/// A value-tuple slot's C# type from its TS element type.
pub fn value_tuple_slot(ts: &str) -> Option<&'static str> {
    Some(match ts {
        "string" | "Str" => "string?",
        "Dict" => "IDictionary<string, object>",
        "boolean" | "Bool" => "bool?",
        _ => return None,
    })
}

/// Exchanges whose `sign` master prints with a `Dictionary` params and no defaults on
/// `api` / `method` (its `H145C04_DICT_SIGN_FILES`).
pub const DICT_SIGN_VENUES: &[&str] = &[
    "bigone",
    "bit2me",
    "bitfinex",
    "bitrue",
    "bitso",
    "bitstamp",
    "bitteam",
    "bittrade",
    "bitvavo",
    "blockchaincom",
    "btse",
    "bullish",
    "cex",
    "coinbaseexchange",
    "coinone",
    "cryptocom",
    "cryptomus",
    "delta",
    "dydx",
    "extended",
    "foxbit",
    "gemini",
    "grvt",
    "hibachi",
    "hitbtc",
    "hollaex",
    "krakenfutures",
    "latoken",
    "lbank",
    "mercado",
    "mudrex",
    "nado",
    "ndax",
    "onetrading",
    "p2b",
    "pacifica",
    "phemex",
    "polymarket",
    "revolutx",
    "weex",
    "whitebit",
    "zebpay",
];

/// The base's dictionary-typed fields: master reads a literal key off them natively.
pub const DICT_FIELDS: &[&str] = &[
    "currencies_by_id",
    "fees",
    "headers",
    "markets",
    "markets_by_id",
    "options",
    "urls",
    "urlsApi",
    "userAgents",
];

/// Records whose accumulator lists master types `List<ccxt.X>` (read off its output).
pub const RECORD_LISTS: &[&str] = &[
    "Account",
    "ADL",
    "DepositAddress",
    "FundingHistory",
    "FundingRateHistory",
    "LeverageTier",
    "Liquidation",
    "OpenInterest",
    "TransferEntry",
];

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
/// The typed base signature an override of `name` with `arity` parameters copies.
pub fn base_signature(
    name: &str,
    arity: usize,
) -> Option<&'static super::csharp_typed_tables::BaseSig> {
    super::csharp_typed_tables::BASE_SIGNATURES
        .iter()
        .find(|s| s.0.eq_ignore_ascii_case(name) && s.3.len() == arity)
}

/// A typed C# parameter type for a TS annotation, as CCXT master prints most of them.
pub fn typed_param(ty: &crate::ir::Type, has_default: bool) -> Option<String> {
    use crate::ir::Type;
    Some(match ty {
        Type::Name(n) => match (n.as_str(), has_default) {
            ("Str" | "OrderSide" | "OrderType", _) => "string?",
            ("string", _) => "string",
            ("Int", _) => "Int64?",
            ("int", _) => "Int64",
            ("Num", _) => "double?",
            ("number", _) => "double",
            ("boolean" | "Bool", true) => "bool?",
            ("boolean", false) => "bool",
            ("Bool", false) => "bool?",
            ("Dict" | "Market" | "Currency", true) => "IDictionary<string, object>?",
            ("Dict" | "Market" | "Currency" | "NullableDict" | "MarketInterface", _) => {
                "IDictionary<string, object>"
            }
            ("Strings", true) => "IList<object>?",
            ("Strings" | "List", _) => "IList<object>",
            ("any" | "object", _) => "object",
            _ => return None,
        }
        .into(),
        Type::Array(_) => "IList<object>".into(),
        _ => return None,
    })
}

/// A typed C# return type for a TS annotation (`Promise<T>` -> `Task<T>`).
pub fn typed_return(ty: &crate::ir::Type) -> Option<String> {
    use crate::ir::Type;
    let structure = |n: &str| -> Option<&'static str> {
        Some(match n {
            "Order" => "ccxt.Order",
            "Trade" => "ccxt.Trade",
            "Ticker" => "ccxt.Ticker",
            "Transaction" => "ccxt.Transaction",
            "TransferEntry" => "ccxt.TransferEntry",
            "Position" => "ccxt.Position",
            "Account" => "ccxt.Account",
            "FundingHistory" => "ccxt.FundingHistory",
            "Market" => "ccxt.MarketInterface",
            _ => return None,
        })
    };
    Some(match ty {
        Type::Name(n) => match n.as_str() {
            "Str" | "string" => "string?".into(),
            "boolean" => "bool".into(),
            "Bool" => "bool?".into(),
            "Int" | "int" => "Int64?".into(),
            "Num" => "double?".into(),
            "any" => "object".into(),
            "List" => "List<Dictionary<string, object>>".into(),
            "Dict"
            | "Balances"
            | "TradingFeeInterface"
            | "MarginLoan"
            | "Leverage"
            | "FeeString"
            | "TradingFees"
            | "MarginModification" => "Dictionary<string, object>".into(),
            n => structure(n)?.into(),
        },
        Type::Array(inner) => match &**inner {
            Type::Name(n) if n == "Dict" => "List<Dictionary<string, object>>".into(),
            Type::Name(n) if n == "string" => "List<string>".into(),
            Type::Name(n) => format!("List<{}>", structure(n)?),
            _ => return None,
        },
        Type::Tuple(_) => "List<object>".into(),
        Type::Generic(g, args) if g == "Promise" && args.len() == 1 => {
            let inner = match &args[0] {
                Type::Name(n) if n == "List" => "List<object>".into(),
                Type::Name(n) if n == "string" || n == "Str" => "string?".into(),
                Type::Name(n) if n == "boolean" => "bool".into(),
                Type::Name(n) if n == "MarginModification" => "Dictionary<string, object>".into(),
                other => typed_return(other)?,
            };
            format!("Task<{inner}>")
        }
        _ => return None,
    })
}

/// The slot types of base method `name`'s C# value-tuple return, when every overload agrees.
pub fn base_tuple(name: &str) -> Option<Vec<&'static str>> {
    let mut found: Option<&'static str> = None;
    for s in super::csharp_typed_tables::BASE_SIGNATURES {
        if s.0 != name {
            continue;
        }
        if found.is_some_and(|f| f != s.2) {
            return None;
        }
        found = Some(s.2);
    }
    let inner = found?.strip_prefix('(')?.strip_suffix(')')?;
    // Slots are simple types here: no nested generics with commas besides `IDictionary<string, object>`.
    let mut slots = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (i, c) in inner.char_indices() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            ',' if depth == 0 => {
                slots.push(inner[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    slots.push(inner[start..].trim());
    Some(slots)
}

/// The C# return type of base method `name` (awaited for an async one), when known.
pub fn base_return(name: &str) -> Option<&'static str> {
    super::csharp_typed_tables::BASE_RETURNS
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// Master's typed-core return type of `name` (`TYPED_CORES`, then this exchange's venue row).
pub fn typed_core_master(exchange: &str, name: &str) -> Option<&'static str> {
    use super::csharp_typed_tables::{TYPED_CORES, VENUE_TYPED_CORES};
    VENUE_TYPED_CORES
        .iter()
        .find(|(v, m, _)| *v == exchange && *m == name)
        .map(|(_, _, t)| *t)
        .or_else(|| {
            TYPED_CORES
                .iter()
                .find(|(m, _)| *m == name)
                .map(|(_, t)| *t)
        })
}

pub fn pascal(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A JS string literal's raw source (quotes included) as a C# string literal.
pub fn string_literal(raw: &str) -> String {
    let value = super::js_string_value(raw);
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
    super::js_number_text(raw)
}

pub use super::{string_annotation, string_method, string_property};

/// Hand-written base fields declared as C# reference types (master's
/// `CSHARP_REFERENCE_FIELDS_NATIVE`): `this.<field> == null` prints natively.
pub const REFERENCE_FIELDS: &[&str] = &[
    "id",
    "hostname",
    "apiKey",
    "secret",
    "password",
    "uid",
    "accountId",
    "login",
    "privateKey",
    "walletAddress",
    "twofa",
    "proxy",
    "proxyUrl",
    "proxy_url",
    "proxyUrlCallback",
    "proxy_url_callback",
    "last_http_response",
    "markets",
    "markets_by_id",
    "features",
    "tickers",
    "bidsasks",
    "ohlcvs",
    "trades",
    "orders",
    "myTrades",
    "positions",
    "liquidations",
    "balance",
    "accounts",
    "currencies",
    "currencies_by_id",
    "outcomes",
    "outcomes_by_id",
    "events",
    "events_by_slug",
    "clients",
    "ids",
    "tokenBucket",
];

/// Typed: base helper `name` returning `List<object>`: its TS tuple element types.
pub fn base_list_tuple(name: &str) -> Option<&'static [&'static str]> {
    if base_return(name) != Some("List<object>") {
        return None;
    }
    super::csharp_typed_tables::BASE_TS_TUPLES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, t)| *t)
}

/// A slot of a typed `IList<object>` holder: (declared C# type, cast), from its TS element type
/// and position. `None` declares `var` and reads the slot uncast.
pub fn list_slot(ts: &str, i: usize) -> Option<(&'static str, &'static str)> {
    Some(match (ts, i) {
        ("string" | "Str" | "SubType", _) => ("string?", "(string)"),
        ("Dict", 0) => ("Dictionary<string, object>", "(Dictionary<string, object>)"),
        ("Dict", _) => (
            "IDictionary<string, object>",
            "(IDictionary<string, object>)",
        ),
        ("boolean", _) => ("bool", "(bool)"),
        ("Bool", _) => ("bool?", "(bool?)"),
        ("Int", _) => ("Int64?", "(Int64?)"),
        // A helper's trailing `object` slot is the params dictionary.
        ("object", i) if i > 0 => (
            "IDictionary<string, object>",
            "(IDictionary<string, object>)",
        ),
        _ => return None,
    })
}

/// Typed: a null-declared local's C# type from its annotation (master's
/// `CSHARP_LOCAL_ANNOTATION_TYPES`).
pub fn typed_annotation_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "NullableDict" => "Dictionary<string, object>",
        "NullableList" | "Strings" => "List<object>",
        "MarketType" | "SubType" | "OrderSide" | "OrderType" => "string?",
        "Market" | "Currency" => "IDictionary<string, object>",
        n => return annotation_type(n),
    })
}

/// Typed: the `ccxt.BaseExchange.Struct*` converter of a record field (`Order`, `Ticker`,
/// `OrderBook`), by its C# field type.
pub fn struct_field_kind(field: &str) -> Option<&'static str> {
    Some(match field {
        "id" | "clientOrderId" | "datetime" | "symbol" | "type" | "timeInForce" | "side"
        | "status" => "String",
        "timestamp" | "lastTradeTimestamp" | "lastUpdateTimestamp" | "nonce" => "Int64",
        "price" | "cost" | "average" | "amount" | "filled" | "remaining" | "triggerPrice"
        | "stopPrice" | "stopLossPrice" | "takeProfitPrice" | "bid" | "ask" | "last" | "high"
        | "low" | "open" | "close" | "bidVolume" | "askVolume" | "vwap" | "previousClose"
        | "change" | "percentage" | "baseVolume" | "quoteVolume" => "Double",
        _ => return None,
    })
}
