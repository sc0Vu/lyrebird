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
   WS: `pro/binance.ts:1006`, `pro/woo.ts:278` (`fetchOrderBookSnapshot`), and v4.5.78 ships
   them (`rust/ccxt-pro/src/pro/binance.rs`, `woo.rs`). In both, the `continue` sits in a `for`
   loop inside the `try`, so the closure form is correct. Lyrebird keeps the `catch`
   (`fixtures/ccxt-ws-try-loop`). A loop exit that leaves the `try` is a diagnostic for every
   target (`fixtures/unsupported-try-break`).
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

7. **`let x = a[k];` is printed twice** (confirmed in the build source, `writeBackIndexedMutations`,
   rustTranspiler.ts 370-410). When the bound local is not mutated on the next lines, the pass
   pushes the line inside its `if` and again after it. The second copy shadows the first. It is
   harmless but appears about 750 times in nested blocks. Lyrebird prints the line once.

8. **A `try` that can `return` returns `Null` when its body falls through** (confirmed,
   `rewriteTryCatchAsync`, rustTranspiler.ts 3021). The `Ok` arm reads
   `if !matches!(__try_ok, Value::Null) { return __try_ok; } return Value::Null;`, so the code
   after the `try` never runs. `whitebit.fetchOrder` returns `Null` instead of searching executed
   orders or throwing `OrderNotFound` when the order is not open. Lyrebird drops the second
   `return`.

9. **Element writes into a field are lost in `&self` methods** (confirmed; forced by `ccxt-base`).
   `this.options[k] = v` does not promote the receiver to `&mut self`, so it prints
   `add_element_to_object(&mut self.options.clone(), ..)` and writes into a temporary. There are 15
   sites in 8 files: aster, derive, dydx, grvt, htx, kraken, lbank and lighter. Examples are
   cached wallet addresses and `requestId` counters. `DerivedExchange::sign` takes `&self`, so `sign`
   and every method it calls cannot take `&mut self`. A real fix needs interior mutability
   (for example, `options` behind a `RefCell`) in `ccxt-base`. Lyrebird matches CCXT here
   because the output must compile.

10. **Nested element writes into a field go through an unsound cast** (confirmed; forced by
    `ccxt-base`). `this.options[a][b] = v` in a `&self` method prints
    `get_value_mut(unsafe { crate::runtime::coerce_value_to_mut(&self.options) }, ..)`
    (`rewriteSelfFieldMutCloneCast`, rustTranspiler.ts 4335). This writes through a shared
    reference, which is undefined behaviour in Rust. It appears 12 times in 4 files (htx, hyperliquid, kraken,
    lighter). Lyrebird matches CCXT for the reason given in 9.

11. **Text regexes rewrite comments and string literals** (confirmed). Several passes run over
    the whole file, comments and strings included. In htx, the `withdraw()` error message
    `"exchange.loadMarkets(true)"` becomes `"exchange.load_markets(&..."`, which changes a
    user-visible string. Comments change too: `throw new ExchangeError (` becomes
    `throw new crate::exchange_errors::exchange_error (` (bitget, htx), `self.urlencode({..})`
    gains `, &[]` (bitmex), and `DECIMAL_PLACES` becomes
    `Value::Int(crate::runtime::DECIMAL_PLACES)` in a JSDoc (hyperliquid). Lyrebird leaves
    comments and strings as written. These 14 lines are the only conformance differences left.

## Concurrency

The async methods of the generated code take `&mut self`, so one exchange instance runs one call
at a time; the borrow checker enforces this. Together with bug 2, nothing in a generated exchange
runs concurrently. The runtime has shared state that can still go wrong:

12. **The WS spawn queue is `thread_local!`** (plausible). `SPAWN_QUEUE` (`exchange_stubs.rs:532`)
   holds `spawn`/`delay` work that the WS drive loop drains (`exchange.rs:1258`). A `delay` item
   waits across `.await` points. On tokio's default multi-thread runtime the drive-loop task can
   resume on another worker thread. The item then stays on the old thread's queue: it is late, or
   it is drained by a different exchange's drive loop on that thread, which runs it against the
   wrong instance. The runtime's own comment for `WS_DRIVEN_URLS` (`exchange.rs:50-54`) says it
   was moved to a task-local "so it survives task migration"; `SPAWN_QUEUE` was not.
13. **`WS_DRIVEN_URLS` is not cleaned up on panic** (confirmed in source). `exchange.rs:1230-1232`
   inserts the url, awaits `ws_drive_loop`, then removes it. Exceptions are panics, so if the
   loop panics and a caller catches it (`catch_unwind`), the url stays marked. A later nested watch
   on that url in the same task then returns the settled value or `Value::Null` instead of driving
   the socket. Fix: a drop guard.
14. **Global caches behind `std::sync::Mutex` + `.lock().unwrap()`** (plausible). `CACHE_STORE`,
   `BOOK_META`, `BOOK_CACHE` and `SIDE_STORE` (`value.rs:1099-1667`) are process-wide. A panic
   while one of them is locked (for example inside the `with_cache_cell` closure) poisons it, and
   every later `.lock().unwrap()` in the process panics. Their entries are also never removed, so
   memory grows with every cache or order book created.
