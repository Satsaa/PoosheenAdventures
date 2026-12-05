//! While a resolution's terrain is baked off the main thread, the page holds still as the TS page
//! does while its synchronous call runs: every callback the browser makes into the page (events,
//! timers, animation frames, observers, promise reactions; see `dom.rs`) waits, in order, until the
//! result is in, and then runs as it would have run after the synchronous call. Only the waiting
//! moved to a worker. (A world being generated holds nothing: see `gen_worker.rs`.)
//!
//! [`begin`] marks work in flight; [`end`] applies nothing itself: the caller applies the result
//! first, then calls it, and the held callbacks run until one of them starts more work.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

thread_local! {
    static BUSY: Cell<u32> = const { Cell::new(0) };
    static HELD: RefCell<VecDeque<Box<dyn FnOnce()>>> = RefCell::new(VecDeque::new());
}

/// work is in flight
pub fn busy() -> bool {
    BUSY.with(Cell::get) > 0
}

/// `f` now, or after the work in flight (behind whatever is already held). Held callbacks only
/// build up while busy and are drained by [`end`] before anything else runs, so "now" is right
/// whenever nothing is in flight (including a callback one of them sets off synchronously).
pub fn when_idle(f: impl FnOnce() + 'static) {
    if busy() {
        HELD.with(|h| h.borrow_mut().push_back(Box::new(f)));
    } else {
        f();
    }
}

pub fn begin() {
    BUSY.with(|b| b.set(b.get() + 1));
}

/// the result is in (and applied): run what was held, in order, until one of them starts more work
pub fn end() {
    BUSY.with(|b| b.set(b.get().saturating_sub(1)));
    while !busy() {
        let Some(f) = HELD.with(|h| h.borrow_mut().pop_front()) else { break };
        f();
    }
    if !busy() {
        idle_hook();
    }
}

/// a hook for the UI gate: it reads the WebGL canvas in the task that drew it (after a bake the
/// page held still for, and after a new world is up)
pub fn idle_hook() {
    if let Ok(f) = js_sys::Reflect::get(&js_sys::global(), &"__poosheenIdle".into()) {
        if let Some(f) = wasm_bindgen::JsCast::dyn_ref::<js_sys::Function>(&f) {
            let _ = f.call0(&wasm_bindgen::JsValue::NULL);
        }
    }
}
