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

use crate::walls::WallKey;
use indexmap::IndexMap;

pub const TILE_PX: f64 = 16.0;

/// pixels per elevation step (0.4 tile), rounded per level when composing
pub const ELEV_PX: f64 = TILE_PX * 0.4;
pub const HEIGHT_SCALE: f64 = 40.0;
pub const HEIGHT_OFF: f64 = 1.0;
/// albedo alpha of a silhouette edge texel (solid, but outlined when the renderer is asked to)
pub const RIM_ALPHA: u8 = 200;


/// A frame of the sheet (all numbers, as the TS object holds them).
#[derive(canon::bin::Bin, Clone, Copy, Debug, PartialEq)]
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

/// `{ x, y, rowH }`: a shelf cursor
#[derive(canon::bin::Bin, Clone, Copy, Debug, PartialEq)]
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
    /// the wall pieces' faces, 2 bytes/px (`walls::face_code`; 0 where no wall piece's face is): what a
    /// point light needs of the face each texel of a piece shows. Empty until the first piece is
    /// added. (Only the renderer reads it: it is no part of the TS sheet.)
    pub face: Vec<u8>,
    /// key -> variants. Keys are listed in ./index.rs (ASSET_KEYS doc).
    pub frames: IndexMap<String, Vec<Frame>>,
    /// the wall pieces baked into the free space as the map shows them (./walls.rs), in the order they
    /// were added: in the TS they are `frames` too, after everything packed
    pub walls: IndexMap<WallKey, Frame>,
    /// progressive baking: shelf cursor for sprites added later, rects changed since the last upload, change counter
    pub cursor: Cursor,
    pub dirty: Vec<Rect>,
    pub version: u32,
    /// where the sprites added later begin: everything from here on can be dropped and baked again
    pub spare_start: Cursor,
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

/// Reserve a sprite's atlas coordinates. The worker uses the same packing without allocating the sheet.
pub(crate) fn place_sprite(c: &mut Cursor, w: usize, h: usize, s: &Sprite) -> Option<Frame> {
    if c.x + s.w as f64 + 1.0 > w as f64 {
        c.x = 0.0;
        c.y += c.row_h + 1.0;
        c.row_h = 0.0;
    }
    if c.y + s.h as f64 > h as f64 {
        return None;
    }
    let frame = frame_of(s, c.x, c.y);
    c.x += s.w as f64 + 1.0;
    c.row_h = c.row_h.max(s.h as f64);
    Some(frame)
}

/// Place one more sprite into a sheet's free space (progressive baking): its frame, or None when full.
pub(crate) fn add_to_sheet(sheet: &mut AssetSheet, s: &Sprite) -> Option<Frame> {
    let fr = place_sprite(&mut sheet.cursor, sheet.w, sheet.h, s)?;
    let (px, py) = (fr.x, fr.y);
    for r in 0..s.h {
        blit_row(s, r, s.w, [&mut sheet.albedo, &mut sheet.normal, &mut sheet.emissive, &mut sheet.top], sheet.w, px as usize, py as usize);
    }
    sheet.dirty.push(Rect { x: px, y: py, w: s.w as f64, h: s.h as f64 });
    sheet.version += 1;
    Some(fr)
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
        self.alb[i] = byte(rgb[0]);
        self.alb[i + 1] = byte(rgb[1]);
        self.alb[i + 2] = byte(rgb[2]);
        self.alb[i + 3] = 255;
        let l = or1(libm::hypot(libm::hypot(nx, ny), nz));
        self.nrm[i] = byte((nx / l) * 127.5 + 127.5);
        self.nrm[i + 1] = byte((ny / l) * 127.5 + 127.5);
        self.nrm[i + 2] = byte((nz / l) * 127.5 + 127.5);
        self.nrm[i + 3] = byte(((height + HEIGHT_OFF) * HEIGHT_SCALE + 0.5).floor());
        if let Some(e) = emit {
            self.emi[i] = byte(e[0]);
            self.emi[i + 1] = byte(e[1]);
            self.emi[i + 2] = byte(e[2]);
        } else {
            self.emi[i] = 0;
            self.emi[i + 1] = 0;
            self.emi[i + 2] = 0;
        }
        self.emi[i + 3] = byte(mat);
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
pub fn pack_sheet(sprites: &IndexMap<String, Vec<Sprite>>, width: usize, min_h: f64, spare: f64) -> AssetSheet {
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
        b.s.h.cmp(&a.s.h).then(b.s.w.cmp(&a.s.w))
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
        row_h = row_h.max(it.s.h as f64);
    }
    let mut h = 1.0;
    // (`spare` rows are kept free below what is packed, for sprites added later)
    while h < min_h.max(y + row_h + 1.0 + spare) {
        h *= 2.0;
    }
    let hu = h as usize;
    let mut albedo = vec![0u8; width * hu * 4];
    let mut normal = vec![0u8; width * hu * 4];
    let mut emissive = vec![0u8; width * hu * 4];
    let mut top = vec![0u8; width * hu * 2];
    let mut frames: IndexMap<String, Vec<Option<Frame>>> = IndexMap::new();
    for (k, it) in items.iter().enumerate() {
        let (px, py) = pos[k];
        let s = it.s;
        for r in 0..s.h {
            blit_row(s, r, s.w, [&mut albedo, &mut normal, &mut emissive, &mut top], width, px as usize, py as usize);
        }
        let list = frames.entry(it.key.to_owned()).or_default();
        if list.len() <= it.idx {
            list.resize(it.idx + 1, None);
        }
        list[it.idx] = Some(frame_of(s, px, py));
    }
    let frames = frames.into_iter().map(|(k, l)| (k, l.into_iter().map(|f| f.expect("packSheet: a hole in a frame list")).collect())).collect();
    let after = Cursor { x: 0.0, y: y + row_h + 1.0, row_h: 0.0 };
    AssetSheet { w: width, h: hu, albedo, normal, emissive, top, face: Vec::new(), frames, walls: IndexMap::new(), cursor: after, spare_start: after, dirty: Vec::new(), version: 0 }
}

pub fn hex_to_rgb(hex: &str) -> [f64; 3] {
    // "#rrggbb": the leading hex digits after the '#', black if there are none
    let d = hex.strip_prefix('#').unwrap_or(hex);
    let d = &d[..d.find(|c: char| !c.is_ascii_hexdigit()).unwrap_or(d.len())];
    let n = u32::from_str_radix(d, 16).unwrap_or(0);
    [f64::from((n >> 16) & 255), f64::from((n >> 8) & 255), f64::from(n & 255)]
}

/// A channel value as a byte: rounded to nearest (ties to even), clamped to 0..=255, NaN as 0.
pub(crate) fn byte(x: f64) -> u8 {
    x.round_ties_even() as u8
}

/// `Math.max(1, Math.round(wgt * 255))` stored as a blend mask's albedo alpha
pub(crate) fn to_alpha(wgt: f64) -> u8 {
    byte((wgt * 255.0 + 0.5).floor().max(1.0))
}
