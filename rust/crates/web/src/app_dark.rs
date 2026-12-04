//! Dark passages in play: a chamber that is pitch black until its light is owned
//! (`Dimension::dark`). Anyone may step into it; without the light they turn back at once and are
//! brought back out through the way they came in.
use crate::app::{esc, App};
use crate::dom;
use content::{tile, T};
use pcore::req::fmt_req;
use pcore::types::{DimPos, Dimension, MapObject, Req};
use std::collections::VecDeque;

/// How long the player stands in the dark before turning back, in ms.
const TURN_BACK_MS: f64 = 900.0;

/// How dark the floor of an unlit chamber is `steps` tiles along it from the nearest doorway: a
/// little light falls in at the mouth, and a few tiles in it is black.
fn shade(steps: u32) -> f32 {
    (0.15 + 0.25 * steps as f32).min(1.0)
}

/// How dark each tile of `d` is drawn, 0 (lit as any other) to 1 (black): the floor of every
/// chamber `unlit` says is still dark. Its walls are not: the dark is the absence of light on the
/// floor, and the masonry round it is drawn as any room's. The dark follows the floor from each way
/// in (doorways, stairs, a way out), so it fades in along the chamber's own shape.
pub(crate) fn dark_shade(d: &Dimension, unlit: &dyn Fn(usize) -> bool) -> Vec<f32> {
    let (w, n) = (d.w, d.w * d.h);
    let mut out = vec![0.0; n];
    for dr in d.dark.iter().flatten().filter(|dr| unlit(dr.room)) {
        let floor = |i: usize| d.region[i] == dr.room as i16 && d.ground[i] != T::VOID && !tile(d.ground[i]).wall;
        let mut steps = vec![u32::MAX; n];
        let mut queue = VecDeque::new();
        for o in d.objects.iter().filter(|o| o.to.is_some() && o.x >= 0.0 && o.y >= 0.0) {
            let i = o.y as usize * w + o.x as usize;
            if i < n && floor(i) && steps[i] != 0 {
                steps[i] = 0;
                queue.push_back(i);
            }
        }
        while let Some(i) = queue.pop_front() {
            let (x, y) = (i % w, i / w);
            let next = [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), (y > 0).then(|| i - w), (i + w < n).then(|| i + w)];
            for j in next.into_iter().flatten() {
                if floor(j) && steps[j] == u32::MAX {
                    steps[j] = steps[i] + 1;
                    queue.push_back(j);
                }
            }
        }
        for i in (0..n).filter(|&i| floor(i)) {
            out[i] = if steps[i] == u32::MAX { 1.0 } else { shade(steps[i]) };
        }
    }
    out
}

impl App {
    /// What lights the chamber `to` leads into, while it is still too dark to see.
    pub(crate) fn unlit_behind(&self, to: &DimPos) -> Option<Req> {
        let world = self.world();
        let dim = world.dims.iter().find(|d| d.id == to.dim)?;
        let state = self.state();
        state.unlit_at(dim, to.x, to.y).then(|| dim.dark_xy(to.x, to.y).map(|d| d.lit_by.clone())).flatten()
    }

    /// Step through `o` into `to`; into a chamber still too dark to see, turn back out of it again.
    pub(crate) fn go_through(&self, o: &MapObject, to: &DimPos) {
        let from = DimPos { dim: self.dim_id.borrow().clone(), x: o.x, y: o.y };
        let dark = self.unlit_behind(to);
        self.show_dim(&to.dim, Some((to.x, to.y, None)));
        self.map.arrive_at_door(to.x, to.y);
        let Some(lit_by) = dark else { return };
        let me = self.me.clone();
        dom::set_timeout(TURN_BACK_MS, move || {
            let Some(a) = me.upgrade() else { return };
            a.show_dim(&from.dim, Some((from.x, from.y, None)));
            a.map.arrive_at_door(from.x, from.y);
            let light = fmt_req(&lit_by, &a.world().items);
            a.info.set_inner_html(&format!(
                "<button type=\"button\" class=\"btn small close\" aria-label=\"Close\">×</button><h3>Pitch dark</h3><p>You cannot see a thing in there, so you turn back. It needs {}.</p>",
                esc(&light)
            ));
            a.info.set_hidden(false);
            if let Ok(Some(c)) = a.info.query_selector(".close") {
                let me = a.me.clone();
                dom::listen(&c, "click", move |_| {
                    if let Some(a) = me.upgrade() {
                        a.hide_info();
                    }
                });
            }
        });
    }
}
