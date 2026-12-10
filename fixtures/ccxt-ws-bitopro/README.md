Real CCXT WS source (`ts/src/pro/bitopro.ts`) and its REST parent (`parent.ts`, `ts/src/bitopro.ts`)
from https://github.com/ccxt/ccxt (MIT License, Copyright (c) 2017 Igor Kroitor), v4.5.78.
`base.ts` is the stub base class shared with `ccxt-bitopro`.

Each expected file matches CCXT v4.5.78's generated WS file, except for these CCXT bugs:

- `csharp.cs`, `go.go`, `java.java`: no exceptions; they are byte-identical.
- `rust.rs`: CCXT numbers `__for_first_N` across the whole build, while Lyrebird numbers per file
  (docs/ccxt-rust-bugs.md, item 5).
- `python.py`, `php.php`: v4.5.78 still has comment and string regex bugs that ccxt2 master fixed
  and Lyrebird does not copy (`True` in comments; `$limit` in a string; see `ccxt-regex-bugs`).
  v4.5.78's `bitopro.py` also has one comment from an older TS source ("values are obviously").
