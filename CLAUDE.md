# Lyrebird

Lyrebird is a native TypeScript → polyglot transpiler: it parses a **restricted, CCXT-style
TypeScript subset** and emits Python, PHP, C#, Go, Java (Rust on the roadmap). The engine is
Rust, compiled to WASM so it also runs in the browser. Read this before editing.

Targets are **not** equal effort. Python/PHP are close to TS and mostly syntactic. Go and Rust
are the hard ones — in CCXT they are 13–15k-line semantic layers (error returns, channels/async,
nil, ownership). Build Python first; treat each hard target as its own project.

## The one rule that shapes everything

**The engine (`lyrebird-core`) is pure: it takes a string of source in, returns strings +
diagnostics out, and touches nothing else.** No filesystem, no network, no clock, no
environment, no `println!`. This is not a style preference — it is what lets the same engine
compile to WASM and run client-side. All I/O (reading files, writing output, flags, stdout)
lives in `lyrebird-cli`; all browser glue lives in `lyrebird-wasm`. If you reach for
`std::fs`, `std::env`, `std::time`, or `print*!` inside `lyrebird-core`, stop — you're in the
wrong crate.

## Ground rules

- **Never invent transpile output.** A target emitter's output must match a real target-language
  behavior and a golden fixture. When unsure what a construct should become, check CCXT's
  generated code for that construct and match it; do not guess syntax.
- **Fail loud, never fuzzy.** If a TS construct is outside the supported subset, emit a
  `Diagnostic` with line/column and a clear reason. Never silently emit approximate or
  partial code — a wrong transpile is worse than a refused one.
- **Never regex over emitted text.** This is the single rule that separates Lyrebird from CCXT,
  whose transpiler is ~400 regexes rewriting already-generated source per hard language. (This is
  a correctness and maintainability choice — *not* a speed claim; Lyrebird's perf edge is the
  parser-only front-end below, not this.) All
  semantic correction (nil handling, error returns, async→goroutine, …) happens as a **structured
  pass over the IR, before emission**. If you find yourself wanting to `.replace()` a regex over
  an emitter's output string, stop — that logic belongs in an IR pass. Emitters write syntax from
  a fully-corrected IR and do no post-processing.
- **One emitter per target, fully independent.** Adding or changing the Python emitter must not
  touch PHP, C#, or Go. Shared logic lives in the IR/lowering layer, not copied across emitters.
- **Parser only — never add a type-checker.** TypeScript parsing is `oxc_parser`'s job (SWC is the
  swappable alternative, behind a trait). Parse + lower **once** per source, then fan out to every
  target off one IR. Critically, Lyrebird uses a parser with **no TS `Program` and no type
  resolution** — that's what the restricted subset buys, and it's Lyrebird's main perf edge over
  CCXT, which runs the full TypeScript compiler. If you reach for type info to disambiguate a
  construct, the fix is a tighter subset + a diagnostic, not a type-checker. Lyrebird's value is
  the IR, the passes, the emitters, and the runtime mapping — not a TS front-end.

## Where code lives

- `crates/lyrebird-core/` — the engine. Public surface is small: `transpile(source, Target) ->
  Result<Output, Diagnostics>` and the `Target` enum. Internals:
  - `parse/` — drive `oxc` (or `swc`) to a TS AST, then **lower** it to Lyrebird's IR. Subset
    validation happens here: anything the lowering can't represent becomes a diagnostic, not a panic.
  - `ir/` — the language-neutral intermediate representation + passes over it. The IR models
    exactly the constructs the CCXT subset uses (classes, methods, control flow, expressions,
    async/await, the known runtime calls) — nothing more. Shared transforms run here once for all
    targets; **per-target semantic passes** (e.g. `passes/go.rs`: error-return lowering, nil
    rewrite, async→goroutine) run here too, before emission — this is where CCXT's regex fix-up
    layer is reborn as typed transforms, and where most of the hard work lives.
  - `emit/` — one file per target (`python.rs`, `php.rs`, `csharp.rs`, `go.rs`). Each walks the
    IR and produces target source. Syntax only.
  - `runtime/` — the **runtime/builtin mapping tables**: how a CCXT helper or TS builtin maps to
    each target's equivalent (e.g. `this.safeString(…)` → the per-language helper). This is the
    semantic half of a transpile and where most real work and bugs live. Keep it in tables, not
    scattered through emitters.
  - `diagnostics.rs` — the `Diagnostic` type (severity, span, message) and rendering.
- `crates/lyrebird-cli/` — the `lyrebirdc` binary (clap). Handles paths, reading `.ts`, writing
  output, `--target`/`--out`/`--out-dir`, and the `check` subcommand. **Business logic stays in
  core**; the CLI only does I/O and argument plumbing.
- `crates/lyrebird-wasm/` — `wasm-bindgen` bindings. Exposes `transpile(source, target)` to JS
  and nothing stateful. No `std::fs` reaches here either.
- `web/` — the playground (Vite + Monaco + the wasm package). Paste-or-upload input, target
  checkboxes, output panes, diagnostics. All computation is in WASM; the page is static.
- `fixtures/` — golden corpus: `fixtures/<case>/input.ts` + `fixtures/<case>/expected/<target>.<ext>`.
- `docs/architecture.md` — the design and its rationale.

## Build / run / test

- Build everything: `cargo build --workspace`.
- CLI: `cargo run -p lyrebird-cli -- transpile fixtures/basic/input.ts --target python`.
- WASM: `wasm-pack build crates/lyrebird-wasm --target web` (output consumed by `web/`).
- Web dev: `cd web && pnpm install && pnpm dev`.
- Tests: `cargo test --workspace`.
- Lint/format before every change: `cargo fmt --all && cargo clippy --workspace -- -D warnings`.

## Testing: golden files are the backbone

- Every supported construct and every target gets a **golden fixture**: `input.ts` → expected
  output per target. Tests transpile the input and assert byte-equality against `expected/`.
- To add or change behavior, add/adjust the fixture **first**, watch it fail, then make the
  emitter produce it. Never hand-edit an `expected/` file to match buggy output.
- **Conformance (stretch):** treat CCXT's own generated code as a corpus — transpile CCXT's TS
  and diff against CCXT's published Python/PHP/etc. Parity with CCXT is the real bar.
- Do not write trivial unit tests for emitter internals; test through `transpile()` against
  fixtures. One focused regression fixture per bug is right.

## Adding a new target language

1. Add a variant to the `Target` enum (core) and parse it in the CLI's `--target`.
2. Create `emit/<lang>.rs` implementing the emitter over the IR. Syntax only — no new IR.
3. Fill `runtime/<lang>.rs` mapping tables for builtins/helpers the subset uses.
4. Add `expected/<lang>.<ext>` to **every** existing fixture; make them pass.
5. Document the target's runtime-base expectations in `docs/architecture.md`.
Never fork the IR or add target-specific nodes to it — if the IR can't express something, that's
an IR/lowering change shared by all targets, decided deliberately.

## The supported TypeScript subset

Lyrebird transpiles the **constrained** TS style CCXT is written in, not arbitrary TypeScript
(general TS→X is intractable). The subset is a first-class spec: classes + methods, a fixed set
of control-flow and expression forms, async/await, and a known runtime-helper vocabulary.
Anything else is a diagnostic. When extending the subset, extend the IR, the lowering, the
diagnostics, and **all** emitters together — a construct supported by only some targets is a bug.

## Taste

- Keep `lyrebird-core` dependency-light and WASM-clean: no crate that pulls in `std::fs`,
  threads, or a runtime. Check a dependency compiles to `wasm32-unknown-unknown` before adding it.
- Emitters are string-builders over the IR; keep them boring and readable. If an emitter needs
  cleverness, the cleverness probably belongs in a shared IR pass instead.
- Short comments. If a function needs a paragraph to explain, simplify it.
- Diagnostics describe the failure state ("unsupported: labeled break at 12:4"), not wishes.

## Don'ts

- Don't put I/O, env, time, or printing in `lyrebird-core` / `lyrebird-wasm`.
- Don't emit code you can't back with a golden fixture.
- Don't special-case one target inside the IR.
- Don't add backward-compat shims or dual paths unless asked.
- Don't start the web dev server or run `wasm-pack` builds unless the task needs it.
