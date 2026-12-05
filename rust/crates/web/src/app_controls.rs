//! The controls part of `demo/src/main.ts`: play / scrub, back, fit, fullscreen, ghost, fog, seed bar,
//! random seed, resizing, the time of day, and the first `generate`.

use crate::app::{el, App};
use crate::dom::{self, doc, win};
use pcore::view::phase_at;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, KeyboardEvent};

fn phase_str(h: f64) -> String {
    canon::to_string(&phase_at(h)).trim_matches('"').to_string()
}

const DEFAULT_SEED: &str = "1pk9tes";

/// `cleanSeed`
fn clean_seed(s: &str) -> String {
    let lower = s.to_lowercase();
    let mut out = String::new();
    let mut in_run = false;
    for c in lower.chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('-');
            in_run = true;
        }
    }
    let t: String = out.trim_matches('-').chars().take(32).collect();
    if t.is_empty() {
        DEFAULT_SEED.into()
    } else {
        t
    }
}

const A: [&str; 10] = ["sleepy", "fluffy", "grumpy", "tiny", "round", "brave", "sneaky", "toasty", "wobbly", "mossy"];
const B: [&str; 10] = ["biscuit", "whisker", "bober", "toud", "tutel", "monke", "knoblin", "mitten", "noodle", "pinjata"];

impl App {
    // ------------------------------------------------------------------ time of day
    pub(crate) fn summarise(&self) {
        let (Some(world), Some(state)) = (self.world.borrow().clone(), self.state.borrow().clone()) else { return };
        let hl = el("hoursLabel").text_content().unwrap_or_default();
        dom::set_text(&el("scrubsNow"), &format!("Sphere {} of {} · {} {}", state.sphere, (world.solution.spheres.len() as f64 - 1.0), hl, phase_str(self.hours.get())));
    }

    pub(crate) fn set_hours(&self, h: f64) {
        let flipped = phase_at(h) != phase_at(self.hours.get());
        self.hours.set(h);
        let hh = h.floor() % 24.0;
        let mm = ((h - h.floor()) * 60.0).floor();
        let pad = |x: f64| {
            let s = x.to_string();
            if s.chars().count() < 2 {
                format!("0{s}")
            } else {
                s
            }
        };
        dom::set_text(&el("hoursLabel"), &format!("{}:{}", pad(hh), pad(mm)));
        dom::set_text(&el("phaseLabel"), &phase_str(h));
        el("hours").unchecked_into::<HtmlInputElement>().set_value(&h.to_string());
        self.map.set_time(h);
        self.summarise();
        // what is out and about only changes at dawn and dusk
        if flipped && self.world.borrow().is_some() {
            self.set_sphere(self.state().sphere);
        }
    }

    // fullscreen for the map: the browser's own where it is allowed, otherwise the stage fills the page
    fn stage(&self) -> Element {
        doc().query_selector(".stage").ok().flatten().expect(".stage")
    }
    fn is_full(&self) -> bool {
        let st = self.stage();
        doc().fullscreen_element().is_some_and(|e| e == st) || st.class_list().contains("max")
    }
    fn sync_full(&self) {
        let b = el("btnFull");
        let full = self.is_full();
        let _ = b.set_attribute("aria-pressed", if full { "true" } else { "false" });
        dom::set_text(&b, if full { "Exit fullscreen" } else { "Fullscreen" });
        self.map.resize();
    }
}

/// `await p` for a promise-returning DOM method, then `then(ok)`; `err` where it rejects
fn after(p: JsValue, ok: impl FnOnce() + 'static, err: impl FnOnce() + 'static) {
    let Ok(p) = p.dyn_into::<js_sys::Promise>() else {
        ok();
        return;
    };
    let ok: Closure<dyn FnMut(JsValue)> = Closure::once(move |_: JsValue| crate::hold::when_idle(ok));
    let err: Closure<dyn FnMut(JsValue)> = Closure::once(move |_: JsValue| crate::hold::when_idle(err));
    let _ = p.then2(&ok, &err);
    // one of the two runs, once; both live as long as the page
    ok.forget();
    err.forget();
}

/// calls a method of an object that returns a promise (`requestFullscreen`, `exitFullscreen`)
fn call(o: &JsValue, m: &str) -> Result<JsValue, JsValue> {
    let f: js_sys::Function = js_sys::Reflect::get(o, &m.into())?.dyn_into()?;
    f.call0(o)
}

/// the listeners and the first `generate` of `main.ts`
pub(crate) fn wire(app: &Rc<App>) {
    // (while the page's first world is still being generated there is none to act on: only the
    // seed bar, which asks for another, and what needs no world work then)
    const WORLDLESS: [&str; 5] = ["seedForm", "btnRandom", "btnFull", "hours", "btnClock"];
    let on = |id: &str, ev: &str, f: fn(&App, web_sys::Event)| {
        let me = app.me.clone();
        let worldless = WORLDLESS.contains(&id);
        dom::listen(&el(id), ev, move |e| {
            if let Some(a) = me.upgrade().filter(|a| worldless || a.has_world()) {
                f(&a, e);
            }
        });
    };
    on("btnPlay", "click", |a, _| {
        if a.timer.get() != 0 {
            return a.stop();
        }
        let n = a.world().solution.spheres.len() as f64;
        if a.state().sphere >= n - 1.0 {
            a.set_sphere(0.0);
        }
        dom::set_text(&el("btnPlay"), "❚❚");
        let me = a.me.clone();
        a.timer.set(dom::set_interval(1500.0, move || {
            let Some(a) = me.upgrade() else { return };
            if a.state().sphere >= a.world().solution.spheres.len() as f64 - 1.0 {
                return a.stop();
            }
            a.set_sphere(a.state().sphere + 1.0);
        }));
    });
    on("sphere", "input", |a, _| {
        a.stop();
        let v = js_sys::Number::from(JsValue::from_str(&a.sphere.value())).value_of();
        a.set_sphere(v);
    });

    // ------------------------------------------------------------------ controls
    on("btnBack", "click", |a, _| {
        let back = {
            let st = a.map.0.st.borrow();
            st.dim().and_then(|d| {
                let local_exit = st.room_bounds().and_then(|r| d.objects.iter()
                    .find(|o| o.style.as_deref() == Some("exit") && r.contains(o.x, o.y)));
                local_exit.and_then(|o| o.to.clone()).or_else(|| d.parent.clone())
            })
        };
        if let Some(p) = back {
            a.show_dim(&p.dim, Some((p.x, p.y, None)));
        }
    });
    on("btnFlowers", "click", |a, _| {
        let world = a.world();
        let state = a.state();
        let flowers = world.dims.iter().flat_map(|d| d.objects.iter().filter(|o| o.is_launch_flower()).map(move |o| (d, o)));
        let reachable = |(d, o): &(&pcore::types::Dimension, &pcore::types::MapObject)| {
            let zone = d.zone[o.y as usize * d.w + o.x as usize];
            d.zone_loc.get(zone as usize).is_some_and(|loc| state.reachable.contains(loc))
        };
        let current = a.dim_id.borrow().clone();
        let found = flowers.clone().find(|&(d,o)| d.id == current && reachable(&(d,o)))
            .or_else(|| flowers.clone().find(|(d,_)| d.id == current))
            .or_else(|| flowers.clone().find(|&(d,o)| d.kind == pcore::types::DimKind::Underworld && reachable(&(d,o))))
            .or_else(|| flowers.clone().find(|(d,_)| d.kind == pcore::types::DimKind::Underworld))
            .or_else(|| flowers.clone().find(reachable))
            .or_else(|| flowers.into_iter().next());
        if let Some((dim, flower)) = found {
            a.show_dim(&dim.id, Some((flower.x, flower.y, Some(48.0))));
            a.show_info(flower);
        }
    });
    on("btnFit", "click", |a, _| a.map.fit_all());

    on("btnFull", "click", |a, _| {
        let me = a.me.clone();
        let sync = move || {
            if let Some(a) = me.upgrade() {
                a.sync_full();
            }
        };
        let stage = a.stage();
        if doc().fullscreen_element().is_some() {
            let s2 = sync.clone();
            match call(&doc(), "exitFullscreen") {
                Ok(p) => after(p, sync, s2),
                Err(_) => sync(),
            }
        } else if stage.class_list().contains("max") {
            let _ = stage.class_list().remove_1("max");
            sync();
        } else {
            let st2 = stage.clone();
            let s2 = sync.clone();
            let fail = move || {
                let _ = st2.class_list().add_1("max");
                s2();
            };
            match call(&stage, "requestFullscreen") {
                Ok(p) => after(p, sync, fail),
                Err(_) => fail(),
            }
        }
    });
    let me = app.me.clone();
    dom::listen(&doc(), "fullscreenchange", move |_| {
        if let Some(a) = me.upgrade() {
            a.sync_full();
        }
    });
    let me = app.me.clone();
    dom::listen(&doc(), "keydown", move |e| {
        let Some(a) = me.upgrade() else { return };
        let k = e.unchecked_ref::<KeyboardEvent>().key();
        let stage = a.stage();
        if k == "Escape" && stage.class_list().contains("max") {
            let _ = stage.class_list().remove_1("max");
            a.sync_full();
        }
    });
    on("btnGhost", "click", |a, e| {
        let b: Element = e.current_target().expect("currentTarget").unchecked_into();
        let on = b.get_attribute("aria-pressed").as_deref() != Some("true");
        let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        a.map.set_ghost(on);
    });
    on("btnDepth", "click", |a, e| {
        let b: Element = e.current_target().expect("currentTarget").unchecked_into();
        let on = b.get_attribute("aria-pressed").as_deref() != Some("true");
        let _ = b.set_attribute("aria-pressed", if on { "true" } else { "false" });
        a.map.set_depth(on);
    });
    // Regions and Rivers inspect native terrain; page.html is shared with the JS app, so they are added here
    crate::map_depth::add_inspect_buttons();
    on("btnRegions", "click", |a, _| {
        let v = pterrain::art::View::Regions;
        a.map.set_inspect((a.map.inspect() != Some(v)).then_some(v));
    });
    on("btnRivers", "click", |a, _| {
        let v = pterrain::art::View::Rivers;
        a.map.set_inspect((a.map.inspect() != Some(v)).then_some(v));
    });
    on("btnFog", "click", |a, e| {
        let b: Element = e.current_target().expect("currentTarget").unchecked_into();
        let fog = b.get_attribute("aria-pressed").as_deref() != Some("true");
        a.fog.set(fog);
        let _ = b.set_attribute("aria-pressed", if fog { "true" } else { "false" });
        a.push_state();
    });

    on("seedForm", "submit", |a, e| {
        e.prevent_default();
        let input: HtmlInputElement = el("seed").unchecked_into();
        input.set_value(&clean_seed(&input.value()));
        a.generate(&input.value(), false);
    });
    on("btnRandom", "click", |a, _| {
        let r = |n: f64| (pcore::env::random() * n).floor();
        let (x, y) = (r(A.len() as f64), r(B.len() as f64));
        let seed = format!("{}-{}-{}", A[x as usize], B[y as usize], (r(900.0) + 100.0));
        el("seed").unchecked_into::<HtmlInputElement>().set_value(&seed);
        a.generate(&seed, false);
    });
    let me = app.me.clone();
    dom::listen(&win(), "resize", move |_| {
        if let Some(a) = me.upgrade() {
            a.map.resize();
        }
    });
    let me = app.me.clone();
    let cb = crate::dom::held(move || {
        if let Some(a) = me.upgrade() {
            a.map.resize();
        }
    });
    if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
        ro.observe(&app.canvas);
        std::mem::forget(ro);
    }
    cb.forget();

    app.map.set_ghost(true);
    let g = app.graphics.borrow().clone();
    app.map.set_graphics(&g);
    app.panels().set_graphics(&g);

    // ------------------------------------------------------------------ time of day
    on("hours", "input", |a, e| {
        let v: HtmlInputElement = e.current_target().expect("currentTarget").unchecked_into();
        a.set_hours(js_sys::Number::from(JsValue::from_str(&v.value())).value_of());
    });
    on("btnClock", "click", |a, _| {
        if a.clock.get() != 0 {
            dom::cancel_raf(a.clock.get());
            a.clock.set(0);
            dom::set_text(&el("btnClock"), "▶");
            return;
        }
        dom::set_text(&el("btnClock"), "❚❚");
        // a full day in about a minute, advanced every frame so light and shadows glide
        clock_tick(a.me.clone(), pcore::env::perf_now());
    });
    let seed: HtmlInputElement = el("seed").unchecked_into();
    seed.set_value(&start_seed());
    app.generate(&seed.value(), false);
}

/// the seed the address names (`#seed`, percent-decoded and cleaned); None when it names none, or
/// does not decode (a hand-typed `#%E0%A4%A`: the page then starts from the seed box like without one)
fn hash_seed() -> Option<String> {
    let hash = win().location().hash().unwrap_or_default();
    if hash.encode_utf16().count() <= 1 {
        return None;
    }
    let dec = js_sys::decode_uri_component(hash.get(1..).unwrap_or("")).ok()?;
    Some(clean_seed(&String::from(dec)))
}

/// The seed used by both the generation worker prefetch and the Rust seed bar.
pub(crate) fn start_seed() -> String {
    hash_seed().unwrap_or_else(|| DEFAULT_SEED.into())
}

/// the `tick` of the clock button: requests a frame that advances the hours by the time since `last`
fn clock_tick(me: std::rc::Weak<App>, last: f64) {
    let Some(a) = me.upgrade() else { return };
    let me2 = me.clone();
    a.clock.set(dom::raf(move |now| {
        let Some(a) = me2.upgrade() else { return };
        a.set_hours((a.hours.get() + ((now - last) / 1000.0) * 0.4) % 24.0);
        clock_tick(me2, now);
    }));
}
