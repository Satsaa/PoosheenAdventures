//! Port of `demo/src/render/mapView.ts`: the view, its frame loop and the WebGL renderer's set-up.
//! The state (camera, fog, fades, time of day, graphics settings) is in `map_state.rs`, the public
//! API in `map_api.rs`. Input is in `map_input.rs`, the frame and the 2D overlay in `map_frame.rs`,
//! the pins in `pins.rs`. The map itself is drawn by the WebGL2 lit renderer (`gl` crate) into its own
//! canvas inserted beneath the given canvas.

use crate::dom::{self, doc, win};
use gl::engine::EngineSources;
use gl::renderer::LitRenderer;
use pcore::rng::hash_str;
use pcore::types::MapObject;
use render::compose::layout;
use render::graphics::{default_graphics, gfx};
use render::lights::sun_at;
use render::particles::Particles;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, HtmlElement, MediaQueryList};
use crate::map_state::{Cam, MapState, St};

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
        flight: None,
        aim: None,
        metas: HashMap::new(),
        outlines: HashMap::new(),
        active_room: None,
        cam_mem: HashMap::new(),
        lay: None,
        ghost_on: false,
        depth_on: false,
        depth: None,
        inspect: None,
        native: None,
        state: MapState::default(),
        fog_dirty: true,
        zone_fog: None,
        region_size: None,
        fresh_t0: -1.0,
        sorted_objs: Vec::new(),
        fades: HashMap::new(),
        gl_g: (&g).into(),
        g,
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
        wheel_snap_after: 0.,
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
            let dt = ((now - st.last) / 1000.0).clamp(0.0, 0.1);
            st.last = now;
            st.t += dt;
            if let Some(tg) = st.target {
                let k = 1.0 - libm::exp(-dt * 9.0);
                let c = &mut st.cam;
                c.x += (tg.x - c.x) * k;
                c.y += (tg.y - c.y) * k;
                c.s = libm::exp(libm::log(c.s) + (libm::log(tg.s) - libm::log(c.s)) * k);
                if (tg.x - c.x).abs() * c.s < 0.3 && (tg.y - c.y).abs() * c.s < 0.3 && (tg.s - c.s).abs() < 0.02 {
                    st.cam = tg;
                    st.target = None;
                }
            }
            if st.g.integer_zoom && now >= st.wheel_snap_after && st.pinch.is_none() && st.target.is_none() && st.dim.is_some() {
                let sn = st.snap_scale(st.cam.s);
                if (sn - st.cam.s).abs() > 1e-4 {
                    if st.reduced {
                        st.cam.s = sn;
                    } else {
                        st.target = Some(Cam { x: st.cam.x, y: st.cam.y, s: sn });
                    }
                }
            }
            if st.in_room() { st.clamp_own_cam(); }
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
        let mut src = EngineSources::default();
        src.chunks = Some(Box::new(crate::chunk_worker::Chunks::default()));
        let Some(mut r) = LitRenderer::create(gc.clone(), src) else {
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
        // (the atlases it has baked just now: scale 1 at its start, then this resolution's)
        crate::bake_ahead::baked(1.0);
        crate::bake_ahead::baked(crate::bake_ahead::atlas_scale(res));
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
            let seed = f64::from(hash_str(&w.seed));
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

    pub(crate) fn label_room(&self, st: &St) {
        if let Some(d) = st.dim() {
            let room = st.active_room.map(|i| d.regions[i].name.as_str()).filter(|n| !n.is_empty());
            let name = room.map_or_else(|| d.name.clone(), |r| format!("{}: {r}", d.name));
            let _ = self.canvas.set_attribute("aria-label", &format!("Map of {name}"));
        }
    }

    /// `showDim(d, how)`
    pub(crate) fn show_dim(&self, di: usize, how: &str) {
        let mut st = self.st.borrow_mut();
        let world = st.world.clone().unwrap();
        if let Some(cur) = st.dim() {
            let id = cur.id.clone();
            let c = st.target.unwrap_or(st.cam);
            let room = st.active_room;
            st.cam_mem.insert(id, (c, room));
        }
        let d = &world.dims[di];
        st.dim = Some(di);
        st.active_room = st.cam_mem.get(&d.id).and_then(|(_, room)| *room)
            .filter(|&i| d.rooms.as_ref().is_some_and(|r| i < r.len()))
            .or_else(|| d.objects.iter().find(|o| o.to.is_some() && o.to == d.parent).and_then(|o| d.room_at(o.x, o.y)))
            .or_else(|| d.rooms.as_ref().and_then(|r| (!r.is_empty()).then_some(0)));
        self.label_room(&st);
        st.flight = None;
        st.aim = None;
        st.mouse = None;
        st.hover_tile = None;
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
        for i in 0..(d.w * d.h) {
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
        st.min_s = st.minimum_scale();
        match how {
            "keep" => {
                if let Some(t) = st.target {
                    st.cam = t;
                }
                st.target = None;
                st.clamp_own_cam();
            }
            "restore" => {
                st.cam = st.cam_mem[&d.id].0;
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
