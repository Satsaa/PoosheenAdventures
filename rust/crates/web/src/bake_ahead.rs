//! Baking in the page's workers (`globalThis.__poosheenPool`, see rust/build-wasm.mjs) ahead of the
//! sheets: the terrain atlas of a resolution before the renderer asks for it, and the sprites and
//! character frames the sheets have queued. What comes back is kept in `bake::pre` and taken by the
//! sheets in their own order, so they hold the same pixels in the same places; whatever has not come
//! back when it is due is baked on the page as before. Without workers nothing here does anything.

use bake::pre::{self, Job};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

thread_local! {
    /// sprite and character jobs out in a worker (by `pre::job_key`)
    static OUT: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
    /// atlas scales asked for already
    static ATLAS: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
    static NEXT: Cell<usize> = const { Cell::new(0) };
}

/// `(pool.call, pool.size)`
fn pool() -> Option<(js_sys::Function, usize)> {
    let p = js_sys::Reflect::get(&js_sys::global(), &"__poosheenPool".into()).ok()?;
    if p.is_null() || p.is_undefined() {
        return None;
    }
    let call = js_sys::Reflect::get(&p, &"call".into()).ok()?.dyn_into::<js_sys::Function>().ok()?;
    let size = js_sys::Reflect::get(&p, &"size".into()).ok()?.as_f64()? as usize;
    Some((call.bind0(&p), size.max(1)))
}

/// the worker for the next bake job: round the pool, leaving worker 0 (the generator's) when there
/// are others
fn next_worker(size: usize) -> usize {
    if size == 1 {
        return 0;
    }
    NEXT.with(|n| {
        let i = 1 + n.get() % (size - 1);
        n.set(n.get() + 1);
        i
    })
}

/// runs `job` in worker `w`; the promise resolves with the sprites' bytes (or rejects: no workers)
fn send(call: &js_sys::Function, w: usize, job: &Job) -> Option<js_sys::Promise> {
    let bytes = js_sys::Uint8Array::from(&canon::bin::to_bytes(job)[..]);
    let args = js_sys::Array::of1(&bytes);
    call.call3(&JsValue::NULL, &JsValue::from_f64(w as f64), &"worker_bake".into(), &args).ok()?.dyn_into().ok()
}

/// keeps what a job sent back
fn keep(job: &Job, v: &JsValue) {
    if let Some(b) = v.dyn_ref::<js_sys::Uint8Array>() {
        if let Ok(out) = canon::bin::from_bytes::<Vec<bake::Sprite>>(&b.to_vec()) {
            pre::store(job, out);
        }
    }
}

/// `then(ok, err)` on a promise, with both reactions run once
pub(crate) fn then(p: &js_sys::Promise, ok: impl FnOnce(JsValue) + 'static, err: impl FnOnce() + 'static) {
    let ok = Closure::once_into_js(ok);
    let err = Closure::once_into_js(move |_: JsValue| err());
    if let Ok(t) = js_sys::Reflect::get(p, &"then".into()) {
        let _ = t.unchecked_ref::<js_sys::Function>().call2(p, &ok, &err);
    }
}

/// The texel scale the renderer bakes its terrain atlas at for a `spriteResolution` (renderer
/// `use_resolution`).
pub fn atlas_scale(px_per_tile: f64) -> f64 {
    let p = if px_per_tile == 0.0 || px_per_tile.is_nan() { 16.0 } else { px_per_tile };
    if p >= 128.0 {
        8.0
    } else if p >= 64.0 {
        4.0
    } else if p >= 32.0 {
        2.0
    } else {
        1.0
    }
}

/// the renderer has baked the terrain atlas at `scale` itself (it keeps every atlas it bakes): it
/// will not ask for it again
pub fn baked(scale: f64) {
    ATLAS.with(|a| {
        let mut a = a.borrow_mut();
        if !a.contains(&scale) {
            a.push(scale);
        }
    });
}

/// Sends the terrain atlas at each of `scales` not asked for before to the workers, in pieces;
/// `None` without workers or when there is nothing to send, else a promise that settles once every
/// piece is kept (or the workers are gone).
pub fn atlas(scales: &[f64]) -> Option<js_sys::Promise> {
    let (call, size) = pool()?;
    let all = js_sys::Array::new();
    for &scale in scales {
        if ATLAS.with(|a| a.borrow().contains(&scale)) {
            continue;
        }
        ATLAS.with(|a| a.borrow_mut().push(scale));
        let n = pre::atlas_len(scale);
        // a few pieces per worker, so that a slow piece does not keep one waiting long
        let parts = 3 * size.saturating_sub(1).max(1);
        let step = n.div_ceil(parts).max(1);
        let mut from = 0;
        while from < n {
            let job = Job::Atlas { scale, from, to: (from + step).min(n) };
            from += step;
            let Some(p) = send(&call, next_worker(size), &job) else { continue };
            let done = js_sys::Promise::new(&mut |res, _| {
                let (res2, job) = (res.clone(), job.clone());
                then(
                    &p,
                    move |v| {
                        keep(&job, &v);
                        let _ = res2.call0(&JsValue::NULL);
                    },
                    move || {
                        let _ = res.call0(&JsValue::NULL);
                    },
                );
            });
            all.push(&done);
        }
    }
    (all.length() > 0).then(|| js_sys::Promise::all(&all))
}

/// Sprites and character frames the sheets have queued (in their order): those not out already go
/// to the workers, a few at a time; what no sheet waits for any more is dropped.
pub fn feed(jobs: Vec<Job>) {
    let Some((call, size)) = pool() else { return };
    let keys: Vec<String> = jobs.iter().map(pre::job_key).collect();
    let live: HashSet<&str> = keys.iter().map(String::as_str).collect();
    pre::retain(|k| live.contains(k));
    let cap = 2 * size.saturating_sub(1).max(1);
    // (the first is the one the page bakes next itself)
    for (job, key) in jobs.into_iter().zip(keys.iter()).skip(1) {
        if OUT.with(|o| o.borrow().len()) >= cap {
            break;
        }
        if OUT.with(|o| o.borrow().contains(key)) {
            continue;
        }
        let Some(p) = send(&call, next_worker(size), &job) else { return };
        OUT.with(|o| o.borrow_mut().insert(key.clone()));
        let (k1, k2) = (key.clone(), key.clone());
        then(
            &p,
            move |v| {
                OUT.with(|o| o.borrow_mut().remove(&k1));
                keep(&job, &v);
            },
            move || {
                OUT.with(|o| o.borrow_mut().remove(&k2));
            },
        );
    }
}

/// the worker's side: what `job` (`canon::bin` bytes of a [`Job`]) bakes, as bytes
pub fn run(job: &[u8]) -> Result<Vec<u8>, String> {
    let job: Job = canon::bin::from_bytes(job)?;
    Ok(canon::bin::to_bytes(&pre::run(&job)))
}
