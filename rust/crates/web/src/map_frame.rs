//! The frame of `demo/src/render/mapView.ts`: objects, actors and fades, the lit renderer's frame, and
//! the 2D overlay (labels, pins, hover ring, tooltip, NPC bubbles, coastline ghost).

use crate::engine::light;
use crate::map_view::{Hit, Inner, St, FADE_SECS, FRESH_SECS, NO_GL_MSG, SPRITE_MIN};
use crate::pins::draw_pin;
use bake::creatures::{creature_for, FLYERS};
use content::{is_building, T};
use gl::frame::{Actor, Cam as GCam, LitFrame, ObjDraw, Particle};
use gl::sources::DimMetaIn;
use crate::dom::bmath;
use jsnum::{math, to_js_string as js};
use pcore::env::random;
use pcore::rng::hash_str;
use pcore::types::{Dimension, GateKind, MapObject, ObjKind};
use render::lights::{object_lights, ObjLightIn};
use render::objects::{kind_str, npc_color, pin_color, pin_rank};
use render::particles::{PKind, POpts};
use render::util::{clamp, hex_rgb, shade, smoothstep, FONT};
use render::water::is_waterfall;
use std::collections::HashSet;
use std::f64::consts::PI;
use wasm_bindgen::JsValue;

/// the TS writes 6.283, not 2π
#[allow(clippy::approx_constant)]
const ROUGH_TAU: f64 = 6.283;

/// `{ o, x, y, fog, done, a, act }` (o: index into the dimension's objects; act: (x, y) of its actor)
struct Vis {
    o: usize,
    x: f64,
    y: f64,
    fog: bool,
    done: bool,
    a: f64,
    act: Option<(f64, f64)>,
}

fn is_actor_obj(o: &MapObject) -> bool {
    matches!(o.kind, ObjKind::Npc | ObjKind::Start | ObjKind::Enemy)
}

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

impl St {
    /// animated character for an NPC / enemy / start object; enemies wander a tile or so (visual only)
    fn actor_for(&self, d: &Dimension, o: &MapObject, alpha: f64) -> Actor {
        let kind = match o.kind {
            ObjKind::Npc => "npc",
            ObjKind::Start => "hero",
            _ => creature_for(o.enemy.as_deref()),
        };
        let ph = (hash_str(&o.id) % 1000.0) / 1000.0 * ROUGH_TAU;
        let moving = !self.reduced && self.g.animation;
        let (mut dx, mut dy, mut dir, mut clip) = (0.0, 0.0, "s", "idle");
        if moving && o.kind == ObjKind::Enemy {
            let fly = FLYERS.contains(&kind);
            let t0 = self.t * (if kind == "wisp" { 0.25 } else { 0.45 }) + ph;
            // stop-and-go path: u advances fast, then slowly (an idle pause)
            let (u, du) = (t0 - 0.85 * bmath::sin(t0), 1.0 - 0.85 * bmath::cos(t0));
            let (ax, ay) = if fly { (1.1, 0.7) } else { (0.7, 0.45) };
            dx = ax * bmath::sin(u);
            dy = ay * bmath::sin(u * 0.7 + 1.0);
            let (vx, vy) = (ax * bmath::cos(u) * du, ay * 0.7 * bmath::cos(u * 0.7 + 1.0) * du);
            if du > 0.35 {
                clip = "walk";
                dir = if math::abs(vx) > math::abs(vy) {
                    if vx > 0.0 {
                        "e"
                    } else {
                        "w"
                    }
                } else if vy > 0.0 {
                    "s"
                } else {
                    "n"
                };
            }
        }
        let (x, y) = (o.x + dx, o.y + dy);
        let (tx, ty) = (clamp(math::round(x), 0.0, d.w - 1.0), clamp(math::round(y), 0.0, d.h - 1.0));
        let tint = if o.kind == ObjKind::Npc { hex_rgb(npc_color(o)).iter().map(|v| v / 255.0).collect() } else { vec![1.0, 1.0, 1.0] };
        Actor {
            kind: kind.to_string(),
            x,
            y,
            tile: ty * d.w + tx,
            dir: dir.to_string(),
            clip: clip.to_string(),
            at: if moving { self.t + ph } else { 0.0 },
            tint,
            e: if kind == "wisp" { 1.0 + self.sun.night } else { 1.0 },
            alpha,
        }
    }

    /// current fade of an object: alpha (0 = gone) and the done look it is fading from
    fn fade_of(&mut self, o: &MapObject, dt: f64) -> (f64, Option<bool>, f64) {
        let Some(f) = self.fades.get_mut(&o.id) else {
            return (if self.state.hidden.has(&o.id) { 0.0 } else { 1.0 }, None, 1.0);
        };
        let step = dt / FADE_SECS;
        f.a = if f.show { math::min(1.0, f.a + step) } else { math::max(0.0, f.a - step) };
        f.mix = math::min(1.0, f.mix + step);
        let r = (f.a, if f.mix < 1.0 { f.prev_done } else { None }, f.mix);
        if (if f.show { f.a >= 1.0 } else { f.a <= 0.0 }) && f.mix >= 1.0 {
            self.fades.remove(&o.id);
        }
        r
    }

    /// door-like objects with a house or a cliff right behind them are drawn into that wall
    fn attach_up(&self, d: &Dimension, o: &MapObject) -> bool {
        if self.lay.is_none() || o.y <= 0.0 {
            return false;
        }
        let i = (o.y * d.w + o.x) as usize;
        let j = i - d.w as usize;
        is_building(d.deco[j]) || (d.ground[j] != T::VOID && self.lift_t(j) > self.lift_t(i) + 0.12)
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
        ctx.set_font(&format!("700 {}px {}", js(math::round(r * 1.2)), FONT));
        ctx.set_text_align("center");
        ctx.set_text_baseline("middle");
        let _ = ctx.fill_text(icon, x, y + 0.5);
    }

    fn draw_tooltip(&self, st: &St, o: &MapObject, x: f64, y: f64) {
        let ctx = &self.ctx;
        let label = if o.label.is_empty() { kind_str(o.kind) } else { &o.label };
        let done = st.state.done.has(&o.id);
        let sub = match o.kind {
            ObjKind::Gate => format!("{}{}", gate_str(o.gate), if done { " · cleared" } else { "" }),
            ObjKind::Entrance => o.style.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "entrance".into()),
            ObjKind::Chest if done => "opened".into(),
            k => kind_str(k).into(),
        };
        let mw = |t: &str| ctx.measure_text(t).map(|m| m.width()).unwrap_or(0.0);
        ctx.set_font(&format!("600 12px {FONT}"));
        let w1 = mw(label);
        ctx.set_font(&format!("500 10px {FONT}"));
        let (w, h) = (math::max(w1, mw(&sub)) + 18.0, 34.0);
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

    fn draw_labels(&self, st: &St) {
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
        let fs = math::round(clamp(st.cam.s * 0.95, 11.0, 15.0) * st.g.label_size);
        ctx.set_line_join("round");
        // biggest regions first; small regions fade out first; no overlapping labels
        let mut order: Vec<(usize, f64)> = (0..d.regions.len()).map(|i| (i, st.region_size.as_ref().and_then(|r| r.get(i)).map_or(0.0, |&v| f64::from(v)))).collect();
        order.sort_by(|p, q| (q.1 - p.1).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut placed: Vec<[f64; 4]> = Vec::new();
        for (ri, size) in order {
            let r = &d.regions[ri];
            let (x, y) = (st.sx(r.x + 0.5), st.sy(r.y + 0.5 - st.tile_elev_y(r.x, r.y)));
            if x < -200.0 || x > st.w + 200.0 || y < -50.0 || y > st.hh + 50.0 {
                continue;
            }
            let sa = if size != 0.0 { smoothstep(2500.0, 6500.0, size * st.cam.s * st.cam.s) } else { 1.0 };
            if sa <= 0.02 {
                continue;
            }
            let river = matches!(r.biome.as_str(), "river" | "ocean" | "range" | "thicket" | "wastes");
            ctx.set_font(&if river { format!("italic 600 {}px {}", js(math::max(10.0, fs - 2.0)), FONT) } else { format!("700 {}px {}", js(fs), FONT) });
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

    fn draw_message(&self, st: &St, msg: &str) {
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
    pub(crate) fn render(&self, dt: f64) {
        if self.lit.borrow().is_none() && !self.st.borrow().gl_failed {
            self.init_gl();
        }
        let ctx = &self.ctx;
        let _ = ctx.set_transform(1.0, 0.0, 0.0, 1.0, 0.0, 0.0);
        ctx.clear_rect(0.0, 0.0, f64::from(self.canvas.width()), f64::from(self.canvas.height()));
        let mut lit_b = self.lit.borrow_mut();
        let mut stb = self.st.borrow_mut();
        let st = &mut *stb;
        let lost = lit_b.as_ref().is_none_or(|l| l.lost());
        if lost {
            if st.gl_failed || lit_b.as_ref().is_some_and(|l| l.lost() && l.restore_failed()) {
                self.draw_message(st, NO_GL_MSG);
            }
            return;
        }
        let lit = lit_b.as_mut().unwrap();
        let (Some(world), Some(di), true) = (st.world.clone(), st.dim, st.lay.is_some()) else { return };
        let _ = ctx.set_transform(st.dpr, 0.0, 0.0, st.dpr, 0.0, 0.0);
        ctx.set_global_alpha(1.0);
        let _ = ctx.set_global_composite_operation("source-over");
        let d = &world.dims[di];
        let (a0, a1) = (st.to_world(0.0, 0.0), st.to_world(st.w, st.hh));
        if !st.reduced {
            let m = st.metas.get_mut(&d.id).unwrap();
            let p = &mut st.particles;
            m.lend(d, |r| p.emit(r, a0.0, a0.1, a1.0, a1.1, dt));
            st.particles.update(dt, st.t);
        }
        if st.mask_dirty {
            st.mask_dirty = false;
            if st.state.reachable.is_some() && st.fog_dirty {
                st.refresh_fog();
            }
            let m = &st.metas[&d.id];
            let (owner, zf, reach) = (&m.owner, st.zone_fog.as_ref(), st.state.reachable.is_some());
            let fresh = &st.state.fresh;
            let fogged = |i: usize| reach && owner[i] >= 0 && zf.is_some_and(|f| f.get(owner[i] as usize) == Some(&1));
            let fr = |i: usize| !fresh.is_empty() && owner[i] >= 0 && fresh.has(&d.zone_loc[owner[i] as usize]);
            lit.set_mask(d, DimMetaIn { ve: &m.ve, void_elev: m.void_elev }, &fogged, &fr);
        }
        // objects near the view, with fades; characters become actors
        let s = st.cam.s;
        let mut objs: Vec<ObjDraw<MapObject>> = Vec::new();
        let mut actors: Vec<Actor> = Vec::new();
        let mut lz: Vec<ObjLightIn> = Vec::new();
        let mut vis: Vec<Vis> = Vec::new();
        let mx = 4.0 * s + 60.0;
        for &oi in &st.sorted_objs.clone() {
            let o = &d.objects[oi];
            let (mut x, mut y) = (st.sx(o.x + 0.5), st.sy(o.y + 0.5 - st.tile_elev_y(o.x, o.y)));
            if x < -mx || y < -mx || x > st.w + mx || y > st.hh + mx * 1.5 {
                continue;
            }
            let (fa, prev_done, mix) = st.fade_of(o, dt);
            if fa <= 0.0 {
                continue;
            }
            let done = st.state.done.has(&o.id);
            let mut z = if o.x >= 0.0 && o.y >= 0.0 && o.x < d.w && o.y < d.h { st.stand_t((o.y * d.w + o.x) as usize) } else { 0.0 };
            let mut act = None;
            if is_actor_obj(o) {
                let a = st.actor_for(d, o, fa);
                z = st.stand_t(a.tile as usize); // the ground it is over now, not where it started
                x = st.sx(a.x + 0.5);
                y = st.sy(a.y + 0.5 - z);
                act = Some((a.x, a.y));
                actors.push(a);
            } else {
                let attach = st.attach_up(d, o);
                objs.push(ObjDraw { o, done, attach, alpha: fa * (if prev_done.is_some() { mix } else { 1.0 }) });
                if let Some(pd) = prev_done {
                    objs.push(ObjDraw { o, done: pd, attach, alpha: fa * (1.0 - mix) });
                }
            }
            lz.push(ObjLightIn { o, done, z, alpha: Some(fa), at: act });
            let fog = st.obj_fogged(o);
            vis.push(Vis { o: oi, x, y, fog, done, a: fa, act });
        }
        let mut fresh = 0.0;
        if !st.reduced && st.fresh_t0 >= 0.0 {
            let u = (st.t - st.fresh_t0) / FRESH_SECS;
            if u < 1.0 {
                fresh = bmath::sin(PI * math::min(1.0, u * 1.4)) * (1.0 - u * 0.5);
            }
        }
        let mut gd: Option<&Dimension> = None;
        if let (true, Some(ds)) = (st.ghost_on, d.stack) {
            let stacked: Vec<&Dimension> = world.dims.iter().filter(|x| x.stack.is_some() && x.id != d.id).collect();
            gd = stacked.iter().find(|x| x.stack == Some(ds - 1.0)).copied().or(if ds > 0.0 { stacked.iter().find(|x| x.stack == Some(0.0)).copied() } else { None });
        }
        if let Some(g) = gd {
            st.ensure_meta(g);
        }
        let lights: Vec<_> = object_lights(&lz, st.sun.night).iter().map(light).collect();
        let parts: Option<Vec<Particle>> = (!st.reduced).then(|| {
            st.particles.list.iter().map(|p| Particle { k: format!("{:?}", p.k).to_lowercase(), x: p.x, y: p.y, life: p.life, max: p.max, size: p.size, col: p.col.to_string(), ph: p.ph }).collect()
        });
        let rs_fix = (st.g.integer_zoom && (s * st.dpr) / 16.0 >= 1.0).then(|| st.dpr / st.int_div());
        let m = &st.metas[&d.id];
        let frame = LitFrame {
            dim: d,
            meta: DimMetaIn { ve: &m.ve, void_elev: m.void_elev },
            cam: GCam { x: st.cam.x, y: st.cam.y, s: st.cam.s },
            css_w: st.w,
            css_h: st.hh,
            dpr: st.dpr,
            t: st.t,
            dt,
            motion: !st.reduced,
            ghost: gd.map(|g| {
                let gm = &st.metas[&g.id];
                (g, DimMetaIn { ve: &gm.ve, void_elev: gm.void_elev })
            }),
            objs,
            lights: &lights,
            particles: parts.as_deref(),
            fresh,
            actors: &actors,
            gfx: &st.gl_g,
            sun: Some(&st.gl_sun),
            rs_fix,
        };
        if let Err(e) = lit.render(&frame) {
            web_sys::console::error_1(&JsValue::from_str(&e));
        }
        drop(frame);
        drop(lit_b);
        // coastline of the layer above (underworld) as a faint dashed overlay
        let outline = if st.ghost_on { st.outline_for(di) } else { None };
        if let Some(outline) = outline {
            let (dpr, cam, w, hh) = (st.dpr, st.cam, st.w, st.hh);
            ctx.save();
            let _ = ctx.set_transform(dpr * s, 0.0, 0.0, dpr * s, dpr * (w / 2.0 - cam.x * s), dpr * (hh / 2.0 - cam.y * s));
            ctx.set_line_width(1.6 / s);
            let dash = js_sys::Array::of2(&(5.0 / s).into(), &(4.0 / s).into());
            let _ = ctx.set_line_dash(&dash);
            ctx.set_stroke_style_str("rgba(150,215,255,0.5)");
            ctx.stroke_with_path(&outline);
            ctx.restore();
        }
        self.draw_overlay_objects(st, d, &vis, dt);
        self.draw_labels(st);
        let hover_now = st.mouse.is_some() && !st.drag.as_ref().is_some_and(|d| d.moved) && st.target.is_none();
        drop(stb);
        if hover_now {
            self.update_hover();
        }
    }

    fn draw_overlay_objects(&self, st: &mut St, d: &Dimension, vis: &[Vis], dt: f64) {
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
                    let a = random() * ROUGH_TAU;
                    let col = if o.gate == Some(GateKind::Seal) { "rgb(255,110,240)" } else { "rgb(190,120,255)" };
                    p.add(PKind::Mote, wx + bmath::cos(a) * 0.45, wy + bmath::sin(a) * 0.45, POpts { vx: Some(-bmath::cos(a) * 0.3), vy: Some(-bmath::sin(a) * 0.3 - 0.2), max: Some(1.2), size: Some(4.0), col: Some(col) });
                } else if is_waterfall(o) && random() < dt * 7.0 {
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
            let base = if s < 3.0 {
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
            let min_pri = math::max(0.0, base + adj);
            let cell = (15.0 * g.pin_size) / math::max(0.25, g.pin_density);
            let mut occ: HashSet<u64> = HashSet::new();
            let mut cands: Vec<&Vis> = vis.iter().filter(|v| v.a > 0.5 && d.objects[v.o].gate != Some(GateKind::Open) && pin_priority(&d.objects[v.o]) >= min_pri).collect();
            cands.sort_by(|p, q| (pin_priority(&d.objects[q.o]) - pin_priority(&d.objects[p.o])).partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal));
            for q in cands {
                // (+ 0.0: a Set holds -0 and 0 as one key)
                let key = math::floor(q.x / cell) * 100003.0 + math::floor(q.y / cell) + 0.0;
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
                hits.push(Hit { o: v.o, x, y: if rank == 0.0 { y } else { y - r * 1.55 }, r: math::max(r + 3.0, 8.0) });
            } else if !sprites {
                hits.push(Hit { o: v.o, x, y, r: 6.0 });
            }
        }
        st.hits = hits;
        ctx.set_global_alpha(1.0);
        if let Some(hv) = st.hover {
            let ho = &d.objects[hv];
            if !st.state.hidden.has(&ho.id) {
                let h = st.hits.iter().find(|q| q.o == hv);
                if let Some(h) = h {
                    if sprites || pin_sel.contains(&hv) {
                        let pulse = if st.reduced { 0.0 } else { bmath::sin(st.t * 5.0) * 1.5 };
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

use wasm_bindgen::JsCast;
