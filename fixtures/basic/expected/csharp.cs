class sample : Exchange
{
    public override object describe()
    {
        return this.deepExtend(base.describe(), new Dictionary<string, object>() {
            { "id", "sample" },
            { "name", "Sample" },
            { "countries", new List<object>() {"JP", "US"} },
            { "rateLimit", 1000 },
            { "hasKey", !isEqual(this.apiKey, null) },
            { "has", new Dictionary<string, object>() {
                { "fetchTicker", true },
                { "fetchOHLCV", false },
            } },
        });
    }

    public async virtual Task<ccxt.Ticker> FetchTicker(string symbol, object parameters = null)
    {
        parameters ??= new Dictionary<string, object>();
        await this.loadMarkets();
        object market = this.market(symbol);
        Dictionary<string, object> request = new Dictionary<string, object>() {
            { "symbol", getValue(market, "id") },
        };
        object response = await this.publicGetTicker(this.extend(request, parameters));
        return ccxt.BaseExchange.ToTicker(this.parseTicker(response, market));
    }

    public override object parseTicker(object ticker, object market = null)
    {
        string? marketId = this.safeString(ticker, "symbol");
        object last = null;
        if (isTrue(!isEqual(getValue(ticker, "last"), null)))
        {
            last = this.safeNumber(ticker, "last");
        } else if (isTrue(!isEqual(getValue(ticker, "close"), null)))
        {
            last = this.safeNumber(ticker, "close");
        } else
        {
            throw new ExchangeError ((string)add(this.id, " parseTicker() missing price")) ;
        }
        List<object> result = new List<object>() {};
        ((IList<object>)result).Add(marketId);
        int resultLength = getArrayLength(result);
        if (!isTrue(resultLength))
        {
            return null;
        }
        return this.safeTicker(new Dictionary<string, object>() {
            { "symbol", this.safeSymbol(marketId, market) },
            { "last", last },
            { "count", add(resultLength, 1) },
        }, market);
    }
}
