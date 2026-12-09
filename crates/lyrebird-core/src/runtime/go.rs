//! Go mapping (CCXT v4.5.78 `go/v4`): ast-transpiler's Go printer plus CCXT's `build/goTranspiler.ts`.

use super::Builtin;

/// Local names the printer renames.
pub fn ident(name: &str) -> String {
    match name {
        "type" => "typeVar".into(),
        _ => name.into(),
    }
}

/// Exported Go name of a member: the first letter upper-cased.
pub fn capitalize(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// A JS string literal (raw, quotes included) as a Go string literal.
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
            // Go source cannot hold other control characters raw.
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// A numeric literal as gofmt normalises it: lower-case prefixes and exponent.
pub fn number(raw: &str) -> String {
    let raw = super::js_number_text(raw);
    if let Some(rest) = raw.strip_prefix("0X") {
        return format!("0x{rest}");
    }
    if raw.starts_with("0x") {
        return raw;
    }
    raw.replace('E', "e")
}

/// The Go helper a builtin prints as, with its printed arguments; `None` for builtins the
/// emitter shapes itself (`length`, `push`).
pub fn builtin(b: &Builtin, args: &[String], q: &dyn Fn(&str) -> String) -> Option<String> {
    use Builtin::*;
    let a = |i: usize| args[i].as_str();
    Some(match b {
        Length | ArrayPush => return None,
        Upper => format!("{}({})", q("ToUpper"), a(0)),
        Lower => format!("{}({})", q("ToLower"), a(0)),
        StartsWith => format!("{}({}, {})", q("StartsWith"), a(0), a(1)),
        EndsWith => format!("{}({}, {})", q("EndsWith"), a(0), a(1)),
        Trim => format!("{}({})", q("Trim"), a(0)),
        IndexOf => format!("{}({}, {})", q("GetIndexOf"), a(0), a(1)),
        Slice => format!(
            "{}({}, {}, {})",
            q("Slice"),
            a(0),
            a(1),
            args.get(2).map_or("nil", String::as_str)
        ),
        Join => format!("{}({}, {})", q("Join"), a(0), a(1)),
        Split => format!("{}({}, {})", q("Split"), a(0), a(1)),
        Replace | ReplaceAll => format!("{}({}, {}, {})", q("Replace"), a(0), a(1), a(2)),
        ToString => format!("{}({})", q("ToString"), a(0)),
        Shift => format!("{}({})", q("Shift"), a(0)),
        // CCXT renames the printer's `toFixed` to the exported helper.
        ToFixed => format!("{}({}, {})", q("ToFixed"), a(0), a(1)),
        PadStart => format!("{}({}, {}, {})", q("PadStart"), a(0), a(1), a(2)),
        PadEnd => format!("{}({}, {}, {})", q("PadEnd"), a(0), a(1), a(2)),
        MathFloor => format!("{}({})", q("MathFloor"), a(0)),
        MathCeil => format!("{}({})", q("MathCeil"), a(0)),
        MathRound => format!("{}({})", q("MathRound"), a(0)),
        MathAbs => format!("{}({})", q("mathAbs"), a(0)),
        MathPow => format!("{}({}, {})", q("MathPow"), a(0), a(1)),
        MathMin => format!("{}({}, {})", q("mathMin"), a(0), a(1)),
        MathMax => format!("{}({}, {})", q("mathMax"), a(0), a(1)),
        MathLog => format!("Math.Log({})", a(0)),
        ObjectKeys => format!("{}({})", q("ObjectKeys"), a(0)),
        ObjectValues => format!("{}({})", q("ObjectValues"), a(0)),
        JsonStringify => format!("{}({})", q("JsonStringify"), a(0)),
        JsonParse => format!("{}({})", q("JsonParse"), a(0)),
        IsArray => format!("{}({})", q("IsArray"), a(0)),
        IsInteger => format!("{}({})", q("IsInt"), a(0)),
        ParseFloat => format!("{}({})", q("ParseFloat"), a(0)),
        ParseInt => format!("{}({})", q("ParseInt"), a(0)),
        PromiseAll => format!("{}({})", q("promiseAll"), a(0)),
        Precise(m) => format!("{}.{}({})", q("Precise"), capitalize(m), args.join(", ")),
    })
}

/// The callee name a builtin prints with, for the local-type table.
pub fn builtin_callee(b: &Builtin) -> Option<String> {
    use Builtin::*;
    Some(
        match b {
            Upper => "ToUpper",
            Lower => "ToLower",
            StartsWith => "StartsWith",
            EndsWith => "EndsWith",
            Trim => "Trim",
            IndexOf => "GetIndexOf",
            Slice => "Slice",
            Join => "Join",
            Split => "Split",
            Replace | ReplaceAll => "Replace",
            ToString => "ToString",
            PadStart => "PadStart",
            PadEnd => "PadEnd",
            MathFloor => "MathFloor",
            MathCeil => "MathCeil",
            MathRound => "MathRound",
            MathPow => "MathPow",
            ObjectKeys => "ObjectKeys",
            ObjectValues => "ObjectValues",
            JsonStringify => "JsonStringify",
            IsArray => "IsArray",
            IsInteger => "IsInt",
            ParseInt => "ParseInt",
            Precise(m) => return Some(format!("Precise.{}", capitalize(m))),
            _ => return None,
        }
        .to_string(),
    )
}

/// `typeof x === 'name'` as a Go predicate.
pub fn type_is(
    operand: &str,
    name: &str,
    negated: bool,
    q: &dyn Fn(&str) -> String,
) -> Option<String> {
    let f = match name {
        "string" => "IsString",
        "number" => "IsNumber",
        "boolean" => "IsBool",
        "object" => "IsObject",
        "function" => "IsFunction",
        _ => return None,
    };
    let not = if negated { "!" } else { "" };
    Some(format!("{not}{}({operand})", q(f)))
}

/// Return type of a printed helper call: the printer's `GO_HELPER_RETURN_TYPES`, then CCXT's
/// `CCXT_GO_HELPER_RETURN_TYPES` (`build/go-local-types.js`).
pub fn helper_type(callee: &str) -> Option<&'static str> {
    Some(match callee {
        "GetArrayLength" | "GetIndexOf" => "int",
        "ToString" | "ToLower" | "ToUpper" | "JsonStringify" | "Capitalize" | "this.Uuid"
        | "this.Hmac" | "this.Ymdhms" | "this.Yyyymmdd" | "this.Ymd" => "string",
        "Split" | "ObjectKeys" => "[]string",
        "this.Extend" | "this.DeepExtend" | "this.Keysort" | "this.IndexBy" | "this.GroupBy" => {
            "map[string]any"
        }
        "this.Milliseconds" | "this.Seconds" | "this.Microseconds" | "ParseInt" => "int64",
        "MathFloor" | "MathCeil" | "MathRound" | "MathAbs" | "MathPow" | "ToFloat64" => "float64",
        "IsTrue"
        | "IsEqual"
        | "IsGreaterThan"
        | "IsLessThan"
        | "IsGreaterThanOrEqual"
        | "IsLessThanOrEqual"
        | "InOp"
        | "IsArray"
        | "IsString"
        | "IsInt"
        | "IsBool"
        | "IsNumber"
        | "IsObject"
        | "IsDictionary"
        | "StartsWith"
        | "EndsWith"
        | "IsInstance"
        | "IsInteger"
        | "this.InArray"
        | "this.ValueIsDefined"
        | "Precise.StringGt"
        | "Precise.StringGe"
        | "Precise.StringLt"
        | "Precise.StringLe"
        | "Precise.StringEq"
        | "Precise.StringEquals" => "bool",
        // CCXT's additions.
        "this.ToArray" | "this.SortBy" | "this.SortBy2" | "this.FilterBy" | "this.Sort"
        | "this.ExtractParams" | "ObjectValues" => "[]any",
        "this.StringToCharsArray" => "[]string",
        "this.Capitalize"
        | "this.Uuid16"
        | "this.Uuid22"
        | "this.Uuid5"
        | "this.RandomBytes"
        | "this.FixStringifiedJsonMembers"
        | "this.Yymmdd"
        | "this.Urlencode"
        | "this.Rawencode"
        | "this.Encode"
        | "this.Decode"
        | "this.EncodeURIComponent"
        | "this.IntToBase16"
        | "this.Remove0xPrefix"
        | "this.StringToBase64"
        | "this.BinaryToBase16"
        | "this.BinaryToBase64"
        | "this.BinaryToBase58"
        | "this.BinaryToString"
        | "this.EthGetAddressFromPrivateKey"
        | "Replace"
        | "Join"
        | "Slice"
        | "Trim"
        | "PadStart"
        | "PadEnd"
        | "Eddsa"
        | "Jwt"
        | "Rsa"
        | "Totp" => "string",
        "this.PrecisionFromString" | "this.BinaryLength" | "GetLength" => "int",
        "this.Crc32" | "this.RandNumber" => "int64",
        "this.Base16ToBinary"
        | "this.Base64ToBinary"
        | "this.Base58ToBinary"
        | "this.BinaryConcat" => "[]byte",
        "Ecdsa" => "map[string]any",
        _ => return None,
    })
}

/// Go type names a local or parameter can shadow (`GO_TYPE_NAMES` plus CCXT's `byte`).
pub const TYPE_NAMES: &[&str] = &["string", "int", "int64", "float64", "bool", "any", "byte"];

/// `name` as WS code (package ccxtpro) spells it: names of CCXT's base package are qualified
/// `ccxt.` and capitalized, as CCXT's `addPackagePrefix` does.
pub fn qualify(ws: bool, name: &str) -> String {
    if ws && super::go_tables::BASE_NAMES.binary_search(&name).is_ok() {
        format!("ccxt.{}", capitalize(name))
    } else {
        name.to_string()
    }
}
