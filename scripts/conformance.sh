#!/usr/bin/env bash
# Diff Lyrebird's output against CCXT's generated code for one or more exchanges.
# Usage: scripts/conformance.sh <python|php|csharp|csharp-typed|go|java|rust> <ccxt-checkout> <exchange>...
#   python: python/ccxt/async_support/<ex>.py    php: php/<ex>.php (sync)
#   csharp: cs/ccxt/exchanges/<ex>.cs (untyped C#: use CCXT v4.5.78)
#   csharp-typed: cs/ccxt/exchanges/<ex>.cs with --typed (typed C#: use CCXT master)
#   go: go/v4/<ex>.go (untyped Go: use CCXT v4.5.78)
#   java: java/.../exchanges/<Ex>Core.java (untyped Java: use CCXT v4.5.78)
#   rust: rust/ccxt-base/src/exchanges/<ex>.rs (untyped Rust: use CCXT v4.5.78)
# A `-pro` suffix (python-pro, rust-pro, ...) diffs the WS exchanges: ts/src/pro/<ex>.ts.
set -euo pipefail
target=$1; ccxt=$2; shift 2
flags=()
src="$ccxt/ts/src"
case $target in *-pro) target=${target%-pro}; src="$ccxt/ts/src/pro" ;; esac
if [ "$target" = csharp-typed ]; then target=csharp; flags=(--typed); fi
pro=; [ "$src" != "$ccxt/ts/src" ] && pro=-pro
case $target$pro in
  python) want() { echo "$ccxt/python/ccxt/async_support/$1.py"; } ;;
  python-pro) want() { echo "$ccxt/python/ccxt/pro/$1.py"; } ;;
  php) want() { echo "$ccxt/php/$1.php"; } ;;
  csharp) want() { echo "$ccxt/cs/ccxt/exchanges/$1.cs"; } ;;
  go) want() { echo "$ccxt/go/v4/$1.go"; } ;;
  java) want() { echo "$ccxt/java/lib/src/main/java/io/github/ccxt/exchanges/$(printf %s "${1:0:1}" | tr a-z A-Z)${1:1}Core.java"; } ;;
  rust) want() { echo "$ccxt/rust/ccxt-base/src/exchanges/$1.rs"; } ;;
  php-pro) want() { echo "$ccxt/php/pro/$1.php"; } ;;
  csharp-pro) want() { echo "$ccxt/cs/ccxt/exchanges/pro/$1.cs"; } ;;
  go-pro) want() { echo "$ccxt/go/v4/pro/$1.go"; } ;;
  java-pro) want() { echo "$ccxt/java/lib/src/main/java/io/github/ccxt/exchanges/pro/$(printf %s "${1:0:1}" | tr a-z A-Z)${1:1}Core.java"; } ;;
  rust-pro) want() { echo "$ccxt/rust/ccxt-pro/src/pro/$1.rs"; } ;;
  *) echo "unknown target: $target" >&2; exit 2 ;;
esac
out=$(mktemp -d)
cargo build -q -p lyrebird-cli
for ex in "$@"; do
  got="$out/$ex.$target"
  if target/debug/lyrebirdc transpile "$src/$ex.ts" --target "$target" --ccxt ${flags[@]+"${flags[@]}"} \
      --base "$ccxt/ts/src/base/Exchange.ts" --out "$got"; then
    ref=$(want "$ex")
    if [ "$target" = rust ]; then
      # CCXT numbers `__for_first_N` across the whole build (Lyrebird per file) and prints an
      # unmutated `let x = get_value(&a, &k);` twice, and a `try` that falls through returns
      # (docs/ccxt-rust-bugs.md 5, 7, 8).
      perl -ne 's/__for_first_(\d+)/exists $m{$1} ? "__for_first_$m{$1}" : "__for_first_".($m{$1}=$n++)/ge;
        s/\{ return __try_ok; \} return Value::Null; \}/{ return __try_ok; } }/;
        print unless $_ eq $prev && /^\s*let mut \w+: Value = get_value\(&\w+, &\w+\);$/; $prev = $_' "$ref" > "$out/$ex.ref"
      ref="$out/$ex.ref"
    fi
    if cmp -s "$ref" "$got"; then
      echo "$ex: match"
    else
      diff -u "$ref" "$got" > "$out/$ex.diff" || true
      echo "$ex: $(grep -c '^@@' "$out/$ex.diff") hunks ($out/$ex.diff)"
    fi
  else
    echo "$ex: diagnostics"
  fi
done
