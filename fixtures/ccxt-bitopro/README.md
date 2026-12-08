Real CCXT source (`ts/src/bitopro.ts`) and CCXT's generated `python/ccxt/async_support/bitopro.py`,
from https://github.com/ccxt/ccxt (MIT License, Copyright (c) 2017 Igor Kroitor), commit
9bb538d. `base.ts` lists the method names of CCXT's
`ts/src/base/Exchange.ts` as stubs, so the fixture does not vendor the 10k-line base class.
