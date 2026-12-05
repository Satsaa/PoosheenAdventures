//! Generating a world off the main thread: the loader (rust/build-wasm.mjs) runs this same wasm in a
//! worker and offers it as `globalThis.__poosheenPool`; the world comes back as `canon::bin` bytes,
//! which read back to exactly the same value. The page goes on working meanwhile, on the world it
//! has: nothing waits for a generation.
//!
//! One generation counts at a time, the latest asked for ([`generate`]). Asking again, or
//! [`stop`], ends the one that is out: its worker is terminated and replaced (a run inside wasm
//! cannot be interrupted any other way) and its result is never delivered. While it runs, the
//! worker posts the generator's progress reports (`gen::progress`), folded here into one
//! [`report`] the page shows.
//!
//! Without a pool (no workers in this browser, their script refused, or they died), the world is
//! generated on the page: [`state`] is then [`State::Page`], which the page says in its status.

use gen::progress::{Event, Progress, Report, Sink, StageId};
use pcore::types::World;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;

/// What the latest generation asked for is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// nothing is asked for
    Idle,
    /// a world is about to be asked for (the page waits a moment for a slider to come to rest)
    Waiting,
    /// it is out in the worker
    Worker,
    /// there is no worker: it is generated on the page, which cannot respond until it is done
    Page,
    /// the world has come back and the page is putting it up
    Arrived,
}

thread_local! {
    /// the latest request; what an older one sends back is dropped
    static RUN: Cell<u64> = const { Cell::new(0) };
    static STATE: Cell<State> = const { Cell::new(State::Idle) };
    static REPORT: RefCell<Report> = RefCell::new(Report::default());
    /// called when [`report`] or [`state`] changed
    static LISTENER: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// a world asked for ahead (see [`prefetch`]): its seed, settings text, the worker's promise and its run
    static AHEAD: RefCell<Option<(String, String, js_sys::Promise, u64)>> = const { RefCell::new(None) };
}

/// A sink in the worker: every event goes to the page as one line (`gen::progress::to_wire`).
struct Post(js_sys::Function);

impl Sink for Post {
    fn report(&self, e: &Event) {
        let _ = self.0.call1(&JsValue::NULL, &JsValue::from_str(&gen::progress::to_wire(e)));
    }
}

/// The worker's side: the world of `seed` and `settings` (a JSON text), as `canon::bin` bytes,
/// reporting its stages to `post`. Its `stats.ms` is the worker's (the main thread puts its own in,
/// see [`generate`]).
pub fn generate_bytes(seed: &str, settings: &str, post: Option<js_sys::Function>) -> Result<Vec<u8>, String> {
    let settings: canon::serde_json::Value = canon::serde_json::from_str(settings).map_err(|e| e.to_string())?;
    let progress = post.map_or_else(Progress::default, |f| Progress::to(Rc::new(Post(f))));
    let mut w = gen::index::generate_world_reporting(seed, Some(&settings), &progress)?;
    progress.stage(StageId::Pack);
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

/// The worker's side of the Checks tab's batch: `[the world is valid, it took one attempt]`.
pub fn check_bytes(seed: &str, settings: &str) -> Result<Vec<u8>, String> {
    let settings: canon::serde_json::Value = canon::serde_json::from_str(settings).map_err(|e| e.to_string())?;
    let w = gen::index::generate_world(seed, Some(&settings))?;
    Ok(vec![u8::from(w.ok), u8::from(w.stats.attempts == 1)])
}

fn pool_fn(name: &str) -> Option<js_sys::Function> {
    let p = js_sys::Reflect::get(&js_sys::global(), &"__poosheenPool".into()).ok()?;
    if p.is_null() || p.is_undefined() {
        return None;
    }
    js_sys::Reflect::get(&p, &name.into()).ok()?.dyn_into::<js_sys::Function>().ok().map(|f| f.bind0(&p))
}

/// there are workers to generate in
pub fn has_worker() -> bool {
    pool_fn("generate").is_some()
}

/// why there are no workers, as the loader found it (empty when there are, or it gave no reason)
pub fn no_worker_reason() -> String {
    js_sys::Reflect::get(&js_sys::global(), &"__poosheenNoWorkers".into()).ok().and_then(|v| v.as_string()).unwrap_or_default()
}

pub fn state() -> State {
    STATE.with(Cell::get)
}

/// a world is asked for and not up yet
pub fn running() -> bool {
    state() != State::Idle
}

/// where the latest generation stands
pub fn report() -> Report {
    REPORT.with(|r| r.borrow().clone())
}

/// `f` is called whenever [`report`] or [`state`] changes (one listener: the page's status)
pub fn on_change(f: impl Fn() + 'static) {
    LISTENER.with(|l| *l.borrow_mut() = Some(Rc::new(f)));
}

fn changed() {
    let f = LISTENER.with(|l| l.borrow().clone());
    if let Some(f) = f {
        f();
    }
}

fn set_state(s: State) {
    STATE.with(|c| c.set(s));
    changed();
}

fn current(run: u64) -> bool {
    RUN.with(Cell::get) == run
}

/// a new run: whatever is out belongs to an older one from here on
fn next_run() -> u64 {
    REPORT.with(|r| *r.borrow_mut() = Report::default());
    RUN.with(|r| {
        r.set(r.get() + 1);
        r.get()
    })
}

/// ends what the generator's worker is doing (see the loader's `stop`)
fn end_worker() {
    if let Some(stop) = pool_fn("stop") {
        let _ = stop.call0(&JsValue::NULL);
    }
}

/// asks the worker for a world; its progress lines are folded into [`report`] while `run` is the latest
fn request(seed: &str, text: &str, run: u64) -> Option<js_sys::Promise> {
    let f = pool_fn("generate")?;
    let progress = Closure::<dyn FnMut(String)>::new(move |line: String| {
        if current(run) {
            gen::progress::from_wire(&line, |e| REPORT.with(|r| r.borrow_mut().apply(e)));
            changed();
        }
    });
    // (the closure lives as long as the loader holds it for this request)
    f.call3(&JsValue::NULL, &JsValue::from_str(seed), &JsValue::from_str(text), &progress.into_js_value()).ok()?.dyn_into().ok()
}

/// Starts making the world of `seed` and `settings` in the worker before the page asks for it (the
/// first one, while the page builds itself): a [`generate`] of the same seed and settings then takes
/// it. A world depends on nothing else, so it is the world that request would have made.
pub fn prefetch(seed: &str, settings: &canon::serde_json::Value) {
    let text = canon::serde_json::to_string(settings).expect("settings JSON");
    let run = next_run();
    if let Some(p) = request(seed, &text, run) {
        AHEAD.with(|a| *a.borrow_mut() = Some((seed.to_string(), text, p, run)));
    }
}

/// The page reports a stage of its own (putting the world up) into the same [`report`].
pub fn page_stage(stage: StageId) {
    REPORT.with(|r| r.borrow_mut().apply(&Event::Stage { stage, part: None }));
    changed();
}

/// The page is about to ask for a world (after [`stop`]ping the one that was out).
pub fn wait() {
    set_state(State::Waiting);
}

/// The world that came back is up (or was not wanted any more): nothing is asked for now.
pub fn settled() {
    if state() == State::Arrived {
        set_state(State::Idle);
    }
}

/// Ends the generation that is out, if there is one: its worker is terminated and replaced, and
/// its `done` is never called. False when nothing was asked for. (A world generated on the page
/// itself cannot be stopped: the page does not get to run until it is done.)
pub fn stop() -> bool {
    let was = state();
    AHEAD.with(|a| a.borrow_mut().take());
    next_run();
    end_worker();
    set_state(State::Idle);
    was != State::Idle
}

type Done = Box<dyn FnOnce(Result<World, String>)>;

/// `generateWorld(seed, settings)`, then `done` with the world: later, never before this returns.
/// In a worker where there is one, otherwise on the page (see [`State::Page`]). It replaces the
/// generation that is out, if any: that one is ended and its `done` is never called. `stats.ms` is
/// the time from this request to the reply, on the page's own clock.
pub fn generate(seed: &str, settings: &canon::serde_json::Value, done: impl FnOnce(Result<World, String>) + 'static) {
    let text = canon::serde_json::to_string(settings).expect("settings JSON");
    let t0 = pcore::env::date_now();
    let done: Done = Box::new(done);
    let ahead = AHEAD.with(|a| a.borrow_mut().take());
    let (p, run) = match ahead {
        Some((s, t, p, run)) if s == seed && t == text && current(run) => (Some(p), run),
        _ => {
            let run = next_run();
            end_worker();
            (request(seed, &text, run), run)
        }
    };
    let Some(p) = p else { return on_page(run, seed.to_string(), text, t0, done) };
    set_state(State::Worker);
    let done = Rc::new(RefCell::new(Some(done)));
    let (d1, d2) = (done.clone(), done);
    let (seed2, text2) = (seed.to_string(), text);
    crate::bake_ahead::then(
        &p,
        move |v: JsValue| {
            if !current(run) {
                return;
            }
            let r = match v.dyn_into::<js_sys::Uint8Array>() {
                Ok(b) => canon::bin::from_bytes::<World>(&b.to_vec()).map(|mut w| {
                    w.stats.ms = pcore::env::date_now() - t0;
                    w
                }),
                Err(e) => Err(e.as_string().unwrap_or_else(|| "generation failed".into())),
            };
            set_state(State::Arrived);
            if let Some(d) = d1.borrow_mut().take() {
                d(r);
            }
        },
        // rejected: stopped or replaced (then it is not the latest any more), or the workers are
        // gone (the loader has logged why): this one is made on the page after all
        move || {
            if !current(run) {
                return;
            }
            if let Some(d) = d2.borrow_mut().take() {
                on_page(run, seed2, text2, t0, d);
            }
        },
    );
}

/// The world, generated on the page: after a moment, so that the status saying so is on screen
/// before the page stops responding.
fn on_page(run: u64, seed: String, text: String, t0: f64, done: Done) {
    set_state(State::Page);
    crate::dom::set_timeout(60.0, move || {
        if !current(run) {
            return;
        }
        let settings: canon::serde_json::Value = canon::serde_json::from_str(&text).expect("settings JSON");
        let r = gen::index::generate_world(&seed, Some(&settings)).map(|mut w| {
            w.stats.ms = pcore::env::date_now() - t0;
            w
        });
        set_state(State::Arrived);
        done(r);
    });
}

/// One world of the Checks tab's batch, in the generator's worker: a promise of the two bytes of
/// [`check_bytes`], or of the generator's error as a text; it is rejected when the worker was
/// stopped for a new world. None without a pool: the caller generates it itself.
pub fn check(seed: &str, settings: &canon::serde_json::Value) -> Option<js_sys::Promise> {
    let f = pool_fn("check")?;
    let text = canon::serde_json::to_string(settings).expect("settings JSON");
    f.call2(&JsValue::NULL, &JsValue::from_str(seed), &JsValue::from_str(&text)).ok()?.dyn_into().ok()
}
