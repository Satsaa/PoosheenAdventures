//! Port of `demo/src/ui/graph.ts`: the graph's layout (region nodes over the map anchors, stacked
//! world bands, satellites) and the label placement helpers.

use super::shared::focus_loc_of;
use super::tab::TabCtx;
use canon::{Canon, CV};
use jsnum::math::{cos, sin};
use jsnum::math::floor;
use jsnum::{JsMap, JsSet};
use pcore::types::{Edge, HKind, HNode};
use std::cmp::Ordering;
use super::graph::{GraphTab, W};

const MX: f64 = 24.0;
const NODE_R: f64 = 10.0;
const Y_STRETCH: f64 = 1.6; // panels are tall and narrow: spread the map vertically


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
pub(super) fn cv_str<T: Canon>(v: &T) -> String {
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
    pub(super) name: String,
    pub(super) kind: String,
    pub(super) top: f64,
    pub(super) h: f64,
}
pub(super) struct Layout {
    pub(super) bands: Vec<Band>,
    pub(super) nodes: JsMap<String, RNode>,
    pub(super) height: f64,
    pub(super) region_edges: Vec<Edge>,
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

impl GraphTab {
    pub(super) fn compute_layout(&self, ctx: &TabCtx) -> Layout {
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
            let scale = (W - 2.0 * MX) / d.w as f64;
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
                let rr = if r.meta.biome == Some(pcore::types::BiomeId::River) { 7.0 } else { NODE_R };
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
}
