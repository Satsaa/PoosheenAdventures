//! The host's `Math` (wasm builds): see the note in `math/mod.rs`.

#[inline]
pub fn exp(x: f64) -> f64 {
    js_sys::Math::exp(x)
}
#[inline]
pub fn expm1(x: f64) -> f64 {
    js_sys::Math::expm1(x)
}
#[inline]
pub fn log(x: f64) -> f64 {
    js_sys::Math::log(x)
}
#[inline]
pub fn log10(x: f64) -> f64 {
    js_sys::Math::log10(x)
}
#[inline]
pub fn log1p(x: f64) -> f64 {
    js_sys::Math::log1p(x)
}
#[inline]
pub fn log2(x: f64) -> f64 {
    js_sys::Math::log2(x)
}
#[inline]
pub fn cosh(x: f64) -> f64 {
    js_sys::Math::cosh(x)
}
#[inline]
pub fn sinh(x: f64) -> f64 {
    js_sys::Math::sinh(x)
}
#[inline]
pub fn tanh(x: f64) -> f64 {
    js_sys::Math::tanh(x)
}
#[inline]
pub fn acos(x: f64) -> f64 {
    js_sys::Math::acos(x)
}
#[inline]
pub fn acosh(x: f64) -> f64 {
    js_sys::Math::acosh(x)
}
#[inline]
pub fn asin(x: f64) -> f64 {
    js_sys::Math::asin(x)
}
#[inline]
pub fn asinh(x: f64) -> f64 {
    js_sys::Math::asinh(x)
}
#[inline]
pub fn atan(x: f64) -> f64 {
    js_sys::Math::atan(x)
}
#[inline]
pub fn atanh(x: f64) -> f64 {
    js_sys::Math::atanh(x)
}
#[inline]
pub fn cbrt(x: f64) -> f64 {
    js_sys::Math::cbrt(x)
}
#[inline]
pub fn cos(x: f64) -> f64 {
    js_sys::Math::cos(x)
}
#[inline]
pub fn sin(x: f64) -> f64 {
    js_sys::Math::sin(x)
}
#[inline]
pub fn tan(x: f64) -> f64 {
    js_sys::Math::tan(x)
}
#[inline]
pub fn atan2(a: f64, b: f64) -> f64 {
    js_sys::Math::atan2(a, b)
}
#[inline]
pub fn pow(a: f64, b: f64) -> f64 {
    js_sys::Math::pow(a, b)
}
