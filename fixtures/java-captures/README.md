Java capture rules, on real CCXT methods (`ts/src/<exchange>.ts`, CCXT v4.5.78,
https://github.com/ccxt/ccxt, MIT License, Copyright (c) 2017 Igor Kroitor). Apart from the class
name, the expected Java of each method matches CCXT's generated
`java/.../exchanges/<Exchange>Core.java`:

- `parseTransaction` (alpaca): one variable captured at two versions (`finalCode`, `finalCode_2`).
- `parseTrade` (bitbns): `safeStringLower` narrowed to a `(String)`-cast `String` local.
- `createOrder` (bitbns): reassigned async parameters wrapped as `type2` / `type3`.
- `handlePortfolioAndParams` (coinbaseinternational): `this.fetchAccounts ()` routed to
  `fetchAccountsAsync()`.

`base.ts` is copied from `ccxt-rules`.
