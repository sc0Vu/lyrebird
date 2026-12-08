import Exchange from './abstract/sample.js';
import { ArgumentsRequired, InvalidOrder, ExchangeError } from './base/errors.js';
import type { Dict, Str, Num, OrderType, OrderSide, FeeString, Market } from './base/types.js';

export default class sample extends Exchange {
    createOrderRequest (symbol: string, type: OrderType, side: OrderSide, amount: number, price: Num = undefined, params = {}) {
        if (side === undefined) {
            throw new ArgumentsRequired (this.id + ' requires a side argument');
        }
        /**
         * @method
         * @ignore
         * @name woofipro#createOrderRequest
         * @description helper function to build the request
         * @param {string} symbol unified symbol of the market to create an order in
         * @returns {object} request to be sent to the exchange
         */
        const orderType = type.toUpperCase ();
        return orderType;
    }

    async fetchDynamic (requestMethod: string, query = {}, request = {}) {
        return await this[requestMethod] (this.extend (query, request));
    }

    handleStatus (status: string, method: string) {
        const errors: Dict = {
            'invalidArgument': InvalidOrder,
            'apiLimitExceeded': ExchangeError,
        };
        if (status in errors) {
            throw new errors[status] (this.id + ': ' + method + ' failed due to ' + status);
        }
    }

    isPrice (priceAmount) {
        if (typeof priceAmount === 'number') {
            return true;
        }
        return false;
    }

    /**
     * @method
     * @name sample#createOrder
     * @description  *classic accounts only/ spot not supported*  fetches information on an order made by the user *classic accounts only*
     * @param {string} id it should be the clientOrderId in this case
     * @param {object} [params] extra parameters specific to the exchange API endpoint
     * @param {float} [params.stopLossPrice] stop loss trigger price, a spot order is placed as TAKE_STOP and parsed back with triggerPrice
     * @param {float} [params.stopPrice] *NB - It is NOT stopLossPrice or triggerPrice!!! OCO orders only* the limit price of the stop loss leg
     * @param {bool} [params.rpiTakerAccess] true to let a taker order match against retail price improvement liquidity
     * @param {string} [params.marginMode] 'cross' or 'isolated', default is 'cross;
     * @param {string}  params.clientOrderId *mandatory* the client order id of the position to close
     * @returns {object} an [order structure]{@link https://docs.ccxt.com/#/?id=order-structure}
     */
    createOrder (id: string, params = {}) {
        throw new InvalidOrder (this.id + ' createOrder() requires both stopLoss and takeProfit to be full or partial when using as OCO combination');
    }

    networkCodeToId (networkCode: Str, currencyCode: Str = undefined): Str { // here network-id is provided as a pair of currency & chain (i.e. trc20usdt)
        return networkCode;
    }

    handleStockParams (methodName: string, params: Dict, market: Market) {
        return [ market['stock'], params ];
    }

    async fetchStockIndicativeQuote (symbol: string, params = {}) {
        const market = this.market (symbol);
        const [ , query ] = this.handleStockParams ('fetchStockIndicativeQuote', params, market);
        return query;
    }

    override calculateRateLimiterCost (api: string[], method: string, path: string, params: Dict, config: Dict = {}) {
        return this.safeValue (config, 'cost', 1);
    }

    parseTokenAndFeeTemp (item: Dict, feeTokenKey: string, feeAmountKey: string): FeeString {
        return undefined;
    }
}
