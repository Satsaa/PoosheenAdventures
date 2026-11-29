//! Port of `demo/src/ui/graph.ts`, second half of `render`: region nodes, satellites and label placement.

use super::graph::{status_class, GraphTab, Pending, EdgeRec, EFS, FS, SAT_R, W};
use super::graph_layout::{overlap, pick, Layout, RNode, Rect};
use super::shared::{enemy_summary, focus_loc_of, req_ok};
use super::tab::TabCtx;
use crate::dom::{append, s, El};
use pcore::types::Req;
use std::rc::Rc;
use wasm_bindgen::JsCast;
use web_sys::{Element, KeyboardEvent};

fn place_name(k: &str) -> Option<&'static str> {
    super::graph_layout::PLACES.iter().find(|p| p.0 == k).map(|p| p.2)
}

/// click and Enter / Space both `go()`; satellites also stop the event reaching the region under them
fn keyed(g: El, go: Rc<dyn Fn()>, stop: bool) -> El {
    let go2 = go.clone();
    g.on("click", move |ev| {
        if stop {
            ev.stop_propagation();
        }
        go2();
    })
    .on("keydown", move |ev| {
        let k = ev.dyn_ref::<KeyboardEvent>().map(|k| k.key()).unwrap_or_default();
        if k == "Enter" || k == " " {
            ev.prevent_default();
            if stop {
                ev.stop_propagation();
            }
            go();
        }
    })
}

fn pend_label(st: super::shared::Status, compact: bool) -> String {
    format!("pa-g-elabel {}{}", status_class(st), if compact { " is-compact" } else { "" })
}

impl GraphTab {
    /// region nodes + satellites; returns the region labels still to place
    pub(super) fn nodes<'l>(&self, ctx: &TabCtx, ll: &'l Layout, node_layer: &Element, sat_lines: &Element) -> Vec<(&'l RNode, String)> {
        let (world, state, ix, cb) = (&ctx.world, &ctx.state, &ctx.ix, &ctx.cb);
        let reachable = |r: &RNode| state.reachable.contains(&r.loc);
        for nd in ll.nodes.values() {
            for st in &nd.sats {
                append(sat_lines, s("line").a("class", "pa-g-satline").a("x1", nd.x.to_string()).a("y1", nd.y.to_string()).a("x2", st.x.to_string()).a("y2", st.y.to_string()));
            }
        }
        let mut region_labels: Vec<(&RNode, String)> = Vec::new();
        for nd in ll.nodes.values() {
            let on = reachable(nd);
            let is_start = nd.loc == world.graph.start;
            let foes = ix.node_enemies.get(&nd.region.id).cloned().unwrap_or_default();
            let title = format!(
                "{}{}{}\n{}",
                nd.region.name,
                if !foes.is_empty() { format!("\nenemies: {}", enemy_summary(&foes).text) } else { String::new() },
                if nd.region.needs != Req::None { format!("\nentry: {}", pcore::req::fmt_req(&nd.region.needs, &world.items)) } else { String::new() },
                if on { "reachable" } else { "not reachable yet" }
            );
            let river = nd.region.meta.biome == Some(pcore::types::BiomeId::River);
            let fresh = state.fresh.contains(&nd.loc);
            let mut g = s("g")
                .a("class", format!("pa-g-node{}{}", if on { "" } else { " is-dim" }, if fresh { " is-fresh" } else { "" }))
                .a("data-region", &nd.region.id)
                .a("tabindex", "0")
                .a("role", "button")
                .a("aria-label", format!("{}{}: show on map", nd.region.name, if on { "" } else { " (not reachable yet)" }))
                .k(s("title").k(title))
                .k(s("circle").a("class", "pa-g-selring").a("cx", nd.x.to_string()).a("cy", nd.y.to_string()).a("r", (nd.r + 7.0).to_string()))
                .k(s("circle").a("class", "pa-g-fresh").a("cx", nd.x.to_string()).a("cy", nd.y.to_string()).a("r", (nd.r + 4.0).to_string()))
                .k(s("circle").a("class", format!("pa-g-dot{}", if river { " is-river" } else { "" })).a("cx", nd.x.to_string()).a("cy", nd.y.to_string()).a("r", nd.r.to_string()).st("fill", &nd.color))
                .ko(is_start.then(|| s("circle").a("class", "pa-g-start").a("cx", nd.x.to_string()).a("cy", nd.y.to_string()).a("r", "3")));
            if !foes.is_empty() {
                let nf = foes.len() as f64;
                let pr = (1.6 + nf.sqrt() * 0.7).min(4.5);
                let tip = format!("{} enem{}: {}", nf, if nf == 1.0 { "y" } else { "ies" }, enemy_summary(&foes).text);
                g = g.k(s("circle").a("class", "pa-g-threat").a("cx", (nd.x + nd.r * 0.75).to_string()).a("cy", (nd.y + nd.r * 0.75).to_string()).a("r", pr.to_string()).k(s("title").k(tip)));
            }
            let (cb1, loc) = (cb.clone(), nd.loc.clone());
            append(node_layer, keyed(g, Rc::new(move || cb1.focus_loc(&loc)), false));
            region_labels.push((nd, format!("{}{}", if is_start { "⌂ " } else { "" }, nd.region.name)));

            for st in &nd.sats {
                let empty = Vec::new();
                let sub = ix.sub_locs.get(&st.place.id).unwrap_or(&empty);
                let s_on = if !sub.is_empty() { sub.iter().any(|l| state.reachable.contains(l)) } else { on && req_ok(world, state, &st.place.needs) };
                let s_fresh = sub.iter().any(|l| state.fresh.contains(l));
                let need = match &st.entry {
                    Some(en) if en.req != Req::None => &en.req,
                    _ => &st.place.needs,
                };
                let kind_name = match st.place.meta.place_kind.as_deref() {
                    Some(k) => place_name(k).unwrap_or(k).to_string(),
                    None => "place".to_string(),
                };
                let tip = format!(
                    "{} ({kind_name}){}\n{}",
                    st.place.name,
                    if *need != Req::None { format!("\nneeds {}", pcore::req::fmt_req(need, &world.items)) } else { String::new() },
                    if s_on { "reachable" } else { "not reachable yet" }
                );
                let sg = s("g")
                    .a("class", format!("pa-g-sat{}{}", if s_on { "" } else { " is-dim" }, if s_fresh { " is-fresh" } else { "" }))
                    .a("data-place", &st.place.id)
                    .a("tabindex", "0")
                    .a("role", "button")
                    .a("aria-label", format!("{} ({kind_name}){}: show on map", st.place.name, if s_on { "" } else { ", not reachable yet" }))
                    .k(s("title").k(tip))
                    .k(s("circle").a("class", "pa-g-selring").a("cx", st.x.to_string()).a("cy", st.y.to_string()).a("r", (SAT_R + 4.0).to_string()))
                    .k(s("circle").a("class", "pa-g-satdot").a("cx", st.x.to_string()).a("cy", st.y.to_string()).a("r", SAT_R.to_string()))
                    .k(s("text").a("class", "pa-g-satg").a("x", st.x.to_string()).a("y", (st.y + 0.5).to_string()).a("text-anchor", "middle").a("dominant-baseline", "central").k(st.glyph));
                let (cb2, ix2, place) = (cb.clone(), ix.clone(), st.place.clone());
                let go_s = Rc::new(move || {
                    if let Some(l) = focus_loc_of(&ix2, &place) {
                        cb2.focus_loc(&l);
                    }
                });
                append(node_layer, keyed(sg, go_s, true));
            }
        }
        region_labels
    }

    /// labels: regions first (fixed priority), then gates, each nudged off what is already placed
    #[allow(clippy::too_many_arguments)]
    pub(super) fn labels(&self, ctx: &TabCtx, region_labels: &[(&RNode, String)], pending: &[Pending], recs: &mut [EdgeRec], obstacles: &mut Vec<Rect>, lbl_layer: &Element, label_layer: &Element) {
        let state = &ctx.state;
        for (nd, text) in region_labels {
            let w = self.text_w(text, FS, 600.0) + 2.0;
            let hgt = FS + 2.0;
            let clamp_x = |x: f64| (W - 4.0 - w).min(x).max(4.0);
            let rc = |x: f64, y: f64| Rect { x: clamp_x(x), y, w, h: hgt };
            let cands = [
                rc(nd.x - w / 2.0, nd.y + nd.r + 3.0),
                rc(nd.x + nd.r + 4.0, nd.y - hgt / 2.0),
                rc(nd.x - nd.r - 4.0 - w, nd.y - hgt / 2.0),
                rc(nd.x - w / 2.0, nd.y + nd.r + 3.0 + hgt),
                rc(nd.x - w / 2.0, nd.y - nd.r - 22.0 - hgt),
                rc(nd.x + nd.r + 4.0, nd.y + 4.0),
                rc(nd.x - nd.r - 4.0 - w, nd.y + 4.0),
            ];
            let r = pick(&cands, obstacles);
            obstacles.push(r);
            append(
                lbl_layer,
                s("text")
                    .a("class", format!("pa-g-rlabel{}", if state.reachable.contains(&nd.loc) { "" } else { " is-dim" }))
                    .a("data-region-label", &nd.region.id)
                    .a("x", (r.x + r.w / 2.0).to_string())
                    .a("y", (r.y + hgt / 2.0 + 0.5).to_string())
                    .a("text-anchor", "middle")
                    .a("dominant-baseline", "central")
                    .k(text),
            );
        }
        let score = |r: &Rect, obs: &[Rect]| obs.iter().fold(0.0, |a, o| a + overlap(r, o));
        for pl in pending {
            let gw = pl.glyph.as_ref().map_or(0.0, |g| self.text_w(&g.0, EFS, 500.0) + 3.0);
            let pw = pl.phase.as_ref().map_or(0.0, |p| self.text_w(p, EFS, 500.0) + 4.0);
            let hgt = EFS + 5.0;
            let cands_for = |w: f64| -> Vec<Rect> {
                let mut cands = Vec::new();
                for t in [0.5, 0.4, 0.6, 0.32, 0.68, 0.25, 0.75] {
                    let (x, y) = pl.pt(t);
                    cands.push(Rect { x: x - w / 2.0, y: y - hgt / 2.0, w, h: hgt });
                }
                for off in [9.0, -9.0, 16.0, -16.0] {
                    let (x, y) = pl.pt(0.5);
                    cands.push(Rect { x: x - w / 2.0 + pl.nx * off, y: y - hgt / 2.0 + pl.ny * off, w, h: hgt });
                }
                for c in cands.iter_mut() {
                    c.x = (W - 3.0 - w).min(c.x).max(3.0);
                }
                cands
            };
            let w_full = gw + self.text_w(&pl.text, EFS, 500.0) + pw + 10.0;
            let mut r = pick(&cands_for(w_full), obstacles);
            // crowded: fall back to a glyph-only pill (full text stays in the tooltip)
            let mut compact = false;
            if score(&r, obstacles) > 0.0 && (pl.glyph.is_some() || pl.phase.is_some()) {
                let wc = pl.glyph.as_ref().map_or(0.0, |g| self.text_w(&g.0, EFS, 500.0)) + pl.phase.as_ref().map_or(0.0, |p| self.text_w(p, EFS, 500.0) + if pl.glyph.is_some() { 3.0 } else { 0.0 }) + 10.0;
                let rc = pick(&cands_for(wc), obstacles);
                if score(&rc, obstacles) < score(&r, obstacles) {
                    r = rc;
                    compact = true;
                }
            }
            obstacles.push(r);
            let t = s("text")
                .a("x", (r.x + 5.0).to_string())
                .a("y", (r.y + hgt / 2.0 + 0.5).to_string())
                .a("dominant-baseline", "central")
                .ko(pl.glyph.as_ref().map(|g| s("tspan").a("class", "pa-g-eglyph").st("fill", &g.1).k(format!("{}{}", g.0, if compact { "" } else { " " }))))
                .ko((!compact).then(|| s("tspan").k(&pl.text)))
                .ko(pl.phase.as_ref().map(|p| s("tspan").a("class", "pa-g-ephase").k(format!("{}{p}", if compact && pl.glyph.is_none() { "" } else { " " }))));
            let g = s("g")
                .a("class", pend_label(pl.st, compact))
                .a("data-edge-label", &pl.e.id)
                .k(s("title").k(&pl.text))
                .k(s("rect").a("x", r.x.to_string()).a("y", r.y.to_string()).a("width", r.w.to_string()).a("height", hgt.to_string()).a("rx", (hgt / 2.0).to_string()))
                .k(t)
                .el();
            recs[pl.rec].label = Some(g.clone());
            append(label_layer, g);
        }
    }
}
