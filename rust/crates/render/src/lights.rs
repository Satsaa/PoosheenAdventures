//! Port of `demo/src/render/lit/lights.ts`.
//! Point lights derived from the data, and per-dimension lighting moods.

use crate::compose::{variant, Layout, StaticFeatures};
use crate::objects::npc_color;
use crate::util::hex_rgb;
use bake::sheet::{AssetSheet, TILE_PX};
use canon::Canon;
use content::{entrance, gate_kind, interior, prop, tile};
use jsnum::math;
use pcore::types::{Dimension, DimKind, Dir, MapObject, ObjKind, Phase, PlaceStyle, World};
use std::collections::HashMap;

pub type Rgb = [f64; 3];

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Light {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub r: f64,
    pub c: Rgb,
    /** pulse speed (rad/s), 0 = steady */
    pub pulse: f64,
    /** stable identity for fading in / out of the active set */
    pub id: Option<String>,
}

/// Uniform grid over a dimension so huge worlds only look at the lights near the view.
pub struct LightGrid {
    // (looked up by cell only, never iterated)
    cells: HashMap<i64, Vec<Light>>,
    pub cell: f64,
}

impl LightGrid {
    /// (`cell` is 16 in the TS by default)
    pub fn new(lights: Vec<Light>, cell: f64) -> Self {
        let mut cells: HashMap<i64, Vec<Light>> = HashMap::new();
        for l in lights {
            let k = math::floor(l.x / cell) + math::floor(l.y / cell) * 65536.0;
            cells.entry(k as i64).or_default().push(l);
        }
        Self { cells, cell }
    }
    pub fn query(&self, x0: f64, y0: f64, x1: f64, y1: f64, mut cb: impl FnMut(&Light)) {
        let (c, m) = (self.cell, 6.0); // lights reach a few tiles beyond their cell
        let mut cy = math::floor((y0 - m) / c);
        while cy <= math::floor((y1 + m) / c) {
            let mut cx = math::floor((x0 - m) / c);
            while cx <= math::floor((x1 + m) / c) {
                if let Some(l) = self.cells.get(&((cx + cy * 65536.0) as i64)) {
                    for x in l {
                        cb(x);
                    }
                }
                cx += 1.0;
            }
            cy += 1.0;
        }
    }
}

fn l(x: f64, y: f64, z: f64, r: f64, c: Rgb, pulse: f64) -> Light {
    Light { x, y, z, r, c, pulse, id: None }
}

pub fn static_lights(dim: &Dimension, lay: &Layout, st: &StaticFeatures, sheet: &AssetSheet, seed: f64) -> Vec<Light> {
    let mut out: Vec<Light> = Vec::new();
    let (w, h) = (dim.w, dim.h);
    let (ground, deco) = (&dim.ground, &dim.deco);
    let under = dim.kind == DimKind::Underworld || dim.kind == DimKind::Interior;
    let n_variants = |d: u8| sheet.frames.get(&format!("d:{d}")).map_or(2.0, |l| l.len() as f64);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let z = f64::from(lay.lift_px[i]) / TILE_PX;
            // the lights props carry (crystals by their variant's colour, glowing mushrooms underground)
            let Some(pl) = prop(deco[i]).and_then(|p| p.light) else { continue };
            if pl.under && !under {
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            if let Some(colors) = pl.colors {
                let v = variant(xf, yf, seed + f64::from(deco[i]) * 7.0, n_variants(deco[i]));
                let c = colors[(v % colors.len() as f64) as usize];
                let k = pl.k.unwrap();
                out.push(l(xf + pl.at[0], yf + pl.at[1], z + pl.at[2], pl.r, [c[0] * k, c[1] * k, c[2] * k], pl.pulse));
            } else {
                let c = pl.c.unwrap();
                out.push(l(xf + pl.at[0], yf + pl.at[1], z + pl.at[2], pl.r, [c[0], c[1], c[2]], pl.pulse));
            }
        }
    }
    // lava (whatever ground glows): one light per 3x3 block with enough of it
    for by in (0..h).step_by(3) {
        for bx in (0..w).step_by(3) {
            let (mut n, mut sx, mut sy, mut sz) = (0.0, 0.0, 0.0, 0.0);
            for y in by..h.min(by + 3) {
                for x in bx..w.min(bx + 3) {
                    if tile(ground[y * w + x]).glows {
                        n += 1.0;
                        sx += x as f64;
                        sy += y as f64;
                        sz += f64::from(lay.lift_px[y * w + x]);
                    }
                }
            }
            // lava glows from its surface, not from head height like a torch on a wall: the light sits just
            // above the lava, so it washes up the walls and props around it and skims the floor
            if n >= 2.0 {
                out.push(l(sx / n + 0.5, sy / n + 0.5, sz / n / TILE_PX + 0.1, 3.0 + n * 0.12, [1.6, 0.55, 0.15], 1.3));
            }
        }
    }
    for &[x, y, z] in &st.windows {
        out.push(l(x, y, z, 1.9, [0.95, 0.58, 0.26], 0.0));
    }
    for &[x, y, z] in &st.torches {
        out.push(l(x, y, z - 0.1, 5.0, [1.7, 0.9, 0.38], 9.0));
    }
    for (k, l) in out.iter_mut().enumerate() {
        l.id = Some(format!("s{k}"));
    }
    out
}

/// One object for `objectLights`: `{ o, done, z, alpha?, at? }`.
pub struct ObjLightIn<'a> {
    pub o: &'a MapObject,
    pub done: bool,
    pub z: f64,
    pub alpha: Option<f64>,
    /// where it is this frame (`at.x`, `at.y`)
    pub at: Option<(f64, f64)>,
}

/// lights carried by objects, depending on their done state (`night` is 0 in the TS by default)
pub fn object_lights(objs: &[ObjLightIn], night: f64) -> Vec<Light> {
    let mut out: Vec<Light> = Vec::new();
    for ObjLightIn { o, done, z, alpha, at } in objs {
        let (done, z) = (*done, *z);
        let n0 = out.len();
        let side_on = o.dir == Some(Dir::E) || o.dir == Some(Dir::W);
        // whatever walks or drifts carries its light along: `at` is where it is this frame
        let x = at.map_or(o.x, |a| a.0) + 0.5;
        let y = match at {
            Some(a) => a.1 + 0.55,
            None if side_on => o.y + 0.3,
            None => o.y + 0.55,
        };
        match o.kind {
            ObjKind::Entrance | ObjKind::Stairs => {
                let style = o.style.as_deref().filter(|s| !s.is_empty()).unwrap_or(if o.kind == ObjKind::Stairs { "stairs-down" } else { "house" });
                let e = PlaceStyle::from_name(style).and_then(entrance).unwrap_or_else(|| entrance(PlaceStyle::House).unwrap()).light;
                out.push(l(x, y + 0.2, z + 0.6, e.0, e.1, e.2));
            }
            ObjKind::Chest => {
                if !done {
                    out.push(l(x, y + 0.3, z + 0.6, 2.4, [1.6, 1.15, 0.35], 3.0));
                }
            }
            ObjKind::Npc => {
                let c = hex_rgb(npc_color(o));
                out.push(l(x, y + 0.3, z + 0.9, 2.2, [0.9 + c[0] / 600.0, 0.65 + c[1] / 700.0, 0.4 + c[2] / 900.0], 0.0));
            }
            ObjKind::Start => out.push(l(x, y + 0.2, z + 0.9, 3.6, [1.15, 1.05, 0.8], 1.2)),
            ObjKind::Source => out.push(l(x, y, z + 0.3, 1.5, [0.35, 0.7, 0.4], 0.0)),
            ObjKind::Enemy => {
                if o.enemy.as_deref() == Some("wisp") {
                    out.push(l(x, y, z + 0.7, 2.6, [0.4, 0.9, 1.4], 2.0));
                }
            }
            ObjKind::Boss => {
                if !done {
                    out.push(l(x, y + 0.2, z + 0.6, 3.6, [1.8, 0.2, 0.25], 2.0));
                }
            }
            ObjKind::Gate => {
                // (a waterfall's light stays on; a gate's goes out once it is open)
                if let Some(gl) = o.gate.and_then(gate_kind).and_then(|g| g.light) {
                    if !done || gl.always {
                        let f = match gl.by {
                            Some(Phase::Night) => night,
                            Some(Phase::Day) => 1.0 - night,
                            None => 1.0,
                        };
                        let c = if gl.by.is_some() { [gl.c[0] * f, gl.c[1] * f, gl.c[2] * f] } else { [gl.c[0], gl.c[1], gl.c[2]] };
                        out.push(l(x, y + gl.dy, z + gl.dz, gl.r, c, gl.pulse));
                    }
                }
            }
            ObjKind::Ledge => {}
        }
        for lt in &mut out[n0..] {
            lt.id = Some(format!("o:{}", o.id));
            if let Some(a) = alpha.filter(|&a| a < 1.0) {
                lt.c = [lt.c[0] * a, lt.c[1] * a, lt.c[2] * a];
            }
        }
    }
    out
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Mood {
    /** scene exposure (multiplied by the graphics setting) */
    pub exposure: f64,
    /** follows the time of day (outdoor dimensions) */
    pub outdoor: bool,
    pub key_dir: Rgb,
    pub key_col: Rgb,
    pub amb_top: Rgb,
    pub amb_bot: Rgb,
    pub bg0: Rgb,
    pub bg1: Rgb,
    pub fog_tint: Rgb,
    pub rock: f64,
    pub shadow_len: f64,
    pub bloom: f64,
    pub bloom_thr: f64,
    pub sat: f64,
    pub contrast: f64,
    pub vig: f64,
    pub shadow_tint: Rgb,
    pub high_tint: Rgb,
    pub haze: f64,
    pub haze_col: Rgb,
    pub ghost_tint: Rgb,
}

fn norm(v: Rgb) -> Rgb {
    let l = math::hypot(&v);
    [v[0] / l, v[1] / l, v[2] / l]
}

pub fn interior_style(world: &World, dim: &Dimension) -> String {
    for d in &world.dims {
        for o in &d.objects {
            if o.to.as_ref().is_some_and(|t| t.dim == dim.id) && o.kind == ObjKind::Entrance {
                if let Some(s) = o.style.as_deref().filter(|s| !s.is_empty() && *s != "exit") {
                    return s.to_owned();
                }
            }
        }
    }
    let id = dim.id.to_lowercase();
    if id.contains("shop") {
        "shop"
    } else if id.contains("sanct") {
        "sanctum"
    } else if id.contains("house") || id.contains("home") {
        "house"
    } else if id.contains("cave") {
        "cave"
    } else {
        "dungeon"
    }
    .to_owned()
}

pub fn mood_for(world: Option<&World>, dim: &Dimension) -> Mood {
    let base = Mood {
        exposure: 1.0,
        outdoor: true,
        key_dir: norm([-0.72, 0.38, 0.46]),
        key_col: [1.2, 0.8, 0.5],
        amb_top: [0.24, 0.28, 0.46],
        amb_bot: [0.1, 0.08, 0.15],
        bg0: [0.02, 0.04, 0.08],
        bg1: [0.04, 0.08, 0.14],
        fog_tint: [0.55, 0.62, 0.85],
        rock: 0.0,
        shadow_len: 3.0,
        bloom: 0.9,
        bloom_thr: 1.12,
        sat: 1.15,
        contrast: 1.08,
        vig: 1.1,
        shadow_tint: [0.1, 0.45, 0.55],
        high_tint: [1.05, 1.0, 0.9],
        haze: 0.05,
        haze_col: [1.0, 0.6, 0.3],
        ghost_tint: [0.5, 0.65, 1.0],
    };
    match dim.kind {
        DimKind::Underworld => Mood {
            exposure: 1.2,
            outdoor: false,
            key_dir: norm([-0.3, -0.2, 0.9]),
            key_col: [0.3, 0.24, 0.5],
            amb_top: [0.27, 0.22, 0.42],
            amb_bot: [0.1, 0.07, 0.15],
            bg0: [0.015, 0.01, 0.025],
            bg1: [0.03, 0.02, 0.045],
            rock: 1.0,
            shadow_len: 0.0,
            bloom: 1.25,
            bloom_thr: 0.55,
            sat: 1.25,
            shadow_tint: [0.35, 0.1, 0.55],
            haze: 0.0,
            high_tint: [1.05, 0.98, 1.0],
            ..base
        },
        DimKind::Sky => Mood {
            exposure: 0.72,
            key_dir: norm([-0.55, -0.15, 0.82]),
            key_col: [0.85, 0.72, 0.56],
            amb_top: [0.3, 0.36, 0.52],
            amb_bot: [0.14, 0.16, 0.26],
            bg0: [0.03, 0.07, 0.22],
            bg1: [0.2, 0.36, 0.7],
            shadow_len: 2.0,
            bloom: 0.55,
            bloom_thr: 1.15,
            shadow_tint: [0.1, 0.25, 0.6],
            haze: 0.06,
            haze_col: [0.7, 0.8, 1.0],
            ghost_tint: [0.45, 0.6, 1.1],
            ..base
        },
        DimKind::Interior => {
            let st = world.map_or_else(|| "dungeon".to_owned(), |w| interior_style(w, dim));
            let dark = Mood { exposure: 1.15, outdoor: false, key_dir: norm([-0.3, 0.2, 0.9]), shadow_len: 0.0, rock: 1.0, haze: 0.0, bg0: [0.012, 0.01, 0.018], bg1: [0.025, 0.02, 0.03], ..base };
            let m = PlaceStyle::from_name(&st).and_then(interior).unwrap_or_else(|| interior(PlaceStyle::Dungeon).unwrap()).mood;
            Mood {
                key_col: m.key_col,
                amb_top: m.amb_top,
                amb_bot: m.amb_bot,
                bloom: m.bloom,
                bloom_thr: m.bloom_thr,
                shadow_tint: m.shadow_tint,
                high_tint: m.high_tint.unwrap_or(dark.high_tint),
                ..dark
            }
        }
        DimKind::Overworld => base,
    }
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct Sun {
    /** direction toward the light (x east, y south, z up), normalized */
    pub dir: Rgb,
    pub key_col: Rgb,
    /** ambient multiplier and tint */
    pub amb: f64,
    pub amb_tint: Rgb,
    /** 0 = full day, 1 = deep night */
    pub night: f64,
    /** strength of the cast shadows (fades out at the sun/moon hand-over) */
    pub shadow_k: f64,
}

fn lerp3(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn sstep(a: f64, b: f64, v: f64) -> f64 {
    let t = math::min(1.0, math::max(0.0, (v - a) / (b - a)));
    t * t * (3.0 - 2.0 * t)
}

/// Sun and moon for a time of day in hours, continuous everywhere (also across 24 -> 0). The sun
/// rises in the east (6:00), stands high in the north at noon (shadows fall south, toward the
/// viewer) and sets in the west (18:00); the moon takes the opposite side of the same circle.
/// Key colour, strength and direction are weighted blends of both, so twilight (about 5-7 and
/// 17-19) cross-fades instead of switching; shadows fade out where sun and moon are equally weak.
pub fn sun_at(hours: f64) -> Sun {
    let ph = ((hours - 6.0) / 24.0) * math::PI * 2.0;
    let se = math::sin(ph); // sun height: 1 noon, -1 midnight
    let pos = |sign: f64| -> Rgb {
        let mut v = [math::cos(ph) * sign, (-0.8 * math::sin(ph) - 0.15) * sign, 1.15 * math::sin(ph) * sign];
        v[2] = math::max(0.12, v[2] + 0.1);
        let l = math::hypot3(v[0], v[1], v[2]);
        [v[0] / l, v[1] / l, v[2] / l]
    };
    // the sun fades out just below the horizon before the moon fades in: at the hand-over both weights
    // are zero, so the key light's direction can switch without any visible change
    let ws = sstep(-0.06, 0.32, se);
    let wm = sstep(0.06, 0.4, -se) * 0.85;
    let (sd, md) = (pos(1.0), pos(-1.0));
    let mut k = if ws + wm > 1e-4 { [sd[0] * ws + md[0] * wm, sd[1] * ws + md[1] * wm, sd[2] * ws + md[2] * wm] } else { [0.0, 0.0, 1.0] };
    k[2] = math::max(0.12, k[2]);
    let kl = math::hypot3(k[0], k[1], k[2]);
    let day = sstep(-0.22, 0.3, se);
    let low = 1.0 - sstep(0.02, 0.55, se); // warm near the horizon
    let sun_col = lerp3([1.2, 1.05, 0.88], [1.45, 0.66, 0.34], low);
    let moon_col = [0.26, 0.34, 0.6];
    Sun {
        dir: [k[0] / kl, k[1] / kl, k[2] / kl],
        key_col: [sun_col[0] * ws + moon_col[0] * wm, sun_col[1] * ws + moon_col[1] * wm, sun_col[2] * ws + moon_col[2] * wm],
        amb: 0.35 + 0.75 * day,
        amb_tint: lerp3([0.45, 0.6, 1.25], lerp3([1.0, 0.92, 0.95], [1.1, 0.85, 0.8], low), day),
        night: 1.0 - day,
        shadow_k: math::max(ws, wm * 0.6),
    }
}
