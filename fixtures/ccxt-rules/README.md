Small CCXT-style exchange covering constructs and CCXT text rewrites. Each method is a snippet of
real CCXT source (`ts/src/<exchange>.ts`, commit e833b01, https://github.com/ccxt/ccxt, MIT License,
Copyright (c) 2017 Igor Kroitor); its expected Python matches CCXT's generated
`python/ccxt/async_support/<exchange>.py` for that snippet. `base.ts` is copied from `ccxt-bitopro`.
`fetchStockIndicativeQuote` (backpack), `calculateRateLimiterCost` (binance) and
`parseTokenAndFeeTemp` (woofipro) are from commit 9bb538d: a skipped destructure slot, an
override's untyped PHP `$params`, and the `FeeString` type.
