//! The page's entry point (wasm-bindgen). For now it exports the GL parity harness: [`GlReplay`]
//! replays a capture of the TS renderer on the Rust one (see `gl::replay`).

pub mod app;
pub mod app_controls;
pub mod dom;
pub mod engine;
pub mod json;
pub mod map_api;
pub mod map_frame;
pub mod map_input;
pub mod map_view;
pub mod pins;
pub mod start;
pub mod ui;

use wasm_bindgen::prelude::*;

/// `new GlReplay(bins)`: `bins(sha)` gives the bytes of a big typed array of the capture
/// (a `Uint8Array`), or undefined.
#[wasm_bindgen]
pub struct GlReplay(gl::replay::Replay);

#[wasm_bindgen]
impl GlReplay {
    #[wasm_bindgen(constructor)]
    pub fn new(bins: js_sys::Function) -> Result<GlReplay, JsValue> {
        let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
        let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
        doc.body().ok_or("no body")?.append_child(&canvas)?;
        let get = move |sha: &str| -> Option<Vec<u8>> {
            let v = bins.call1(&JsValue::NULL, &JsValue::from_str(sha)).ok()?;
            v.dyn_into::<js_sys::Uint8Array>().ok().map(|a| a.to_vec())
        };
        Ok(GlReplay(gl::replay::Replay::new(canvas, Box::new(get))))
    }

    /// One line of the capture's inputs.jsonl; throws what the Rust renderer did differently.
    pub fn line(&mut self, text: &str) -> Result<(), JsValue> {
        self.0.line(text).map_err(|e| JsValue::from_str(&e))
    }

    /// The renderer's WebGL2 context (undefined before the renderer is made).
    pub fn gl(&self) -> JsValue {
        self.0.gl().map(|g| JsValue::from(g.clone())).unwrap_or(JsValue::UNDEFINED)
    }
}
