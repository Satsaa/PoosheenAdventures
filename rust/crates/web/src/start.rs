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

/// in the generator worker: the world of `seed` and `settings` (JSON) as `canon::bin` bytes,
/// reporting its stages to `progress` (a function of one text) when there is one (see `gen_worker.rs`)
#[wasm_bindgen]
pub fn worker_generate(seed: &str, settings: &str, progress: Option<js_sys::Function>) -> Result<Vec<u8>, JsValue> {
    crate::gen_worker::generate_bytes(seed, settings, progress).map_err(|e| JsValue::from_str(&e))
}

/// in the generator worker: one world of the Checks tab's batch (see `gen_worker::check_bytes`)
#[wasm_bindgen]
pub fn worker_check(seed: &str, settings: &str) -> Result<Vec<u8>, JsValue> {
    crate::gen_worker::check_bytes(seed, settings).map_err(|e| JsValue::from_str(&e))
}

/// in a bake worker: what a `bake::pre::Job` (`canon::bin` bytes) bakes (see `bake_ahead.rs`)
#[wasm_bindgen]
pub fn worker_bake(job: &[u8]) -> Result<Vec<u8>, JsValue> {
    crate::bake_ahead::run(job).map_err(|e| JsValue::from_str(&e))
}

/// a world is asked for and not up yet (the page goes on working meanwhile, see `gen_worker.rs`),
/// or the page holds still for a bake (see `hold.rs`)
#[wasm_bindgen]
pub fn busy() -> bool {
    crate::hold::busy() || crate::gen_worker::running()
}

/// see [`crate::app::probe`]
#[wasm_bindgen]
pub fn probe() -> Vec<f64> {
    crate::app::probe()
}
