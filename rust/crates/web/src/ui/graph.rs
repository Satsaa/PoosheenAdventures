//! Port of `demo/src/ui/graph.ts`.
//! Graph tab: the logic at region level as a node-link diagram (inline SVG).
//! Layout uses the real map anchors; worlds are stacked as bands (sky / overworld / underworld),
//! which works because stacked worlds share tile coordinates.

use super::shared::{focus_loc_of, phase_glyph, req_phases, req_status, sel_loc, Sel, Status};
use super::tab::{TabCtx, TabView};
use super::tree::css_escape;
use crate::dom::{append, h, query_all, replace_children, s, toggle_class, El};
use canon::{Canon, CV};
use jsnum::coll::cmp_utf16;
use crate::dom::bmath::{cos, sin};
use jsnum::math::{floor, hypot2};
use jsnum::{to_fixed, to_js_string, JsMap, JsSet};
use pcore::req::{fmt_req, req_items, TIME_ITEM};
use pcore::types::{Edge, GateKind, HKind, HNode, Phase, Req, World};
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::rc::{Rc, Weak};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, Element, HtmlCanvasElement, HtmlElement};

pub(super) const W: f64 = 360.0;
const MX: f64 = 24.0;
const NODE_R: f64 = 10.0;
pub(super) const SAT_R: f64 = 7.0;
const Y_STRETCH: f64 = 1.6; // panels are tall and narrow: spread the map vertically
pub(super) const FS: f64 = 10.0; // region label size (viewBox units)
pub(super) const EFS: f64 = 9.0; // edge label size

/// `Object.keys(PLACE_GLYPH)` order, with glyph and name
pub(super) const PLACES: [(&str, &str, &str); 9] = [
    ("dungeon", "♜", "dungeon"),
    ("cave", "◒", "cave"),
    ("alcove", "◆", "alcove"),
    ("sanctum", "★", "sanctum"),
    ("shop", "$", "shop"),
    ("npc", "☺", "NPC spot"),
    ("grove", "♣", "clearing"),
    ("house", "⌂", "house"),
    ("shrine", "✚", "shrine"),
];
fn place_glyph(k: &str) -> Option<&'static str> {
    PLACES.iter().find(|p| p.0 == k).map(|p| p.1)
}
fn band_order(kind: &str) -> f64 {
    match kind {
        "sky" => 0.0,
        "overworld" => 1.0,
        "underworld" => 2.0,
        "interior" => 3.0,
        _ => 9.0,
    }
}
/// an enum as the TS spells it (its canonical name)
fn cv_str<T: Canon>(v: &T) -> String {
    match v.to_cv() {
        CV::Str(s) => s,
        _ => unreachable!("a string union"),
    }
}

#[derive(Clone, Copy)]
pub(super) struct Rect {
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) w: f64,
    pub(super) h: f64,
}
pub(super) struct Sat {
    pub(super) place: HNode,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) glyph: &'static str,
    pub(super) entry: Option<Edge>,
}
pub(super) struct RNode {
    pub(super) region: HNode,
    pub(super) loc: String,
    pub(super) x: f64,
    pub(super) y: f64,
    pub(super) r: f64,
    pub(super) color: String,
    pub(super) sats: Vec<Sat>,
    pub(super) band: usize,
}
pub(super) struct Band {
    name: String,
    kind: String,
    top: f64,
    h: f64,
}
pub(super) struct Layout {
    pub(super) bands: Vec<Band>,
    pub(super) nodes: JsMap<String, RNode>,
    pub(super) height: f64,
    pub(super) region_edges: Vec<Edge>,
}

thread_local! {
    static UID: Cell<u32> = const { Cell::new(0) };
}

pub(super) fn status_class(s: Status) -> &'static str {
    match s {
        Status::Open => "is-on",
        Status::Wait => "is-wait",
        Status::Locked => "is-off",
    }
}
pub(super) struct EdgeRec {
    pub(super) e: Edge,
    pub(super) path: Element,
    pub(super) reach: bool,
    pub(super) label: Option<Element>,
    pub(super) timed: bool,
}

pub(super) fn overlap(a: &Rect, b: &Rect) -> f64 {
    0f64.max((a.x + a.w).min(b.x + b.w) - a.x.max(b.x)) * 0f64.max((a.y + a.h).min(b.y + b.h) - a.y.max(b.y))
}

pub(super) fn pick(cands: &[Rect], obstacles: &[Rect]) -> Rect {
    let mut best = cands[0];
    let mut best_score = f64::INFINITY;
    for c in cands {
        let mut sc = 0.0;
        for o in obstacles {
            sc += overlap(c, o);
        }
        if sc == 0.0 {
            return *c;
        }
        if sc < best_score {
            best_score = sc;
            best = *c;
        }
    }
    best
}

pub struct GraphTab {
    el: HtmlElement,
    id: String,
    layout: RefCell<Option<Layout>>,
    layout_for: RefCell<Weak<World>>,
    edge_recs: RefCell<Vec<EdgeRec>>,
    measure: RefCell<Option<CanvasRenderingContext2d>>,
    family: RefCell<String>,
}

pub fn create_graph_tab() -> Rc<GraphTab> {
    let n = UID.with(|u| {
        let n = u.get();
        u.set(n + 1);
        n
    });
    Rc::new(GraphTab {
        el: h("div").a("class", "pa-graph").html(),
        id: format!("pa{n}"),
        layout: RefCell::new(None),
        layout_for: RefCell::new(Weak::new()),
        edge_recs: RefCell::new(Vec::new()),
        measure: RefCell::new(None),
        family: RefCell::new("system-ui, sans-serif".into()),
    })
}

pub(super) struct Pending {
    pub(super) e: Edge,
    pub(super) rec: usize,
    pub(super) p: [f64; 6], // x1, y1, cx, cy, x2, y2
    pub(super) nx: f64,
    pub(super) ny: f64,
    pub(super) st: Status,
    pub(super) text: String,
    pub(super) glyph: Option<(String, String)>,
    pub(super) phase: Option<String>,
}
impl Pending {
    pub(super) fn pt(&self, t: f64) -> (f64, f64) {
        let [x1, y1, cx, cy, x2, y2] = self.p;
        ((1.0 - t) * (1.0 - t) * x1 + 2.0 * (1.0 - t) * t * cx + t * t * x2, (1.0 - t) * (1.0 - t) * y1 + 2.0 * (1.0 - t) * t * cy + t * t * y2)
    }
}

impl GraphTab {
    pub(super) fn text_w(&self, t: &str, fs: f64, weight: f64) -> f64 {
        if self.measure.borrow().is_none() {
            let c: Option<HtmlCanvasElement> = crate::dom::doc().create_element("canvas").ok().and_then(|c| c.dyn_into().ok());
            *self.measure.borrow_mut() = c.and_then(|c| c.get_context("2d").ok().flatten()).and_then(|x| x.dyn_into().ok());
        }
        if let Some(m) = self.measure.borrow().as_ref() {
            m.set_font(&format!("{} {}px {}", to_js_string(weight), to_js_string(fs), self.family.borrow()));
            return m.measure_text(t).map(|x| x.width()).unwrap_or(0.0);
        }
        t.encode_utf16().count() as f64 * fs * 0.56
    }

    fn compute_layout(&self, ctx: &TabCtx) -> Layout {
        let (world, ix) = (&ctx.world, &ctx.ix);
        let mut sorted: Vec<_> = world
            .tree
            .children
            .iter()
            .filter(|c| c.kind == HKind::World)
            .filter_map(|w| {
                let id = w.meta.dim.as_ref().unwrap_or(&w.id);
                world.dims.iter().find(|d| &d.id == id).map(|d| (w, d))
            })
            .collect();
        sorted.sort_by(|a, b| band_order(&cv_str(&a.1.kind)).partial_cmp(&band_order(&cv_str(&b.1.kind))).unwrap_or(Ordering::Equal));
        let mut bands: Vec<Band> = Vec::new();
        let mut nodes: JsMap<String, RNode> = JsMap::new();
        let mut y = 0.0;
        for (w, d) in sorted {
            let regions: Vec<&HNode> = w.children.iter().filter(|c| c.kind == HKind::Region).collect();
            if regions.is_empty() {
                continue;
            }
            let scale = (W - 2.0 * MX) / d.w;
            let anchors: Vec<(&HNode, f64, f64, String)> = regions
                .iter()
                .map(|r| {
                    let ri = d.regions.iter().find(|q| q.id == r.id);
                    let l = r.locs.first().and_then(|l| ix.loc.get(l));
                    let x = ri.map(|q| q.x).or(l.map(|l| l.x)).unwrap_or(0.0);
                    let y = ri.map(|q| q.y).or(l.map(|l| l.y)).unwrap_or(0.0);
                    (*r, x, y, ri.map_or("currentColor".to_string(), |q| q.color.clone()))
                })
                .collect();
            let min_y = anchors.iter().map(|a| a.2).fold(f64::INFINITY, jsnum::math::min);
            let max_y = anchors.iter().map(|a| a.2).fold(f64::NEG_INFINITY, jsnum::math::max);
            // panels are tall and narrow: give each band a height that grows with its region count
            let span = jsnum::math::max(1.0, (max_y - min_y) * scale);
            let stretch = jsnum::math::max(1.2, jsnum::math::min_n(&[3.0, (60.0 + regions.len() as f64 * 26.0) / span, Y_STRETCH * 1.6]));
            let head = 18.0;
            let pad_top = 26.0; // satellites sit above nodes
            let pad_bot = 26.0; // labels sit below nodes
            let band = bands.len();
            bands.push(Band { name: w.name.clone(), kind: cv_str(&d.kind), top: y, h: head + pad_top + (max_y - min_y) * scale * stretch + pad_bot });
            for (r, ax, ay, color) in anchors {
                let nx = MX + ax * scale;
                let ny = y + head + pad_top + (ay - min_y) * scale * stretch;
                let angles = [-90.0, -45.0, -135.0, -15.0, -165.0, 20.0, 160.0, 55.0, 125.0];
                let sats: Vec<Sat> = r
                    .children
                    .iter()
                    .filter(|c| c.kind == HKind::Place)
                    .enumerate()
                    .map(|(i, p)| {
                        let ring = NODE_R + 10.0 + floor(i as f64 / angles.len() as f64) * 15.0;
                        let ang = (angles[i % angles.len()] * std::f64::consts::PI) / 180.0;
                        let mut sub: JsSet<String> = JsSet::new();
                        for l in ix.sub_locs.get(&p.id).map(|v| v.as_slice()).unwrap_or(&[]) {
                            sub.add(l.clone());
                        }
                        let edges = &world.graph.edges;
                        let entry = edges.iter().find(|e| sub.has(&e.b) && !sub.has(&e.a)).or_else(|| edges.iter().find(|e| sub.has(&e.a) && !sub.has(&e.b))).cloned();
                        let pk = p.meta.place_kind.as_deref().unwrap_or("");
                        Sat { place: p.clone(), x: nx + cos(ang) * ring, y: ny + sin(ang) * ring, glyph: place_glyph(pk).unwrap_or("•"), entry }
                    })
                    .collect();
                let loc = r.locs.first().cloned().or_else(|| focus_loc_of(ix, r)).unwrap_or_default();
                let rr = if r.meta.biome.as_deref() == Some("river") { 7.0 } else { NODE_R };
                nodes.set(r.id.clone(), RNode { region: r.clone(), loc, x: nx, y: ny, r: rr, color, sats, band });
            }
            y += bands[band].h + 10.0;
        }
        let region_edges = world
            .graph
            .edges
            .iter()
            .filter(|e| {
                let (Some(na), Some(nb)) = (ix.loc_node.get(&e.a), ix.loc_node.get(&e.b)) else { return false };
                na.id != nb.id && na.kind == HKind::Region && nb.kind == HKind::Region && nodes.has(&na.id) && nodes.has(&nb.id)
            })
            .cloned()
            .collect();
        Layout { bands, nodes, height: jsnum::math::max(40.0, y - 10.0), region_edges }
    }

    fn arrow(&self, st: Status) -> String {
        format!("url(#{}-arr-{})", self.id, if st == Status::Locked { "off" } else { "on" })
    }
}

impl TabView for GraphTab {
    fn el(&self) -> HtmlElement {
        self.el.clone()
    }
    fn render(&self, ctx: &TabCtx) {
        let (world, state, ix) = (&ctx.world, &ctx.state, &ctx.ix);
        if let Ok(Some(cs)) = crate::dom::win().get_computed_style(&self.el) {
            let f = cs.get_property_value("font-family").unwrap_or_default();
            if !f.is_empty() {
                *self.family.borrow_mut() = f;
            }
        }
        let same = self.layout_for.borrow().upgrade().is_some_and(|w| Rc::ptr_eq(&w, world));
        if !same {
            let l = self.compute_layout(ctx);
            *self.layout.borrow_mut() = Some(l);
            *self.layout_for.borrow_mut() = Rc::downgrade(world);
        }
        let lb = self.layout.borrow();
        let ll = lb.as_ref().expect("layout");
        replace_children(&self.el, vec![]);
        let svg = s("svg").a("class", "pa-g").a("viewBox", format!("0 0 {} {}", to_js_string(W), to_js_string(ll.height))).a("role", "group").a("aria-label", "Region logic graph").el();
        let defs = s("defs").el();
        for v in ["on", "off"] {
            append(
                &defs,
                s("marker")
                    .a("id", format!("{}-arr-{v}", self.id))
                    .a("viewBox", "0 0 10 10")
                    .a("refX", "9")
                    .a("refY", "5")
                    .a("markerWidth", "6")
                    .a("markerHeight", "6")
                    .a("orient", "auto-start-reverse")
                    .k(s("path").a("d", "M0,1 L10,5 L0,9 z").a("class", format!("pa-g-arrow is-{v}"))),
            );
        }
        append(&svg, defs);

        let mut obstacles: Vec<Rect> = Vec::new();
        let reachable = |r: &RNode| state.reachable.has(&r.loc);
                let n = to_js_string;

        // bands
        for b in &ll.bands {
            let up = b.name.to_uppercase();
            append(&svg, s("rect").a("class", format!("pa-g-band is-{}", b.kind)).a("x", "2").a("y", n(b.top)).a("width", n(W - 4.0)).a("height", n(b.h)).a("rx", "8"));
            append(&svg, s("text").a("class", "pa-g-bandt").a("x", "12").a("y", n(b.top + 13.0)).k(up.clone()));
            obstacles.push(Rect { x: 8.0, y: b.top + 2.0, w: self.text_w(&up, 9.0, 600.0) * 1.15 + 8.0, h: 14.0 });
        }
        for nd in ll.nodes.values() {
            obstacles.push(Rect { x: nd.x - nd.r - 2.0, y: nd.y - nd.r - 2.0, w: 2.0 * nd.r + 4.0, h: 2.0 * nd.r + 4.0 });
            for st in &nd.sats {
                obstacles.push(Rect { x: st.x - SAT_R - 1.0, y: st.y - SAT_R - 1.0, w: 2.0 * SAT_R + 2.0, h: 2.0 * SAT_R + 2.0 });
            }
        }

        // edges: group parallels so they can bow apart
        let edge_layer = s("g").a("class", "pa-g-edges").el();
        let label_layer = s("g").a("class", "pa-g-elabels").el();
        let node_id = |l: &String| ix.loc_node.get(l).expect("region edge").id.clone();
        let mut groups: JsMap<String, Vec<&Edge>> = JsMap::new();
        for e in &ll.region_edges {
            let (a, b) = (node_id(&e.a), node_id(&e.b));
            let k = if cmp_utf16(&a, &b) == Ordering::Less { format!("{a}|{b}") } else { format!("{b}|{a}") };
            groups.get_or_insert_with(k, Vec::new).push(e);
        }
        let mut pending: Vec<Pending> = Vec::new();
        let mut recs: Vec<EdgeRec> = Vec::new();

        for group in groups.values() {
            for (gi, e) in group.iter().enumerate() {
                let a_n = ll.nodes.get(&node_id(&e.a)).expect("node");
                let b_n = ll.nodes.get(&node_id(&e.b)).expect("node");
                let cross = a_n.band != b_n.band;
                let reach = reachable(a_n) || reachable(b_n);
                let st = if reach { req_status(world, state, &e.req) } else { Status::Locked };
                let (dx, dy) = (b_n.x - a_n.x, b_n.y - a_n.y);
                let len = hypot2(dx, dy);
                let len = if len == 0.0 || len.is_nan() { 1.0 } else { len };
                let (ux, uy) = (dx / len, dy / len);
                // perpendicular, oriented consistently for the pair so parallels separate
                let flip = if cmp_utf16(&a_n.region.id, &b_n.region.id) == Ordering::Less { 1.0 } else { -1.0 };
                let (nx, ny) = (-uy * flip, ux * flip);
                let one_way = e.one_way == Some(true);
                let bow = (gi as f64 - (group.len() as f64 - 1.0) / 2.0) * 22.0 + if cross { 18.0 } else { 0.0 };
                let (sa, sb) = (a_n.r + 1.0, b_n.r + if one_way { 3.0 } else { 1.0 });
                let (x1, y1) = (a_n.x + ux * sa, a_n.y + uy * sa);
                let (x2, y2) = (b_n.x - ux * sb, b_n.y - uy * sb);
                let (cx, cy) = ((x1 + x2) / 2.0 + nx * bow, (y1 + y2) / 2.0 + ny * bow);
                let portal = e.gate == GateKind::Portal || cross;
                let d = format!("M{},{} Q{},{} {},{}", to_fixed(x1, 1), to_fixed(y1, 1), to_fixed(cx, 1), to_fixed(cy, 1), to_fixed(x2, 1), to_fixed(y2, 1));
                let path = s("path")
                    .a("d", &d)
                    .a("class", format!("pa-g-edge {}{}", status_class(st), if portal { " is-portal" } else { "" }))
                    .ao("marker-end", one_way.then(|| self.arrow(st)))
                    .el();
                let label = if e.req == Req::None {
                    if e.gate == GateKind::Ledge {
                        "ledge".to_string()
                    } else {
                        String::new()
                    }
                } else {
                    fmt_req(&e.req, &world.items)
                };
                let nm = |l: &String| ix.loc.get(l).map_or("undefined".to_string(), |l| l.name.clone());
                let title = format!(
                    "{} {} {}: {}{}{}",
                    nm(&e.a),
                    if one_way { "→" } else { "↔" },
                    nm(&e.b),
                    cv_str(&e.gate),
                    if e.req != Req::None { format!(", needs {}", fmt_req(&e.req, &world.items)) } else { String::new() },
                    if one_way { " (one-way)" } else { "" }
                );
                let hit = s("path").a("d", &d).a("class", "pa-g-hit");
                append(&edge_layer, s("g").a("class", "pa-g-e").a("data-edge", &e.id).k(s("title").k(title)).k(hit).k(path.clone()));
                let mut ph: JsSet<Phase> = JsSet::new();
                req_phases(&e.req, &mut ph);
                let phases: Vec<Phase> = ph.iter().copied().collect();
                recs.push(EdgeRec { e: (*e).clone(), path, reach, label: None, timed: !phases.is_empty() });
                if !label.is_empty() {
                    let mut items = JsSet::new();
                    req_items(&e.req, &mut items);
                    let first = items.iter().find(|x| !(!phases.is_empty() && x.as_str() == TIME_ITEM)).cloned();
                    let def = first.and_then(|f| world.items.get(&f));
                    let phase: String = phases.iter().map(|p| phase_glyph(*p)).collect();
                    pending.push(Pending {
                        e: (*e).clone(),
                        rec: recs.len() - 1,
                        p: [x1, y1, cx, cy, x2, y2],
                        nx,
                        ny,
                        st,
                        text: label,
                        glyph: def.map(|d| (d.icon.clone(), d.color.clone())),
                        phase: (!phase.is_empty()).then_some(phase),
                    });
                }
            }
        }
        append(&svg, edge_layer);
        let node_layer = s("g").a("class", "pa-g-nodes").el();
        let sat_lines = s("g").a("class", "pa-g-satlines").el();
        let lbl_layer = s("g").a("class", "pa-g-rlabels").el();
        let region_labels = self.nodes(ctx, ll, &node_layer, &sat_lines);
        self.labels(ctx, &region_labels, &pending, &mut recs, &mut obstacles, &lbl_layer, &label_layer);
        *self.edge_recs.borrow_mut() = recs;
        for l in [sat_lines, label_layer, node_layer, lbl_layer] {
            append(&svg, l);
        }
        
        let mut used: JsSet<String> = JsSet::new();
        for nd in ll.nodes.values() {
            for st in &nd.sats {
                used.add(st.place.meta.place_kind.clone().unwrap_or_default());
            }
        }
        let lg = |i: El, t: &str| h("span").a("class", "pa-lg").k(i).k(t);
        let legend = h("div")
            .a("class", "pa-legend")
            .a("aria-label", "Legend")
            .k(lg(h("i").a("class", "pa-lg-line is-on"), "open now"))
            .k(lg(h("i").a("class", "pa-lg-line is-wait"), "waiting for ☀ day / ☾ night"))
            .k(lg(h("i").a("class", "pa-lg-line is-off"), "locked"))
            .k(lg(h("i").a("class", "pa-lg-line is-portal"), "stairs / beanstalk"))
            .k(lg(h("i").a("class", "pa-lg-ring"), "new this sphere"))
            .k(lg(h("i").a("class", "pa-lg-dot is-dim"), "not reachable yet"))
            .ko((!ix.enemies.is_empty()).then(|| lg(h("i").a("class", "pa-lg-threat"), "enemies")))
            .ks(PLACES.iter().filter(|p| used.has(p.0)).map(|p| lg(h("b").a("class", "pa-lg-sat").k(p.1), p.2)));

        let counts = h("p")
            .a("class", "pa-note")
            .k(format!("{} regions, {} region links. ", n(ll.nodes.len() as f64), n(ll.region_edges.len() as f64)))
            .k("Satellites are the places inside a region. Click anything to find it on the map.");
        replace_children(&self.el, vec![h("div").a("class", "pa-g-wrap").k(svg).into(), legend.into(), counts.into()]);
    }

    fn match_sel(&self, sel: &Sel, ctx: &TabCtx) -> Vec<Element> {
        let lb = self.layout.borrow();
        let Some(layout) = lb.as_ref() else { return vec![] };
        let ix = &ctx.ix;
        let mut out = Vec::new();
        let q = |a: &str, v: &str| query_all(&self.el, &format!("[{a}=\"{}\"]", css_escape(v)));
        if let Some(eid) = sel.edge() {
            if let Some(e) = ix.edge.get(eid) {
                if layout.region_edges.iter().any(|x| x.id == e.id) {
                    out.extend(q("data-edge", &e.id));
                    out.extend(q("data-edge-label", &e.id));
                }
            }
        }
        if let Some(loc) = sel_loc(ix, Some(&ctx.state), Some(sel)) {
            // innermost place under a region, else the region itself
            let mut nd = ix.loc_node.get(&loc).cloned();
            let mut place: Option<Rc<HNode>> = None;
            while let Some(x) = nd.clone().filter(|x| x.kind != HKind::Region) {
                if x.kind == HKind::Place {
                    place = Some(x.clone());
                }
                nd = ix.parent.get(&x.id).cloned();
            }
            if let Some(p) = place {
                out.extend(q("data-place", &p.id));
            }
            if let Some(nd) = nd {
                out.extend(q("data-region", &nd.id));
            }
        }
        out
    }

    /// time of day changed: restyle time-gated edges only, no rebuild
    fn on_time(&self, ctx: &TabCtx) {
        for r in self.edge_recs.borrow().iter() {
            if !r.timed {
                continue;
            }
            let st = if r.reach { req_status(&ctx.world, &ctx.state, &r.e.req) } else { Status::Locked };
            let cls = status_class(st);
            for c in ["is-on", "is-wait", "is-off"] {
                toggle_class(&r.path, c, c == cls);
                if let Some(l) = &r.label {
                    toggle_class(l, c, c == cls);
                }
            }
            if r.e.one_way == Some(true) {
                r.path.set_attribute("marker-end", &self.arrow(st)).unwrap();
            }
        }
    }
}
