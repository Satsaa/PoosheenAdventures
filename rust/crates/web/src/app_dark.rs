//! Dark passages in play: a chamber that is pitch black until its light is owned
//! (`Dimension::dark`). Anyone may step into it; without the light they turn back at once and are
//! brought back out through the way they came in.
use crate::app::{esc, App};
use crate::dom;
use pcore::req::fmt_req;
use pcore::types::{DimPos, MapObject, Req};

/// How long the player stands in the dark before turning back, in ms.
const TURN_BACK_MS: f64 = 900.0;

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
