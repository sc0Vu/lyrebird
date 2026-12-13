A `try` whose body has `continue` inside a nested loop (docs/ccxt-rust-bugs.md, item 3).
`input.ts` holds woo's `fetchOrderBookSnapshot` and `handleOrderBookMessage`, copied unchanged from
CCXT v4.5.78 `ts/src/pro/woo.ts` (https://github.com/ccxt/ccxt, MIT License, Copyright (c) 2017
Igor Kroitor). It reuses the `ccxt-ws-bitopro` scaffolding (`base.ts`, `parent.ts`), so the class
is `bitopro`.

The methods in `python.py`, `php.php`, `csharp.cs`, `go.go` and `java.java` match CCXT's generated
`pro/woo` files; only the class name differs. `rust.rs` differs from CCXT's `woo.rs` in three ways:

- Bug 3: the `try` keeps its `catch_unwind` and `catch` arm. The `continue` targets a loop inside
  the closure, so CCXT's plain block was never needed.
- Bug 5: `__for_first_N` is numbered per file.
- Bug 7: `let messageItem` is printed once.

A loop exit that leaves the `try` is rejected for every target (see `unsupported-try-break`).
