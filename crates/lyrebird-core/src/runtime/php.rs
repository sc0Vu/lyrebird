//! PHP mapping tables. Mirrors CCXT's `build/transpile.ts` sync PHP output (`php/*.php`).

use super::{Builtin, drop_casts, in_this, keyword_decls};
use crate::ir::Type;

/// Render a builtin; `args[0]` is the receiver for value methods.
pub fn builtin(b: &Builtin, args: &[String]) -> String {
    use Builtin::*;
    let a = |i: usize| args[i].as_str();
    match b {
        // `.length` mid-expression is a string length to CCXT; see `emit::php` for `count`.
        Length => format!("strlen({})", a(0)),
        ArrayPush => format!("{}[] = {}", a(0), a(1)),
        Upper => format!("strtoupper({})", a(0)),
        Lower => format!("strtolower({})", a(0)),
        StartsWith => format!("str_starts_with({}, {})", a(0), a(1)),
        EndsWith => format!("str_ends_with({}, {})", a(0), a(1)),
        Trim => format!("trim({})", a(0)),
        IndexOf => format!("mb_strpos({}, {})", a(0), a(1)),
        Slice if args.len() == 2 => format!("mb_substr({}, {})", a(0), a(1)),
        Slice => format!("mb_substr({}, {}, {} - {})", a(0), a(1), a(2), a(1)),
        Join => format!("implode({}, {})", a(1), a(0)),
        Split => format!("explode({}, {})", a(1), a(0)),
        Replace | ReplaceAll => format!("str_replace({}, {}, {})", a(1), a(2), a(0)),
        ToString => format!("(string) {}", a(0)),
        Shift => format!("array_shift({})", a(0)),
        PadStart => format!("str_pad({}, {}, {}, STR_PAD_LEFT)", a(0), a(1), a(2)),
        PadEnd => format!("str_pad({}, {}, {}, STR_PAD_RIGHT)", a(0), a(1), a(2)),
        ToFixed if a(1).bytes().all(|c| c.is_ascii_digit()) => {
            format!("sprintf('%.{}f', {})", a(1), a(0))
        }
        ToFixed => format!("sprintf('%.' . {} . 'f', {})", a(1), a(0)),
        MathFloor => format!("(int) floor({})", a(0)),
        MathCeil => format!("(int) ceil({})", a(0)),
        MathRound => format!("(int) round({})", a(0)),
        MathAbs => format!("abs({})", a(0)),
        MathPow => format!("pow({}, {})", a(0), a(1)),
        MathMin => format!("min({}, {})", a(0), a(1)),
        MathMax => format!("max({}, {})", a(0), a(1)),
        MathLog => format!("log({})", a(0)),
        ObjectKeys => format!("is_array({0}) ? array_keys({0}) : array()", a(0)),
        ObjectValues => format!("is_array({0}) ? array_values({0}) : array()", a(0)),
        JsonStringify => format!("json_encode({})", a(0)),
        JsonParse => format!("json_decode({}, $as_associative_array = true)", a(0)),
        IsArray => format!(
            "(gettype({0}) === 'array' && array_keys({0}) === array_keys(array_keys({0})))",
            a(0)
        ),
        IsInteger => format!("is_int({})", a(0)),
        ParseFloat => format!("floatval({})", a(0)),
        ParseInt => format!("intval({})", a(0)),
        // Sync PHP: CCXT strips `Async\await(Promise\all(..))` down to the argument.
        PromiseAll => a(0).to_string(),
        Precise(m) => format!("Precise::{}({})", super::member_name(m), args.join(", ")),
    }
}

/// Base methods CCXT's PHP maps to a native function: `this.stringToBase64 (x)`.
pub fn native_method(name: &str) -> Option<&'static str> {
    Some(match name {
        "stringToBase64" => "base64_encode",
        "binaryToBase16" => "bin2hex",
        "base64ToBinary" | "base64ToString" => "base64_decode",
        _ => return None,
    })
}

/// `!Array.isArray(x)`, which CCXT rewrites as a whole.
pub fn not_is_array(x: &str) -> String {
    format!("(gettype({x}) !== 'array' || array_keys({x}) !== array_keys(array_keys({x})))")
}

/// `typeof x === name` (negated for `!==`).
pub fn type_is(operand: &str, name: &str, negated: bool) -> String {
    let (eq, not) = if negated { ("!==", "!") } else { ("===", "") };
    match name {
        "undefined" => format!("{operand} {eq} null"),
        "number" => format!("{not}(is_float({operand}) || is_int({operand}))"),
        "string" => format!("gettype({operand}) {eq} 'string'"),
        "object" => format!("gettype({operand}) {eq} 'array'"),
        "function" => format!("{not}is_callable({operand})"),
        "boolean" => format!("{not}is_bool({operand})"),
        other => format!("gettype({operand}) {eq} '{other}'"),
    }
}

/// CCXT's `phpTypes` table.
fn php_type(name: &str) -> Option<&'static str> {
    Some(match name {
        "any" | "unknown" | "WsOrderBook" | "BaseExchange" | "OrderBookSide" => "mixed",
        "string" | "MarketType" | "SubType" | "OrderType" | "OrderSide" => "string",
        "Str" => "?string",
        "Num" => "?float",
        "Bool" => "?bool",
        "Strings" | "NullableDict" | "NullableList" | "FeeString" => "?array",
        "number" => "float",
        "boolean" => "bool",
        "IndexType" => "int|string",
        "NullableIndexType" => "int|string|null",
        "Int" => "?int",
        "Dict" | "List" | "Dictionary<any>" => "array",
        _ => return None,
    })
}

/// Structure types CCXT hints as `array` (its `phpArrayRegex`, first alternative).
const ARRAY_TYPES: &[&str] = &[
    "Market",
    "Currency",
    "Account",
    "AccountStructure",
    "BalanceAccount",
    "object",
    "OHLCV",
    "ADL",
    "Order",
    "OrderBook",
    "OrderBooks",
    "OrderBookL3",
    "Ticker",
    "Tickers",
    "Trade",
    "Transaction",
    "Balance",
    "Balances",
    "MarketInterface",
    "CurrencyInterface",
    "TransferEntry",
    "TransferEntries",
    "Leverages",
    "Leverage",
    "Greeks",
    "AllGreeks",
    "MarginModes",
    "MarginMode",
    "MarketMarginModes",
    "MarginModification",
    "MarginLoan",
    "LastPrice",
    "LastPrices",
    "TradingFeeInterface",
    "Currencies",
    "TradingFees",
    "DepositWithdrawFee",
    "DepositWithdrawFees",
    "DepositWithdrawFeeNetwork",
    "DepositWithdrawFeeNetworkEntry",
    "CrossBorrowRate",
    "CrossBorrowRates",
    "IsolatedBorrowRate",
    "IsolatedBorrowRates",
    "FundingRates",
    "FundingRate",
    "FundingRateHistory",
    "LedgerEntry",
    "LeverageTier",
    "LeverageTiers",
    "Conversion",
    "DepositAddress",
    "DepositAddresses",
    "LongShortRatio",
    "PositionModeInfo",
    "Position",
    "BorrowInterest",
    "PredictionTicker",
    "PredictionTickers",
    "PredictionOrder",
    "PredictionTrade",
    "PredictionPosition",
    "PredictionOrderBook",
    "PredictionEvent",
    "PredictionMarket",
    "PredictionOutcome",
    "PredictionTradingFee",
    "PredictionOpenInterest",
    "PredictionSettlement",
    "fetchEventsParams",
    "OpenInterest",
    "OpenInterests",
    "Option",
    "Options",
    "OptionChain",
    "Liquidation",
    "Liquidations",
    "Status",
];

/// CCXT's `phpArrayRegex`: a structure type (optionally `| undefined`), or any `word[]`.
fn is_array_type(text: &str) -> bool {
    let head = text.strip_suffix(" | undefined").unwrap_or(text);
    ARRAY_TYPES.contains(&head)
        || text.match_indices("[]").any(|(i, _)| {
            text[..i]
                .bytes()
                .last()
                .is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        })
}

/// TS source text of a type, as CCXT's signature regexes see it.
pub fn type_text(ty: &Type) -> String {
    match ty {
        Type::Name(n) => n.clone(),
        Type::Generic(n, args) => {
            let args: Vec<String> = args.iter().map(type_text).collect();
            format!("{n}<{}>", args.join(", "))
        }
        Type::Array(inner) => format!("{}[]", type_text(inner)),
        Type::Union(parts) => parts.iter().map(type_text).collect::<Vec<_>>().join(" | "),
        Type::Tuple(parts) => {
            let parts: Vec<String> = parts.iter().map(type_text).collect();
            format!("[{}]", parts.join(", "))
        }
    }
}

/// A typed parameter's hint, with `?` when nullable; empty when CCXT leaves it untyped.
pub fn param_hint(ty: &Type, nullable_default: bool) -> String {
    let mut text = type_text(ty);
    let mut nullable = nullable_default;
    if text.contains(" | ") {
        let parts: Vec<&str> = text.split('|').map(str::trim).collect();
        let concrete: Vec<&str> = parts
            .iter()
            .copied()
            .filter(|p| *p != "undefined")
            .collect();
        nullable |= concrete.len() != parts.len();
        text = if concrete.len() == 1 {
            concrete[0].to_string()
        } else {
            "any".to_string()
        };
    }
    let mapped = php_type(&text).map_or(text.clone(), str::to_string);
    let resolved = if mapped == "object[]" {
        "mixed".to_string()
    } else if is_array_type(&mapped) {
        "array".to_string()
    } else {
        mapped
    };
    let ignore = resolved == "mixed" || resolved.starts_with('?');
    let q = if nullable && !ignore { "?" } else { "" };
    format!("{q}{resolved}")
}

/// `: T` for a return annotation, unwrapping `Promise<T>` and `T | undefined`.
/// CCXT's `^Promise<([^>]+)>$` test for an async PHP `: PromiseInterface` return.
pub fn is_promise_type(ty: &Type) -> bool {
    type_text(ty)
        .strip_prefix("Promise<")
        .and_then(|t| t.strip_suffix('>'))
        .is_some_and(|t| !t.contains('>'))
}

pub fn return_hint(ty: &Type) -> String {
    let mut text = type_text(ty);
    if let Some(inner) = text
        .strip_prefix("Promise<")
        .and_then(|t| t.strip_suffix('>'))
    {
        text = inner.to_string();
    }
    if text.contains('|') {
        let parts: Vec<&str> = text
            .split('|')
            .map(str::trim)
            .filter(|p| *p != "undefined" && *p != "null")
            .collect();
        if parts.len() == 1 {
            text = parts[0].to_string();
        }
    }
    if text.starts_with('[') || is_array_type(&text) {
        return ": array".into();
    }
    format!(": {}", php_type(&text).unwrap_or(&text))
}

pub use super::ERRORS;

/// CCXT's PHP rewrites that also reach string literals and docstrings, in its rule order.
/// The per-variable `$` rules and the call tidying come after, in [`tidy_calls`].
pub fn words(text: &str) -> String {
    let text = protect_braces(&drop_casts(text)).replace("undefined", "null");
    let text = in_this(&text, |w| format!("property_exists($this, {w})"))
        .replace("(this,", "($this,")
        .replace("this.", "$this->")
        .replace(" this;", " $this;");
    let mut text = empty_literals(&text);
    for _ in 0..20 {
        text = brace_arrays(&text);
    }
    let text = arrows(&keyword_decls(&text));
    let mut text = text;
    for _ in 0..20 {
        text = bracket_arrays(&text);
    }
    let text = replace_unless_digit(&text, " + ", " . ");
    let text = replace_unless_digit(&text, " += ", " .= ");
    restore_braces(&in_rule(&text))
}

/// `{}` / `[]` -> `array()`, unless next to a quote.
fn empty_literals(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    // `([^'])` before the literal: a character the previous match consumed does not count.
    let mut after_match = false;
    while i < text.len() {
        let prev_quote = out.ends_with('\'');
        let rest = &text[i..];
        let bracket = rest.starts_with('[') && {
            let inner = rest[1..].trim_start_matches(char::is_whitespace);
            inner.starts_with(']') && !inner[1..].starts_with('\'')
        };
        if !out.is_empty() && !prev_quote && !after_match && (rest.starts_with("{}") || bracket) {
            out.push_str("array()");
            i += rest.find(['}', ']']).expect("checked") + 1;
            after_match = true;
            continue;
        }
        after_match = false;
        let ch = rest.chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// `([\S])\: ` -> `$1 => `.
fn arrows(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        out.push(c);
        if !c.is_whitespace() && text[i + c.len_utf8()..].starts_with(": ") {
            out.push_str(" => ");
            chars.next();
            chars.next();
        }
    }
    out
}

/// `from` -> `to` where the text after `from` does not start with a digit.
fn replace_unless_digit(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find(from) {
        let after = &rest[i + from.len()..];
        out.push_str(&rest[..i]);
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            out.push_str(from);
        } else {
            out.push_str(to);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `{word}` -> `~word~` for word characters, `[`, `]` and `|`: CCXT's guard for url params.
fn protect_braces(text: &str) -> String {
    let ok = |c: char| c.is_ascii_alphanumeric() || "][|_-".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('}') {
            Some(j) if j > 0 && after[..j].chars().all(ok) => {
                out.push('~');
                out.push_str(&after[..j]);
                out.push('~');
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// `~x~` -> `{x}` when `x` stays within CCXT's restore class.
fn restore_braces(text: &str) -> String {
    let ok = |c: char| c.is_ascii_alphanumeric() || "][|@. \t\n\r+:/#()-_".contains(c);
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('~') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find('~') {
            Some(j) if j > 0 && after[..j].chars().all(ok) => {
                out.push('{');
                out.push_str(&after[..j]);
                out.push('}');
                rest = &after[j + 1..];
            }
            _ => {
                out.push('~');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// One pass of `\{([^\n\}]+)\}` -> `array($1)`.
fn brace_arrays(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after.find(['}', '\n']) {
            Some(j) if j > 0 && after[j..].starts_with('}') => {
                out.push_str("array(");
                out.push_str(&after[..j]);
                out.push(')');
                rest = &after[j + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// One pass of `\[(\s(?:[^\[\]]|\[[^\[\]]*\])+?\s)\]` -> `array($1)`.
fn bracket_arrays(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    let mut last = 0;
    while i < b.len() {
        if b[i] == b'[' && b.get(i + 1).is_some_and(u8::is_ascii_whitespace) {
            // Lazily find the first `\s]` with balanced one-level brackets in between.
            let mut j = i + 1;
            let mut found = None;
            while j < b.len() {
                match b[j] {
                    b'[' => match text[j + 1..].find(['[', ']']) {
                        Some(k) if text.as_bytes()[j + 1 + k] == b']' => j += k + 2,
                        _ => break,
                    },
                    b']' => {
                        if j > i + 2 && b[j - 1].is_ascii_whitespace() {
                            found = Some(j);
                        }
                        break;
                    }
                    _ => j += 1,
                }
            }
            if let Some(j) = found {
                out.push_str(&text[last..i]);
                out.push_str("array(");
                out.push_str(&text[i + 1..j]);
                out.push(')');
                i = j + 1;
                last = i;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[last..]);
    out
}

/// `(key in obj)` -> `(is_array(obj) && array_key_exists(key ?? '', obj))`.
fn in_rule(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('(') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let key_len = after
            .find(|c: char| c.is_whitespace() || c == '(')
            .unwrap_or(after.len());
        let parsed = (key_len > 0)
            .then(|| after[key_len..].strip_prefix(" in "))
            .flatten()
            .and_then(|obj| {
                let end = obj.find([')', '\n'])?;
                (end > 0 && obj[end..].starts_with(')')).then(|| (&obj[..end], &obj[end + 1..]))
            });
        match parsed {
            Some((obj, tail)) => {
                let key = &after[..key_len];
                out.push_str(&format!(
                    "(is_array({obj}) && array_key_exists({key} ?? '', {obj}))"
                ));
                rest = tail;
            }
            None => {
                out.push('(');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// After the variable rules: `->name (` -> `->name(` (and `::`), then CCXT's method renames:
/// `$this->method(` snake_cased, `$this->method` + other -> `array($this, 'method')`.
pub fn tidy_calls(text: &str, methods: &[String]) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut text = text.to_string();
    for arrow in ["->", "::"] {
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(i) = rest.find(arrow) {
            out.push_str(&rest[..i + arrow.len()]);
            let after = &rest[i + arrow.len()..];
            let name_len = after.strip_prefix('$').unwrap_or(after);
            let len =
                name_len.chars().take_while(|c| word(*c)).count() + (after.len() - name_len.len());
            let starts = name_len.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
            if starts && after[len..].starts_with(" (") {
                out.push_str(&after[..len]);
                rest = &after[len + 1..];
            } else {
                rest = after;
            }
        }
        out.push_str(rest);
        text = out;
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text.as_str();
    while let Some(i) = rest.find("$this->") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 7..];
        let len = after.chars().take_while(|c| word(*c)).count();
        let name = &after[..len];
        let tail = &after[len..];
        let tail = tail
            .strip_prefix(' ')
            .filter(|t| t.starts_with('('))
            .unwrap_or(tail);
        match tail.chars().next() {
            Some(c) if len > 0 && methods.iter().any(|m| m == name) && !word(c) => {
                if c == '(' {
                    out.push_str(&format!("$this->{}", super::member_name(name)));
                } else {
                    out.push_str(&format!("array($this, '{}')", super::member_name(name)));
                }
                rest = tail;
            }
            _ => {
                out.push_str("$this->");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// CCXT masks the text after a line's first `//` (outside quotes, not after `:`).
pub fn comment_start(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    let mut quote = 0u8;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == b'\\' {
                i += 1;
            } else if c == quote {
                quote = 0;
            }
        } else if b"'\"`".contains(&c) {
            quote = c;
        } else if c == b'/' && b.get(i + 1) == Some(&b'/') && (i == 0 || b[i - 1] != b':') {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// A method JSDoc moved inside the body, as CCXT's PHP rewrites leave it. `vars` are the
/// method's variable names, which CCXT prefixes with `$` in docstrings too; `methods` are the
/// known method names it snake_cases there. `see_spacing` is CCXT's blank line around `@see`
/// runs, added only when it moves a JSDoc from before the method.
pub fn docblock(
    doc: &[String],
    vars: &[String],
    methods: &[String],
    see_spacing: bool,
) -> Vec<String> {
    const STAR: &str = "         *";
    let lines: Vec<String> = doc
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if i == 0 {
                format!("        {l}")
            } else {
                format!("         {l}")
            }
        })
        .collect();
    let mut spaced = Vec::new();
    for (i, cur) in lines.iter().enumerate() {
        let next_see = lines.get(i + 1).is_some_and(|n| n.contains("@see"));
        spaced.push(cur.clone());
        if see_spacing && next_see != cur.contains("@see") {
            spaced.push(STAR.to_string());
        }
    }
    let mut out = Vec::new();
    for line in spaced {
        let Some(rest) = line.strip_prefix("         * ") else {
            out.push(line);
            continue;
        };
        if rest.starts_with("@method") || rest.starts_with("@name ") {
            continue;
        }
        let rest = rest
            .strip_prefix("@description ")
            .map_or(rest.to_string(), str::to_string);
        let rest = match rest.strip_prefix("@returns") {
            Some(r) => format!("@return{r}"),
            None => rest,
        };
        out.push(format!("         * {}", doc_text(&rest, vars, methods)));
    }
    out
}

/// One JSDoc line's text after ` * `; the part after a `//` stays as written.
fn doc_text(text: &str, vars: &[String], methods: &[String]) -> String {
    let (code, kept) = match comment_start(text) {
        Some(i) => {
            let start = if text[i + 2..].starts_with(' ') {
                i + 3
            } else {
                i + 2
            };
            (&text[..start], &text[start..])
        }
        None => (text, ""),
    };
    let code = doc_types(&words(&link(code)));
    let code = tidy_calls(&dollar_vars(&code, vars), methods);
    format!("{code}{kept}")
}

/// `[text]{@link url}` -> `~@link url text~` (restored to braces later if CCXT allows).
fn link(line: &str) -> String {
    let (Some(at), Some(end)) = (line.find("]{@link "), line.rfind('}')) else {
        return line.to_string();
    };
    let Some(open) = line[..at].rfind('[') else {
        return line.to_string();
    };
    if end < at || line[open + 1..at].contains(['[', ']']) {
        return line.to_string();
    }
    let inner = format!("{} {}", &line[at + 2..end], &line[open + 1..at]);
    format!("{}~{inner}~{}", &line[..open], &line[end + 1..])
}

/// `@param {object}` -> `{array}` (CCXT's docstring type conversion).
fn doc_types(text: &str) -> String {
    let tagged = text.starts_with("@param ") || text.starts_with("@return ");
    match (tagged, text.find('{'), text.find('}')) {
        (true, Some(a), Some(b)) if a < b => {
            let ty = match text[a + 1..b].rfind("array()") {
                Some(i) => format!("{}[]{}", &text[a + 1..a + 1 + i], &text[a + 1 + i + 7..b]),
                None => text[a + 1..b].to_string(),
            };
            let ty = match ty.rfind("object") {
                Some(i) => format!("{}array{}", &ty[..i], &ty[i + 6..]),
                None => ty.to_string(),
            };
            format!("{}{{{ty}}}{}", &text[..a], &text[b + 1..])
        }
        _ => text.to_string(),
    }
}

/// CCXT's per-variable rule `(^|[^$a-zA-Z0-9.>'"_/])x([^a-zA-Z0-9'_/])` -> `$1$x$2`, then
/// `x.` -> `x->`, applied variable by variable over the text.
fn dollar_vars(text: &str, vars: &[String]) -> String {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut text = text.to_string();
    for v in vars {
        let mut out = String::with_capacity(text.len() + 4);
        let mut i = 0;
        // The character before a match, which a previous match may have consumed.
        let mut prev: Option<char> = None;
        let mut consumed = false;
        while i < text.len() {
            let rest = &text[i..];
            let before_ok = !consumed && prev.is_none_or(|p| !(word(p) || "$.>'\"/".contains(p)));
            if before_ok && rest.starts_with(v.as_str()) {
                // End of text stands for the newline that follows the line in CCXT's body.
                match rest[v.len()..].chars().next() {
                    None => {
                        out.push('$');
                        out.push_str(v);
                        i = text.len();
                        continue;
                    }
                    Some(a) if !(word(a) || "'/".contains(a)) => {
                        out.push('$');
                        out.push_str(v);
                        out.push(a);
                        i += v.len() + a.len_utf8();
                        prev = Some(a);
                        consumed = true;
                        continue;
                    }
                    Some(_) => {}
                }
            }
            let ch = rest.chars().next().expect("in bounds");
            out.push(ch);
            i += ch.len_utf8();
            prev = Some(ch);
            consumed = false;
        }
        text = out;
    }
    for v in vars {
        let needle = format!("{v}.");
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();
        while let Some(i) = rest.find(&needle) {
            let p = rest[..i].chars().last().or_else(|| out.chars().last());
            let ok = p.is_none_or(|p| !(word(p) || ".>'\"".contains(p)));
            out.push_str(&rest[..i]);
            out.push_str(v);
            out.push_str(if ok { "->" } else { "." });
            rest = &rest[i + needle.len()..];
        }
        out.push_str(rest);
        text = out;
    }
    text
}

/// Names CCXT's `(let|const|var)\s+name` scan finds in text: it reads docstrings too.
pub fn declared_in(text: &str) -> Vec<String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut out = Vec::new();
    for kw in ["let", "const", "var"] {
        for (i, _) in text.match_indices(kw) {
            if text[..i].chars().last().is_some_and(word) {
                continue;
            }
            let rest = &text[i + kw.len()..];
            let name = rest.trim_start_matches(char::is_whitespace);
            if name.len() == rest.len() {
                continue;
            }
            let len = name.chars().take_while(|c| word(*c)).count();
            if len > 0 {
                out.push((i, name[..len].to_string()));
            }
        }
    }
    out.sort();
    out.into_iter().map(|(_, n)| n).collect()
}
