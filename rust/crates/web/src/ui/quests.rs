//! Port of `demo/src/ui/quests.ts`.
//! Quests tab: quest steps ticked against the current sphere, and NPCs as monotone stage steppers.

use super::shared::{chip, phase_mark, phase_of, phase_only, req_ok, req_phases, sel_loc, ChipOpts, Sel};
use super::tab::{TabCtx, TabView};
use super::tree::css_escape;
use crate::dom::{append, h, query_all, replace_children, set_hidden, set_text};
use jsnum::{to_js_string, JsSet};
use pcore::req::fmt_req;
use pcore::types::{Phase, Req};
use pcore::view::WorldState;
use std::cell::RefCell;
use std::rc::Rc;
use web_sys::{Element, HtmlElement};

struct OutTag {
    phase: Option<Phase>,
    tag: HtmlElement,
}

pub struct QuestsTab {
    el: HtmlElement,
    out_tags: RefCell<Vec<OutTag>>,
}

pub fn create_quests_tab() -> Rc<QuestsTab> {
    Rc::new(QuestsTab { el: h("div").a("class", "pa-quests").html(), out_tags: RefCell::new(Vec::new()) })
}

fn out_state(phase: Option<Phase>, state: &WorldState) -> (String, &'static str, String) {
    let now = phase_of(Some(state));
    let Some(phase) = phase else { return (String::new(), "", String::new()) };
    let Some(now) = now else { return (phase_only(phase).into(), "pa-tag", String::new()) };
    if phase == now {
        ("out now".into(), "pa-tag is-out", format!("Out {}", phase_only(phase)))
    } else {
        ((if phase == Phase::Night { "back at night" } else { "back by day" }).into(), "pa-tag is-away", format!("Not out right now: {}", phase_only(phase)))
    }
}
fn paint_out(o: &OutTag, state: &WorldState) {
    let (text, cls, title) = out_state(o.phase, state);
    set_text(&o.tag, &text);
    o.tag.set_class_name(cls);
    o.tag.set_title(&title);
    set_hidden(&o.tag, text.is_empty());
}

fn phases_of(r: &Req) -> Vec<Phase> {
    let mut s = JsSet::new();
    req_phases(r, &mut s);
    s.iter().copied().collect()
}

impl QuestsTab {
    fn q(&self, a: &str, v: &str) -> Vec<Element> {
        query_all(&self.el, &format!("[{a}=\"{}\"]", css_escape(v)))
    }
}

impl TabView for QuestsTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn render(&self, ctx: &TabCtx) {
        let (world, state, ix) = (&ctx.world, &ctx.state, &ctx.ix);
        let mut quests: Vec<_> = world.quests.iter().collect();
        quests.sort_by_key(|q| std::cmp::Reverse(q.main as u8));
        let q_box = h("div").a("class", "pa-cards").el();
        for q in quests {
            let steps: Vec<_> = q
                .steps
                .iter()
                .map(|st| {
                    let k = st.check.as_ref().filter(|c| !c.is_empty()).and_then(|c| world.solution.check_sphere.get(c).map(|&k| k as f64));
                    let done = if st.check.as_ref().is_some_and(|c| !c.is_empty()) { k.is_some_and(|k| k <= state.sphere) } else { req_ok(world, state, &st.req) };
                    (st, done, k)
                })
                .collect();
            let n_done = steps.iter().filter(|x| x.1).count();
            let ol = h("ol").a("class", "pa-steps").el();
            for (st, done, k) in &steps {
                let chk = st.check.as_ref().filter(|c| !c.is_empty()).and_then(|c| ix.check.get(c));
                let where_ = chk.and_then(|c| ix.loc.get(&c.loc)).map(|l| l.name.clone());
                let text_el = match chk {
                    Some(chk) => {
                        let (cb, loc) = (ctx.cb.clone(), chk.loc.clone());
                        h("button")
                            .a("class", "pa-link")
                            .a("type", "button")
                            .on("click", move |_| cb.focus_loc(&loc))
                            .ao("title", where_.as_ref().filter(|w| !w.is_empty()).map(|w| format!("Show {w} on the map")))
                            .k(&st.text)
                    }
                    None => h("span").k(&st.text),
                };
                let meta = match chk {
                    Some(_) => match k {
                        Some(k) => format!("sphere {}", to_js_string(*k)),
                        None => "never reached".into(),
                    },
                    None if st.req != Req::None => format!("when you own {}", fmt_req(&st.req, &world.items)),
                    None => String::new(),
                };
                append(
                    &ol,
                    h("li")
                        .a("class", if *done { "is-done" } else { "" })
                        .ao("data-check", st.check.as_ref())
                        .k(h("span").a("class", "pa-tick").a("aria-hidden", "true").k(if *done { "✓" } else { "" }))
                        .k(h("span").a("class", "pa-sr").k(if *done { "done: " } else { "to do: " }))
                        .k(h("div")
                            .a("class", "pa-step-b")
                            .k(h("span").k(text_el).ks(phases_of(chk.map_or(&st.req, |c| &c.req)).into_iter().map(|p| phase_mark(p, ""))))
                            .k(h("span").a("class", "pa-muted pa-step-m").k(meta))),
                );
            }
            append(
                &q_box,
                h("article")
                    .a("class", format!("pa-card{}", if q.main { " is-main" } else { "" }))
                    .a("data-quest", &q.id)
                    .k(h("header")
                        .a("class", "pa-card-h")
                        .k(h("h4").a("class", "pa-card-t").k(&q.name))
                        .k(if q.main { h("span").a("class", "pa-tag is-main").k("main") } else { h("span").a("class", "pa-tag").k("side") })
                        .k(h("span").a("class", "pa-muted pa-num pa-card-n").k(format!("{n_done}/{}", steps.len()))))
                    .k(h("div").a("class", "pa-kv").k(h("span").a("class", "pa-tf-k").k("reward")).k(h("span").a("class", "pa-chips").k(chip(world, &q.reward, 1.0, &ChipOpts::default()))))
                    .k(ol),
            );
        }

        let n_box = h("div").a("class", "pa-cards").el();
        self.out_tags.borrow_mut().clear();
        for n in &world.npcs {
            // npcStage is -1 while an NPC has not appeared yet (e.g. the peddler before his first stop)
            let k0 = state.npc_stage.get(&n.id).copied().unwrap_or(0.0);
            let at = |k: f64| if k >= 0.0 && k.fract() == 0.0 { n.stages.get(k as usize) } else { None };
            let absent = at(k0).is_none_or(|st| !req_ok(world, state, &st.when));
            let active = if absent { -1.0 } else { k0 };
            let ol = h("ol").a("class", "pa-stepper").el();
            for (i, st) in n.stages.iter().enumerate() {
                let i = i as f64;
                let where_ = ix.loc.get(&st.loc).map_or(st.loc.clone(), |l| l.name.clone());
                let cls = if i == active {
                    "is-active"
                } else if i < active {
                    "is-past"
                } else {
                    "is-next"
                };
                let (cb, loc) = (ctx.cb.clone(), st.loc.clone());
                append(
                    &ol,
                    h("li").a("class", cls).a("data-stage", format!("{}.{}", n.id, to_js_string(i))).k(h("button")
                        .a("class", "pa-stage")
                        .a("type", "button")
                        .on("click", move |_| cb.focus_loc(&loc))
                        .ao("aria-current", (i == active).then_some("step"))
                        .a("title", format!("Show {where_} on the map"))
                        .k(h("span").a("class", "pa-stage-dot").a("aria-hidden", "true"))
                        .k(h("span")
                            .a("class", "pa-stage-b")
                            .k(h("span")
                                .a("class", "pa-stage-when")
                                .k(if st.when == Req::None { "from the start".to_string() } else { format!("once you own {}", fmt_req(&st.when, &world.items)) })
                                .ko(st.phase.map(|p| h("span").a("class", "pa-stage-phase").k(" · ").k(phase_mark(p, &format!(" {}", phase_only(p)))))))
                            .k(h("span").a("class", "pa-stage-loc").k(&where_).ko((i == active).then(|| h("span").a("class", "pa-tag is-active").k("now"))))
                            .k(h("q").a("class", "pa-stage-line").k(&st.line)))),
                );
            }
            let tag: Element = if absent {
                h("span").a("class", "pa-tag").a("title", "No stage condition holds yet").k("not around yet").el()
            } else {
                let o = OutTag { phase: at(active).and_then(|s| s.phase), tag: h("span").html() };
                paint_out(&o, state);
                let t = o.tag.clone();
                self.out_tags.borrow_mut().push(o);
                t.into()
            };
            append(
                &n_box,
                h("article")
                    .a("class", "pa-card pa-npc")
                    .a("data-npc", &n.id)
                    .k(h("header")
                        .a("class", "pa-card-h")
                        .k(h("span").a("class", "pa-npc-i").st("--chip-c", &n.color).a("aria-hidden", "true").k(&n.icon))
                        .k(h("h4").a("class", "pa-card-t").k(&n.name))
                        .k(tag)
                        .k(h("span").a("class", "pa-muted pa-card-n").k(&n.role)))
                    .k(ol),
            );
        }

        replace_children(
            &self.el,
            vec![
                h("h3").a("class", "pa-label pa-sec-t").k("Quests").into(),
                q_box.into(),
                h("h3").a("class", "pa-label pa-sec-t").k("NPCs").into(),
                h("p").a("class", "pa-note").k("NPCs only ever move forward, driven by what the player owns, and never to a place the player cannot reach yet.").into(),
                n_box.into(),
            ],
        );
    }
    fn on_time(&self, ctx: &TabCtx) {
        for o in self.out_tags.borrow().iter() {
            paint_out(o, &ctx.state);
        }
    }
    fn match_sel(&self, sel: &Sel, ctx: &TabCtx) -> Vec<Element> {
        if let Some(n) = sel.npc() {
            return self.q("data-npc", n);
        }
        if let Some(c) = sel.check() {
            let mut steps = self.q("data-check", c);
            if let Some(npc) = ctx.world.npcs.iter().find(|n| n.stages.iter().any(|s| s.offers.contains(c))) {
                steps.extend(self.q("data-npc", &npc.id));
            }
            return steps;
        }
        let Some(loc) = sel_loc(&ctx.ix, Some(&ctx.state), Some(sel)) else { return vec![] };
        let mut out = Vec::new();
        for n in &ctx.world.npcs {
            let k = ctx.state.npc_stage.get(&n.id).copied().unwrap_or(0.0);
            let at = if k >= 0.0 && k.fract() == 0.0 { n.stages.get(k as usize) } else { None };
            if at.is_some_and(|s| s.loc == loc) {
                out.extend(self.q("data-npc", &n.id));
            }
        }
        out
    }
}
