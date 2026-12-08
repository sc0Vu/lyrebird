# Lyrebird — Architecture

## Goal

Rebuild CCXT's `ast-transpiler` as a **native, embeddable engine** that turns one
restricted-TypeScript source into many target languages, and that runs **in the browser** with
no server.

This document is grounded in a direct read of CCXT's real transpiler (`build/*.ts`), not an
idealized model — because the real thing is very different from "AST → target."

## What CCXT actually does (the reality we're improving on)

The generic engine is tiny: `ast-transpiler-worker.ts` is ~42 lines wrapping the `ast-transpiler`
npm package, which does a plain TS-AST → target-syntax walk. **That is ~20% of the work.**

The other ~80% is a per-language **fix-up layer**, and it is enormous and regex-based:

| File | Lines | Nature |
|---|---|---|
| `goTranspiler.ts` | 15,245 | **406 regex/string ops vs 126 AST ops** |
| `csharpTranspiler.ts` | 13,089 | per-language patches |
| `rustTranspiler.ts` | 13,034 | per-language patches |
| `javaTranspiler.ts` | 11,197 | per-language patches |

These files are hundreds of named passes (`goNativeNilCompares`, `goChan`, `GoMakeErrorFile`,
`goNativeAwaitConversion`, …) that **run regexes over already-emitted target source** to repair
semantics the generic walk can't express: Go's error returns, channels/goroutines (async), nil
semantics, slicing, pointer-vs-value. The passes look like
`fn.replace(new RegExp('... == nil', 'g'), …)` — text surgery on generated code.

The consequence that defines Lyrebird's opportunity:

- **It's brittle and hard to change.** Correctness lives in hundreds of interacting regexes over
  generated text (escaping, lookahead/lookbehind, edge cases) — 15k lines of that per hard
  language. Each pass is an O(text) regex scan with backtracking, but note: this has **not** been
  shown to dominate runtime (the TS type-checker almost certainly costs more), so the solid
  complaint is maintainability, not speed. On performance CCXT is more optimized than it looks: it
  parses each source once and fans out to all languages (`transpileDifferentLanguages`), caches the
  TS `Program`, and skips unchanged exchanges by mtime. See *Compiler performance* for what that
  leaves as a real edge.

One part CCXT *does* do cleanly, and it's the tell: **types use a real language-neutral IR.**
`typesIR.ts` extracts a neutral IR from `ts/src/base/types.ts`, and `typeEmitters/*.ts` turn it
into each language. They proved the clean model works — they just never applied it to code.

## Lyrebird's thesis

Two **separate** bets, kept apart because they pay off for different reasons — conflating them (as
an earlier draft did) leads to claiming speed the redesign doesn't deliver:

- **Correctness / maintainability:** move every semantic correction from "regex over emitted text
  (after)" to "typed transform over a shared IR (before emission)." CCXT's hard targets are ~400
  regexes rewriting generated source; Lyrebird expresses the same semantics as testable IR passes.
  This is *not* a performance claim.
- **Performance:** run **no type-checker.** CCXT's front-end is the TypeScript compiler (a
  type-checked `Program` — the stage it caches precisely because it's expensive). Lyrebird's
  front-end is a parser only (OXC/SWC) over a restricted subset, skipping semantic analysis
  entirely. That is the real speed lever.

```
          ┌──────────────── lyrebird-core (pure, no I/O, WASM-safe) ─────────────────┐
source.ts │  ┌───────┐   ┌───────────┐   ┌────┐   ┌───────────────┐   ┌───────────┐  │ target source
────────▶ │  │ parse │──▶│ lower +   │──▶│ IR │──▶│ per-target    │──▶│ emit      │  │ ────────────▶
          │  │ (oxc) │   │ validate  │   │    │   │ IR passes     │   │ (syntax)  │  │  + diagnostics
          │  └───────┘   └───────────┘   └────┘   └───────────────┘   └───────────┘  │
          └──────────────────────────────────────────────────────────────────────────┘
             parse ONCE ─────────────────�‣ shared ‣──────┐
                                                          └─▶ fan out to all targets off one IR
```

### 1. Parse — parser only, no type-checker
`oxc_parser` (fastest, arena-based) or `swc_ecma_parser`, behind a trait so they're swappable.
Parse + lower **once per source**, then fan out to every target off one IR. (CCXT already parses
once and fans out, and caches its TS `Program` — so parse-count is *not* an edge over it.) The edge
is that Lyrebird builds **no `Program` and resolves no types**: it runs a parser over a restricted
subset and skips TypeScript's most expensive stage. This is only safe because the subset is
constrained and anything ambiguous fails loud rather than guessing.

### 2. Lower + validate — the subset gate
SWC/OXC AST → Lyrebird IR. This is where **supported-subset validation** happens (Lyrebird
transpiles CCXT's *constrained* TS style, not arbitrary TS). Anything unrepresentable becomes a
`Diagnostic` with a span — never a panic, never silent.

### 3. IR — one neutral shape
A minimal language-neutral tree for exactly the constructs the CCXT subset uses. Shared transforms
(number handling, common desugaring) run **once** here for all targets.

### 4. Per-target IR passes — the 80%, done right
This is where CCXT's 15k-line regex pile goes — **reborn as structured IR transforms.** "Go
error-return lowering," "await→goroutine," "nil-compare rewrite" become typed passes over the IR
that run *before* any text exists, not regexes over emitted Go. Each pass is a tree traversal with
cheap interned-symbol comparisons, testable in isolation. This is the hard part of the project and
the real differentiator.

### 5. Emit — syntax only
One emitter per target walks the fully-transformed IR and writes syntax. Because the semantics
were already fixed in the IR, emitters stay thin and need **no post-processing regex pass.** This
is the structural inversion of CCXT.

## Drivers: one core, three front doors

`pub fn transpile(source: &str, target: Target) -> Result<Output, Diagnostics>` is the whole core.
- **`lyrebird-cli` (`lyrebirdc`)** — the only crate with filesystem I/O.
- **`lyrebird-wasm`** — `wasm-bindgen` bindings; stateless, no I/O.
- **`web/`** — the static, zero-backend playground (Monaco paste + file upload). Transpiling is a
  pure read, so it runs fully client-side — no sandbox/server (unlike the CCXT *playground*, which
  must *run* code).

The pure, I/O-free core is the one constraint that makes the WASM/browser path free; every
`lyrebird-core` dependency is checked against `wasm32-unknown-unknown` before it's added.

## Compiler performance — what is and isn't a real edge

Measured against what CCXT actually does, not a strawman. CCXT's transpiler is more optimized than
a first read suggests, so be honest about which wins are real and which are parity.

**Already done by CCXT — parity, not an advantage:**
- *Parse once, fan out.* The `ast-transpiler` library takes one source and emits all languages in
  a single `transpileDifferentLanguages` call, and caches the TS `Program` across files. Lyrebird
  does the same; it does not beat CCXT here.
- *Incremental build cache.* `transpile.ts` already skips unchanged exchanges by mtime
  (*"N unchanged exchange(s) skipped, pass --force"*). Lyrebird should match this — a content hash
  keyed on `(source, target, engine_version)` is marginally more robust than mtime — but it's
  table stakes, not a differentiator.

**The real performance lever:**
1. **No type-checker.** CCXT's front-end is the TypeScript compiler — a type-checked `Program`,
   the single most expensive stage of a TS front-end (and the reason CCXT bothers to cache it).
   Lyrebird builds no Program and resolves no types; it parses a restricted subset and lowers.
   This is a different order of saving from parse-count tricks, and the headline reason Lyrebird
   can be faster. It is only safe because of the restricted-subset + fail-loud design.
2. **Native Rust vs Node.** Constant-factor throughput on parse + traverse + emit, no V8 warmup,
   no GC pauses. Real but unglamorous.

**Compiler-craft — worth doing, modest, and unproven until benchmarked:**
3. **Parser = OXC.** Fastest TS parser, arena-based; parse cost compounds across 100+ files.
   Swappable with SWC behind a trait; benchmark both on CCXT's corpus before committing.
4. **Arena allocation + symbol interning** (bumpalo): fewer allocations, better cache locality,
   integer symbol compares in the semantic passes instead of string compares.
5. **Parallelism (native).** The exchange × target matrix is embarrassingly parallel; `rayon`
   saturates cores. (WASM is single-threaded, but playground inputs are tiny, so it's moot there.)
6. **WASM binary size = playground load time.** In the browser the bottleneck is WASM
   download/instantiate, not transpile speed. Build with `opt-level="z"`, LTO, `strip`,
   `wasm-opt -Oz`; debounce input and transpile only the selected targets on demand.
7. **Emit into one pre-sized buffer**; avoid `format!` in hot loops. Minor, free.

**Explicitly not a speed claim:** moving CCXT's ~400 regex fix-ups into IR passes (the thesis) is a
**correctness and maintainability** win, not a demonstrated performance one. The regexes may well
be cheap next to the type-checker; don't justify the redesign on speed it hasn't shown. Benchmark
before claiming otherwise.

## Testing strategy

- **Golden files are the backbone:** `fixtures/<case>/input.ts` + `expected/<target>.<ext>`,
  asserted byte-equal. New behavior starts as a failing fixture.
- **Diagnostics are tested** — unsupported input must yield the expected span + message.
- **CCXT conformance is the real bar:** transpile CCXT's own TS and diff against its published
  Python/PHP/C#/Go. Matching CCXT makes Lyrebird a drop-in and turns correctness into a measurable
  diff.

## Key decisions

| Decision | Why | Alternative |
|---|---|---|
| **Rust** engine | Smallest/fastest WASM, arena-friendly, suits AST work | **Go** — heavier WASM (GC), weaker browser story; deferred |
| **OXC** parser (SWC swappable) | Fastest, arena-based; parse cost compounds | SWC — proven, slightly slower; behind a trait either way |
| **No type-checker** (parser-only front-end) | Skips TS's most expensive stage — the real perf lever | CCXT runs the full TS compiler `Program` |
| **Structured IR passes** for semantics | Correct + testable; replaces 50k lines of regex fix-ups | CCXT's regex-over-emitted-text — brittle, hard to maintain |
| **Shared IR** | Tames N×M; shared transforms run once for all targets | Duplicated per-target logic |
| **Pure, I/O-free core** | Makes browser/WASM free | Node-hosted transpiler — can't run client-side |
| **Restricted subset, fail loud** | General TS→X is intractable | Best-effort — subtly-wrong output, worst outcome |

## Roadmap (reordered for reality)

Targets are **not** equal effort. Python/PHP are dynamically typed and close to TS (easy); **Go
and Rust are 13–15k-line semantic projects** (errors, channels, nil, ownership). So:

1. **M0 — vertical slice:** OXC parse → minimal IR → **Python** emitter → CLI + one golden fixture.
   *Done.*
2. **M1 — WASM + playground:** `lyrebird-wasm` + static web shell (paste/upload, Python output).
   *Done; live at https://sc0vu.github.io/lyrebird/.*
3. **M2 — easy target + pass framework:** PHP emitter; establish the per-target IR-pass system and
   the shared runtime-mapping tables; fixtures per target. *Done: sync PHP; CCXT text rules shared
   by Python and PHP live in `runtime/mod.rs`; PHP needs no IR passes yet.*
4. **M3 — the hard targets:** Go, then Rust — each a major semantic-pass effort. C# between.
   *C#, Go and Java (untyped, as CCXT v4.5.78) done.*
5. **M4 — CCXT conformance:** run against CCXT's TS corpus; close diffs until parity. *Python
   100/105 and PHP 104/105 byte-identical (CCXT 05347d9), untyped C# 103/104, Go 102/104 and Java 103/104 (CCXT v4.5.78); the
   rest are CCXT bugs (see `docs/subset.md`).* Run early for each target, not only at the end.
6. **M5 — perf + polish:** incremental cache, rayon parallel build, WASM size pass.

## Honest scope note

The value in CCXT's transpiler is ~50,000 lines of accumulated per-language correctness. The
parser + IR + Python emitter (M0/M1) is a weekend; **matching CCXT's Go/Rust output is the
multi-month reality.** Lyrebird's bet is that re-expressing that correctness as structured IR
passes — instead of inheriting CCXT's regex sprawl — is a cleaner, more testable artifact. The
speed, separately, comes from the parser-only front-end (no type-checker), not from the pass
redesign.

## Target runtime bases

Lyrebird emits exchange modules; the base classes they extend are CCXT's, not Lyrebird's.

- **Python** (`--target python --ccxt`): async module like `python/ccxt/async_support/<ex>.py`.
  Needs `ccxt.async_support.base.exchange.Exchange`, `ccxt.abstract.<ex>.ImplicitAPI`,
  `ccxt.base.errors`, `ccxt.base.types`, `ccxt.base.precise.Precise`.
- **PHP** (`--target php --ccxt`): sync module like `php/<ex>.php`, `namespace ccxt`. Needs
  `ccxt\abstract\<ex>` (extends `ccxt\Exchange`), the `ccxt\<Error>` classes and `ccxt\Precise`.
  `await` is dropped; `Promise.all ([...])` becomes the plain array. Async PHP (`php/async/`) is
  not emitted.

- **C# typed** (`--target csharp --ccxt --typed`, in progress): CCXT master's typed C#. An override
  copies its base method's typed signature (`runtime/csharp_typed_tables.rs`, generated from a typed
  CCXT's `cs/ccxt/base/*.cs` by `scripts/gen-csharp-typed-tables.py <ccxt-checkout>`); other methods
  are typed from their TS annotations when every one maps. A local initialized by a method call
  (`this.safeString(...)`, or an own method) takes that method's C# return type (`BASE_RETURNS`);
  one declared empty takes the type all its assignments agree on. Other bodies are untyped. CCXT master
  types much of the rest through the TS checker, which Lyrebird does not have.
- **C#** (`--target csharp --ccxt`): untyped module like CCXT v4.5.78's
  `cs/ccxt/exchanges/<ex>.cs`, `namespace ccxt`, `public partial class <ex> : <base>`. Needs CCXT's
  C# `Exchange` partial class and its helpers (`isTrue`, `isEqual`, `add`, `getValue`,
  `callDynamically`, `throwDynamicException`, ...) and the `ccxt.BaseExchange.To*`/`From*` typed-core
  converters. Typed cores, narrowed core arguments and local types come from CCXT's own tables
  (`runtime/csharp_tables.rs`, generated by `scripts/gen-csharp-tables.py <ccxt-checkout>`).
  `--base` also supplies the base methods' parameter lists: an override whose first parameter is
  untyped takes the base's list, as CCXT does.
- **Go** (`--target go --ccxt`): untyped module like CCXT v4.5.78's `go/v4/<ex>.go`,
  `package ccxt`, `type <Ex>Core struct { Exchange }` (or the parent exchange's core) with
  `New<Ex>Core` and `Init`. Needs CCXT's Go `Exchange` and its helpers (`IsTrue`, `IsEqual`, `Add`,
  `GetValue`, `GetArg`, `AddElementToObject`, `AppendToArray`, `PanicOnError`,
  `ReturnPanicError`, `ThrowDynamicException`, `CallDynamically`, ...). Every async method is a
  trampoline returning `<-chan any` plus a `<name>Body` goroutine that sends on `ch`; `await`
  becomes `(<-x)` followed by `PanicOnError`; try/catch is a `recover` closure. The `retRes<line><col>`
  temporaries are named after the TypeScript position of the `await`. The emitter lays out
  gofmt's indentation and alignment itself (`emit/go.rs` ports gofmt's tabwriter and its key
  alignment heuristic), so no `gofmt` run is needed.
- **Java** (`--target java --ccxt`): untyped class like CCXT v4.5.78's
  `java/.../exchanges/<Ex>Core.java`: `public class <Ex>Core extends <Ex>Api` in package
  `io.github.ccxt.exchanges`, every value an `Object` handled by `io.github.ccxt.Helpers`
  (`isTrue`, `isEqual`, `add`, `GetValue`, `getArg`, `addElementToObject`, ...). Async methods
  return `CompletableFuture<Object>` from a `supplyAsync` lambda; `await` is `(x).join()`. Object
  literals are double-brace `HashMap`s, so locals they capture must be effectively final: the
  emitter ports the printer's capture analysis (`final Object finalX = x;`, versioned per
  reassignment, `<Ex>Core.this` inside literals) and CCXT's `String` narrowing of `safeString*`
  locals. Zero-argument calls of the typed wrapper's methods go to `<name>Async()`.

Without `--ccxt`, each target emits the class alone, extending the source's base name.

## Open questions

- **Runtime base per target:** hand-maintain, or transpile CCXT's base classes with Lyrebird too?
- **Subset spec:** derive mechanically from CCXT's source, or maintain as a living hand-written spec?
- **Pass IR granularity:** how low does the IR go before Go/Rust passes become tractable without a
  full type system? (The crux of whether the structured-pass bet pays off.)
