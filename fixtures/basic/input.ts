export default class sample extends Exchange {
    describe () {
        return this.deepExtend (super.describe (), {
            'id': 'sample',
            'name': 'Sample',
            'countries': [ 'JP', 'US' ],
            'rateLimit': 1000,
            'hasKey': this.apiKey !== undefined,
            'has': {
                'fetchTicker': true,
                'fetchOHLCV': false,
            },
        });
    }

    async fetchTicker (symbol: string, params = {}) {
        await this.loadMarkets ();
        const market = this.market (symbol);
        const request = {
            'symbol': market['id'],
        };
        const response = await this.publicGetTicker (this.extend (request, params));
        return this.parseTicker (response, market);
    }

    parseTicker (ticker, market = undefined) {
        const marketId = this.safeString (ticker, 'symbol');
        let last = undefined;
        if (ticker['last'] !== undefined) {
            last = this.safeNumber (ticker, 'last');
        } else if (ticker['close'] !== undefined) {
            last = this.safeNumber (ticker, 'close');
        } else {
            throw new ExchangeError (this.id + ' parseTicker() missing price');
        }
        const result = [];
        result.push (marketId);
        const resultLength = result.length;
        if (!resultLength) {
            return undefined;
        }
        return this.safeTicker ({
            'symbol': this.safeSymbol (marketId, market),
            'last': last,
            'count': resultLength + 1,
        }, market);
    }
}
