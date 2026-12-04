//! Port of `demo/src/render/lit/compose.ts` (`buildStatic` itself is in `compose_static.rs`).
//! Builds sprite instance lists: the static terrain of a dimension (composed once into a per-dimension
//! G-buffer) and the dynamic objects (drawn each frame on top). Same painter order and elevation rules
//! as the flat renderer: row by row north -> south, tile tops shifted up by their lift, cliff faces
//! below where the south neighbour is lower, tall props overlapping the row above.

use crate::terrain::{is_wall_g, surface_px, tile_fits, tile_kinds, wall_patterns, WallPatterns, KIND};
use crate::util::hash2;
use bake::sheet::{AssetSheet, Frame, TILE_PX};
use canon::{Canon, F32a, I16a, U8a, CV};
use content::{entrance, is_building, T};
use pcore::types::{Dimension, DimKind, Dir, GateKind, MapObject, ObjKind, PlaceStyle};

pub use crate::compose_static::{build_static, build_static_masked, build_static_with_frames, StaticOut, TileRect};
pub use shape::shape::lift_of;

/// SLOPED: the top of a tile whose sides slope; the shader keeps only what is really at the top
pub mod flag {
    pub const BEV_N: u32 = 2;
    pub const BEV_W: u32 = 4;
    pub const BEV_E: u32 = 8;
    pub const SLOPED: u32 = 16;
    pub const TINTALL: u32 = 32;
}
/// autotile flags (see SPRITE_FS): outer corner cuts, inner corners, contact skirting
pub mod auto {
    pub const CUT_NW: u32 = 16384;
    pub const CUT_NE: u32 = 32768;
    pub const IN_NW: u32 = 65536;
    pub const IN_NE: u32 = 131072;
    pub const SK_N: u32 = 262144;
    pub const SK_E: u32 = 524288;
    pub const SK_W: u32 = 1048576;
    pub const SK_NW: u32 = 2097152;
    pub const SK_NE: u32 = 4194304;
    /** ground top: tint.xy and tint.zw locate its foot and upper-lip overlays */
    pub const BASE: u32 = 8388608;
    /** an authored wall face: light and shadow treat it as the upright side of the ground it falls from */
    pub const WALLFACE: u32 = 16777216;
    /** something hung on the terrain (a torch): drawn with it, but not ground, so it casts no shadow as ground */
    pub const FIXTURE: u32 = 33554432;
}
pub const FLOATS: usize = 16;
pub(crate) const P: f64 = TILE_PX;

#[derive(Clone, Debug, PartialEq)]
pub struct InstBuf {
    pub f: F32a,
    pub n: usize,
}

impl Default for InstBuf {
    fn default() -> Self {
        Self { f: F32a::new(FLOATS * 1024), n: 0 }
    }
}

impl Canon for InstBuf {
    /// the instances written so far (`f.subarray(0, n * FLOATS)`) and their count
    fn to_cv(&self) -> CV {
        CV::Obj(vec![("n".into(), CV::Num(self.n as f64)), ("f".into(), F32a(self.f[..self.n * FLOATS].to_vec()).to_cv())])
    }
    fn from_cv(_: &canon::serde_json::Value) -> canon::Result<Self> {
        Err("InstBuf is only written".into())
    }
}

impl InstBuf {
    pub fn new() -> Self {
        Self::default()
    }
    /// (`r`, `g`, `b`, `e` are 1 in the TS by default)
    pub fn push(&mut self, dx: f64, dy: f64, w: f64, h: f64, sx: f64, sy: f64, mx: f64, my: f64, z: f64, tx: f64, ty: f64, flags: f64, r: f64, g: f64, b: f64, e: f64) {
        if (self.n + 1) * FLOATS > self.f.len() {
            let mut nf = F32a::new(self.f.len() * 2);
            nf[..self.f.len()].copy_from_slice(&self.f);
            self.f = nf;
        }
        let o = self.n * FLOATS;
        self.n += 1;
        for (k, v) in [dx, dy, w, h, sx, sy, mx, my, z, tx, ty, flags, r, g, b, e].into_iter().enumerate() {
            self.f[o + k] = v as f32;
        }
    }
    pub(crate) fn append(&mut self, records: &[f32]) {
        debug_assert_eq!(records.len() % FLOATS, 0);
        let start = self.n * FLOATS;
        let end = start + records.len();
        if end > self.f.len() {
            let size = end.max(self.f.len()*2);
            self.f.resize(size,0.);
        }
        self.f[start..end].copy_from_slice(records);
        self.n = end / FLOATS;
    }
    /// (`flags` 0, `tint` [1, 1, 1], `e` 1 and `dy_extra` 0 in the TS by default)
    pub fn sprite(&mut self, fr: &Frame, tile_x: f64, tile_y: f64, x: f64, y: f64, lift_px: f64, top: f64, flags: f64, tint: [f64; 3], e: f64, dy_extra: f64) {
        self.push(x * P - fr.ox, top + y * P - lift_px - fr.oy + dy_extra, fr.w, fr.h, fr.x, fr.y, -1.0, -1.0, lift_px / P, tile_x, tile_y, flags, tint[0], tint[1], tint[2], e);
    }
}

#[derive(canon::bin::Bin, Canon, Clone, Debug, Default, PartialEq)]
pub struct Layout {
    /** G-buffer size in px */
    #[canon(rename = "W")]
    pub w: f64,
    #[canon(rename = "H")]
    pub h: f64,
    /** px above row 0 */
    pub top: f64,
    /** per-tile lift in px (rounded elev * 6.4) */
    pub lift_px: I16a,
    pub void_lift_px: f64,
    pub max_lift_px: f64,
    /** what each tile is for the height model (KIND.*), set by the renderer */
    pub kind: Option<U8a>,
    pub walls: Option<WallPatterns>,
    /** per tile, how much its faces are scaled sideways and up-down so a top is always left (2 bytes) */
    pub fits: Option<U8a>,
    /** lift in px of whatever stands in the middle of each tile (lower than liftPx on a slope) */
    pub stand_px: Option<I16a>,
}

/// Lift of the ground under a prop, object or creature standing on tile i.
/// (the map is a flat grid: that height is for light and shadow, nothing is drawn higher up the screen for it)
pub fn stand_of(lay: &Layout, i: usize) -> f64 {
    f64::from(match &lay.stand_px {
        Some(s) => s.get(i).copied().unwrap_or(0),
        None => lay.lift_px.get(i).copied().unwrap_or(0),
    })
}

/// Fill in the per-tile kinds and standing heights once the layout and wall patterns are known.
pub fn shape_layout(dim: &Dimension, lay: &mut Layout, kind: U8a, walls: WallPatterns) {
    let fits = U8a(tile_fits(dim, &lay.lift_px, &kind, walls));
    let n = dim.w * dim.h;
    let w = dim.w;
    let mut stand = I16a::new(n);
    for i in 0..n {
        stand[i] = if kind[i] & KIND::SLOPED != 0 { (surface_px(dim, &lay.lift_px, &kind, &fits, walls, (i % w) as i32, (i / w) as i32, 8.0, 8.0) + 0.5).floor() as i16 } else { lay.lift_px[i] };
    }
    lay.kind = Some(kind);
    lay.walls = Some(walls);
    lay.fits = Some(fits);
    lay.stand_px = Some(stand);
}

/// The walkable threshold occupies the same cell as the wall face. Restore the wall
/// section for meshing so the jambs meet straight masonry on both sides of the door.
pub(crate) fn room_masonry(dim: &Dimension) -> std::borrow::Cow<'_, Dimension> {
    let mut surface = std::borrow::Cow::Borrowed(dim);
    if dim.is_room_floor() {
        for o in &dim.objects {
            let Some(dir) = dim.wall_door(o) else { continue };
            let (x, y) = (o.x as usize, o.y as usize);
            let behind = match dir {
                Dir::N => y.checked_sub(1).map(|ny| (x, ny)),
                Dir::S => Some((x, y + 1)),
                Dir::W => x.checked_sub(1).map(|nx| (nx, y)),
                Dir::E => Some((x + 1, y)),
            };
            let Some((bx, by)) = behind.filter(|&(bx, by)| bx < dim.w && by < dim.h) else { continue };
            let (i, back) = (y * dim.w + x, by * dim.w + bx);
            if !is_wall_g(dim.ground[back]) { continue; }
            let wall = surface.to_mut();
            wall.ground[i] = dim.ground[back];
            wall.elev[i] = dim.elev[back];
            wall.solid[i] = 1;
        }
    }
    surface
}

pub fn layout(dim: &Dimension, ve: &[f32], void_elev: f64) -> Layout {
    let gameplay = dim;
    let surface = room_masonry(dim);
    let dim = surface.as_ref();
    let n = dim.w * dim.h;
    let mut lift_px = I16a::new(n);
    let mut max_l = 0.0;
    for i in 0..n {
        let height = if dim.ground[i] == T::VOID {
            void_elev
        } else if gameplay.ground[i] != dim.ground[i] {
            shape::shape::ve_at(dim, i)
        } else {
            f64::from(ve[i])
        };
        lift_px[i] = lift_of(height) as i16;
        if dim.ground[i] != T::VOID && f64::from(lift_px[i]) > max_l {
            max_l = f64::from(lift_px[i]);
        }
    }
    let void_lift_px = lift_of(void_elev);
    let top = max_l + 36.0;
    let mut lay = Layout { w: dim.w as f64 * P, h: top + dim.h as f64 * P + (max_l - void_lift_px) + 8.0, top, lift_px, void_lift_px, max_lift_px: max_l, kind: None, walls: None, fits: None, stand_px: None };
    let kind = U8a(tile_kinds(dim, &lay.lift_px));
    shape_layout(dim, &mut lay, kind, wall_patterns(dim));
    if gameplay.is_room_floor() {
        for o in &gameplay.objects {
            if gameplay.wall_door(o).is_some() {
                let i = o.y as usize * dim.w + o.x as usize;
                lay.stand_px.as_mut().unwrap()[i] = lift_of(f64::from(ve[i])) as i16;
            }
        }
    }
    lay
}

pub fn variant(x: f64, y: f64, salt: f64, n: f64) -> f64 {
    (n - 1.0).min((hash2(x, y, salt) * n).floor())
}

/// Does a torch hang on wall tile (x, y)? Indoors, on every fifth or so wall that faces south onto
/// open floor: not where something stands right in front of it (a pillar, a statue), which would hide
/// the torch and stand in its light.
pub fn torch_at(dim: &Dimension, x: usize, y: usize) -> bool {
    let (w, h) = (dim.w, dim.h);
    let i = y * w + x;
    let g = &dim.ground;
    // (a dark passage has no torches: it is lit only by the light the player brings)
    dim.kind == DimKind::Interior && is_wall_g(g[i]) && y + 1 < h && !is_wall_g(g[i + w]) && g[i + w] != T::VOID && dim.solid[i + w] == 0 && dim.dark_at(i + w).is_none() && (x * 7 + y * 3).is_multiple_of(5)
        && !dim.objects.iter().any(|o| o.x == x as f64 && (o.y == y as f64 || o.y == (y + 1) as f64) && dim.wall_door(o).is_some())
}

/// Wall torches and lit house windows (world tiles; z = height): `{ torches, windows }`.
#[derive(Canon, Clone, Debug, Default, PartialEq)]
pub struct StaticFeatures {
    pub torches: Vec<[f64; 3]>,
    pub windows: Vec<[f64; 3]>,
}

/// Wall torches and lit house windows of a whole dimension (world tiles), without building sprites.
pub fn static_features(dim: &Dimension, lay: &Layout) -> StaticFeatures {
    let (w, h) = (dim.w, dim.h);
    let (ground, deco) = (&dim.ground, &dim.deco);
    let mut out = StaticFeatures::default();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if ground[i] == T::VOID {
                continue;
            }
            let (xf, yf) = (x as f64, y as f64);
            if is_building(deco[i]) {
                if y + 1 < h && is_building(deco[i + w]) {
                    continue;
                }
                if x % 2 == 0 {
                    out.windows.push([xf + 0.5, yf + 1.1, f64::from(lay.lift_px[i]) / P + 0.4]);
                }
            } else if torch_at(dim, x, y) {
                out.torches.push([xf + 0.5, yf + 1.05, f64::from(lay.lift_px[i + w]) / P + 0.6]);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- objects

/// What `objectKey` and `propLook` ask of a sheet: its frame lists by key (`sheet.frames.get/has`).
/// The TS hands them either a sheet or a view of the standing sprites whose `get` asks for the sprite
/// to be baked (renderer.ts `sprView`); here both are a `FrameSet`.
pub trait FrameSet {
    /// `frames.get(key)`
    fn get(&self, key: &str) -> Option<Vec<Frame>>;
    /// `frames.has(key)`
    fn has(&self, key: &str) -> bool;
}

impl FrameSet for AssetSheet {
    fn get(&self, key: &str) -> Option<Vec<Frame>> {
        self.frames.get(key).cloned()
    }
    fn has(&self, key: &str) -> bool {
        self.frames.contains_key(key)
    }
}


/// a `Dir` as the TS spells it
pub(crate) fn dir_str(d: Option<Dir>) -> &'static str {
    match d.unwrap_or(Dir::S) {
        Dir::N => "n",
        Dir::S => "s",
        Dir::E => "e",
        Dir::W => "w",
    }
}

/// a gate kind as the TS spells it (its canonical name)
fn gate_str(g: GateKind) -> String {
    match g.to_cv() {
        CV::Str(s) => s,
        _ => unreachable!("a string union"),
    }
}

pub fn object_key(o: &MapObject, done: bool, sheet: &dyn FrameSet, dim: Option<&Dimension>) -> Option<String> {
    let has = |k: &str| sheet.has(k);
    let side = o.dir == Some(Dir::E) || o.dir == Some(Dir::W);
    let style = o.style.as_deref().unwrap_or("");
    if let Some(dir) = dim.and_then(|d| d.wall_door(o)) {
        // The recess, jambs and steps belong to the masonry. Only the closed
        // shutter changes with progression and goes in the dynamic object pass.
        return o.gate.filter(|&gate| gate != GateKind::Open && !done).and_then(|gate| {
            let key = format!("shutter:{}:{}", dir_str(Some(dir)), gate_str(gate));
            has(&key).then_some(key)
        });
    }
    let mut k: String = match o.kind {
        ObjKind::Chest => "o:chest".into(),
        ObjKind::Npc => "o:npc".into(),
        ObjKind::Boss => "o:boss".into(),
        ObjKind::Start => "o:start".into(),
        ObjKind::Ledge => format!("o:ledge:{}", dir_str(o.dir)),
        ObjKind::Source => {
            let s = format!("{} {} {} {}", style, o.icon.as_deref().unwrap_or(""), o.label, o.source_id.as_deref().unwrap_or("")).to_lowercase();
            let any = |ws: &[&str]| ws.iter().any(|w| s.contains(w));
            if any(&["pot", "jar", "urn", "vase"]) {
                "o:src:pot"
            } else if any(&["grass", "bush", "tuft"]) {
                "o:src:grass"
            } else {
                "o:src:flower"
            }
            .into()
        }
        ObjKind::Stairs | ObjKind::Entrance => {
            let st = match (o.kind, PlaceStyle::from_name(style)) {
                (ObjKind::Stairs, Some(s @ (PlaceStyle::StairsDown | PlaceStyle::StairsUp))) => s,
                (ObjKind::Stairs, _) => PlaceStyle::StairsDown,
                (_, s) => s.unwrap_or(PlaceStyle::House),
            };
            let mut k = format!("o:ent:{st}");
            if st == PlaceStyle::Dock {
                k += &format!(":{}", dir_str(o.dir));
            }
            if !has(&k) {
                k = "o:ent:house".into();
            }
            k
        }
        ObjKind::Gate => {
            let g = o.gate.unwrap_or(GateKind::Open);
            if g == GateKind::Open {
                // open archway: lintel, with jambs where the wall continues beside it
                let dim = dim?;
                let wall = |x: f64, y: f64| x >= 0.0 && y >= 0.0 && x < dim.w as f64 && y < dim.h as f64 && is_wall_g(dim.ground[(y * dim.w as f64 + x) as usize]);
                let a = if side { wall(o.x, o.y - 1.0) } else { wall(o.x - 1.0, o.y) };
                let b = if side { wall(o.x, o.y + 1.0) } else { wall(o.x + 1.0, o.y) };
                let mut k = format!("o:arch:{}", (if a { 1 } else { 0 }) | (if b { 2 } else { 0 }));
                if side && has(&(k.clone() + ":side")) {
                    k += ":side";
                }
                return has(&k).then_some(k);
            }
            match g {
                // a fall the terrain art draws has the art's foam, over its whole width (the vine
                // beside one that can be climbed is still the object's)
                GateKind::Waterfall if dim.is_some_and(|d| crate::water::fall_in_art(d, o)) => {
                    if style != "ladder" { return None; }
                    format!("o:vine:{}", dir_str(o.dir))
                }
                GateKind::Waterfall => format!("o:wf:{}{}", dir_str(o.dir), if style == "ladder" { ":ladder" } else { "" }),
                GateKind::Ledge => format!("o:ledge:{}", dir_str(o.dir)),
                GateKind::Guard => "o:guard".into(),
                GateKind::Stairs => format!("o:ent:{}", PlaceStyle::StairsDown),
                _ => format!("o:gate:{}", gate_str(g)),
            }
        }
        ObjKind::Enemy => return None,
    };
    if done && has(&(k.clone() + ":done")) {
        k += ":done";
    }
    if side && has(&(k.clone() + ":side")) {
        k += ":side";
    }
    has(&k).then_some(k)
}

/// Entrance styles drawn into the wall behind them (house front / cliff face).
pub fn wall_style(o: &MapObject, key: &str) -> bool {
    if key.ends_with(":side") || key.starts_with("o:arch:") {
        return false;
    }
    if o.kind == ObjKind::Gate {
        return o.gate == Some(GateKind::Cracked);
    }
    // (an entrance's key is `o:ent:{style}`, then its facing for a dock)
    let Some(style) = key.strip_prefix("o:ent:").map(|r| r.split(':').next().unwrap_or(r)) else { return false };
    !PlaceStyle::from_name(style).and_then(entrance).is_some_and(|e| e.free)
}
