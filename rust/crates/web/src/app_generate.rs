//! Asking for a world and putting it up when it arrives (the generating itself is off the main
//! thread, see `gen_worker.rs`), stopping one that is out, and the Checks tab's batch of worlds.
use crate::app::{el, App};
use crate::dom::{self, win};
use crate::json::settings_json;
use crate::ui::tab::Progress;
use canon::serde_json::Value;
use pcore::types::{MapObject, World};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::{JsCast, JsValue};

impl App {
    /// Asks for the world of `seed` and the settings: it is generated off the main thread (see
    /// `gen_worker.rs`) and put up when it arrives; the page goes on with the world it has. A
    /// generation still out is ended: only the latest world asked for is ever shown.
    /// keepView: a settings tweak, so stay on the same layer, sphere and camera where possible
    pub(crate) fn generate(&self, seed: &str, keep_view: bool) {
        dom::clear_timeout(self.regen_timer.get());
        self.regen_timer.set(0);
        *self.asked_seed.borrow_mut() = seed.to_string();
        let id = self.asked.get() + 1;
        self.asked.set(id);
        let (me, seed2) = (self.me.clone(), seed.to_string());
        let settings = settings_json(&self.settings.borrow());
        crate::gen_worker::generate(seed, &settings, move |r| {
            if let Some(a) = me.upgrade() {
                a.arrived(id, seed2, keep_view, r);
            }
        });
        self.status.begin();
        if let Some(p) = self.panels.get() {
            p.generation_started();
        }
    }

    /// The Stop button, and what a generation that gave up does too: nothing is asked for any more,
    /// the world from before stays up, and the status says `chip`.
    fn end_generation(&self, chip: &str, class: &str) {
        dom::clear_timeout(self.regen_timer.get());
        self.regen_timer.set(0);
        self.asked.set(self.asked.get() + 1);
        crate::gen_worker::stop();
        if self.has_world() {
            self.status.end(&format!("{chip} Still showing the world from before."), class);
            self.panels().generation_ended();
            crate::hold::idle_hook();
            return;
        }
        // the page's first world: there is none from before, so one is made with the default
        // settings (what was stored is left as it is)
        if settings_json(&self.settings.borrow()) == settings_json(&pcore::settings::default_settings()) {
            self.status.end(&format!("{chip} There is no world to show: change the seed or press Generate."), class);
            return;
        }
        *self.settings.borrow_mut() = pcore::settings::default_settings();
        let seed = self.asked_seed.borrow().clone();
        self.generate(&seed, false);
    }

    pub(crate) fn stop_generation(&self) {
        if self.status.showing() {
            self.end_generation("Stopped.", "");
        }
    }

    /// The world asked for as generation `id` has come back (or the generator gave up).
    fn arrived(&self, id: u64, seed: String, keep_view: bool, r: Result<World, String>) {
        if id != self.asked.get() {
            return;
        }
        let w = match r {
            Ok(w) => w,
            Err(e) => {
                web_sys::console::error_1(&JsValue::from_str(&e));
                let n = self.settings.borrow().max_attempts;
                return self.end_generation(&format!("Gave up after {n} attempt{}: {}.", if n == 1 { "" } else { "s" }, e.trim_end_matches('.')), "bad");
            }
        };
        // putting it up takes a moment of the page's own: say so first, and let that be painted
        crate::gen_worker::page_stage(gen::progress::StageId::Draw);
        let me = self.me.clone();
        dom::set_timeout(40.0, move || {
            let Some(a) = me.upgrade() else { return };
            if id != a.asked.get() {
                return;
            }
            a.stop();
            a.take_world(&seed, keep_view, w);
            crate::gen_worker::settled();
            crate::hold::idle_hook();
        });
    }

    /// the rest of `generate`, once the world is made
    fn take_world(&self, seed: &str, keep_view: bool, w: World) {
        let prev_sphere = match (keep_view, self.state.borrow().as_ref()) {
            (true, Some(s)) => s.sphere,
            _ => -1.0,
        };
        let w = Rc::new(w);
        let on_page = crate::gen_worker::state() == crate::gen_worker::State::Arrived && !crate::gen_worker::has_worker();
        *self.world.borrow_mut() = Some(w.clone());
        *self.settings.borrow_mut() = w.settings.clone();
        if !keep_view || !w.dims.iter().any(|d| d.id == *self.dim_id.borrow()) {
            *self.dim_id.borrow_mut() = "over".into();
        }
        el("btnFlowers").set_hidden(!w.dims.iter().any(|d| d.objects.iter().any(MapObject::is_launch_flower)));
        self.map.set_world(w.clone());
        self.panels().set_world(w.clone());
        let n = w.solution.spheres.len() as f64;
        self.sphere.set_max(&(n - 1.0).to_string());
        let bad = w.lints.iter().filter(|l| !l.ok).count();
        let text = if bad > 0 {
            format!("{bad} check{} failed", if bad > 1 { "s" } else { "" })
        } else {
            format!("valid · {} ms · attempt {}", w.stats.ms, f64::from(w.stats.attempts))
        };
        let text = if on_page { format!("{text} · generated on the page (no background worker)") } else { text };
        self.status.end(&text, if bad > 0 { "bad" } else { "ok" });
        self.build_dim_tabs(None);
        let id = self.dim_id.borrow().clone();
        self.show_dim(&id, None);
        self.set_sphere((if prev_sphere >= 0.0 { prev_sphere } else { 2.0 }).min(n - 1.0));
        self.hide_info();
        if let Ok(h) = win().history() {
            let _ = h.replace_state_with_url(&JsValue::NULL, "", Some(&format!("#{seed}")));
        }
    }
}

struct BatchRun {
    seed: String,
    settings: Value,
    n: f64,
    on_progress: Progress,
}

/// `runBatch`: one world after another in the generator's worker (a generation asked for meanwhile
/// ends the batch: the worker is the same one), or, without workers, on the page, a few between
/// breaths (the loop of the TS async function, resumed after each `await new Promise(setTimeout)`).
fn batch_step(r: Rc<BatchRun>, i: f64, bad: f64, first: f64, done: Box<dyn FnOnce(Option<String>)>) {
    if i >= r.n {
        return done(None);
    }
    let seed = format!("batch-{}-{}", r.seed, i);
    let Some(p) = crate::gen_worker::check(&seed, &r.settings) else { return batch_on_page(r, i, bad, first, done) };
    let done = Rc::new(RefCell::new(Some(done)));
    let (d2, r2) = (done.clone(), r.clone());
    crate::bake_ahead::then(
        &p,
        move |v| {
            let Some(done) = done.borrow_mut().take() else { return };
            let Ok(b) = v.clone().dyn_into::<js_sys::Uint8Array>() else {
                return done(Some(v.as_string().unwrap_or_else(|| "generation failed".into())));
            };
            let (ok, one) = (b.get_index(0) != 0, b.get_index(1) != 0);
            let (bad, first) = (bad + f64::from(u8::from(!ok)), first + f64::from(u8::from(ok && one)));
            (r.on_progress)(i + 1.0, bad, first);
            batch_step(r, i + 1.0, bad, first, done);
        },
        move || {
            let Some(done) = d2.borrow_mut().take() else { return };
            if crate::gen_worker::has_worker() {
                done(Some("Stopped: the generator was needed for a new world.".into()));
            } else {
                batch_on_page(r2, i, bad, first, done);
            }
        },
    );
}

fn batch_on_page(r: Rc<BatchRun>, mut i: f64, mut bad: f64, mut first: f64, done: Box<dyn FnOnce(Option<String>)>) {
    while i < r.n {
        match gen::index::generate_world(&format!("batch-{}-{}", r.seed, i), Some(&r.settings)) {
            Ok(w) => {
                if !w.ok {
                    bad += 1.0;
                } else if w.stats.attempts == 1 {
                    first += 1.0;
                }
            }
            Err(e) => return done(Some(e)),
        }
        if i % 4.0 == 3.0 || i == r.n - 1.0 {
            (r.on_progress)(i + 1.0, bad, first);
            let r = r.clone();
            dom::set_timeout(0.0, move || batch_on_page(r, i + 1.0, bad, first, done));
            return;
        }
        i += 1.0;
    }
    done(None);
}

/// `runBatch` for `n` worlds of `seed` and `settings`.
pub(crate) fn run_batch(seed: String, settings: Value, n: f64, on_progress: Progress, done: Box<dyn FnOnce(Option<String>)>) {
    batch_step(Rc::new(BatchRun { seed, settings, n, on_progress }), 0.0, 0.0, 0.0, done);
}
