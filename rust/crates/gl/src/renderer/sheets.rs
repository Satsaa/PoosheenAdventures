//! The sheets' textures: the terrain atlas, the standing sprites and the characters, made at a
//! resolution and kept up to date as sprites are baked. renderer.ts from `useResolution` on.

use super::LitRenderer;
use crate::gl::{del_framebuffer, del_texture, texture, TexOpts};
use crate::sources::{FrameSources, Layers, Rect};
use pcore::types::T;
use web_sys::{WebGl2RenderingContext as Gl, WebGlTexture};

/// `texSubImage2D(TEXTURE_2D, 0, x, y, w, h, format, UNSIGNED_BYTE, data)`
fn sub_image(gl: &Gl, x: f64, y: f64, w: f64, h: f64, format: u32, data: &[u8]) {
    let i = |x: f64| x as i32;
    let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_u8_array(Gl::TEXTURE_2D, 0, i(x), i(y), i(w), i(h), format, Gl::UNSIGNED_BYTE, Some(data));
}

/// Upload the dirty rects of a sheet: the whole layer is handed over, with the rect picked out by
/// the unpack state (as the TS does).
fn upload_rects(gl: &Gl, dirty: &[Rect], l: &Layers, tex: &[WebGlTexture], top: Option<&WebGlTexture>, face: Option<&WebGlTexture>) {
    let i = |x: f64| x as i32;
    gl.pixel_storei(Gl::UNPACK_ROW_LENGTH, i(l.w));
    gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
    for r in dirty {
        gl.pixel_storei(Gl::UNPACK_SKIP_PIXELS, i(r.x));
        gl.pixel_storei(Gl::UNPACK_SKIP_ROWS, i(r.y));
        for (k, layer) in [l.albedo, l.normal, l.emissive].into_iter().enumerate() {
            gl.bind_texture(Gl::TEXTURE_2D, Some(&tex[k]));
            sub_image(gl, r.x, r.y, r.w, r.h, Gl::RGBA, layer);
        }
        gl.bind_texture(Gl::TEXTURE_2D, top);
        sub_image(gl, r.x, r.y, r.w, r.h, Gl::RG, l.top);
        if face.is_some() && !l.face.is_empty() {
            gl.bind_texture(Gl::TEXTURE_2D, face);
            sub_image(gl, r.x, r.y, r.w, r.h, Gl::RG, l.face);
        }
    }
    gl.pixel_storei(Gl::UNPACK_ROW_LENGTH, 0);
    gl.pixel_storei(Gl::UNPACK_SKIP_PIXELS, 0);
    gl.pixel_storei(Gl::UNPACK_SKIP_ROWS, 0);
}

impl<S: FrameSources> LitRenderer<S> {
    /// Everything in the world is baked at `pxPerTile` texels per tile (16, 32, 64 or 128): the
    /// terrain's sheet at once, standing sprites and characters as they are needed. The terrain
    /// chunks composed at the old size are dropped.
    pub(super) fn use_resolution(&mut self, px_per_tile: f64) -> Result<(), String> {
        let s_ = if px_per_tile >= 128.0 {
            8.0
        } else if px_per_tile >= 64.0 {
            4.0
        } else if px_per_tile >= 32.0 {
            2.0
        } else {
            1.0
        };
        if s_ == self.tex_s {
            return Ok(());
        }
        let gl = self.gl.clone();
        self.tex_s = s_;
        self.cpx = if s_ <= 2.0 {
            512.0
        } else if s_ == 4.0 {
            256.0
        } else {
            128.0
        };
        self.free_dims(None);
        self.atlas.iter().for_each(|t| del_texture(&gl, Some(t)));
        if self.top_tex.is_some() {
            del_texture(&gl, self.top_tex.as_ref());
        }
        if self.face_tex.is_some() {
            del_texture(&gl, self.face_tex.as_ref());
        }
        self.sheet = self.src.bake_atlas(s_);
        let (w, h) = (self.sheet.w, self.sheet.h);
        let l = self.src.atlas_layers();
        self.atlas = [l.albedo, l.normal, l.emissive].into_iter().map(|d| texture(&gl, w, h, TexOpts { data: Some(d), ..Default::default() })).collect();
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        self.top_tex = Some(texture(&gl, w, h, TexOpts { internal: Some(Gl::RG8), format: Some(Gl::RG), data: Some(l.top), ..Default::default() }));
        let face = (l.face.len() == (w * h * 2.0) as usize).then_some(l.face);
        self.face_tex = Some(texture(&gl, w, h, TexOpts { internal: Some(Gl::RG8), format: Some(Gl::RG), data: face, ..Default::default() }));
        self.src.take_atlas_dirty();
        self.char_tex.iter().for_each(|t| del_texture(&gl, Some(t)));
        let ca = self.src.char_atlas(Some(s_), None);
        self.char_tex = (0..3).map(|_| texture(&gl, ca.w, ca.h, TexOpts::default())).collect();
        self.char_tex.push(texture(&gl, ca.w, ca.h, TexOpts { internal: Some(Gl::RG8), format: Some(Gl::RG), ..Default::default() }));
        self.src.char_mark_all();
        self.use_sprites(s_ * 16.0);
        Ok(())
    }

    /// Switch to the sprite sheet for this resolution (px per tile); a new one starts empty and fills as sprites are needed.
    fn use_sprites(&mut self, px_per_tile: f64) {
        let sh = self.src.sprite_sheet(px_per_tile, self.max_tex);
        if self.spr.as_ref().is_some_and(|s| s.id == sh.id) {
            return;
        }
        let gl = self.gl.clone();
        self.spr_tex.iter().for_each(|t| del_texture(&gl, Some(t)));
        self.spr_tex = (0..3).map(|_| texture(&gl, sh.w, sh.h, TexOpts::default())).collect();
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
        self.spr_tex.push(texture(&gl, sh.w, sh.h, TexOpts { internal: Some(Gl::RG8), format: Some(Gl::RG), ..Default::default() }));
        self.spr = Some(sh);
        // these textures are empty: whatever the sheet held for an earlier renderer is baked again
        self.src.sprite_sheet_reset();
    }

    /// average colour of the deep-water tile texture (0..1)
    pub(super) fn sea_avg_cached(&mut self) -> [f64; 3] {
        if self.sea_avg_at.0 == Some(self.sheet.id) {
            return self.sea_avg_at.1;
        }
        let (mut r, mut g, mut b, mut n) = (0.0, 0.0, 0.0, 0.0);
        let frames = self.src.atlas_frames(&format!("g:{}", T::DEEP)).unwrap_or_default();
        let l = self.src.atlas_layers();
        for f in &frames {
            let mut y = 0.0;
            while y < f.h * f.s {
                let mut x = 0.0;
                while x < f.w * f.s {
                    let o = (((f.y + y) * l.w + f.x + x) * 4.0) as usize;
                    r += l.albedo[o] as f64;
                    g += l.albedo[o + 1] as f64;
                    b += l.albedo[o + 2] as f64;
                    n += 1.0;
                    x += 1.0;
                }
                y += 1.0;
            }
        }
        self.sea_avg_at = (Some(self.sheet.id), if n != 0.0 { [r / n / 255.0, g / n / 255.0, b / n / 255.0] } else { [0.03, 0.1, 0.25] });
        self.sea_avg_at.1
    }

    /// bake a few deferred sprites and upload what changed in the main atlas
    pub(super) fn sync_atlas(&mut self) {
        self.src.bake_step(5.0);
        // sprites baked on demand since the last frame go straight to the GPU
        let up = self.src.take_sprite_uploads();
        let gl = &self.gl;
        if !up.is_empty() {
            gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 1);
            for sp in &up {
                for (i, layer) in [&sp.alb, &sp.nrm, &sp.emi].into_iter().enumerate() {
                    gl.bind_texture(Gl::TEXTURE_2D, Some(&self.spr_tex[i]));
                    sub_image(gl, sp.x, sp.y, sp.w, sp.h, Gl::RGBA, layer);
                }
                gl.bind_texture(Gl::TEXTURE_2D, Some(&self.spr_tex[3]));
                sub_image(gl, sp.x, sp.y, sp.w, sp.h, Gl::RG, &sp.top);
            }
        }
        self.sync_walls();
    }

    pub(super) fn sync_walls(&mut self) {
        let gl = &self.gl;
        let dirty = self.src.take_atlas_dirty();
        if dirty.is_empty() {
            return;
        }
        upload_rects(gl, &dirty, &self.src.atlas_layers(), &self.atlas, self.top_tex.as_ref(), self.face_tex.as_ref());
    }

    /// upload character frames baked since the last frame
    pub(super) fn sync_chars(&mut self) {
        self.src.char_atlas(Some(self.tex_s), None);
        // a new atlas (another frame rate) starts empty: every slot is filled and uploaded again as it is baked
        self.src.char_step(6.0);
        let dirty = self.src.take_char_dirty();
        if dirty.is_empty() {
            return;
        }
        upload_rects(&self.gl, &dirty, &self.src.char_layers(), &self.char_tex, self.char_tex.get(3), None);
    }

    pub fn destroy(&mut self) {
        let gl = self.gl.clone();
        self.free_dims(None);
        if !self.lost() {
            let del = |t: &WebGlTexture| del_texture(&gl, Some(t));
            self.atlas.iter().for_each(del);
            self.char_tex.iter().for_each(del);
            del_texture(&gl, self.top_tex.as_ref());
            del_texture(&gl, self.face_tex.as_ref());
            del_texture(&gl, self.cast_tex.as_ref());
            del_texture(&gl, self.occ_tex.as_ref());
            del_framebuffer(&gl, self.cast_fbo.as_ref());
            self.sh_tex.iter().for_each(del);
            self.sh_fbo.iter().for_each(|f| del_framebuffer(&gl, Some(f)));
            del_framebuffer(&gl, self.occ_fbo.as_ref());
            self.g_tex.iter().for_each(del);
            del_texture(&gl, self.lit_tex.as_ref());
            self.b_tex.iter().for_each(del);
            del_framebuffer(&gl, self.g_fbo.as_ref());
            del_framebuffer(&gl, self.lit_fbo.as_ref());
            self.b_fbo.iter().for_each(|f| del_framebuffer(&gl, Some(f)));
            if let Ok(Some(ext)) = gl.get_extension("WEBGL_lose_context") {
                let lose = js_sys::Reflect::get(&ext, &"loseContext".into()).ok().and_then(|f| f.dyn_into::<js_sys::Function>().ok());
                if let Some(lose) = lose {
                    let _ = lose.call0(&ext);
                }
            }
        }
        self.remove_listeners();
    }
}

use wasm_bindgen::JsCast;
