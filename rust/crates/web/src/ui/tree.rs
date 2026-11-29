//! Port of `demo/src/ui/tree.ts`.
//! Hierarchy tab: World > Region > Place > Room, every row showing the same three fields:
//! needs (entry gate), provides (items inside), and, when expanded, what is promised on entry.

use super::shared::{chip_list, enemy_drops, enemy_name, enemy_summary, focus_loc_of, lock_icon, sel_loc, Sel};
use super::tab::{TabCtx, TabView};
use crate::dom::{append, h, query_all, replace_children};
use jsnum::{to_js_string, JsSet};
use pcore::req::fmt_req;
use pcore::types::{HKind, HNode, Req, World};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use web_sys::{Element, HtmlElement};

fn kind_str(k: HKind) -> &'static str {
    match k {
        HKind::Game => "game",
        HKind::World => "world",
        HKind::Region => "region",
        HKind::Place => "place",
        HKind::Room => "room",
    }
}
fn kind_label(k: HKind) -> &'static str {
    match k {
        HKind::Game => "Game",
        HKind::World => "World",
        HKind::Region => "Region",
        HKind::Place => "Place",
        HKind::Room => "Room",
    }
}

pub struct TreeTab {
    el: HtmlElement,
    open: Rc<RefCell<JsSet<String>>>,
    for_world: RefCell<Weak<World>>,
}

pub fn create_tree_tab() -> Rc<TreeTab> {
    Rc::new(TreeTab {
        el: h("div").a("class", "pa-tree").a("role", "tree").a("aria-label", "World hierarchy").html(),
        open: Rc::new(RefCell::new(JsSet::new())),
        for_world: RefCell::new(Weak::new()),
    })
}

fn defaults(open: &mut JsSet<String>, n: &HNode) {
    if matches!(n.kind, HKind::Game | HKind::World | HKind::Region) {
        open.add(n.id.clone());
    }
    for c in &n.children {
        defaults(open, c);
    }
}

impl TreeTab {
    fn row(&self, ctx: &TabCtx, n: &HNode, depth: f64) -> Element {
        let (world, state, ix) = (&ctx.world, &ctx.state, &ctx.ix);
        let empty: Vec<String> = Vec::new();
        let sub = ix.sub_locs.get(&n.id).unwrap_or(&empty);
        let reach = if !sub.is_empty() { sub.iter().any(|l| state.reachable.contains(l)) } else { true };
        let fresh = sub.iter().any(|l| state.fresh.contains(l));
        let is_open = self.open.borrow().has(&n.id);
        let has_kids = !n.children.is_empty();
        let toggle = {
            let (open, id, rr) = (self.open.clone(), n.id.clone(), ctx.rerender.clone());
            move |_| {
                {
                    let mut o = open.borrow_mut();
                    if o.has(&id) {
                        o.delete(&id);
                    } else {
                        o.add(id.clone());
                    }
                }
                rr();
            }
        };
        let target = focus_loc_of(ix, n);
        let sub2 = match (&n.meta.place_kind, &n.meta.biome) {
            (Some(p), _) if !p.is_empty() => p.clone(),
            (_, Some(b)) if !b.is_empty() && n.kind != HKind::Game => b.clone(),
            _ => String::new(),
        };
        let cb = ctx.cb.clone();
        let t2 = target.clone();
        let head = h("div")
            .a("class", "pa-trow-head")
            .k(h("button")
                .a("class", "pa-tw")
                .a("type", "button")
                .a("aria-expanded", if is_open { "true" } else { "false" })
                .a("aria-label", format!("{} {}", if is_open { "Collapse" } else { "Expand" }, n.name))
                .on("click", toggle)
                .k(h("span").a("aria-hidden", "true").k(if is_open { "▾" } else { "▸" })))
            .k(h("span").a("class", format!("pa-kind is-{}", kind_str(n.kind))).k(kind_label(n.kind)))
            .k(h("button")
                .a("class", "pa-tname")
                .a("type", "button")
                .flag("disabled", target.is_none())
                .ao("title", target.as_ref().map(|_| format!("Show {} on the map", n.name)))
                .on("click", move |_| {
                    if let Some(t) = &t2 {
                        cb.focus_loc(t);
                    }
                })
                .k(if n.name.is_empty() { "(unnamed)" } else { n.name.as_str() })
                .ko((!sub2.is_empty()).then(|| h("span").a("class", "pa-tsub").k(&sub2))))
            .ko((fresh && n.kind != HKind::Game && n.kind != HKind::World).then(|| h("span").a("class", "pa-tag is-fresh").a("title", "Became reachable in this sphere").k("new")))
            .el();
        let fields = h("div")
            .a("class", "pa-tfields")
            .k(h("div").a("class", "pa-tf").k(h("span").a("class", "pa-tf-k").k("needs")).k(if n.needs == Req::None {
                h("span").a("class", "pa-none").k("free")
            } else {
                h("span").a("class", "pa-need").k(lock_icon()).k(fmt_req(&n.needs, &world.items))
            }))
            .k(h("div").a("class", "pa-tf").k(h("span").a("class", "pa-tf-k").k("gives")).k(chip_list(world, &n.provides, false, Some("nothing"))))
            .ko(is_open.then(|| h("div").a("class", "pa-tf").k(h("span").a("class", "pa-tf-k").k("on entry")).k(chip_list(world, &n.entry_caps, false, Some("nothing promised")))))
            .el();
        let foes = if matches!(n.kind, HKind::Game | HKind::World) { Vec::new() } else { ix.node_enemies.get(&n.id).cloned().unwrap_or_default() };
        if !foes.is_empty() {
            let sum = enemy_summary(&foes);
            let icon = foes.iter().find(|f| enemy_name(&f.obj) == sum.kinds[0].0).and_then(|f| f.obj.icon.clone()).filter(|i| !i.is_empty()).unwrap_or_else(|| "⚔".into());
            let nf = foes.len() as f64;
            append(
                &fields,
                h("div").a("class", "pa-tf").k(h("span").a("class", "pa-tf-k").k("enemies")).k(h("span")
                    .a("class", "pa-foe")
                    .a("title", format!("{} enem{} inside", to_js_string(nf), if nf == 1.0 { "y" } else { "ies" }))
                    .k(h("span").a("class", "pa-foe-i").a("aria-hidden", "true").k(icon))
                    .k(sum.text.clone())),
            );
            if is_open {
                let names: Vec<String> = sum.kinds.iter().map(|k| k.0.clone()).collect();
                let mut locs = JsSet::new();
                for l in sub {
                    locs.add(l.clone());
                }
                let drops = enemy_drops(world, &names, Some(&locs));
                let mut gives: JsSet<String> = JsSet::new();
                for d in &drops {
                    gives.add(d.gives.clone());
                }
                let gives: Vec<String> = gives.iter().cloned().collect();
                append(
                    &fields,
                    h("div").a("class", "pa-tf").k(h("span").a("class", "pa-tf-k").k("drops")).k(if !drops.is_empty() { chip_list(world, &gives, false, None) } else { h("span").a("class", "pa-none").k("nothing listed").el() }),
                );
            }
        }
        let r = h("div")
            .a("class", format!("pa-trow is-{}{}", kind_str(n.kind), if reach { "" } else { " is-dim" }))
            .a("data-node", &n.id)
            .st("--depth", to_js_string(depth))
            .k(head)
            .k(fields)
            .el();
        let wrap = h("div").a("class", "pa-tnode").a("role", "treeitem").ao("aria-expanded", has_kids.then_some(if is_open { "true" } else { "false" })).k(r).el();
        if is_open && has_kids {
            let kids = h("div").a("class", "pa-tkids").a("role", "group").el();
            for c in &n.children {
                append(&kids, self.row(ctx, c, depth + 1.0));
            }
            append(&wrap, kids);
        }
        wrap
    }

    fn ensure(&self, ctx: &TabCtx) {
        let same = self.for_world.borrow().upgrade().is_some_and(|w| Rc::ptr_eq(&w, &ctx.world));
        if !same {
            let mut o = JsSet::new();
            defaults(&mut o, &ctx.world.tree);
            *self.open.borrow_mut() = o;
            *self.for_world.borrow_mut() = Rc::downgrade(&ctx.world);
        }
    }

    fn node_for(&self, sel: &Sel, ctx: &TabCtx) -> Option<Rc<HNode>> {
        let loc = sel_loc(&ctx.ix, Some(&ctx.state), Some(sel))?;
        ctx.ix.loc_node.get(&loc).cloned()
    }
}

impl TabView for TreeTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn render(&self, ctx: &TabCtx) {
        self.ensure(ctx);
        replace_children(
            &self.el,
            vec![
                h("p").a("class", "pa-note").k("Every level answers the same three questions: what it needs to get in, what it gives, and what the player is guaranteed to own on entry. Expand a row to see the promise.").into(),
                self.row(ctx, &ctx.world.tree, 0.0).into(),
            ],
        );
    }
    fn reveal(&self, sel: &Sel, ctx: &TabCtx) -> Option<bool> {
        self.ensure(ctx);
        let n = self.node_for(sel, ctx);
        let mut changed = false;
        let mut p = n.and_then(|n| ctx.ix.parent.get(&n.id).cloned());
        while let Some(pp) = p {
            if !self.open.borrow().has(&pp.id) {
                self.open.borrow_mut().add(pp.id.clone());
                changed = true;
            }
            p = ctx.ix.parent.get(&pp.id).cloned();
        }
        Some(changed)
    }
    fn match_sel(&self, sel: &Sel, ctx: &TabCtx) -> Vec<Element> {
        match self.node_for(sel, ctx) {
            Some(n) => query_all(&self.el, &format!("[data-node=\"{}\"]", css_escape(&n.id))),
            None => vec![],
        }
    }
}

/// `CSS.escape(s)`
pub fn css_escape(s: &str) -> String {
    let css = js_sys::Reflect::get(&crate::dom::win(), &"CSS".into()).unwrap();
    let f: js_sys::Function = js_sys::Reflect::get(&css, &"escape".into()).unwrap().into();
    f.call1(&css, &s.into()).unwrap().as_string().unwrap_or_default()
}
