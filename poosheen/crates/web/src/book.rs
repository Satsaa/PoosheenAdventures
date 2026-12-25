//! The book as a page's script has it, in a worker or, without one, beside the picture.

use crate::wire;
use content::Content;
use pa_view::Worlds;
use pa_view::book::{Book as Inner, Image};
use std::sync::Arc;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Book {
    inner: Inner,
}

/// Width, height and how many drawings are still to come, four bytes each, then the pixels.
pub fn bytes(i: &Image) -> Vec<u8> {
    let mut out = Vec::with_capacity(i.rgba.len() + 12);
    for n in [i.w, i.h, i.waiting] {
        out.extend((n as u32).to_le_bytes());
    }
    out.extend(&i.rgba);
    out
}

#[wasm_bindgen]
impl Book {
    /// # Errors
    /// When the content is broken.
    #[wasm_bindgen(constructor)]
    pub fn new() -> Result<Self, JsError> {
        console_error_panic_hook::set_once();
        Inner::new(Content::embedded_files(), &|c| Arc::new(Worlds::new(c)))
            .map(|inner| Self { inner })
            .map_err(|p| JsError::new(&p.join("\n")))
    }

    /// Opens it for a world, as `page::world` gives it.
    pub fn open(&mut self, world: &[u8]) -> bool {
        let found = wire::read(world);
        let any = found.is_some();
        self.inner.open(found.unwrap_or_default());
        any
    }

    pub fn index(&mut self, step: usize) -> Option<String> {
        self.inner.index(step)
    }

    pub fn entry(&mut self, id: &str, time: f64) -> Option<String> {
        self.inner.entry(id, time)
    }

    pub fn show(&mut self, id: &str, variant: usize, clip: &str, view: usize) -> Option<String> {
        self.inner.show(id, variant, clip, view)
    }

    pub fn frame(&mut self, seconds: f64, patience: f64) -> Option<Vec<u8>> {
        self.inner.frame(seconds, patience).as_ref().map(bytes)
    }

    pub fn thumb(&mut self, id: &str) -> Option<Vec<u8>> {
        self.inner.thumb(id).as_ref().map(bytes)
    }
}
