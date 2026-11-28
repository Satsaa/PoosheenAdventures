# jsnum

JavaScript number semantics in Rust, **bit for bit as V8 12.4.254.21 (Node 22) computes them**. Every
port uses it for `Math.*`, number conversions, number-to-string and `Map`/`Set` order (see
`rust/PORTING.md`). No dependencies; builds for native and `wasm32-unknown-unknown`.

## Checking it

```sh
node rust/parity/jsnum/gen.mjs && cargo test -p jsnum --release
```

(`node` from the repo root, `cargo` from `rust/`, the workspace root; e.g.
`node rust/parity/jsnum/gen.mjs && (cd rust && cargo test -p jsnum --release)`.)

`gen.mjs` runs ~27M inputs through this Node and writes inputs and V8's outputs to
`rust/parity/jsnum/vectors.bin` (~480 MB, gitignored; per-section counts in
`vectors.counts.json`). `tests/vectors.rs` replays every vector and compares output bits (any NaN
equals any NaN); it prints a SKIPPED notice and passes if the file is missing, so generate it first.
`--seed S` and `--scale N` give other / more vectors (seeds 2–4 at scale 2, 150M more vectors, also
pass). `JSNUM_VECTORS=/path` points the test at another file.

`tests/expected.rs` checks conversions, `String(x)`, `parseFloat`/`parseInt`, `Map`/`Set` order and
sorting against tables V8 produced (`tests/data/js_expected_data.rs`, committed; regenerate with
`node rust/parity/jsnum/gen_expected.mjs` after a Node upgrade).

The wasm build gives the same bits: `tests/vectors.rs` built for `wasm32-wasip1` and run under
Node's WASI passed all 27,323,221 default vectors once (Node 22's WASI is not reliable enough on large
inputs to make this a standing check; it crashes inside node after tens of MB of `fd_read`).

Vectors per section (default seed and scale): sin/cos/tan 750,898 each; asin, acos, atanh 570,898;
atan, asinh, exp, expm1, log, log2, log10, cbrt, sqrt 630,898; log1p 690,898; acosh 390,898;
sinh/cosh/tanh 450,898; round, floor, ceil, trunc, sign, abs, clz32 510,898; fround 871,796 (+630,898
`Float32Array` stores); pow 724,900 for `**` and 724,900 for `Math.pow`; atan2 375,900; min/max 75,900;
hypot with 0/1/2/3/4/5 args 1/60,000/180,900/180,000/60,000/60,000 (+60,000 each for literal 2- and
3-arg call sites); to_i32, to_u32, to_u8, to_u8_clamped, to_i8, to_i16, to_u16 and Int32/Uint32
stores 630,898 each; imul/shl/shr/ushr 180,900; rem 300,900; to_js_string 505,298 (+20,000 template
literals); parse_float 60,000; parse_int 240,000. Total 27,323,221.

Inputs: ±0, ±Infinity, NaN, subnormals, every power of two ±1 ulp, k·π/4 for k ≤ 4000 and large
random multiples of π/2 (±ulps), k+0.5 ±1 ulp for |k| ≤ 2000, values at and around every fdlibm
branch threshold (high words with assorted low words), random bit patterns, exponent-uniform random
values, and uniform ranges the app uses (angles, [0,1], ±10, ±1000, ±1e5, exp/log/pow domains).

## API

`jsnum::math` (`Math.*`):
`sin cos tan asin acos atan atan2 asinh acosh atanh exp expm1 log log1p log2 log10 cbrt sinh cosh
tanh pow` (ports of V8 `src/base/ieee754.cc`), `hypot(&[f64]) hypot2 hypot3` (V8 Torque
`MathHypot`), `round` (CSA `Float64Round`), `floor ceil trunc abs sqrt fround sign clz32`,
`min max` (2 args) and `min_n max_n` (n args), constants `PI E LN2 LN10 LOG2E LOG10E SQRT2 SQRT1_2`.

`jsnum::conv`: `to_i32 to_u32` (ToInt32/ToUint32, `x|0`, `x>>>0`, Int32/Uint32Array stores),
`to_i16 to_u16 to_i8 to_u8` (typed-array stores: wrap modulo), `to_u8_clamped` (Uint8ClampedArray:
clamp, round half to even, NaN → 0), `imul`, `shl shr ushr and or xor not` (operators on numbers),
`rem` (`%`).

`jsnum::fmt`: `to_js_string` (`String(x)`), `parse_float`, `parse_int`, `parse_int_radix`,
`is_js_whitespace`.

`jsnum::coll`: `JsMap<K, V>` (`new get get_mut has set get_or_insert_with delete clear len is_empty
iter iter_mut keys values first`, `FromIterator`), `JsSet<T>` (`new has add delete clear len is_empty
iter first`, `FromIterator`), `NumKey` (number key with SameValueZero: `-0` ≡ `+0`, NaN ≡ NaN),
`sort_default(&mut [f64])` (bare `.sort()` on numbers: by string), `sort_default_str`, `cmp_utf16`,
`ordering(f64) -> Ordering` (a JS comparator's result). `slice::sort_by` is stable like V8's
TimSort, so `arr.sort(cmp)` is `v.sort_by(|a, b| ordering(cmp(a, b)))`.

The most used items are re-exported at the crate root (`jsnum::to_i32`, `jsnum::JsMap`, ...).

## V8 behaviour worth knowing

- `Math.sin`/`cos`: Node's V8 is built **without** `V8_USE_LIBM_TRIG_FUNCTIONS` (V8 can be built
  to use glibc-derived versions behind `--use-libm-trig-functions`; Node 22 has no such flag), so they
  are fdlibm's like every other function here.
- `Math.pow` and `**` are the same function in every tier (`base::ieee754::pow`, fdlibm `e_pow.c`):
  `pow(NaN, ±0) = 1`, `pow(±1, ±Infinity) = NaN`, `pow(-0, 0.5) = +0`, `pow(x, 0.5) = sqrt(x)` for
  `x ≥ +0`, `pow(x, 2) = x*x`, `pow(x, -1) = 1/x`. It is not correctly rounded and can differ from
  the platform libm (and from Rust's `powf`) in the last bit.
- `exp(1)` is special-cased to return exactly `Math.E` (the polynomial gets the last bit wrong).
- `Math.hypot` is not libm's `hypot`: Infinity wins over NaN, then NaN, then everything is divided by
  the largest |x|, squared, Kahan-summed, `sqrt(sum) * max`. `hypot(3, 4) == 5`, but in general it
  differs from `sqrt(a*a + b*b)` in the last bit.
- `Math.round(x)` is `c = ceil(x); c - 0.5 <= x ? c : c - 1`: `round(-2.5) = -2`, `round(-0.4) = -0`,
  `round(0.49999999999999994) = 0`.
- `String(x)`: shortest round-trip digits, but when `x` is exactly halfway between the two closest
  shortest candidates V8 rounds the last digit to even where Rust's formatter rounds up:
  `String(2**-25)` is `"2.9802322387695312e-8"` (Rust prints `...313e-8`). `to_js_string` corrects
  for this; it only happens for `x = m·2^-n` with `n ≤ 27`.
- `parseInt` with a radix other than 2, 4, 8, 10, 16, 32 accumulates in doubles and is inexact past
  2^53 (as the spec allows); `parse_int_radix` reproduces V8's accumulation.
