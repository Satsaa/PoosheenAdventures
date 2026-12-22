//! What the page's script calls.

use crate::wire;
use content::Content;
use pa_view::app::{self, Host};
use pa_view::demo::Demo;
use pa_view::{Maker, Settings, Switch, Took, Viewer, ZOOMS};
use serde::Serialize;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use web_sys::{HtmlCanvasElement, MessageEvent, Storage, Worker, WorkerOptions, WorkerType};
use winit::platform::web::WindowAttributesExtWebSys as _;
use winit::window::{Window, WindowAttributes};

const KEPT: &str = "poosheen.view";

/// The one place that says whose worlds are shown.
fn maker(content: Arc<Content>) -> Arc<dyn Maker> {
    Arc::new(Demo { content })
}

fn content() -> Result<Arc<Content>, JsError> {
    Content::embedded()
        .map(Arc::new)
        .map_err(|p| JsError::new(&p.join("\n")))
}

/// What the worker says.
enum Word {
    Doing(String),
    Done(Option<Box<core_::World>>),
}

#[derive(Default)]
struct Shared {
    wishes: Vec<(String, String)>,
    state: String,
}

thread_local! {
    static SHARED: RefCell<Shared> = RefCell::default();
}

#[derive(Serialize, Default)]
struct State<'a> {
    areas: Vec<&'a str>,
    area: usize,
    back: bool,
    zoom: usize,
    zooms: usize,
    hour: f32,
    playing: bool,
    lamps: bool,
    shadows: bool,
    particles: bool,
    density: i32,
    seed: String,
    events: Vec<(&'a str, &'a str, bool)>,
    progress: Option<&'a str>,
    following: bool,
    card: &'a str,
    /// Thousandths of a second this side of the card, smoothed.
    cpu: f64,
    things: usize,
    lights: usize,
    waiting: usize,
}

/// A worker at work, and the ears that must live as long as it does.
type Busy = (
    Worker,
    Closure<dyn FnMut(MessageEvent)>,
    Closure<dyn FnMut()>,
);

struct Page {
    canvas: HtmlCanvasElement,
    storage: Option<Storage>,
    saved: Settings,
    worker: Option<Busy>,
    words: Rc<RefCell<Vec<Word>>>,
    cpu: f64,
}

impl Page {
    fn start(&mut self, seed: u64) {
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let Ok(worker) = Worker::new_with_options("./worker.js", &options) else {
            self.words.borrow_mut().push(Word::Done(None));
            return;
        };
        let words = self.words.clone();
        let heard = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            let data = e.data();
            let word = data.as_string().map_or_else(
                || {
                    let bytes = js_sys::Uint8Array::new(&data).to_vec();
                    Word::Done(wire::read(&bytes).map(Box::new))
                },
                Word::Doing,
            );
            words.borrow_mut().push(word);
        });
        let words = self.words.clone();
        let broke = Closure::<dyn FnMut()>::new(move || words.borrow_mut().push(Word::Done(None)));
        worker.set_onmessage(Some(heard.as_ref().unchecked_ref()));
        worker.set_onerror(Some(broke.as_ref().unchecked_ref()));
        if worker.post_message(&seed.to_string().into()).is_err() {
            self.words.borrow_mut().push(Word::Done(None));
        }
        self.worker = Some((worker, heard, broke));
    }

    fn end(&mut self) {
        if let Some((worker, ..)) = self.worker.take() {
            worker.terminate();
        }
    }
}

fn grant(v: &mut Viewer, what: &str, value: &str) {
    let number = || value.parse::<f64>().ok();
    let middle = |v: &Viewer| {
        let (w, h) = v.window();
        (f64::from(w) / 2.0, f64::from(h) / 2.0)
    };
    match what {
        "lamps" => v.flip(Switch::Lamps),
        "shadows" => v.flip(Switch::Shadows),
        "particles" => v.flip(Switch::Particles),
        "playing" => v.flip(Switch::Playing),
        "event" => {
            v.flip_event(value);
        }
        "hour" => {
            if let Some(h) = number() {
                v.set_hour(h as f32);
            }
        }
        "density" => v.set_density(if v.settings.density == 32 { 16 } else { 32 }),
        "zoom" => {
            let (x, y) = middle(v);
            v.step_zoom(number().unwrap_or(0.0) as i32, x, y);
        }
        "area" => {
            if let Ok(i) = value.parse() {
                v.go(i, None);
            }
        }
        "back" => v.back(),
        "follow" => {
            if v.following().is_some() {
                v.follow(None);
            } else {
                let (x, y) = middle(v);
                v.follow_near(x, y);
            }
        }
        "seed" => {
            if let Ok(seed) = value.parse() {
                v.rebuild(seed);
            }
        }
        "stop" => v.give_up(),
        _ => {}
    }
}

impl Host for Page {
    fn window(&self) -> WindowAttributes {
        Window::default_attributes().with_canvas(Some(self.canvas.clone()))
    }

    fn turn(&mut self, v: &mut Viewer) {
        let wishes = SHARED.with_borrow_mut(|s| std::mem::take(&mut s.wishes));
        for (what, value) in wishes {
            grant(v, &what, &value);
        }
        // A worker busy with a world hears nothing, so stopping ends it.
        if v.stopping() && self.worker.is_some() {
            self.end();
            v.made(None);
        }
        let words = std::mem::take(&mut *self.words.borrow_mut());
        for word in words {
            match word {
                Word::Doing(w) => v.said(&w),
                Word::Done(world) => {
                    self.end();
                    v.made(world.map(|w| *w));
                }
            }
        }
        if self.worker.is_none()
            && let Some(seed) = v.wanted()
        {
            self.start(seed);
        }
        let now = Settings {
            hour: if v.settings.playing {
                self.saved.hour
            } else {
                v.settings.hour
            },
            ..v.settings.clone()
        };
        if now != self.saved {
            if let Some(s) = &self.storage {
                // Full or forbidden: then it is not remembered.
                let _ = s.set_item(KEPT, &now.write());
            }
            self.saved = now;
        }
    }

    fn drawn(&mut self, v: &Viewer, took: Option<Took>, card: &str) {
        let t = took.unwrap_or_default();
        self.cpu += (t.cpu.as_secs_f64() * 1e3 - self.cpu) * 0.05;
        let (areas, area) = v.areas();
        let s = &v.settings;
        let state = State {
            areas,
            area,
            back: v.can_go_back(),
            zoom: s.zoom,
            zooms: ZOOMS.len(),
            hour: s.hour,
            playing: s.playing,
            lamps: s.lamps,
            shadows: s.shadows,
            particles: s.particles,
            density: s.density,
            seed: s.seed.to_string(),
            events: v.events(),
            progress: v.progress(),
            following: v.following().is_some(),
            card,
            cpu: (self.cpu * 10.0).round() / 10.0,
            things: t.stats.sprites,
            lights: t.stats.lamps,
            waiting: t.stats.waiting,
        };
        let text = serde_json::to_string(&state).unwrap_or_default();
        SHARED.with_borrow_mut(|s| s.state = text);
    }

    fn failed(&mut self, why: &str) {
        let text = serde_json::json!({ "failed": why }).to_string();
        SHARED.with_borrow_mut(|s| s.state = text);
    }
}

/// Starts the viewer on a canvas.
///
/// # Errors
/// When the content is broken or the page has no window.
#[wasm_bindgen]
pub fn start(canvas: HtmlCanvasElement) -> Result<(), JsError> {
    console_error_panic_hook::set_once();
    let content = content()?;
    let storage = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
    let saved = storage
        .as_ref()
        .and_then(|s| s.get_item(KEPT).ok().flatten())
        .map_or_else(Settings::default, |t| Settings::read(&t));
    let host = Page {
        canvas,
        storage,
        saved: saved.clone(),
        worker: None,
        words: Rc::default(),
        cpu: 0.0,
    };
    let viewer = Viewer::new(content.clone(), maker(content), saved);
    app::run(host, viewer).map_err(|e| JsError::new(&e))
}

/// Wishes something of the viewer.
#[wasm_bindgen]
pub fn act(what: String, value: String) {
    SHARED.with_borrow_mut(|s| s.wishes.push((what, value)));
}

/// Everything the page shows, as JSON.
#[wasm_bindgen]
pub fn state() -> String {
    SHARED.with_borrow(|s| s.state.clone())
}

/// Makes a world, in a worker. `say` hears what is being done.
///
/// # Errors
/// When the content is broken.
#[wasm_bindgen]
pub fn make(seed: &str, say: &js_sys::Function) -> Result<Vec<u8>, JsError> {
    console_error_panic_hook::set_once();
    let tell = |w: &str| {
        let _ = say.call1(&JsValue::NULL, &w.into());
        true
    };
    Ok(maker(content()?)
        .make(seed.parse().unwrap_or(1), &tell)
        .map_or_else(Vec::new, |w| wire::write(&w)))
}
