//! Minimal WebGL2 helpers with resource accounting (so leaks are measurable). Port of gl.ts.

use std::cell::Cell;
use std::collections::HashMap;
use web_sys::{WebGl2RenderingContext as Gl, WebGlFramebuffer, WebGlProgram, WebGlShader, WebGlTexture, WebGlUniformLocation};

/// `glStats`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GlStats {
    pub textures: i64,
    pub framebuffers: i64,
    pub buffers: i64,
}

thread_local! {
    static STATS: Cell<GlStats> = const { Cell::new(GlStats { textures: 0, framebuffers: 0, buffers: 0 }) };
}

pub fn gl_stats() -> GlStats {
    STATS.with(Cell::get)
}

pub fn count(f: impl FnOnce(&mut GlStats)) {
    STATS.with(|s| {
        let mut v = s.get();
        f(&mut v);
        s.set(v);
    });
}

pub fn compile(gl: &Gl, vs: &str, fs: &str, name: &str) -> Result<WebGlProgram, String> {
    let mk = |ty: u32, src: &str| -> Result<WebGlShader, String> {
        let s = gl.create_shader(ty).ok_or("createShader failed")?;
        gl.shader_source(&s, src);
        gl.compile_shader(&s);
        if !gl.get_shader_parameter(&s, Gl::COMPILE_STATUS).as_bool().unwrap_or(false) && !gl.is_context_lost() {
            let log = gl.get_shader_info_log(&s).unwrap_or_default();
            gl.delete_shader(Some(&s));
            return Err(format!("{name} {}: {log}", if ty == Gl::VERTEX_SHADER { "vs" } else { "fs" }));
        }
        Ok(s)
    };
    let p = gl.create_program().ok_or("createProgram failed")?;
    let v = mk(Gl::VERTEX_SHADER, vs)?;
    let f = mk(Gl::FRAGMENT_SHADER, fs)?;
    gl.attach_shader(&p, &v);
    gl.attach_shader(&p, &f);
    gl.link_program(&p);
    gl.delete_shader(Some(&v));
    gl.delete_shader(Some(&f));
    if !gl.get_program_parameter(&p, Gl::LINK_STATUS).as_bool().unwrap_or(false) && !gl.is_context_lost() {
        return Err(format!("{name} link: {}", gl.get_program_info_log(&p).unwrap_or_default()));
    }
    Ok(p)
}

/// `Prog`: a program and its uniforms by name (arrays without their `[0]`)
pub struct Prog {
    pub p: WebGlProgram,
    u: HashMap<String, Option<WebGlUniformLocation>>,
}

impl Prog {
    /// `p.u[name]` (None where the program has no such uniform)
    pub fn u(&self, name: &str) -> Option<&WebGlUniformLocation> {
        self.u.get(name).and_then(Option::as_ref)
    }
}

pub fn program(gl: &Gl, vs: &str, fs: &str, name: &str) -> Result<Prog, String> {
    let p = compile(gl, vs, fs, name)?;
    let mut u = HashMap::new();
    let n = gl.get_program_parameter(&p, Gl::ACTIVE_UNIFORMS).as_f64().unwrap_or(0.0) as u32;
    for i in 0..n {
        let info = gl.get_active_uniform(&p, i).ok_or("getActiveUniform failed")?;
        let full = info.name();
        let name2 = full.strip_suffix("[0]").unwrap_or(&full).to_owned();
        u.insert(name2, gl.get_uniform_location(&p, &full));
    }
    Ok(Prog { p, u })
}

/// `texture(...)` options; None = the TS default
#[derive(Clone, Copy, Default)]
pub struct TexOpts<'a> {
    pub internal: Option<u32>,
    pub format: Option<u32>,
    pub ty: Option<u32>,
    pub data: Option<&'a [u8]>,
    pub min: Option<u32>,
    pub mag: Option<u32>,
}

pub fn texture(gl: &Gl, w: f64, h: f64, opts: TexOpts) -> WebGlTexture {
    let t = gl.create_texture().expect("createTexture");
    count(|s| s.textures += 1);
    gl.bind_texture(Gl::TEXTURE_2D, Some(&t));
    define_texture(gl, w, h, opts);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MIN_FILTER, opts.min.unwrap_or(Gl::NEAREST) as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_MAG_FILTER, opts.mag.unwrap_or(Gl::NEAREST) as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE as i32);
    gl.tex_parameteri(Gl::TEXTURE_2D, Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE as i32);
    t
}

/// Define storage for the bound texture, also used to resize existing framebuffer attachments.
pub fn define_texture(gl: &Gl, w: f64, h: f64, opts: TexOpts) {
    let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
        Gl::TEXTURE_2D,
        0,
        opts.internal.unwrap_or(Gl::RGBA8) as i32,
        w as i32,
        h as i32,
        0,
        opts.format.unwrap_or(Gl::RGBA),
        opts.ty.unwrap_or(Gl::UNSIGNED_BYTE),
        opts.data,
    );
}

pub fn del_texture(gl: &Gl, t: Option<&WebGlTexture>) {
    let Some(t) = t else { return };
    gl.delete_texture(Some(t));
    count(|s| s.textures -= 1);
}

pub fn framebuffer(gl: &Gl, attachments: &[&WebGlTexture]) -> Result<WebGlFramebuffer, String> {
    make_framebuffer(gl, attachments, true)
}

/// The screen G-buffer already validated the four RGBA8 color attachments on this context.
/// Rechecking the same configuration for every terrain chunk stalls until queued GPU work finishes.
pub fn chunk_framebuffer(gl: &Gl, attachments: &[&WebGlTexture]) -> Result<WebGlFramebuffer, String> {
    make_framebuffer(gl, attachments, false)
}

fn make_framebuffer(gl: &Gl, attachments: &[&WebGlTexture], validate: bool) -> Result<WebGlFramebuffer, String> {
    let f = gl.create_framebuffer().ok_or("createFramebuffer failed")?;
    count(|s| s.framebuffers += 1);
    gl.bind_framebuffer(Gl::FRAMEBUFFER, Some(&f));
    for (i, t) in attachments.iter().enumerate() {
        gl.framebuffer_texture_2d(Gl::FRAMEBUFFER, Gl::COLOR_ATTACHMENT0 + i as u32, Gl::TEXTURE_2D, Some(t), 0);
    }
    let bufs = js_sys::Array::new();
    for i in 0..attachments.len() {
        bufs.push(&(Gl::COLOR_ATTACHMENT0 + i as u32).into());
    }
    gl.draw_buffers(&bufs);
    let st = if validate { gl.check_framebuffer_status(Gl::FRAMEBUFFER) } else { Gl::FRAMEBUFFER_COMPLETE };
    gl.bind_framebuffer(Gl::FRAMEBUFFER, None);
    if st != Gl::FRAMEBUFFER_COMPLETE && !gl.is_context_lost() {
        del_framebuffer(gl, Some(&f));
        return Err(format!("framebuffer incomplete 0x{st:x}"));
    }
    Ok(f)
}

pub fn del_framebuffer(gl: &Gl, f: Option<&WebGlFramebuffer>) {
    let Some(f) = f else { return };
    gl.delete_framebuffer(Some(f));
    count(|s| s.framebuffers -= 1);
}
