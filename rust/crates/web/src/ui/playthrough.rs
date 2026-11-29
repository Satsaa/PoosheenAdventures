//! Port of `demo/src/ui/playthrough.ts`.
//! Playthrough tab: the solver's spheres as a timeline, plus the inventory at the current sphere.

use super::shared::{chip, phase_mark, req_phases, sel_loc, ChipOpts, Sel};
use super::tab::{TabCtx, TabView};
use super::tree::css_escape;
use crate::dom::{append, h, query_all, radix_string, replace_children};
use indexmap::IndexMap;
use jsnum::{to_js_string, JsSet};
use pcore::req::capacity;
use pcore::types::{ItemKind, Phase, World};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use web_sys::{Element, HtmlElement};

pub struct PlaythroughTab {
    el: HtmlElement,
    open_zones: Rc<RefCell<JsSet<u64>>>,
    for_world: RefCell<Weak<World>>,
}

pub fn create_playthrough_tab() -> Rc<PlaythroughTab> {
    Rc::new(PlaythroughTab { el: h("div").a("class", "pa-play").html(), open_zones: Rc::new(RefCell::new(JsSet::new())), for_world: RefCell::new(Weak::new()) })
}

fn s(n: usize, one: &'static str, many: &'static str) -> &'static str {
    if n == 1 {
        one
    } else {
        many
    }
}

fn short(name: Option<&str>) -> String {
    let Some(name) = name.filter(|n| !n.is_empty()) else { return "?".into() };
    match name.find(": ") {
        Some(i) => name[i + 2..].to_string(),
        None => name.to_string(),
    }
}

fn inventory(ctx: &TabCtx) -> Element {
    let (world, state) = (&ctx.world, &ctx.state);
    let mut inv: IndexMap<String, f64> = IndexMap::new();
    for (k, v) in state.inv.entries() {
        inv.insert(k.clone(), *v);
    }
    let own = |id: &str| inv.get(id).copied().unwrap_or(0.0);
    let items: Vec<_> = world.items.values();
    let mut placed: JsSet<String> = JsSet::new();
    for c in &world.graph.checks {
        placed.add(c.item.clone());
    }
    let tools: Vec<_> = items.iter().filter(|i| matches!(i.kind, ItemKind::Tool | ItemKind::Skill) && placed.has(&i.id)).collect();
    let cons: Vec<_> = items.iter().filter(|i| i.kind == ItemKind::Consumable).collect();
    let owned_tools = tools.iter().filter(|t| own(&t.id) > 0.0).count();
    let total = |id: &str| world.graph.checks.iter().filter(|c| c.item == id).count() as f64;
    let keys: Vec<_> = items.iter().filter(|i| i.kind == ItemKind::Key).collect();
    let small = keys.iter().filter(|k| k.id.starts_with("key:")).fold(0.0, |a, k| a + own(&k.id));
    let big = keys.iter().filter(|k| !k.id.starts_with("key:")).fold(0.0, |a, k| a + own(&k.id));
    let quest: Vec<_> = items.iter().filter(|i| matches!(i.kind, ItemKind::Quest | ItemKind::Flag) && own(&i.id) > 0.0).collect();

    let tool_chips = h("span").a("class", "pa-chips").ks(tools.iter().map(|t| {
        let title = format!("{}{}", t.name, if own(&t.id) != 0.0 { "" } else { " (not yet)" });
        chip(world, &t.id, 1.0, &ChipOpts { ghost: own(&t.id) == 0.0, title: Some(&title), ..Default::default() })
    }));
    let cons_chips = h("span").a("class", "pa-chips").ks(cons.iter().map(|c| {
        let cap = f64::from(capacity(&world.items, &inv, &c.id));
        let ren = state.renewable.contains(&c.id);
        let extra = if cap != 0.0 { format!("{}{}", to_js_string(cap), if ren { " ↻" } else { "" }) } else { "none".into() };
        let title = format!(
            "{}: {}{}",
            c.name,
            if cap != 0.0 { format!("carry up to {}", to_js_string(cap)) } else { "cannot carry yet".into() },
            if ren {
                ", renewable (a refill is reachable)"
            } else if cap != 0.0 {
                ", no refill reachable yet"
            } else {
                ""
            }
        );
        chip(world, &c.id, 1.0, &ChipOpts { ghost: cap == 0.0, extra: Some(&extra), title: Some(&title), ..Default::default() })
    }));
    let stat = |label: &str, v: String, title: Option<&str>| h("div").a("class", "pa-stat").ao("title", title).k(h("span").a("class", "pa-stat-v").k(v)).k(h("span").a("class", "pa-stat-k").k(label));
    let n = to_js_string;

    h("section")
        .a("class", "pa-inv")
        .a("aria-label", "Inventory")
        .k(h("div")
            .a("class", "pa-sec-h")
            .k(h("h3").a("class", "pa-label").k("Inventory"))
            .k(h("span").a("class", "pa-muted pa-num").k(format!("after sphere {} of {}", n(state.sphere), n(world.solution.spheres.len() as f64 - 1.0)))))
        .k(h("div")
            .a("class", "pa-stats")
            .k(stat("medallions", format!("{}/{}", n(own("medallion")), n(total("medallion"))), None))
            .k(stat("heart pieces", format!("{}/{}", n(own("heart")), n(total("heart"))), None))
            .k(stat("small keys", n(small), Some("Small keys picked up (spent keys still count here)")))
            .k(stat("big keys", n(big), None))
            .k(stat("tools", format!("{}/{}", owned_tools, tools.len()), None)))
        .k(h("div").a("class", "pa-kv").k(h("span").a("class", "pa-tf-k").k("tools")).k(tool_chips))
        .k(h("div").a("class", "pa-kv").k(h("span").a("class", "pa-tf-k").k("ammo")).k(cons_chips))
        .ko((!quest.is_empty()).then(|| {
            h("div").a("class", "pa-kv").k(h("span").a("class", "pa-tf-k").k("quest")).k(h("span").a("class", "pa-chips").ks(quest.iter().map(|q| chip(world, &q.id, 1.0, &ChipOpts::default()))))
        }))
        .k(h("p").a("class", "pa-note").k("↻ renewable: a refill source for it is reachable, so gates that spend it stay open."))
        .el()
}

/// `Math.random().toString(36).slice(2, 7)`
fn rand_id() -> String {
    let s = radix_string(pcore::env::random(), 36);
    s.chars().skip(2).take(5).collect()
}

impl PlaythroughTab {
    fn ensure(&self, ctx: &TabCtx) {
        let same = self.for_world.borrow().upgrade().is_some_and(|w| Rc::ptr_eq(&w, &ctx.world));
        if !same {
            *self.open_zones.borrow_mut() = JsSet::new();
            *self.for_world.borrow_mut() = Rc::downgrade(&ctx.world);
        }
    }
    fn q(&self, a: &str, v: &str) -> Vec<Element> {
        query_all(&self.el, &format!("[{a}=\"{}\"]", css_escape(v)))
    }
}

impl TabView for PlaythroughTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn render(&self, ctx: &TabCtx) {
        let (world, state, ix) = (&ctx.world, &ctx.state, &ctx.ix);
        self.ensure(ctx);
        let list = h("ol").a("class", "pa-tl").a("aria-label", "Spheres").el();
        let kind_of = |id: &str| world.items.get(id).map(|d| d.kind);
        for sp in &world.solution.spheres {
            let k = sp.index as f64;
            let cur = k == state.sphere;
            let main: Vec<_> = sp.collected.iter().filter(|c| kind_of(&c.item) != Some(ItemKind::Key)).collect();
            let keys: Vec<_> = sp.collected.iter().filter(|c| kind_of(&c.item) == Some(ItemKind::Key)).collect();
            let zones_open = self.open_zones.borrow().has(&(k as u64));
            let cb = ctx.cb.clone();
            let nl = sp.new_locs.len();
            let nc = sp.collected.len();
            let li = h("li")
                .a("class", format!("pa-sp{}{}", if cur { " is-current" } else { "" }, if k > state.sphere { " is-future" } else { "" }))
                .a("data-sphere", to_js_string(k))
                .k(h("span").a("class", "pa-sp-dot").a("aria-hidden", "true"))
                .k(h("div")
                    .a("class", "pa-sp-head")
                    .k(h("button")
                        .a("class", "pa-sp-btn")
                        .a("type", "button")
                        .ao("aria-current", cur.then_some("step"))
                        .on("click", move |_| cb.set_sphere(k))
                        .a("title", format!("Show the world after sphere {}", to_js_string(k)))
                        .k(h("span").a("class", "pa-sp-k").k(format!("Sphere {}", to_js_string(k)))))
                    .k(h("span").a("class", "pa-muted pa-num").k(format!("{nl} new zone{} · {nc} item{}", s(nl, "", "s"), s(nc, "", "s")))))
                .el();
            if !main.is_empty() {
                let ul = h("ul").a("class", "pa-got").el();
                for c in main {
                    let chk = ix.check.get(&c.check).cloned();
                    let (cb, loc) = (ctx.cb.clone(), chk.as_ref().map(|c| c.loc.clone()));
                    let phases: Vec<Phase> = chk.as_ref().map_or(Vec::new(), |chk| {
                        let mut s = JsSet::new();
                        req_phases(&chk.req, &mut s);
                        s.iter().copied().collect()
                    });
                    append(
                        &ul,
                        h("li")
                            .a("data-check", &c.check)
                            .k(chip(world, &c.item, 1.0, &ChipOpts::default()))
                            .k(h("button")
                                .a("class", "pa-link")
                                .a("type", "button")
                                .on("click", move |_| {
                                    if let Some(l) = &loc {
                                        cb.focus_loc(l)
                                    }
                                })
                                .ao("title", chk.as_ref().and_then(|c| ix.loc.get(&c.loc)).map(|l| l.name.clone()))
                                .k(chk.as_ref().map_or(c.check.clone(), |c| c.label.clone())))
                            .ks(phases.into_iter().map(|p| phase_mark(p, ""))),
                    );
                }
                append(&li, ul);
            }
            if !keys.is_empty() || !sp.opened.is_empty() {
                let line = h("div").a("class", "pa-keys").el();
                if !keys.is_empty() {
                    append(&line, h("span").a("class", "pa-tf-k").k("keys"));
                    for c in keys {
                        let chk = ix.check.get(&c.check);
                        let scope = c.item.split(':').nth(1).unwrap_or("").to_string();
                        let where_ = chk.and_then(|chk| ix.loc.get(&chk.loc)).map_or(String::new(), |l| l.name.clone());
                        let (cb, loc) = (ctx.cb.clone(), chk.map(|c| c.loc.clone()));
                        let b = h("button")
                            .a("class", "pa-keybtn")
                            .a("type", "button")
                            .a("data-check", &c.check)
                            .a("title", format!("{} – {where_}", world.items.get(&c.item).map_or(c.item.as_str(), |d| d.name.as_str())))
                            .on("click", move |_| {
                                if let Some(l) = &loc {
                                    cb.focus_loc(l)
                                }
                            })
                            .k(chip(world, &c.item, 1.0, &ChipOpts { compact: true, ..Default::default() }))
                            .k(h("span").a("class", "pa-keyscope").k(scope));
                        append(&line, b);
                    }
                }
                if !sp.opened.is_empty() {
                    append(&line, h("span").a("class", "pa-tf-k").k("doors"));
                    for eid in &sp.opened {
                        let e = ix.edge.get(eid);
                        let nm = match e {
                            Some(e) => format!("{} → {}", short(ix.loc.get(&e.a).map(|l| l.name.as_str())), short(ix.loc.get(&e.b).map(|l| l.name.as_str()))),
                            None => eid.clone(),
                        };
                        let (cb, b) = (ctx.cb.clone(), e.map(|e| e.b.clone()));
                        append(
                            &line,
                            h("button")
                                .a("class", "pa-door")
                                .a("type", "button")
                                .a("data-edge", eid)
                                .a("title", format!("Unlocked: {nm}"))
                                .on("click", move |_| {
                                    if let Some(b) = &b {
                                        cb.focus_loc(b)
                                    }
                                })
                                .k(nm),
                        );
                    }
                }
                append(&li, line);
            }
            if nl > 0 {
                let zid = format!("pa-z-{}-{}", to_js_string(k), rand_id());
                let (oz, rr) = (self.open_zones.clone(), ctx.rerender.clone());
                let btn = h("button")
                    .a("class", "pa-more")
                    .a("type", "button")
                    .a("aria-expanded", if zones_open { "true" } else { "false" })
                    .a("aria-controls", &zid)
                    .on("click", move |_| {
                        {
                            let mut o = oz.borrow_mut();
                            if o.has(&(k as u64)) {
                                o.delete(&(k as u64));
                            } else {
                                o.add(k as u64);
                            }
                        }
                        rr();
                    })
                    .k(if zones_open { "Hide new zones".to_string() } else { format!("Show {nl} new zone{}", s(nl, "", "s")) });
                append(&li, btn);
                if zones_open {
                    append(
                        &li,
                        h("ul").a("class", "pa-zones").a("id", &zid).ks(sp.new_locs.iter().map(|l| {
                            let (cb, l2) = (ctx.cb.clone(), l.clone());
                            let name = ix.loc.get(l).map(|x| x.name.clone()).filter(|x| !x.is_empty()).unwrap_or_else(|| l.clone());
                            h("li").a("data-loc", l).k(h("button").a("class", "pa-link").a("type", "button").on("click", move |_| cb.focus_loc(&l2)).k(name))
                        })),
                    );
                }
            }
            if nc == 0 && nl == 0 {
                append(&li, h("p").a("class", "pa-none").k("Nothing new."));
            }
            append(&list, li);
        }
        replace_children(
            &self.el,
            vec![
                inventory(ctx).into(),
                h("h3").a("class", "pa-label pa-sec-t").k("Solver spheres").into(),
                h("p").a("class", "pa-note").k("A sphere is everything the player can reach with what they own, then picks up at once. Click a sphere to scrub the map to it.").into(),
                list.into(),
            ],
        );
    }
    fn reveal(&self, sel: &Sel, ctx: &TabCtx) -> Option<bool> {
        self.ensure(ctx);
        if sel.check().is_some() || sel.edge().is_some() {
            return Some(false);
        }
        let loc = sel_loc(&ctx.ix, Some(&ctx.state), Some(sel));
        let k = loc.and_then(|l| ctx.world.solution.loc_sphere.get(&l).copied());
        let Some(k) = k else { return Some(false) };
        if self.open_zones.borrow().has(&(k as u64)) {
            return Some(false);
        }
        self.open_zones.borrow_mut().add(k as u64);
        Some(true)
    }
    fn match_sel(&self, sel: &Sel, ctx: &TabCtx) -> Vec<Element> {
        if let Some(c) = sel.check() {
            return self.q("data-check", c);
        }
        if let Some(e) = sel.edge() {
            let hit = self.q("data-edge", e);
            if !hit.is_empty() {
                return hit;
            }
        }
        if let Some(n) = sel.npc() {
            let offers: Vec<String> = ctx.ix.npc.get(n).map_or(Vec::new(), |n| n.stages.iter().flat_map(|s| s.offers.clone()).collect());
            let hits: Vec<Element> = offers.iter().flat_map(|c| self.q("data-check", c)).collect();
            if !hits.is_empty() {
                return hits;
            }
        }
        match sel_loc(&ctx.ix, Some(&ctx.state), Some(sel)) {
            Some(l) => self.q("data-loc", &l),
            None => vec![],
        }
    }
    fn on_state(&self, ctx: &TabCtx) -> Option<Element> {
        self.el.query_selector(&format!("[data-sphere=\"{}\"]", to_js_string(ctx.state.sphere))).ok().flatten()
    }
}
