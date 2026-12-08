Places where CCXT's generated Python is wrong because a regex rewrote code. Lyrebird emits the
correct form; this fixture keeps it that way. Do not change `expected/` to match CCXT here.
Each method wraps one line of real CCXT source (`ts/src/<exchange>.ts`, commit e833b01,
https://github.com/ccxt/ccxt, MIT License, Copyright (c) 2017 Igor Kroitor). `base.ts` is
copied from `ccxt-bitopro`.

- kucoin: CCXT `int(math.floor((now - limit * duration)) / denominator)` floors before dividing.
- deribit: CCXT `direction != account if 'payment' else None` tests the constant `'payment'`.
- xt: CCXT `('result' in order) or 'contract' if .. else 'spot'` can yield `True`.
- lbank: CCXT `range(0, fullLines)` drops the last iteration of `i <= fullLines`.
- okx: CCXT `type['type']` (cast `as MarginModification['type']` half-stripped) raises `TypeError`.
- cryptocom: CCXT `len((paramsKeys))` is valid; Lyrebird erases the cast and its parentheses.
