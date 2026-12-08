//! wasm-bindgen bindings. Stateless; no I/O.

use lyrebird_core::{Options, Target};
use wasm_bindgen::prelude::*;

/// Transpile `source` to `target` (e.g. "python"). With `ccxt`, emit a CCXT exchange module and
/// resolve base-class methods from `base` (a base-class source, e.g. CCXT's `Exchange.ts`).
/// Throws rendered diagnostics on failure.
#[wasm_bindgen]
pub fn transpile(source: &str, target: &str, ccxt: bool, base: &str) -> Result<String, JsError> {
    let target = Target::from_name(target)
        .ok_or_else(|| JsError::new(&format!("unknown target `{target}`")))?;
    let base_methods = if base.is_empty() {
        Vec::new()
    } else {
        lyrebird_core::base_methods(base).map_err(|d| JsError::new(&format!("base class: {d}")))?
    };
    let options = Options { base_methods, ccxt };
    lyrebird_core::transpile_with(source, &[target], &options)
        .map(|mut v| v.remove(0).code)
        .map_err(|d| JsError::new(&d.to_string()))
}

/// Supported target names.
#[wasm_bindgen]
pub fn targets() -> Vec<String> {
    Target::ALL.iter().map(|t| t.name().to_string()).collect()
}
