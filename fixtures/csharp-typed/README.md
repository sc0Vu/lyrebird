Typed C# (`--typed`) on real CCXT methods (`ts/src/<exchange>.ts`, CCXT commit 05347d9,
https://github.com/ccxt/ccxt, MIT License, Copyright (c) 2017 Igor Kroitor). Each method's
expected C# matches CCXT's generated `cs/ccxt/exchanges/<exchange>.cs`, signature and body:

- `parseTransactionStatus` (alpaca): non-override typed from its annotations, `Str` -> `string?`.
- `addMargin` (aster): async override copying the base signature, `Task<Dictionary<string, object>>`.
- `parseOHLCV` (bit2me): override whose base types differ from the TS annotations (`any` -> `object`).
- `parseAccount` (apex): override returning `Dictionary<string, object>` for `Account`.
- `fetchPositionsForSymbol` (btse): typed locals from base return types (`this.market` ->
  `Dictionary<string, object>`, `this.extend` -> `Dictionary<string, object>`).
- `parseTransferStatus` (kucoin, master ca3494df): `status === undefined` on an optional-free `Str`
  parameter prints `(status == null)`, not `isTrue(isEqual(status, null))`.
- `getNetworkCodeForCurrency` (lbank, master ca3494df): a ternary testing a `string?` local prints
  `((networkParam != null)) ? ...` with no `(bool)` cast.

Other targets ignore `typed`. `base.ts` is copied from `ccxt-rules`.
- `isInverse` (aster, master ca3494df): a `string` / `string?` read against a string literal prints
  C#'s `==` (`(subType == "inverse")`).
- `fetchCurrency` (upbit, master ca3494df): `this.markets === undefined` on a hand-written
  reference field prints `(this.markets == null)`; `currency['id']` on a typed `market` /
  `currency` local prints `(currency.ContainsKey("id") ? currency["id"] : null)`.
- `createOrder` (hashkey, master ca3494df): a `bool?` base call as a condition prints
  `(... == true)`; `this.id + '...' + x` prints native concatenation, and a string message
  needs no `(string)` cast in `throw new`.
- `fetchBalance` (bingx, master ca3494df): value-tuple (`handleOptionBoolAndParams`) and
  `IList<object>` (`handleSubTypeAndParams`, `handleMarketTypeAndParams`) destructuring; `let
  response: Dict;` prints `Dictionary<string, object> response = null;`; implicit API results are
  typed from `abstract.ts` (endpoints copied from CCXT's `ts/src/abstract/bingx.ts`).
