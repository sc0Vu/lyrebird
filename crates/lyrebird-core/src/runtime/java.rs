//! Java mapping, as CCXT v4.5.78 generates `java/.../exchanges/<Exchange>Core.java`: the
//! ast-transpiler Java printer plus CCXT's `build/javaTranspiler.ts`.

use super::Builtin;

/// TS identifiers the printer renames (`ReservedKeywordsReplacements`).
pub fn ident(name: &str) -> String {
    match name {
        "string" => "str",
        "object" => "obj",
        "params" => "parameters",
        "internal" => "intern",
        "event" => "eventVar",
        "fixed" => "fixedVar",
        "final" => "finalVar",
        "native" => "nativeVar",
        other => other,
    }
    .into()
}

/// The first letter upper-cased.
pub fn capitalize(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A JS string literal (raw, quotes included) as a Java string literal.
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
            // Java's octal escape.
            '\0' => out.push_str("\\0"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A numeric literal: TypeScript's text, with `L` on integers past Java's `int`.
pub fn number(raw: &str) -> String {
    let text = super::js_number_text(raw);
    let big = text.bytes().all(|c| c.is_ascii_digit())
        && text.parse::<f64>().is_ok_and(|v| v > 2147483647.0);
    if big { format!("{text}L") } else { text }
}

/// `Double.parseDouble(Helpers.toString(x))`: the printer's numeric coercion.
fn dbl(x: &str) -> String {
    format!("Double.parseDouble(Helpers.toString({x}))")
}

/// A builtin call with its printed arguments, receiver first.
pub fn builtin(b: &Builtin, args: &[String]) -> String {
    use Builtin::*;
    let a = |i: usize| args[i].as_str();
    match b {
        Length => format!("Helpers.getArrayLength({})", a(0)),
        ArrayPush => format!("((java.util.List<Object>){}).add({})", a(0), a(1)),
        Upper => format!("((String){}).toUpperCase()", a(0)),
        Lower => format!("((String){}).toLowerCase()", a(0)),
        StartsWith => format!("((String){}).startsWith(((String){}))", a(0), a(1)),
        EndsWith => format!("((String){}).endsWith(((String){}))", a(0), a(1)),
        Trim => format!("((String){}).trim()", a(0)),
        IndexOf => format!("Helpers.getIndexOf({}, {})", a(0), a(1)),
        Slice => format!(
            "Helpers.slice({}, {}, {})",
            a(0),
            a(1),
            args.get(2).map_or("null", String::as_str)
        ),
        Join => format!(
            "String.join((String){}, (java.util.List<String>){})",
            a(1),
            a(0)
        ),
        Split => format!("Helpers.split({}, {})", a(0), a(1)),
        Replace => format!(
            "Helpers.replace((String){}, (String){}, (String){})",
            a(0),
            a(1),
            a(2)
        ),
        ReplaceAll => format!(
            "Helpers.replaceAll((String){}, (String){}, (String){})",
            a(0),
            a(1),
            a(2)
        ),
        ToString => format!("String.valueOf({})", a(0)),
        Shift => format!("((java.util.List<Object>){}).get(0)", a(0)),
        ToFixed => format!("toFixed({}, {})", a(0), a(1)),
        PadStart => format!(
            "Helpers.padStart((String){}, ((Number){}).intValue(), ((String){}).charAt(0))",
            a(0),
            a(1),
            a(2)
        ),
        PadEnd => format!(
            "Helpers.padEnd((String){}, ((Number){}).intValue(), ((String){}).charAt(0))",
            a(0),
            a(1),
            a(2)
        ),
        MathFloor => format!("(Math.floor({}))", dbl(a(0))),
        MathCeil => format!("Math.ceil({})", dbl(a(0))),
        MathRound => format!("Math.round({})", dbl(a(0))),
        MathAbs => format!("Helpers.mathAbs({})", dbl(a(0))),
        MathPow => format!("Helpers.mathPow({}, {})", dbl(a(0)), dbl(a(1))),
        MathMin => format!("Helpers.mathMin({}, {})", a(0), a(1)),
        MathMax => format!("Helpers.mathMax({}, {})", a(0), a(1)),
        MathLog => format!("Math.log({})", a(0)),
        ObjectKeys => format!("Helpers.objectKeys({})", a(0)),
        ObjectValues => format!("Helpers.objectValues({})", a(0)),
        JsonStringify => format!("Helpers.json({})", a(0)),
        JsonParse => format!("Helpers.parseJson({})", a(0)),
        IsArray => format!("Helpers.isArray({})", a(0)),
        IsInteger => format!(
            "(({x} instanceof Integer) || ({x} instanceof Long))",
            x = a(0)
        ),
        ParseFloat => format!("Helpers.parseFloat({})", a(0)),
        ParseInt => format!("Helpers.parseInt({})", a(0)),
        PromiseAll => format!("Helpers.promiseAll({})", a(0)),
        Precise(m) => format!("Precise.{m}({})", args.join(", ")),
    }
}

/// `typeof x === 'name'` as a Java `instanceof` test.
pub fn type_is(operand: &str, name: &str, negated: bool) -> Option<String> {
    let o = operand;
    let test = match name {
        "string" => format!("({o} instanceof String)"),
        "number" => format!(
            "({o} instanceof Long || {o} instanceof Integer || {o} instanceof Float || {o} instanceof Double)"
        ),
        "boolean" => format!("({o} instanceof Boolean)"),
        "object" => format!("({o} instanceof java.util.Map)"),
        "function" => format!("({o} instanceof java.util.concurrent.Callable)"),
        _ => return None,
    };
    Some(if negated { format!("!{test}") } else { test })
}

/// Base accessors CCXT's `patchJavaLocalTypes` narrows a local to `String` for: the
/// `String`-declared ones, then the `Object`-declared case family with its default's index.
pub fn string_accessor(name: &str) -> Option<Option<usize>> {
    Some(match name {
        "safeString" | "safeString2" | "safeStringN" => None,
        "safeStringUpper" | "safeStringLower" | "safeStringUpperN" | "safeStringLowerN" => Some(2),
        "safeStringUpper2" | "safeStringLower2" => Some(3),
        _ => return None,
    })
}

/// Base methods declared `String` in Java (`STRING_RETURNING_BASE_METHODS`).
pub fn string_returning(name: &str) -> bool {
    matches!(name, "iso8601" | "numberToString")
}

/// `Precise.string*` statics declared `String` (`PRECISE_STRING_STATICS`).
pub fn precise_string(name: &str) -> bool {
    matches!(
        name,
        "stringAdd"
            | "stringSub"
            | "stringMul"
            | "stringDiv"
            | "stringMod"
            | "stringAbs"
            | "stringNeg"
            | "stringMax"
            | "stringMin"
            | "stringOr"
    )
}

/// Zero-argument calls CCXT routes to the typed wrapper's `<name>Async()`
/// (`ZERO_REQUIRED_TYPED_WHITELIST`).
pub fn async_routed(name: &str) -> bool {
    matches!(
        name,
        "fetchBalance"
            | "fetchOrders"
            | "fetchMyTrades"
            | "fetchOpenOrders"
            | "fetchClosedOrders"
            | "fetchCanceledOrders"
            | "fetchTime"
            | "fetchStatus"
            | "fetchTickers"
            | "fetchPositions"
            | "fetchAccounts"
            | "fetchCurrencies"
            | "fetchMarkets"
            | "fetchBalanceWs"
            | "fetchOrdersWs"
            | "fetchMyTradesWs"
            | "fetchOpenOrdersWs"
            | "fetchClosedOrdersWs"
            | "fetchTickersWs"
            | "fetchPositionsWs"
    )
}

/// Required-parameter counts of the base helpers CCXT's `Exchange` binds from
/// `base/functions/*.ts` (`safeValue = safeValue`), fewest over their overloads.
pub const BASE_FUNCTIONS: &[(&str, usize)] = &[
    ("aggregate", 1),
    ("arrayConcat", 2),
    ("capitalize", 1),
    ("clone", 1),
    ("crc32", 1),
    ("decimalToPrecision", 3),
    ("existsFile", 1),
    ("extend", 0),
    ("extractParams", 1),
    ("filterBy", 2),
    ("getTempDir", 0),
    ("groupBy", 2),
    ("hash", 2),
    ("hmac", 3),
    ("implodeParams", 2),
    ("inArray", 2),
    ("indexBy", 2),
    ("isEmpty", 1),
    ("iso8601", 1),
    ("json", 1),
    ("keysort", 1),
    ("microseconds", 0),
    ("numberToString", 1),
    ("omit", 1),
    ("omitZero", 1),
    ("packb", 1),
    ("parse8601", 1),
    ("parseDate", 1),
    ("parseTimeframe", 1),
    ("precisionFromString", 1),
    ("readFile", 1),
    ("roundTimeframe", 2),
    ("safeFloat", 2),
    ("safeFloat2", 3),
    ("safeFloatN", 2),
    ("safeInteger", 2),
    ("safeInteger2", 3),
    ("safeIntegerN", 2),
    ("safeIntegerProduct", 3),
    ("safeIntegerProduct2", 4),
    ("safeIntegerProductN", 2),
    ("safeString", 2),
    ("safeString2", 3),
    ("safeStringLower", 2),
    ("safeStringLower2", 3),
    ("safeStringLowerN", 2),
    ("safeStringN", 2),
    ("safeStringUpper", 2),
    ("safeStringUpper2", 3),
    ("safeStringUpperN", 2),
    ("safeTimestamp", 2),
    ("safeTimestamp2", 3),
    ("safeTimestampN", 2),
    ("safeValue", 2),
    ("safeValue2", 3),
    ("safeValueN", 2),
    ("seconds", 0),
    ("sleep", 1),
    ("sort", 1),
    ("sortBy", 2),
    ("sortBy2", 3),
    ("strip", 1),
    ("sum", 0),
    ("toArray", 1),
    ("unCamelCase", 1),
    ("unique", 1),
    ("uuid", 0),
    ("uuid16", 0),
    ("uuid22", 0),
    ("writeFile", 2),
    ("ymd", 2),
    ("ymdhms", 1),
    ("yymmdd", 1),
    ("yyyymmdd", 1),
];

/// A method of CCXT's typed Java REST wrappers.
pub fn typed_rest_method(name: &str) -> bool {
    super::java_tables::TYPED_REST_METHODS
        .binary_search(&name)
        .is_ok()
}
