//! Python mapping tables. Mirrors CCXT's `build/transpile.ts` Python output.

use super::Builtin;
use crate::ir::Type;

/// Render a builtin; `args[0]` is the receiver for value methods.
pub fn builtin(b: &Builtin, args: &[String]) -> String {
    use Builtin::*;
    let a = |i: usize| args[i].as_str();
    match b {
        Length => format!("len({})", a(0)),
        ArrayPush => format!("{}.append({})", a(0), a(1)),
        Upper => format!("{}.upper()", a(0)),
        Lower => format!("{}.lower()", a(0)),
        StartsWith => format!("{}.startswith({})", a(0), a(1)),
        EndsWith => format!("{}.endswith({})", a(0), a(1)),
        Trim => format!("{}.strip()", a(0)),
        IndexOf => format!("{}.find({})", a(0), a(1)),
        Slice if args.len() == 2 => format!("{}[{}:]", a(0), a(1)),
        Slice => format!("{}[{}:{}]", a(0), a(1), a(2)),
        Join => format!("{}.join({})", a(1), a(0)),
        Split => format!("{}.split({})", a(0), a(1)),
        Replace => format!("{}.replace({}, {})", a(0), a(1), a(2)),
        ToString => format!("str({})", a(0)),
        Shift => format!("{}.pop(0)", a(0)),
        PadStart => format!("{}.rjust({}, {})", a(0), a(1), a(2)),
        PadEnd => format!("{}.ljust({}, {})", a(0), a(1), a(2)),
        ToFixed if a(1).bytes().all(|c| c.is_ascii_digit()) => {
            format!("format({}, '.{}f')", a(0), a(1))
        }
        ToFixed => format!("format({}, '.' + str({}) + 'f')", a(0), a(1)),
        MathFloor => format!("int(math.floor({}))", a(0)),
        MathCeil => format!("int(math.ceil({}))", a(0)),
        MathRound => format!("int(round({}))", a(0)),
        MathAbs => format!("abs({})", a(0)),
        MathPow => format!("math.pow({}, {})", a(0), a(1)),
        MathMin => format!("min({}, {})", a(0), a(1)),
        MathMax => format!("max({}, {})", a(0), a(1)),
        MathLog => format!("math.log({})", a(0)),
        ObjectKeys => format!("list({}.keys())", a(0)),
        ObjectValues => format!("list({}.values())", a(0)),
        JsonStringify => format!("json.dumps({})", a(0)),
        JsonParse => format!("json.loads({})", a(0)),
        IsArray => format!("isinstance({}, list)", a(0)),
        IsInteger => format!("isinstance({}, int)", a(0)),
        ParseFloat => format!("float({})", a(0)),
        ParseInt => format!("int({})", a(0)),
        PromiseAll => format!("asyncio.gather(*{})", a(0)),
        Precise(m) => format!("Precise.{}({})", member_name(m), args.join(", ")),
    }
}

/// `typeof x === name` (negated for `!==`).
pub fn type_is(operand: &str, name: &str, negated: bool) -> String {
    match (name, negated) {
        ("undefined", false) => format!("{operand} is None"),
        ("undefined", true) => format!("{operand} is not None"),
        ("number", false) => format!("isinstance({operand}, numbers.Real)"),
        ("number", true) => format!("(not isinstance({operand}, numbers.Real))"),
        ("boolean", false) => format!("isinstance({operand}, bool)"),
        ("boolean", true) => format!("(not isinstance({operand}, bool))"),
        ("string", false) => format!("isinstance({operand}, str)"),
        ("string", true) => format!("not isinstance({operand}, str)"),
        ("object", false) => format!("isinstance({operand}, dict)"),
        ("object", true) => format!("not isinstance({operand}, dict)"),
        ("function", false) => format!("callable({operand})"),
        _ => format!("not callable({operand})"),
    }
}

/// Snake_case a method name; mirrors CCXT's `unCamelCase` (ast-transpiler `utils.ts`).
pub fn member_name(name: &str) -> String {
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

const RESERVED: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "self", "try",
    "while", "with", "yield",
];

pub fn is_reserved(name: &str) -> bool {
    RESERVED.contains(&name)
}

/// Single-quoted Python string literal (for identifier object keys).
pub fn string(value: &str) -> String {
    format!("'{}'", value.replace('\\', "\\\\").replace('\'', "\\'"))
}

// ---- types --------------------------------------------------------------------------------

/// CCXT's `pythonTypes`; other names pass through.
fn type_name(name: &str) -> &str {
    match name {
        "string" => "str",
        "number" => "float",
        "any" | "unknown" | "BaseExchange" | "WsOrderBook" | "OrderBookSide" => "object",
        "boolean" => "bool",
        "OHLCV" | "List" | "NullableList" => "list",
        "Dict" | "NullableDict" | "FeeString" => "dict",
        "void" => "None",
        n => n,
    }
}

/// Whether `ty` has a Python rendering in a parameter.
pub fn type_supported(ty: &Type) -> bool {
    match ty {
        Type::Name(_) => true,
        Type::Generic(name, args) => name == "Dictionary" && args == &[Type::Name("any".into())],
        Type::Array(t) => type_supported(t),
        Type::Union(ts) => ts.iter().all(type_supported),
        Type::Tuple(_) => false,
    }
}

/// A parameter annotation; `undefined` becomes `None`.
pub fn param_type(ty: &Type) -> String {
    match ty {
        Type::Name(n) if n == "undefined" => "None".into(),
        Type::Name(n) => type_name(n).into(),
        Type::Generic(..) => "dict".into(),
        Type::Array(t) => format!("list[{}]", param_type(t)),
        Type::Union(ts) => ts.iter().map(param_type).collect::<Vec<_>>().join(" | "),
        Type::Tuple(_) => "list".into(),
    }
}

/// A return annotation: unwrap `Promise<T>`, drop `| undefined` when one member remains.
pub fn return_type(ty: &Type) -> String {
    let ty = match ty {
        Type::Generic(n, args) if n == "Promise" && args.len() == 1 => &args[0],
        t => t,
    };
    if let Type::Union(ts) = ty {
        let kept: Vec<&Type> = ts
            .iter()
            .filter(|t| !matches!(t, Type::Name(n) if n == "undefined" || n == "null"))
            .collect();
        if let [one] = kept.as_slice() {
            return return_type(one);
        }
    }
    match ty {
        Type::Name(n) => type_name(n).into(),
        Type::Union(ts) => ts.iter().map(return_type).collect::<Vec<_>>().join(" | "),
        t => param_type(t),
    }
}

// ---- docstrings ---------------------------------------------------------------------------

/// Imported hash functions CCXT passes by name.
pub fn is_hash_algorithm(name: &str) -> bool {
    matches!(
        name,
        "sha1" | "sha256" | "sha384" | "sha512" | "md5" | "secp256k1" | "ed25519" | "keccak"
    )
}

/// Algorithms `hmac` receives as `hashlib` constructors.
pub fn is_hmac_algorithm(name: &str) -> bool {
    matches!(name, "sha1" | "sha256" | "sha384" | "sha512" | "md5")
}

/// Annotation of a local declared without initializer (CCXT maps only a few names).
pub fn local_type(ty: &Type) -> String {
    match ty {
        Type::Name(n) if n == "string" => "str".into(),
        Type::Name(n) if n == "Dict" => "dict".into(),
        Type::Name(n) if n == "any" => "Any".into(),
        Type::Name(n) => n.clone(),
        Type::Array(t) => format!("list[{}]", local_type(t)),
        // CCXT's rules only rewrite the type right after the colon.
        Type::Union(ts) => {
            let mut parts = vec![local_type(&ts[0])];
            parts.extend(ts[1..].iter().map(|t| match t {
                Type::Name(n) => n.clone(),
                t => param_type(t),
            }));
            parts.join(" | ")
        }
        t => param_type(t),
    }
}

/// JSDoc lines (trimmed) -> docstring lines at method-body indent. `see_spacing` is CCXT's
/// blank-line insertion for docs moved in from before the method.
pub fn docstring(doc: &[String], see_spacing: bool) -> Vec<String> {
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
    // A blank line on each side of a run of `@see` (CCXT `addPythonSpacesToDocs`).
    let mut spaced = Vec::new();
    for (i, cur) in lines.iter().enumerate() {
        let next_see = lines.get(i + 1).is_some_and(|n| n.contains("@see"));
        spaced.push(cur.clone());
        if see_spacing && next_see != cur.contains("@see") {
            spaced.push(STAR.to_string());
        }
    }
    // `(?<!#.+)null` -> None, once: the docstring opens the method body.
    if let Some(i) = spaced.iter().position(|l| l.contains("null")) {
        spaced[i] = spaced[i].replacen("null", "None", 1);
    }
    let mut out = Vec::new();
    for line in spaced {
        let line = link(&prose(&line));
        // `;$` -> `` (per line).
        let line = line.strip_suffix(';').map_or(line.clone(), str::to_string);
        let Some(rest) = line.strip_prefix("         * ") else {
            out.push(match line.as_str() {
                "        /**" | "         */" => "        \"\"\"".into(),
                l => l.strip_prefix(STAR).unwrap_or(l).to_string(),
            });
            continue;
        };
        if rest.starts_with("@method") || rest.starts_with("@name ") {
            continue;
        }
        if let Some(d) = rest
            .strip_prefix("@description ")
            .or_else(|| rest.strip_prefix("@see "))
        {
            out.push(format!("        {d}"));
        } else if let Some(r) = rest.strip_prefix("@returns ") {
            out.push(match r.strip_prefix('{').and_then(|r| r.rsplit_once('}')) {
                Some((ty, tail)) => format!("        :returns {}:{tail}", doc_type(ty)),
                None => format!("        :returns: {r}"),
            });
        } else if let Some(p) = doc_tag(rest) {
            out.push(p);
        } else {
            out.push(format!(" {}", brace_type(rest)));
        }
    }
    // CCXT then deletes every `         *` (nine spaces, star) left in the body.
    out.into_iter()
        .map(|l| l.replace("         *", ""))
        .collect()
}

/// `@param {T} ..` / `@returns {T} ..` that `doc_tag` leaves alone still get `T` converted.
fn brace_type(rest: &str) -> String {
    let tagged = rest.starts_with("@param ") || rest.starts_with("@returns ");
    match (tagged, rest.find(" {"), rest.find('}')) {
        (true, Some(a), Some(b)) if a < b => {
            format!(
                "{}{}{}",
                &rest[..a + 2],
                doc_type(&rest[a + 2..b]),
                &rest[b..]
            )
        }
        _ => rest.to_string(),
    }
}

/// `@tag {type} name rest` -> `:tag type name: rest`, when CCXT's pattern matches.
fn doc_tag(rest: &str) -> Option<String> {
    let (tag, after) = rest.strip_prefix('@')?.split_once(' ')?;
    if tag.is_empty() || !tag.bytes().all(|b| b.is_ascii_lowercase()) {
        return None;
    }
    let (ty, after) = after.strip_prefix('{')?.split_once('}')?;
    let ty = if tag == "param" {
        doc_type(ty)
    } else {
        ty.to_string()
    };
    if ty.is_empty()
        || !ty
            .bytes()
            .all(|b| b.is_ascii_alphabetic() || b"[]|".contains(&b))
    {
        return None;
    }
    let after = after.strip_prefix(' ')?;
    let len = after
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || b"_-.[]'".contains(b))
        .count();
    if len == 0 {
        return None;
    }
    let (name, tail) = after.split_at(len);
    // `params.foo` -> `params['foo']`
    let word = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
    };
    let name = match name.split_once('.') {
        Some((obj, field))
            if tag == "param" && word(obj) && word(field) && tail.starts_with(' ') =>
        {
            format!("{obj}['{field}']")
        }
        _ => name.to_string(),
    };
    Some(format!("        :{tag} {ty} {name}:{tail}"))
}

/// Docstring type: last `string` -> `str`, last `object` -> `dict`.
fn doc_type(ty: &str) -> String {
    let mut t = ty.to_string();
    for (from, to) in [("string", "str"), ("object", "dict")] {
        if let Some(i) = t.rfind(from) {
            t.replace_range(i..i + from.len(), to);
        }
    }
    t
}

/// CCXT's Python rewrites run over the whole method text, comments and JSDoc included;
/// these are the ones that change prose.
pub fn prose(text: &str) -> String {
    // Text after the first `//` is a comment to CCXT and escapes its code rewrites.
    let Some(at) = comment_start(text) else {
        return prose_code(text);
    };
    let (head, tail) = (prose_code(&text[..at]), &text[at + 2..]);
    if !head.ends_with([' ', '\t']) && !head.is_empty() {
        return format!("{head}//{tail}");
    }
    // PEP8 E261: two spaces before an inline `#`.
    let code = head.trim_end_matches(' ');
    let solo = head.len() - code.len() == 1 && !code.is_empty() && !code.ends_with('\t');
    format!("{head}{}#{tail}", if solo { " " } else { "" })
}

/// Offset of the first `//` outside quotes and not after `:` (CCXT's comment mask).
fn comment_start(text: &str) -> Option<usize> {
    let b = text.as_bytes();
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

fn prose_code(text: &str) -> String {
    let text = words(text);
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut quote = 0u8;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if quote != 0 {
            if c == b'\\' && i + 1 < b.len() && b[i + 1].is_ascii() {
                out.push_str(&text[i..i + 2]);
                i += 2;
                continue;
            } else if c == quote {
                quote = 0;
            }
        } else if b"'\"`".contains(&c) {
            quote = c;
        } else if text[i..].starts_with(" (") && i > 0 && !b":+=/* \t-".contains(&b[i - 1]) {
            // ([^:+=/*\s-]) ( -> $1(  (PEP8 E225 rule; CCXT masks quoted text from it)
            i += 1;
            continue;
        }
        let ch = text[i..].chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    // The same rule's corrections for keywords.
    out = out
        .replace(" and(", " and (")
        .replace(" or(", " or (")
        .replace(" not(", " not (");
    for kw in ["elif", "if", "else"] {
        out = keyword_paren(&out, kw);
    }
    out
}

/// CCXT's word-level Python rewrites, which also reach string literals:
/// `undefined`, `this`, and `true`/`false` after whitespace or `(`.
pub fn words(text: &str) -> String {
    let mut text = keyword_decls(&in_this(&not_prefix(&drop_casts(text))));
    for (from, to) in [
        (" !== undefined", " is not None"),
        (" != undefined", " is not None"),
        (" === undefined", " is None"),
        (" == undefined", " is None"),
        ("===", "=="),
        ("!==", "!="),
    ] {
        text = text.replace(from, to);
    }
    let text = text.replace("undefined", "None").replace("this.", "self.");
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        // ([^a-zA-Z'])this([^a-zA-Z]) -> self
        if text[i..].starts_with("this")
            && i > 0
            && !b[i - 1].is_ascii_alphabetic()
            && b[i - 1] != b'\''
            && b.get(i + 4).is_some_and(|c| !c.is_ascii_alphabetic())
        {
            out.push_str("self");
            i += 4;
            continue;
        }
        let ch = text[i..].chars().next().expect("in bounds");
        out.push(ch);
        i += ch.len_utf8();
    }
    unpad_brackets(&true_false(&out))
}

const CAST_KEYWORDS: &[&str] = &[
    "any", "number", "string", "boolean", "bigint", "unknown", "object", "never", "void", "symbol",
];

/// CCXT's cast stripper: `\sas T` -> ``, for `T` capitalized or a TS keyword type,
/// optionally `Dictionary<..>`-wrapped and `[]`-suffixed.
fn drop_casts(text: &str) -> String {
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

/// `!x` -> `not x`, for `x` not whitespace, `=`, or a quote.
fn not_prefix(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&n) if c == '!' && !n.is_whitespace() && !"='\"".contains(n) => {
                out.push_str("not ");
                out.push(chars.next().expect("peeked"));
            }
            _ => out.push(c),
        }
    }
    out
}

/// `word in this` + a non-`.` char -> `hasattr(self, word)`.
fn in_this(text: &str) -> String {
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
            out.push_str(&format!("hasattr(self, {})", &rest[start..i]));
        } else {
            out.push_str(&rest[..i + 8]);
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// `let `/`const `/`var ` not inside a word -> ``.
fn keyword_decls(text: &str) -> String {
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

/// PEP8 E201/E202 rules: `[ ` / `{ ` -> `[` / `{`; ` ]` / ` }` -> `]` / `}` after a non-space, non-`#`.
fn unpad_brackets(text: &str) -> String {
    let text = text.replace("[ ", "[").replace("{ ", "{");
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    for (i, ch) in text.char_indices() {
        let closes = b.get(i + 1).is_some_and(|c| *c == b']' || *c == b'}');
        let after_text = i > 0 && !b[i - 1].is_ascii_whitespace() && b[i - 1] != b'#';
        if ch == ' ' && closes && after_text {
            continue;
        }
        out.push(ch);
    }
    out
}

/// `([^a-z_])kw(` -> `$1kw (`
fn keyword_paren(text: &str, kw: &str) -> String {
    let pat = format!("{kw}(");
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for (i, _) in text.match_indices(&pat) {
        let prev = text[..i].bytes().last();
        if prev.is_some_and(|p| !p.is_ascii_lowercase() && p != b'_') {
            out.push_str(&text[last..i + kw.len()]);
            out.push(' ');
            last = i + kw.len();
        }
    }
    out.push_str(&text[last..]);
    out
}

/// `(\s|\()true` -> True, same for false.
fn true_false(text: &str) -> String {
    let mut out = text.to_string();
    for (from, to) in [("true", "True"), ("false", "False")] {
        let mut s = String::with_capacity(out.len());
        let mut last = 0;
        for (i, _) in out.match_indices(from) {
            let prev = out[..i].bytes().last();
            if prev.is_some_and(|p| p.is_ascii_whitespace() || p == b'(') {
                s.push_str(&out[last..i]);
                s.push_str(to);
                last = i + from.len();
            }
        }
        s.push_str(&out[last..]);
        out = s;
    }
    out
}

/// `[text]{@link url}` -> `` `text <url>` ``.
fn link(line: &str) -> String {
    let (Some(end), Some(at)) = (line.rfind('}'), line.find("]{@link ")) else {
        return line.to_string();
    };
    let Some(open) = line[..at].rfind('[') else {
        return line.to_string();
    };
    if end < at {
        return line.to_string();
    }
    let url = &line[at + "]{@link ".len()..end];
    format!(
        "{}`{} <{}>`{}",
        &line[..open],
        &line[open + 1..at],
        url,
        &line[end + 1..]
    )
}

// ---- CCXT module header -------------------------------------------------------------------

/// Where a type name must appear in a signature to be imported (CCXT `createPythonImports`).
#[derive(Clone, Copy)]
pub enum At {
    /// Exact name, optionally inside `list[...]`.
    Word,
    /// Exact name only.
    Bare,
    /// Name prefix, optionally inside `list[...]`.
    Prefix,
    /// Name prefix only.
    PrefixBare,
    /// Name prefix inside `list[...]` only.
    InList,
}

/// (type, rule for parameters, rule for returns), in CCXT import order.
pub const TYPE_IMPORTS: &[(&str, Option<At>, Option<At>)] = &[
    ("Account", None, Some(At::Prefix)),
    ("Any", Some(At::Prefix), Some(At::Prefix)),
    ("ADL", None, Some(At::Bare)),
    ("BalanceAccount", None, Some(At::Bare)),
    ("Balances", None, Some(At::Bare)),
    ("BorrowInterest", None, Some(At::Bare)),
    ("Bool", Some(At::Word), Some(At::Bare)),
    ("Conversion", None, Some(At::Bare)),
    ("CrossBorrowRate", None, Some(At::Bare)),
    ("CrossBorrowRates", None, Some(At::Bare)),
    ("Currencies", None, Some(At::Bare)),
    ("Currency", Some(At::PrefixBare), Some(At::Bare)),
    ("CurrencyInterface", Some(At::Word), Some(At::Word)),
    ("DepositAddress", None, Some(At::Word)),
    ("DepositAddresses", None, Some(At::Word)),
    ("FundingHistory", Some(At::InList), Some(At::InList)),
    ("Greeks", None, Some(At::Bare)),
    ("AllGreeks", None, Some(At::Bare)),
    ("IndexType", Some(At::PrefixBare), None),
    ("NullableIndexType", Some(At::PrefixBare), None),
    ("Int", Some(At::Word), Some(At::Bare)),
    ("IsolatedBorrowRate", None, Some(At::Bare)),
    ("IsolatedBorrowRates", None, Some(At::Bare)),
    ("LastPrice", None, Some(At::Bare)),
    ("LastPrices", None, Some(At::Bare)),
    ("LedgerEntry", None, Some(At::Word)),
    ("Leverage", None, Some(At::Bare)),
    ("Leverages", None, Some(At::Bare)),
    ("LeverageTier", None, Some(At::Prefix)),
    ("LeverageTiers", None, Some(At::Bare)),
    ("Liquidation", None, Some(At::Prefix)),
    ("LongShortRatio", None, Some(At::Prefix)),
    ("MarginMode", None, Some(At::Bare)),
    ("MarginModes", None, Some(At::Bare)),
    ("MarginModification", None, Some(At::Word)),
    ("MarginLoan", None, Some(At::Bare)),
    ("Market", Some(At::PrefixBare), Some(At::Word)),
    ("MarketMarginModes", None, Some(At::Bare)),
    ("MarketType", Some(At::PrefixBare), None),
    ("Num", Some(At::Word), Some(At::Bare)),
    ("Option", None, Some(At::Bare)),
    ("OptionChain", None, Some(At::Bare)),
    ("Order", None, Some(At::Word)),
    ("OrderBook", None, Some(At::Bare)),
    ("OrderBookL3", None, Some(At::Bare)),
    ("OrderRequest", Some(At::Prefix), None),
    ("CancellationRequest", Some(At::Prefix), None),
    ("OrderSide", Some(At::PrefixBare), None),
    ("OrderType", Some(At::PrefixBare), None),
    ("Position", None, Some(At::Prefix)),
    ("PositionModeInfo", None, Some(At::Bare)),
    ("Status", None, Some(At::Bare)),
    ("Str", Some(At::Word), Some(At::Bare)),
    ("Strings", Some(At::Word), None),
    ("SubType", Some(At::PrefixBare), None),
    ("Ticker", None, Some(At::Bare)),
    ("Tickers", None, Some(At::Bare)),
    ("FundingRate", None, Some(At::Bare)),
    ("OpenInterest", None, Some(At::Word)),
    ("FundingRates", None, Some(At::Bare)),
    ("OrderBooks", None, Some(At::Bare)),
    ("OpenInterests", None, Some(At::Bare)),
    ("Trade", None, Some(At::Prefix)),
    ("TradingFeeInterface", None, Some(At::Bare)),
    ("TradingFees", None, Some(At::Bare)),
    ("DepositWithdrawFee", None, Some(At::Bare)),
    ("DepositWithdrawFees", None, Some(At::Bare)),
    ("Transaction", None, Some(At::Prefix)),
    ("FundingRateHistory", None, Some(At::Prefix)),
    ("MarketInterface", Some(At::Word), Some(At::Prefix)),
    ("TransferEntry", None, Some(At::Word)),
];

/// Does one annotation member (`Market`, `list[Trade]`) satisfy `rule` for `name`?
pub fn type_matches(rule: At, name: &str, rendered: &str) -> bool {
    let (inner, listed) = match rendered
        .strip_prefix("list[")
        .and_then(|r| r.strip_suffix(']'))
    {
        Some(inner) => (inner, true),
        None => (rendered, false),
    };
    match rule {
        At::Word => inner == name,
        At::Bare => !listed && inner == name,
        At::Prefix => inner.starts_with(name),
        At::PrefixBare => !listed && inner.starts_with(name),
        At::InList => listed && inner.starts_with(name),
    }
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

/// CCXT `precisionConstants`, in declaration order.
pub const PRECISION: &[&str] = &[
    "ROUND",
    "TRUNCATE",
    "ROUND_UP",
    "ROUND_DOWN",
    "DECIMAL_PLACES",
    "SIGNIFICANT_DIGITS",
    "TICK_SIZE",
    "NO_PADDING",
    "PAD_WITH_ZERO",
];
