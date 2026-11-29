//! Port of `demo/src/ui/shared.ts`.
//! Shared helpers for the side panels: tiny DOM builders (in `crate::dom`), item chips, and an
//! index over the World.

use crate::dom::{h, media, s, El};
use indexmap::IndexMap;
use jsnum::math;
use std::collections::{HashMap, HashSet};
use pcore::req::{eval_req, Caps};
use pcore::types::{Check, Edge, HKind, HNode, Loc, MapObject, Npc, ObjKind, Phase, Req, Source, World};
use pcore::view::WorldState;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlElement};

/// Small padlock drawn with currentColor (avoids depending on an emoji font).
pub fn lock_icon() -> Element {
    s("svg")
        .a("class", "pa-ico")
        .a("viewBox", "0 0 12 12")
        .a("aria-hidden", "true")
        .k(s("path").a("d", "M3.5 5.5V4a2.5 2.5 0 0 1 5 0v1.5").a("fill", "none").a("stroke", "currentColor").a("stroke-width", "1.4"))
        .k(s("rect").a("x", "2").a("y", "5.5").a("width", "8").a("height", "5.5").a("rx", "1.2").a("fill", "currentColor"))
        .el()
}

/// Scroll `el` into view inside `box` only (never scrolls the page).
pub fn scroll_within(bx: &HtmlElement, el: &Element, center: bool) {
    let b = bx.get_bounding_client_rect();
    let r = el.get_bounding_client_rect();
    let top = r.top() - b.top() + bx.scroll_top() as f64;
    let pad = 12.0;
    let reduce = media("(prefers-reduced-motion: reduce)");
    let ch = bx.client_height() as f64;
    let target = if center {
        Some(top - (ch - math::min(r.height(), ch)) / 2.0)
    } else if r.top() < b.top() + pad {
        Some(top - pad)
    } else if r.bottom() > b.bottom() - pad {
        Some(top + r.height() - ch + pad)
    } else {
        None
    };
    let Some(target) = target else { return };
    let o = web_sys::ScrollToOptions::new();
    o.set_top(math::max(0.0, target));
    o.set_behavior(if reduce { web_sys::ScrollBehavior::Auto } else { web_sys::ScrollBehavior::Smooth });
    bx.scroll_to_with_scroll_to_options(&o);
}

// ---------------------------------------------------------------- chips
pub fn item_name(world: &World, id: &str) -> String {
    world.items.get(id).map_or_else(|| id.to_string(), |d| d.name.clone())
}

#[derive(Default)]
pub struct ChipOpts<'a> {
    pub compact: bool,
    pub ghost: bool,
    pub extra: Option<&'a str>,
    pub title: Option<&'a str>,
}

/// `×n`
pub fn times(n: f64) -> String {
    format!("×{}", jsnum::to_js_string(n))
}

/// One pill: coloured glyph + name (+ ×n). `compact` drops the name (kept as tooltip).
pub fn chip(world: &World, id: &str, count: f64, opts: &ChipOpts) -> Element {
    let def = world.items.get(id);
    let name = def.map_or(id, |d| d.name.as_str());
    let title = opts.title.map(str::to_string).unwrap_or_else(|| if count > 1.0 { format!("{name} {}", times(count)) } else { name.to_string() });
    h("span")
        .a("class", format!("pa-chip{}{}", if opts.compact { " is-compact" } else { "" }, if opts.ghost { " is-ghost" } else { "" }))
        .st("--chip-c", def.map_or("currentColor", |d| d.color.as_str()))
        .a("title", title)
        .k(h("span").a("class", "pa-chip-g").a("aria-hidden", "true").k(def.map_or("?", |d| d.icon.as_str())))
        .k(if opts.compact { h("span").a("class", "pa-sr").k(name) } else { h("span").a("class", "pa-chip-n").k(name) })
        .ko((count > 1.0).then(|| h("span").a("class", "pa-chip-x").k(times(count))))
        .ko(opts.extra.filter(|e| !e.is_empty()).map(|e| h("span").a("class", "pa-chip-x").k(e)))
        .el()
}

/// Collapse duplicates ("♥ ×3") while keeping first-seen order.
pub fn count_items<S: AsRef<str>>(ids: &[S]) -> Vec<(String, usize)> {
    let mut m: IndexMap<&str, usize> = IndexMap::new();
    for id in ids {
        *m.entry(id.as_ref()).or_default() += 1;
    }
    m.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

pub fn chip_list<S: AsRef<str>>(world: &World, ids: &[S], compact: bool, empty: Option<&str>) -> Element {
    let bx = h("span").a("class", "pa-chips").el();
    let counted = count_items(ids);
    if counted.is_empty() {
        if let Some(e) = empty.filter(|e| !e.is_empty()) {
            crate::dom::append(&bx, h("span").a("class", "pa-none").k(e));
        }
    }
    for (id, n) in counted {
        crate::dom::append(&bx, chip(world, &id, n as f64, &ChipOpts { compact, ..Default::default() }));
    }
    bx
}

// ---------------------------------------------------------------- index
pub struct EnemyInfo {
    pub obj: MapObject,
    pub loc: String,
    pub dim: String,
}

pub struct Index {
    /// by id, in tree order (pre-order)
    pub node: IndexMap<String, Rc<HNode>>,
    pub parent: HashMap<String, Rc<HNode>>,
    pub loc: HashMap<String, Loc>,
    pub check: HashMap<String, Check>,
    pub edge: HashMap<String, Edge>,
    pub npc: HashMap<String, Npc>,
    /** loc -> hierarchy node that owns it */
    pub loc_node: HashMap<String, Rc<HNode>>,
    /** loc -> region node above it (or null for interiors without one) */
    pub loc_region: HashMap<String, Rc<HNode>>,
    /** every loc inside a node's subtree */
    pub sub_locs: HashMap<String, Vec<String>>,
    pub enemies: Vec<Rc<EnemyInfo>>,
    /** enemies inside each node's subtree */
    pub node_enemies: HashMap<String, Vec<Rc<EnemyInfo>>>,
}

fn walk(n: &HNode, p: Option<&Rc<HNode>>, node: &mut IndexMap<String, Rc<HNode>>, parent: &mut HashMap<String, Rc<HNode>>, sub: &mut HashMap<String, Vec<String>>) -> Vec<String> {
    let me = Rc::new(n.clone());
    node.insert(n.id.clone(), me.clone());
    if let Some(p) = p {
        parent.insert(n.id.clone(), p.clone());
    }
    let mut all = n.locs.clone();
    for c in &n.children {
        all.extend(walk(c, Some(&me), node, parent, sub));
    }
    sub.insert(n.id.clone(), all.clone());
    all
}

fn map_by<T: Clone>(v: &[T], id: impl Fn(&T) -> &String) -> HashMap<String, T> {
    v.iter().map(|x| (id(x).clone(), x.clone())).collect()
}

pub fn build_index(world: &World) -> Index {
    let mut node = IndexMap::new();
    let mut parent = HashMap::new();
    let mut sub_locs = HashMap::new();
    walk(&world.tree, None, &mut node, &mut parent, &mut sub_locs);
    let loc = map_by(&world.graph.locs, |l| &l.id);
    // (a loc listed by several nodes belongs to the last in tree order)
    let mut loc_node: HashMap<String, Rc<HNode>> = node.values().flat_map(|n| n.locs.iter().map(move |l| (l.clone(), n.clone()))).collect();
    let mut loc_region: HashMap<String, Rc<HNode>> = HashMap::new();
    for l in &world.graph.locs {
        let mut n = loc_node.get(&l.id).or_else(|| node.get(&l.hnode)).cloned();
        if let Some(nn) = &n {
            loc_node.entry(l.id.clone()).or_insert_with(|| nn.clone());
        }
        while let Some(nn) = n.clone() {
            if nn.kind == HKind::Region {
                break;
            }
            n = parent.get(&nn.id).cloned();
        }
        if let Some(n) = n {
            loc_region.insert(l.id.clone(), n);
        }
    }
    let enemies: Vec<Rc<EnemyInfo>> = collect_enemies(world).into_iter().map(Rc::new).collect();
    let mut node_enemies: HashMap<String, Vec<Rc<EnemyInfo>>> = HashMap::new();
    for e in &enemies {
        let mut n = loc_node.get(&e.loc).cloned();
        while let Some(nn) = n {
            node_enemies.entry(nn.id.clone()).or_default().push(e.clone());
            n = parent.get(&nn.id).cloned();
        }
    }
    Index {
        node,
        parent,
        loc,
        loc_node,
        loc_region,
        sub_locs,
        enemies,
        node_enemies,
        check: map_by(&world.graph.checks, |c| &c.id),
        edge: map_by(&world.graph.edges, |e| &e.id),
        npc: map_by(&world.npcs, |n| &n.id),
    }
}

/// A loc to focus for a node: its own, else the first descendant's, else the nearest ancestor's.
pub fn focus_loc_of(ix: &Index, n: &HNode) -> Option<String> {
    if let Some(own) = ix.sub_locs.get(&n.id).and_then(|v| v.first()).filter(|s| !s.is_empty()) {
        return Some(own.clone());
    }
    let mut p = ix.parent.get(&n.id).cloned();
    while let Some(pp) = p {
        if let Some(l) = pp.locs.first().filter(|s| !s.is_empty()) {
            return Some(l.clone());
        }
        p = ix.parent.get(&pp.id).cloned();
    }
    None
}

pub fn caps_of(world: &World, state: &WorldState) -> Caps {
    let mut inv = IndexMap::new();
    for (k, v) in state.inv.entries() {
        inv.insert(k.clone(), *v);
    }
    Caps { inv, renewable: state.renewable.clone(), any_time: Some(world.graph.time_flows) }
}

/// Logically satisfiable at this sphere (time requirements count as "can be waited for").
pub fn req_ok(world: &World, state: &WorldState, req: &Req) -> bool {
    eval_req(req, &caps_of(world, state), &world.items)
}

// ---------------------------------------------------------------- time of day
pub fn phase_of(state: Option<&WorldState>) -> Option<Phase> {
    state.map(|s| s.phase)
}

pub fn phase_str(p: Phase) -> &'static str {
    match p {
        Phase::Day => "day",
        Phase::Night => "night",
    }
}

/// Phases a requirement mentions, in the order first mentioned (empty for timeless requirements).
pub fn req_phases(req: &Req) -> Vec<Phase> {
    fn add(req: &Req, out: &mut Vec<Phase>) {
        match req {
            Req::Time { phase } => {
                if !out.contains(phase) {
                    out.push(*phase);
                }
            }
            Req::All { of } | Req::Any { of } => of.iter().for_each(|r| add(r, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    add(req, &mut out);
    out
}

/// Like evalReq, but a time requirement only holds in its own phase (when `phase` is known).
pub fn eval_now(req: &Req, caps: &Caps, world: &World, phase: Option<Phase>) -> bool {
    match req {
        Req::Time { phase: p } => eval_req(req, caps, &world.items) && (phase.is_none() || phase == Some(*p)),
        Req::All { of } => of.iter().all(|r| eval_now(r, caps, world, phase)),
        Req::Any { of } => of.iter().any(|r| eval_now(r, caps, world, phase)),
        _ => eval_req(req, caps, &world.items),
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Open,
    Wait,
    Locked,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Open => "open",
            Status::Wait => "wait",
            Status::Locked => "locked",
        }
    }
}

/// 'open' = passable now, 'wait' = only the time of day is wrong, 'locked' = something else is missing
pub fn req_status(world: &World, state: &WorldState, req: &Req) -> Status {
    let caps = caps_of(world, state);
    if !eval_req(req, &caps, &world.items) {
        return Status::Locked;
    }
    if eval_now(req, &caps, world, phase_of(Some(state))) {
        Status::Open
    } else {
        Status::Wait
    }
}

pub fn phase_glyph(p: Phase) -> &'static str {
    match p {
        Phase::Day => "☀",
        Phase::Night => "☾",
    }
}
pub fn phase_only(p: Phase) -> &'static str {
    match p {
        Phase::Day => "by day only",
        Phase::Night => "at night only",
    }
}

pub fn phase_mark(p: Phase, extra: &str) -> Element {
    h("span")
        .a("class", format!("pa-phase is-{}", phase_str(p)))
        .a("title", if p == Phase::Night { "Only at night" } else { "Only by day" })
        .k(phase_glyph(p))
        .k(extra)
        .el()
}

// ---------------------------------------------------------------- enemies
/// Enemy map objects, each mapped through its tile's zone to a logic node.
pub fn collect_enemies(world: &World) -> Vec<EnemyInfo> {
    let mut out = Vec::new();
    for d in &world.dims {
        for o in &d.objects {
            if o.kind != ObjKind::Enemy {
                continue;
            }
            let zone_at = |i: f64| -> f64 { if i >= 0.0 && i < d.zone.len() as f64 && i.fract() == 0.0 { d.zone[i as usize] as f64 } else { f64::NAN } };
            let i = math::round(o.y) * d.w as f64 + math::round(o.x);
            let z = if i >= 0.0 && i < d.zone.len() as f64 { zone_at(i) } else { -1.0 };
            let mut loc = if z >= 0.0 { d.zone_loc.get(z as usize).cloned() } else { None };
            if loc.as_deref().is_none_or(str::is_empty) {
                loc = None;
                // standing on a solid tile: take the nearest walkable neighbour
                for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0)] {
                    let j = (math::round(o.y) + dy) * d.w as f64 + math::round(o.x) + dx;
                    if j >= 0.0 && j < d.zone.len() as f64 && zone_at(j) >= 0.0 {
                        loc = d.zone_loc.get(zone_at(j) as usize).cloned();
                        break;
                    }
                }
            }
            if let Some(loc) = loc.filter(|l| !l.is_empty()) {
                out.push(EnemyInfo { obj: o.clone(), loc, dim: d.id.clone() });
            }
        }
    }
    out
}

pub fn enemy_name(o: &MapObject) -> String {
    if !o.label.is_empty() {
        return o.label.clone();
    }
    o.enemy.clone().filter(|e| !e.is_empty()).unwrap_or_else(|| "enemy".into())
}

pub struct EnemySummary {
    pub text: String,
    pub kinds: Vec<(String, usize, Option<Phase>)>,
}

/// "4 Knoblin, 2 Wisp (night)"
pub fn enemy_summary(list: &[Rc<EnemyInfo>]) -> EnemySummary {
    // (in the order first seen, then most common first: the sort is stable)
    let mut m: IndexMap<(String, Option<Phase>), usize> = IndexMap::new();
    for e in list {
        *m.entry((enemy_name(&e.obj), e.obj.phase)).or_default() += 1;
    }
    let mut kinds: Vec<_> = m.into_iter().map(|((n, p), c)| (n, c, p)).collect();
    kinds.sort_by_key(|k| std::cmp::Reverse(k.1));
    let text = kinds
        .iter()
        .map(|(n, c, p)| format!("{c} {n}{}", p.map_or(String::new(), |p| format!(" ({})", phase_str(p)))))
        .collect::<Vec<_>>()
        .join(", ");
    EnemySummary { text, kinds }
}

/// Sources dropped by enemies: their label starts with the enemy's name.
pub fn enemy_drops<'w>(world: &'w World, names: &[String], locs: Option<&HashSet<&String>>) -> Vec<&'w Source> {
    let roots: Vec<String> = names
        .iter()
        .map(|n| {
            let l = n.to_lowercase();
            l.strip_suffix('s').map(str::to_string).unwrap_or(l)
        })
        .collect();
    world.graph.sources.iter().filter(|s| locs.is_none_or(|l| l.contains(&s.loc)) && roots.iter().any(|r| !r.is_empty() && s.label.to_lowercase().starts_with(r.as_str()))).collect()
}

/// `{ loc?, checkId?, edgeId?, npcId? }`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sel {
    pub loc: Option<String>,
    pub check_id: Option<String>,
    pub edge_id: Option<String>,
    pub npc_id: Option<String>,
}
pub type Selection = Option<Sel>;

fn some(s: &Option<String>) -> Option<&String> {
    s.as_ref().filter(|x| !x.is_empty())
}
impl Sel {
    pub fn loc(&self) -> Option<&String> {
        some(&self.loc)
    }
    pub fn check(&self) -> Option<&String> {
        some(&self.check_id)
    }
    pub fn edge(&self) -> Option<&String> {
        some(&self.edge_id)
    }
    pub fn npc(&self) -> Option<&String> {
        some(&self.npc_id)
    }
}

/// The single loc a selection is "about", used by tabs that only think in zones.
pub fn sel_loc(ix: &Index, state: Option<&WorldState>, sel: Option<&Sel>) -> Option<String> {
    let sel = sel?;
    if let Some(l) = sel.loc() {
        return Some(l.clone());
    }
    if let Some(c) = sel.check() {
        return ix.check.get(c).map(|c| c.loc.clone());
    }
    if let Some(e) = sel.edge() {
        return ix.edge.get(e).map(|e| e.b.clone());
    }
    if let Some(n) = sel.npc() {
        let n = ix.npc.get(n)?;
        let k = state.and_then(|s| s.npc_stage.get(&n.id).copied()).unwrap_or(0.0);
        let at = if k >= 0.0 && k.fract() == 0.0 { n.stages.get(k as usize) } else { None };
        return at.or(n.stages.first()).map(|s| s.loc.clone());
    }
    None
}

/// `x as HTMLElement`
pub fn html(e: &Element) -> &HtmlElement {
    e.unchecked_ref()
}

/// `El` for chaining: nothing more than `h` in TS, kept for readability
pub fn span(class: &str) -> El {
    h("span").a("class", class)
}
