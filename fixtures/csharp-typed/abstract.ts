import { Dict, List } from '../base/types.js';
import { Exchange as _Exchange } from '../base/Exchange.js';

abstract class Exchange extends _Exchange {
    contractV1PrivateGetBalance (params = {}): Promise<Dict> {
        return this.request ('balance', [ 'contract', 'v1', 'private' ], 'GET', params, { 'cost': 2 });
    }

    fundV1PrivateGetAccountBalance (params = {}): Promise<Dict> {
        return this.request ('account/balance', [ 'fund', 'v1', 'private' ], 'GET', params, { 'cost': 1 });
    }

    spotV1PrivateGetAccountBalance (params = {}): Promise<Dict> {
        return this.request ('account/balance', [ 'spot', 'v1', 'private' ], 'GET', params, { 'cost': 2 });
    }

    cswapV1PrivateGetUserBalance (params = {}): Promise<Dict> {
        return this.request ('user/balance', [ 'cswap', 'v1', 'private' ], 'GET', params, { 'cost': 2 });
    }

    swapV3PrivateGetUserBalance (params = {}): Promise<Dict> {
        return this.request ('user/balance', [ 'swap', 'v3', 'private' ], 'GET', params, { 'cost': 2 });
    }
}

export default Exchange;
