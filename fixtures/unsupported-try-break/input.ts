class sample {
    run (xs) {
        for (let i = 0; i < xs.length; i++) {
            try {
                this.log (xs[i]);
                continue;
            } catch (e) {
                break;
            }
        }
    }
}
