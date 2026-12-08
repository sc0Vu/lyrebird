class sample(Exchange):

    def describe(self):
        return self.deep_extend(super(sample, self).describe(), {
            'id': 'sample',
            'name': 'Sample',
            'countries': ['JP', 'US'],
            'rateLimit': 1000,
            'hasKey': self.apiKey is not None,
            'has': {
                'fetchTicker': True,
                'fetchOHLCV': False,
            },
        })

    async def fetch_ticker(self, symbol: str, params={}):
        await self.load_markets()
        market = self.market(symbol)
        request = {
            'symbol': market['id'],
        }
        response = await self.publicGetTicker(self.extend(request, params))
        return self.parse_ticker(response, market)

    def parse_ticker(self, ticker, market=None):
        marketId = self.safe_string(ticker, 'symbol')
        last = None
        if ticker['last'] is not None:
            last = self.safe_number(ticker, 'last')
        elif ticker['close'] is not None:
            last = self.safe_number(ticker, 'close')
        else:
            raise ExchangeError(self.id + ' parseTicker() missing price')
        result = []
        result.append(marketId)
        resultLength = len(result)
        if not resultLength:
            return None
        return self.safe_ticker({
            'symbol': self.safe_symbol(marketId, market),
            'last': last,
            'count': resultLength + 1,
        }, market)
