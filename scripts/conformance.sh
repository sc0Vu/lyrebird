#!/usr/bin/env bash
# Diff Lyrebird's Python against CCXT's generated Python for one or more exchanges.
# Usage: scripts/conformance.sh <ccxt-checkout> <exchange>...
set -euo pipefail
ccxt=$1; shift
out=$(mktemp -d)
cargo build -q -p lyrebird-cli
for ex in "$@"; do
  if target/debug/lyrebirdc transpile "$ccxt/ts/src/$ex.ts" --target python --ccxt \
      --base "$ccxt/ts/src/base/Exchange.ts" --out "$out/$ex.py"; then
    if cmp -s "$ccxt/python/ccxt/async_support/$ex.py" "$out/$ex.py"; then
      echo "$ex: match"
    else
      diff -u "$ccxt/python/ccxt/async_support/$ex.py" "$out/$ex.py" > "$out/$ex.diff" || true
      echo "$ex: $(grep -c '^@@' "$out/$ex.diff") hunks ($out/$ex.diff)"
    fi
  else
    echo "$ex: diagnostics"
  fi
done
