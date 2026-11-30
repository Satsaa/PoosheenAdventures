//! The depth view over the map (the Depth button): [`render::depth`] drawn over the terrain, with a
//! scale of its levels and the height under the pointer. Built once per dimension, when first shown.

use crate::map_state::St;
use crate::map_view::Inner;
use render::depth::{depth_of, depth_rgba, ramp, Depth, LIFT_PX};
use std::rc::Rc;
use wasm_bindgen::{Clamped, JsCast};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

/// the depth image of one dimension of one world
pub(crate) struct DepthView {
    /// (the world, the dimension's index)
    key: (usize, usize),
    canvas: HtmlCanvasElement,
    data: Depth,
}

fn build(d: &pcore::types::Dimension, key: (usize, usize)) -> Option<DepthView> {
    // eight samples a tile on rooms and caves, four on the big maps
    let ppt = if d.w * d.h <= 40_000 { 8 } else { 4 };
    let data = depth_of(d, ppt);
    let rgba = depth_rgba(&data);
    let canvas: HtmlCanvasElement = crate::dom::doc().create_element("canvas").ok()?.unchecked_into();
    canvas.set_width(data.w as u32);
    canvas.set_height(data.h as u32);
    let c2: CanvasRenderingContext2d = canvas.get_context("2d").ok().flatten()?.unchecked_into();
    let img = ImageData::new_with_u8_clamped_array_and_sh(Clamped(&rgba), data.w as u32, data.h as u32).ok()?;
    c2.put_image_data(&img, 0.0, 0.0).ok()?;
    Some(DepthView { key, canvas, data })
}

impl Inner {
    pub(crate) fn draw_depth(&self, st: &mut St) {
        if !st.depth_on {
            return;
        }
        let (Some(world), Some(di)) = (st.world.clone(), st.dim) else { return };
        let key = (Rc::as_ptr(&world) as usize, di);
        if st.depth.as_ref().map(|v| v.key) != Some(key) {
            st.depth = build(&world.dims[di], key);
        }
        let Some(v) = st.depth.as_ref() else { return };
        let d = &world.dims[di];
        let (dpr, cam, w, hh, s) = (st.dpr, st.cam, st.w, st.hh, st.cam.s);
        let ctx = &self.ctx;
        ctx.save();
        let _ = ctx.set_transform(dpr * s, 0.0, 0.0, dpr * s, dpr * (w / 2.0 - cam.x * s), dpr * (hh / 2.0 - cam.y * s));
        ctx.set_image_smoothing_enabled(false);
        let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&v.canvas, 0.0, 0.0, d.w as f64, d.h as f64);
        ctx.restore();
        // the scale: the map's range of heights, in levels, and the height under the pointer
        let (lo, hi) = (v.data.lo / LIFT_PX, v.data.hi / LIFT_PX);
        let here = st.mouse.and_then(|(mx, my)| {
            let (x, y) = st.to_world(mx, my);
            v.data.at(x, y)
        });
        let (bx, by, bw, bh) = (12.0, hh - 46.0, 200.0, 10.0);
        ctx.save();
        let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
        ctx.set_fill_style_str("rgba(10,10,18,0.78)");
        ctx.fill_rect(bx - 8.0, by - 22.0, bw + 16.0, bh + 42.0);
        let steps = 50;
        for k in 0..steps {
            let c = ramp(f64::from(k) / f64::from(steps - 1));
            ctx.set_fill_style_str(&format!("rgb({},{},{})", c[0] as u8, c[1] as u8, c[2] as u8));
            ctx.fill_rect(bx + bw * f64::from(k) / f64::from(steps), by, bw / f64::from(steps) + 0.5, bh);
        }
        // a tick on every whole level
        ctx.set_fill_style_str("rgba(0,0,0,0.8)");
        let mut l = lo.ceil();
        while l <= hi {
            ctx.fill_rect(bx + bw * (l - lo) / (hi - lo) - 0.5, by, 1.0, bh);
            l += 1.0;
        }
        ctx.set_font("500 11px system-ui, sans-serif");
        ctx.set_fill_style_str("#e6e3f0");
        ctx.set_text_baseline("alphabetic");
        ctx.set_text_align("left");
        let _ = ctx.fill_text(&format!("level {lo:.1}"), bx, by + bh + 14.0);
        ctx.set_text_align("right");
        let _ = ctx.fill_text(&format!("{hi:.1}"), bx + bw, by + bh + 14.0);
        ctx.set_text_align("left");
        let label = match here {
            Some(px) => {
                let t = ((px / LIFT_PX - lo) / (hi - lo)).clamp(0.0, 1.0);
                ctx.fill_rect(bx + bw * t - 1.0, by - 3.0, 2.0, bh + 6.0);
                format!("Depth · here: level {:.2} ({px:.1} px)", px / LIFT_PX)
            }
            None => "Depth · a line on every whole level".to_string(),
        };
        let _ = ctx.fill_text(&label, bx, by - 8.0);
        ctx.restore();
    }
}
