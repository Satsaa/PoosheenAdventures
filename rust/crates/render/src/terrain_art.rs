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
        dim.terrain_tiles.as_ref().map(|bytes| Self::decode(bytes, dim.w, dim.h))
    }

    pub fn decode(bytes: &[u8], w: usize, h: usize) -> Result<Self, String> {
        let layer = Layer::decode(bytes)?;
        if (layer.w(), layer.h()) != (w, h) {
            return Err(format!("terrain tiles for {}x{} tiles, expected {w}x{h}", layer.w(), layer.h()));
        }
        let ids: Vec<u32> = (0..w * h).map(|i| layer.tile_id(i) as u32).collect();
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

    /// [`TerrainArt::bake`] and what each texel is (`size * size * 2` bytes, `pterrain::art::info`):
    /// its class (ground or which water) and its height in storeys, as the art draws the landform.
    pub fn bake_info(&self, id: usize, size: usize, blend: u8) -> (Vec<u8>, Vec<u8>) {
        self.layer.bake_tile_info(id, size, blend)
    }

    /// the highest storey in recipe `id` (a face's crest): the storey its tile's lift stands for
    pub fn top(&self, id: usize) -> i32 {
        self.layer.recipe(id).tile.sectors.iter().map(|s| s.level).max().unwrap_or(0)
    }

    pub fn fall_directions(&self) -> Vec<u8> {
        self.layer.fall_directions()
    }

    /// the layer itself (its recipes' tiles and heights)
    pub fn layer(&self) -> &Layer {
        &self.layer
    }

    /// recipe `id`'s cliff faces for light, a word for each of its four sectors
    /// ([`crate::art_faces::face_code`]; 0: none there)
    pub fn face_codes(&self, id: usize) -> [u32; 4] {
        let top = self.top(id);
        self.layer.recipe(id).tile.sectors.map(|s| crate::art_faces::face_code(&s, top))
    }

    /// whether a cliff face runs through recipe `id` (its ground is not all at one height)
    pub fn walled(&self, id: usize) -> bool {
        self.layer.recipe(id).tile.sectors.iter().any(|s| s.wall)
    }

    /// whether the art paints water at the middle of tile i (a river, pond, falls or the sea)
    pub fn wet(&self, i: usize) -> bool {
        pterrain::art::is_water(self.layer.material(i))
    }

    /// One RGB swatch per recipe. The default overview borrows the swatches
    /// already filtered from full tile bakes in the generation worker.
    pub fn small(&self, opx: usize, blend: u8) -> std::borrow::Cow<'_, [[u8; 3]]> {
        self.layer.overview_tiles(opx, blend)
    }

}

/// The art's open sea colour (0..1): what its sea texels are lit against, as `uSeaAvg`.
pub fn ocean_rgb() -> [f64; 3] {
    pterrain::art::material_color(1).map(|c| f64::from(c) / 255.0)
}

/// Material id (G-buffer `oE.a`) of the art's land drawn on ground `g`: its ground's own, or earth
/// under a liquid (its water texels say which water they are, see ART_FS).
pub fn art_mat(g: u8) -> f64 {
    if tile(g).liquid { bake::ground::ground_mat(T::DIRT) } else { bake::ground::ground_mat(g) }
}

/// What the composed terrain still draws of each tile once the art is its ground.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    /// nothing: natural ground and water, their shores, rims, cut halves, cliff faces and falls are
    /// all in the art
    Art,
    /// only the tile's own top (roads, decks, stairs, lava), flat over the art: no rims, corner cuts,
    /// wall feet or faces (the art already draws the landform those would draw again)
    Top,
    /// everything, faces included: built walls and the tiles buildings stand on
    All,
}

/// Whether a tile of ground `g` is composed whole over the art, faces included (and so keeps its
/// own heights and shadows): the tiles buildings stand on (`in_structure`) and built walls and
/// floors. Stairs are only a top: the art draws the face they climb.
pub fn composed_whole(g: u8, in_structure: bool) -> bool {
    in_structure || (tile(g).built && g != T::STAIRS)
}

/// Per tile, [`Drawn`]. Without art every tile is `All`. And per tile, whether its art is flat dry
/// ground a path beside it may cross (see [`ArtMask::carries_path`]).
pub struct ArtMask(Option<(Vec<Drawn>, Vec<bool>)>);

impl ArtMask {
    /// every tile composed
    pub fn none() -> Self {
        Self(None)
    }
    pub fn of(dim: &Dimension) -> Self {
        match TerrainArt::of(dim) {
            None => Self(None),
            Some(art) => Self::with(dim, art.ok().as_ref()),
        }
    }
    /// [`ArtMask::of`] with the dimension's layer already decoded (None: it would not decode, and
    /// the tile atlas supplies the whole scene).
    pub fn with(dim: &Dimension, art: Option<&TerrainArt>) -> Self {
        let Some(art) = art else { return Self::none() };
        let mut built = vec![false; dim.w * dim.h];
        for s in dim.structures.iter().flatten() {
            for &i in &s.tiles {
                if let Some(b) = built.get_mut(i) {
                    *b = true;
                }
            }
        }
        let drawn: Vec<Drawn> = (0..dim.w * dim.h)
            .map(|i| {
                let g = dim.ground[i];
                let t = tile(g);
                if composed_whole(g, built[i]) {
                    Drawn::All
                } else if g == T::VOID {
                    Drawn::Top
                } else if g == T::SAND && art.layer.material(i) == pterrain::geography::water::OCEAN {
                    // Sandbars and cays are placed in open sea after the watershed is baked.
                    Drawn::Top
                } else if (g == T::STAIRS && art.layer.recipe(art.id(i)).stairs.is_some()) || (t.natural && !t.liquid) {
                    Drawn::Art
                } else if t.liquid && !t.molten && art.wet(i) {
                    // the art's water, with its falls, shores and banks, is the water
                    Drawn::Art
                } else {
                    Drawn::Top
                }
            })
            .collect();
        let open = (0..dim.w * dim.h).map(|i| {
            drawn[i] == Drawn::Art && !tile(dim.ground[i]).liquid && !art.wet(i)
                && !art.walled(art.id(i))
        }).collect();
        Self(Some((drawn, open)))
    }
    pub fn active(&self) -> bool {
        self.0.is_some()
    }
    pub fn at(&self, i: usize) -> Drawn {
        self.0.as_ref().map_or(Drawn::All, |d| d.0[i])
    }
    /// Whether tile i has flat dry ground on which the stroke of a
    /// path on a tile beside it is drawn where it reaches: a path that runs diagonally, from corner to
    /// corner, crosses the corners of the tiles beside it as one band, not a row of squares.
    pub fn carries_path(&self, i: usize) -> bool {
        self.0.as_ref().is_some_and(|d| d.1[i])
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
        let size = native.clamp(4, 128);
        let side = (max_side / size).max(1);
        // Detail chunks keep their composited pixels on the GPU. Only the recipes
        // for the active chunk have to coexist in this staging texture.
        // Room for two chunks at least: a chunk baked over several frames (no workers) keeps its
        // tiles while the view moves on to the next one and back.
        let budget_slots = (8 * 1024 * 1024) / (4 * size * size);
        let slots = recipes.max(1).min(budget_slots.max(2 * min_slots)).min(side * side);
        let cols = ((slots as f64).sqrt().ceil() as usize).min(side);
        let rows = slots.div_ceil(cols);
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

/// A small layer for tests: a raised block in the middle of a `w` by `h` map, three biomes west to
/// east (`Layer::encode` bytes, as `Dimension::terrain_tiles` holds them).
#[doc(hidden)]
pub fn sample_layer(w: usize, h: usize) -> Vec<u8> {
    sample_layer_with(w, h, &[])
}

/// [`sample_layer`] with water (`WATER` kinds: 1 ocean, 2 pond, 4 river, ...) in the cells given.
#[doc(hidden)]
pub fn sample_layer_with(w: usize, h: usize, wet: &[(usize, u8)]) -> Vec<u8> {
    use pterrain::{Contour, Scene};
    let (x0, y0, x1, y1) = (w as i32 / 4, h as i32 / 4, 3 * w as i32 / 4, 3 * h as i32 / 4);
    let ring = |d: i32| vec![[x0 - d, y0 - d], [x1 + d, y0 - d], [x1 + d, y1 + d], [x0 - d, y1 + d]];
    let scene = Scene { w, h, contours: vec![Contour { level: 1, hole: false, closed: true, toe: ring(1), crest: ring(0) }], local_terraces: false };
    let n = w * h;
    let biome: Vec<u8> = (0..n).map(|i| (i % w * 3 / w) as u8).collect();
    let mut water = vec![0; n];
    for &(i, k) in wet {
        water[i] = k;
    }
    Layer::new(w, h, pterrain::geometry::compile(&scene), &water, &vec![-1; n], &vec![0; n], &biome, &vec![0; n]).encode()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_keeps_the_selected_resolution_with_a_bounded_working_set() {
        for (size, chunk_tiles) in [(16, 1056), (32, 1056), (64, 272), (128, 72)] {
            let g = ArtGrid::new(4502, size, 2048, chunk_tiles);
            assert_eq!(g.size, size);
            assert!(g.slots() >= 2 * chunk_tiles);
            assert!(g.w() <= 2048 && g.h() <= 2048);
            assert!(g.w() * g.h() * 4 <= 10 * 1024 * 1024);
        }
        let g = ArtGrid::new(10, 16, 4096, 1056);
        assert_eq!((g.cols, g.rows, g.at(5)), (4, 3, (16, 16)));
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
    fn a_layer_decodes_and_bakes_opaque_tiles() {
        let (w, h) = (16, 12);
        let bytes = sample_layer(w, h);
        let art = TerrainArt::decode(&bytes, w, h).unwrap();
        assert_eq!(art.ids().len(), w * h);
        assert!(art.recipes() > 4, "{} recipes", art.recipes());
        assert!(art.ids().iter().all(|&id| (id as usize) < art.recipes()));
        for id in [0, art.recipes() - 1] {
            let px = art.bake(id, 16, BLEND_BOTH);
            assert_eq!(px.len(), 16 * 16 * 4);
            assert!(px.chunks(4).all(|p| p[3] == 255));
        }
        assert!(TerrainArt::decode(&bytes[..bytes.len() / 2], w, h).is_err());
        assert!(TerrainArt::decode(b"nope", w, h).is_err());
        // a layer of another map size is refused
        assert!(TerrainArt::decode(&bytes, h, w).is_err());
        // the overview's colour of a recipe is the average of its pixels (at 16 texels)
        let small = art.small(1, BLEND_BOTH);
        assert_eq!(small.len(), art.recipes());
        let px = art.bake(3, 16, BLEND_BOTH);
        let avg = |c: usize| ((px.chunks(4).map(|p| u32::from(p[c])).sum::<u32>() + 128) / 256) as u8;
        assert_eq!(small[3], [avg(0), avg(1), avg(2)]);
        assert_eq!(art.small(2, BLEND_BOTH).len(), art.recipes() * 4);
    }

    #[test]
    fn the_art_takes_natural_ground_and_leaves_what_is_built() {
        let (w, h) = (8, 4);
        let mut d = gen::tile_util::new_dim("t", "t", pcore::types::DimKind::Overworld, w, h, 1, 1, None);
        d.ground.fill(T::GRASS);
        assert!(!ArtMask::of(&d).active());
        assert_eq!(ArtMask::of(&d).at(0), Drawn::All);
        // (the art's water: a pond in the middle of cell 8, none under cell 1)
        d.terrain_tiles = Some(canon::U8a(sample_layer_with(w, h, &[(8, 2), (12, pterrain::geography::water::OCEAN)])));
        d.ground[1] = T::WATER;
        d.ground[2] = T::PATH;
        d.ground[3] = T::VOID;
        d.ground[4] = T::STONE;
        d.ground[8] = T::WATER;
        d.ground[12] = T::SAND;
        d.ground[9] = T::STAIRS;
        d.ground[10] = T::WALL;
        d.ground[11] = T::LAVA;
        d.structures = Some(vec![pcore::types::Structure {
            id: "h".into(), kind: "house".into(), style: "timber-red".into(), tiles: vec![4, 5], door: pcore::types::Xy { x: 4.0, y: 2.0 }, floors: 1,
        }]);
        let m = ArtMask::of(&d);
        assert!(m.active());
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(|i| m.at(i)), [Drawn::Art, Drawn::Top, Drawn::Top, Drawn::Top, Drawn::All, Drawn::All, Drawn::Art]);
        // water the art paints is the art's (its falls and shores with it); stairs are a top on the
        // face the art draws; built walls stay whole; lava is composed
        assert_eq!([8, 9, 10, 11].map(|i| m.at(i)), [Drawn::Art, Drawn::Top, Drawn::All, Drawn::Top]);
        assert_eq!(m.at(12), Drawn::Top, "the landed sandbar covers the baked ocean");
        // A damaged layer falls back to the full tile atlas.
        d.terrain_tiles = Some(canon::U8a(b"nope".to_vec()));
        assert!(!ArtMask::of(&d).active());
    }

    /// What compose_static still draws once a dimension has art: no natural ground or cliff faces,
    /// but its water and roads.
    #[test]
    fn composed_terrain_leaves_natural_ground_and_cliffs_to_the_art() {
        let w = 16;
        let mut d = gen::tile_util::new_dim("t", "t", pcore::types::DimKind::Overworld, w, w, 1, 1, None);
        d.ground.fill(T::GRASS);
        for y in 4..12 {
            for x in 4..12 {
                d.elev[y * w + x] = 2;
            }
        }
        d.ground[w + 1] = T::WATER;
        d.ground[w + 2] = T::PATH;
        // roads at the block's west and south feet, stairs down its south face, a rampart on its east edge
        d.ground[8 * w + 3] = T::PATH;
        d.ground[12 * w + 6] = T::PATH;
        d.ground[11 * w + 8] = T::STAIRS;
        d.ground[8 * w + 11] = T::WALL;
        let sheet = bake::bake_atlas(1.0);
        let build = |d: &Dimension| {
            let ve = crate::terrain::compute_ve(d);
            let lay = crate::compose::layout(d, &ve.ve, ve.void_elev);
            let out = crate::compose::build_static(d, &lay, &sheet, 7.0, None, None);
            out.inst.f[..out.inst.n * crate::compose::FLOATS].chunks_exact(crate::compose::FLOATS).map(|p| p.to_vec()).collect::<Vec<_>>()
        };
        let at = |inst: &[Vec<f32>], x: usize, y: usize| inst.iter().filter(|p| (p[9], p[10]) == (x as f32, y as f32)).count();
        let wall = crate::compose::auto::WALLFACE;
        let faces = |inst: &[Vec<f32>]| inst.iter().filter(|p| (wall..wall + (4 << 15)).contains(&(p[11] as u32))).count();
        let plain = build(&d);
        assert!(faces(&plain) > 0 && at(&plain, 8, 1) > 0);
        d.terrain_tiles = Some(canon::U8a(sample_layer(w, w)));
        let art = build(&d);
        // (the rampart's faces fall on the tile east of it)
        let natural: Vec<_> = art.iter().filter(|p| p[10] != 8.0 || !(11.0..=12.0).contains(&p[9])).cloned().collect();
        assert_eq!(faces(&natural), 0, "the cliff faces are in the art");
        assert!(faces(&art) > 0, "the rampart's are not");
        assert!(at(&art, 8, 1) < at(&plain, 8, 1), "grass is in the art");
        assert!(at(&art, 8, 8) < at(&plain, 8, 8), "so is the top of the block");
        assert!(at(&art, 1, 1) > 0 && at(&art, 2, 1) > 0, "water and roads are still composed");
        assert!(art.len() < plain.len());
        // a top over the art is its square alone: no rims, cut corners, contact feet or faces; a road
        // not even that: only its stroke (on the art's ground)
        let only = |inst: &[Vec<f32>], x: usize, y: usize| inst.iter().filter(|p| (p[9], p[10]) == (x as f32, y as f32)).cloned().collect::<Vec<_>>();
        for (x, y) in [(3, 8), (6, 12), (8, 11)] {
            let (alone, top) = (only(&plain, x, y), only(&art, x, y));
            assert!(y == 11 || alone.iter().any(|p| p[11] != 0.0), "{x},{y} has edges when composed alone: {alone:?}");
            if y == 11 {
                assert_eq!((top[0][2], top[0][3], top[0][6], top[0][11]), (16.0, 16.0, -1.0, 0.0), "{x},{y}: a plain square");
            } else {
                assert!(!top.is_empty() && top.iter().all(|p| p[7] < 0.0), "{x},{y}: a road's stroke alone: {top:?}");
            }
            assert!(top.len() <= alone.len() && top.iter().all(|p| p[11] == 0.0 && p[2] == 16.0 && p[3] == 16.0), "{x},{y}: {top:?}");
        }
        // a built wall keeps its edges
        assert_eq!(only(&art, 11, 8), only(&plain, 11, 8), "the rampart is composed whole");
    }

    /// A road over the art is a band of gravel on the art's own ground: no square of the sheet's ground
    /// around each of its tiles, and where it runs diagonally its stroke goes on over the corners of
    /// the flat art beside it, so the band is unbroken. Nothing else of the art is drawn over.
    #[test]
    fn diagonal_roads_over_the_art_are_one_band_on_its_ground() {
        let w = 24;
        let mut d = gen::tile_util::new_dim("t", "t", pcore::types::DimKind::Overworld, w, w, 1, 1, None);
        d.ground.fill(T::GRASS);
        for y in 6..18 {
            for x in 6..18 {
                d.elev[y * w + x] = 2;
            }
        }
        let diagonal = [(0, 1), (1, 2), (2, 3)];
        let straight = [(8, 21), (9, 21), (10, 21), (11, 21)];
        for &(x, y) in diagonal.iter().chain(&straight) {
            d.ground[y * w + x] = T::PATH;
        }
        let sheet = bake::bake_atlas(1.0);
        let build = |d: &Dimension| {
            let ve = crate::terrain::compute_ve(d);
            let lay = crate::compose::layout(d, &ve.ve, ve.void_elev);
            let out = crate::compose::build_static(d, &lay, &sheet, 7.0, None, None);
            out.inst.f[..out.inst.n * crate::compose::FLOATS].chunks_exact(crate::compose::FLOATS).map(|p| p.to_vec()).collect::<Vec<_>>()
        };
        let only = |inst: &[Vec<f32>], x: usize, y: usize| inst.iter().filter(|p| (p[9], p[10]) == (x as f32, y as f32)).cloned().collect::<Vec<_>>();
        let stroke = |p: &Vec<f32>| p[7] < 0.0 && p[11] == 0.0 && (p[2], p[3]) == (16.0, 16.0);
        // without art (a dungeon, a world without baked tiles) every road tile keeps its ground square
        let plain = build(&d);
        for &(x, y) in &diagonal {
            assert!(only(&plain, x, y).iter().any(|p| p[7] >= 0.0), "{x},{y}: composed alone, a road stands on its square");
        }
        d.terrain_tiles = Some(canon::U8a(sample_layer(w, w)));
        let mask = ArtMask::of(&d);
        assert!(mask.carries_path(w + 1) && !mask.carries_path(5 * w + 10), "flat art carries a road's stroke, a cliff face not");
        let art = build(&d);
        for &(x, y) in diagonal.iter().chain(&straight) {
            let top = only(&art, x, y);
            assert!(!top.is_empty() && top.iter().all(stroke), "{x},{y}: the road's stroke alone: {top:?}");
        }
        // the art either side of the diagonal carries the band over its corner, once
        for (x, y) in [(1, 1), (0, 2), (2, 2), (1, 3)] {
            let band = only(&art, x, y);
            assert!(band.len() == 1 && stroke(&band[0]), "{x},{y}: the band over its corner: {band:?}");
        }
        // art beside a straight road, off the end of the diagonal, or away from any road: untouched
        for (x, y) in [(9, 20), (9, 22), (12, 21), (3, 3), (2, 4), (3, 2), (20, 2)] {
            assert!(only(&art, x, y).is_empty(), "{x},{y}: {:?}", only(&art, x, y));
        }
    }

    #[test]
    fn gravel_ends_where_the_shelf_stairs_begin() {
        let world = gen::index::generate_world("1pk9tes", None).unwrap();
        let dim = world
            .dims
            .iter()
            .find(|d| d.kind == pcore::types::DimKind::Overworld)
            .unwrap();
        let ve = crate::terrain::compute_ve(dim);
        let layout = crate::compose::layout(dim, &ve.ve, ve.void_elev);
        let area = crate::compose::TileRect {
            x0: 58.,
            y0: 73.,
            x1: 65.,
            y1: 79.,
        };
        let sheet = bake::bake_atlas(1.0);
        let batch = crate::compose::build_static(dim, &layout, &sheet, 7., Some(area), None);
        let instances = &batch.inst.f[..batch.inst.n * crate::compose::FLOATS];
        for (x, y) in [(60, 76), (61, 75), (61, 76), (62, 75), (62, 76), (63, 76)] {
            let at = instances.chunks_exact(crate::compose::FLOATS).any(|sprite| {
                sprite[9] == x as f32 && sprite[10] == y as f32 && sprite[7] < 0. && sprite[11] == 0.
            });
            assert_eq!(at, x == 60 || x == 63, "road crossing at {x},{y}");
            if dim.ground[y * dim.w + x] == T::STAIRS {
                assert_eq!(ArtMask::of(dim).at(y * dim.w + x), Drawn::Art);
            }
        }
    }

    #[test]
    fn blend_snaps_into_the_four_modes() {
        assert_eq!([blend_of(-1.0), blend_of(0.4), blend_of(2.0), blend_of(9.0), blend_of(f64::NAN)], [0, 0, 2, 3, 3]);
    }
}
