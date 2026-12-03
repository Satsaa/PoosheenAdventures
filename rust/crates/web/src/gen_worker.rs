//! Generating a world off the main thread: the loader (rust/build-wasm.mjs) runs this same wasm in a
//! worker and offers it as `globalThis.__poosheenPool`; the world comes back as `canon::bin` bytes,
//! which read back to exactly the same value. While it is out, the page holds still (see `hold.rs`).
//! Without a pool (no workers, or they failed), the world is generated right here, as before.

use pcore::types::World;
use std::cell::{Cell, RefCell};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    static INLINE: Cell<u32> = const { Cell::new(0) };
    /// a world asked for ahead (see [`prefetch`]): its seed, settings text and the worker's promise
    static AHEAD: RefCell<Option<(String, String, js_sys::Promise)>> = const { RefCell::new(None) };
}

/// The worker's side: the world of `seed` and `settings` (a JSON text), as `canon::bin` bytes.
/// Its `stats.ms` is the worker's (the main thread puts its own in, see [`generate`]).
pub fn generate_bytes(seed: &str, settings: &str) -> Result<Vec<u8>, String> {
    let settings: canon::serde_json::Value = canon::serde_json::from_str(settings).map_err(|e| e.to_string())?;
    let mut w = gen::index::generate_world(seed, Some(&settings))?;
    // Build the first far-view swatches beside the world. The UI can upload
    // its initial map without baking thousands of textures on the event loop.
    for dim in &mut w.dims {
        if let Some(bytes) = &mut dim.terrain_tiles {
            let mut layer = pterrain::art::Layer::decode(bytes)?;
            layer.prepare_overview();
            *bytes = canon::U8a(layer.encode());
        }
    }
    Ok(canon::bin::to_bytes(&w))
}

/// `f`, with any world it asks for generated right here: for callers that go on after the request
/// and must find the new world in place, as they would after the TS page's synchronous `generate`.
pub fn inline<R>(f: impl FnOnce() -> R) -> R {
    INLINE.with(|c| c.set(c.get() + 1));
    let r = f();
    INLINE.with(|c| c.set(c.get() - 1));
    r
}

/// inside [`inline`]: work the caller goes on from is done right here
pub fn inlined() -> bool {
    INLINE.with(Cell::get) > 0
}

fn pool() -> Option<js_sys::Function> {
    let p = js_sys::Reflect::get(&js_sys::global(), &"__poosheenPool".into()).ok()?;
    if p.is_null() || p.is_undefined() {
        return None;
    }
    js_sys::Reflect::get(&p, &"generate".into()).ok()?.dyn_into::<js_sys::Function>().ok().map(|f| f.bind0(&p))
}

fn request(f: &js_sys::Function, seed: &str, text: &str) -> Option<js_sys::Promise> {
    f.call2(&JsValue::NULL, &JsValue::from_str(seed), &JsValue::from_str(text)).ok()?.dyn_into().ok()
}

/// Starts making the world of `seed` and `settings` in the worker before the page asks for it (the
/// first one, while the page builds itself): a [`generate`] of the same seed and settings then takes
/// it. A world depends on nothing else, so it is the world that request would have made.
pub fn prefetch(seed: &str, settings: &canon::serde_json::Value) {
    let Some(f) = pool() else { return };
    let text = canon::serde_json::to_string(settings).expect("settings JSON");
    if let Some(p) = request(&f, seed, &text) {
        AHEAD.with(|a| *a.borrow_mut() = Some((seed.to_string(), text, p)));
    }
}

/// `generateWorld(seed, settings)`, then `done` with the world. In a worker where there is one: the
/// page holds every callback until `done` has run. `stats.ms` is then the time from this request to
/// the reply, on the page's own clock (which is what the TS page measures around its synchronous call).
pub fn generate(seed: &str, settings: &canon::serde_json::Value, done: impl FnOnce(Result<World, String>) + 'static) {
    let here = |seed: &str| gen::index::generate_world(seed, Some(settings));
    let ahead = AHEAD.with(|a| a.borrow_mut().take());
    let f = if INLINE.with(Cell::get) > 0 { None } else { pool() };
    let Some(f) = f else { return done(here(seed)) };
    let text = canon::serde_json::to_string(settings).expect("settings JSON");
    let p = match ahead {
        Some((s, t, p)) if s == seed && t == text => Some(p),
        _ => request(&f, seed, &text),
    };
    let Some(p) = p else { return done(here(seed)) };
    crate::hold::begin();
    let t0 = pcore::env::date_now();
    let done = std::rc::Rc::new(std::cell::RefCell::new(Some(done)));
    let (d1, d2) = (done.clone(), done);
    let ok = Closure::once_into_js(move |v: JsValue| {
        let r = match v.dyn_into::<js_sys::Uint8Array>() {
            Ok(b) => canon::bin::from_bytes::<World>(&b.to_vec()).map(|mut w| {
                w.stats.ms = pcore::env::date_now() - t0;
                w
            }),
            Err(e) => Err(e.as_string().unwrap_or_else(|| "generation failed".into())),
        };
        if let Some(d) = d1.borrow_mut().take() {
            d(r);
        }
        crate::hold::end();
    });
    // the worker is gone (the loader has logged it): this one is made here after all
    let seed2 = seed.to_string();
    let bad = Closure::once_into_js(move |_: JsValue| {
        let settings: canon::serde_json::Value = canon::serde_json::from_str(&text).expect("settings JSON");
        let r = gen::index::generate_world(&seed2, Some(&settings)).map(|mut w| {
            w.stats.ms = pcore::env::date_now() - t0;
            w
        });
        if let Some(d) = d2.borrow_mut().take() {
            d(r);
        }
        crate::hold::end();
    });
    if let Ok(then) = js_sys::Reflect::get(&p, &"then".into()) {
        let _ = then.unchecked_ref::<js_sys::Function>().call2(&p, &ok, &bad);
    }
}
