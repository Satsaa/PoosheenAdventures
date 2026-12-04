//! `render(f)`, its first half: the view, the chunks it needs, the screen G-buffer and the standing
//! sprites. The second half (shadows, light, bloom, composite) is in `passes`.

use super::{depth_of, prog, ChunkKey, Counts, LitRenderer, CHUNK_BUDGET, MAX_VISIBLE_CHUNKS, TILE_PX};
use crate::frame::LitFrame;
use crate::sources::{stand_of, DimView, Frame, FrameSources, InstBuf, Layout, Mood, ObjView, Sun, TileRect};
use bake::creatures::{ClipName, Dir as Facing};
use pcore::env::perf_now;
use pcore::types::{Dir, GateKind, ObjKind};
use render::graphics::{Outline, PixelSnap, Shadows};
use render::util::Rgb;
use std::collections::HashSet;
use std::rc::Rc;
use web_sys::WebGl2RenderingContext as Gl;

/// What the first half of a frame worked out, for the passes after it.
pub(super) struct View<'f> {
    pub d_id: String,
    pub gd_id: Option<String>,
    pub lay: Rc<Layout>,
    pub mood: Rc<Mood>,
    pub rs: f64,
    pub ow: f64,
    pub oh: f64,
    pub tex_s: f64,
    pub up: f64,
    pub iw: f64,
    pub ih: f64,
    pub bd: f64,
    pub s: f64,
    pub k: f64,
    pub off_x_out: f64,
    pub off_y_out: f64,
    pub off_x: f64,
    pub off_y: f64,
    pub sun: Option<&'f Sun>,
    pub vx0: f64,
    pub vx1: f64,
    pub vy0: f64,
    pub vy1: f64,
    pub visible: Vec<ChunkKey>,
    pub wx0: f64,
    pub wx1: f64,
    pub wy0: f64,
    pub wy1: f64,
    pub sdir: Rgb,
    pub depth: f64,
    pub cr: TileRect,
    pub receiver_pad: f64,
    pub shadow_reach: f64,
    pub cast_r: f64,
    pub shadows_on: bool,
    pub night: f64,
}

/// `ok(v)`: outline strength of a setting
fn ok(v: Outline) -> f64 {
    match v {
        Outline::Off => 0.0,
        Outline::Subtle => 0.35,
        Outline::Strong => 0.6,
    }
}

impl<S: FrameSources> LitRenderer<S> {
    pub fn render(&mut self, f: &LitFrame<S::Dim, S::Obj>) -> Result<(), String> {
        self.poll();
        if self.lost() {
            return Ok(());
        }
        let g = f.gfx;
        self.outline_k = [ok(g.outline_creatures), ok(g.outline_objects), ok(g.outline_props)];
        let rs = f.rs_fix.unwrap_or_else(|| {
            (f.dpr * g.render_scale).min(((g.max_pixels * 1e6) / (f.css_w * f.css_h).max(1.0)).sqrt()).min(2.0 * g.render_scale).max(0.2)
        });
        // the canvas: output pixels
        let ow = self.max_tex.min((f.css_w * rs + 0.5).floor()).max(1.0);
        let oh = self.max_tex.min((f.css_h * rs + 0.5).floor()).max(1.0);
        if self.canvas.width() as f64 != ow || self.canvas.height() as f64 != oh {
            self.canvas.set_width(ow as u32);
            self.canvas.set_height(oh as u32);
        }
        // Everything is shaded per texel: while a texel of the world is larger than an output pixel, the
        // G-buffer, the light, shadows and bloom are all one pixel per texel (`up` output pixels each), and
        // only the final composite scales that up to the canvas, nearest texel, with the camera's part of a
        // texel applied there so panning stays smooth. Zoomed out, a texel is smaller than a pixel and
        // the frame is drawn at output size.
        let tex_s = self.tex_s;
        let k_out = (f.cam.s * rs) / TILE_PX;
        let up = if k_out > tex_s { k_out / tex_s } else { 1.0 };
        let iw = if up > 1.0 { self.max_tex.min((ow / up).ceil() + 1.0) } else { ow };
        let ih = if up > 1.0 { self.max_tex.min((oh / up).ceil() + 1.0) } else { oh };
        // bloom: a quarter of the canvas's resolution, as it always was, whatever the frame's (a frame of
        // one pixel per texel is already `up` canvas pixels a pixel): the glow keeps its size on screen
        let bd = (4.0 / up + 0.5).floor().clamp(1.0, 4.0);
        self.ensure_targets(iw, ih, bd)?;
        if let Some(b) = g.terrain_blend {
            self.set_terrain_blend(render::terrain_art::blend_of(b));
        }
        let d_id = self.prepare(f.dim, f.meta);
        let gd_id = f.ghost.map(|(gdim, gmeta)| self.prepare(gdim, gmeta));
        let now = perf_now();
        self.dims.get_mut(&d_id).expect("prepared").last_use = now;
        if let Some(id) = &gd_id {
            self.dims.get_mut(id).expect("prepared").last_use = now;
        }
        // bound per-dimension memory between frames: keep the 6 most recently used, never the ones drawn now
        if self.dims.len() > 6 {
            let mut keep: Vec<String> = vec![d_id.clone()];
            if let Some(id) = &gd_id {
                if !keep.contains(id) {
                    keep.push(id.clone());
                }
            }
            let mut by_use: Vec<(&String, f64)> = self.dims.iter().map(|(k, d)| (k, d.last_use)).collect();
            by_use.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (id, _) in by_use {
                if keep.len() >= 6 {
                    break;
                }
                if !keep.contains(id) {
                    keep.push(id.clone());
                }
            }
            let keep: HashSet<String> = keep.into_iter().collect();
            self.free_dims(Some(&keep));
        }
        let d = self.dims.get(&d_id).expect("prepared");
        let (lay, mood) = (d.lay.clone(), d.mood.clone());
        let (d_cols, d_rows) = (d.cols, d.rows);
        let s = f.cam.s;
        let k = k_out / up;
        // pixel-snapped camera: move in whole source pixels so sprites never shimmer
        // camera snapping: 'world' = whole source pixels, 'screen' = whole device (internal) pixels, 'none' = sub-pixel
        let world = g.pixel_snap == PixelSnap::World && k_out >= 1.0;
        let cam_x = if world { (f.cam.x * TILE_PX + 0.5).floor() / TILE_PX } else { f.cam.x };
        let cam_y = if world { (f.cam.y * TILE_PX + 0.5).floor() / TILE_PX } else { f.cam.y };
        let rnd = |v: f64| if g.pixel_snap == PixelSnap::None { v } else { (v + 0.5).floor() };
        // world px 0 on the canvas (output px), and in the frame (whole frame px: texels line up with them)
        let off_x_out = rnd((f.css_w / 2.0 - cam_x * s) * rs);
        let off_y_out = rnd((f.css_h / 2.0 - cam_y * s) * rs - lay.top * k_out);
        let off_x = if up > 1.0 { (off_x_out / up).ceil() } else { off_x_out };
        let off_y = if up > 1.0 { (off_y_out / up).ceil() } else { off_y_out };
        let s0 = g.detail_distance;
        let s1 = g.detail_distance + g.detail_fade.max(0.01);
        let sun = if mood.outdoor { f.sun } else { None };

        // ---- which chunks this frame needs; compose a few, evict only what this frame does not use
        let (vx0, vx1, vy0, vy1) = (-off_x / k, (iw - off_x) / k, -off_y / k, (ih - off_y) / k); // dim px
        let cpx = self.cpx;
        let cx0 = (vx0 / cpx).floor().max(0.0);
        let cx1 = (d_cols - 1.0).min((vx1 / cpx).floor());
        let cy0 = (vy0 / cpx).floor().max(0.0);
        let cy1 = (d_rows - 1.0).min((vy1 / cpx).floor());
        let n_vis = (cx1 - cx0 + 1.0).max(0.0) * (cy1 - cy0 + 1.0).max(0.0);
        let mut fade = if s <= s0 {
            0.0
        } else if s >= s1 {
            1.0
        } else {
            (s - s0) / (s1 - s0)
        };
        if !g.dither {
            fade = if s >= s0 { 1.0 } else { 0.0 };
        }
        if n_vis > MAX_VISIBLE_CHUNKS {
            fade = 0.0;
        }
        // Visible receivers and the off-screen chunks whose terrain can shade them.
        let wx0 = (vx0 / TILE_PX).floor() - 1.0;
        let wx1 = (vx1 / TILE_PX).ceil() + 1.0;
        let wy0 = ((vy0 - lay.top) / TILE_PX).floor() - 1.0;
        let wy1 = ((vy1 - lay.top + lay.max_lift_px) / TILE_PX).ceil() + 3.0;
        // caster region (world tiles): the view plus the reach of shadows toward the sun
        let sdir = sun.map_or(mood.key_dir, |sn| sn.dir);
        let tan_e = (sdir[2] / libm::hypot(sdir[0], sdir[1]).max(1e-3)).max(0.12);
        // how many tiles of height a tile of ground lift counts as for light, on this layer
        let depth = depth_of(g, f.dim.kind());
        // how far shadows reach: the tallest ground in view (scaled) with a tree on it
        let shadow_reach = ((lay.max_lift_px / TILE_PX * depth + 3.4) / tan_e + 1.0).min(32.0);
        let receiver_pad = d.art.as_ref().map_or(2.0, |a| a.receiver_pad);
        let ux = sdir[0] / libm::hypot(sdir[0], sdir[1]).max(1e-3);
        let uy = sdir[1] / libm::hypot(sdir[0], sdir[1]).max(1e-3);
        let mut cr = TileRect {
            x0: (wx0 + (ux * shadow_reach).min(0.0)).floor() - receiver_pad,
            x1: (wx1 + (ux * shadow_reach).max(0.0)).ceil() + receiver_pad,
            y0: (wy0 + (uy * shadow_reach).min(0.0)).floor() - receiver_pad,
            y1: (wy1 + (uy * shadow_reach).max(0.0)).ceil() + receiver_pad,
        };
        let mut visible: Vec<ChunkKey> = vec![];
        let mut missing: Vec<(f64, f64, f64)> = vec![];
        if fade > 0.0 {
            let d = self.dims.get_mut(&d_id).expect("prepared");
            let cast_chunks = g.terrain_shadows || g.shadows != Shadows::Off;
            let (draw_x0, draw_x1, draw_y0, draw_y1) = if cast_chunks {
                ((cr.x0 * TILE_PX / cpx).floor().max(0.0), (cr.x1 * TILE_PX / cpx).floor().min(d_cols - 1.0),
                 ((cr.y0 * TILE_PX + lay.top) / cpx).floor().max(0.0), ((cr.y1 * TILE_PX + lay.top) / cpx).floor().min(d_rows - 1.0))
            } else {
                (cx0, cx1, cy0, cy1)
            };
            let mut wanted = Vec::new();
            for cy in draw_y0 as i64..=draw_y1 as i64 {
                for cx in draw_x0 as i64..=draw_x1 as i64 {
                    let (x, y) = (cx as f64, cy as f64);
                    let outside = x < cx0 || x > cx1 || y < cy0 || y > cy1;
                    let distance = libm::hypot((x + 0.5) * cpx - (vx0 + vx1) / 2.0, (y + 0.5) * cpx - (vy0 + vy1) / 2.0);
                    wanted.push((outside, distance, (cx, cy)));
                }
            }
            wanted.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
            // Keep every visible chunk, then spend the remaining cache on nearby off-screen casters.
            for (_, distance, key) in wanted.into_iter().take(CHUNK_BUDGET.max(n_vis as usize)) {
                if let Some(c) = d.chunks.get_mut(&key) {
                    c.last_use = now;
                    visible.push(key);
                } else {
                    missing.push((key.0 as f64, key.1 as f64, distance));
                }
            }
            // A pan can move the centre before a reply arrives. Finish a requested chunk
            // while it is still visible, then give the worker the new nearest missing chunk.
            if let Some((x, y)) = self.src.active_chunk(&lay) {
                if let Some(i) = missing.iter().position(|&(cx, cy, _)| cx as i64 == x && cy as i64 == y) {
                    missing.swap(0, i);
                }
            }
            // small dimensions compose everything at once (no placeholder flash); big ones a few per frame
            // (chunks span fewer tiles at finer bakes, so more of them are composed per frame)
            let per_tile = (512.0 / cpx + 0.5).floor() as usize;
            let n_missing = missing.len();
            let budget = if self.src.streaming_chunks() { 1 } else if visible.is_empty() && n_missing <= 9 * per_tile { n_missing } else { 3 * per_tile };
            let mut pinned: HashSet<ChunkKey> = visible.iter().copied().collect();
            self.evict(&d_id, &pinned, CHUNK_BUDGET.saturating_sub(budget).max(pinned.len()));
            let take = budget.min(n_missing);
            let mut composed = 0;
            for &(cx, cy, _) in &missing[..take] {
                let Some(c) = self.compose_chunk(&d_id, f.dim, cx, cy)? else { break };
                composed += 1;
                visible.push(c);
                pinned.insert(c);
            }
            self.stats.chunks_composed_last_frame = composed;
            missing.drain(..composed);
        } else {
            self.stats.chunks_composed_last_frame = 0;
        }
        self.stats.pending_chunks = missing.len();
        self.stats.chunks_live = self.chunk_count();
        let gl = self.gl.clone();
        gl.disable(Gl::BLEND);
        gl.disable(Gl::DEPTH_TEST);

        // ---- pass A: screen G-buffer (overview below, chunks dithered in over it, objects on top)
        gl.bind_framebuffer(Gl::FRAMEBUFFER, self.g_fbo.as_ref());
        gl.viewport(0, 0, iw as i32, ih as i32);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        self.mip_sprites = g.mipmaps;
        self.sprite_res = self.tex_s * 16.0;
        // the mass past the map's edge, where its edge is mass: under everything the map draws, lit as
        // the rest of the scene (`render::edges::mass_beyond`)
        if render::edges::beyond_mode(f.dim.kind()) == 3.0 {
            let rect = TileRect {
                x0: (vx0 / TILE_PX).floor(),
                x1: (vx1 / TILE_PX).ceil(),
                y0: ((vy0 - lay.top) / TILE_PX).floor(),
                y1: ((vy1 - lay.top) / TILE_PX).ceil(),
            };
            self.src.mass_beyond(f.dim, &lay, self.seed, &rect, &mut self.mass_inst);
            self.draw_sprites(&self.mass_inst, k, off_x, off_y, iw, ih, &self.atlas, false, 1.0, tex_s);
        }
        let pb = prog(&self.p_blit);
        gl.use_program(Some(&pb.p));
        gl.uniform1i(pb.u("uA"), 0);
        gl.uniform1i(pb.u("uN"), 1);
        gl.uniform1i(pb.u("uE"), 2);
        gl.uniform1i(pb.u("uT"), 3);
        gl.bind_vertex_array(self.vao_empty.as_ref());
        let d = self.dims.get(&d_id).expect("prepared");
        let ov_k = k * TILE_PX / d.ov.opx;
        if fade < 1.0 || !missing.is_empty() {
            self.blit_layer(&d.ov_tex, off_x, off_y, ov_k, d.ov.w, d.ov.h, 1.0, iw, ih);
        }
        if fade > 0.0 {
            for key in &visible {
                if (key.0 as f64) < cx0 || key.0 as f64 > cx1 || (key.1 as f64) < cy0 || key.1 as f64 > cy1 { continue; }
                let c = d.chunks.get(key).expect("visible");
                // mipmapped only while minified and wanted; otherwise exactly the pixels that were composed
                let min_f = if g.mipmaps && k < tex_s { Gl::LINEAR_MIPMAP_LINEAR } else { Gl::LINEAR };
                for i in 0..3 {
                    gl.active_texture(Gl::TEXTURE0 + i as u32);
                    gl.bind_texture(Gl::TEXTURE_2D, Some(&c.tex[i]));
                    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, min_f as i32);
                }
                self.blit_layer(&c.tex, off_x + c.cx * cpx * k, off_y + c.cy * cpx * k, k / tex_s, cpx * tex_s, cpx * tex_s, fade, iw, ih);
            }
        }
        // copy the terrain tile ids: sprites test against them for occlusion by raised ground further south
        gl.bind_framebuffer(Gl::READ_FRAMEBUFFER, self.g_fbo.as_ref());
        gl.read_buffer(Gl::COLOR_ATTACHMENT3);
        gl.bind_framebuffer(Gl::DRAW_FRAMEBUFFER, self.occ_fbo.as_ref());
        let (iwi, ihi) = (iw as i32, ih as i32);
        gl.blit_framebuffer(0, 0, iwi, ihi, 0, 0, iwi, ihi, Gl::COLOR_BUFFER_BIT, Gl::NEAREST);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, self.g_fbo.as_ref());
        gl.read_buffer(Gl::COLOR_ATTACHMENT0);
        self.sync_atlas();
        self.sync_chars();

        // caster texels per tile: 16 (a texel per source pixel), but never finer than the screen shows a
        // tile (zoomed out, a finer map only costs: shadows are built over every texel of it)
        let mut cast_r = libm::pow(2.0, libm::log2((s * rs).max(1.0)).ceil()).min(16.0);
        while cast_r > 1.0 && ((cr.x1 - cr.x0) * cast_r > 1024.0 || (cr.y1 - cr.y0) * cast_r > 1024.0) {
            cast_r /= 2.0;
        }
        cr.x1 = cr.x1.min(cr.x0 + (1024.0 / cast_r).floor());
        cr.y1 = cr.y1.min(cr.y0 + (1024.0 / cast_r).floor());
        let shadows_on = g.shadows != Shadows::Off && fade > 0.0;
        let night = match sun {
            Some(sn) => sn.night,
            None if mood.outdoor => 0.0,
            None => 1.0,
        };
        let mut v = View {
            d_id, gd_id, lay, mood, rs, ow, oh, tex_s, up, iw, ih, bd, s, k, off_x_out, off_y_out, off_x, off_y, sun, vx0, vx1, vy0, vy1, visible, wx0, wx1, wy0, wy1,
            sdir, depth, cr, receiver_pad, shadow_reach, cast_r, shadows_on, night,
        };
        self.standing(f, &mut v, fade);
        self.passes(f, &v)
    }

    /// The standing sprites of a frame: props, objects and characters, and their shadow casters.
    fn standing(&mut self, f: &LitFrame<S::Dim, S::Obj>, v: &mut View, fade: f64) {
        let g = f.gfx;
        let (lay, cr, s, night, shadows_on) = (v.lay.clone(), v.cr.clone(), v.s, v.night, v.shadows_on);
        let (wx0, wx1, wy0, wy1) = (v.wx0, v.wx1, v.wy0, v.wy1);
        let card = g.shadows == Shadows::Flat;
        self.prop_inst.n = 0;
        self.cast_inst.n = 0;
        self.char_inst.n = 0;
        self.cast_char_inst.n = 0;
        let push_caster = |buf: &mut InstBuf, frm: &Frame, gx: f64, gy: f64, l: f64, flip: bool| {
            if card {
                buf.push(gx * TILE_PX - frm.ox, gy * TILE_PX + 9.0, frm.w, 2.0, frm.x, frm.y, frm.oy, frm.h, l, 0.0, 0.0, (256 | if flip { 128 } else { 0 }) as f64, 1.0, 1.0, 1.0, 1.0);
            } else {
                buf.push(gx * TILE_PX - frm.ox, gy * TILE_PX - frm.ty, frm.w, frm.h, frm.x, frm.y, -1.0, -1.0, l, 0.0, 0.0, if flip { 128.0 } else { 0.0 }, 1.0, 1.0, 1.0, 1.0);
            }
        };
        let d = self.dims.get(&v.d_id).expect("prepared");
        if fade > 0.0 || shadows_on {
            let px0 = if shadows_on { wx0.min(cr.x0) } else { wx0 };
            let px1 = if shadows_on { wx1.max(cr.x1) } else { wx1 };
            let py0 = if shadows_on { wy0.min(cr.y0) } else { wy0 };
            let py1 = if shadows_on { wy1.max(cr.y1) } else { wy1 };
            let w = f.dim.w();
            for i in self.src.for_props(&d.props, f.dim, px0, py0, px1, py1) {
                let Some(look) = self.src.prop_look(f.dim, &d.props, i, self.seed) else { continue };
                let (x, y, l, fm) = (i % w, (i / w).trunc(), stand_of(&lay, i), &look.frame);
                if fade > 0.0 && x >= wx0 && x <= wx1 && y >= wy0 && y <= wy1 {
                    self.prop_inst.push(
                        x * TILE_PX - fm.ox, lay.top + y * TILE_PX - fm.oy, fm.w, fm.h, fm.x, fm.y, -1.0, -1.0, l / TILE_PX, x, y, 2048.0, look.r, look.g, look.b,
                        if look.windows { night * 1.2 } else { 1.0 },
                    );
                }
                if shadows_on && x >= cr.x0 && x <= cr.x1 && y >= cr.y0 && y <= cr.y1 {
                    push_caster(&mut self.cast_inst, fm, x, y, l / TILE_PX, false);
                }
            }
        }
        let mut n_obj = 0;
        if s >= 4.0 {
            for od in &f.objs {
                let (o, done, attach, alpha) = (od.o, od.done, od.attach, od.alpha);
                let Some(key) = self.src.object_key(o, done, f.dim) else { continue };
                if key.is_empty() {
                    continue;
                }
                let Some(frm) = self.src.sprite_want(&key) else { continue }; // being baked: it appears as soon as it is
                let i = o.y() * f.dim.w() + o.x();
                let l = stand_of(&lay, i);
                let guard = o.kind() == ObjKind::Gate && o.gate() == Some(GateKind::Guard);
                let tint = if guard { [0.85, 0.45, 0.2] } else { [1.0, 1.0, 1.0] };
                let dy = if attach && self.src.wall_style(o, &key) { -13.0 } else { 0.0 };
                let dx = if guard && done { 9.0 } else { 0.0 };
                let e = match o.gate() {
                    Some(GateKind::Moon) => 0.3 + night * 1.4,
                    Some(GateKind::Sun) => 0.3 + (1.0 - night) * 1.4,
                    _ => 1.0,
                };
                if fade > 0.0 {
                    self.prop_inst.push(
                        o.x() * TILE_PX - frm.ox + dx, lay.top + o.y() * TILE_PX - frm.oy + dy, frm.w, frm.h, frm.x, frm.y, -2.0, alpha, l / TILE_PX, o.x(), o.y(),
                        (64 | 1024) as f64, tint[0], tint[1], tint[2], e,
                    );
                    n_obj += 1;
                }
                if shadows_on && dy == 0.0 && alpha > 0.5 {
                    push_caster(&mut self.cast_inst, &frm, o.x() + dx / TILE_PX, o.y(), l / TILE_PX, false);
                }
            }
            self.src.char_atlas(Some(self.tex_s), Some(g.animation_fps));
            for a in f.actors {
                // (facing west is facing east, flipped)
                let dir = match a.dir {
                    Dir::N => Facing::N,
                    Dir::S => Facing::S,
                    Dir::E | Dir::W => Facing::E,
                };
                let cf = self
                    .src
                    .char_get(&a.kind, a.clip.into(), dir)
                    .or_else(|| self.src.char_get(&a.kind, ClipName::Idle, dir))
                    .or_else(|| self.src.char_get(&a.kind, ClipName::Idle, Facing::S));
                let Some(cf) = cf else {
                    self.src.char_request(&a.kind);
                    continue;
                };
                let frm = &cf.frames[(a.at * cf.fps).floor() as usize % cf.frames.len()];
                let flip = a.dir == Dir::W;
                let l = stand_of(&lay, a.tile);
                let (tx, ty) = (a.tile % f.dim.w(), (a.tile / f.dim.w()).trunc());
                if fade > 0.0 {
                    self.char_inst.push(
                        (a.x * TILE_PX + 0.5).floor() - frm.ox, lay.top + (a.y * TILE_PX + 0.5).floor() - frm.oy, frm.w, frm.h, frm.x, frm.y, -2.0, a.alpha, l / TILE_PX, tx, ty,
                        (64 | 512 | if flip { 128 } else { 0 }) as f64, a.tint[0], a.tint[1], a.tint[2], a.e,
                    );
                }
                if shadows_on && a.alpha > 0.5 {
                    push_caster(&mut self.cast_char_inst, frm, a.x, a.y, l / TILE_PX, flip);
                }
            }
        }
        let (pn, cn, an, acn) = (self.prop_inst.n, self.cast_inst.n, self.char_inst.n, self.cast_char_inst.n);
        self.last_counts = Counts { props: pn - n_obj, casters: cn + acn, actors: an, objects: n_obj };
        self.stats.counts = self.last_counts;
        if pn > 0 || an > 0 {
            let gl = &self.gl;
            gl.enable(Gl::DEPTH_TEST);
            gl.depth_func(Gl::LESS);
            gl.depth_mask(true);
            gl.clear(Gl::DEPTH_BUFFER_BIT);
            let spr_scale = self.spr.as_ref().and_then(|s| s.scale).unwrap_or(1.0);
            self.draw_sprites(&self.prop_inst, v.k, v.off_x, v.off_y, v.iw, v.ih, &self.spr_tex, true, fade, spr_scale);
            self.draw_sprites(&self.char_inst, v.k, v.off_x, v.off_y, v.iw, v.ih, &self.char_tex, true, fade, v.tex_s);
            gl.disable(Gl::DEPTH_TEST);
        }
    }
}
