import Exchange from './abstract/sample.js';
import type { Dict, Int, MarginModification, Str } from './base/types.js';

export default class sample extends Exchange {
    kucoinStartAt (now: Int, limit: Int, duration: Int, denominator: Int) {
        const request: Dict = {};
        request['startAt'] = this.parseToInt (Math.floor ((now - limit * duration) / denominator));
        return request;
    }

    deribitTransfer (direction: string, account: string) {
        return {
            'fromAccount': direction !== 'payment' ? account : undefined,
            'toAccount': direction === 'payment' ? account : undefined,
        };
    }

    xtMarketType (order: Dict) {
        const marketType = ('result' in order) || ('positionSide' in order) ? 'contract' : 'spot';
        return marketType;
    }

    lbankLines (secretLength: Int) {
        const fullLines = this.parseToInt (secretLength / 64);
        let count = 0;
        for (let i = 0; i <= fullLines; i++) {
            count += 1;
        }
        return count;
    }

    okxMarginType (typeRaw: Str) {
        const type = typeRaw;
        return {
            'type': type as MarginModification['type'],
        };
    }

    cryptocomKeys (paramsKeys) {
        let count = 0;
        for (let i = 0; i < (paramsKeys as string[]).length; i++) {
            count += 1;
        }
        return count;
    }

    extendedSignature (msgHash: string) {
        const sig = JSON.parse (this.extendedStarknetSign (msgHash, this.privateKey));
        return sig;
    }

    async whitebitFundingLimits (params = {}) {
        const responses = await Promise.all ([
            this.fetchCurrencies (),
            this.v4PublicGetFee (params),
        ]);
        return responses;
    }

    bithumbAuth (endpoint: string, body: string, nonce: string) {
        const auth = endpoint + "\0" + body + "\0" + nonce; // eslint-disable-line quotes
        return auth;
    }

    hyperliquidDurationMins (duration: string) {
        const durationMins = Math.floor (this.parseToInt (duration) / 1000 / 60); // convert from ms to minutes
        return durationMins;
    }

    krakenBatches (batch: string[]) {
        const batches = [];
        batches.push (batch.join (','));
        return batches;
    }
}
