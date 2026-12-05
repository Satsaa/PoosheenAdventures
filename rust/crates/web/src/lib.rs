//! The page's entry point (wasm-bindgen). The GL parity harness: [`GlReplay`] replays a capture of the
//! TS renderer on the Rust one (see `gl::replay`), with the capture's answers (`new`) or the Rust
//! engine's, checked against them (`checked`).

pub mod app;
pub mod app_controls;
pub mod app_dark;
pub mod app_generate;
pub mod app_moves;
pub mod bake_ahead;
pub mod chunk_worker;
pub mod dom;
pub mod gen_status;
pub mod gen_worker;
pub mod hold;
pub mod json;
pub mod map_api;
pub mod map_depth;
pub mod map_frame;
pub mod map_input;
pub mod map_overlay;
pub mod map_state;
pub mod map_view;
pub mod pins;
pub mod start;
pub mod ui;

use gl::checked::CheckedSources;
use gl::golden::GoldenSources;
use gl::replay::Replay;
use wasm_bindgen::prelude::*;

enum R {
    Golden(Box<Replay<GoldenSources>>),
    Checked(Box<Replay<CheckedSources>>),
}

#[wasm_bindgen]
pub struct GlReplay(R);

fn canvas() -> Result<web_sys::HtmlCanvasElement, JsValue> {
    // a panic is written to the console (the page then stops)
    std::panic::set_hook(Box::new(|p| web_sys::console::error_1(&format!("panic: {p}").into())));
    let doc = web_sys::window().and_then(|w| w.document()).ok_or("no document")?;
    let canvas: web_sys::HtmlCanvasElement = doc.create_element("canvas")?.dyn_into()?;
    doc.body().ok_or("no body")?.append_child(&canvas)?;
    Ok(canvas)
}

fn bins_of(bins: js_sys::Function) -> gl::replay::Bins {
    Box::new(move |sha: &str| -> Option<Vec<u8>> {
        let v = bins.call1(&JsValue::NULL, &JsValue::from_str(sha)).ok()?;
        v.dyn_into::<js_sys::Uint8Array>().ok().map(|a| a.to_vec())
    })
}

#[wasm_bindgen]
impl GlReplay {
    /// `new GlReplay(bins)`: the renderer on the capture's answers. `bins(sha)` gives the bytes of a
    /// big typed array of the capture (a `Uint8Array`), or undefined.
    #[wasm_bindgen(constructor)]
    pub fn new(bins: js_sys::Function) -> Result<GlReplay, JsValue> {
        Ok(GlReplay(R::Golden(Box::new(Replay::new(canvas()?, bins_of(bins), GoldenSources::default())))))
    }

    /// `GlReplay.checked(bins, seed, settings)`: the renderer on the Rust engine's answers (bake and
    /// render crates, over the world the Rust generator makes from `seed` and `settings`, a JSON text
    /// or undefined for the defaults), each checked against the capture's.
    pub fn checked(bins: js_sys::Function, seed: &str, settings: Option<String>) -> Result<GlReplay, JsValue> {
        let settings: Option<canon::serde_json::Value> = settings.map(|s| canon::serde_json::from_str(&s)).transpose().map_err(|e| e.to_string())?;
        let world = gen::index::generate_world(seed, settings.as_ref())?;
        Ok(GlReplay(R::Checked(Box::new(Replay::new(canvas()?, bins_of(bins), CheckedSources::new(world))))))
    }

    /// One line of the capture's inputs.jsonl; throws what the Rust renderer did differently.
    pub fn line(&mut self, text: &str) -> Result<(), JsValue> {
        match &mut self.0 {
            R::Golden(r) => r.line(text),
            R::Checked(r) => r.line(text),
        }
        .map_err(|e| JsValue::from_str(&e))
    }

    /// The renderer's WebGL2 context (undefined before the renderer is made).
    pub fn gl(&self) -> JsValue {
        let g = match &self.0 {
            R::Golden(r) => r.gl(),
            R::Checked(r) => r.gl(),
        };
        g.map(|g| JsValue::from(g.clone())).unwrap_or(JsValue::UNDEFINED)
    }

    /// checked mode: `[calls answered by the engine (and checked), calls answered by the capture alone]`
    pub fn counts(&self) -> Vec<f64> {
        match &self.0 {
            R::Golden(_) => vec![],
            R::Checked(r) => r.sources().map_or(vec![], |s| vec![s.checked as f64, s.golden_only as f64]),
        }
    }
}
