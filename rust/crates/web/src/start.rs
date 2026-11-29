//! `start()`: the page's entry point, called by the loader (rust/build-wasm.mjs) once the wasm is in.

use wasm_bindgen::prelude::*;

/// installs `pcore::env` from the browser's own clock and random numbers, then runs the page
#[wasm_bindgen]
pub fn start() {
    let perf = crate::dom::win().performance().expect("performance");
    pcore::env::install(pcore::env::Env {
        random: Box::new(js_sys::Math::random),
        date_now: Box::new(js_sys::Date::now),
        perf_now: Box::new(move || perf.now()),
    });
    crate::app::start_page();
}

/// see [`crate::app::probe`]
#[wasm_bindgen]
pub fn probe() -> Vec<f64> {
    crate::app::probe()
}
