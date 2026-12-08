<?php

class sample extends Exchange {
    public function describe() {
        return $this->deep_extend(parent::describe(), array(
            'id' => 'sample',
            'name' => 'Sample',
            'countries' => array( 'JP', 'US' ),
            'rateLimit' => 1000,
            'hasKey' => $this->apiKey !== null,
            'has' => array(
                'fetchTicker' => true,
                'fetchOHLCV' => false,
            ),
        ));
    }

    public function fetch_ticker(string $symbol, $params = array()) {
        $this->load_markets();
        $market = $this->market($symbol);
        $request = array(
            'symbol' => $market['id'],
        );
        $response = $this->publicGetTicker($this->extend($request, $params));
        return $this->parse_ticker($response, $market);
    }

    public function parse_ticker($ticker, $market = null) {
        $marketId = $this->safe_string($ticker, 'symbol');
        $last = null;
        if ($ticker['last'] !== null) {
            $last = $this->safe_number($ticker, 'last');
        } elseif ($ticker['close'] !== null) {
            $last = $this->safe_number($ticker, 'close');
        } else {
            throw new ExchangeError($this->id . ' parseTicker() missing price');
        }
        $result = array();
        $result[] = $marketId;
        $resultLength = count($result);
        if (!$resultLength) {
            return null;
        }
        return $this->safe_ticker(array(
            'symbol' => $this->safe_symbol($marketId, $market),
            'last' => $last,
            'count' => $resultLength + 1,
        ), $market);
    }
}
