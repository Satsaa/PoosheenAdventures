//! The approved baked terrain tiles of a dimension (`Dimension::terrain_tiles`, a
//! `pterrain::art::Layer`): what the renderer draws as the ground layer of every tile.
//!
//! The art is geometric: a tile's texture already shows whatever of the landform falls inside its
//! square, including the cliff faces that hang over the two rows south of a crest. So each tile is
//! drawn as exactly its own unit square of the original grid: no lift up the screen, no faces drawn
//! below it, no rims. Every texel is opaque, so it is the bottom of the static terrain, and what the
//! game builds on it (water, roads, decks, stairs, buildings and their floors, decals, rails, torches)
//! is composed over it as before.
//!
//! Who draws what, in one place: [`ArtMask`].

use content::{tile, T};
use pcore::types::Dimension;
use pterrain::art::Layer;

/// `Layer::bake_tile`'s `blend` (the playground's wall blend): 0 off, 1 bottom, 2 top, 3 both.
pub const BLEND_BOTH: u8 = 3;

/// a blend setting's value as the layer takes it (anything else snaps into 0..=3)
pub fn blend_of(v: f64) -> u8 {
    if v.is_nan() { BLEND_BOTH } else { v.round().clamp(0.0, 3.0) as u8 }
}

/// A dimension's decoded layer: the recipe of every tile, and how to bake one.
pub struct TerrainArt {
    layer: Layer,
    ids: Vec<u32>,
    recipes: usize,
}

impl TerrainArt {
    /// None: the dimension has no baked tiles (its terrain is composed from the atlas, as before).
    pub fn of(dim: &Dimension) -> Option<Result<Self, String>> {
        dim.terrain_tiles.as_ref().map(|bytes| Self::decode(bytes, dim.w * dim.h))
    }

    pub fn decode(bytes: &[u8], n: usize) -> Result<Self, String> {
        let layer = Layer::decode(bytes)?;
        let ids: Vec<u32> = (0..n).map(|i| layer.tile_id(i) as u32).collect();
        let recipes = layer.recipes();
        if let Some(bad) = ids.iter().find(|&&id| id as usize >= recipes) {
            return Err(format!("terrain tile recipe {bad} of {recipes}"));
        }
        Ok(Self { layer, ids, recipes })
    }

    /// the recipe of tile i (y * w + x); equal recipes bake equal pixels
    pub fn id(&self, i: usize) -> usize {
        self.ids[i] as usize
    }
    pub fn ids(&self) -> &[u32] {
        &self.ids
    }
    /// how many distinct recipes there are (ids run 0..recipes)
    pub fn recipes(&self) -> usize {
        self.recipes
    }
    /// RGBA, `size * size * 4` bytes, row 0 north
    pub fn bake(&self, id: usize, size: usize, blend: u8) -> Vec<u8> {
        let px = self.layer.bake_tile(id, size, blend);
        debug_assert_eq!(px.len(), size * size * 4);
        px
    }

    /// Every recipe box-filtered to `opx * opx` RGB (for the overview), from a bake at `size`.
    pub fn small(&self, opx: usize, blend: u8) -> Vec<[u8; 3]> {
        let size = opx.max(4).next_multiple_of(opx);
        let k = size / opx;
        let mut out = Vec::with_capacity(self.recipes * opx * opx);
        for id in 0..self.recipes {
            let px = self.bake(id, size, blend);
            for oy in 0..opx {
                for ox in 0..opx {
                    let mut sum = [0u32; 3];
                    for y in oy * k..(oy + 1) * k {
                        for x in ox * k..(ox + 1) * k {
                            let o = 4 * (y * size + x);
                            for c in 0..3 {
                                sum[c] += u32::from(px[o + c]);
                            }
                        }
                    }
                    let n = (k * k) as u32;
                    out.push(sum.map(|s| ((s + n / 2) / n) as u8));
                }
            }
        }
        out
    }
}

/// Material id (G-buffer `oE.a`) of the art drawn on ground `g`: its ground's own, except under
/// liquids, which are composed over the art with theirs.
pub fn art_mat(g: u8) -> f64 {
    if tile(g).liquid { bake::ground::ground_mat(T::DIRT) } else { bake::ground::ground_mat(g) }
}

/// What the composed terrain still draws of each tile once the art is its ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// nothing: natural ground, its rims, cut halves and cliff faces are all in the art
    Art,
    /// the tile's own top (water, roads, marsh, decks, stairs, floors), but no wall faces below it:
    /// in the art the landform's faces are already painted where they fall
    Top,
    /// everything, faces included: built walls and the tiles buildings stand on
    All,
}

/// Per tile, [`Drawn`]. Without art every tile is `All`.
pub struct ArtMask(Option<Vec<Drawn>>);

impl ArtMask {
    /// every tile composed
    pub fn none() -> Self {
        Self(None)
    }
    pub fn of(dim: &Dimension) -> Self {
        if dim.terrain_tiles.is_none() {
            return Self(None);
        }
        let mut built = vec![false; dim.w * dim.h];
        for s in dim.structures.iter().flatten() {
            for &i in &s.tiles {
                if let Some(b) = built.get_mut(i) {
                    *b = true;
                }
            }
        }
        let drawn = (0..dim.w * dim.h)
            .map(|i| {
                let g = dim.ground[i];
                let t = tile(g);
                if built[i] || t.built {
                    Drawn::All
                } else if t.natural && g != T::VOID {
                    Drawn::Art
                } else {
                    Drawn::Top
                }
            })
            .collect();
        Self(Some(drawn))
    }
    pub fn active(&self) -> bool {
        self.0.is_some()
    }
    pub fn at(&self, i: usize) -> Drawn {
        self.0.as_ref().map_or(Drawn::All, |d| d[i])
    }
}

/// An atlas of baked tiles: `cols * rows` slots of `size` texels a side, slot `k` at column
/// `k % cols`, row `k / cols`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArtGrid {
    pub size: usize,
    pub cols: usize,
    pub rows: usize,
}

impl ArtGrid {
    /// The atlas for `recipes` tiles, at most `max_side` texels a side: baked at `native` texels a
    /// side (the texels per tile of the chunks they are drawn into, so a texel of art is a texel of
    /// the G-buffer), as many slots as there are recipes where they fit, and halved only where not even
    /// `min_slots` (the tiles one chunk draws) would fit (the shader scales the art up).
    pub fn new(recipes: usize, native: usize, max_side: usize, min_slots: usize) -> Self {
        let recipes = recipes.max(1);
        let mut size = native.clamp(4, 128).min(max_side.max(4));
        while size > 4 && (max_side / size).pow(2) < recipes.min(min_slots) {
            size /= 2;
        }
        let side = (max_side / size).max(1);
        let cols = ((recipes as f64).sqrt().ceil() as usize).clamp(1, side);
        let rows = recipes.div_ceil(cols).clamp(1, side);
        Self { size, cols, rows }
    }
    pub fn w(&self) -> usize {
        self.cols * self.size
    }
    pub fn h(&self) -> usize {
        self.rows * self.size
    }
    pub fn slots(&self) -> usize {
        self.cols * self.rows
    }
    /// texel origin of slot `k`
    pub fn at(&self, k: usize) -> (usize, usize) {
        ((k % self.cols) * self.size, (k / self.cols) * self.size)
    }
}

/// Which recipe is in which slot of an [`ArtGrid`]. Where every recipe fits, each is baked once;
/// where not (a big layer at native resolution), slots are handed out until the atlas is full, then
/// all of them are freed for the next chunk: a composed chunk keeps its pixels, so the atlas only
/// has to hold the tiles of the chunk being composed.
pub struct ArtSlots {
    pub grid: ArtGrid,
    slot: Vec<u32>,
    next: usize,
}

const NO_SLOT: u32 = u32::MAX;

impl ArtSlots {
    pub fn new(grid: ArtGrid, recipes: usize) -> Self {
        Self { grid, slot: vec![NO_SLOT; recipes], next: 0 }
    }
    /// texel origin of recipe `id`, if it is in the atlas
    pub fn at(&self, id: usize) -> Option<(usize, usize)> {
        match self.slot.get(id) {
            Some(&k) if k != NO_SLOT => Some(self.grid.at(k as usize)),
            _ => None,
        }
    }
    /// Of the distinct recipes `need`, those to bake so that all of them are in the atlas: the
    /// missing ones, or, where those would not fit beside what is there, all of them (the atlas is
    /// emptied for them).
    pub fn make_room(&mut self, need: &[usize]) -> Vec<usize> {
        let missing: Vec<usize> = need.iter().copied().filter(|&id| self.at(id).is_none()).collect();
        if self.next + missing.len() <= self.grid.slots() {
            return missing;
        }
        self.clear();
        need.to_vec()
    }
    pub fn clear(&mut self) {
        self.slot.fill(NO_SLOT);
        self.next = 0;
    }
    /// Where a bake of recipe `id` goes: its slot, a new one, or None (unknown id, or the atlas is
    /// full: it is baked again when a chunk needs it).
    pub fn place(&mut self, id: usize) -> Option<(usize, usize)> {
        let k = *self.slot.get(id)?;
        if k != NO_SLOT {
            return Some(self.grid.at(k as usize));
        }
        if self.next >= self.grid.slots() {
            return None;
        }
        self.slot[id] = self.next as u32;
        self.next += 1;
        Some(self.grid.at(self.next - 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_atlas_keeps_the_native_size_and_holds_every_recipe_where_it_can() {
        let g = ArtGrid::new(900, 32, 4096, 1100);
        assert_eq!((g.size, g.cols, g.rows), (32, 30, 30));
        // 4,502 recipes at 128 texels: no room for all of them, but for a chunk's (72 at 8 texels per px)
        let g = ArtGrid::new(4502, 128, 4096, 72);
        assert_eq!((g.size, g.cols, g.rows), (128, 32, 32));
        let g = ArtGrid::new(4502, 128, 4096, 1100);
        assert_eq!(g.size, 64);
        let g = ArtGrid::new(4502, 64, 4096, 1100);
        assert_eq!((g.size, g.slots()), (64, 64 * 64));
        let g = ArtGrid::new(4502, 32, 4096, 1100);
        assert!(g.slots() >= 4502 && g.size == 32 && g.w() <= 4096 && g.h() <= 4096, "{g:?}");
        // a small texture limit halves the size until a chunk's tiles fit
        let g = ArtGrid::new(4502, 64, 2048, 1100);
        assert_eq!(g.size, 32);
        let g = ArtGrid::new(1, 16, 4096, 1100);
        assert_eq!((g.size, g.cols, g.rows), (16, 1, 1));
        let g = ArtGrid::new(10, 16, 4096, 1100);
        assert_eq!(g.at(5), (16, 16));
    }

    #[test]
    fn slots_are_reused_once_the_atlas_is_full() {
        let mut s = ArtSlots::new(ArtGrid { size: 8, cols: 2, rows: 2 }, 10);
        assert_eq!(s.make_room(&[1, 2, 3]), vec![1, 2, 3]);
        for id in [1, 2, 3] {
            assert!(s.place(id).is_some());
        }
        assert_eq!(s.at(2), Some((8, 0)));
        // one more fits beside them
        assert_eq!(s.make_room(&[2, 4]), vec![4]);
        assert_eq!(s.place(4), Some((8, 8)));
        assert_eq!(s.place(5), None, "full");
        assert_eq!(s.place(4), Some((8, 8)), "already there");
        // two more do not: the atlas is emptied and all of the chunk's are baked
        assert_eq!(s.make_room(&[3, 5, 6]), vec![3, 5, 6]);
        assert_eq!(s.at(1), None);
        assert_eq!(s.place(6), Some((0, 0)));
        assert_eq!(s.place(99), None, "unknown recipe");
    }

    #[test]
    fn blend_snaps_into_the_four_modes() {
        assert_eq!([blend_of(-1.0), blend_of(0.4), blend_of(2.0), blend_of(9.0), blend_of(f64::NAN)], [0, 0, 2, 3, 3]);
    }
}
