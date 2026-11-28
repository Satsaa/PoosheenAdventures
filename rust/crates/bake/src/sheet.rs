//! Port of `demo/src/render/bake/sheet.ts`.
//!
//! The asset seam of the lit renderer.
//!
//! Every visual asset (ground tile, cliff face strip, prop, object) is a sprite with four aligned
//! layers, packed into one AssetSheet (atlas). Today the sprites are software-rendered from tiny
//! 3D model definitions (./models.rs, ./ground.rs). Later they can be replaced by real pre-rendered
//! sprite sheets (e.g. from Blender) with the same layout: provide an AssetSheet with the same keys
//! and the renderer does not change.
//!
//! Layer layout (all RGBA8, same size, same frame rectangles):
//!   albedo   : RGB = flat base colour (sRGB), A = coverage (0 = empty, 255 = solid, 200 = solid silhouette edge; no AA)
//!   normal   : RGB = world-space normal * 0.5 + 0.5 (x = east, y = south, z = up),
//!              A = surface height above the tile's ground in tiles, encoded (h + HEIGHT_OFF) * HEIGHT_SCALE
//!   emissive : RGB = emitted colour (added after lighting, feeds bloom), A = material id (MAT.*)
//!
//! Projection: cabinet / 3-4 top-down. A world point (X, Y, Z) in tile units lands on sprite pixel
//!   ( (X) * TILE_PX + ox ,  (Y - Z) * TILE_PX + oy )
//! where (ox, oy) is the frame pivot = the pixel where the tile's north-west ground corner sits.
//! So a 1x1 tile footprint covers pixels [ox, ox+16) x [oy, oy+16) and anything taller rises above it.

use jsnum::{math, to_u8, to_u8_clamped, JsMap};

pub const TILE_PX: f64 = 16.0;

/// pixels per elevation step (0.4 tile), rounded per level when composing
pub const ELEV_PX: f64 = TILE_PX * 0.4;
pub const HEIGHT_SCALE: f64 = 40.0;
pub const HEIGHT_OFF: f64 = 1.0;
/// albedo alpha of a silhouette edge texel (solid, but outlined when the renderer is asked to)
pub const RIM_ALPHA: u8 = 200;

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
}

/// A frame of the sheet (all numbers, as the TS object holds them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// pivot: tile north-west ground corner inside the frame
    pub ox: f64,
    pub oy: f64,
    /// texels per px this frame was baked at (1 for the terrain's own pieces)
    pub s: f64,
    /// top-down height map origin row: ground point (gx, gy) tiles -> (x + ox + gx*16, y + ty + gy*16) in the `top` layer
    pub ty: f64,
}

/// One animation clip of a character: frames per facing direction.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub fps: f64,
    /// frame keys per direction, in order s, e, n (west = e mirrored when `mirrorW`)
    pub s: String,
    pub e: String,
    pub n: String,
    pub mirror_w: bool,
    pub frames: f64,
}

/// `{ x, y, rowH }`: a shelf cursor
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cursor {
    pub x: f64,
    pub y: f64,
    pub row_h: f64,
}

/// `{ x, y, w, h }`: a rect in texels
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[derive(Clone)]
pub struct AssetSheet {
    pub w: usize,
    pub h: usize,
    /// Uint8ClampedArray
    pub albedo: Vec<u8>,
    pub normal: Vec<u8>,
    pub emissive: Vec<u8>,
    /// top-down volume map used to cast world-space shadows, 2 bytes/px: the top ((height * 40) + 1, 0 = empty)
    /// and the underside (height * 40) of what stands over each ground point
    pub top: Vec<u8>,
    /// key -> variants. Keys are listed in ./index.rs (ASSET_KEYS doc).
    pub frames: JsMap<String, Vec<Frame>>,
    /// character animations: anim key ('c:<kind>') -> clip name ('idle', 'walk') -> clip; each clip's
    /// direction key (e.g. 'c:bat:walk:s') maps in `frames` to its frame list
    pub anims: JsMap<String, Vec<(String, Clip)>>,
    /// progressive baking: shelf cursor for sprites added later, rects changed since the last upload, change counter
    pub cursor: Option<Cursor>,
    pub dirty: Option<Vec<Rect>>,
    pub version: Option<f64>,
    /// where the sprites added later begin: everything from here on can be dropped and baked again
    pub spare_start: Option<Cursor>,
}

/// Copy row `r` of a sprite's four layers (the first `w` texels) to texel (px, py + r) of layers `W` wide.
pub(crate) fn blit_row(s: &Sprite, r: usize, w: usize, dst: [&mut [u8]; 4], big_w: usize, px: usize, py: usize) {
    let [alb, nrm, emi, top] = dst;
    let so = r * s.w * 4;
    let d = ((py + r) * big_w + px) * 4;
    alb[d..d + w * 4].copy_from_slice(&s.alb[so..so + w * 4]);
    nrm[d..d + w * 4].copy_from_slice(&s.nrm[so..so + w * 4]);
    emi[d..d + w * 4].copy_from_slice(&s.emi[so..so + w * 4]);
    let t = ((py + r) * big_w + px) * 2;
    top[t..t + w * 2].copy_from_slice(&s.top[r * s.w * 2..(r * s.w + w) * 2]);
}

/// the frame of a sprite placed at (x, y)
pub(crate) fn frame_of(s: &Sprite, x: f64, y: f64) -> Frame {
    Frame { x, y, w: s.w as f64 / s.scale, h: s.h as f64 / s.scale, ox: s.ox / s.scale, oy: s.oy / s.scale, ty: s.ty / s.scale, s: s.scale }
}

/// Place one more sprite into a sheet's free space (progressive baking). Returns false when full.
pub fn add_to_sheet(sheet: &mut AssetSheet, key: &str, s: &Sprite) -> bool {
    let c = sheet.cursor.as_mut().expect("addToSheet: a sheet without a cursor");
    if c.x + s.w as f64 + 1.0 > sheet.w as f64 {
        c.x = 0.0;
        c.y += c.row_h + 1.0;
        c.row_h = 0.0;
    }
    if c.y + s.h as f64 > sheet.h as f64 {
        return false;
    }
    let (px, py, big_w) = (c.x, c.y, sheet.w);
    for r in 0..s.h {
        blit_row(s, r, s.w, [&mut sheet.albedo, &mut sheet.normal, &mut sheet.emissive, &mut sheet.top], big_w, px as usize, py as usize);
    }
    let c = sheet.cursor.as_mut().unwrap();
    c.x += s.w as f64 + 1.0;
    c.row_h = math::max(c.row_h, s.h as f64);
    sheet.frames.get_or_insert_with(key.to_owned(), Vec::new).push(frame_of(s, px, py));
    sheet.dirty.as_mut().expect("addToSheet: a sheet without dirty rects").push(Rect { x: px, y: py, w: s.w as f64, h: s.h as f64 });
    sheet.version = Some(sheet.version.unwrap_or(0.0) + 1.0);
    true
}

/// One sprite with its four layers, before packing.
#[derive(Clone)]
pub struct Sprite {
    /// Uint8ClampedArray
    pub alb: Vec<u8>,
    pub nrm: Vec<u8>,
    pub emi: Vec<u8>,
    /// Uint8Array
    pub top: Vec<u8>,
    /// top map ground origin row
    pub ty: f64,
    /// texels per px (all of w, h, ox, oy, ty are in texels and multiples of this)
    pub scale: f64,
    pub w: usize,
    pub h: usize,
    pub ox: f64,
    pub oy: f64,
}

impl Sprite {
    pub fn new(w: usize, h: usize, ox: f64, oy: f64) -> Self {
        Sprite { top: vec![0; w * h * 2], alb: vec![0; w * h * 4], nrm: vec![0; w * h * 4], emi: vec![0; w * h * 4], ty: 0.0, scale: 1.0, w, h, ox, oy }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set(&mut self, x: usize, y: usize, rgb: [f64; 3], nx: f64, ny: f64, nz: f64, height: f64, emit: Option<[f64; 3]>, mat: f64) {
        let i = (y * self.w + x) * 4;
        self.alb[i] = to_u8_clamped(rgb[0]);
        self.alb[i + 1] = to_u8_clamped(rgb[1]);
        self.alb[i + 2] = to_u8_clamped(rgb[2]);
        self.alb[i + 3] = 255;
        let l = or1(math::hypot3(nx, ny, nz));
        self.nrm[i] = to_u8_clamped((nx / l) * 127.5 + 127.5);
        self.nrm[i + 1] = to_u8_clamped((ny / l) * 127.5 + 127.5);
        self.nrm[i + 2] = to_u8_clamped((nz / l) * 127.5 + 127.5);
        self.nrm[i + 3] = to_u8_clamped(math::round((height + HEIGHT_OFF) * HEIGHT_SCALE));
        if let Some(e) = emit {
            self.emi[i] = to_u8_clamped(e[0]);
            self.emi[i + 1] = to_u8_clamped(e[1]);
            self.emi[i + 2] = to_u8_clamped(e[2]);
        } else {
            self.emi[i] = 0;
            self.emi[i + 1] = 0;
            self.emi[i + 2] = 0;
        }
        self.emi[i + 3] = to_u8_clamped(mat);
    }

    /// darken opaque pixels that touch empty ones: a 1 px inner outline that keeps props readable
    pub fn outline(&mut self, k: f64) -> &mut Self {
        let (w, h) = (self.w as i64, self.h as i64);
        let alb = &mut self.alb;
        let mut edge: Vec<usize> = Vec::new();
        let reach = self.scale as i64; // the outline stays 1 px of the tile grid wide, however fine the bake
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if alb[i + 3] == 0 {
                    continue;
                }
                let e = |xx: i64, yy: i64| xx < 0 || yy < 0 || xx >= w || yy >= h || alb[((yy * w + xx) * 4 + 3) as usize] == 0;
                let mut on = false;
                let mut d = 1;
                while d <= reach && !on {
                    on = e(x - d, y) || e(x + d, y) || e(x, y - d) || e(x, y + d);
                    d += 1;
                }
                if on {
                    edge.push(i);
                }
            }
        }
        for i in edge {
            alb[i] = to_u8_clamped(f64::from(alb[i]) * k);
            alb[i + 1] = to_u8_clamped(f64::from(alb[i + 1]) * k);
            alb[i + 2] = to_u8_clamped(f64::from(alb[i + 2]) * (k * 1.05));
        }
        self
    }

    /// Mark the silhouette's edge texels for the renderer's outline: albedo alpha RIM_ALPHA instead of 255
    /// (still solid). The band is 1 px of the tile grid wide at any bake scale. The sprite's own border is
    /// not an edge: modular pieces continue there.
    pub fn mark_rim(&mut self) -> &mut Self {
        let (w, h) = (self.w as i64, self.h as i64);
        let reach = self.scale as i64;
        let alb = &mut self.alb;
        let mut edge: Vec<usize> = Vec::new();
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                if alb[i + 3] == 0 {
                    continue;
                }
                let empty = |x: i64, y: i64| x >= 0 && y >= 0 && x < w && y < h && alb[((y * w + x) * 4 + 3) as usize] == 0;
                let mut on = false;
                let mut d = 1;
                while d <= reach && !on {
                    on = empty(x - d, y) || empty(x + d, y) || empty(x, y - d) || empty(x, y + d);
                    d += 1;
                }
                if on {
                    edge.push(i);
                }
            }
        }
        for i in edge {
            alb[i + 3] = RIM_ALPHA;
        }
        self
    }
}

/// `x || 1` for a number
pub(crate) fn or1(x: f64) -> f64 {
    if x == 0.0 || x.is_nan() {
        1.0
    } else {
        x
    }
}

/// Shelf-pack sprites into one sheet.
pub fn pack_sheet(sprites: &JsMap<String, Vec<Sprite>>, width: usize, min_h: f64, spare: f64) -> AssetSheet {
    struct Item<'a> {
        key: &'a str,
        idx: usize,
        s: &'a Sprite,
    }
    let mut items: Vec<Item> = Vec::new();
    for (key, list) in sprites.iter() {
        for (idx, s) in list.iter().enumerate() {
            items.push(Item { key, idx, s });
        }
    }
    items.sort_by(|a, b| {
        let dh = b.s.h as f64 - a.s.h as f64;
        jsnum::ordering(if dh != 0.0 { dh } else { b.s.w as f64 - a.s.w as f64 })
    });
    let (mut x, mut y, mut row_h) = (0.0, 0.0, 0.0);
    let mut pos: Vec<(f64, f64)> = Vec::new();
    for it in &items {
        if x + it.s.w as f64 + 1.0 > width as f64 {
            x = 0.0;
            y += row_h + 1.0;
            row_h = 0.0;
        }
        pos.push((x, y));
        x += it.s.w as f64 + 1.0;
        row_h = math::max(row_h, it.s.h as f64);
    }
    let mut h = 1.0;
    // (`spare` rows are kept free below what is packed, for sprites added later)
    while h < math::max(min_h, y + row_h + 1.0 + spare) {
        h *= 2.0;
    }
    let hu = h as usize;
    let mut albedo = vec![0u8; width * hu * 4];
    let mut normal = vec![0u8; width * hu * 4];
    let mut emissive = vec![0u8; width * hu * 4];
    let mut top = vec![0u8; width * hu * 2];
    let mut frames: JsMap<String, Vec<Option<Frame>>> = JsMap::new();
    for (k, it) in items.iter().enumerate() {
        let (px, py) = pos[k];
        let s = it.s;
        for r in 0..s.h {
            blit_row(s, r, s.w, [&mut albedo, &mut normal, &mut emissive, &mut top], width, px as usize, py as usize);
        }
        let list = frames.get_or_insert_with(it.key.to_owned(), Vec::new);
        if list.len() <= it.idx {
            list.resize(it.idx + 1, None);
        }
        list[it.idx] = Some(frame_of(s, px, py));
    }
    let frames = frames.iter().map(|(k, l)| (k.clone(), l.iter().map(|f| f.expect("packSheet: a hole in a frame list")).collect())).collect();
    let after = Cursor { x: 0.0, y: y + row_h + 1.0, row_h: 0.0 };
    AssetSheet { w: width, h: hu, albedo, normal, emissive, top, frames, anims: JsMap::new(), cursor: Some(after), spare_start: Some(after), dirty: Some(Vec::new()), version: Some(0.0) }
}

pub fn hex_to_rgb(hex: &str) -> [f64; 3] {
    let n = jsnum::parse_int_radix(&hex.replacen('#', "", 1), 16.0);
    [f64::from(jsnum::conv::and(f64::from(jsnum::shr(n, 16.0)), 255.0)), f64::from(jsnum::conv::and(f64::from(jsnum::shr(n, 8.0)), 255.0)), f64::from(jsnum::conv::and(n, 255.0))]
}

/// `Uint8Array` store of a number (for the `top` layer)
pub(crate) fn u8s(x: f64) -> u8 {
    to_u8(x)
}

/// `Math.max(1, Math.round(wgt * 255))` stored as a blend mask's albedo alpha
pub(crate) fn to_alpha(wgt: f64) -> u8 {
    to_u8_clamped(math::max(1.0, math::round(wgt * 255.0)))
}
