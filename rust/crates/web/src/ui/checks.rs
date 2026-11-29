//! Port of `demo/src/ui/checks.ts`.
//! Checks tab: validator lints, generation stats, world counts, and a batch test over many seeds.

use super::shared::{enemy_summary, phase_glyph, req_phases, Sel};
use super::tab::{TabCtx, TabView};
use crate::dom::{h, replace_children, set_style, set_text, toggle_class, Kid};
use jsnum::{to_js_string, JsSet};
use pcore::req::TIME_ITEM;
use pcore::settings::count_changes;
use pcore::types::{Phase, Req};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use web_sys::{Element, HtmlButtonElement, HtmlElement};

const BATCH: f64 = 200.0;

#[derive(Clone, Default)]
struct Batch {
    running: bool,
    done: f64,
    bad: f64,
    first: f64,
    n: f64,
    finished: bool,
    error: String,
}

pub struct ChecksTab {
    el: HtmlElement,
    batch: RefCell<Batch>,
    bar: RefCell<Option<Element>>,
    tally: RefCell<Option<Element>>,
    btn: RefCell<Option<HtmlButtonElement>>,
    me: RefCell<Weak<ChecksTab>>,
}

pub fn create_checks_tab() -> Rc<ChecksTab> {
    let t = Rc::new(ChecksTab {
        el: h("div").a("class", "pa-checks").html(),
        batch: RefCell::new(Batch { n: BATCH, ..Default::default() }),
        bar: RefCell::new(None),
        tally: RefCell::new(None),
        btn: RefCell::new(None),
        me: RefCell::new(Weak::new()),
    });
    *t.me.borrow_mut() = Rc::downgrade(&t);
    t
}

fn pl(n: f64, one: &'static str, many: &'static str) -> &'static str {
    if n == 1.0 {
        one
    } else {
        many
    }
}

impl ChecksTab {
    fn tally_text(&self) -> String {
        let b = self.batch.borrow();
        if !b.error.is_empty() {
            return format!("Stopped: {}", b.error);
        }
        if !b.running && !b.finished {
            return format!("Generates {} fresh seeds and runs every check on each.", to_js_string(BATCH));
        }
        let valid = b.done - b.bad;
        let t = format!("{}/{} valid, {} on the first attempt", to_js_string(valid), to_js_string(b.done), to_js_string(b.first));
        if b.running {
            format!("{t} … ({}/{})", to_js_string(b.done), to_js_string(b.n))
        } else {
            t
        }
    }

    fn paint(&self) {
        let b = self.batch.borrow().clone();
        if let Some(bar) = self.bar.borrow().as_ref() {
            set_style(bar, "--p", &to_js_string(if b.n != 0.0 { b.done / b.n } else { 0.0 }));
            if let Some(p) = bar.parent_element() {
                p.set_attribute("aria-valuenow", &to_js_string(b.done)).unwrap();
                toggle_class(&p, "has-bad", b.bad > 0.0);
            }
        }
        if let Some(t) = self.tally.borrow().as_ref() {
            set_text(t, &self.tally_text());
        }
        if let Some(btn) = self.btn.borrow().as_ref() {
            btn.set_disabled(b.running);
            set_text(btn, &if b.running { "Testing…".to_string() } else { format!("Test {} seeds", to_js_string(BATCH)) });
        }
    }

    fn run(&self, ctx: &TabCtx) {
        if self.batch.borrow().running {
            return;
        }
        *self.batch.borrow_mut() = Batch { running: true, n: BATCH, ..Default::default() };
        self.paint();
        let (w1, w2) = (self.me.borrow().clone(), self.me.borrow().clone());
        ctx.cb.run_batch(
            BATCH,
            Box::new(move |done, bad, first| {
                if let Some(t) = w1.upgrade() {
                    {
                        let mut b = t.batch.borrow_mut();
                        b.done = done;
                        b.bad = bad;
                        b.first = first;
                    }
                    t.paint();
                }
            }),
            Box::new(move |err| {
                if let Some(t) = w2.upgrade() {
                    {
                        let mut b = t.batch.borrow_mut();
                        match err {
                            None => b.finished = true,
                            Some(e) => b.error = e,
                        }
                        b.running = false;
                    }
                    t.paint();
                }
            }),
        );
    }

    fn settings_hint(&self, ctx: &TabCtx) -> Option<Element> {
        let n = count_changes(&ctx.world.settings);
        if ctx.world.lints.iter().all(|l| l.ok || l.warn == Some(true)) || n == 0.0 {
            return None;
        }
        let go = ctx.go_tab.clone();
        Some(
            h("div")
                .a("class", "pa-hint")
                .k(h("span").k(format!("Settings in effect differ from defaults ({} changed).", to_js_string(n))))
                .k(h("button").a("class", "pa-btn2").a("type", "button").on("click", move |_| go("settings")).k("Open settings"))
                .el(),
        )
    }
}

fn timed(r: &Req) -> bool {
    let mut s: JsSet<Phase> = JsSet::new();
    req_phases(r, &mut s);
    !s.is_empty()
}

impl TabView for ChecksTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn render(&self, ctx: &TabCtx) {
        let world = &ctx.world;
        let g = &world.graph;
        let passed = world.lints.iter().filter(|l| l.ok).count() as f64;
        let lints = h("ul").a("class", "pa-lints").ks(world.lints.iter().map(|l| {
            let warn = l.warn == Some(true);
            h("li")
                .a("class", if l.ok { "is-ok" } else if warn { "is-warn" } else { "is-bad" })
                .k(h("span").a("class", "pa-lint-i").a("aria-hidden", "true").k(if l.ok { "✓" } else if warn { "!" } else { "✕" }))
                .k(h("div")
                    .k(h("div").a("class", "pa-lint-l").k(h("span").a("class", "pa-sr").k(if l.ok { "Pass: " } else if warn { "Warning: " } else { "Fail: " })).k(&l.label))
                    .k(h("div").a("class", "pa-lint-d").k(&l.detail)))
        }));

        let n = |x: usize| x as f64;
        let counts: Vec<(&str, f64)> = vec![
            ("zones", n(g.locs.len())),
            ("edges", n(g.edges.len())),
            ("checks", n(g.checks.len())),
            ("sources", n(g.sources.len())),
            ("one-way edges", n(g.edges.iter().filter(|e| e.one_way == Some(true)).count())),
            ("locked doors", n(g.edges.iter().filter(|e| e.lock.is_some()).count())),
            ("tile maps", n(world.dims.len())),
            ("spheres", n(world.solution.spheres.len())),
            ("enemies", n(ctx.ix.enemies.len())),
        ];
        let t_edges = n(g.edges.iter().filter(|e| timed(&e.req)).count());
        let t_checks = n(g.checks.iter().filter(|c| timed(&c.req)).count() + g.sources.iter().filter(|x| timed(&x.req)).count());
        let t_stages = world.npcs.iter().fold(0.0, |a, np| a + n(np.stages.iter().filter(|st| st.phase.is_some() || timed(&st.when)).count()));
        let t_foes = n(ctx.ix.enemies.iter().filter(|e| e.obj.phase.is_some()).count());
        let dial = g.checks.iter().find(|c| c.item == TIME_ITEM);
        let dial_k = dial.and_then(|d| world.solution.check_sphere.get(&d.id).copied());
        let dial_name = world.items.get(TIME_ITEM).map_or("Sun Dial".to_string(), |d| d.name.clone());
        let time_line = if g.time_flows {
            format!("{} {} Time flows: day and night alternate by themselves, so time gates only mean waiting.", phase_glyph(Phase::Day), phase_glyph(Phase::Night))
        } else {
            format!(
                "Time is frozen until the {dial_name} is found{}; before that, time gates stay shut.",
                match (dial, dial_k) {
                    (Some(_), Some(k)) => format!(" (sphere {})", to_js_string(k as f64)),
                    (Some(_), None) => " (never reached)".into(),
                    (None, _) => " (it is not in this world)".into(),
                }
            )
        };
        let foe_sum = enemy_summary(&ctx.ix.enemies);

        let track = h("div")
            .a("class", "pa-bar")
            .a("role", "progressbar")
            .a("aria-label", "Seeds tested")
            .a("aria-valuemin", "0")
            .a("aria-valuemax", to_js_string(self.batch.borrow().n))
            .a("aria-valuenow", to_js_string(self.batch.borrow().done))
            .k(h("div").a("class", "pa-bar-fill"))
            .el();
        *self.bar.borrow_mut() = track.first_element_child();
        let tally = h("p").a("class", "pa-tally pa-num").a("aria-live", "polite").el();
        *self.tally.borrow_mut() = Some(tally.clone());
        let (w, c2) = (self.me.borrow().clone(), ctx.clone());
        let btn: HtmlButtonElement = h("button")
            .a("class", "pa-btn")
            .a("type", "button")
            .on("click", move |_| {
                if let Some(t) = w.upgrade() {
                    t.run(&c2);
                }
            })
            .cast();
        *self.btn.borrow_mut() = Some(btn.clone());

        let s = &world.stats;
        let ne = n(ctx.ix.enemies.len());
        let kids: Vec<Kid> = vec![
            h("section")
                .a("class", "pa-sum")
                .k(h("div")
                    .a("class", format!("pa-verdict {}", if world.ok { "is-ok" } else { "is-bad" }))
                    .k(h("span").a("class", "pa-verdict-v pa-num").k(format!("{}/{}", to_js_string(passed), to_js_string(n(world.lints.len())))))
                    .k(h("span").k(if world.ok { "checks pass for this seed" } else { "checks fail for this seed" })))
                .k(h("p").a("class", "pa-muted pa-num").k(format!("Seed “{}” · {} attempt{} · {} ms", world.seed, to_js_string(f64::from(s.attempts)), pl(f64::from(s.attempts), "", "s"), to_js_string(s.ms))))
                .into(),
            h("h3").a("class", "pa-label pa-sec-t").k("Validator").into(),
            lints.into(),
            self.settings_hint(ctx).map_or_else(|| Kid::from(""), Kid::from),
            h("h3").a("class", "pa-label pa-sec-t").k("This world").into(),
            h("dl").a("class", "pa-counts").ks(counts.iter().map(|(k, v)| h("div").k(h("dt").k(*k)).k(h("dd").a("class", "pa-num").k(to_js_string(*v))))).into(),
            h("h3").a("class", "pa-label pa-sec-t").k("Time and enemies").into(),
            h("p").a("class", "pa-line").k(time_line).into(),
            h("p")
                .a("class", "pa-line pa-muted pa-num")
                .k(format!(
                    "Depends on the time of day: {} edge{}, {} check{} or source{}, {} NPC stage{}, {} enem{}.",
                    to_js_string(t_edges),
                    pl(t_edges, "", "s"),
                    to_js_string(t_checks),
                    pl(t_checks, "", "s"),
                    pl(t_checks, "", "s"),
                    to_js_string(t_stages),
                    pl(t_stages, "", "s"),
                    to_js_string(t_foes),
                    pl(t_foes, "y", "ies")
                ))
                .into(),
            h("p").a("class", "pa-line pa-num").k(if ne != 0.0 { format!("{} enemies: {}", to_js_string(ne), foe_sum.text) } else { "No enemies in this world.".into() }).into(),
            h("h3").a("class", "pa-label pa-sec-t").k("Batch test").into(),
            h("div").a("class", "pa-batch").k(Element::from(btn)).k(track).k(tally).into(),
        ];
        replace_children(&self.el, kids);
        self.paint();
    }
    fn match_sel(&self, _sel: &Sel, _ctx: &TabCtx) -> Vec<Element> {
        vec![]
    }
}
