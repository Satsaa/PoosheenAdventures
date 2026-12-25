//! A browser may take the WebGL context of a canvas away and give a new one later. The graphics library does not notice
//! and goes on drawing to nothing.

use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use web_sys::{Event, EventTarget};

/// Follows the contexts of one canvas, which are numbered.
pub struct Contexts(Rc<Cell<(u32, bool)>>);

impl Contexts {
    pub fn of(canvas: &EventTarget) -> Self {
        let now = Rc::new(Cell::new((0, true)));
        let lost = now.clone();
        listen(canvas, "webglcontextlost", move |e| {
            // Else there would never be another.
            e.prevent_default();
            lost.set((lost.get().0 + 1, false));
        });
        let back = now.clone();
        listen(canvas, "webglcontextrestored", move |_| {
            back.set((back.get().0, true));
        });
        Self(now)
    }

    /// The number of the one there is.
    pub fn now(&self) -> Option<u32> {
        let (number, there) = self.0.get();
        there.then_some(number)
    }
}

/// Listens for as long as the canvas exists.
fn listen(canvas: &EventTarget, what: &str, hear: impl FnMut(Event) + 'static) {
    let hear = Closure::<dyn FnMut(Event)>::new(hear);
    // Without it a lost context is only not noticed.
    let _ = canvas.add_event_listener_with_callback(what, hear.as_ref().unchecked_ref());
    hear.forget();
}
