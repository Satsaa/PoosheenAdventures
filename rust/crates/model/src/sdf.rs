//! The SDF half of `demo/src/render/bake/sdf.ts`: materials, the [`Model`] type and the distance
//! primitives models are built from (bake's `sdf` module holds the ray marcher that renders them).
//! Units: tiles. Tile footprint = [0,1] x [0,1] in (x east, y south), z up.

use std::rc::Rc;

/// `MAT`: material ids (emissive alpha)
#[allow(non_snake_case)]
pub mod MAT {
    pub const DIFFUSE: f64 = 0.0;
    pub const WATER: f64 = 1.0;
    pub const LAVA: f64 = 2.0;
    pub const CLOUD: f64 = 3.0;
    /// crystal, gold, metal: banded specular
    pub const GLOSS: f64 = 4.0;
    /// leaves, grass: soft wrap lighting
    pub const FOLIAGE: f64 = 5.0;
    /// albedo is multiplied by the instance tint (NPC clothes)
    pub const TINT: f64 = 6.0;
    /// falling water: animated streaks scrolling down
    pub const FALL: f64 = 7.0;
    /// surf foam: breathes in the shader
    pub const FOAM: f64 = 8.0;
    /// Ground-water texels that keep their own lighting when they extend into another map tile.
    pub const SEA: f64 = 9.0;
    pub const MARSH_POOL: f64 = 10.0;
}

/// A material.
#[derive(Clone, Debug, PartialEq)]
pub struct Mat {
    /// colour ramp dark -> light (3-5 steps); the baker picks a step, lighting does the rest
    pub ramp: &'static [&'static str],
    /// emitted colour 0..255 (constant)
    pub emit: Option<[f64; 3]>,
    /// MAT.* id
    pub id: Option<f64>,
    /// ramp-step bias (+ = lighter)
    pub bias: Option<f64>,
}

/// `{ ramp }`
pub const fn mat(ramp: &'static [&'static str]) -> Mat {
    Mat { ramp, emit: None, id: None, bias: None }
}

impl Mat {
    pub const fn id(mut self, id: f64) -> Self {
        self.id = Some(id);
        self
    }
    pub const fn emit(mut self, e: [f64; 3]) -> Self {
        self.emit = Some(e);
        self
    }
    pub const fn bias(mut self, b: f64) -> Self {
        self.bias = Some(b);
        self
    }
}

/// A distance (or material) function of a point.
pub type Sdf = Rc<dyn Fn(f64, f64, f64) -> f64>;

#[derive(Clone)]
pub struct Model {
    /// tiles of footprint covered (sprite width = (fw + 2*padX) * 16)
    pub fw: Option<f64>,
    pub fh: Option<f64>,
    /// tile units of horizontal padding on each side for overhanging shapes
    pub pad_x: Option<f64>,
    /// highest z reached (tiles)
    pub z_max: f64,
    /// lowest z (negative for pits)
    pub z_min: Option<f64>,
    pub sdf: Sdf,
    /// material index at a surface point
    pub mat: Sdf,
    pub mats: Vec<Mat>,
    /// extra per-pixel ramp noise amplitude (default 0.6)
    pub grain: Option<f64>,
}

/// A part of a model: its distance function and its material index.
pub type Part = (Sdf, f64);

/// `[f, m]`: a part
pub fn p(f: impl Fn(f64, f64, f64) -> f64 + 'static, m: f64) -> Part {
    (Rc::new(f), m)
}

// ---------------------------------------------------------------- primitives (all return distance)
pub fn sph(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, r: f64) -> f64 {
    libm::hypot(libm::hypot(x - cx, y - cy), z - cz) - r
}

/// `box(...)` with the default rounding r = 0
pub fn box0(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, bx: f64, by: f64, bz: f64) -> f64 {
    box_(x, y, z, cx, cy, cz, bx, by, bz, 0.0)
}

pub fn box_(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, bx: f64, by: f64, bz: f64, r: f64) -> f64 {
    let qx = (x - cx).abs() - bx + r;
    let qy = (y - cy).abs() - by + r;
    let qz = (z - cz).abs() - bz + r;
    libm::hypot(libm::hypot(qx.max(0.0), qy.max(0.0)), qz.max(0.0)) + qx.max(qy).max(qz).min(0.0) - r
}

/// vertical cylinder centred at (cx,cy) spanning z0..z1
pub fn cyl_z(x: f64, y: f64, z: f64, cx: f64, cy: f64, z0: f64, z1: f64, r: f64) -> f64 {
    let dr = libm::hypot(x - cx, y - cy) - r;
    let dz = (z0 - z).max(z - z1);
    dr.max(dz).min(0.0) + libm::hypot(dr.max(0.0), dz.max(0.0))
}

/// vertical cone: base radius r at z0, apex at z0+h
pub fn cone_z(x: f64, y: f64, z: f64, cx: f64, cy: f64, z0: f64, h: f64, r: f64) -> f64 {
    let q = libm::hypot(x - cx, y - cy);
    let t = (z - z0) / h;
    if t < 0.0 {
        return (z0 - z).max(q - r);
    }
    let rr = r * (1.0 - t.min(1.0));
    // approximate: scaled radial distance, conservative factor
    let s = h / libm::hypot(h, r);
    ((q - rr) * s).max(z - (z0 + h)).max(z0 - z)
}

pub fn capsule(x: f64, y: f64, z: f64, ax: f64, ay: f64, az: f64, bx: f64, by: f64, bz: f64, r: f64) -> f64 {
    let (px, py, pz, dx, dy, dz) = (x - ax, y - ay, z - az, bx - ax, by - ay, bz - az);
    let h = ((px * dx + py * dy + pz * dz) / (dx * dx + dy * dy + dz * dz)).clamp(0.0, 1.0);
    libm::hypot(libm::hypot(px - dx * h, py - dy * h), pz - dz * h) - r
}

pub fn ellip(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, rx: f64, ry: f64, rz: f64) -> f64 {
    let k0 = libm::hypot(libm::hypot((x - cx) / rx, (y - cy) / ry), (z - cz) / rz);
    let k1 = libm::hypot(libm::hypot((x - cx) / (rx * rx), (y - cy) / (ry * ry)), (z - cz) / (rz * rz));
    if k1 > 0.0 {
        (k0 * (k0 - 1.0)) / k1
    } else {
        -rx.min(ry).min(rz)
    }
}

pub fn torus_z(x: f64, y: f64, z: f64, cx: f64, cy: f64, cz: f64, big_r: f64, r: f64) -> f64 {
    let q = libm::hypot(x - cx, y - cy) - big_r;
    libm::hypot(q, z - cz) - r
}

/// gable roof prism: ridge along x at y=cy, eaves at z0 spanning y in [cy-hy, cy+hy], ridge at z0+hz
pub fn roof_x(x: f64, y: f64, z: f64, x0: f64, x1: f64, cy: f64, hy: f64, z0: f64, hz: f64) -> f64 {
    let dx = (x0 - x).max(x - x1);
    let dy = (y - cy).abs();
    let slope = (dy / hy) * hz + (z - z0) - hz; // >0 above roof plane
    let n = libm::hypot(1.0, hz / hy);
    let d_roof = slope / n;
    dx.max(d_roof).max(z0 - z).max(dy - hy)
}

pub fn smin(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

/// A hash input as 32 bits: the low bits of its integer part, so large seeds still differ.
fn bits(v: f64) -> u32 {
    v as i64 as u32
}

/// the end of both hashes: mix 32 bits to [0, 1)
fn finish(n: u32) -> f64 {
    let n = (n ^ (n >> 13)).wrapping_mul(1274126177);
    f64::from(n ^ (n >> 16)) / 4294967296.0
}

/// cheap 3D value noise in [0,1]
pub fn noise3(x: f64, y: f64, z: f64, seed: f64) -> f64 {
    let (xi, yi, zi) = (x.floor(), y.floor(), z.floor());
    let (fx, fy, fz) = (x - xi, y - yi, z - zi);
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let h = |a: f64, b: f64, c: f64| finish(bits(a).wrapping_mul(374761393) ^ bits(b).wrapping_mul(668265263) ^ bits(c).wrapping_mul(1442695041) ^ bits(seed).wrapping_mul(0x27d4eb2d));
    let l = |a: f64, b: f64, t: f64| a + (b - a) * t;
    l(
        l(l(h(xi, yi, zi), h(xi + 1.0, yi, zi), ux), l(h(xi, yi + 1.0, zi), h(xi + 1.0, yi + 1.0, zi), ux), uy),
        l(l(h(xi, yi, zi + 1.0), h(xi + 1.0, yi, zi + 1.0), ux), l(h(xi, yi + 1.0, zi + 1.0), h(xi + 1.0, yi + 1.0, zi + 1.0), ux), uy),
        uz,
    )
}

pub fn hash_n(a: f64, b: f64, s: f64) -> f64 {
    finish(bits(a).wrapping_mul(374761393) ^ bits(b).wrapping_mul(668265263) ^ bits(s).wrapping_mul(0x27d4eb2d))
}
