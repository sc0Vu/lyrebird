import Exchange from './abstract/sample.js';
import { NotSupported } from './base/errors.js';
import type { Account, Dict, Market, MarginModification, Num, OHLCV, Order, OrderSide, OrderType, Position, Str } from './base/types.js';

export default class sample extends Exchange {
    parseTransactionStatus (status: Str): Str {
        const statuses: Dict = {
            // crypto wallets api
            'PROCESSING': 'pending',
            'FAILED': 'failed',
            'COMPLETE': 'ok',
            // account activities ledger, see https://github.com/ccxt/ccxt/issues/24847
            'executed': 'ok',
            'canceled': 'canceled',
            'pending': 'pending',
        };
        return this.safeString (statuses, status, status);
    }

    override async addMargin (symbol: string, amount: number, params: Dict = {}): Promise<MarginModification> {
        return await this.modifyMarginHelper (symbol, amount, 1, params);
    }

    override parseOHLCV (ohlcv: any, market: Market = undefined): OHLCV {
        //
        //     [ 1793628000000, 69397.5, 69549.9, 69200.1, 69334.1, 20.37762874 ]
        //
        return [
            this.safeInteger (ohlcv, 0),
            this.safeNumber (ohlcv, 1),
            this.safeNumber (ohlcv, 2),
            this.safeNumber (ohlcv, 3),
            this.safeNumber (ohlcv, 4),
            this.safeNumber (ohlcv, 5),
        ];
    }

    override parseAccount (account: Dict): Account {
        const accountId = this.safeString (account, 'id', '0');
        return {
            'id': accountId,
            'type': undefined,
            'code': undefined,
            'info': account,
        };
    }

    override async fetchPositionsForSymbol (symbol: string, params: Dict = {}): Promise<Position[]> {
        await this.loadMarkets ();
        const market = this.market (symbol);
        const paramsExtended: Dict = this.extend ({
            'symbol': this.futuresRequestId (market),
        }, params);
        return await this.fetchPositions ([ symbol ], paramsExtended);
    }

    parseTransferStatus (status: Str): Str {
        const statuses: Dict = {
            'PROCESSING': 'pending',
        };
        if (status === undefined) {
            return undefined;
        }
        return this.safeString (statuses, status, status);
    }

    getNetworkCodeForCurrency (currencyCode: Str, params: Dict): Str {
        const defaultNetworks = this.safeDict (this.options, 'defaultNetworks');
        const defaultNetwork = this.safeStringUpper (defaultNetworks, currencyCode);
        const networks = this.safeDict (this.options, 'networks', {});
        const networkParam = this.safeStringUpper (params, 'network', defaultNetwork); // accepts unified codes and aliases
        const networkCode = (networkParam !== undefined) ? this.safeString (this.networkAliases, networkParam, networkParam) : undefined;
        return this.safeString (networks, networkCode, networkCode);
    }

    isInverse (type: string, subType: Str = undefined): boolean {
        if (subType === undefined) {
            return (type === 'delivery');
        } else {
            return subType === 'inverse';
        }
    }

    async fetchCurrency (code: string, params: Dict = {}): Promise<Dict> {
        // this method is for retrieving funding fees and limits per currency
        // it requires private access and API keys properly set up
        if (this.markets === undefined) {
            await this.loadMarkets ();
        }
        const currency = this.currency (code);
        return await this.fetchCurrencyById (currency['id'], params);
    }

    override async createOrder (symbol: string, type: OrderType, side: OrderSide, amount: number, price: Num = undefined, params: Dict = {}): Promise<Order> {
        if (this.markets === undefined) {
            await this.loadMarkets ();
        }
        const market = this.market (symbol);
        if (this.safeBool (market, 'spot', false)) {
            return await this.createSpotOrder (symbol, type, side, amount, price, params);
        } else if (this.safeBool (market, 'swap', false)) {
            return await this.createSwapOrder (symbol, type, side, amount, price, params);
        } else {
            const marketTypeValue = this.safeString (market, 'type', '');
            throw new NotSupported (this.id + ' createOrder() is not supported for ' + marketTypeValue + ' type of markets');
        }
    }
}
