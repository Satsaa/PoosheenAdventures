//! The 2D overlay of `demo/src/render/mapView.ts`'s frame: labels, pins, hover ring, tooltip, NPC
//! bubbles and the message shown without WebGL.

use crate::map_frame::Vis;
use crate::map_state::{Hit, St, SPRITE_MIN};
use crate::map_view::Inner;
use crate::pins::draw_pin;
use pcore::env::random;
use pcore::types::{Dimension, GateKind, MapObject, ObjKind};
use render::objects::{kind_str, pin_color, pin_rank};
use render::particles::{PKind, POpts};
use render::util::{clamp, shade, smoothstep, FONT};
use render::water::is_waterfall;
use std::collections::HashSet;
use std::f64::consts::{PI, TAU};
use wasm_bindgen::JsCast;

fn gate_str(g: Option<GateKind>) -> String {
    g.map_or_else(|| "undefined".to_string(), |g| canon::to_string(&g).trim_matches('"').to_string())
}

fn pin_priority(o: &MapObject) -> f64 {
    match o.kind {
        ObjKind::Start => 5.0,
        ObjKind::Boss => 4.0,
        ObjKind::Entrance | ObjKind::Stairs => {
            let s = o.style.as_deref().filter(|s| !s.is_empty()).unwrap_or("stairs");
            if ["dungeon", "sanctum", "shrine", "beanstalk", "stairs"].iter().any(|k| s.contains(k)) {
                4.0
            } else {
                3.0
            }
        }
        ObjKind::Npc => 2.0,
        ObjKind::Gate => {
            if o.gate == Some(GateKind::Ledge) || o.gate == Some(GateKind::Open) {
                0.0
            } else {
                2.0
            }
        }
        ObjKind::Chest | ObjKind::Enemy => 1.0,
        _ => 0.0,
    }
}

impl Inner {
    fn draw_bubble(&self, icon: &str, x: f64, y: f64, s: f64) {
        let ctx = &self.ctx;
        let r = clamp(s * 0.2, 7.0, 12.0);
        ctx.set_fill_style_str("rgba(255,250,235,0.95)");
        ctx.begin_path();
        let _ = ctx.arc(x, y, r, 0.0, PI * 2.0);
        ctx.move_to(x - r * 0.35, y + r * 0.8);
        ctx.line_to(x, y + r * 1.45);
        ctx.line_to(x + r * 0.35, y + r * 0.8);
        ctx.fill();
        ctx.set_fill_style_str("#1c1626");
        ctx.set_font(&format!("700 {}px {}", (r * 1.2 + 0.5).floor(), FONT));
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let _ = ctx.fill_text(icon, x, y + 0.5);
    }

    fn draw_tooltip(&self, st: &St, o: &MapObject, x: f64, y: f64) {
        let ctx = &self.ctx;
        let label = if o.label.is_empty() { kind_str(o.kind) } else { &o.label };
        let done = st.state.done.contains(&o.id);
        let sub = match o.kind {
            ObjKind::Gate => format!("{}{}", gate_str(o.gate), if done { " · cleared" } else { "" }),
            ObjKind::Entrance if o.style.as_deref() == Some("room-door") => "Door".into(),
            ObjKind::Entrance if o.style.as_deref() == Some("stairs-up") => "Upstairs".into(),
            ObjKind::Entrance if o.style.as_deref() == Some("stairs-down") => "Downstairs".into(),
            ObjKind::Entrance if o.style.as_deref() == Some("grotto") => "A hole down into the ground".into(),
            ObjKind::Entrance if o.style.as_deref() == Some("pedestal") => "Rises back to the hole".into(),
            ObjKind::Entrance => o.style.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "entrance".into()),
            ObjKind::Chest if done => "opened".into(),
            k => kind_str(k).into(),
        };
        let mw = |t: &str| ctx.measure_text(t).map(|m| m.width()).unwrap_or(0.0);
        ctx.set_font(&format!("600 12px {FONT}"));
        let w1 = mw(label);
        ctx.set_font(&format!("500 10px {FONT}"));
        let (w, h) = (w1.max(mw(&sub)) + 18.0, 34.0);
        let bx = clamp(x - w / 2.0, 6.0, st.w - w - 6.0);
        let mut by = y - h;
        if by < 6.0 {
            by = y + 40.0;
        }
        ctx.set_fill_style_str("rgba(14,12,24,0.9)");
        ctx.begin_path();
        round_rect(ctx, bx, by, w, h, 7.0);
        ctx.fill();
        ctx.set_stroke_style_str(pin_color(o));
        ctx.set_line_width(1.0);
        ctx.stroke();
        ctx.set_text_align("left");
        ctx.set_text_baseline("alphabetic");
        ctx.set_fill_style_str("#fff");
        ctx.set_font(&format!("600 12px {FONT}"));
        let _ = ctx.fill_text(label, bx + 9.0, by + 15.0);
        ctx.set_fill_style_str("rgba(220,210,255,0.7)");
        ctx.set_font(&format!("500 10px {FONT}"));
        let _ = ctx.fill_text(&sub, bx + 9.0, by + 28.0);
    }

    pub(crate) fn draw_labels(&self, st: &St) {
        let Some(d) = st.dim() else { return };
        if !st.g.labels {
            return;
        }
        let ctx = &self.ctx;
        let a = 1.0 - smoothstep(16.0, 30.0, st.cam.s);
        if a <= 0.01 {
            return;
        }
        ctx.save();
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let fs = (clamp(st.cam.s * 0.95, 11.0, 15.0) * st.g.label_size + 0.5).floor();
        ctx.set_line_join("round");
        // biggest regions first; small regions fade out first; no overlapping labels
        let mut order: Vec<(usize, f64)> = (0..d.regions.len()).map(|i| (i, st.region_size.as_ref().and_then(|r| r.get(i)).map_or(0.0, |&v| f64::from(v)))).collect();
        order.sort_by(|p, q| (q.1 - p.1).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut placed: Vec<[f64; 4]> = Vec::new();
        for (ri, size) in order {
            let r = &d.regions[ri];
            // (an ordinary room of an interior has no name of its own)
            if r.name.is_empty() {
                continue;
            }
            let (x, y) = (st.sx(r.x + 0.5), st.sy(r.y + 0.5 - st.tile_elev_y(r.x, r.y)));
            if x < -200.0 || x > st.w + 200.0 || y < -50.0 || y > st.hh + 50.0 {
                continue;
            }
            let sa = if size != 0.0 { smoothstep(2500.0, 6500.0, size * st.cam.s * st.cam.s) } else { 1.0 };
            if sa <= 0.02 {
                continue;
            }
            let river = matches!(r.biome.as_str(), "river" | "ocean" | "range" | "thicket" | "wastes");
            ctx.set_font(&if river { format!("italic 600 {}px {}", (fs - 2.0).max(10.0), FONT) } else { format!("700 {}px {}", fs, FONT) });
            let _ = js_sys::Reflect::set(ctx, &"letterSpacing".into(), &(if river { "0.5px" } else { "1.5px" }).into());
            let txt = if river { r.name.clone() } else { r.name.to_uppercase() };
            let tw = ctx.measure_text(&txt).map(|m| m.width()).unwrap_or(0.0);
            let rc = [x - tw / 2.0 - 4.0, y - fs, x + tw / 2.0 + 4.0, y + fs];
            if placed.iter().any(|p| p[0] < rc[2] && rc[0] < p[2] && p[1] < rc[3] && rc[1] < p[3]) {
                continue;
            }
            placed.push(rc);
            ctx.set_global_alpha(a * sa);
            ctx.set_stroke_style_str("rgba(8,6,18,0.75)");
            ctx.set_line_width(4.0);
            let _ = ctx.stroke_text(&txt, x, y);
            let col = if r.color.is_empty() { "#ffffff" } else { &r.color };
            ctx.set_fill_style_str(&shade(col, 0.65, 1.0));
            let _ = ctx.fill_text(&txt, x, y);
            ctx.set_fill_style_str(&shade(col, 0.2, 0.9));
            if !river {
                ctx.fill_rect(x - tw * 0.25, y + fs * 0.75, tw * 0.5, 1.5);
            }
        }
        ctx.restore();
    }

    pub(crate) fn draw_message(&self, st: &St, msg: &str) {
        let ctx = &self.ctx;
        let _ = ctx.set_transform(st.dpr, 0.0, 0.0, st.dpr, 0.0, 0.0);
        ctx.set_fill_style_str("#0b0c12");
        ctx.fill_rect(0.0, 0.0, st.w, st.hh);
        ctx.set_fill_style_str("#c9c6d6");
        ctx.set_font(&format!("500 14px {FONT}"));
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let _ = ctx.fill_text_with_max_width(msg, st.w / 2.0, st.hh / 2.0, st.w - 32.0);
    }

    // ------------------------------------------------------------ frame
    pub(crate) fn draw_overlay_objects(&self, st: &mut St, d: &Dimension, vis: &[Vis], dt: f64) {
        let ctx = &self.ctx;
        let s = st.cam.s;
        let sprites = s >= SPRITE_MIN;
        st.hits.clear();
        // object particles (sparkles, motes, mist)
        if !st.reduced {
            for v in vis {
                if v.fog {
                    continue;
                }
                let o = &d.objects[v.o];
                let done = v.done;
                let wx = v.act.map_or(o.x, |a| a.0) + 0.5;
                let wy = v.act.map_or(o.y, |a| a.1) + 0.5 - st.tile_elev_y(o.x, o.y);
                let p = &mut st.particles;
                if o.kind == ObjKind::Chest && !done && random() < dt * 2.2 {
                    let x = wx + (random() - 0.5) * 0.7;
                    let y = wy - 0.2 - random() * 0.4;
                    p.add(PKind::Sparkle, x, y, POpts { max: Some(0.8), size: Some(5.0), col: Some("rgb(255,220,120)"), ..Default::default() });
                } else if o.kind == ObjKind::Gate && (o.gate == Some(GateKind::Seal) || o.gate == Some(GateKind::Portal)) && !done && random() < dt * 5.0 {
                    let a = random() * TAU;
                    let col = if o.gate == Some(GateKind::Seal) { "rgb(255,110,240)" } else { "rgb(190,120,255)" };
                    p.add(PKind::Mote, wx + libm::cos(a) * 0.45, wy + libm::sin(a) * 0.45, POpts { vx: Some(-libm::cos(a) * 0.3), vy: Some(-libm::sin(a) * 0.3 - 0.2), max: Some(1.2), size: Some(4.0), col: Some(col) });
                } else if is_waterfall(o) && !render::water::fall_in_art(d, o) && random() < dt * 7.0 {
                    let x = wx + (random() - 0.5) * 0.9;
                    let y = wy - 0.1 - random() * 0.3;
                    let vx = (random() - 0.5) * 0.3;
                    let vy = -0.3 - random() * 0.3;
                    p.add(PKind::Mote, x, y, POpts { vx: Some(vx), vy: Some(vy), max: Some(1.4), size: Some(7.0), col: Some("rgb(190,225,250)") });
                } else if o.kind == ObjKind::Start && random() < dt * 2.0 {
                    let x = wx + (random() - 0.5) * 0.8;
                    p.add(PKind::Mote, x, wy, POpts { vy: Some(-0.5), max: Some(1.6), size: Some(4.0), col: Some("rgb(160,255,200)"), ..Default::default() });
                }
            }
        }
        // zoomed out: thin pins by importance and declutter in screen space
        let g = &st.g;
        let show_pins = !sprites && g.pins && g.pin_density > 0.0;
        let mut pin_sel: HashSet<usize> = HashSet::new();
        if show_pins {
            let base: f64 = if s < 3.0 {
                4.0
            } else if s < 6.0 {
                3.0
            } else if s < 10.0 {
                2.0
            } else if s < 16.0 {
                1.0
            } else {
                0.0
            };
            let adj = if g.pin_density < 0.5 {
                1.0
            } else if g.pin_density > 1.5 {
                -1.0
            } else {
                0.0
            };
            let min_pri = (base + adj).max(0.0);
            let cell = (15.0 * g.pin_size) / g.pin_density.max(0.25);
            let mut occ: HashSet<u64> = HashSet::new();
            let mut cands: Vec<&Vis> = vis.iter().filter(|v| v.a > 0.5 && d.objects[v.o].gate != Some(GateKind::Open) && pin_priority(&d.objects[v.o]) >= min_pri).collect();
            cands.sort_by(|p, q| (pin_priority(&d.objects[q.o]) - pin_priority(&d.objects[p.o])).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
            for q in cands {
                // (+ 0.0: a Set holds -0 and 0 as one key)
                let key = (q.x / cell).floor() * 100003.0 + (q.y / cell).floor() + 0.0;
                if !occ.insert(key.to_bits()) {
                    continue;
                }
                pin_sel.insert(q.o);
            }
        }
        let mut hits: Vec<Hit> = Vec::new();
        for v in vis {
            let o = &d.objects[v.o];
            let (x, y) = (v.x, v.y);
            ctx.set_global_alpha((if v.fog { 0.55 } else { 1.0 }) * v.a);
            if sprites {
                if let (ObjKind::Npc, Some(icon), true) = (o.kind, o.icon.as_deref().filter(|i| !i.is_empty()), s >= 22.0) {
                    self.draw_bubble(icon, x, y - s * 1.15, s);
                }
                hits.push(Hit { o: v.o, x, y: y - s * 0.1, r: s * 0.55 });
            } else if pin_sel.contains(&v.o) {
                let rank = pin_rank(o);
                let r = (if rank == 2.0 {
                    8.0
                } else if rank == 1.0 {
                    6.5
                } else {
                    3.5
                }) * st.g.pin_size;
                draw_pin(ctx, o, x, y, r, v.done);
                hits.push(Hit { o: v.o, x, y: if rank == 0.0 { y } else { y - r * 1.55 }, r: (r + 3.0).max(8.0) });
            } else if !sprites {
                hits.push(Hit { o: v.o, x, y, r: 6.0 });
            }
        }
        st.hits = hits;
        ctx.set_global_alpha(1.0);
        if let Some(hv) = st.hover {
            let ho = &d.objects[hv];
            if !st.state.hidden.contains(&ho.id) {
                let h = st.hits.iter().find(|q| q.o == hv);
                if let Some(h) = h {
                    if sprites || pin_sel.contains(&hv) {
                        let pulse = if st.reduced { 0.0 } else { libm::sin(st.t * 5.0) * 1.5 };
                        ctx.set_stroke_style_str("rgba(10,8,20,0.7)");
                        ctx.set_line_width(4.0);
                        ctx.begin_path();
                        let _ = ctx.arc(h.x, h.y, h.r + 2.0 + pulse, 0.0, PI * 2.0);
                        ctx.stroke();
                        ctx.set_stroke_style_str("#fff6d8");
                        ctx.set_line_width(2.0);
                        ctx.stroke();
                    }
                    self.draw_tooltip(st, ho, h.x, h.y - h.r - 8.0);
                }
            }
        }
    }
}

/// `ctx.roundRect(...)` where the context has it, else `ctx.rect(...)`
fn round_rect(ctx: &web_sys::CanvasRenderingContext2d, x: f64, y: f64, w: f64, h: f64, r: f64) {
    let f = js_sys::Reflect::get(ctx, &"roundRect".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok());
    match f {
        Some(f) => {
            let args = js_sys::Array::of5(&x.into(), &y.into(), &w.into(), &h.into(), &r.into());
            let _ = f.apply(ctx, &args);
        }
        None => ctx.rect(x, y, w, h),
    }
}
