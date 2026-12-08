# Supported TypeScript subset

The living spec of what Lyrebird accepts. Anything not listed is rejected with a diagnostic
(`error: unsupported: <construct> at <line>:<column>`). Behavior is backed by fixtures in
`fixtures/` and by the CCXT conformance run (below).

## Module level

| Construct | Notes |
|---|---|
| `class X {}`, `class X extends Y {}` | `Y` must be an identifier |
| `export class …`, `export default class …` | export keyword is dropped |
| `import …` | dropped; the target's imports are regenerated from what the code uses |
| functions, other top-level statements | **unsupported** |

## Class members

| Construct | Notes |
|---|---|
| methods, `async`, `override` | name must be a plain identifier |
| parameters, defaults, `x?: T`, type annotations, return types | annotations are mapped per target |
| JSDoc before a method, or opening its body | becomes the target's doc comment |
| overload signatures (no body) | dropped |
| constructors, getters/setters, static, fields | **unsupported** |

## Statements

| Construct | Python |
|---|---|
| `const x = e;`, `let x;`, `let x: T;` | `x = e`, `x = None`, `x: T` |
| `const [a, b] = e`, `[a, b] = e`, `const [ , b] = e` | `a, b = e`; one name from a method call: `a = e[0]`; a skipped slot is `_` (PHP `list(, $b)`) |
| `=`, `+=`, `-=`, `*=`, `/=`, `i++`, `i--` | statement position only |
| `if / else if / else` | `if / elif / else` |
| `for (let i = a; i < b; i++)` (`<=` too) | `for i in range(a, b):` |
| `while (c)` | `while(c):` |
| `try {} catch (e) {}` | `try:` / `except Exception as e:` |
| `return`, `break`, `continue`, `throw new E(..)`, `throw e`, `delete x[k]` | as expected |
| `throw new errors[k](..)` (a local table of error classes) | `raise errors[k](..)` |
| `//` comments | kept in place; one trailing a method body's `{` is dropped, as in CCXT |
| `/** .. */` at the top level of a method body | a docstring at that point |
| `switch`, `for-in/of`, `do-while`, labels, `finally`, other block comments in bodies | **unsupported** |

## Expressions

| Construct | Python |
|---|---|
| literals, `undefined`, `null` | `None`, `True`/`False`, raw numbers and strings |
| `this.x`, `this.f(..)`, `super.f(..)`, `this[k]` | see Naming; `super(Class, self).f(..)`; `getattr(self, k)` |
| `a[k]`, `{ .. }`, `[ .. ]` | line breaks and trailing commas kept as written |
| `===`/`!==` with `undefined`, `null`, booleans | `is` / `is not` |
| `&&`, `\|\|`, `!`, `a ? b : c`, `in`, `instanceof` | `and`, `or`, `not`, `b if a else c`, `in`, `isinstance` |
| `typeof x === 'string'` etc. | `isinstance(x, str)` etc. |
| `x as T`, `x!` | `x` |
| `new X(..)` | `X(..)`; members of a local bound to `new X(..)` pass through |
| string/array methods: `length push slice join split replace replaceAll indexOf toUpperCase toLowerCase startsWith endsWith trim toString shift toFixed padStart padEnd` | Python equivalents |
| `Math.*`, `Object.keys/values`, `JSON.*`, `Array.isArray`, `Number.isInteger`, `Promise.all`, `parseInt/Float`, `Precise.*` | Python equivalents |
| `rsa ecdsa eddsa jwt totp inflate` calls; `sha256` etc. identifiers | `self.f(..)`; `'sha256'` (`hashlib.sha256` as `hmac`'s algorithm) |
| `?.`, `??`, arrows, templates, spread, other calls or `.prop` on values | **unsupported** |

## Naming

Matches CCXT's `createPythonClass`. Method definitions are always snake_cased with CCXT's
`unCamelCase` (`fetchOHLCV` → `fetch_ohlcv`, `safeString2` → `safe_string_2`). A `this.x` /
`super.x` reference is snake_cased only when `x` is a method of the class or of the base class;
properties (`this.apiKey`) and implicit API methods (`this.publicGetTicker`) keep their names.
Base methods come from `--base <file>` (CCXT: `ts/src/base/Exchange.ts`): its methods plus fields
initialized with an identifier or function (`safeString = safeString;`). Locals and parameters
keep their names. A declared local or parameter that is a Python keyword is rejected.

## CCXT conformance

`--ccxt` emits a CCXT exchange module (generated header, imports, `ImplicitAPI`). CCXT's own
Python is produced by regexes over text, and its output carries their side effects; Lyrebird
reproduces the ones that keep code correct, as structured rules: `this`/`undefined`/`true`,
` as Type`, `let`/`const`/`var`, `x in this` → `hasattr(self, x)` and `!x` → `not x`
rewrites inside strings and docstrings, docstring `;$` and nine-space `*` removal, the PEP8
`word (` → `word(` rule (`return(`, `,(`), first-`null`-per-method, source line breaks,
comment columns. For PHP the same text rules apply in CCXT's PHP form (`property_exists`,
`array(...)`, ` . `, `$` on the method's variables in docstrings, `{@link}` guarding), minus the
Python-only `not`, `;$` and `*` rules.

`scripts/conformance.sh <python|php|csharp|go> <ccxt-checkout> <exchange>...` diffs against CCXT's
published `python/ccxt/async_support/*.py`, sync `php/*.php`, `cs/ccxt/exchanges/*.cs` or `go/v4/*.go`. On all
105 exchanges of CCXT commit 9bb538d: 99 byte-identical in Python, 102 in PHP. Untyped C# against
CCXT v4.5.78: 103, and all 104 compile. Untyped Go against CCXT v4.5.78: 102; v4.5.78's
`ndax.go` is stale (one map is aligned as an older input had it; CCXT master regenerates it
exactly as Lyrebird prints it). The rest differ only where CCXT's
regexes change code; Lyrebird keeps the correct form (pinned by `fixtures/ccxt-regex-bugs`):

- `Math.floor ((a) / b)` → CCXT `int(math.floor((a)) / b)`: the regex stops at the first `)`
  (kucoin, hyperliquid; Python).
- `xs.push (ys.join (','))` → CCXT `','.join(xs.append(ys))` (kraken, Python).
- `a !== b ? x : y` inside an object → CCXT `a != x if b else y` (deribit); `a || b ? x : y` →
  CCXT `a or x if b else y` (xt). Python.
- `'type': type as MarginModification['type'],` → CCXT `type['type']`: the cast rule strips
  ` as MarginModification` and leaves the index (okx, Python and PHP).
- `JSON.parse (f (a, b))` → CCXT PHP `json_decode(f($a, $b, $as_associative_array = true))`: the
  flag lands in the inner call (extended).
- multi-line `await Promise.all ([...])` → CCXT sync PHP `Promise\all(array(...))`, an undefined
  function there (whitebit).
- `(xs as string[]).length` → CCXT `len((xs))` / `count(($xs))` (cryptocom): valid, but the extra
  parentheses come from a cast Lyrebird has already erased.
- `"\0"` → CCXT C# `"\\"`, a backslash instead of the NUL byte; CCXT Go `"//"+"0"`, the
  three-character string `//0` (bithumb, C# and Go). Lyrebird prints `"\x00"` in Go.

C# keeps casts CCXT's printer acts on (`x as string` → `((string)x)`, `as any` → `((object)x)`);
Python and PHP erase them in a pass of their own. C# keywords CCXT does not rename print as
verbatim identifiers (`is` → `@is`).
