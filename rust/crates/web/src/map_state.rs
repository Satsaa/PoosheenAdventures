//! The map view's state (part of `demo/src/render/mapView.ts`): the shown dimension, camera, fog,
//! fades, graphics settings, and the geometry helpers over them. The view and its API are in
//! `map_view.rs` and `map_api.rs`.

use canon::{F32a, I32a};
use indexmap::IndexSet;
use pcore::rng::hash_str;
use pcore::types::{Dimension, MapObject, World};
use render::compose::Layout;
use render::graphics::Gfx;
use render::lights::Sun;
use render::particles::Particles;
use render::terrain::{build_dim_render, build_outline, DimRender};
use render::util::clamp;
use std::collections::HashMap;
use std::rc::Rc;
use web_sys::{HtmlCanvasElement, Path2d};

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
    pub reachable: Option<IndexSet<String>>,
    /// zones that became reachable in the current step: give them a brief highlight pulse
    pub fresh: IndexSet<String>,
    /// object ids to not draw at all (e.g. NPC stages that are not active)
    pub hidden: IndexSet<String>,
    /// object ids drawn in their "done" look
    pub done: IndexSet<String>,
    /// dark chambers (dimension, room) whose light is not owned: drawn pitch black
    pub unlit: IndexSet<(String, usize)>,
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

pub(crate) enum AimPick {
    Miss,
    Landed,
    Entered(MapObject),
}

#[derive(PartialEq)]
pub(crate) enum Travel {
    Door,
    /// a move of the registry (`content::moves`)
    Aimed(content::MoveId),
    Waterfall(Vec<(f64, f64)>),
}

pub(crate) struct PlayerFlight {
    pub travel: Travel,
    pub from: (f64, f64),
    pub to: (f64, f64),
    pub start: f64,
}

pub(crate) struct Aim {
    pub from: (f64, f64),
    pub mv: content::MoveId,
    pub targets: Vec<usize>,
}

pub(crate) struct St {
    pub aim: Option<Aim>,
    pub flight: Option<PlayerFlight>,
    pub world: Option<Rc<World>>,
    /// index of the current dimension in `world.dims`
    pub dim: Option<usize>,
    pub metas: HashMap<String, Meta>,
    pub outlines: HashMap<String, Option<Path2d>>,
    pub active_room: Option<usize>,
    /// last camera of each dimension (restored when coming back from an interior)
    pub cam_mem: HashMap<String, (Cam, Option<usize>)>,
    pub lay: Option<Layout>,
    pub ghost_on: bool,
    /// the depth view is shown (the Depth button), and its image of the current dimension
    pub depth_on: bool,
    pub depth: Option<crate::map_depth::DepthView>,
    /// the inspection view shown over native terrain (the Regions and Rivers buttons), if any
    pub inspect: Option<pterrain::art::View>,
    /// the current dimension's native terrain and its inspection images
    pub native: Option<crate::map_depth::Native>,
    pub state: MapState,
    pub fog_dirty: bool,
    pub zone_fog: Option<Vec<u8>>,
    pub region_size: Option<Vec<i32>>,
    pub fresh_t0: f64,
    /// the dimension's objects (indices), sorted by y then x
    pub sorted_objs: Vec<usize>,
    pub fades: HashMap<String, Fade>,
    pub g: Gfx,
    /// `g` as the renderer takes it
    pub gl_g: gl::frame::Gfx,
    pub sun: Sun,
    pub gl_failed: bool,
    pub gl_canvas: Option<HtmlCanvasElement>,
    pub mask_dirty: bool,
    pub w: f64,
    pub hh: f64,
    pub dpr: f64,
    pub cam: Cam,
    pub target: Option<Cam>,
    pub min_s: f64,
    pub wheel_snap_after: f64,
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
        if let Some(r) = self.room_bounds() {
            return (r.x as f64, (r.x + r.w) as f64, r.y as f64, (r.y + r.h) as f64);
        }
        (0.0, d.w as f64, -lay.top / 16.0 + 0.4, d.h as f64 + (self.max_lift_t() - self.void_lift_t()) * 0.6 + 0.2)
    }
    pub fn fit_scale(&self) -> f64 {
        let (x0, x1, y0, y1) = self.world_bounds();
        let pad = if self.in_room() { 0.0 } else { 24.0 };
        ((self.w - pad * 2.0) / (x1 - x0)).min((self.hh - pad * 2.0) / (y1 - y0)).max(1.0)
    }
    pub fn in_room(&self) -> bool {
        self.active_room.is_some()
    }
    pub fn room_bounds(&self) -> Option<&pcore::types::RoomBounds> {
        self.dim()?.rooms.as_ref()?.get(self.active_room?)
    }
    fn hidden_by_room(&self, x: f64, y: f64) -> bool {
        self.room_bounds().is_some_and(|r| !r.contains(x, y) && self.floor_reveal(self.cam.s) == 0.)
    }
    pub fn minimum_scale(&self) -> f64 {
        let room_min = self.fit_scale() * 0.3;
        if !self.in_room() { return room_min; }
        let floor = self.dim().unwrap();
        room_min.min(0.9 * (self.w / floor.w as f64).min(self.hh / floor.h as f64))
    }
    /// Ease from the chamber bounds to free floor inspection over the first part of a pullback.
    pub fn floor_reveal(&self, scale: f64) -> f64 {
        let t = ((1. - scale / self.fit_scale()) / 0.20).clamp(0., 1.);
        t * t * (3. - 2. * t)
    }
    pub fn max_s(&self) -> f64 {
        if self.in_room() { MAX_ZOOM.max(self.fit_scale() * 2.) } else { MAX_ZOOM.max(self.min_s * 1.5) }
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
        if self.in_room() {
            let reveal = self.floor_reveal(c.s);
            let floor = self.dim().unwrap();
            c.x = room_axis(c.x, x0, x1, hw, 0., floor.w as f64, reveal);
            c.y = room_axis(c.y, y0, y1, hh, 0., floor.h as f64, reveal);
            return;
        }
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

    pub fn pick_tile(&self, px: f64, py: f64) -> Option<(f64, f64)> {
        let d = self.dim()?;
        self.lay.as_ref()?;
        let (wx, wy) = self.to_world(px, py);
        let (x, y) = (wx.floor(), wy.floor());
        if self.hidden_by_room(x, y) || x < 0.0 || y < 0.0 || x >= d.w as f64 || y >= d.h as f64 {
            return None;
        }
        (d.ground[y as usize * d.w + x as usize] != content::T::VOID).then_some((x, y))
    }

    pub fn pick_obj(&self, px: f64, py: f64) -> Option<usize> {
        let mut best: Option<&Hit> = None;
        let mut bd = f64::INFINITY;
        let dim = self.dim()?;
        let (wx, wy) = self.to_world(px, py);
        if self.hidden_by_room(wx, wy) { return None; }
        for h in &self.hits {
            let o = &dim.objects[h.o];
            if self.hidden_by_room(o.x, o.y) { continue; }
            let d = libm::hypot(px - h.x, py - h.y);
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
        if self.state.reachable.is_none() || o.x < 0.0 || o.y < 0.0 || o.x >= d.w as f64 || o.y >= d.h as f64 {
            return false;
        }
        let Some(m) = self.metas.get(&d.id) else { return false };
        let z = m.owner[(o.y * d.w as f64 + o.x) as usize];
        self.is_fogged_zone(z)
    }
    pub fn refresh_fog(&mut self) {
        self.fog_dirty = false;
        let (Some(d), Some(r)) = (self.dim(), self.state.reachable.as_ref()) else {
            self.zone_fog = None;
            return;
        };
        let f = d.zone_loc.iter().map(|z| if r.contains(z) { 0 } else { 1 }).collect();
        self.zone_fog = Some(f);
    }

    pub fn outline_for(&mut self, di: usize) -> Option<Path2d> {
        let world = self.world.clone()?;
        let d = &world.dims[di];
        let stack = d.stack?;
        if stack >= 0 {
            return None;
        }
        if !self.outlines.contains_key(&d.id) {
            let above = world.dims.iter().find(|x| x.stack == Some(stack + 1)).or_else(|| world.dims.iter().find(|x| x.stack == Some(0)));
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
            let seed = f64::from(hash_str(&format!("{}:{}", self.world.as_ref().unwrap().seed, d.id)));
            self.metas.insert(d.id.clone(), Meta::of(build_dim_render(d, seed)));
        }
    }

    /// internal-resolution divisor under integer zoom (device px per internal px)
    pub fn int_div(&self) -> f64 {
        let by_px = (((self.w * self.dpr * self.hh * self.dpr) / (self.g.max_pixels * 1e6)).sqrt() - 1e-6).ceil();
        by_px.max(1.0).max((1.0 / self.g.render_scale + 0.5).floor())
    }
    /// integer zoom: whole device pixels (and whole internal pixels) per source pixel once >= 1
    pub fn snap_scale(&self, sc: f64) -> f64 {
        if !self.g.integer_zoom || (self.in_room() && sc <= self.fit_scale()) {
            return sc;
        }
        let n = (sc * self.dpr) / 16.0;
        if n < 1.0 {
            return sc;
        }
        let m = self.int_div();
        let n2 = m.max((n / m + 0.5).floor() * m);
        let floor = if self.in_room() { self.fit_scale() } else { self.min_s };
        clamp((n2 * 16.0) / self.dpr, floor, self.max_s().max((m * 16.0) / self.dpr))
    }
}

/// Show the player as centrally as the room edges allow. Letterbox the shorter axis.
fn room_axis(at: f64, start: f64, end: f64, half_view: f64, floor_start: f64, floor_end: f64, reveal: f64) -> f64 {
    let centre = (start + end) / 2.;
    let locked_start = (start + half_view).min(centre);
    let locked_end = (end - half_view).max(centre);
    let left = locked_start + (floor_start - half_view * 0.5 - locked_start) * reveal;
    let right = locked_end + (floor_end + half_view * 0.5 - locked_end) * reveal;
    at.clamp(left, right)
}

#[cfg(test)]
mod room_camera {
    use super::*;

    #[test]
    fn pan_bounds_open_continuously_from_room_to_floor() {
        let camera = |at, half_view, reveal| room_axis(at, 0., 12., half_view, -16., 40., reveal);
        assert_eq!(camera(-100., 3., 0.), 3.);
        assert_eq!(camera(100., 3., 0.), 9.);
        assert_eq!(camera(7., 3., 0.), 7.);
        assert_eq!(camera(1., 9., 0.), 6.);
        assert_eq!(camera(-100., 10., 1.), -21.);
        assert_eq!(camera(100., 10., 1.), 45.);
        assert_eq!(camera(-100., 10., 0.5), -7.5);
    }
}
