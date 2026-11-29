//! The frame of `demo/src/render/mapView.ts`: objects, actors and fades, and the lit renderer's frame.
//! The 2D overlay drawn over it is in `map_overlay.rs`.

use crate::engine::light;
use crate::map_state::{St, FADE_SECS, FRESH_SECS, NO_GL_MSG};
use crate::map_view::Inner;
use bake::creatures::{creature_for, FLYERS};
use content::{is_building, T};
use gl::frame::{Actor, Cam as GCam, LitFrame, ObjDraw, Particle};
use gl::sources::DimMetaIn;
use jsnum::math;
use pcore::rng::hash_str;
use pcore::types::{Dimension, MapObject, ObjKind};
use render::lights::{object_lights, ObjLightIn};
use render::objects::npc_color;
use render::util::{clamp, hex_rgb};
use std::f64::consts::PI;
use wasm_bindgen::JsValue;

/// the TS writes 6.283, not 2π
#[allow(clippy::approx_constant)]
pub(crate) const ROUGH_TAU: f64 = 6.283;

/// `{ o, x, y, fog, done, a, act }` (o: index into the dimension's objects; act: (x, y) of its actor)
pub(crate) struct Vis {
    pub o: usize,
    pub x: f64,
    pub y: f64,
    pub fog: bool,
    pub done: bool,
    pub a: f64,
    pub act: Option<(f64, f64)>,
}

fn is_actor_obj(o: &MapObject) -> bool {
    matches!(o.kind, ObjKind::Npc | ObjKind::Start | ObjKind::Enemy)
}

impl St {
    /// animated character for an NPC / enemy / start object; enemies wander a tile or so (visual only)
    fn actor_for(&self, d: &Dimension, o: &MapObject, alpha: f64) -> Actor {
        let kind = match o.kind {
            ObjKind::Npc => "npc",
            ObjKind::Start => "hero",
            _ => creature_for(o.enemy.as_deref()),
        };
        let ph = f64::from(hash_str(&o.id) % 1000) / 1000.0 * ROUGH_TAU;
        let moving = !self.reduced && self.g.animation;
        let (mut dx, mut dy, mut dir, mut clip) = (0.0, 0.0, "s", "idle");
        if moving && o.kind == ObjKind::Enemy {
            let fly = FLYERS.contains(&kind);
            let t0 = self.t * (if kind == "wisp" { 0.25 } else { 0.45 }) + ph;
            // stop-and-go path: u advances fast, then slowly (an idle pause)
            let (u, du) = (t0 - 0.85 * math::sin(t0), 1.0 - 0.85 * math::cos(t0));
            let (ax, ay) = if fly { (1.1, 0.7) } else { (0.7, 0.45) };
            dx = ax * math::sin(u);
            dy = ay * math::sin(u * 0.7 + 1.0);
            let (vx, vy) = (ax * math::cos(u) * du, ay * 0.7 * math::cos(u * 0.7 + 1.0) * du);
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
        let (tx, ty) = (clamp(math::round(x), 0.0, d.w as f64 - 1.0), clamp(math::round(y), 0.0, d.h as f64 - 1.0));
        let tint = if o.kind == ObjKind::Npc { hex_rgb(npc_color(o)).iter().map(|v| v / 255.0).collect() } else { vec![1.0, 1.0, 1.0] };
        Actor {
            kind: kind.to_string(),
            x,
            y,
            tile: ty * d.w as f64 + tx,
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
            return (if self.state.hidden.contains(&o.id) { 0.0 } else { 1.0 }, None, 1.0);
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
        let i = (o.y * d.w as f64 + o.x) as usize;
        let j = i - d.w;
        is_building(d.deco[j]) || (d.ground[j] != T::VOID && self.lift_t(j) > self.lift_t(i) + 0.12)
    }
}

impl Inner {
    pub(crate) fn render(&self, dt: f64) {
        if self.lit.borrow().is_none() && !self.st.borrow().gl_failed {
            self.init_gl();
        }
        // what the sheets still have queued goes to the workers meanwhile
        if let Some(l) = self.lit.borrow().as_ref() {
            crate::bake_ahead::feed(l.src.queued_jobs());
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
            let fr = |i: usize| !fresh.is_empty() && owner[i] >= 0 && fresh.contains(&d.zone_loc[owner[i] as usize]);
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
            let done = st.state.done.contains(&o.id);
            let mut z = if o.x >= 0.0 && o.y >= 0.0 && o.x < d.w as f64 && o.y < d.h as f64 { st.stand_t((o.y * d.w as f64 + o.x) as usize) } else { 0.0 };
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
                fresh = math::sin(PI * math::min(1.0, u * 1.4)) * (1.0 - u * 0.5);
            }
        }
        let mut gd: Option<&Dimension> = None;
        if let (true, Some(ds)) = (st.ghost_on, d.stack) {
            let stacked: Vec<&Dimension> = world.dims.iter().filter(|x| x.stack.is_some() && x.id != d.id).collect();
            gd = stacked.iter().find(|x| x.stack == Some(ds - 1)).copied().or(if ds > 0 { stacked.iter().find(|x| x.stack == Some(0)).copied() } else { None });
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
}
