//! Floor inspection uses the original chamber positions. Only the active room
//! needs a live scene. Other chambers reuse the terrain renderer's overview art.
use crate::map_depth::canvas_of;
use crate::map_state::St;
use gl::engine::EngineSources;
use gl::sources::FrameSources;
use pcore::types::{Dimension, World};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

#[derive(Default)]
pub(crate) struct FloorPlan {
    rooms: Vec<Chamber>,
    pub bounds: (f64, f64, f64, f64),
}

struct Chamber {
    dim: usize,
    x: f64,
    y: f64,
    image: Option<HtmlCanvasElement>,
}

impl FloorPlan {
    pub fn for_room(world: &World, active: &Dimension) -> Self {
        let mut plan = Self {
            bounds: (0., active.w as f64, 0., active.h as f64),
            ..Default::default()
        };
        let Some(origin) = &active.room_origin else {
            return plan;
        };
        for (di, d) in world.dims.iter().enumerate() {
            if d.group != active.group || d.floor != active.floor || d.id == active.id {
                continue;
            }
            let Some(p) = &d.room_origin else { continue };
            let (x, y) = (p.x - origin.x, p.y - origin.y);
            plan.bounds.0 = plan.bounds.0.min(x);
            plan.bounds.1 = plan.bounds.1.max(x + d.w as f64);
            plan.bounds.2 = plan.bounds.2.min(y);
            plan.bounds.3 = plan.bounds.3.max(y + d.h as f64);
            plan.rooms.push(Chamber {
                dim: di,
                x,
                y,
                image: None,
            });
        }
        plan
    }

    pub fn room_at(&self, world: &World, x: f64, y: f64) -> Option<(usize, f64, f64)> {
        self.rooms.iter().find_map(|r| {
            let d = &world.dims[r.dim];
            let (x, y) = (x - r.x, y - r.y);
            (x >= 0. && y >= 0. && x < d.w as f64 && y < d.h as f64).then(|| (r.dim, x, y))
        })
    }
}

fn thumbnail(src: &mut EngineSources, d: &Dimension, seed: f64) -> Option<HtmlCanvasElement> {
    let terrain = render::terrain::compute_ve(d);
    let lay = render::compose::layout(d, &terrain.ve, terrain.void_elev);
    let lift = lay
        .lift_px
        .iter()
        .map(|&px| f32::from(px) / 16.)
        .collect::<Vec<_>>();
    let image = src.build_overview(
        d,
        &lift,
        0.,
        0.,
        8.,
        true,
        seed,
        &lay,
        render::terrain_art::BLEND_BOTH,
    );
    canvas_of(&image.alb, image.w as usize, image.h as usize)
}

pub(crate) fn draw(
    ctx: &CanvasRenderingContext2d,
    st: &mut St,
    world: &World,
    src: &mut EngineSources,
) {
    if !st.in_room() {
        return;
    }
    let reveal = st.floor_reveal(st.cam.s);
    if reveal == 0. {
        return;
    }
    let scale = st.cam.s;
    let (left, top) = (st.sx(0.), st.sy(0.));
    let seed = f64::from(pcore::rng::hash_str(&world.seed));
    ctx.save();
    ctx.set_global_alpha(reveal);
    ctx.set_image_smoothing_enabled(false);
    for r in &mut st.floor_plan.rooms {
        let d = &world.dims[r.dim];
        let (x, y) = (left + r.x * scale, top + r.y * scale);
        let (w, h) = (d.w as f64 * scale, d.h as f64 * scale);
        if x + w <= 0. || y + h <= 0. || x >= st.w || y >= st.hh {
            continue;
        }
        if r.image.is_none() {
            r.image = thumbnail(src, d, seed);
        }
        if let Some(img) = &r.image {
            let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(img, x, y, w, h);
        }
    }
    ctx.restore();
}
