//! `render(f)`, its second half: the shadow caster map, sun shadow maps, lighting, particles, bloom
//! and the composite to the canvas.

use super::dims::f32s;
use super::frame::View;
use super::{prog, LitRenderer, TILE_PX};
use crate::frame::LitFrame;
use crate::shaders::{CU, MAX_LIGHTS};
use crate::sources::{stand_of, DimView, FrameSources, InstBuf, Light};
use pcore::types::DimKind;
use render::graphics::{LightShadows, ToneMap};
use render::particles::PKind;
use std::collections::HashSet;
use web_sys::{WebGl2RenderingContext as Gl, WebGlTexture};

struct Cand<'l> {
    l: &'l Light,
    key: String,
    score: f64,
}

impl<S: FrameSources> LitRenderer<S> {
    pub(super) fn passes(&mut self, f: &LitFrame<S::Dim, S::Obj>, v: &View) -> Result<(), String> {
        let g = f.gfx;
        let gl = self.gl.clone();
        let (cr, cast_r, s, tex_s, cpx, depth) = (&v.cr, v.cast_r, v.s, v.tex_s, self.cpx, v.depth);
        let (iw, ih, up, bd) = (v.iw, v.ih, v.up, v.bd);
        let lay = &v.lay;
        let mood = &v.mood;
        let sdir = &v.sdir;
        let sun = v.sun;
        let shadows_on = v.shadows_on;
        let d = self.dims.get(&v.d_id).expect("prepared");

        // ---- world-space shadow caster height map (R = props / characters, G = terrain)
        if shadows_on || g.terrain_shadows {
            let (cw, ch) = ((cr.x1 - cr.x0) * cast_r, (cr.y1 - cr.y0) * cast_r);
            gl.bind_framebuffer(Gl::FRAMEBUFFER, self.cast_fbo.as_ref());
            gl.viewport(0, 0, cw as i32, ch as i32);
            gl.clear_color(0.0, 0.0, 0.0, 0.0);
            gl.clear(Gl::COLOR_BUFFER_BIT);
            // the height of the ground: copied from the composed terrain (the map is a flat grid, so a
            // chunk is already a top-down picture of it)
            let pt = prog(&self.p_cast_blit);
            gl.use_program(Some(&pt.p));
            gl.uniform1i(pt.u("uA"), 0);
            gl.uniform1i(pt.u("uN"), 1);
            gl.uniform1i(pt.u("uT"), 2);
            gl.uniform1i(pt.u("uLift"), 3);
            gl.uniform1i(pt.u("uStacks"), 4);
            gl.uniform2f(pt.u("uSunXY"), sdir[0] as f32, sdir[1] as f32);
            gl.uniform1i(pt.u("uStackOn"), i32::from(d.art.is_some()));
            gl.active_texture(Gl::TEXTURE4);
            gl.bind_texture(Gl::TEXTURE_2D, Some(d.art.as_ref().map_or(&d.lift_tex, |a| &a.stacks)));
            gl.active_texture(Gl::TEXTURE3);
            gl.bind_texture(Gl::TEXTURE_2D, Some(&d.lift_tex));
            gl.uniform2f(pt.u("uCastO"), cr.x0 as f32, cr.y0 as f32);
            gl.uniform1f(pt.u("uCastR"), cast_r as f32);
            gl.uniform1f(pt.u("uDepth"), depth as f32);
            gl.uniform1f(pt.u("uK"), (cast_r / (TILE_PX * tex_s)) as f32);
            gl.uniform2f(pt.u("uTex"), (cpx * tex_s) as f32, (cpx * tex_s) as f32);
            gl.uniform2f(pt.u("uTarget"), cw as f32, ch as f32);
            gl.bind_vertex_array(self.vao_empty.as_ref());
            for key in &v.visible {
                let c = d.chunks.get(key).expect("visible");
                gl.active_texture(Gl::TEXTURE0);
                gl.bind_texture(Gl::TEXTURE_2D, Some(&c.tex[0]));
                gl.active_texture(Gl::TEXTURE1);
                gl.bind_texture(Gl::TEXTURE_2D, Some(&c.tex[1]));
                gl.active_texture(Gl::TEXTURE2);
                gl.bind_texture(Gl::TEXTURE_2D, Some(&c.tex[3]));
                gl.uniform2f(pt.u("uOff"), ((c.cx * cpx / TILE_PX - cr.x0) * cast_r) as f32, (((c.cy * cpx - lay.top) / TILE_PX - cr.y0) * cast_r) as f32);
                gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);
            }
            if shadows_on && (self.cast_inst.n > 0 || self.cast_char_inst.n > 0) {
                gl.enable(Gl::BLEND);
                gl.blend_equation(Gl::MAX);
                gl.blend_func(Gl::ONE, Gl::ONE);
                let draw_cast = |buf: &InstBuf, top: &WebGlTexture, alb: &WebGlTexture, texels_per_px: f64| {
                    if buf.n == 0 {
                        return;
                    }
                    let pc = prog(&self.p_caster);
                    gl.use_program(Some(&pc.p));
                    gl.active_texture(Gl::TEXTURE0);
                    gl.bind_texture(Gl::TEXTURE_2D, Some(top));
                    gl.active_texture(Gl::TEXTURE1);
                    gl.bind_texture(Gl::TEXTURE_2D, Some(alb));
                    gl.uniform1i(pc.u("uTop"), 0);
                    gl.uniform1i(pc.u("uA"), 1);
                    gl.uniform2f(pc.u("uOff"), (-cr.x0 * cast_r) as f32, (-cr.y0 * cast_r) as f32);
                    gl.uniform1f(pc.u("uK"), (cast_r / TILE_PX) as f32);
                    gl.uniform1f(pc.u("uS"), texels_per_px as f32);
                    gl.uniform1f(pc.u("uDepth"), depth as f32);
                    gl.uniform2f(pc.u("uTarget"), cw as f32, ch as f32);
                    gl.bind_vertex_array(self.vao_sprite.as_ref());
                    gl.bind_buffer(Gl::ARRAY_BUFFER, self.inst_buf.as_ref());
                    gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &js_sys::Float32Array::from(buf.used()), Gl::DYNAMIC_DRAW);
                    gl.draw_arrays_instanced(Gl::TRIANGLE_STRIP, 0, 4, buf.n as i32);
                    gl.bind_vertex_array(None);
                };
                let spr_scale = self.spr.as_ref().and_then(|s| s.scale).unwrap_or(1.0);
                draw_cast(&self.cast_inst, &self.spr_tex[3], &self.spr_tex[0], spr_scale);
                draw_cast(&self.cast_char_inst, &self.char_tex[3], &self.char_tex[0], tex_s);
                gl.blend_equation(Gl::FUNC_ADD);
                gl.disable(Gl::BLEND);
            }
        }

        // ---- sun shadow maps: what shadows each point of the caster map, for the sun and (soft edges) a
        // little to either side of it. Built once per caster texel, so lighting reads a texel per pixel.
        let shadow_any = (shadows_on || g.terrain_shadows) && s >= 3.0 && (mood.shadow_len > 0.0 || mood.outdoor);
        let shadow_soft = (g.shadow_softness + sun.map_or(0.0, |sn| sn.night * 0.6)).min(1.0);
        if shadow_any && sdir[2] > 0.02 {
            self.sun_shadows(v, shadow_soft);
        }

        // ---- pass B: lighting
        let d = self.dims.get(&v.d_id).expect("prepared");
        let gd = v.gd_id.as_ref().map(|id| self.dims.get(id).expect("prepared"));
        gl.bind_framebuffer(Gl::FRAMEBUFFER, self.lit_fbo.as_ref());
        gl.viewport(0, 0, iw as i32, ih as i32);
        let pl = prog(&self.p_light);
        gl.use_program(Some(&pl.p));
        for i in 0..4 {
            gl.active_texture(Gl::TEXTURE0 + i as u32);
            gl.bind_texture(Gl::TEXTURE_2D, Some(&self.g_tex[i]));
        }
        gl.active_texture(Gl::TEXTURE4);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&d.mask));
        gl.active_texture(Gl::TEXTURE5);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&gd.unwrap_or(d).ov_tex[0]));
        let u1i = |n: &str, x: i32| gl.uniform1i(pl.u(n), x);
        let u1f = |n: &str, x: f64| gl.uniform1f(pl.u(n), x as f32);
        let u2f = |n: &str, x: f64, y: f64| gl.uniform2f(pl.u(n), x as f32, y as f32);
        let u3fv = |n: &str, x: &[f64]| gl.uniform3fv_with_f32_array(pl.u(n), &f32s(x));
        u1i("gA", 0);
        u1i("gN", 1);
        u1i("gE", 2);
        u1i("gT", 3);
        u1i("uMask", 4);
        u1i("uStacks", 12);
        u1i("uStackOn", i32::from(d.art.is_some()));
        gl.active_texture(Gl::TEXTURE12);
        gl.bind_texture(Gl::TEXTURE_2D, Some(d.art.as_ref().map_or(&d.lift_tex, |a| &a.stacks)));
        u1i("uGhost", 5);
        u2f("uOff", v.off_x, v.off_y);
        u1f("uK", v.k);
        u1f("uTop", lay.top);
        u2f("uIS", iw, ih);
        u3fv("uKeyDir", sdir);
        u3fv("uKeyCol", sun.map_or(&mood.key_col, |sn| &sn.key_col));
        let at: &[f64] = sun.map_or(&[1.0, 1.0, 1.0], |sn| &sn.amb_tint);
        let am = sun.map_or(1.0, |sn| sn.amb);
        let (t, b) = (&mood.amb_top, &mood.amb_bot);
        gl.uniform3f(pl.u("uAmbTop"), (t[0] * at[0] * am) as f32, (t[1] * at[1] * am) as f32, (t[2] * at[2] * am) as f32);
        gl.uniform3f(pl.u("uAmbBot"), (b[0] * at[0] * am) as f32, (b[1] * at[1] * am) as f32, (b[2] * at[2] * am) as f32);
        gl.active_texture(Gl::TEXTURE6);
        gl.bind_texture(Gl::TEXTURE_2D, self.cast_tex.as_ref());
        u1i("uCast", 6);
        u2f("uCastO", cr.x0, cr.y0);
        u1f("uCastR", cast_r);
        u2f("uCastSize", (cr.x1 - cr.x0) * cast_r, (cr.y1 - cr.y0) * cast_r);
        u3fv("uSun", sdir);
        for m in 0..3 {
            gl.active_texture(Gl::TEXTURE8 + m as u32);
            gl.bind_texture(Gl::TEXTURE_2D, Some(&self.sh_tex[m]));
        }
        u1i("uSh0", 8);
        u1i("uSh1", 9);
        u1i("uSh2", 10);
        u1f("uShadowMode", if shadow_any { 1.0 } else { 0.0 });
        u1f("uDepth", depth);
        u1f("uShadowStr", g.shadow_strength * sun.map_or(1.0, |sn| sn.shadow_k));
        u1f("uShadowSoft", shadow_soft);
        u1f("uTerrainSh", if g.terrain_shadows { 1.0 } else { 0.0 });
        u1f("uContact", g.contact_shadows);
        u1f("uAmbK", g.ambient);
        u1f("uSunK", g.sun_strength);
        u1f("uPointK", g.point_lights * (0.5 + 0.7 * v.night));
        u1f("uSea", if f.dim.kind() == DimKind::Overworld { 1.0 } else { 0.0 });
        let mut sea = self.sea_avg_cached();
        let d = self.dims.get(&v.d_id).expect("prepared");
        if d.art.is_some() {
            // the sea is the art's: its texture's detail over the sea's shading, as the atlas's deep water
            sea = render::terrain_art::ocean_rgb();
        }
        let gd = v.gd_id.as_ref().map(|id| self.dims.get(id).expect("prepared"));
        let pl = prog(&self.p_light);
        let u1i = |n: &str, x: i32| gl.uniform1i(pl.u(n), x);
        let u1f = |n: &str, x: f64| gl.uniform1f(pl.u(n), x as f32);
        let u2f = |n: &str, x: f64, y: f64| gl.uniform2f(pl.u(n), x as f32, y as f32);
        let u3fv = |n: &str, x: &[f64]| gl.uniform3fv_with_f32_array(pl.u(n), &f32s(x));
        u3fv("uSeaAvg", &sea);
        gl.active_texture(Gl::TEXTURE7);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&d.ov_tex[0]));
        u1i("uOvA", 7);
        u1f("uOvP", d.ov.opx);
        u1f("uOvTop", d.ov.top_t);
        u2f("uOvSize", d.ov.w, d.ov.h);
        u1f("uFogDark", g.fog_darkness);
        u1f("uFogDesat", g.fog_desaturation);
        u1f("uWaterK", g.water);
        u1f("uFoamK", g.water_foam);
        u1f("uGlintK", g.water_glint);
        u1f("uTexS", tex_s);
        gl.uniform4f(pl.u("uGlintP"), g.water_glint_density as f32, (16.0 / g.water_glint_size.max(1.0)) as f32, g.water_glint_crest as f32, g.water_glint_low_sun as f32);
        u1f("uGlintPL", g.water_glint_lights);
        u3fv("uBg0", &mood.bg0);
        u3fv("uBg1", &mood.bg1);
        u3fv("uFogTint", &mood.fog_tint);
        u3fv("uGhostTint", &mood.ghost_tint);
        u1f("uTime", f.t);
        u1f("uMotion", if f.motion { 1.0 } else { 0.0 });
        u1f("uFresh", f.fresh);
        u1f("uHdr", if self.hdr { 1.0 } else { 0.5 });
        u1f("uRock", mood.rock);
        gl.active_texture(Gl::TEXTURE11);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&d.lift_tex));
        u1i("uLift", 11);
        if let Some(gd) = gd {
            // blur level: about 2 css px of the ghost overview per screen px
            let g_scale = gd.ov.opx / TILE_PX;
            let lod = libm::log2(((gd.ov.opx * 3.0) / (s / 4.0).max(0.5)).max(1.0)).max(0.0);
            gl.uniform4f(pl.u("uGhost0"), 1.0, gd.lay.top as f32, g_scale as f32, lod as f32);
            u2f("uGhostSize", gd.ov.w, gd.ov.h);
        } else {
            gl.uniform4f(pl.u("uGhost0"), 0.0, 0.0, 1.0, 0.0);
            u2f("uGhostSize", 1.0, 1.0);
        }
        let nl = self.choose_lights(f, v);
        let pl = prog(&self.p_light);
        // point-light shadows for the strongest lights when zoomed in (faded in around the zoom threshold)
        let ls_n = match g.light_shadows {
            LightShadows::Off => 0,
            LightShadows::Nearest4 => nl.min(4),
            LightShadows::Nearest8 => nl.min(8),
            LightShadows::All => nl,
        };
        let ls_k = if ls_n != 0 { ((s - g.light_shadows_zoom + 3.0) / 6.0).clamp(0.0, 1.0) } else { 0.0 };
        gl.uniform1i(pl.u("uLSN"), if ls_k > 0.0 { ls_n as i32 } else { 0 });
        gl.uniform1f(pl.u("uCastOn"), if shadows_on || g.terrain_shadows { 1.0 } else { 0.0 });
        gl.uniform1f(pl.u("uLSK"), ls_k as f32);
        gl.uniform1f(pl.u("uLSSoft"), g.light_shadows_softness as f32);
        gl.uniform4fv_with_f32_array(pl.u("uLP"), &self.lp);
        gl.uniform4fv_with_f32_array(pl.u("uLC"), &self.lc);
        gl.uniform1i(pl.u("uNL"), nl as i32);
        gl.bind_vertex_array(self.vao_empty.as_ref());
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);

        self.particles(f, v);
        self.bloom_and_composite(f, v, iw, ih, up, bd);
        Ok(())
    }

    /// The sun shadow maps (see `passes`).
    fn sun_shadows(&self, v: &View, shadow_soft: f64) {
        let gl = &self.gl;
        let (cr, cast_r, sdir) = (&v.cr, v.cast_r, &v.sdir);
        let (cw, ch) = ((cr.x1 - cr.x0) * cast_r, (cr.y1 - cr.y0) * cast_r);
        let pq = prog(&self.p_sun_shadow);
        gl.use_program(Some(&pq.p));
        gl.uniform1i(pq.u("uSrc"), 0);
        gl.uniform2f(pq.u("uSize"), cw as f32, ch as f32);
        gl.bind_vertex_array(self.vao_empty.as_ref());
        gl.viewport(0, 0, cw as i32, ch as i32);
        gl.active_texture(Gl::TEXTURE0);
        let (px, py) = (-sdir[1], sdir[0]);
        // what can receive a shadow: the view (in caster texels), and below it what stands up into it
        let (rx0, rx1) = ((v.wx0 - v.receiver_pad - cr.x0) * cast_r, (v.wx1 + v.receiver_pad - cr.x0) * cast_r);
        let (ry0, ry1) = ((v.wy0 - v.receiver_pad - cr.y0) * cast_r, (v.wy1 + v.receiver_pad.max(6.0) - cr.y0) * cast_r);
        gl.enable(Gl::SCISSOR_TEST);
        let dirs: &[f64] = if shadow_soft > 0.0 { &[0.0, 0.08, -0.08] } else { &[0.0] };
        for (m, &a) in dirs.iter().enumerate() {
            let (x, y, z) = (sdir[0] + px * a * shadow_soft, sdir[1] + py * a * shadow_soft, sdir[2]);
            let lxy = libm::hypot(x, y);
            if lxy < 1e-3 {
                // the sun straight overhead: nothing is in shadow
                gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.sh_fbo[m]));
                gl.disable(Gl::SCISSOR_TEST);
                gl.clear_color(0.0, 0.0, 0.0, 0.0);
                gl.clear(Gl::COLOR_BUFFER_BIT);
                gl.enable(Gl::SCISSOR_TEST);
                continue;
            }
            let (tan_e, dx, dy) = (z / lxy, x / lxy, y / lxy);
            let max_t = v.shadow_reach;
            // offsets in tiles: one texel, then doubling the reach, then whatever is left of maxT
            let mut offs = vec![1.0 / cast_r];
            let mut reach = 1.0 / cast_r;
            while reach * 2.0 <= max_t {
                offs.push(reach);
                reach *= 2.0;
            }
            if max_t - reach > 1e-4 {
                offs.push(max_t - reach);
            }
            // ping-pong between the scratch map and map m, ending in m. Each pass only fills what is
            // read later: the view, carried toward the sun by the reach of the passes still to come.
            let mut dst = if offs.len() % 2 == 1 { m } else { 3 };
            let mut src: &WebGlTexture = self.cast_tex.as_ref().expect("made in init");
            let mut rest = offs.iter().fold(0.0, |a, b| a + b);
            for (j, &o) in offs.iter().enumerate() {
                rest -= o;
                let (ex, ey) = (dx * rest * cast_r, dy * rest * cast_r);
                let x0 = ((rx0 + ex.min(0.0)).floor() - 2.0).max(0.0);
                let x1 = cw.min((rx1 + ex.max(0.0)).ceil() + 2.0);
                let y0 = ((ry0 + ey.min(0.0)).floor() - 2.0).max(0.0);
                let y1 = ch.min((ry1 + ey.max(0.0)).ceil() + 2.0);
                gl.scissor(x0 as i32, y0 as i32, (x1 - x0).max(0.0) as i32, (y1 - y0).max(0.0) as i32);
                gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.sh_fbo[dst]));
                gl.bind_texture(Gl::TEXTURE_2D, Some(src));
                gl.uniform1i(pq.u("uFirst"), if j == 0 { 1 } else { 0 });
                gl.uniform2f(pq.u("uStep"), (dx * o * cast_r) as f32, (dy * o * cast_r) as f32);
                gl.uniform1f(pq.u("uDrop"), ((o * tan_e * CU) / 255.0) as f32);
                gl.draw_arrays(Gl::TRIANGLES, 0, 3);
                src = &self.sh_tex[dst];
                dst = if dst == 3 { m } else { 3 };
            }
        }
        gl.disable(Gl::SCISSOR_TEST);
    }

    /// lights: spatial-grid query around the view; the ones with the largest on-screen contribution win
    /// (with hysteresis), and lights entering / leaving the active set fade over ~0.4 s. A light that
    /// cannot reach any visible pixel (further outside the view than its radius) is dropped at once.
    /// Fills `lp` / `lc`; returns how many are on.
    fn choose_lights(&mut self, f: &LitFrame<S::Dim, S::Obj>, v: &View) -> usize {
        let g = f.gfx;
        if self.light_dim.as_deref() != Some(v.d_id.as_str()) {
            self.light_w.clear();
            self.light_dim = Some(v.d_id.clone());
        }
        if v.s < 5.0 {
            return 0;
        }
        let lay = &v.lay;
        let (wx0, wx1, wy0, wy1) = (v.vx0 / TILE_PX, v.vx1 / TILE_PX, (v.vy0 - lay.top) / TILE_PX, (v.vy1 - lay.top) / TILE_PX + 2.0);
        let d = self.dims.get(&v.d_id).expect("prepared");
        let grid_lights = self.src.query_lights(&d.lights, wx0, wy0, wx1, wy1);
        let mut cand: Vec<Cand> = vec![];
        let mut seen: HashSet<String> = HashSet::new();
        for l in grid_lights.iter().chain(f.lights.iter()) {
            let ly = l.y - l.z;
            if l.x + l.r < wx0 || l.x - l.r > wx1 || ly + l.r < wy0 || ly - l.r > wy1 {
                continue;
            }
            let key = l.id.clone().unwrap_or_else(|| format!("{},{},{}", l.x, l.y, l.z));
            if !seen.insert(key.clone()) {
                continue;
            }
            let cov = ((wx1.min(l.x + l.r) - wx0.max(l.x - l.r)) * (wy1.min(ly + l.r) - wy0.max(ly - l.r))) / (4.0 * l.r * l.r);
            let prev = self.light_w.get(&key).copied().unwrap_or(0.0);
            let score = (l.c[0] + l.c[1] + l.c[2]) * l.r * l.r * cov.max(0.05) * (if prev > 0.0 { 1.35 } else { 1.0 });
            cand.push(Cand { l, key, score });
        }
        cand.sort_by(|a, b| b.score.total_cmp(&a.score));
        let max_n = ((MAX_LIGHTS - 4) as f64).min(g.max_lights);
        let step = if f.motion { f.dt / 0.4 } else { 1.0 };
        let mut act: Vec<(&Light, f64, f64)> = vec![];
        for (k, c) in cand.iter().enumerate() {
            let prev = self.light_w.get(&c.key).copied().unwrap_or(0.0);
            let w = if (k as f64) < max_n { (prev + step).min(1.0) } else { (prev - step).max(0.0) };
            if w > 0.0 {
                self.light_w.insert(c.key.clone(), w);
                act.push((c.l, w, c.score));
            } else {
                self.light_w.remove(&c.key);
            }
        }
        self.light_w.retain(|key, _| seen.contains(key)); // off screen: gone at once
        act.sort_by(|a, b| (b.2 * b.1).total_cmp(&(a.2 * a.1)));
        let nl = MAX_LIGHTS.min(act.len());
        // A light's height is given above the ground under it as the map has it; lighting is in the
        // world's terms, where the ground's level counts the layer's depth times over (as in the
        // caster map: a room's walls stand two tiles tall), and the light keeps its height above it.
        let tw = (lay.w / TILE_PX) as i64;
        let ground_at = |x: f64, y: f64| {
            let (tx, ty) = (x.floor() as i64, y.floor() as i64);
            if tx < 0 || ty < 0 || tx >= tw {
                0.0
            } else {
                stand_of(lay, (ty * tw + tx) as f64) / TILE_PX
            }
        };
        for (i, &(l, w, _)) in act.iter().take(nl).enumerate() {
            let z = l.z + ground_at(l.x, l.y) * (v.depth - 1.0);
            for (j, x) in [l.x, l.y, z, l.r].into_iter().enumerate() {
                self.lp[i * 4 + j] = x as f32;
            }
            for (j, x) in [l.c[0] * w, l.c[1] * w, l.c[2] * w, l.pulse].into_iter().enumerate() {
                self.lc[i * 4 + j] = x as f32;
            }
        }
        self.stats.lights_active = nl;
        nl
    }

    /// particles (additive, feed the bloom)
    fn particles(&mut self, f: &LitFrame<S::Dim, S::Obj>, v: &View) {
        let Some(list) = f.particles else { return };
        if list.is_empty() {
            return;
        }
        let (s, k, up) = (v.s, v.k, v.up);
        let mut n = 0usize;
        let zs = ((s / 22.0).clamp(0.6, 2.2) * v.rs) / up;
        for p in list {
            if n >= 320 {
                break;
            }
            let u = p.life / p.max;
            let mut a = (u * 5.0).min(1.0).min((1.0 - u) * 4.0);
            match p.k {
                PKind::Firefly => a *= 0.55 + 0.45 * libm::sin(f.t * 4.0 + p.ph * 5.0),
                PKind::Glint | PKind::Sparkle => a *= libm::sin(u * std::f64::consts::PI) * 1.4,
                PKind::Wisp => a *= 0.12,
                _ => {}
            }
            let c = self.rgb(&p.col);
            let o = n * 7;
            let pd = &mut self.point_data;
            pd[o] = ((p.x * TILE_PX) * k + v.off_x) as f32;
            pd[o + 1] = ((p.y * TILE_PX + v.lay.top) * k + v.off_y) as f32;
            pd[o + 2] = ((if p.k == PKind::Wisp { p.size * 0.8 } else { p.size * 0.9 }) * zs).max(2.0) as f32;
            pd[o + 3] = (a.max(0.0) * (if matches!(p.k, PKind::Snow | PKind::Leaf) { 0.7 } else { 1.3 })) as f32;
            pd[o + 4] = c[0] as f32;
            pd[o + 5] = c[1] as f32;
            pd[o + 6] = c[2] as f32;
            n += 1;
        }
        if n > 0 {
            let gl = &self.gl;
            gl.enable(Gl::BLEND);
            gl.blend_func(Gl::ONE, Gl::ONE);
            let pp = prog(&self.p_point);
            gl.use_program(Some(&pp.p));
            gl.uniform2f(pp.u("uTarget"), v.iw as f32, v.ih as f32);
            gl.uniform1f(pp.u("uHdr"), if self.hdr { 1.0 } else { 0.5 });
            gl.bind_vertex_array(self.vao_point.as_ref());
            gl.bind_buffer(Gl::ARRAY_BUFFER, self.point_buf.as_ref());
            gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &js_sys::Float32Array::from(&self.point_data[..n * 7]), Gl::DYNAMIC_DRAW);
            gl.draw_arrays(Gl::POINTS, 0, n as i32);
            gl.bind_vertex_array(None);
            gl.disable(Gl::BLEND);
        }
    }

    /// bloom (quarter res), then the composite to the canvas (scaling the frame up, nearest texel)
    fn bloom_and_composite(&mut self, f: &LitFrame<S::Dim, S::Obj>, v: &View, iw: f64, ih: f64, up: f64, bd: f64) {
        let g = f.gfx;
        let gl = &self.gl;
        let mood = &v.mood;
        let (bw, bh) = ((iw / self.bd).ceil().max(1.0), (ih / self.bd).ceil().max(1.0));
        gl.viewport(0, 0, bw as i32, bh as i32);
        gl.bind_vertex_array(self.vao_empty.as_ref());
        gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.b_fbo[0]));
        let pbr = prog(&self.p_bright);
        gl.use_program(Some(&pbr.p));
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, self.lit_tex.as_ref());
        gl.uniform1i(pbr.u("uSrc"), 0);
        gl.uniform2f(pbr.u("uSrcSize"), iw as f32, ih as f32);
        gl.uniform1f(pbr.u("uBd"), bd as f32);
        gl.uniform1f(pbr.u("uThr"), (mood.bloom_thr * (g.bloom_threshold / 0.85)) as f32);
        gl.uniform1f(pbr.u("uExp"), (mood.exposure * g.exposure) as f32);
        gl.uniform1f(pbr.u("uHdr"), if self.hdr { 1.0 } else { 0.5 });
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        let pbl = prog(&self.p_blur);
        let blur = |src: usize, dst: usize, dx: f64, dy: f64| {
            gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&self.b_fbo[dst]));
            gl.use_program(Some(&pbl.p));
            gl.bind_texture(Gl::TEXTURE_2D, Some(&self.b_tex[src]));
            gl.uniform1i(pbl.u("uSrc"), 0);
            // (radius in bloom pixels, kept to the same size on the canvas: one bloom pixel was 4 canvas pixels)
            let rk = (g.bloom_radius * 4.0) / (bd * up);
            gl.uniform2f(pbl.u("uDir"), (dx * rk) as f32, (dy * rk) as f32);
            gl.uniform2f(pbl.u("uSize"), bw as f32, bh as f32);
            gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        };
        blur(0, 1, 1.0, 0.0);
        blur(1, 0, 0.0, 1.0);
        blur(0, 1, 2.5, 0.0);
        blur(1, 2, 0.0, 2.5);

        // ---- composite to the canvas (scaling the frame up, nearest texel)
        gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
        gl.viewport(0, 0, v.ow as i32, v.oh as i32);
        let pc = prog(&self.p_comp);
        gl.use_program(Some(&pc.p));
        gl.active_texture(Gl::TEXTURE0);
        gl.bind_texture(Gl::TEXTURE_2D, self.lit_tex.as_ref());
        gl.active_texture(Gl::TEXTURE1);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.b_tex[0]));
        gl.active_texture(Gl::TEXTURE2);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.b_tex[2]));
        gl.uniform1i(pc.u("uLit"), 0);
        gl.uniform1i(pc.u("uB1"), 1);
        gl.uniform1i(pc.u("uB2"), 2);
        gl.uniform2f(pc.u("uOut"), v.ow as f32, v.oh as f32);
        gl.uniform2f(pc.u("uIn"), iw as f32, ih as f32);
        gl.uniform3f(pc.u("uMap"), (1.0 / up) as f32, (v.off_x - v.off_x_out / up) as f32, (v.off_y - v.off_y_out / up) as f32);
        gl.uniform1f(pc.u("uHdr"), if self.hdr { 1.0 } else { 0.5 });
        gl.uniform1f(pc.u("uBloom"), (mood.bloom * g.bloom) as f32);
        gl.uniform1f(pc.u("uSat"), (mood.sat * g.saturation) as f32);
        gl.uniform1f(pc.u("uContrast"), (mood.contrast * g.contrast) as f32);
        gl.uniform1f(pc.u("uVig"), (mood.vig * g.vignette) as f32);
        gl.uniform1f(pc.u("uExp"), (mood.exposure * g.exposure) as f32);
        let tone = match g.tone_map {
            ToneMap::Filmic => 0,
            ToneMap::Reinhard => 1,
            ToneMap::Punchy => 2,
            ToneMap::None => 3,
        };
        gl.uniform1i(pc.u("uTone"), tone);
        gl.uniform1f(pc.u("uTime"), f.t as f32);
        gl.uniform1f(pc.u("uMotion"), if f.motion { 1.0 } else { 0.0 });
        gl.uniform1f(pc.u("uHaze"), mood.haze as f32);
        gl.uniform3fv_with_f32_array(pc.u("uShadowTint"), &f32s(&mood.shadow_tint));
        gl.uniform3fv_with_f32_array(pc.u("uHighTint"), &f32s(&mood.high_tint));
        gl.uniform3fv_with_f32_array(pc.u("uHazeCol"), &f32s(&mood.haze_col));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.bind_vertex_array(None);
        // (GL errors are looked for on the first frame and then every 600 frames, not every frame)
        if let Some(n) = self.err_check {
            self.err_check = Some(if n == 0 { 600 } else { n - 1 });
            if n == 0 {
                let e = gl.get_error();
                if e != 0 && !gl.is_context_lost() {
                    web_sys::console::warn_1(&format!("GL error 0x{e:x}").into());
                    self.err_check = None;
                }
            }
        }
    }
}
