//! What a generation is doing, on the page: a bar over the map that fills by the generator's stage
//! weights, with its percentage, the stage in plain words, the attempt when it is a retry, the
//! seconds so far and a Stop button; and the same, shorter, in the status chip of the seed bar.
//! Both read `gen_worker::report()` (the generator's own reports, see `gen::progress`).

use crate::dom::{self, h};
use crate::gen_worker::{self, State};
use std::cell::Cell;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

pub struct GenStatus {
    root: HtmlElement,
    track: Element,
    fill: Element,
    pct: Element,
    text: Element,
    time: Element,
    stop: HtmlElement,
    chip: HtmlElement,
    t0: Cell<f64>,
    tick: Cell<i32>,
    on: Cell<bool>,
}

const BOX: &str = "position:absolute;left:0;right:0;top:0;z-index:6;background:color-mix(in srgb, var(--bg) 88%, transparent);border-bottom:1px solid var(--line);backdrop-filter:blur(6px)";
const TRACK: &str = "height:8px;background:color-mix(in srgb, var(--fg) 14%, transparent)";
const FILL: &str = "height:100%;width:0%;background:var(--accent);transition:width 120ms linear";
const ROW: &str = "display:flex;align-items:center;gap:10px;padding:6px 10px;font-size:13px;font-variant-numeric:tabular-nums";
const PCT: &str = "font-weight:700;color:var(--accent);min-width:3.2em";
const TEXT: &str = "flex:1;min-width:0;overflow-wrap:anywhere";
const TIME: &str = "color:var(--muted);white-space:nowrap";

impl GenStatus {
    /// The bar, added over the map (hidden until a generation begins). `on_stop`: the Stop button.
    pub fn new(on_stop: impl Fn() + 'static) -> Rc<Self> {
        let fill = h("div").a("style", FILL).el();
        let track = h("div")
            .a("style", TRACK)
            .a("id", "genBar")
            .a("role", "progressbar")
            .a("aria-label", "World generation")
            .a("aria-valuemin", "0")
            .a("aria-valuemax", "100")
            .k(&fill)
            .el();
        let pct = h("span").a("id", "genPct").a("style", PCT).el();
        let text = h("span").a("id", "genText").a("style", TEXT).el();
        let time = h("span").a("id", "genTime").a("style", TIME).el();
        let stop: HtmlElement = h("button")
            .a("type", "button")
            .a("class", "btn small")
            .a("id", "btnStop")
            .a("title", "Stop generating and keep the world that is shown")
            .k("Stop")
            .on("click", move |_| on_stop())
            .html();
        let row = h("div").a("style", ROW).k(&pct).k(&text).k(&time).k(&stop).el();
        let root: HtmlElement = h("div").a("id", "genProgress").a("style", BOX).a("hidden", "").k(&track).k(row).html();
        if let Ok(Some(view)) = dom::doc().query_selector(".viewport") {
            dom::append(&view, &root);
        }
        Rc::new(Self { root, track, fill, pct, text, time, stop, chip: dom::by_id("status"), t0: Cell::new(0.0), tick: Cell::new(0), on: Cell::new(false) })
    }

    /// A generation is asked for: the bar shows from now until [`end`](Self::end). (Asked again
    /// while it shows, the seconds go on counting: they are what the user has waited.)
    pub fn begin(self: &Rc<Self>) {
        if !self.on.replace(true) {
            self.t0.set(pcore::env::perf_now());
            let me = Rc::downgrade(self);
            self.tick.set(dom::set_interval(100.0, move || {
                if let Some(s) = me.upgrade() {
                    s.paint();
                }
            }));
        }
        self.root.set_hidden(false);
        self.paint();
    }

    pub fn showing(&self) -> bool {
        self.on.get()
    }

    /// The generation is over (its world is up, or it was stopped or gave up): `chip` is what the
    /// status chip says from now on, in the pill class `class` ("ok", "bad" or "").
    pub fn end(&self, chip: &str, class: &str) {
        if self.on.replace(false) {
            dom::clear_interval(self.tick.get());
        }
        self.root.set_hidden(true);
        dom::set_text(&self.chip, chip);
        self.chip.set_class_name(format!("pill {class}").trim_end());
    }

    /// seconds since the generation was asked for
    fn seconds(&self) -> f64 {
        (pcore::env::perf_now() - self.t0.get()).max(0.0) / 1000.0
    }

    /// Writes the bar, the line and the chip from the generator's latest report.
    pub fn paint(&self) {
        if !self.on.get() {
            return;
        }
        let secs = self.seconds();
        let time = format!("{secs:.1} s");
        if gen_worker::state() == State::Page {
            // no worker: the page is about to stop responding, and cannot say how far it is
            let why = gen_worker::no_worker_reason();
            let why = if why.is_empty() { String::new() } else { format!(" ({why})") };
            dom::set_text(&self.pct, "");
            dom::set_text(&self.text, &format!("No background worker in this browser{why}: generating on the page itself, which cannot respond or show progress until the world is done."));
            dom::set_text(&self.time, "");
            self.stop.set_hidden(true);
            dom::set_style(&self.fill, "width", "0%");
            let _ = self.track.remove_attribute("aria-valuenow");
            dom::set_text(&self.chip, "generating on the page (no background worker)…");
            self.chip.set_class_name("pill");
            return;
        }
        let r = gen_worker::report();
        let pct = (r.fraction() * 100.0).floor().clamp(0.0, 100.0);
        let stage = r.stage_text();
        let attempt = r.attempt_text();
        dom::set_text(&self.pct, &format!("{pct}%"));
        dom::set_text(&self.text, &attempt.as_ref().map_or_else(|| stage.clone(), |a| format!("{stage} · {a}")));
        dom::set_text(&self.time, &time);
        self.stop.set_hidden(false);
        dom::set_style(&self.fill, "width", &format!("{pct}%"));
        let _ = self.track.set_attribute("aria-valuenow", &pct.to_string());
        let _ = self.track.set_attribute("aria-valuetext", &stage);
        // the chip: the stage, which attempt (the reason is in the line over the map), how far, how long
        let which = if r.attempt > 1 { format!(" · attempt {}", r.attempt) } else { String::new() };
        dom::set_text(&self.chip, &format!("{stage}{which} · {pct}% · {secs:.0} s"));
        self.chip.set_class_name("pill");
    }
}

impl Drop for GenStatus {
    fn drop(&mut self) {
        dom::clear_interval(self.tick.get());
        self.root.unchecked_ref::<Element>().remove();
    }
}
