type sample struct {
	Exchange
}

func Newsample() *sample {
	p := &sample{}
	setDefaults(p)
	return p
}

func (this *sample) Describe() any {
	return this.DeepExtend(this.Exchange.Describe(), map[string]any{
		"id":        "sample",
		"name":      "Sample",
		"countries": []any{"JP", "US"},
		"rateLimit": 1000,
		"hasKey":    !IsEqual(this.ApiKey, nil),
		"has": map[string]any{
			"fetchTicker": true,
			"fetchOHLCV":  false,
		},
	})
}
func (this *sample) FetchTicker(symbol any, optionalArgs ...any) <-chan any {
	ch := make(chan any, 1)
	go this.fetchTickerBody(ch, symbol, optionalArgs...)
	return ch
}
func (this *sample) fetchTickerBody(ch chan any, symbol any, optionalArgs ...any) any {
	defer close(ch)
	defer ReturnPanicError(ch)
	params := GetArg(optionalArgs, 0, map[string]any{})
	_ = params

	retRes168 := (<-this.LoadMarkets())
	PanicOnError(retRes168)
	var market any = this.Market(symbol)
	var request map[string]any = map[string]any{
		"symbol": GetValue(market, "id"),
	}

	response := (<-this.PublicGetTicker(this.Extend(request, params)))
	PanicOnError(response)

	ch <- this.ParseTicker(response, market)
	return nil
}
func (this *sample) ParseTicker(ticker any, optionalArgs ...any) any {
	market := GetArg(optionalArgs, 0, nil)
	_ = market
	var marketId any = this.SafeString(ticker, "symbol")
	var last any = nil
	if IsTrue(!IsEqual(GetValue(ticker, "last"), nil)) {
		last = this.SafeNumber(ticker, "last")
	} else if IsTrue(!IsEqual(GetValue(ticker, "close"), nil)) {
		last = this.SafeNumber(ticker, "close")
	} else {
		panic(ExchangeError(Add(this.Id, " parseTicker() missing price")))
	}
	var result any = []any{}
	AppendToArray(&result, marketId)
	var resultLength int = GetArrayLength(result)
	if !IsTrue(resultLength) {
		return nil
	}
	return this.SafeTicker(map[string]any{
		"symbol": this.SafeSymbol(marketId, market),
		"last":   last,
		"count":  Add(resultLength, 1),
	}, market)
}
