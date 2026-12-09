# CCXT v4.5.78 Rust: known bugs

These are bugs in CCXT's untyped Rust: the generated `rust/ccxt-base/src/exchanges/<ex>.rs` files,
the build (`build/rustTranspiler.ts` + ast-transpiler dccffcf `src/rustTranspiler.ts`) and the
hand-written runtime (`rust/ccxt-base/src/*.rs`). Lyrebird's Rust target matches v4.5.78 byte for
byte **except** where these bugs change behavior. In those places it prints the correct form, and
the output must still compile against CCXT's `ccxt-base`.

Status: **confirmed** means the bug was traced in the reference output or the runtime source.
**Plausible** means it was found by reading the code and has not been reproduced.

## Transpiler bugs (affect generated code)

1. **Ternaries evaluate both arms** (confirmed). `c ? a : b` prints as `ternary(c, a, b)`, a
   function call, so both `a` and `b` run before the choice is made. Guarded lookups therefore
   panic: `symbol === undefined ? undefined : this.market (symbol)` becomes
   `ternary(is_true(&is_equal(&symbol, &Value::Null)), Value::Null, self.market(symbol.clone()))`,
   which calls `market(Null)`. That call panics with `ArgumentsRequired`
   (`exchange_generated.rs:6776`). This happens 12 times in 5 files (binance, gate, …). Any
   ternary arm with a side effect also runs when it should not. 88 files use `ternary(`.
   Correct form: `if is_true(&c) { a } else { b }`.
2. **`Promise.all` runs in sequence** (confirmed). Every promise is `.await`ed where it is created
   (`vec![self.x(..).await, self.y(..).await]`), and `promise_all` returns its argument unchanged
   (`runtime.rs:619`). The requests run one after another instead of concurrently. If one fails, the
   later ones never start (in JS they are already in flight). This happens 79 times in 38 files
   (binance, bybit, okx, gate, kucoin, …). See "Concurrency" below.
3. **A `try` whose body contains `break` or `continue` loses its `catch`** (confirmed in the build
   source, `rewriteTryCatchAsync`, rustTranspiler.ts 3111-3113). The body is printed as a plain
   block, so an exception that should be caught propagates instead. The check looks for any
   `break`/`continue` in the body, even one inside a nested loop. The only sources that hit it are
   WS: `pro/binance.ts:1006`, `pro/woo.ts:278` (`fetchOrderBookSnapshot`). v4.5.78 ships no WS
   Rust files, so no shipped file is affected.
4. **`Value::Null` is appended after a final `return x;`** (confirmed). This is unreachable code. It
   is harmless but dead.
5. **`__for_first_N` uses a process-wide counter** (confirmed). The ast-transpiler counter is never
   reset, so a file's output depends on every file transpiled before it (alpaca starts at 212,
   zebpay at 1150). This is a build-determinism bug, not a runtime one: transpiling one file
   alone gives different names. Lyrebird numbers per file.
6. **The printer's `methodSignatures` map leaks between files** (confirmed in the build source,
   AT 386-396). A later file inherits an earlier file's arity for a method with the same name;
   `expandSliceForFixedAritySelfCalls` (2828) repairs the damage afterwards. Output again depends
   on build order.

## Concurrency

The async methods of the generated code take `&mut self`, so one exchange instance runs one call
at a time; the borrow checker enforces this. Together with bug 2, nothing in a generated exchange
runs concurrently. The runtime has shared state that can still go wrong:

7. **The WS spawn queue is `thread_local!`** (plausible). `SPAWN_QUEUE` (`exchange_stubs.rs:532`)
   holds `spawn`/`delay` work that the WS drive loop drains (`exchange.rs:1258`). A `delay` item
   waits across `.await` points. On tokio's default multi-thread runtime the drive-loop task can
   resume on another worker thread. The item then stays on the old thread's queue: it is late, or
   it is drained by a different exchange's drive loop on that thread, which runs it against the
   wrong instance. The runtime's own comment for `WS_DRIVEN_URLS` (`exchange.rs:50-54`) says it
   was moved to a task-local "so it survives task migration"; `SPAWN_QUEUE` was not.
8. **`WS_DRIVEN_URLS` is not cleaned up on panic** (confirmed in source). `exchange.rs:1230-1232`
   inserts the url, awaits `ws_drive_loop`, then removes it. Exceptions are panics, so if the
   loop panics and a caller catches it (`catch_unwind`), the url stays marked. A later nested watch
   on that url in the same task then returns the settled value or `Value::Null` instead of driving
   the socket. Fix: a drop guard.
9. **Global caches behind `std::sync::Mutex` + `.lock().unwrap()`** (plausible). `CACHE_STORE`,
   `BOOK_META`, `BOOK_CACHE` and `SIDE_STORE` (`value.rs:1099-1667`) are process-wide. A panic
   while one of them is locked (for example inside the `with_cache_cell` closure) poisons it, and
   every later `.lock().unwrap()` in the process panics. Their entries are also never removed, so
   memory grows with every cache or order book created.
