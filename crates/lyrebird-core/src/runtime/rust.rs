//! Rust mapping, as CCXT v4.5.78 generates `rust/ccxt-base/src/exchanges/<ex>.rs`: the
//! ast-transpiler Rust printer plus CCXT's `build/rustTranspiler.ts`.

use super::rust_tables::{ASYNC, NAMES, VARIADIC};

/// CCXT's `toSnakeCase`: `([A-Z]+)([A-Z][a-z])` → `$1_$2`, then `([a-z\d])([A-Z])` → `$1_$2`.
/// CCXT renames a few base calls by regex; `parse_json` takes `&str` in `ccxt-base`.
pub fn method_snake(name: &str) -> String {
    match snake(name).as_str() {
        "parse_json" => "parse_json_value".into(),
        "clone" => "clone_value".into(),
        s => s.into(),
    }
}

pub fn snake(name: &str) -> String {
    let s: Vec<char> = name.chars().collect();
    let mut a = String::new();
    let mut i = 0;
    while i < s.len() {
        // A run of capitals followed by `[A-Z][a-z]`: split before the last capital.
        if s[i].is_ascii_uppercase() {
            let mut j = i;
            while j < s.len() && s[j].is_ascii_uppercase() {
                j += 1;
            }
            if j - i >= 2 && j < s.len() && s[j].is_ascii_lowercase() {
                a.extend(&s[i..j - 1]);
                a.push('_');
                a.push(s[j - 1]);
            } else {
                a.extend(&s[i..j]);
            }
            i = j;
        } else {
            a.push(s[i]);
            i += 1;
        }
    }
    let s: Vec<char> = a.chars().collect();
    let mut b = String::new();
    for (i, &c) in s.iter().enumerate() {
        if i > 0
            && c.is_ascii_uppercase()
            && (s[i - 1].is_ascii_lowercase() || s[i - 1].is_ascii_digit())
        {
            b.push('_');
        }
        b.push(c);
    }
    b.to_lowercase()
}

/// TS identifiers the printer renames (`ReservedKeywordsReplacements`).
pub fn ident(name: &str) -> String {
    let r = match name {
        "type" => "type_var",
        "move" => "move_val",
        "ref" => "ref_val",
        "str" => "str_val",
        "use" => "use_val",
        "mod" => "mod_kw",
        "loop" => "loop_val",
        "match" => "match_val",
        "where" => "where_val",
        "final" => "final_val",
        "box" => "box_val",
        "become" => "become_val",
        "priv" => "priv_val",
        "override" => "override_val",
        "unsized" => "unsized_val",
        "async" => "async_val",
        "await" => "await_val",
        "try" => "try_val",
        "abstract" => "abstract_val",
        "dyn" => "dyn_val",
        "fn" => "fn_val",
        "impl" => "impl_val",
        "pub" => "pub_val",
        "self" => "self_val",
        "super" => "super_val",
        "crate" => "crate_val",
        other => other,
    };
    r.to_string()
}

/// The first letter upper-cased.
pub fn capitalize(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().chain(c).collect(),
        None => String::new(),
    }
}

/// Fixed `Value` params of a base method taking a trailing `optional_args` slice.
pub fn variadic(name: &str) -> Option<usize> {
    VARIADIC
        .binary_search_by(|(n, _)| n.cmp(&name))
        .ok()
        .map(|i| VARIADIC[i].1)
}

pub fn base_name(name: &str) -> bool {
    NAMES.binary_search(&name).is_ok() || TRAIT_SLOTS.iter().any(|(n, _)| *n == name)
}

/// `DerivedExchange` slots (`traitMethodSignatures`), with their parameter names.
pub const TRAIT_SLOTS: &[(&str, &[&str])] = &[
    ("nonce", &[]),
    ("parse_ticker", &["ticker", "market"]),
    ("parse_trade", &["trade", "market"]),
    ("parse_order", &["order", "market"]),
    ("parse_market", &["market"]),
    ("parse_ohlcv", &["ohlcv", "market"]),
    (
        "parse_order_book",
        &["ob", "symbol", "ts", "bk", "ak", "pk", "ak2", "ck"],
    ),
    ("parse_balance", &["response"]),
    ("parse_position", &["position", "market"]),
    ("parse_funding_rate", &["rate", "market"]),
    ("parse_deposit", &["tx", "currency"]),
    ("parse_deposit_address", &["depositAddress", "currency"]),
    ("parse_last_price", &["entry", "market"]),
    ("parse_withdrawal", &["tx", "currency"]),
    ("parse_ledger_entry", &["entry", "currency"]),
    ("parse_transfer", &["transfer", "currency"]),
    ("parse_currency", &["currency"]),
    (
        "parse_bid_ask",
        &["bidask", "price_key", "amount_key", "market"],
    ),
    ("parse_open_interest", &["interest", "market"]),
    ("parse_liquidation", &["liquidation", "market"]),
    ("parse_funding_rate_history", &["entry", "market"]),
    ("parse_margin_modification", &["data", "market"]),
    ("parse_account", &["account"]),
    ("parse_my_trade", &["trade", "market"]),
    ("parse_transaction", &["transaction", "currency"]),
    ("parse_borrow_interest", &["info", "market"]),
    ("parse_adl_rank", &["info", "market"]),
    ("parse_income", &["info", "market"]),
    ("parse_greeks", &["greeks", "market"]),
    ("parse_margin_mode", &["margin_mode", "market"]),
    (
        "parse_conversion",
        &["conversion", "from_currency", "to_currency"],
    ),
    ("parse_borrow_rate", &["info", "currency"]),
    ("parse_leverage", &["leverage", "market"]),
    ("parse_market_leverage_tiers", &["info", "market"]),
    ("parse_deposit_withdraw_fee", &["fee", "currency"]),
    ("parse_prediction_trade", &["trade", "market"]),
    ("parse_prediction_order", &["order", "market"]),
    ("parse_prediction_position", &["position", "market"]),
    ("create_expired_option_market", &["symbol"]),
    (
        "sign",
        &["path", "api", "method", "params", "headers", "body"],
    ),
    (
        "handle_errors",
        &[
            "code",
            "reason",
            "url",
            "method",
            "headers",
            "body",
            "response",
            "request_headers",
            "request_body",
        ],
    ),
];

/// A JS string value as the printer's `printStringLiteral` writes it inside `"..."`.
pub fn str_body(value: &str) -> String {
    let mut out = String::new();
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '"' => out.push_str("\\\""),
            c => out.push(c),
        }
    }
    out
}

/// Error classes CCXT's Rust build turns into `crate::exchange_errors::<snake>` or, used as a
/// value, into their name (`rewriteBareErrorClassRefs`).
pub const ERRORS: &[&str] = &[
    "NotSupported",
    "ArgumentsRequired",
    "InvalidOrder",
    "InvalidAddress",
    "BadRequest",
    "BadResponse",
    "AuthenticationError",
    "ExchangeError",
    "ExchangeNotAvailable",
    "NetworkError",
    "DDoSProtection",
    "RateLimitExceeded",
    "InsufficientFunds",
    "OrderNotFound",
    "InvalidNonce",
    "PermissionDenied",
    "AccountNotEnabled",
    "AccountSuspended",
    "NotImplemented",
    "OperationFailed",
    "OperationRejected",
    "RequestTimeout",
    "MarginModeAlreadySet",
    "ManualInteractionNeeded",
    "UnsubscribeError",
    "ContractUnavailable",
    "MarketClosed",
    "ExchangeClosedByUser",
    "NullResponse",
    "InvalidProxySettings",
    "ChecksumError",
    "OnMaintenance",
    "BadSymbol",
    "NoChange",
    "CancelPending",
    "OrderNotCached",
    "OrderImmediatelyFillable",
    "OrderNotFillable",
    "DuplicateOrderId",
    "RestrictedLocation",
    "AddressPending",
    "BaseError",
];

/// The printer's `new X(..)` error-class test: a capitalised name with a known suffix.
pub fn error_class_name(name: &str) -> bool {
    const SUFFIXES: &[&str] = &[
        "Error",
        "Required",
        "Found",
        "Failed",
        "Rejected",
        "Available",
        "Exceeded",
        "Limit",
        "Pending",
        "Funds",
        "Address",
        "Order",
        "Cached",
        "Fillable",
        "Closed",
        "Maintenance",
        "Nonce",
        "Timeout",
        "Response",
        "Settings",
        "User",
        "Supported",
        "Implemented",
        "Denied",
        "Enabled",
        "Suspended",
        "Symbol",
        "Change",
        "Unavailable",
        "Proxy",
        "Set",
        "Needed",
    ];
    name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.chars().all(|c| c.is_ascii_alphabetic())
        && SUFFIXES
            .iter()
            .any(|s| name.len() > s.len() && name.ends_with(s))
}

/// Base methods taking `&mut self` (`promoteSelfMutMethods` seeds).
/// Sync methods CCXT always declares `&mut self` (rustTranspiler.ts 1348). The receiver is fixed
/// but the name does not promote callers.
pub fn forced_mut(name: &str) -> bool {
    matches!(
        name,
        "set_sandbox_mode"
            | "set_markets"
            | "set_markets_from_exchange"
            | "set_currencies"
            | "set_proxy"
            | "set_default_options"
            | "set_api_key"
            | "set_secret"
            | "init_throttler"
            | "after_construct"
            | "init_rest_rate_limiter"
            | "features_generator"
            | "create_networks_by_id_object"
            | "enable_demo_trading"
            | "clean_cache"
            | "clean_rest_data"
            | "clean_ws_data"
            | "features_mapper"
            | "load_accounts"
            | "load_options"
            | "on_jsonresponse"
            | "on_restresponse"
            | "on_resterror"
            | "number_to_string"
    )
}

pub fn mut_seed(name: &str) -> bool {
    matches!(
        name,
        "clean_cache"
            | "clean_unsubscription"
            | "watch"
            | "watch_multiple"
            | "un_watch"
            | "set_markets"
            | "load_markets"
            | "load_accounts"
            | "fetch_deposit_address"
            | "client"
            | "get_listen_key"
            | "spawn"
            | "delay"
            | "fetch_rest_order_book_safe"
    )
}

pub fn base_asyncs() -> std::collections::HashSet<String> {
    ASYNC.iter().map(|s| s.to_string()).collect()
}
