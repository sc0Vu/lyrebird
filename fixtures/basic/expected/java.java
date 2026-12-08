public class Sample extends Exchange
{
    public Object describe()
    {
        return this.deepExtend(super.describe(), new java.util.HashMap<String, Object>() {{
            put( "id", "sample" );
            put( "name", "Sample" );
            put( "countries", new java.util.ArrayList<Object>(java.util.Arrays.asList("JP", "US")) );
            put( "rateLimit", 1000 );
            put( "hasKey", !Helpers.isEqual(Sample.this.apiKey, null) );
            put( "has", new java.util.HashMap<String, Object>() {{
                put( "fetchTicker", true );
                put( "fetchOHLCV", false );
            }} );
        }});
    }

    public java.util.concurrent.CompletableFuture<Object> fetchTicker(Object symbol, Object... optionalArgs)
    {

        return java.util.concurrent.CompletableFuture.supplyAsync(() -> {

            Object parameters = Helpers.getArg(optionalArgs, 0, new java.util.HashMap<String, Object>() {{}});
            (this.loadMarkets()).join();
            Object market = this.market(symbol);
            Object request = new java.util.HashMap<String, Object>() {{
                put( "symbol", Helpers.GetValue(market, "id") );
            }};
            Object response = (this.publicGetTicker(this.extend(request, parameters))).join();
            return this.parseTicker(response, market);
        });

    }

    public Object parseTicker(Object ticker, Object... optionalArgs)
    {
        Object market = Helpers.getArg(optionalArgs, 0, null);
        String marketId = this.safeString(ticker, "symbol");
        Object last = null;
        if (Helpers.isTrue(!Helpers.isEqual(Helpers.GetValue(ticker, "last"), null)))
        {
            last = this.safeNumber(ticker, "last");
        } else if (Helpers.isTrue(!Helpers.isEqual(Helpers.GetValue(ticker, "close"), null)))
        {
            last = this.safeNumber(ticker, "close");
        } else
        {
            throw new ExchangeError((String)Helpers.add(this.id, " parseTicker() missing price")) ;
        }
        Object result = new java.util.ArrayList<Object>(java.util.Arrays.asList());
        ((java.util.List<Object>)result).add(marketId);
        Object resultLength = Helpers.getArrayLength(result);
        if (!Helpers.isTrue(resultLength))
        {
            return null;
        }
        final Object finalLast = last;
        final Object finalResultLength = resultLength;
        return this.safeTicker(new java.util.HashMap<String, Object>() {{
            put( "symbol", Sample.this.safeSymbol(marketId, market) );
            put( "last", finalLast );
            put( "count", Helpers.add(finalResultLength, 1) );
        }}, market);
    }
}
