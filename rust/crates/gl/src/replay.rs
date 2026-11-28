//! Replays a capture of the TS renderer (`parity/ts/gl-capture.mjs`, `inputs.jsonl`) on the Rust
//! renderer, with [`GoldenSources`]: the same renderer calls, with the same arguments, and the same
//! results from the rest of the engine. The page records the GL calls of both (`parity/ts/gl-rec.js`).
//!
//! Lines: `{"k":"blob","sha","v"}` (a value stored once), `{"k":"dim","key","v"}`,
//! `{"k":"meta","key","v"}` (dimensions and their render data, by identity), and
//! `{"k":"ev","i","ev","now","a","src","pixels"}` (one renderer call: its name, `performance.now()`
//! during it, the blobs of its arguments and of its source results). Typed arrays over 1 MB are
//! written as their SHA-256; `bins` hands their bytes over.

use crate::frame::{Actor, Cam, Gfx, LitFrame, ObjDraw, Particle};
use crate::golden::{GoldenDim, GoldenObj, GoldenSources, Recorded};
use crate::sources::FrameSources;
use crate::renderer::LitRenderer;
use crate::sources::{DimMetaIn, Light, Sun};
use canon::serde_json::{self, Value};
use canon::{Canon, F32a, U8a};
use std::collections::HashMap;
use web_sys::HtmlCanvasElement;

#[derive(Canon, Default)]
struct GoldenMeta {
    ve: F32a,
    void_elev: f64,
}

#[derive(Canon, Default)]
struct GhostArgs {
    dim: u32,
    meta: u32,
}

#[derive(Canon, Default)]
struct ObjArgs {
    o: GoldenObj,
    done: bool,
    attach: bool,
    alpha: f64,
}

#[derive(Canon, Default)]
struct ParticleArgs {
    list: Vec<Particle>,
}

#[derive(Canon, Default)]
struct FrameArgs {
    dim: u32,
    meta: u32,
    cam: Cam,
    #[canon(rename = "cssW")]
    css_w: f64,
    #[canon(rename = "cssH")]
    css_h: f64,
    dpr: f64,
    t: f64,
    dt: f64,
    motion: bool,
    ghost: Option<GhostArgs>,
    objs: Vec<ObjArgs>,
    lights: Vec<Light>,
    particles: Option<ParticleArgs>,
    fresh: f64,
    actors: Vec<Actor>,
    gfx: Gfx,
    sun: Option<Sun>,
    rs_fix: Option<f64>,
}

#[derive(Canon, Default)]
struct MaskArgs {
    dim: u32,
    meta: u32,
    fog: U8a,
    fresh: U8a,
}

/// `bins(sha)`: the bytes of a big typed array of the capture
pub type Bins = Box<dyn Fn(&str) -> Option<Vec<u8>>>;

/// Sources a capture can be replayed on: [`GoldenSources`], or `crate::checked::CheckedSources`.
pub trait ReplaySources: FrameSources<Dim = GoldenDim, Obj = GoldenObj, World = ()> + Recorded {}
impl<S: FrameSources<Dim = GoldenDim, Obj = GoldenObj, World = ()> + Recorded> ReplaySources for S {}

/// See the module docs.
pub struct Replay<S: ReplaySources = GoldenSources> {
    canvas: HtmlCanvasElement,
    /// the sources, until the renderer is made
    src: Option<S>,
    r: Option<LitRenderer<S>>,
    /// the bytes of a typed array, by its SHA-256
    bins: Bins,
    blobs: HashMap<String, String>,
    dims: HashMap<u32, Box<GoldenDim>>,
    metas: HashMap<u32, GoldenMeta>,
}

/// Replace every `{"$ta", "n", "sha256"}` in `v` by `{"$ta", "n", "b64"}`, with the bytes from `bins`.
fn fill_big(v: &mut Value, bins: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<(), String> {
    match v {
        Value::Array(a) => a.iter_mut().try_for_each(|x| fill_big(x, bins)),
        Value::Object(o) => {
            if o.contains_key("$ta") {
                if let Some(sha) = o.get("sha256").and_then(Value::as_str).map(str::to_owned) {
                    use base64::Engine;
                    let bytes = bins(&sha).ok_or_else(|| format!("no bytes for {sha}"))?;
                    o.remove("sha256");
                    o.insert("b64".into(), Value::String(base64::engine::general_purpose::STANDARD.encode(bytes)));
                }
                return Ok(());
            }
            o.values_mut().try_for_each(|x| fill_big(x, bins))
        }
        _ => Ok(()),
    }
}

fn field<'a>(v: &'a Value, k: &str) -> Result<&'a Value, String> {
    v.get(k).ok_or_else(|| format!("line without {k}"))
}

impl<S: ReplaySources> Replay<S> {
    pub fn new(canvas: HtmlCanvasElement, bins: Bins, src: S) -> Self {
        Self { canvas, src: Some(src), r: None, bins, blobs: HashMap::new(), dims: HashMap::new(), metas: HashMap::new() }
    }

    /// the sources, once the renderer has them
    pub fn sources(&self) -> Option<&S> {
        self.r.as_ref().map(|r| &r.src)
    }

    /// the renderer's GL context, once made
    pub fn gl(&self) -> Option<&web_sys::WebGl2RenderingContext> {
        self.r.as_ref().map(|r| &r.gl)
    }

    fn value(&self, text: &str) -> Result<Value, String> {
        let mut v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        fill_big(&mut v, &*self.bins)?;
        Ok(v)
    }

    fn blob(&self, sha: &Value) -> Result<Value, String> {
        let sha = sha.as_str().ok_or("blob ref is not a string")?;
        self.value(self.blobs.get(sha).ok_or_else(|| format!("no blob {sha}"))?)
    }

    /// Take one line of `inputs.jsonl`; an event line runs one renderer call. Errors name what the
    /// Rust renderer did differently from the TS one.
    pub fn line(&mut self, text: &str) -> Result<(), String> {
        let head: Value = if text.starts_with("{\"k\":\"ev\"") { serde_json::from_str(text).map_err(|e| e.to_string())? } else { Value::Null };
        if head.is_null() {
            // {"k":"blob"|"dim"|"meta", ...}: split off the value without parsing it twice
            let v: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
            match v.get("k").and_then(Value::as_str) {
                Some("blob") => {
                    let sha = field(&v, "sha")?.as_str().ok_or("sha")?.to_owned();
                    self.blobs.insert(sha, field(&v, "v")?.to_string());
                }
                Some("dim") => {
                    let mut d = field(&v, "v")?.clone();
                    fill_big(&mut d, &*self.bins)?;
                    let key = u32::from_cv(field(&v, "key")?)?;
                    self.dims.insert(key, Box::new(GoldenDim::from_cv(&d)?));
                }
                Some("meta") => {
                    let mut d = field(&v, "v")?.clone();
                    fill_big(&mut d, &*self.bins)?;
                    let key = u32::from_cv(field(&v, "key")?)?;
                    self.metas.insert(key, GoldenMeta::from_cv(&d)?);
                }
                other => return Err(format!("unknown line kind {other:?}")),
            }
            return Ok(());
        }
        let ev = field(&head, "ev")?.as_str().ok_or("ev")?.to_owned();
        let now = f64::from_cv(field(&head, "now")?)?;
        pcore::env::install(pcore::env::Env { perf_now: Box::new(move || now), ..Default::default() });
        let args = self.blob(field(&head, "a")?)?;
        let src = match self.blob(field(&head, "src")?)? {
            Value::Array(a) => a,
            _ => return Err("src is not a list".into()),
        };
        if ev == "create" {
            let mut s = self.src.take().ok_or("made twice")?;
            s.load(src);
            self.r = LitRenderer::create(self.canvas.clone(), s);
            let r = self.r.as_mut().ok_or("the renderer could not be made")?;
            return errors(&ev, r.src.take_errors());
        }
        let r = self.r.as_mut().ok_or("no renderer")?;
        r.src.load(src);
        let res = match ev.as_str() {
            "setWorld" => {
                if let Some(w) = args.get("world") {
                    r.src.world(w);
                }
                r.set_world((), f64::from_cv(field(&args, "seed")?)?);
                Ok(())
            }
            "setResolution" => r.set_resolution(f64::from_cv(field(&args, "px")?)?),
            "resetTerrain" => {
                r.reset_terrain();
                Ok(())
            }
            "destroy" => {
                r.destroy();
                Ok(())
            }
            "setMask" => {
                let m = MaskArgs::from_cv(&args)?;
                let dim = self.dims.get(&m.dim).ok_or("unknown dim")?;
                let meta = self.metas.get(&m.meta).ok_or("unknown meta")?;
                r.set_mask(dim, DimMetaIn { ve: &meta.ve, void_elev: meta.void_elev }, &|i| m.fog[i] != 0, &|i| m.fresh[i] != 0);
                Ok(())
            }
            "render" => {
                let fa = FrameArgs::from_cv(field(&args, "f")?)?;
                let dim = self.dims.get(&fa.dim).ok_or("unknown dim")?;
                let meta = self.metas.get(&fa.meta).ok_or("unknown meta")?;
                let ghost = match &fa.ghost {
                    Some(g) => {
                        let gm = self.metas.get(&g.meta).ok_or("unknown meta")?;
                        Some((&**self.dims.get(&g.dim).ok_or("unknown dim")?, DimMetaIn { ve: &gm.ve, void_elev: gm.void_elev }))
                    }
                    None => None,
                };
                let f = LitFrame {
                    dim: &**dim,
                    meta: DimMetaIn { ve: &meta.ve, void_elev: meta.void_elev },
                    cam: fa.cam.clone(),
                    css_w: fa.css_w,
                    css_h: fa.css_h,
                    dpr: fa.dpr,
                    t: fa.t,
                    dt: fa.dt,
                    motion: fa.motion,
                    ghost,
                    objs: fa.objs.iter().map(|o| ObjDraw { o: &o.o, done: o.done, attach: o.attach, alpha: o.alpha }).collect(),
                    lights: &fa.lights,
                    particles: fa.particles.as_ref().map(|p| &p.list[..]),
                    fresh: fa.fresh,
                    actors: &fa.actors,
                    gfx: &fa.gfx,
                    sun: fa.sun.as_ref(),
                    rs_fix: fa.rs_fix,
                };
                r.render(&f)
            }
            other => Err(format!("unknown renderer call {other}")),
        };
        let mut errs = r.src.take_errors();
        if let Err(e) = res {
            errs.insert(0, e);
        }
        errors(&ev, errs)
    }
}

fn errors(ev: &str, errs: Vec<String>) -> Result<(), String> {
    if errs.is_empty() {
        Ok(())
    } else {
        Err(format!("{ev}: {}", errs.join("; ")))
    }
}
