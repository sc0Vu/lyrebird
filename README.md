# Lyrebird

> The lyrebird reproduces any sound it hears. **Lyrebird** reproduces any language from one source.

**Lyrebird** is a native, embeddable **TypeScript → polyglot transpiler** — a ground-up
reimplementation of CCXT's `ast-transpiler` in Rust, compiled to WebAssembly so it runs
**entirely in the browser**. Paste a snippet or drop in a file, pick your targets, and get
Python, PHP, C#, Go and Java today — no server, no toolchain, no install.

**Try it:** [sc0vu.github.io/lyrebird](https://sc0vu.github.io/lyrebird/). The "CCXT module"
toggle resolves CCXT base-class methods (`this.loadMarkets ()` → `self.load_markets()`) and
emits CCXT's module header, like `lyrebirdc --ccxt --base`.

- **Package / CLI name:** `lyrebirdc` ("Lyrebird Compiler", in the spirit of `swc`/`oxc`)
- **Brand / repo:** Lyrebird

## Why

CCXT maintains one TypeScript source and transpiles it to seven languages. Its current
transpiler runs on the **TypeScript compiler** (a type-checked `Program`) — Node-only, heavy,
server-side. Lyrebird rebuilds that idea natively, around three principles:

- **Parser, not a compiler.** A Rust front-end that *parses only* (OXC/SWC) over a restricted TS
  subset — no type-checker, which is the stage that dominates CCXT's cost — plus Rust emitters,
  with no Node runtime in the loop.
- **Runs anywhere, including the browser.** The engine is a pure, I/O-free core that compiles to
  WASM, so the *same* code powers a CLI, a library, and a **zero-backend** web playground.
  Transpiling is pure computation — Lyrebird never *executes* the input — so it is safe to run
  fully client-side. (Contrast the CCXT playground, which needs a sandboxed server + egress
  allowlist to *run* code; Lyrebird needs none, because it only *reads* code.)
- **One source of truth.** A single `transpile()` core; the CLI, the library, and the WASM
  bindings are thin shells over it.

## What it does

- Transpiles a **restricted, CCXT-style TypeScript subset** to multiple targets from one parse.
- Two entry modes, like the old tool: **paste code** or **transpile from a file**.
- Emits **precise diagnostics** (line/column + reason) when a construct is outside the supported
  subset — it fails loudly rather than emitting subtly-wrong code.

## Targets

Python, PHP, C#, Go and Java today: byte-identical to CCXT's generated code on 100 of 105
exchanges (Python), 104 of 105 (sync PHP), 103 of 104 (untyped C#, CCXT v4.5.78), 102 of 104
(untyped Go, CCXT v4.5.78) and 103 of 104 (untyped Java, CCXT v4.5.78); the rest are places where
CCXT emits wrong code (see `docs/subset.md`). Rust on the roadmap. Each target is an **independent
emitter** — adding or fixing one never touches the others.

## Quickstart

CLI:
```sh
lyrebirdc transpile exchange.ts --target python --out exchange.py
lyrebirdc transpile exchange.ts --target python --out-dir ./build
lyrebirdc transpile exchange.ts --target python --ccxt --base Exchange.ts   # CCXT module
scripts/conformance.sh python ~/ccxt bitopro kraken    # diff against CCXT's published Python (or php)
lyrebirdc check exchange.ts            # parse + subset-validate only, no output
```

Library (Rust):
```rust
use lyrebird_core::{transpile, Target};

let result = transpile(&ts_source, Target::Python);
match result {
    Ok(out)  => println!("{}", out.code),
    Err(diags) => eprint!("{diags}"),   // line/column diagnostics
}
```

Browser: open the playground, paste or upload a `.ts` file, tick the targets you want, and the
output appears instantly — every byte of it computed locally in WASM.

## Repository layout

```
lyrebird/
├── crates/
│   ├── lyrebird-core/   # the engine: parse → lower → IR → emit. Pure, no I/O.
│   ├── lyrebird-cli/    # the `lyrebirdc` binary. All filesystem I/O lives here.
│   └── lyrebird-wasm/   # wasm-bindgen bindings over lyrebird-core.
├── web/                 # the browser playground (Vite + Monaco), loads lyrebird-wasm.
├── fixtures/            # golden files: input.ts + expected output per target.
└── docs/                # architecture.md (design), subset.md (accepted TS).
```

## Status

Python, PHP, C#, Go and Java targets: byte-identical to CCXT's generated code on 100/105,
104/105, 103/104, 102/104 and 103/104 exchanges (the rest are CCXT bugs or stale CCXT output; see
[`docs/subset.md`](docs/subset.md#ccxt-conformance)). All 104 C# files compile in CCXT's `cs/ccxt`
project; all 104 Go files are gofmt-clean, with no `gofmt` run: Lyrebird lays out gofmt's
alignment itself.
CLI, golden fixtures, WASM bindings and a static playground deployed to GitHub Pages. See [`docs/subset.md`](docs/subset.md) for exactly
what is accepted, [`docs/architecture.md`](docs/architecture.md) for the design, and
[`CLAUDE.md`](CLAUDE.md) for contributor and AI-agent guidance.

## Development

```sh
cargo fmt --all && cargo clippy --workspace -- -D warnings
cargo test --workspace                     # golden fixtures in fixtures/
cargo run -p lyrebird-cli -- transpile fixtures/basic/input.ts --target python

# playground
wasm-pack build crates/lyrebird-wasm --target web --out-dir ../../web/pkg
cd web && pnpm install && pnpm dev
```

## License

MIT (recommended, to match CCXT's permissive posture) — TBD.
