//! A lost WebGL context, and its return (renderer.ts: `onLostEv`, `onRestoredEv`).
//!
//! The canvas's events only set flags here (and call `on_lost`); what the TS does to the renderer in
//! them (dropping the dimensions, `init()` again) happens at the renderer's next call, in [`poll`].
//!
//! [`poll`]: LitRenderer::poll

use super::LitRenderer;
use crate::sources::FrameSources;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// Shared with the canvas's event listeners.
#[derive(Default)]
pub(super) struct Ctx {
    pub lost: Cell<bool>,
    /// the context came back: init() at the next call
    restore: Cell<bool>,
    /// set when a lost context does not come back
    pub restore_failed: Cell<bool>,
    timer: Cell<i32>,
    pub on_lost: RefCell<Option<Rc<dyn Fn()>>>,
    pub on_restored: RefCell<Option<Rc<dyn Fn()>>>,
}

pub(super) type Listener = Closure<dyn FnMut(web_sys::Event)>;

fn call(f: &RefCell<Option<Rc<dyn Fn()>>>) {
    let f = f.borrow().clone();
    if let Some(f) = f {
        f();
    }
}

/// Listen to the canvas's `webglcontextlost` / `webglcontextrestored`.
pub(super) fn listen(canvas: &web_sys::HtmlCanvasElement, ctx: &Rc<Ctx>) -> Vec<Listener> {
    let c = ctx.clone();
    let lost = Closure::<dyn FnMut(web_sys::Event)>::new(move |e: web_sys::Event| {
        e.prevent_default();
        c.lost.set(true);
        let w = web_sys::window();
        if let Some(w) = &w {
            w.clear_timeout_with_handle(c.timer.get());
            let c2 = c.clone();
            let failed = Closure::once_into_js(move || {
                if c2.lost.get() {
                    c2.restore_failed.set(true);
                    call(&c2.on_lost);
                }
            });
            c.timer.set(w.set_timeout_with_callback_and_timeout_and_arguments_0(failed.unchecked_ref(), 4000).unwrap_or(0));
        }
        call(&c.on_lost);
    });
    let c = ctx.clone();
    let restored = Closure::<dyn FnMut(web_sys::Event)>::new(move |_e: web_sys::Event| c.restore.set(true));
    let _ = canvas.add_event_listener_with_callback("webglcontextlost", lost.as_ref().unchecked_ref());
    let _ = canvas.add_event_listener_with_callback("webglcontextrestored", restored.as_ref().unchecked_ref());
    vec![lost, restored]
}

impl<S: FrameSources> LitRenderer<S> {
    pub fn lost(&self) -> bool {
        self.ctx.lost.get()
    }
    pub fn restore_failed(&self) -> bool {
        self.ctx.restore_failed.get()
    }
    /// `onLost`
    pub fn set_on_lost(&self, f: Option<Rc<dyn Fn()>>) {
        *self.ctx.on_lost.borrow_mut() = f;
    }
    /// `onRestored`
    pub fn set_on_restored(&self, f: Option<Rc<dyn Fn()>>) {
        *self.ctx.on_restored.borrow_mut() = f;
    }

    /// What the context's events asked for: drop what lived in a lost context; init again once it is back.
    /// The renderer's calls do this first; a page that only asks `lost()` while the context is gone
    /// calls it each frame, or the context's return is never seen.
    pub fn poll(&mut self) {
        if self.ctx.lost.get() && !self.dims.is_empty() {
            self.dims.clear();
        }
        if !self.ctx.restore.replace(false) {
            return;
        }
        match self.init() {
            Ok(()) => {
                self.ctx.lost.set(false);
                self.ctx.restore_failed.set(false);
                if let Some(w) = web_sys::window() {
                    w.clear_timeout_with_handle(self.ctx.timer.get());
                }
                call(&self.ctx.on_restored);
            }
            Err(e) => {
                web_sys::console::error_1(&e.into());
                self.ctx.restore_failed.set(true);
            }
        }
    }

    pub(super) fn remove_listeners(&self) {
        if let [lost, restored] = &self.listeners[..] {
            let _ = self.canvas.remove_event_listener_with_callback("webglcontextlost", lost.as_ref().unchecked_ref());
            let _ = self.canvas.remove_event_listener_with_callback("webglcontextrestored", restored.as_ref().unchecked_ref());
        }
    }
}
