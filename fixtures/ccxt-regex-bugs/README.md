Places where CCXT's generated Python or PHP is wrong because a regex rewrote code. Lyrebird emits the
correct form; this fixture keeps it that way. Do not change `expected/` to match CCXT here.
Each method wraps one line of real CCXT source (`ts/src/<exchange>.ts`, commit e833b01,
https://github.com/ccxt/ccxt, MIT License, Copyright (c) 2017 Igor Kroitor). `base.ts` is
copied from `ccxt-bitopro`.

- kucoin: CCXT `int(math.floor((now - limit * duration)) / denominator)` floors before dividing.
- deribit: CCXT `direction != account if 'payment' else None` tests the constant `'payment'`.
- xt: CCXT `('result' in order) or 'contract' if .. else 'spot'` can yield `True`.
- lbank: CCXT `range(0, fullLines)` drops the last iteration of `i <= fullLines` (fixed in CCXT
  9bb538d, which now matches Lyrebird).
- hyperliquid (CCXT 9bb538d): CCXT `int(math.floor(self.parse_to_int(duration)) / 1000 / 60)`, the
  same `Math.floor` regex bug as kucoin.
- kraken (CCXT 9bb538d): CCXT `','.join(batches.append(batch))` for `batches.push (batch.join (','))`
  appends the list itself and joins `None`.
- okx: CCXT `type['type']` (cast `as MarginModification['type']` half-stripped) raises `TypeError`.
- cryptocom: CCXT `len((paramsKeys))` is valid; Lyrebird erases the cast and its parentheses.
- extended (PHP): CCXT `json_decode($this->extended_starknet_sign($msgHash, $this->privateKey, $as_associative_array = true))`
  passes the flag to the inner call, so `json_decode` returns an object, not an array.
- whitebit (PHP): CCXT keeps a multi-line `Promise\all(array(...))` in sync PHP, where no such
  function exists (`Call to undefined function ccxt\Promise\all()`).
- cryptocom (PHP): CCXT `count(($paramsKeys))`, valid; same cast-parentheses note as Python.
- bithumb (C#, Java and Go, from CCXT v4.5.78 `ts/src/bithumb.ts`, commit 1bcb68e): CCXT prints
  the JS string `"\0"` as `"\\"` in C# and Java, a backslash where the NUL byte belongs, and as
  `"//"+"0"` in Go; Lyrebird emits `"\0"` (C#, Java) and `"\x00"` (Go).
