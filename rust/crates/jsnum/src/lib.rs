//! JavaScript (V8 12.4 / Node 22) number semantics in Rust, bit for bit, except `Math`'s
//! transcendental functions.
//!
//! - [`math`]: every `Math.*` (the `libm` crate for the transcendental ones and `hypot`, so the
//!   results are the same on every platform and in wasm; JS `round`, `min`/`max` with NaN and `-0`).
//! - [`conv`]: ToInt32/ToUint32, the bitwise operators, `Math.imul`, typed-array stores, `%`.
//! - [`fmt`]: `String(x)`, `parseFloat`, `parseInt`.
//! - [`coll`]: `JsMap`/`JsSet` (insertion order), default sort.
//!
//! All but the `libm` functions are verified by a differential fuzz against Node: see `README.md`.

#![forbid(unsafe_code)]

pub mod coll;
pub mod conv;
pub mod fmt;
pub mod math;

pub use coll::{cmp_utf16, ordering, sort_default, sort_default_str, JsMap, JsSet, NumKey};
pub use conv::{
    imul, rem, shl, shr, to_i16, to_i32, to_i8, to_u16, to_u32, to_u8, to_u8_clamped, ushr,
};
pub use fmt::{parse_float, parse_int, parse_int_radix, to_fixed, to_js_string};
pub use math::fround;
