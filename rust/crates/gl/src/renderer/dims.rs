//! Per-dimension data (layout, overview, lights, masks) and the terrain chunks: renderer.ts from
//! `freeChunk` to `blitLayer`.

use super::{prog, ArtGL, Chunk, ChunkKey, DimGL, LitRenderer, TILE_PX};
use render::terrain_art::{ArtGrid, ArtSlots};
use crate::gl::{chunk_framebuffer, define_texture, del_framebuffer, del_texture, framebuffer, texture, TexOpts};
use crate::sources::{ArtTile, ArtWant, DimMetaIn, DimView, FrameSources, InstBuf, TileRect};
use indexmap::IndexMap;
use pcore::env::perf_now;
use pcore::types::{DimKind, T};
use std::collections::HashSet;
use std::rc::Rc;
use web_sys::{WebGl2RenderingContext as Gl, WebGlTexture};

#[derive(Clone, Copy, PartialEq, Eq)]
enum ArtPass {
    Ground,
    Height,
    SlopeNormal,
    OpeningRock,
}


impl<S: FrameSources> LitRenderer<S> {
    fn free_chunk(gl: &Gl, lost: bool, c: &Chunk) {
        if !lost {
            c.tex.iter().for_each(|t| del_texture(gl, Some(t)));
            del_framebuffer(gl, Some(&c.fbo));
        }
    }

    pub(super) fn free_dims(&mut self, keep: Option<&HashSet<String>>) {
        let (gl, lost) = (&self.gl, self.lost());
        if keep.is_none() {
            if let Some(c) = self.spare_chunk.take() { Self::free_chunk(gl, lost, &c); }
        }
        self.dims.retain(|id, d| {
            if keep.is_some_and(|k| k.contains(id)) {
                return true;
            }
            for c in d.chunks.values() {
                Self::free_chunk(gl, lost, c);
            }
            if !lost {
                d.ov_tex.iter().for_each(|t| del_texture(gl, Some(t)));
                del_texture(gl, Some(&d.mask));
                del_texture(gl, Some(&d.lift_tex));
                if let Some(a) = &d.art {
                    del_texture(gl, Some(&a.tex));
                    del_texture(gl, Some(&a.info_tex));
                    del_texture(gl, Some(&a.stacks));
                }
            }
            false
        });
    }

    /// Per-dimension data: layout, overview textures, light grid, mask. O(tiles) CPU, no chunk is
    /// composed. Returns the dimension's id (its key in `dims`).
    pub fn prepare(&mut self, dim: &S::Dim, meta: DimMetaIn) -> String {
        if let Some(d) = self.dims.get_mut(dim.id()) {
            if std::ptr::eq(d.dim, dim) {
                d.last_use = perf_now();
                return d.id.clone();
            }
        }
        if self.dims.contains_key(dim.id()) {
            let keep: HashSet<String> = self.dims.keys().filter(|k| k.as_str() != dim.id()).cloned().collect();
            self.free_dims(Some(&keep));
        }
        let gl = self.gl.clone();
        let lay = self.src.layout(dim, meta);
        let (w, h) = (dim.w(), dim.h());
        let n = (w * h) as usize;
        let lift: Vec<f32> = (0..n).map(|i| (lay.lift_px[i] as f64 / TILE_PX) as f32).collect();
        let under = matches!(dim.kind(), DimKind::Underworld | DimKind::Interior);
        let opx = self.src.overview_px(w, (lay.h / TILE_PX).ceil(), self.max_tex);
        let mut ov = self.src.build_overview(dim, &lift, lay.top / TILE_PX, (lay.h - lay.top) / TILE_PX - h, opx, under, self.seed, &lay, self.art_blend);
        // Baked terrain tiles: an empty atlas at the chunks' texels per tile, filled as chunks need
        // them; room for every recipe where that fits a texture, else for at least one chunk's tiles
        let art = self.src.terrain_art(dim).map(|info| {
            let side = self.cpx / TILE_PX;
            let grid = ArtGrid::new(info.recipes, (TILE_PX * self.tex_s) as usize, self.max_tex.min(4096.0) as usize, (side * (side + 1.0)) as usize);
            let tex = texture(&gl, grid.w() as f64, grid.h() as f64, TexOpts { min: Some(Gl::NEAREST), mag: Some(Gl::NEAREST), ..Default::default() });
            gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
            let rg = TexOpts { min: Some(Gl::NEAREST), mag: Some(Gl::NEAREST), internal: Some(Gl::RG8), format: Some(Gl::RG), ..Default::default() };
            let info_tex = texture(&gl, grid.w() as f64, grid.h() as f64, rg);
            let ground = dim.ground();
            let mut structure = vec![false; ground.len()];
            for i in dim.structure_tiles() {
                if let Some(b) = structure.get_mut(i) {
                    *b = true;
                }
            }
            let relift = (0..ground.len().min(info.ids.len()))
                .map(|i| info.walled[info.ids[i] as usize] && !render::terrain_art::composed_whole(ground[i], structure[i]))
                .collect();
            let stacks = texture(&gl, w, h, TexOpts { data: Some(&info.cliff_stacks), ..Default::default() });
            let receiver_pad = info.cliff_stacks.iter().map(|b| 2 * (1 + (b & 15))).max().unwrap_or(2) as f64;
            ArtGL { stacks, receiver_pad, slots: ArtSlots::new(grid, info.recipes), info, tex, info_tex, relift }
        });
        let tex = |data: &[u8], mip: bool, nearest: bool| {
            let t = texture(
                &gl,
                ov.w,
                ov.h,
                TexOpts { data: Some(data), min: Some(if nearest { Gl::NEAREST } else if mip { Gl::LINEAR_MIPMAP_LINEAR } else { Gl::LINEAR }), mag: Some(Gl::NEAREST), ..Default::default() },
            );
            if mip {
                gl.generate_mipmap(Gl::TEXTURE_2D);
            }
            t
        };
        let none = canon::U8a::default();
        let ov_tex = vec![
            tex(&ov.alb, true, false),
            tex(ov.nrm.as_ref().unwrap_or(&none), false, false),
            tex(ov.emi.as_ref().unwrap_or(&none), false, false),
            tex(ov.tid.as_ref().unwrap_or(&none), false, true),
        ];
        // uploaded; keep albedo-free memory small
        ov.nrm = None;
        ov.emi = None;
        ov.tid = None;
        let lights = self.src.static_lights(dim, &lay, self.seed);
        let mut mask_data = vec![0u8; n * 4];
        // B stores flow, A stores kind and distance to shore (static; setMask only rewrites R/G).
        let wi = self.src.compute_water(dim, meta.ve);
        // The low nibble steers the surface current. The high nibble orients the whole falling sheet.
        let downstream = dim.flow();
        for i in 0..n {
            mask_data[i * 4 + 2] = if wi.kind[i] == 2 {
                wi.dist[i].saturating_add(16)
            } else {
                let raw = downstream.get(i).copied().filter(|f| (1..=4).contains(f)).unwrap_or(0);
                let sheet = art.as_ref().map_or(0, |a| a.info.fall_directions[i]);
                let visual = art.as_ref().and_then(|a| a.info.surface_current.get(i)).copied().filter(|&v| v != 0);
                visual.unwrap_or(wi.flow[i]) | ((if sheet == 0 { raw } else { sheet }) << 4)
            };
            mask_data[i * 4 + 3] = wi.kind[i] | (wi.dist[i].min(15) << 4);
        }
        // a shore tile cut at 45 degrees shows water on its cut half: that water is of the kind beside it
        let (wu, hu) = (w as usize, h as usize);
        for y in 1..hu.saturating_sub(1) {
            for x in 1..wu.saturating_sub(1) {
                let i = y * wu + x;
                if wi.kind[i] != 0 {
                    continue;
                }
                let wet: Vec<usize> = [i - wu, i + 1, i + wu, i - 1].into_iter().filter(|&j| wi.kind[j] != 0).collect();
                if wet.len() < 2 {
                    continue;
                }
                mask_data[i * 4 + 2] = mask_data[wet[0] * 4 + 2];
                mask_data[i * 4 + 3] = mask_data[wet[0] * 4 + 3];
            }
        }
        let mask = texture(&gl, w, h, TexOpts { data: Some(&mask_data), ..Default::default() });
        // R = lift in px, G = what the tile is for the height model, B and A = how much its faces
        // are scaled sideways and up-down (see TERRAIN_SHAPE; all of it worked out by core/shape.ts)
        let mut lift_data = vec![0u8; n * 4];
        let (kind, fits) = (lay.kind.as_ref().expect("layout kinds"), lay.fits.as_ref().expect("layout fits"));
        let ground = dim.ground();
        for i in 0..n {
            lift_data[i * 4] = if ground[i] == T::VOID { 0 } else { lay.lift_px[i].clamp(0, 255) as u8 };
            lift_data[i * 4 + 1] = kind[i];
            lift_data[i * 4 + 2] = fits[i * 2];
            lift_data[i * 4 + 3] = fits[i * 2 + 1];
        }
        let lift_tex = texture(&gl, w, h, TexOpts { data: Some(&lift_data), ..Default::default() });
        let props = self.src.build_prop_grid(dim);
        let (cols, rows) = ((lay.w / self.cpx).ceil(), (lay.h / self.cpx).ceil());
        let light_grid = self.src.light_grid(&lights);
        let mood = self.src.mood_for(self.world.as_ref(), dim);
        let d = DimGL {
            art,
            lift_tex,
            props,
            id: dim.id().to_owned(),
            dim,
            lay: Rc::new(lay),
            cols,
            rows,
            ov,
            ov_tex,
            lights: light_grid,
            mask,
            mask_data,
            mood: Rc::new(mood),
            chunks: IndexMap::new(),
            last_use: perf_now(),
        };
        self.dims.insert(dim.id().to_owned(), d);
        dim.id().to_owned()
    }

    /// Upload the per-tile fog / fresh mask (R = fogged, G = fresh).
    pub fn set_mask(&mut self, dim: &S::Dim, meta: DimMetaIn, fogged: &dyn Fn(usize) -> bool, fresh: &dyn Fn(usize) -> bool) {
        self.poll();
        if self.lost() {
            return;
        }
        let id = self.prepare(dim, meta);
        let d = self.dims.get_mut(&id).expect("prepared");
        let m = &mut d.mask_data;
        let n = (dim.w() * dim.h()) as usize;
        for i in 0..n {
            m[i * 4] = if fogged(i) { 255 } else { 0 };
            m[i * 4 + 1] = if fresh(i) { 255 } else { 0 };
        }
        let gl = &self.gl;
        gl.bind_texture(Gl::TEXTURE_2D, Some(&d.mask));
        let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
            Gl::TEXTURE_2D,
            0,
            0,
            0,
            dim.w() as i32,
            dim.h() as i32,
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            Some(m),
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw_sprites(
        &self, inst: &InstBuf, k: f64, ox: f64, oy: f64, tw: f64, th: f64, tex: &[WebGlTexture], standing: bool, fade: f64,
        texels_per_px: f64,
    ) {
        if inst.n == 0 {
            return;
        }
        let (gl, p) = (&self.gl, prog(&self.p_sprite));
        gl.use_program(Some(&p.p));
        for (i, t) in tex.iter().take(3).enumerate() {
            gl.active_texture(Gl::TEXTURE0 + i as u32);
            gl.bind_texture(Gl::TEXTURE_2D, Some(t));
        }
        gl.uniform1i(p.u("uA"), 0);
        gl.uniform1i(p.u("uN"), 1);
        gl.uniform1i(p.u("uE"), 2);
        gl.uniform1i(p.u("uOccOn"), if standing { 1 } else { 0 });
        gl.uniform1f(p.u("uDepthOn"), if standing { 1.0 } else { 0.0 });
        gl.uniform1f(p.u("uFade"), fade as f32);
        gl.uniform1f(p.u("uMip"), if standing && self.mip_sprites { 1.0 } else { 0.0 });
        gl.uniform1f(p.u("uS"), texels_per_px as f32);
        // the resolution slider is in px per tile; a block is how many of the sprite's texels one of those px takes
        gl.uniform1f(p.u("uBlock"), if standing { ((16.0 * texels_per_px) / self.sprite_res).max(1.0) as f32 } else { 1.0 });
        gl.uniform3f(p.u("uOutline"), self.outline_k[0] as f32, self.outline_k[1] as f32, self.outline_k[2] as f32);
        if !standing {
            gl.active_texture(Gl::TEXTURE5);
            gl.bind_texture(Gl::TEXTURE_2D, self.top_tex.as_ref());
            gl.uniform1i(p.u("uHB"), 5);
        }
        gl.uniform2f(p.u("uOff"), ox as f32, oy as f32);
        gl.uniform1f(p.u("uK"), k as f32);
        gl.uniform2f(p.u("uTarget"), tw as f32, th as f32);
        gl.bind_vertex_array(self.vao_sprite.as_ref());
        gl.bind_buffer(Gl::ARRAY_BUFFER, self.inst_buf.as_ref());
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &js_sys::Float32Array::from(inst.used()), Gl::DYNAMIC_DRAW);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, inst.n as i32);
        gl.bind_vertex_array(None);
    }

    pub(super) fn chunk_count(&self) -> usize {
        self.dims.values().map(|d| d.chunks.len()).sum()
    }

    /// Compose one 512x512 chunk of a dimension's static G-buffer; returns its key.
    pub(super) fn compose_chunk(&mut self, id: &str, dim: &S::Dim, cx: f64, cy: f64) -> Result<Option<ChunkKey>, String> {
        let gl = self.gl.clone();
        let lin = TexOpts { min: Some(Gl::LINEAR), mag: Some(Gl::NEAREST), ..Default::default() };
        // a chunk spans CPX px of the tile grid and holds S texels for each of them
        let (cpx, s) = (self.cpx, self.tex_s);
        let (t, chunk_tiles) = (cpx * s, cpx / TILE_PX);
        let d = self.dims.get(id).expect("prepared");
        let lay = d.lay.clone();
        // every tile whose sprites can reach into this chunk: faces drop below their row, lifted tiles and
        // tall props rise above it, wide props overhang their column
        let (y0px, y1px) = (cy * cpx, cy * cpx + cpx);
        let rect = TileRect {
            x0: cx * chunk_tiles - 1.0,
            x1: (cx + 1.0) * chunk_tiles + 1.0,
            y0: ((y0px - lay.top - TILE_PX - (lay.max_lift_px - lay.void_lift_px)) / TILE_PX).floor() - 1.0,
            y1: ((y1px - lay.top + lay.max_lift_px + 80.0) / TILE_PX).ceil() + 1.0,
        };
        // the baked terrain tiles under this chunk, and which of their recipes the atlas lacks
        let art_rows = if d.art.is_some() { art_rows(lay.top, cx, cy, cpx, dim.w(), dim.h()) } else { vec![] };
        let need: Vec<usize> = match &d.art {
            Some(a) => {
                let mut ids: Vec<usize> = art_rows.iter().flat_map(|&(x0, x1, y)| (x0..x1).map(move |x| (x, y)))
                    .map(|(x, y)| a.info.ids[y * dim.w() as usize + x] as usize)
                    .collect();
                ids.sort_unstable();
                ids.dedup();
                ids
            }
            None => vec![],
        };
        let want = match self.dims.get_mut(id).expect("prepared").art.as_mut() {
            Some(a) => ArtWant { ids: a.slots.make_room(&need), size: a.slots.grid.size, blend: self.art_blend },
            None => ArtWant::default(),
        };
        let step = self.src.chunk_step((cx as i64, cy as i64), dim, &lay, self.seed, &rect, &mut self.chunk_inst, &want);
        self.upload_art(id, &step.art, want.size);
        if !step.ready { return Ok(None); }
        // what is still missing (a reply for an earlier request, a source that bakes nothing, or tiles
        // that did not fit beside a stale reply's): bake it here
        let rest = match self.dims.get_mut(id).expect("prepared").art.as_mut() {
            Some(a) => a.slots.make_room(&need),
            None => vec![],
        };
        if !rest.is_empty() {
            let tiles = self.src.bake_art(dim, &ArtWant { ids: rest, ..want.clone() });
            self.upload_art(id, &tiles, want.size);
        }
        self.art_instances(id, dim, &art_rows);
        let (tex, fbo) = if let Some(c) = self.spare_chunk.take() {
            (c.tex, c.fbo)
        } else {
            let tex = vec![texture(&gl, t, t, lin), texture(&gl, t, t, lin), texture(&gl, t, t, lin), texture(&gl, t, t, TexOpts::default())];
            let fbo = chunk_framebuffer(&gl, &tex.iter().collect::<Vec<_>>())?;
            (tex, fbo)
        };

        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&fbo));
        gl.viewport(0, 0, t as i32, t as i32);
        gl.disable(Gl::BLEND);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        // the baked terrain tiles first: everything composed stands on them
        self.draw_art(id, &self.art_inst, ArtPass::Ground, s, -cx * t, -cy * t, t, t);
        self.draw_sprites(&self.chunk_inst, s, -cx * t, -cy * t, t, t, &self.atlas, false, 1.0, s);
        // a top composed flat over a cliff face (stairs, a road, planks) is as high as the face under it
        self.draw_art(id, &self.art_lift_inst, ArtPass::Height, s, -cx * t, -cy * t, t, t);
        // The road keeps its own gravel on the incline. Restore the sampled normal
        // there, and let the rocks beside the path occlude its stroke at the cap.
        self.draw_art(id, &self.art_opening_inst, ArtPass::SlopeNormal, s, -cx * t, -cy * t, t, t);
        self.draw_art(id, &self.art_opening_inst, ArtPass::OpeningRock, s, -cx * t, -cy * t, t, t);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        // mipmaps of albedo, normal + height and emission, for zoomed-out views (the tile ids are never filtered)
        for tx in tex.iter().take(3) {
            gl.bind_texture(Gl::TEXTURE_2D, Some(tx));
            gl.generate_mipmap(Gl::TEXTURE_2D);
        }
        let key = (cx as i64, cy as i64);
        let c = Chunk { cx, cy, tex, fbo, last_use: perf_now() };
        self.dims.get_mut(id).expect("prepared").chunks.insert(key, c);
        Ok(Some(key))
    }

    /// Put baked recipes in the dimension's art atlas (tiles of another size are stale: dropped).
    fn upload_art(&mut self, id: &str, tiles: &[ArtTile], size: usize) {
        let Some(a) = self.dims.get_mut(id).and_then(|d| d.art.as_mut()) else { return };
        if tiles.is_empty() || size != a.slots.grid.size {
            return;
        }
        let gl = &self.gl;
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        for t in tiles {
            if t.rgba.len() != size * size * 4 || t.info.len() != size * size * 2 {
                continue;
            }
            let Some((x, y)) = a.slots.place(t.id) else { continue };
            for (tex, format, data) in [(&a.tex, Gl::RGBA, &t.rgba), (&a.info_tex, Gl::RG, &t.info)] {
                gl.bind_texture(Gl::TEXTURE_2D, Some(tex));
                let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(
                    Gl::TEXTURE_2D, 0, x as i32, y as i32, size as i32, size as i32, format, Gl::UNSIGNED_BYTE, Some(data),
                );
            }
        }
    }

    /// One instance per tile of `rows`: its unit square, its recipe in the atlas (and the storey its
    /// lift stands for), its lift and material. And again, in `art_lift_inst`, the tiles composed
    /// over the art as a flat top where a cliff face runs through the art under them.
    fn art_instances(&mut self, id: &str, dim: &S::Dim, rows: &[(usize, usize, usize)]) {
        self.art_inst.n = 0;
        self.art_lift_inst.n = 0;
        self.art_opening_inst.n = 0;
        let d = self.dims.get(id).expect("prepared");
        let Some(a) = &d.art else { return };
        let (lay, w, ground) = (&d.lay, dim.w() as usize, dim.ground());
        for &(x0, x1, y) in rows {
            for x in x0..x1 {
                let i = y * w + x;
                let g = ground[i];
                if g == T::VOID {
                    continue;
                }
                let r = a.info.ids[i] as usize;
                // (always there: compose_chunk baked every recipe of these rows)
                let Some((sx, sy)) = a.slots.at(r) else { continue };
                let (xf, yf) = (x as f64, y as f64);
                // (its faces for light go in the instance's spare values: flags and the tint past the material)
                let face = a.info.faces[i];
                let [fn_, fe, fs, fw] = face.sectors.map(f64::from);
                let top = f64::from(a.info.tops[r]) + f64::from(face.toe_max) * 256.0;
                let curtain = a.info.curtains[i];
                let material = render::terrain_art::art_mat(g) + f64::from(face.toe_min) * 16.0 + f64::from(curtain.low) * 65536.0;
                let tx = xf + f64::from(8 * u16::from(curtain.toe) + u16::from(curtain.dir)) * 4096.0;
                let ty = yf + f64::from(curtain.high) * 4096.0;
                let push = |b: &mut InstBuf| {
                    b.push(
                        xf * TILE_PX, lay.top + yf * TILE_PX, TILE_PX, TILE_PX, sx as f64, sy as f64, a.slots.grid.size as f64, top,
                        f64::from(lay.lift_px[i]) / TILE_PX, tx, ty, fn_, material, fe, fs, fw,
                    )
                };
                push(&mut self.art_inst);
                if a.relift.get(i).copied().unwrap_or(false) {
                    if matches!(g, T::RAMP | T::RAMP_PATH) {
                        push(&mut self.art_opening_inst);
                    } else {
                        push(&mut self.art_lift_inst);
                    }
                }
            }
        }
    }

    /// Draw the art, restore its physical surface under composed sprites, or clip
    /// a natural path's gravel to its walkable surface.
    #[allow(clippy::too_many_arguments)]
    fn draw_art(&self, id: &str, inst: &InstBuf, pass: ArtPass, k: f64, ox: f64, oy: f64, tw: f64, th: f64) {
        let Some(a) = self.dims.get(id).and_then(|d| d.art.as_ref()) else { return };
        if inst.n == 0 {
            return;
        }
        let (gl, p) = (&self.gl, prog(&self.p_art));
        gl.use_program(Some(&p.p));
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&a.info_tex));
        gl.uniform1i(p.u("uArtInfo"), 1);
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&a.tex));
        gl.uniform1i(p.u("uArt"), 0);
        gl.uniform1f(p.u("uLiftPx"), render::depth::LIFT_PX as f32);
        let targets = |on: [bool; 4]| {
            let bufs = js_sys::Array::new();
            for (i, on) in on.into_iter().enumerate() {
                bufs.push(&(if on { Gl::COLOR_ATTACHMENT0 + i as u32 } else { Gl::NONE }).into());
            }
            gl.draw_buffers(&bufs);
        };
        gl.uniform1i(p.u("uOpeningRockOnly"), i32::from(pass == ArtPass::OpeningRock));
        if matches!(pass, ArtPass::Height | ArtPass::SlopeNormal) {
            targets([false, true, pass == ArtPass::SlopeNormal, false]);
            let normal = pass == ArtPass::SlopeNormal;
            gl.color_mask(normal, normal, normal, true);
        }
        gl.uniform2f(p.u("uOff"), ox as f32, oy as f32);
        gl.uniform1f(p.u("uK"), k as f32);
        gl.uniform2f(p.u("uTarget"), tw as f32, th as f32);
        gl.bind_vertex_array(self.vao_sprite.as_ref());
        gl.bind_buffer(Gl::ARRAY_BUFFER, self.inst_buf.as_ref());
        gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &js_sys::Float32Array::from(inst.used()), Gl::DYNAMIC_DRAW);
        gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, inst.n as i32);
        gl.bind_vertex_array(None);
        if matches!(pass, ArtPass::Height | ArtPass::SlopeNormal) {
            gl.color_mask(true, true, true, true);
            targets([true; 4]);
        }
    }

    /// Evict least-recently-used chunks beyond the budget; chunks of `pinned` (dimension `pin_dim`) are never evicted.
    pub(super) fn evict(&mut self, pin_dim: &str, pinned: &HashSet<ChunkKey>, budget: usize) {
        let n = self.chunk_count();
        if n <= budget {
            return;
        }
        let mut all: Vec<(String, ChunkKey, f64)> = self
            .dims
            .values()
            .flat_map(|d| d.chunks.iter().filter(|(k, _)| !(d.id == pin_dim && pinned.contains(k))).map(|(k, c)| (d.id.clone(), *k, c.last_use)))
            .collect();
        // (stable: chunks used at the same time go in the order they were composed)
        all.sort_by(|a, b| a.2.total_cmp(&b.2));
        let lost = self.lost();
        for (id, k, _) in all.into_iter().take(n - budget) {
            let d = self.dims.get_mut(&id).expect("listed");
            let c = d.chunks.shift_remove(&k).expect("listed");
            if self.src.streaming_chunks() && !lost && self.spare_chunk.is_none() {
                self.spare_chunk = Some(c);
            } else {
                Self::free_chunk(&self.gl, lost, &c);
            }
        }
    }

    pub(super) fn ensure_targets(&mut self, iw: f64, ih: f64, bd: f64) -> Result<(), String> {
        if iw == self.iw && ih == self.ih && bd == self.bd && self.b_fbo.len() == 3 {
            return Ok(());
        }
        let gl = self.gl.clone();
        let lin = TexOpts { min: Some(Gl::LINEAR), mag: Some(Gl::LINEAR), ..Default::default() };
        let hdr_opt = if self.hdr { TexOpts { internal: Some(Gl::RGBA16F), ty: Some(Gl::HALF_FLOAT), ..lin } } else { lin };
        let (bw, bh) = ((iw / bd).ceil().max(1.0), (ih / bd).ceil().max(1.0));
        if self.b_fbo.len() == 3 {
            // Zoom changes the pixel dimensions, but the attachments and validated formats stay
            // the same. Redefine just the storage whose dimensions changed without a GPU readback.
            let resize = |t: &WebGlTexture, w, h, opts| {
                gl.bind_texture(Gl::TEXTURE_2D, Some(t));
                define_texture(&gl, w, h, opts);
            };
            if iw != self.iw || ih != self.ih {
                for t in self.g_tex.iter().chain(self.occ_tex.iter()) { resize(t, iw, ih, TexOpts::default()); }
                resize(self.lit_tex.as_ref().unwrap(), iw, ih, hdr_opt);
                gl.bind_renderbuffer(Gl::RENDERBUFFER, self.depth_rb.as_ref());
                gl.renderbuffer_storage(Gl::RENDERBUFFER, Gl::DEPTH_COMPONENT24, iw as i32, ih as i32);
            }
            if bw != (self.iw / self.bd).ceil() || bh != (self.ih / self.bd).ceil() {
                for t in &self.b_tex { resize(t, bw, bh, hdr_opt); }
            }
            (self.iw, self.ih, self.bd) = (iw, ih, bd);
            return Ok(());
        }
        (self.iw, self.ih, self.bd) = (iw, ih, bd);
        self.g_tex = (0..4).map(|_| texture(&gl, iw, ih, TexOpts::default())).collect();
        let g_fbo = framebuffer(&gl, &self.g_tex.iter().collect::<Vec<_>>())?;
        if let Some(rb) = &self.depth_rb {
            gl.delete_renderbuffer(Some(rb));
        }
        let rb = gl.create_renderbuffer().ok_or("createRenderbuffer")?;
        gl.bind_renderbuffer(Gl::RENDERBUFFER, Some(&rb));
        gl.renderbuffer_storage(Gl::RENDERBUFFER, Gl::DEPTH_COMPONENT24, iw as i32, ih as i32);
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&g_fbo));
        gl.framebuffer_renderbuffer(Gl::FRAMEBUFFER, Gl::DEPTH_ATTACHMENT, Gl::RENDERBUFFER, Some(&rb));
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        self.depth_rb = Some(rb);
        self.g_fbo = Some(g_fbo);
        del_texture(&gl, self.occ_tex.as_ref());
        del_framebuffer(&gl, self.occ_fbo.as_ref());
        let occ = texture(&gl, iw, ih, TexOpts::default());
        self.occ_fbo = Some(framebuffer(&gl, &[&occ])?);
        self.occ_tex = Some(occ);
        let lit = texture(&gl, iw, ih, hdr_opt);
        self.lit_fbo = Some(framebuffer(&gl, &[&lit])?);
        self.lit_tex = Some(lit);
        self.b_tex = (0..3).map(|_| texture(&gl, bw, bh, hdr_opt)).collect();
        self.b_fbo = self.b_tex.iter().map(|t| framebuffer(&gl, &[t])).collect::<Result<_, _>>()?;
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn blit_layer(&self, tex: &[WebGlTexture], off_x: f64, off_y: f64, k: f64, tw: f64, th: f64, fade: f64, iw: f64, ih: f64) {
        let (gl, pb) = (&self.gl, prog(&self.p_blit));
        for (i, t) in tex.iter().take(4).enumerate() {
            gl.active_texture(Gl::TEXTURE0 + i as u32);
            gl.bind_texture(Gl::TEXTURE_2D, Some(t));
        }
        gl.uniform2f(pb.u("uOff"), off_x as f32, off_y as f32);
        gl.uniform1f(pb.u("uK"), k as f32);
        gl.uniform2f(pb.u("uTex"), tw as f32, th as f32);
        gl.uniform2f(pb.u("uTarget"), iw as f32, ih as f32);
        gl.uniform1f(pb.u("uFade"), fade as f32);
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);
    }
}

/// a JS number array as uniforms take it
pub(super) fn f32s(v: &[f64]) -> Vec<f32> {
    v.iter().map(|&x| x as f32).collect()
}

/// The tiles whose unit squares fall in chunk (cx, cy) of `cpx` px, as `(x0, x1, y)` runs (row y
/// covers px `top + 16 y .. top + 16 (y + 1)` of the G-buffer).
fn art_rows(top: f64, cx: f64, cy: f64, cpx: f64, w: f64, h: f64) -> Vec<(usize, usize, usize)> {
    let ct = cpx / TILE_PX;
    let (x0, x1) = ((cx * ct).max(0.0), ((cx + 1.0) * ct).min(w));
    let y0 = ((cy * cpx - top) / TILE_PX).floor().max(0.0);
    let y1 = (((cy + 1.0) * cpx - top) / TILE_PX).ceil().min(h);
    if x1 <= x0 || y1 <= y0 {
        return vec![];
    }
    (y0 as usize..y1 as usize).map(|y| (x0 as usize, x1 as usize, y)).collect()
}

#[cfg(test)]
mod tests {
    use super::art_rows;

    #[test]
    fn a_chunk_draws_every_tile_whose_square_reaches_into_it() {
        // 128 px chunks over 20 x 20 tiles, the map 40 px down the G-buffer
        let rows = |cx, cy| art_rows(40.0, cx, cy, 128.0, 20.0, 20.0);
        // rows -2.5 .. 5.5: 0 to 5 (row 5 hangs into the next chunk too)
        assert_eq!(rows(0.0, 0.0), (0..6).map(|y| (0, 8, y)).collect::<Vec<_>>());
        assert_eq!(rows(1.0, 1.0).first(), Some(&(8, 16, 5)));
        assert_eq!(rows(1.0, 1.0).last(), Some(&(8, 16, 13)));
        assert_eq!(rows(2.0, 0.0)[0], (16, 20, 0), "the east edge stops at the map");
        assert!(rows(3.0, 0.0).is_empty() && rows(0.0, 4.0).is_empty() && rows(0.0, -1.0).is_empty());
        // every tile is in some chunk, and each tile row in at most the two chunks it straddles
        let mut seen = vec![0; 400];
        for cy in 0..4 {
            for cx in 0..3 {
                for (x0, x1, y) in rows(f64::from(cx), f64::from(cy)) {
                    for x in x0..x1 {
                        seen[y * 20 + x] += 1;
                    }
                }
            }
        }
        assert!(seen.iter().all(|&n| (1..=2).contains(&n)));
    }
}
