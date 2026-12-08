#!/usr/bin/env bash
# Diff Lyrebird's output against CCXT's generated code for one or more exchanges.
# Usage: scripts/conformance.sh <python|php|csharp|csharp-typed|go|java> <ccxt-checkout> <exchange>...
#   python: python/ccxt/async_support/<ex>.py    php: php/<ex>.php (sync)
#   csharp: cs/ccxt/exchanges/<ex>.cs (untyped C#: use CCXT v4.5.78)
#   csharp-typed: cs/ccxt/exchanges/<ex>.cs with --typed (typed C#: use CCXT master)
#   go: go/v4/<ex>.go (untyped Go: use CCXT v4.5.78)
#   java: java/.../exchanges/<Ex>Core.java (untyped Java: use CCXT v4.5.78)
set -euo pipefail
target=$1; ccxt=$2; shift 2
flags=()
if [ "$target" = csharp-typed ]; then target=csharp; flags=(--typed); fi
case $target in
  python) want() { echo "$ccxt/python/ccxt/async_support/$1.py"; } ;;
  php) want() { echo "$ccxt/php/$1.php"; } ;;
  csharp) want() { echo "$ccxt/cs/ccxt/exchanges/$1.cs"; } ;;
  go) want() { echo "$ccxt/go/v4/$1.go"; } ;;
  java) want() { echo "$ccxt/java/lib/src/main/java/io/github/ccxt/exchanges/$(printf %s "${1:0:1}" | tr a-z A-Z)${1:1}Core.java"; } ;;
  *) echo "unknown target: $target" >&2; exit 2 ;;
esac
out=$(mktemp -d)
cargo build -q -p lyrebird-cli
for ex in "$@"; do
  got="$out/$ex.$target"
  if target/debug/lyrebirdc transpile "$ccxt/ts/src/$ex.ts" --target "$target" --ccxt ${flags[@]+"${flags[@]}"} \
      --base "$ccxt/ts/src/base/Exchange.ts" --out "$got"; then
    if cmp -s "$(want "$ex")" "$got"; then
      echo "$ex: match"
    else
      diff -u "$(want "$ex")" "$got" > "$out/$ex.diff" || true
      echo "$ex: $(grep -c '^@@' "$out/$ex.diff") hunks ($out/$ex.diff)"
    fi
  else
    echo "$ex: diagnostics"
  fi
done
