//! The input part of `demo/src/render/mapView.ts`: pointers (drag, pinch, tap, double tap), wheel and
//! double-click zoom, hover, page visibility and the canvas' ResizeObserver.

use crate::dom::{self, doc};
use crate::map_state::{Cam, Drag, Pinch, Ptr};
use crate::map_view::{Inner, MapView};
use render::util::clamp;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Event, PointerEvent, WheelEvent};

/// `e.clientX` / `e.clientY` as the doubles they are (web-sys reads them as integers)
fn client(e: &Event) -> (f64, f64) {
    let g = |k: &str| js_sys::Reflect::get(e, &JsValue::from_str(k)).ok().and_then(|v| v.as_f64()).unwrap_or(0.0);
    (g("clientX"), g("clientY"))
}

impl Inner {
    fn local(&self, e: &Event) -> (f64, f64) {
        let r = self.canvas.get_bounding_client_rect();
        let (cx, cy) = client(e);
        (cx - r.left(), cy - r.top())
    }

    /// Inspect a chamber under the zoom anchor when the gesture reaches room scale.
    /// This is a camera action like selecting a room in the hierarchy.
    fn inspect_at(&self, px: f64, py: f64, scale: Option<f64>) -> bool {
        let mut st = self.st.borrow_mut();
        if !st.in_room() || st.cam.s >= st.fit_scale() { return false; }
        let (x, y) = st.to_world(px, py);
        let floor = st.dim().unwrap();
        let Some(ri) = floor.room_at(x, y) else { return false };
        if st.active_room == Some(ri) { return false; }
        let room = floor.rooms.as_ref().unwrap()[ri];
        let fit = (st.w / room.w as f64).min(st.hh / room.h as f64).max(1.);
        if scale.is_some_and(|s| s <= st.cam.s || s < fit.min(st.fit_scale()) - 1e-6) { return false; }
        let s = scale.unwrap_or(fit).max(fit);
        let mut cam = Cam { x: x - (px - st.w / 2.) / s, y: y - (py - st.hh / 2.) / s, s };
        st.active_room = Some(ri);
        st.min_s = st.minimum_scale();
        self.label_room(&st);
        st.clamp_cam(&mut cam);
        st.cam = cam;
        st.target = None;
        drop(st);
        self.start();
        true
    }

    pub(crate) fn zoom_at(&self, px: f64, py: f64, factor: f64, animate: bool) {
        let next = self.st.borrow().cam.s * factor;
        if factor > 1. && self.inspect_at(px, py, Some(next)) { return; }
        let mut st = self.st.borrow_mut();
        let base = match st.target {
            Some(t) if animate => t,
            _ => st.cam,
        };
        let (w, hh) = (st.w, st.hh);
        let wpt = ((px - w / 2.0) / base.s + base.x, (py - hh / 2.0) / base.s + base.y);
        let ns = clamp(base.s * factor, st.min_s, st.max_s());
        let mut tt = Cam { x: wpt.0 - (px - w / 2.0) / ns, y: wpt.1 - (py - hh / 2.0) / ns, s: ns };
        st.clamp_cam(&mut tt);
        if animate && !st.reduced {
            st.target = Some(tt);
        } else {
            st.cam = tt;
            st.target = None;
        }
        drop(st);
        self.start();
    }

    fn begin_pinch(&self) {
        let mut st = self.st.borrow_mut();
        let (a, b) = (&st.pointers[0].1, &st.pointers[1].1);
        let mut d = libm::hypot(a.x - b.x, a.y - b.y);
        if d == 0.0 || d.is_nan() {
            d = 1.0;
        }
        let wpt = st.to_world((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        st.pinch = Some(Pinch { d, s: st.cam.s, wx: wpt.0, wy: wpt.1 });
        st.drag = None;
    }

    pub(crate) fn set_hover(&self, o: Option<usize>, tile: Option<(f64, f64)>) {
        let mut st = self.st.borrow_mut();
        st.hover = o;
        st.hover_tile = tile;
        let cur = if st.drag.as_ref().is_some_and(|d| d.moved) {
            "grabbing"
        } else if o.is_some() {
            "pointer"
        } else {
            "grab"
        };
        dom::set_style(&self.canvas, "cursor", cur);
    }

    pub(crate) fn update_hover(&self) {
        let st = self.st.borrow();
        let Some((mx, my)) = st.mouse else { return };
        if st.drag.as_ref().is_some_and(|d| d.moved) || st.pinch.is_some() {
            return;
        }
        let (o, t) = (st.pick_obj(mx, my), st.pick_tile(mx, my));
        drop(st);
        self.set_hover(o, t);
    }

    fn on_down(&self, e: &PointerEvent) {
        let (x, y) = self.local(e);
        let _ = self.canvas.set_pointer_capture(e.pointer_id());
        let mut st = self.st.borrow_mut();
        set_ptr(&mut st.pointers, e.pointer_id(), Ptr { x, y, ty: e.pointer_type() });
        st.target = None;
        if st.pointers.len() == 1 {
            st.drag = Some(Drag { x, y, cx: st.cam.x, cy: st.cam.y, moved: false });
        } else if st.pointers.len() == 2 {
            drop(st);
            self.begin_pinch();
        }
    }

    fn on_move(&self, e: &PointerEvent) {
        let (x, y) = self.local(e);
        let mut st = self.st.borrow_mut();
        if e.pointer_type() == "mouse" {
            st.mouse = Some((x, y));
        }
        if !st.pointers.iter().any(|p| p.0 == e.pointer_id()) {
            drop(st);
            self.update_hover();
            return;
        }
        set_ptr(&mut st.pointers, e.pointer_id(), Ptr { x, y, ty: e.pointer_type() });
        if st.pointers.len() >= 2 {
            if let Some(pinch) = st.pinch.as_ref() {
                let (a, b) = (&st.pointers[0].1, &st.pointers[1].1);
                let mut d = libm::hypot(a.x - b.x, a.y - b.y);
                if d == 0.0 || d.is_nan() {
                    d = 1.0;
                }
                let (mx, my) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                let s = clamp(pinch.s * (d / pinch.d), st.min_s, st.max_s());
                let (wx, wy) = (pinch.wx, pinch.wy);
                drop(st);
                if self.inspect_at(mx, my, Some(s)) {
                    self.begin_pinch();
                    return;
                }
                let mut st = self.st.borrow_mut();
                st.cam.s = s;
                st.cam.x = wx - (mx - st.w / 2.0) / s;
                st.cam.y = wy - (my - st.hh / 2.0) / s;
                st.clamp_own_cam();
                drop(st);
                self.start();
                return;
            }
        }
        let cam_s = st.cam.s;
        if let Some(drag) = st.drag.as_mut() {
            let (dx, dy) = (x - drag.x, y - drag.y);
            if !drag.moved && libm::hypot(dx, dy) > 4.0 {
                drag.moved = true;
                dom::set_style(&self.canvas, "cursor", "grabbing");
            }
            if drag.moved {
                let (cx, cy) = (drag.cx - dx / cam_s, drag.cy - dy / cam_s);
                st.cam.x = cx;
                st.cam.y = cy;
                st.clamp_own_cam();
                drop(st);
                self.start();
            }
        }
    }

    fn on_up(&self, e: &PointerEvent) {
        let (x, y) = self.local(e);
        let mut st = self.st.borrow_mut();
        let had = st.pointers.iter().position(|p| p.0 == e.pointer_id()).map(|i| st.pointers.remove(i).1);
        if st.pinch.is_some() {
            if st.pointers.len() < 2 {
                st.pinch = None;
            }
            if st.pointers.len() == 1 {
                let (qx, qy) = (st.pointers[0].1.x, st.pointers[0].1.y);
                st.drag = Some(Drag { x: qx, y: qy, cx: st.cam.x, cy: st.cam.y, moved: true });
            }
            return;
        }
        if let (Some(had), true) = (had, st.drag.as_ref().is_some_and(|d| !d.moved) && e.type_() == "pointerup") {
            let (o, tile) = (st.pick_obj(x, y), st.pick_tile(x, y));
            let obj = o.and_then(|i| st.dim().map(|d| d.objects[i].clone()));
            drop(st);
            if self.inspect_at(x, y, None) {
                let mut st = self.st.borrow_mut();
                st.drag = None;
                st.last_tap.0 = 0.;
                return;
            }
            if let Some(f) = self.on_pick.clone() {
                f(obj, tile);
            }
            if had.ty != "mouse" {
                let now = pcore::env::perf_now();
                let lt = self.st.borrow().last_tap;
                if now - lt.0 < 320.0 && libm::hypot(x - lt.1, y - lt.2) < 30.0 {
                    self.zoom_at(x, y, 2.0, true);
                    self.st.borrow_mut().last_tap.0 = 0.0;
                } else {
                    self.st.borrow_mut().last_tap = (now, x, y);
                }
            }
            st = self.st.borrow_mut();
        }
        if st.pointers.is_empty() {
            st.drag = None;
        }
        dom::set_style(&self.canvas, "cursor", if st.hover.is_some() { "pointer" } else { "grab" });
    }

    fn on_leave(&self) {
        let mut st = self.st.borrow_mut();
        st.mouse = None;
        if st.drag.is_none() {
            drop(st);
            self.set_hover(None, None);
        }
    }

    fn on_wheel(&self, e: &WheelEvent) {
        e.prevent_default();
        let (x, y) = self.local(e);
        let unit = match e.delta_mode() {
            1 => 16.0,
            2 => 400.0,
            _ => 1.0,
        };
        self.st.borrow_mut().wheel_snap_after = pcore::env::perf_now() + 180.;
        self.zoom_at(x, y, libm::exp(-clamp(e.delta_y() * unit, -300.0, 300.0) * 0.0016), false);
    }
}

/// `pointers.set(id, p)` (a Map keeps the place of a key it already has)
fn set_ptr(ps: &mut Vec<(i32, Ptr)>, id: i32, p: Ptr) {
    match ps.iter_mut().find(|q| q.0 == id) {
        Some(q) => q.1 = p,
        None => ps.push((id, p)),
    }
}

/// wires the listeners of `createMapView`
pub(crate) fn attach(i: &Rc<Inner>) {
    let c = i.canvas.clone();
    let on = |ev: &str, f: fn(&Inner, &Event)| {
        let me = i.me.clone();
        dom::listen(&c, ev, move |e| {
            if let Some(i) = me.upgrade() {
                f(&i, &e);
            }
        });
    };
    on("pointerdown", |i, e| i.on_down(e.unchecked_ref()));
    on("pointermove", |i, e| i.on_move(e.unchecked_ref()));
    on("pointerup", |i, e| i.on_up(e.unchecked_ref()));
    on("pointercancel", |i, e| i.on_up(e.unchecked_ref()));
    on("pointerleave", |i, _| i.on_leave());
    let me = i.me.clone();
    dom::listen_opts(&c, "wheel", false, move |e| {
        if let Some(i) = me.upgrade() {
            i.on_wheel(e.unchecked_ref());
        }
    });
    on("dblclick", |i, e| {
        let (x, y) = i.local(e);
        i.zoom_at(x, y, 2.0, true);
    });
    let me = i.me.clone();
    dom::listen(&doc(), "visibilitychange", move |_| {
        if let Some(i) = me.upgrade() {
            if doc().hidden() {
                i.stop();
            } else {
                i.start();
            }
        }
    });
    let me = i.me.clone();
    let cb = crate::dom::held(move || {
        if let Some(i) = me.upgrade() {
            MapView(i).resize();
        }
    });
    if let Ok(ro) = web_sys::ResizeObserver::new(cb.as_ref().unchecked_ref()) {
        ro.observe(&c);
        std::mem::forget(ro);
    }
    cb.forget();
}
