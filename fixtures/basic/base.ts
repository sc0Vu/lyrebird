// Stand-in for CCXT's ts/src/base/Exchange.ts: helpers as fields and as methods.
export default class Exchange {
    apiKey: string = undefined;
    deepExtend = deepExtend;
    extend = extend;
    safeString = safeString;
    safeNumber = safeNumber;
    describe () { return {}; }
    async loadMarkets () { return {}; }
    market (symbol) { return {}; }
    safeTicker (ticker, market = undefined) { return {}; }
    safeSymbol (marketId, market = undefined) { return marketId; }
    parseTicker (ticker, market = undefined) { return {}; }
}
