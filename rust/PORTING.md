# Porting rules

The Rust engine must produce **exactly** what the TS in `demo/src` produces: same bytes, same floats
(bit for bit), same GL calls, same pixels, same DOM. The parity harness (`parity/`) checks it. These
rules are how you get there; read `PLAN.md` for the why.

## Structure

- One Rust module per TS module, same name in snake_case (`stackFeatures.ts` -> `stack_features.rs`),
  in the crate the plan assigns. Same functions, same names in snake_case, same order in the file.
- Port **line by line**: same statements, same order of operations, same loop order and bounds, same
  early exits. Carry the comments over (they explain the rules, not the language).
- Things in the world (tiles, props, items, biomes, creatures, entrances) are **data in `content`**.
  Code asks the registry (`tile(g).liquid`); it never matches on an id outside `content`.
- No new abstractions in a port. If you need a shared helper, it goes in a shared crate (`jsnum`,
  `pcore`, `content`) and you say so in your report. No duplicated logic: if two places share a rule,
  one function holds it.
- Clippy clean (`cargo clippy --all-targets -- -D warnings`). Split files that pass ~600 lines by
  responsibility.

## Numbers (`jsnum`)

- A TS `number` is `f64`. Integer-valued numbers used as indices are converted where they are used
  (`as usize` only after the value is known integral and in range, exactly as JS would index).
- Typed arrays keep their element type: `Uint8Array` -> `u8` written with `jsnum::to_u8`,
  `Uint8ClampedArray` -> `to_u8_clamped`, `Int8Array` -> `to_i8`, `Int16Array` -> `to_i16`,
  `Int32Array` -> `to_i32`, `Uint32Array` -> `to_u32`, `Float32Array` -> `jsnum::fround`. Never `as`.
- **Every `Math.*` goes through `jsnum::math`** (`sin`, `cos`, `exp`, `log`, `pow`, `atan2`, `hypot`,
  `log2`, `sqrt`, `round`, `floor`, `ceil`, `sign`, `min`, `max`, `abs`, `trunc`), never `f64::sin` &
  co. (std goes to the platform's libm, which differs between platforms in the last bit). The
  transcendental ones are the `libm` crate's, the same bits natively and in wasm; they are no longer
  V8's, so they do not match the TS. `Math.min/max` with NaN and `-0`, and `Math.round` (half up),
  follow JS; use the `jsnum` ones.
- `x | 0` -> `to_i32(x)`, `x >>> 0` -> `to_u32(x)`, `Math.imul` -> `imul`, `<<`/`>>`/`>>>` on
  numbers -> the `jsnum` shift helpers (they coerce first).
- `%` on numbers -> `jsnum::rem` (same as Rust `%` on f64, kept explicit).
- Never reorder or fuse float arithmetic: `a + b + c` is `(a + b) + c`; no `mul_add`; no algebraic
  "simplification"; constants written as in TS (`1 / 3`, not `0.333...`).
- Number to string (`${x}`, `String(x)`, `+ ''`): `jsnum::to_js_string`. Keys built from numbers
  (`'g:' + g`, `` `wl:${...}` ``) must use it.
- `Math.random`, `Date.now`, `performance.now`: never called directly. Take them from the injected
  `pcore::env` (parity runs seed it).

## Collections

- `Map`/`Set` -> `jsnum::JsMap`/`JsSet` (insertion order; deleting then re-adding moves to the end).
  A plain `HashMap` only where the TS never iterates it, and say so in a comment.
- `Object.keys/entries` over a record: check the key order JS uses (integer-like keys first,
  ascending, then insertion order) and reproduce it.
- `arr.sort(cmp)`: stable `sort_by` with the same comparator. A bare `.sort()` on numbers sorts them
  as strings: `jsnum::sort_default`. If a comparator can return NaN or is inconsistent, stop and report.
- Arrays that TS grows with `push` are `Vec`; holes and `undefined` are `Option`.

## Testing

- Your stages are green when `node parity/run.mjs --stage <name>` reports zero differences over the
  full matrix. Feed your stage the TS-made input of the stage before (`--golden-in`) so you never wait
  on another port.
- Report the first divergence you can't explain instead of papering over it. Never special-case a
  seed, a value or a tolerance to get green.
- Bugs found in the TS are reported, not fixed in one engine only.
