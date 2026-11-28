//! Port of `demo/src/render/mapView.ts`: camera, state (fog, fades, time of day, graphics settings)
//! and the public API. Input is in `map_input.rs`, the frame and the 2D overlay in `map_frame.rs`,
//! the pins in `pins.rs`. The map itself is drawn by the WebGL2 lit renderer (`gl` crate) into its own
//! canvas inserted beneath the given canvas.

use crate::dom::{self, doc, win};
use crate::engine::via;
use gl::engine::EngineSources;
use canon::{F32a, I32a};
use gl::renderer::LitRenderer;
use jsnum::{math, JsSet};
use pcore::rng::hash_str;
use pcore::types::{Dimension, MapObject, World};
use render::compose::{layout, Layout};
use render::graphics::{default_graphics, gfx, Gfx};
use render::lights::{sun_at, Sun};
use render::particles::Particles;
use render::terrain::{build_dim_render, build_outline, DimRender};
use render::util::clamp;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, MediaQueryList, Path2d};

pub(crate) const MAX_ZOOM: f64 = 64.0;
/// below this px/tile objects become pins
pub(crate) const SPRITE_MIN: f64 = 20.0;
pub(crate) const FRESH_SECS: f64 = 1.2;
pub(crate) const FADE_SECS: f64 = 0.6;
pub(crate) const NO_GL_MSG: &str = "This map needs WebGL2, which this browser or device does not provide.";

/// `MapState`
#[derive(Clone, Default)]
pub struct MapState {
    /// logic zones the player can currently reach; tiles whose zone's LocId is not in here are fogged. None = no fog
    pub reachable: Option<JsSet<String>>,
    /// zones that became reachable in the current step: give them a brief highlight pulse
    pub fresh: JsSet<String>,
    /// object ids to not draw at all (e.g. NPC stages that are not active)
    pub hidden: JsSet<String>,
    /// object ids drawn in their "done" look
    pub done: JsSet<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Cam {
    pub x: f64,
    pub y: f64,
    pub s: f64,
}

/// fade state of an object whose hidden / done state changed recently
pub(crate) struct Fade {
    pub a: f64,
    pub show: bool,
    pub prev_done: Option<bool>,
    pub mix: f64,
}

/// `{ o, x, y, r }` (o: index into the dimension's objects)
pub(crate) struct Hit {
    pub o: usize,
    pub x: f64,
    pub y: f64,
    pub r: f64,
}

pub(crate) struct Ptr {
    pub x: f64,
    pub y: f64,
    pub ty: String,
}
pub(crate) struct Drag {
    pub x: f64,
    pub y: f64,
    pub cx: f64,
    pub cy: f64,
    pub moved: bool,
}
pub(crate) struct Pinch {
    pub d: f64,
    pub s: f64,
    pub wx: f64,
    pub wy: f64,
}

/// `DimRender` without the dimension it borrows (it is lent back to one while it is needed)
pub(crate) struct Meta {
    s: f64,
    h: f64,
    h_t: f64,
    pub ve: F32a,
    pub void_elev: f64,
    max_ve: f64,
    top: f64,
    seed: f64,
    h_px: f64,
    pub owner: I32a,
    face_h: F32a,
    y0: f64,
    y1: f64,
}

impl Meta {
    fn of(dr: DimRender) -> Meta {
        let DimRender { dim: _, s, h, h_t, ve, void_elev, max_ve, top, seed, h_px, owner, face_h, y0, y1 } = dr;
        Meta { s, h, h_t, ve, void_elev, max_ve, top, seed, h_px, owner, face_h, y0, y1 }
    }
    /// this as the `DimRender` of `dim` while `f` runs
    pub fn lend<R>(&mut self, dim: &Dimension, f: impl FnOnce(&DimRender) -> R) -> R {
        let dr = DimRender {
            dim,
            s: self.s,
            h: self.h,
            h_t: self.h_t,
            ve: std::mem::take(&mut self.ve),
            void_elev: self.void_elev,
            max_ve: self.max_ve,
            top: self.top,
            seed: self.seed,
            h_px: self.h_px,
            owner: std::mem::take(&mut self.owner),
            face_h: std::mem::take(&mut self.face_h),
            y0: self.y0,
            y1: self.y1,
        };
        let r = f(&dr);
        *self = Meta::of(dr);
        r
    }
}

pub(crate) struct St {
    pub world: Option<Rc<World>>,
    /// index of the current dimension in `world.dims`
    pub dim: Option<usize>,
    pub metas: HashMap<String, Meta>,
    pub outlines: HashMap<String, Option<Path2d>>,
    /// last camera of each dimension (restored when coming back from an interior)
    pub cam_mem: HashMap<String, Cam>,
    pub lay: Option<Layout>,
    pub ghost_on: bool,
    pub state: MapState,
    pub fog_dirty: bool,
    pub zone_fog: Option<Vec<u8>>,
    pub region_size: Option<Vec<i32>>,
    pub fresh_t0: f64,
    /// the dimension's objects (indices), sorted by y then x
    pub sorted_objs: Vec<usize>,
    pub fades: HashMap<String, Fade>,
    pub g: Gfx,
    pub gl_g: gl::frame::Gfx,
    pub sun: Sun,
    pub gl_sun: gl::sources::Sun,
    pub gl_failed: bool,
    pub gl_canvas: Option<HtmlCanvasElement>,
    pub mask_dirty: bool,
    pub w: f64,
    pub hh: f64,
    pub dpr: f64,
    pub cam: Cam,
    pub target: Option<Cam>,
    pub min_s: f64,
    pub particles: Particles,
    pub reduced: bool,
    pub hover: Option<usize>,
    pub hover_tile: Option<(f64, f64)>,
    pub mouse: Option<(f64, f64)>,
    pub hits: Vec<Hit>,
    pub raf: i32,
    pub running: bool,
    pub last: f64,
    pub t: f64,
    pub destroyed: bool,
    pub pointers: Vec<(i32, Ptr)>,
    pub drag: Option<Drag>,
    pub pinch: Option<Pinch>,
    pub last_tap: (f64, f64, f64),
}

impl St {
    pub fn dim(&self) -> Option<&Dimension> {
        Some(&self.world.as_ref()?.dims[self.dim?])
    }
    // ------------------------------------------------------------ geometry (tile lift = whole 16 px-per-tile pixels)
    pub fn lift_t(&self, i: usize) -> f64 {
        f64::from(self.lay.as_ref().unwrap().lift_px[i]) / 16.0
    }
    /// lift of what stands on the tile (its middle), which on a sloped side is lower than the tile's top
    pub fn stand_t(&self, i: usize) -> f64 {
        let lay = self.lay.as_ref().unwrap();
        f64::from(lay.stand_px.as_ref().unwrap_or(&lay.lift_px)[i]) / 16.0
    }
    pub fn void_lift_t(&self) -> f64 {
        self.lay.as_ref().unwrap().void_lift_px / 16.0
    }
    pub fn max_lift_t(&self) -> f64 {
        self.lay.as_ref().unwrap().max_lift_px / 16.0
    }
    /// `{ x0, x1, y0, y1 }`
    pub fn world_bounds(&self) -> (f64, f64, f64, f64) {
        let (Some(d), Some(lay)) = (self.dim(), self.lay.as_ref()) else { return (0.0, 1.0, 0.0, 1.0) };
        (0.0, d.w, -lay.top / 16.0 + 0.4, d.h + (self.max_lift_t() - self.void_lift_t()) * 0.6 + 0.2)
    }
    pub fn fit_scale(&self) -> f64 {
        let (x0, x1, y0, y1) = self.world_bounds();
        let pad = 24.0;
        math::max(1.0, math::min((self.w - pad * 2.0) / (x1 - x0), (self.hh - pad * 2.0) / (y1 - y0)))
    }
    pub fn max_s(&self) -> f64 {
        math::max(MAX_ZOOM, self.min_s * 1.5)
    }
    pub fn sx(&self, wx: f64) -> f64 {
        (wx - self.cam.x) * self.cam.s + self.w / 2.0
    }
    pub fn sy(&self, wy: f64) -> f64 {
        (wy - self.cam.y) * self.cam.s + self.hh / 2.0
    }
    pub fn to_world(&self, px: f64, py: f64) -> (f64, f64) {
        ((px - self.w / 2.0) / self.cam.s + self.cam.x, (py - self.hh / 2.0) / self.cam.s + self.cam.y)
    }
    pub fn clamp_cam(&self, c: &mut Cam) {
        let (x0, x1, y0, y1) = self.world_bounds();
        c.s = clamp(c.s, self.min_s, self.max_s());
        // the world may cover as little as ~10% of the view: the centre can go 80% of a half-view past each edge
        let (hw, hh) = (self.w / 2.0 / c.s, self.hh / 2.0 / c.s);
        c.x = clamp(c.x, x0 - hw * 0.8, x1 + hw * 0.8);
        c.y = clamp(c.y, y0 - hh * 0.8, y1 + hh * 0.8);
    }
    pub fn clamp_own_cam(&mut self) {
        let mut c = self.cam;
        self.clamp_cam(&mut c);
        self.cam = c;
    }

    /// a flat grid: nothing is drawn higher up the screen for its height
    pub fn tile_elev_y(&self, _x: f64, _y: f64) -> f64 {
        0.0
    }

    /// screen -> tile, accounting for elevation (southernmost covering tile wins).
    pub fn pick_tile(&self, px: f64, py: f64) -> Option<(f64, f64)> {
        let d = self.dim()?;
        self.lay.as_ref()?;
        let (wx, wy) = self.to_world(px, py);
        let tx = math::floor(wx);
        if tx < 0.0 || tx >= d.w {
            return None;
        }
        let y_hi = math::min(d.h - 1.0, math::floor(wy - self.void_lift_t()) + 1.0);
        let y_lo = math::max(0.0, math::floor(wy - self.max_lift_t()) - 1.0);
        let mut y = y_hi;
        while y >= y_lo {
            let i = (y * d.w + tx) as usize;
            if d.ground[i] != content::T::VOID {
                let top = y;
                if wy >= top && wy < top + 1.0 {
                    return Some((tx, y));
                }
            }
            y -= 1.0;
        }
        None
    }

    pub fn pick_obj(&self, px: f64, py: f64) -> Option<usize> {
        let mut best: Option<&Hit> = None;
        let mut bd = f64::INFINITY;
        for h in &self.hits {
            let d = math::hypot2(px - h.x, py - h.y);
            if d <= h.r && d < bd {
                bd = d;
                best = Some(h);
            }
        }
        best.map(|h| h.o)
    }

    // ------------------------------------------------------------ fog
    pub fn is_fogged_zone(&mut self, z: i32) -> bool {
        if self.state.reachable.is_none() || self.dim.is_none() || z < 0 {
            return false;
        }
        if self.fog_dirty {
            self.refresh_fog();
        }
        self.zone_fog.as_ref().is_some_and(|f| f.get(z as usize) == Some(&1))
    }
    pub fn obj_fogged(&mut self, o: &MapObject) -> bool {
        let Some(d) = self.dim() else { return false };
        if self.state.reachable.is_none() || o.x < 0.0 || o.y < 0.0 || o.x >= d.w || o.y >= d.h {
            return false;
        }
        let Some(m) = self.metas.get(&d.id) else { return false };
        let z = m.owner[(o.y * d.w + o.x) as usize];
        self.is_fogged_zone(z)
    }
    pub fn refresh_fog(&mut self) {
        self.fog_dirty = false;
        let (Some(d), Some(r)) = (self.dim(), self.state.reachable.as_ref()) else {
            self.zone_fog = None;
            return;
        };
        let f = d.zone_loc.iter().map(|z| if r.has(z) { 0 } else { 1 }).collect();
        self.zone_fog = Some(f);
    }

    pub fn outline_for(&mut self, di: usize) -> Option<Path2d> {
        let world = self.world.clone()?;
        let d = &world.dims[di];
        let stack = d.stack?;
        if stack >= 0.0 {
            return None;
        }
        if !self.outlines.contains_key(&d.id) {
            let above = world.dims.iter().find(|x| x.stack == Some(stack + 1.0)).or_else(|| world.dims.iter().find(|x| x.stack == Some(0.0)));
            let p = above.map(|a| {
                let p = Path2d::new().expect("Path2D");
                for [a, b, c, e] in build_outline(a) {
                    p.move_to(a, b);
                    p.line_to(c, e);
                }
                p
            });
            self.outlines.insert(d.id.clone(), p);
        }
        self.outlines.get(&d.id).cloned().flatten()
    }

    /// `getDr`: the render data of a dimension, made once
    pub fn ensure_meta(&mut self, d: &Dimension) {
        if !self.metas.contains_key(&d.id) {
            let seed = hash_str(&format!("{}:{}", self.world.as_ref().unwrap().seed, d.id));
            self.metas.insert(d.id.clone(), Meta::of(build_dim_render(d, seed)));
        }
    }

    /// internal-resolution divisor under integer zoom (device px per internal px)
    pub fn int_div(&self) -> f64 {
        let by_px = math::ceil(math::sqrt((self.w * self.dpr * self.hh * self.dpr) / (self.g.max_pixels * 1e6)) - 1e-6);
        math::max(math::max(1.0, by_px), math::round(1.0 / self.g.render_scale))
    }
    /// integer zoom: whole device pixels (and whole internal pixels) per source pixel once >= 1
    pub fn snap_scale(&self, sc: f64) -> f64 {
        if !self.g.integer_zoom {
            return sc;
        }
        let n = (sc * self.dpr) / 16.0;
        if n < 1.0 {
            return sc;
        }
        let m = self.int_div();
        let n2 = math::max(m, math::round(n / m) * m);
        clamp((n2 * 16.0) / self.dpr, self.min_s, math::max(self.max_s(), (m * 16.0) / self.dpr))
    }
}

pub(crate) type PickFn = Rc<dyn Fn(Option<MapObject>, Option<(f64, f64)>)>;

pub struct Inner {
    pub(crate) me: Weak<Inner>,
    pub(crate) canvas: HtmlCanvasElement,
    pub(crate) ctx: CanvasRenderingContext2d,
    pub(crate) st: RefCell<St>,
    pub(crate) lit: RefCell<Option<LitRenderer<EngineSources>>>,
    pub(crate) on_pick: Option<PickFn>,
    rm: Option<MediaQueryList>,
}

/// `MapView`
#[derive(Clone)]
pub struct MapView(pub(crate) Rc<Inner>);

/// `createMapView(canvas, opts)`
pub fn create_map_view(canvas: HtmlCanvasElement, on_pick: Option<PickFn>) -> MapView {
    let ctx: CanvasRenderingContext2d = canvas.get_context("2d").ok().flatten().expect("2d context unavailable").unchecked_into();
    dom::set_style(&canvas, "touch-action", "none");
    dom::set_style(&canvas, "user-select", "none");
    let rm = win().match_media("(prefers-reduced-motion: reduce)").ok().flatten();
    let reduced = rm.as_ref().is_some_and(|m| m.matches());
    let g = gfx(&default_graphics());
    let sun = sun_at(10.0);
    let st = St {
        world: None,
        dim: None,
        metas: HashMap::new(),
        outlines: HashMap::new(),
        cam_mem: HashMap::new(),
        lay: None,
        ghost_on: false,
        state: MapState::default(),
        fog_dirty: true,
        zone_fog: None,
        region_size: None,
        fresh_t0: -1.0,
        sorted_objs: Vec::new(),
        fades: HashMap::new(),
        gl_g: via(&g),
        g,
        gl_sun: via(&sun),
        sun,
        gl_failed: false,
        gl_canvas: None,
        mask_dirty: true,
        w: 1.0,
        hh: 1.0,
        dpr: 1.0,
        cam: Cam { x: 0.0, y: 0.0, s: 16.0 },
        target: None,
        min_s: 4.0,
        particles: Particles::new(),
        reduced,
        hover: None,
        hover_tile: None,
        mouse: None,
        hits: Vec::new(),
        raf: 0,
        running: false,
        last: 0.0,
        t: 0.0,
        destroyed: false,
        pointers: Vec::new(),
        drag: None,
        pinch: None,
        last_tap: (0.0, 0.0, 0.0),
    };
    let inner = Rc::new_cyclic(|me| Inner { me: me.clone(), canvas, ctx, st: RefCell::new(st), lit: RefCell::new(None), on_pick, rm });
    let mv = MapView(inner);
    if let Some(m) = mv.0.rm.clone() {
        let me = mv.0.me.clone();
        dom::listen(&m, "change", move |_| {
            let Some(i) = me.upgrade() else { return };
            let mut st = i.st.borrow_mut();
            st.reduced = i.rm.as_ref().is_some_and(|m| m.matches());
            if st.reduced {
                st.particles.clear();
            }
        });
    }
    crate::map_input::attach(&mv.0);
    mv.resize();
    mv.0.init_gl();
    mv
}

impl Inner {
    // ------------------------------------------------------------ loop
    pub(crate) fn start(&self) {
        let mut st = self.st.borrow_mut();
        if st.running || st.destroyed || doc().hidden() {
            return;
        }
        st.running = true;
        st.last = pcore::env::perf_now();
        let me = self.me.clone();
        st.raf = dom::raf(move |now| {
            if let Some(i) = me.upgrade() {
                i.frame(now);
            }
        });
    }
    pub(crate) fn stop(&self) {
        let mut st = self.st.borrow_mut();
        st.running = false;
        dom::cancel_raf(st.raf);
    }

    fn frame(&self, now: f64) {
        {
            let mut st = self.st.borrow_mut();
            if !st.running {
                return;
            }
            let dt = math::min(0.1, math::max(0.0, (now - st.last) / 1000.0));
            st.last = now;
            st.t += dt;
            if let Some(tg) = st.target {
                let k = 1.0 - math::exp(-dt * 9.0);
                let c = &mut st.cam;
                c.x += (tg.x - c.x) * k;
                c.y += (tg.y - c.y) * k;
                c.s = math::exp(math::log(c.s) + (math::log(tg.s) - math::log(c.s)) * k);
                if math::abs(tg.x - c.x) * c.s < 0.3 && math::abs(tg.y - c.y) * c.s < 0.3 && math::abs(tg.s - c.s) < 0.02 {
                    st.cam = tg;
                    st.target = None;
                }
            }
            if st.g.integer_zoom && st.pinch.is_none() && st.target.is_none() && st.dim.is_some() {
                let sn = st.snap_scale(st.cam.s);
                if math::abs(sn - st.cam.s) > 1e-4 {
                    if st.reduced {
                        st.cam.s = sn;
                    } else {
                        st.target = Some(Cam { x: st.cam.x, y: st.cam.y, s: sn });
                    }
                }
            }
            drop(st);
            self.render(dt);
        }
        let me = self.me.clone();
        self.st.borrow_mut().raf = dom::raf(move |now| {
            if let Some(i) = me.upgrade() {
                i.frame(now);
            }
        });
    }

    pub(crate) fn init_gl(&self) {
        if self.lit.borrow().is_some() || self.st.borrow().gl_failed {
            return;
        }
        let Some(parent) = self.canvas.parent_node() else { return };
        let gc: HtmlCanvasElement = doc().create_element("canvas").expect("canvas").unchecked_into();
        let _ = gc.set_attribute("aria-hidden", "true");
        dom::set_style(&gc, "position", "absolute");
        dom::set_style(&gc, "pointer-events", "none");
        dom::set_style(&gc, "image-rendering", "pixelated");
        let _ = parent.insert_before(&gc, Some(&self.canvas));
        let Some(mut r) = LitRenderer::create(gc.clone(), EngineSources::default()) else {
            gc.remove();
            self.st.borrow_mut().gl_failed = true;
            return;
        };
        let (res, world) = {
            let st = self.st.borrow();
            (st.g.sprite_resolution, st.world.clone())
        };
        if let Err(e) = r.set_resolution(res) {
            web_sys::console::error_1(&e.into());
        }
        self.st.borrow_mut().gl_canvas = Some(gc);
        let me = self.me.clone();
        r.set_on_lost(Some(Rc::new(move || {
            if let Some(i) = me.upgrade() {
                i.start();
            }
        })));
        let me = self.me.clone();
        r.set_on_restored(Some(Rc::new(move || {
            if let Some(i) = me.upgrade() {
                i.st.borrow_mut().mask_dirty = true;
                i.start();
            }
        })));
        if let Some(w) = world {
            let seed = hash_str(&w.seed);
            r.set_world(w, seed);
        }
        *self.lit.borrow_mut() = Some(r);
        self.sync_gl_canvas();
    }

    pub(crate) fn sync_gl_canvas(&self) {
        let Some(gc) = self.st.borrow().gl_canvas.clone() else { return };
        let c: &HtmlElement = self.canvas.unchecked_ref();
        dom::set_style(&gc, "left", &format!("{}px", c.offset_left()));
        dom::set_style(&gc, "top", &format!("{}px", c.offset_top()));
        dom::set_style(&gc, "width", &format!("{}px", c.offset_width()));
        dom::set_style(&gc, "height", &format!("{}px", c.offset_height()));
    }

    pub(crate) fn render_lit_reset(&self) {
        if let Some(l) = self.lit.borrow_mut().as_mut() {
            l.reset_terrain();
        }
    }

    /// `showDim(d, how)`
    pub(crate) fn show_dim(&self, di: usize, how: &str) {
        let mut st = self.st.borrow_mut();
        let world = st.world.clone().unwrap();
        if let Some(cur) = st.dim() {
            let id = cur.id.clone();
            let c = st.target.unwrap_or(st.cam);
            st.cam_mem.insert(id, c);
        }
        let d = &world.dims[di];
        st.dim = Some(di);
        st.ensure_meta(d);
        let m = &st.metas[&d.id];
        st.lay = Some(layout(d, &m.ve, m.void_elev));
        let mut sorted: Vec<usize> = (0..d.objects.len()).collect();
        sorted.sort_by(|&a, &b| {
            let (a, b) = (&d.objects[a], &d.objects[b]);
            let k = if a.y - b.y != 0.0 { a.y - b.y } else { a.x - b.x };
            k.partial_cmp(&0.0).unwrap_or(std::cmp::Ordering::Equal)
        });
        st.sorted_objs = sorted;
        let mut rs = vec![0; d.regions.len()];
        for i in 0..(d.w * d.h) as usize {
            let r = d.region[i];
            if r >= 0 && (r as usize) < rs.len() {
                rs[r as usize] += 1;
            }
        }
        st.region_size = Some(rs);
        st.particles.clear();
        st.hover = None;
        st.hits.clear();
        st.fog_dirty = true;
        st.mask_dirty = true;
        st.min_s = st.fit_scale() * 0.3;
        match how {
            "keep" => {
                if let Some(t) = st.target {
                    st.cam = t;
                }
                st.target = None;
                st.clamp_own_cam();
            }
            "restore" => {
                st.cam = st.cam_mem[&d.id];
                st.target = None;
                st.clamp_own_cam();
            }
            _ => {
                let (x0, x1, y0, y1) = st.world_bounds();
                st.cam = Cam { x: (x0 + x1) / 2.0, y: (y0 + y1) / 2.0, s: st.fit_scale() };
                st.target = None;
            }
        }
        drop(st);
        self.start();
    }
}
