//! What the TS takes from the browser and is not deterministic: `Math.random`, `Date.now`,
//! `performance.now`. Ported code takes them from here; the page installs the real ones, the parity
//! harness installs seeded or fixed ones (as it does for the TS engine).

use std::cell::RefCell;

pub struct Env {
    pub random: Box<dyn FnMut() -> f64>,
    pub date_now: Box<dyn FnMut() -> f64>,
    pub perf_now: Box<dyn FnMut() -> f64>,
}

impl Default for Env {
    fn default() -> Self {
        // fixed values until something installs the real ones
        Self { random: Box::new(|| 0.5), date_now: Box::new(|| 0.0), perf_now: Box::new(|| 0.0) }
    }
}

thread_local! {
    static ENV: RefCell<Env> = RefCell::new(Env::default());
}

pub fn install(e: Env) {
    ENV.with(|k| *k.borrow_mut() = e);
}
/// `Math.random()`
pub fn random() -> f64 {
    ENV.with(|k| (k.borrow_mut().random)())
}
/// `Date.now()`
pub fn date_now() -> f64 {
    ENV.with(|k| (k.borrow_mut().date_now)())
}
/// `performance.now()`
pub fn perf_now() -> f64 {
    ENV.with(|k| (k.borrow_mut().perf_now)())
}
