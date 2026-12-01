//! Port of `demo/src/render/bake/index.ts`.
//!
//! Builds the default AssetSheet by software-rendering every model once.
//!
//! ASSET KEYS (each maps to 1..n variants; a drop-in sheet must provide the same keys):
//!   g:<T>          ground top, 16x16, pivot (0,0)                       e.g. g:1 = grass
//!   f:<T>          cliff face strip below a tile of ground T, 16x48     (rows are used from the top)
//!   m:<dir>        edge blend mask (albedo alpha), dir 0..3 = N E S W
//!   fm:<dir>       shore foam mask (albedo = foam colour)
//!   mi:<corner>    inner-corner blend mask: fills the concave corner where two edges of one neighbour meet
//!   Raised edges (corner textures; the composer picks them from the 8 neighbours):
//!   wm:<shape>:<bits>  top silhouette mask, shape round|chamfer|rock, bits 1 NW 2 NE 4 SE 8 SW = corner cut away
//!   w:<T>:e<0-3>       rim along a straight exposed edge N E S W of a raised top of ground T
//!   w:<T>:oc<0-3>      outer-corner rim following the cut corner (0 NW 1 NE 2 SE 3 SW)
//!   w:<T>:ic<0-3>      inner-corner rim (the edge turning a concave corner)
//!   wf:<T>:<L><R>      south face, 16 x 51, pivot oy 3; ends p = continues, o = outer corner (columns recede
//!                      and rise to follow the cut top corner), i = inner corner crease
//!   wb:<bits>          wall-foot base: albedo multiplier on the ground at the foot of higher ground,
//!                      bits 1 N 2 E 4 W 8 NW 16 NE (white = unchanged)
//!   A sheet without wm: keys falls back to shader-drawn rims.
//!   mc:<corner>    corner blend mask (albedo alpha), corner 0..3 = NW NE SE SW: a diagonal neighbour of higher
//!                  priority bleeds into this corner (outer corners of grass around a path, sand around a pond...)
//!   Raised edges (wall / cave wall / cliff tops and faces) are autotiled in the sprite shader from per-instance
//!   neighbour flags (see lit/compose.ts AUTO): rims and coping on exposed edges, rounded (cave, cliff) or
//!   chamfered (wall) outer corners, lit inner corners, face end returns, and contact skirting on the ground at
//!   a wall foot. A sheet with hand-drawn blob pieces could replace them by adding `w:<mat>:<mask47>` keys.
//!   d:<D>          deco prop, pivot = tile NW ground corner             d:2:snow, d:8:glow variants
//!   hp:<wall>:<floors>:<mask>  modular building piece (wall plaster|stone, floors 1|2, mask = N1 E2 S4 W8 neighbours in the footprint)
//!   characters (enemies, NPCs, player) live in a second, progressively baked sheet: see char_atlas.rs
//!   o:<...>        objects: o:chest, o:chest:done, o:gate:<kind>[:done], o:ent:<style>, o:npc,
//!                  o:guard, o:start, o:boss, o:src:<pot|grass|flower>, o:ledge:<n|e|s|w>
//!   torch          wall torch for interiors

use crate::ground::{face_strip, ground_tile};
use crate::ground_pieces::{base_piece, corner_mask, edge_grounds, edge_mask, face_piece, inner_mask, rim_piece, shape_name, top_mask, RimKind, Shape};
use crate::models::{deco_model, deco_variants, house_piece, WALL_KINDS};
use crate::objects::object_models;
use crate::sdf::render_model;
use crate::sheet::{frame_of, pack_sheet, to_alpha, AssetSheet, Cursor, Frame, Sprite};
use content::{prop, GROUND_IDS, PROP_IDS};
use indexmap::IndexMap;
use std::f64::consts::SQRT_2;
use pcore::env::perf_now;
use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;

/// model sprites that are composed into the terrain chunks, at the terrain's resolution: the wall
/// torch and the bridge rails (a model merely named like the torch is not one)
fn static_key(k: &str) -> bool {
    k == "torch" || k.starts_with("rail:")
}

thread_local! {
    static LAST_BAKE_MS: Cell<f64> = const { Cell::new(0.0) };
}
/// how long the last `bake_atlas` took (ms, from `pcore::env::perf_now`)
pub fn last_bake_ms() -> f64 {
    LAST_BAKE_MS.with(Cell::get)
}

/// The terrain's own sheet: ground tiles, faces, masks, rims, flat decals, and the few model
/// sprites the terrain composes in (torches, bridge rails). Baked once, at the tile grid's
/// resolution. It also holds every prop once at that resolution: the far-zoom overview takes
/// its colours from there.
///
/// (The TS caches the sheet per scale and hands out the same object; here the caller keeps it.)
pub fn bake_atlas(scale: f64) -> AssetSheet {
    let t0 = perf_now();
    // (a piece a worker has baked already is taken as it is: see pre.rs)
    let n = atlas_pieces(scale).len();
    let mut ahead: Vec<Option<Sprite>> = (0..n).map(|i| crate::pre::take_atlas(scale, i)).collect();
    // the rest baked on all threads (each thread lists the pieces for itself: they are not Send),
    // then put in the sheet in the list's order
    let todo: Vec<bool> = ahead.iter().map(Option::is_none).collect();
    let made = pcore::par::map_init(
        n,
        || atlas_pieces(scale).into_iter().map(Some).collect::<Vec<_>>(),
        |pieces, i| {
            let (k, make) = pieces[i].take().expect("each piece once");
            (k, if todo[i] { Some(make()) } else { None })
        },
    );
    let mut sprites: IndexMap<String, Vec<Sprite>> = IndexMap::new();
    for (i, (k, s)) in made.into_iter().enumerate() {
        let s = s.or_else(|| ahead[i].take()).expect("a piece baked here or ahead");
        sprites.entry(k).or_default().push(s);
    }
    // room is kept for the wall tiles, which are baked as the map shows them (bake/walls.rs)
    let sheet = pack_sheet(&sprites, (1024.0 * scale).min(8192.0) as usize, 1024.0, 16.0 * 16.0 * scale);
    LAST_BAKE_MS.with(|c| c.set(perf_now() - t0));
    sheet
}

/// one sprite of the terrain's sheet: its key, and what bakes it
pub type Piece = (String, Box<dyn FnOnce() -> Sprite>);

/// Every sprite of `bake_atlas(scale)`, in the order it bakes and packs them. Each is a pure
/// function of the scale, so any of them can be baked elsewhere (a worker) and handed in.
pub fn atlas_pieces(scale: f64) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut put = |k: String, f: Box<dyn FnOnce() -> Sprite>| out.push((k, f));
    for &g in GROUND_IDS.iter() {
        for v in 0..4 {
            put(format!("g:{g}"), Box::new(move || ground_tile(g, f64::from(v), scale)));
        }
        for v in 0..2 {
            put(format!("f:{g}"), Box::new(move || face_strip(g, f64::from(v), scale)));
        }
    }
    for dir in 0..4 {
        for v in 0..3 {
            let v = f64::from(v);
            put(format!("m:{dir}"), Box::new(move || edge_mask(dir, v, false, scale)));
            put(format!("fm:{dir}"), Box::new(move || edge_mask(dir, v, true, scale)));
            put(format!("mc:{dir}"), Box::new(move || corner_mask(dir, v, scale)));
        }
    }
    for c in 0..4 {
        put(format!("mi:{c}"), Box::new(move || inner_mask(c, scale)));
    }
    for c in 0..4 {
        put(format!("dg:{c}"), Box::new(move || diagonal_mask(c, scale)));
    }
    for shape in [Shape::Round, Shape::Chamfer, Shape::Rock] {
        for bits in 0..16 {
            put(format!("wm:{}:{bits}", shape_name(shape)), Box::new(move || top_mask(shape, bits, scale)));
        }
    }
    for g in edge_grounds() {
        for i in 0..4 {
            put(format!("w:{g}:e{i}"), Box::new(move || rim_piece(g, RimKind::E, i, scale)));
            put(format!("w:{g}:oc{i}"), Box::new(move || rim_piece(g, RimKind::Oc, i, scale)));
            put(format!("w:{g}:ic{i}"), Box::new(move || rim_piece(g, RimKind::Ic, i, scale)));
        }
        for l in ['p', 'o', 'i'] {
            for r in ['p', 'o', 'i'] {
                put(format!("wf:{g}:{l}{r}"), Box::new(move || face_piece(g, 0.0, l, r, scale)));
            }
        }
    }
    for bits in 0..32 {
        put(format!("wb:{bits}"), Box::new(move || base_piece(bits, scale)));
    }
    // flat decals and the terrain's own model pieces are drawn into it, so they share its resolution;
    // the standing props are only here for their colours
    // (flat decals, content/props.ts, are baked at the terrain's resolution)
    let decals: Vec<String> = PROP_IDS.iter().filter(|&&d| prop(d).is_some_and(|p| p.decal)).map(|d| format!("d:{d}")).collect();
    let pm = Rc::new(prop_makers());
    for (k, (key, list)) in pm.iter().enumerate() {
        let sc = if decals.contains(key) { scale } else { 1.0 };
        for i in 0..list.len() {
            let pm = pm.clone();
            put(key.clone(), Box::new(move || (pm[k][i])(sc)));
        }
    }
    for o in object_models() {
        if static_key(&o.key) {
            let (model, seed) = (o.model, o.key.encode_utf16().count() as f64);
            put(o.key, Box::new(move || render_model(&model, seed, scale)));
        }
    }
    // 1 px checkerboard test sprite (d:255): verifies that every source pixel is drawn the same size
    put(
        "d:255".into(),
        Box::new(|| {
            let mut chk = Sprite::new(16, 16, 0.0, 0.0);
            for y in 0..16 {
                for x in 0..16 {
                    chk.set(x, y, if (x + y) & 1 != 0 { [250.0, 250.0, 250.0] } else { [10.0, 10.0, 10.0] }, 0.0, 0.0, 1.0, 0.0, None, 0.0);
                }
            }
            chk
        }),
    );
    out
}

/// dg:<corner>  the half of a tile toward a corner (0 NE, 1 SE, 2 SW, 3 NW): where ground of one
///              kind ends in a 45 degree line against another kind on the same level
fn diagonal_mask(c: u32, scale: f64) -> Sprite {
    let n = (16.0 * scale) as usize;
    let nf = n as f64;
    let mut m = Sprite::new(n, n, 0.0, 0.0);
    m.scale = scale;
    let cx = if c < 2 { nf } else { 0.0 };
    let cy = if c == 1 || c == 2 { nf } else { 0.0 };
    // soft like the other blend masks (alpha = weight, 0.5 on the diagonal): a hard cut takes the
    // diagonal itself, a height blend lets the two grounds' relief move it
    for y in 0..n {
        for x in 0..n {
            let sd = ((x as f64 + 0.5 - cx).abs() + (y as f64 + 0.5 - cy).abs() - nf) / scale / SQRT_2;
            let wgt = (0.5 - sd / 7.0).clamp(0.0, 1.0);
            if wgt <= 0.0 {
                continue;
            }
            m.set(x, y, [255.0, 255.0, 255.0], 0.0, 0.0, 1.0, 0.0, None, 0.0);
            m.alb[(y * n + x) * 4 + 3] = to_alpha(wgt);
        }
    }
    m
}

// ---------------------------------------------------------------- standing sprites, on demand
// Trees, props, objects and buildings live in a sheet of their own, at whatever resolution is
// asked for, and each is baked the first time something on screen needs it. Nothing is baked
// that is not used, so the resolution can be as high as the models are worth.

/// bakes one variant of a sprite at a scale
pub type Maker = Box<dyn Fn(f64) -> Sprite>;

fn prop_makers() -> IndexMap<String, Vec<Maker>> {
    let mut m: IndexMap<String, Vec<Maker>> = IndexMap::new();
    let mut add = |k: String, f: Maker| m.entry(k).or_default().push(f);
    for (d, n) in deco_variants() {
        let df = f64::from(d);
        let mut v = 0.0;
        while v < n {
            if let Some(model) = deco_model(d, v, false, false) {
                add(format!("d:{d}"), Box::new(move |sc| render_model(&model, v + df * 7.0, sc)));
            }
            v += 1.0;
        }
    }
    // the extra looks: snowy (on snowy ground) and glowing (underground)
    for &d in PROP_IDS.iter() {
        if let Some(sn) = prop(d).and_then(|p| p.snow) {
            let mut v = 0.0;
            while v < sn.n {
                add(format!("d:{d}:snow"), Box::new(move |sc| render_model(&deco_model(d, v, true, false).expect("a snowy prop has a model"), v + sn.salt, sc)));
                v += 1.0;
            }
        }
    }
    for &d in PROP_IDS.iter() {
        if let Some(gl) = prop(d).and_then(|p| p.glow) {
            let mut v = 0.0;
            while v < gl.n {
                add(format!("d:{d}:glow"), Box::new(move |sc| render_model(&deco_model(d, v, false, true).expect("a glowing prop has a model"), v + gl.salt, sc)));
                v += 1.0;
            }
        }
    }
    m
}

/// Every standing sprite the sprite sheet can bake, by key, in the TS's order.
pub fn makers() -> IndexMap<String, Vec<Maker>> {
    let mut m = prop_makers();
    for o in object_models() {
        if !static_key(&o.key) {
            let (model, seed) = (o.model, o.key.encode_utf16().count() as f64);
            m.insert(o.key, vec![Box::new(move |sc| render_model(&model, seed, sc))]);
        }
    }
    for wall in WALL_KINDS {
        for floors in 1..=2u32 {
            for mask in 0..16u32 {
                m.insert(format!("hp:{wall}:{floors}:{mask}"), vec![Box::new(move |sc| render_model(&house_piece(mask, floors, wall), f64::from(mask + floors * 16), sc))]);
            }
        }
    }
    m
}

/// Bake scales on offer: texels per px of the tile grid (1 = 16 texels per tile, 8 = 128).
pub const SPRITE_SCALES: [f64; 4] = [1.0, 2.0, 4.0, 8.0];

pub struct SpriteUpload {
    pub x: f64,
    pub y: f64,
    pub sprite: Sprite,
}

pub struct SpriteSheet {
    pub w: f64,
    pub h: f64,
    /// texels per px every sprite in this sheet is baked at
    pub scale: f64,
    /// frames of the sprites baked so far (a key appears once all its variants are in)
    pub frames: IndexMap<String, Vec<Frame>>,
    /// sprites baked since the last look, to be uploaded
    pub uploads: Vec<SpriteUpload>,
    pub cursor: Cursor,
    pub queue: Vec<String>,
    pub full: bool,
    /// total time spent baking sprites on demand (`deferredBakeMs`)
    pub deferred_bake_ms: f64,
    all: Rc<IndexMap<String, Vec<Maker>>>,
    /// sprites baked ahead on this machine's threads (`prebake`), by key
    ready: HashMap<String, Vec<Sprite>>,
}

impl SpriteSheet {
    /// The scale on offer for `px_per_tile` (rounded up; the largest past it).
    pub fn scale_for(px_per_tile: f64) -> f64 {
        SPRITE_SCALES.iter().copied().find(|&v| v * 16.0 >= px_per_tile).unwrap_or(SPRITE_SCALES[SPRITE_SCALES.len() - 1])
    }

    /// `spriteSheet(pxPerTile, maxTex)`: a new, empty sheet of standing sprites at `px_per_tile` (rounded up
    /// to a scale on offer). The TS keeps one and makes it anew when the scale changes: the caller does that
    /// here (compare `scale_for` with the current sheet's `scale`).
    pub fn new(px_per_tile: f64, max_tex: f64) -> SpriteSheet {
        let scale = Self::scale_for(px_per_tile);
        // room for a world's worth of sprites at this scale, within what the GPU takes
        let side = max_tex.min(if scale <= 1.0 { 2048.0 } else if scale <= 2.0 { 4096.0 } else { 8192.0 });
        SpriteSheet {
            w: side,
            h: side,
            scale,
            frames: IndexMap::new(),
            uploads: Vec::new(),
            cursor: Cursor { x: 0.0, y: 0.0, row_h: 0.0 },
            queue: Vec::new(),
            full: false,
            deferred_bake_ms: 0.0,
            ready: HashMap::new(),
            all: Rc::new(makers()),
        }
    }

    /// what `frames` will hold once asked for
    pub fn has(&self, key: &str) -> bool {
        self.all.contains_key(key)
    }

    /// the frames of a sprite if it is baked; otherwise it is queued and None comes back
    pub fn want(&mut self, key: &str) -> Option<&Vec<Frame>> {
        if self.frames.contains_key(key) {
            return self.frames.get(key);
        }
        if self.all.contains_key(key) && !self.queue.iter().any(|q| q == key) {
            self.queue.push(key.to_owned());
        }
        None
    }

    /// Bake queued sprites for up to `budget_ms` (always at least one); true while work remains.
    /// (The time only decides how many are baked in this call, never what they are.)
    pub fn bake_step(&mut self, budget_ms: f64) -> bool {
        self.step(budget_ms, false)
    }

    /// The live viewer consumes a single completed worker job, leaving the head queued if pending.
    pub fn step(&mut self, budget_ms: f64, workers: bool) -> bool {
        if self.queue.is_empty() || self.full {
            return false;
        }
        let t0 = perf_now();
        if !workers && pcore::par::threads() > 1 {
            self.prebake(&self.queue.clone());
        }
        loop {
            let head = &self.queue[0];
            let baked = crate::pre::take_sprite(head, self.scale);
            if workers && baked.is_none() {
                break;
            }
            let key = self.queue.remove(0);
            let mut list: Vec<Frame> = Vec::new();
            let all = self.all.clone();
            let makers = all.get(&key).expect("a queued key has makers");
            // (variants a worker has baked already are taken as they are: see pre.rs)
            // (and those baked on this machine's other threads: see prebake)
            let mut ahead = baked
                .or_else(|| self.ready.remove(&key))
                .filter(|v| v.len() == makers.len())
                .map(Vec::into_iter);
            for make in makers {
                let s = ahead.as_mut().and_then(Iterator::next).unwrap_or_else(|| make(self.scale));
                let c = &mut self.cursor;
                if c.x + s.w as f64 + 1.0 > self.w {
                    c.x = 0.0;
                    c.y += c.row_h + 1.0;
                    c.row_h = 0.0;
                }
                if c.y + s.h as f64 > self.h {
                    // (the TS warns on the console: 'sprite sheet full at', scale * 16, 'px per tile')
                    self.full = true;
                    break;
                }
                list.push(frame_of(&s, c.x, c.y));
                let (x, y) = (c.x, c.y);
                c.x += s.w as f64 + 1.0;
                c.row_h = c.row_h.max(s.h as f64);
                self.uploads.push(SpriteUpload { x, y, sprite: s });
            }
            if !self.full {
                self.frames.insert(key, list);
            }
            if workers || !(!self.queue.is_empty() && !self.full && perf_now() - t0 < budget_ms) {
                break;
            }
        }
        self.deferred_bake_ms += perf_now() - t0;
        !self.queue.is_empty()
    }

    /// Bakes the sprites of `keys` on all threads, ahead of `bake_step` (which still puts them in the
    /// sheet one by one, in its own order). Each thread makes its own makers: they are not Send.
    pub fn prebake(&mut self, keys: &[String]) {
        if pcore::par::threads() <= 1 || self.full {
            return;
        }
        let mut todo: Vec<(&String, usize)> = Vec::new();
        for k in keys {
            if !self.frames.contains_key(k) && !self.ready.contains_key(k) && !todo.iter().any(|t| t.0 == k) {
                todo.extend((0..self.all.get(k).map_or(0, Vec::len)).map(|j| (k, j)));
            }
        }
        if todo.len() < 2 {
            return;
        }
        let scale = self.scale;
        let made = pcore::par::map_init(todo.len(), makers, |m, i| (m.get(todo[i].0).expect("a key with makers")[todo[i].1])(scale));
        for ((k, _), s) in todo.into_iter().zip(made) {
            self.ready.entry(k.clone()).or_default().push(s);
        }
    }

    /// `bakePending()`
    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// every key this sheet can bake, in order
    pub fn keys(&self) -> impl Iterator<Item = &String> + '_ {
        self.all.keys()
    }
}

#[cfg(test)]
mod tests {
    use super::static_key;

    #[test]
    fn static_keys_are_the_torch_and_the_rails() {
        assert!(static_key("torch"));
        assert!(static_key("rail:h"));
        assert!(!static_key("torchbearer"));
        assert!(!static_key("torch:stand"));
        assert!(!static_key("o:ent:dock"));
    }
}
