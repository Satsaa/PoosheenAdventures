//! The public API of `demo/src/render/mapView.ts` (`setWorld`, `setDimension`, `setGraphics`, `setTime`,
//! `setState`, `setGhost`, `focus`, `fitAll`, `resize`).

use crate::dom::win;
use crate::map_state::{Cam, Fade, MapState};
use crate::map_view::MapView;
use pcore::rng::hash_str;
use content::{MoveId, Spot, MOVES};
use gen::reach::{holds, play_reach};
use pcore::types::{DimKind, MapObject, World};
use render::compose::layout;
use render::graphics::{gfx, GraphicsSettings};
use render::lights::sun_at;
use render::terrain::{set_wall_shape, WallShape};
use std::rc::Rc;

impl MapView {
    // ------------------------------------------------------------ public API
    pub fn set_world(&self, w: Rc<World>) {
        let i = &self.0;
        let prev = {
            let mut st = i.st.borrow_mut();
            let prev = st.dim().map(|d| (d.id.clone(), d.w, d.h));
            st.world = Some(w.clone());
            st.metas.clear();
            st.outlines.clear();
            st.particles.clear();
            st.fades.clear();
            st.cam_mem.retain(|id, _| w.dims.iter().any(|d| &d.id == id));
            prev
        };
        if let Some(l) = i.lit.borrow_mut().as_mut() {
            l.set_world(w.clone(), f64::from(hash_str(&w.seed)));
        }
        {
            let mut st = i.st.borrow_mut();
            st.dim = None;
            st.lay = None;
            st.hover = None;
            st.hits.clear();
        }
        let same = prev.and_then(|(id, pw, ph)| w.dims.iter().position(|d| d.id == id && d.w == pw && d.h == ph));
        let first = same.or_else(|| w.dims.iter().position(|d| d.kind == DimKind::Overworld)).or(if w.dims.is_empty() { None } else { Some(0) });
        if let Some(f) = first {
            i.show_dim(f, if same.is_some() { "keep" } else { "fit" });
        }
    }

    pub fn set_dimension(&self, id: &str) {
        let i = &self.0;
        let st = i.st.borrow();
        let Some(world) = st.world.clone() else { return };
        let Some(di) = world.dims.iter().position(|x| x.id == id) else { return };
        if st.dim == Some(di) {
            drop(st);
            i.start();
            return;
        }
        let d = &world.dims[di];
        // stacked layers share tile coordinates: keep the exact camera; otherwise restore this dimension's last camera
        let stacked_swap = st.dim().is_some_and(|c| c.stack.is_some() && d.stack.is_some() && c.w == d.w && c.h == d.h);
        let how = if stacked_swap {
            "keep"
        } else if st.cam_mem.contains_key(&d.id) {
            "restore"
        } else {
            "fit"
        };
        drop(st);
        i.show_dim(di, how);
    }

    pub fn set_graphics(&self, g: &GraphicsSettings) {
        let i = &self.0;
        let mut st = i.st.borrow_mut();
        st.g = gfx(g);
        st.gl_g = (&st.g).into();
        let gg = &st.g;
        let mut reset = false;
        if set_wall_shape(WallShape { room: gg.face_room, south: gg.face_south, north: gg.face_north, side: gg.face_side, lip: gg.wall_lip }) {
            // walls changed shape: what stands on them moves, and the terrain is composed again
            if let Some(d) = st.dim().cloned() {
                let m = &st.metas[&d.id];
                st.lay = Some(layout(&d, &m.ve, m.void_elev));
            }
            reset = true;
            st.mask_dirty = true;
        }
        let res = st.g.sprite_resolution;
        drop(st);
        if reset {
            i.render_lit_reset();
        }
        if let Some(l) = i.lit.borrow_mut().as_mut() {
            if let Err(e) = l.set_resolution(res) {
                web_sys::console::error_1(&e.into());
            }
        }
        let mut st = i.st.borrow_mut();
        st.mask_dirty = true;
        st.particles.density = st.g.particles;
        st.particles.cap = (300.0 * st.g.particles.min(1.5) + 0.5).floor() as usize;
        drop(st);
        i.start();
    }

    pub fn set_time(&self, h: f64) {
        let mut st = self.0.st.borrow_mut();
        st.sun = sun_at(h);
        drop(st);
        self.0.start();
    }

    pub fn set_state(&self, s: MapState) {
        let i = &self.0;
        let mut st = i.st.borrow_mut();
        // objects whose visibility or done look changes fade instead of popping
        if let (Some(world), false) = (st.world.clone(), st.reduced) {
            for d in &world.dims {
                for o in &d.objects {
                    let (was_shown, is_shown) = (!st.state.hidden.contains(&o.id), !s.hidden.contains(&o.id));
                    let (was_done, is_done) = (st.state.done.contains(&o.id), s.done.contains(&o.id));
                    if was_shown == is_shown && was_done == is_done {
                        continue;
                    }
                    let f = st.fades.entry(o.id.clone()).or_insert(Fade { a: if was_shown { 1.0 } else { 0.0 }, show: was_shown, prev_done: None, mix: 1.0 });
                    f.show = is_shown;
                    if was_done != is_done {
                        f.prev_done = Some(was_done);
                        f.mix = 0.0;
                    }
                }
            }
        }
        st.state = s;
        st.fog_dirty = true;
        st.mask_dirty = true;
        if !st.state.fresh.is_empty() {
            st.fresh_t0 = st.t;
        }
        drop(st);
        i.start();
    }

    pub fn set_ghost(&self, on: bool) {
        self.0.st.borrow_mut().ghost_on = on;
        self.0.start();
    }

    /// show the depth view over the map, or not
    /// (both are opaque images of the map: showing one hides an inspection view)
    pub fn set_depth(&self, on: bool) {
        let mut st = self.0.st.borrow_mut();
        st.depth_on = on;
        if on && st.inspect.is_some() {
            st.inspect = None;
            crate::map_depth::press_inspect(None);
        }
        drop(st);
        self.0.start();
    }

    /// show a native terrain inspection view (Regions or Rivers) over the map, or none
    /// (it replaces the depth view, as both are opaque images of the map)
    pub fn set_inspect(&self, view: Option<pterrain::art::View>) {
        let mut st = self.0.st.borrow_mut();
        st.inspect = view;
        if view.is_some() {
            st.depth_on = false;
        }
        drop(st);
        crate::map_depth::press_inspect(view);
        self.0.start();
    }

    /// the inspection view shown, if any
    pub fn inspect(&self) -> Option<pterrain::art::View> {
        self.0.st.borrow().inspect
    }

    pub fn focus(&self, x: f64, y: f64, zoom: Option<f64>) {
        let i = &self.0;
        let mut st = i.st.borrow_mut();
        if st.dim.is_none() {
            return;
        }
        if let Some(room) = st.dim().and_then(|d| d.room_at(x, y)) {
            st.active_room = Some(room);
            st.min_s = st.minimum_scale();
            i.label_room(&st);
        }
        let minimum = if st.in_room() { st.fit_scale() } else { 32. };
        let mut tt = Cam { x: x + 0.5, y: y + 0.5 - st.tile_elev_y(x, y), s: zoom.unwrap_or_else(|| st.cam.s.max(minimum)) };
        st.clamp_cam(&mut tt);
        if st.reduced || st.in_room() {
            st.cam = tt;
            st.target = None;
        } else {
            st.target = Some(tt);
        }
        drop(st);
        i.start();
    }

    /// The first move of the registry the player could aim on foot from `from`, if any.
    pub(crate) fn move_on_foot(&self, from: (f64, f64)) -> Option<MoveId> {
        let st = self.0.st.borrow();
        let d = st.dim()?;
        MOVES.iter().find(|mv| mv.from == Spot::Floor && !play_reach(d, mv, from).is_empty()).map(|mv| mv.id)
    }

    /// Where the player stands (the end of their last move, else the start), if a move landing on
    /// `o` can take them there from it: that move and that place.
    pub(crate) fn player_move_into(&self, o: &MapObject) -> Option<(MoveId, (f64, f64))> {
        use crate::map_state::Travel;
        let st = self.0.st.borrow();
        let d = st.dim()?;
        let from = match st.flight.as_ref() {
            // inside an anchor: the player has to come out first
            Some(flight) if matches!(flight.travel, Travel::Aimed(m) if m.def().lands != Spot::Floor) => return None,
            Some(flight) => flight.to,
            None => d.objects.iter().find(|o| o.kind == pcore::types::ObjKind::Start).map(|o| (o.x, o.y))?,
        };
        let target = o.y as usize * d.w + o.x as usize;
        MOVES.iter().find(|mv| holds(o, mv.lands) && play_reach(d, mv, from).contains(&target)).map(|mv| (mv.id, from))
    }

    pub(crate) fn aim(&self, from: (f64, f64), mv: MoveId) {
        use crate::map_state::{Aim, Travel};
        let mut st = self.0.st.borrow_mut();
        let Some(d) = st.dim() else { return };
        let targets = play_reach(d, mv.def(), from);
        // a move from an anchor keeps the flight that just landed the player in it
        let start = mv.def().from;
        if start != Spot::Floor && !st.flight.as_ref().is_some_and(|f| matches!(f.travel, Travel::Aimed(m) if m.def().lands == start) && f.to == from) {
            st.flight = None;
        }
        st.aim = Some(Aim { from, mv, targets });
        drop(st);
        self.0.start();
    }

    pub(crate) fn cancel_aim(&self, mv: Option<MoveId>) -> bool {
        let mut st = self.0.st.borrow_mut();
        if st.aim.as_ref().is_some_and(|aim| mv.is_none() || mv == Some(aim.mv)) {
            st.aim = None;
            return true;
        }
        false
    }

    pub(crate) fn land_at(&self, tile: Option<(f64, f64)>) -> Option<crate::map_state::AimPick> {
        use crate::map_state::{AimPick, PlayerFlight, Travel};
        let mut st = self.0.st.borrow_mut();
        let aim = st.aim.as_ref()?;
        let d = st.dim()?;
        let Some(to) = tile else { return Some(AimPick::Miss) };
        if !aim.targets.contains(&(to.1 as usize * d.w + to.0 as usize)) { return Some(AimPick::Miss); }
        // not while still being pulled into the anchor this move starts from
        let start = aim.mv.def().from;
        if start != Spot::Floor && !st.reduced && st.g.animation && st.flight.as_ref().is_some_and(|f| {
            matches!(f.travel, Travel::Aimed(m) if m.def().lands == start && st.t - f.start < m.def().flight.secs) && f.to == aim.from
        }) {
            return Some(AimPick::Miss);
        }
        let picked = match aim.mv.def().lands {
            Spot::Floor => AimPick::Landed,
            spot => AimPick::Entered(d.objects.iter().find(|o| holds(o, spot) && (o.x, o.y) == to)?.clone()),
        };
        st.flight = Some(PlayerFlight { from: aim.from, to, travel: Travel::Aimed(aim.mv), start: st.t });
        st.aim = None;
        drop(st);
        self.focus(to.0, to.1, None);
        Some(picked)
    }

    pub(crate) fn descend_waterfall(&self, from: (f64, f64), to: (f64, f64)) {
        use crate::map_state::{PlayerFlight, Travel};
        let mut st = self.0.st.borrow_mut();
        let Some(d) = st.dim() else { return };
        let mut path = vec![from];
        let mut at = from;
        let flow = d.flow.as_ref();
        // Follow the same drainage links as the gate generator, including sideways steps.
        // Old or incomplete flow data can still use the recorded landing.
        while at != to && path.len() < d.w * d.h {
            let i = at.1 as usize * d.w + at.0 as usize;
            at = match flow.and_then(|f| f.get(i)) {
                Some(1) if at.1 >= 1.0 => (at.0, at.1 - 1.0),
                Some(2) if at.0 + 1.0 < d.w as f64 => (at.0 + 1.0, at.1),
                Some(3) if at.1 + 1.0 < d.h as f64 => (at.0, at.1 + 1.0),
                Some(4) if at.0 >= 1.0 => (at.0 - 1.0, at.1),
                _ => break,
            };
            path.push(at);
        }
        if path.last() != Some(&to) { path = vec![from, to]; }
        st.aim = None;
        st.flight = Some(PlayerFlight { from, to, travel: Travel::Waterfall(path), start: st.t });
        drop(st);
        self.focus(to.0, to.1, None);
    }

    pub(crate) fn arrive_at_door(&self, x: f64, y: f64) {
        use crate::map_state::{PlayerFlight, Travel};
        use pcore::types::Dir;
        let mut st = self.0.st.borrow_mut();
        let Some(d) = st.dim().filter(|d| d.is_room_floor()) else { return };
        let Some(dir) = d.objects.iter().find(|o| o.x == x && o.y == y && o.to.is_some()).and_then(|o| o.dir) else { return };
        let (dx, dy) = match dir { Dir::W => (1., 0.), Dir::E => (-1., 0.), Dir::N => (0., 1.), Dir::S => (0., -1.) };
        let to = (x + dx, y + dy);
        st.flight = Some(PlayerFlight { from: (x, y), to, travel: Travel::Door, start: st.t });
        drop(st);
        self.focus(to.0, to.1, None);
    }

    pub fn fit_all(&self) {
        let i = &self.0;
        let mut st = i.st.borrow_mut();
        let (x0, x1, y0, y1) = st.world_bounds();
        let tt = Cam { x: (x0 + x1) / 2.0, y: (y0 + y1) / 2.0, s: st.fit_scale() };
        if st.reduced {
            st.cam = tt;
            st.target = None;
        } else {
            st.target = Some(tt);
        }
        drop(st);
        i.start();
    }

    pub fn resize(&self) {
        let i = &self.0;
        let rect = i.canvas.get_bounding_client_rect();
        let or = |a: f64, b: f64| if a == 0.0 || a.is_nan() { b } else { a };
        let nw = (or(or(rect.width(), f64::from(i.canvas.client_width())), 300.0) + 0.5).floor().max(1.0);
        let nh = (or(or(rect.height(), f64::from(i.canvas.client_height())), 150.0) + 0.5).floor().max(1.0);
        let nd = or(win().device_pixel_ratio(), 1.0).min(3.0);
        {
            let mut st = i.st.borrow_mut();
            let was_fit = st.dim.is_some() && (st.cam.s - st.fit_scale()).abs() < 1e-3;
            st.w = nw;
            st.hh = nh;
            st.dpr = nd;
            i.canvas.set_width((st.w * st.dpr + 0.5).floor() as u32);
            i.canvas.set_height((st.hh * st.dpr + 0.5).floor() as u32);
            drop(st);
            i.sync_gl_canvas();
            let mut st = i.st.borrow_mut();
            if st.dim.is_some() {
                st.min_s = st.minimum_scale();
                if was_fit {
                    let (x0, x1, y0, y1) = st.world_bounds();
                    st.cam.x = (x0 + x1) / 2.0;
                    st.cam.y = (y0 + y1) / 2.0;
                    st.cam.s = st.fit_scale();
                }
                st.clamp_own_cam();
            }
        }
        i.start();
    }

    /// `litStats`-like numbers for the console handle: (lights, sprites) of the renderer, if any
    pub fn lit_ready(&self) -> bool {
        self.0.lit.borrow().is_some()
    }

    /// Queued sprites/characters and visible detail still missing, plus the number of cached chunks.
    pub fn bake_pending(&self) -> Option<(usize, usize, usize, usize)> {
        self.0.lit.try_borrow().ok()?.as_ref().map(|l| {
            let (s, c) = l.src.pending();
            (s, c, l.stats.pending_chunks, l.stats.chunks_live)
        })
    }
}

#[cfg(test)]
mod flower_tests {
    use super::*;
    use content::T;
    use gen::tile_util::{map_obj, new_dim};
    use pcore::types::{DimKind, ObjKind};

    #[test]
    fn grapple_terminates_in_a_flower_in_a_straight_line_and_the_next_launch_uses_flower_range() {
        let mut d = new_dim("test", "test", DimKind::Underworld, 8, 3, 1, 1, None);
        d.ground.fill(T::FLOATSTONE);
        d.region.fill(0);
        d.zone.fill(0);
        d.solid.fill(0);
        let mut flower = map_obj("flower", ObjKind::Entrance, 5, 1, "Launch flower");
        flower.style = Some("launch-flower".into());
        d.objects.push(flower);
        let hookshot = MoveId::Hookshot.def();
        let from = (0.0, 1.0);
        let flower_tile = d.w + 5;
        assert_eq!(play_reach(&d, hookshot, from), [flower_tile]);
        // cardinal rays only: one row up or down is out of line, a column through it is in line
        assert!(play_reach(&d, hookshot, (1.0, 0.0)).is_empty() && play_reach(&d, hookshot, (1.0, 2.0)).is_empty());
        assert_eq!(play_reach(&d, hookshot, (5.0, 0.0)), [flower_tile]);
        let landings = play_reach(&d, MoveId::LaunchFlower.def(), (5.0, 1.0));
        assert!(landings.contains(&(d.w + 1)));
        assert!(!landings.contains(&d.w));
        // a launch starts only inside the flower
        assert!(play_reach(&d, MoveId::LaunchFlower.def(), (4.0, 1.0)).is_empty());
        d.gate_tiles = Some(vec![d.w + 2]);
        assert!(play_reach(&d, hookshot, from).is_empty());
        // logic zones do not stop a move: the generator makes the logic agree with the map instead
        d.gate_tiles = None;
        d.zone[flower_tile] = 1;
        assert_eq!(play_reach(&d, hookshot, from), [flower_tile]);
    }
}
