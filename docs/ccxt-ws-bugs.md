# CCXT WS (`pro/`): known differences

Lyrebird matches CCXT's generated WS exchanges byte for byte, except in the places below. In each
of them CCXT's output is wrong, so Lyrebird prints the correct form instead.

References:
- Python and PHP: `../ccxt2` master (`python/ccxt/pro`, `php/pro`).
- C#, Go, Java, Rust: CCXT v4.5.78 (`cs/ccxt/exchanges/pro`, `go/v4/pro`, `java/.../exchanges/pro`, `rust/ccxt-pro/src/pro`).

1. **PHP kucoin: `$this->positions.hashmap`.** `kucoin.ts:2987` reads `this.positions.hashmap`.
   CCXT prints `$this->positions.hashmap`, which PHP parses as string concatenation with an
   undefined constant `hashmap`. Lyrebird prints `$this->positions->hashmap`.
2. **C# bitrue: `this.delay` swallows the next statement.** CCXT's
   `/this\.delay\(([^,]+),([^,]+),(.+)\)/` rule spans newlines. As a result, after
   `this.delay (refreshTimeout, this.keepAliveListenKey);` the following
   `return this.options['listenKeyUrl'];` becomes
   `return getValue(this.options, new object[] { "listenKeyUrl"});`, which looks up an array
   key and returns null. Lyrebird prints `getValue(this.options, "listenKeyUrl")`.
3. **C# bitmex, kraken: `new ExchangeError(<indent>((string)error))`.** For
   `new ExchangeError ((error as string))`, CCXT puts the line's indentation inside the
   argument list. This is whitespace only and has no runtime effect. Lyrebird prints no
   padding.

4. **Java binance, okx: map keys renamed to `final<Name>`.** CCXT's `fixEffectivelyFinal` copies a
   reassigned local into `final Object finalType = type;`, then replaces every `\btype\b` on the
   map literal's lines, keys included. As a result, `put( "type", type )` becomes
   `put( "finalType", finalType )`, and the request sends `finalType` instead of `type`.
   Lyrebird renames only the value.
5. **Java bitmex, kraken.** These have the same `new ExchangeError(<indent>((String)error))`
   padding as C# (item 3).

6. **Rust bitmex, kraken.** These have the same padding:
   `Value::from(crate::exchange_errors::exchange_error(<indent>error))`.
7. **Rust mexc: one `this.spawn (..)` statement becomes an awaited call.**
   `serializeAwaitedSpawns` treats a spawn as a value (`self.call_dynamic(..).await`) only when the
   character before it is `,` or `(`. Its look-back lands 13 characters too far back, so it reads the
   previous line instead. In `unWatchFundingRate`, the previous line ends in `.to_string()));`, the
   character it reads is `(`, and the fire-and-forget spawn is awaited until its watch resolves.
   Lyrebird runs only spawns used as values inline (kucoin's `negotiate`).
8. **Rust apex: a comment is rewritten as code.** The comment
   `client.reject (error,` / `messageHash)` becomes the single line
   `client.reject(&[Value::from(error.clone()), // messageHash])`. Lyrebird keeps the comment.

These are not CCXT bugs. CCXT's output is valid, and Lyrebird copies it:
- Python and PHP leave inherited methods camelCase unless they are base methods or on CCXT's
  fixed rename list. For example, `self.coinToMarketId(..)` works through CCXT's camelCase
  aliases.
- C#'s WS regexes also rewrite comments (`client.reject` becomes
  `((WebSocketClient)client).reject`), the same way the C# target already renames shadowed
  parameters in comments.
