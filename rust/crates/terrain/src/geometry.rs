//! Tile geometry of a terrain scene (`geometry.js` `compile`, `tileset.js`
//! `assignTiles`, `borders.js` `assignBorders`): one [`Tile`] per map cell
//! holding everything the baker reads, in the coordinates of that one tile.
mod borders;
mod model;
mod tiles;

use crate::Sector;

/// How far a stacked wall's seam shades the faces around it, in tiles.
pub const JOIN_REACH: f64 = 1.15;

/// The ground of the lowest floor (`scene.low`). Higher floors are sand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Ground {
    #[default]
    Grass,
    Sand,
}

/// A stacked-wall seam near a tile (`localContacts`), relative to the tile's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Contact {
    /// 0: the seam runs along x; 1: along y.
    pub axis: u8,
    pub line: f64,
    pub slope: f64,
    pub level: i32,
    pub lo: f64,
    pub hi: f64,
}

/// One exposed wall-to-ground lip crossing a tile (`assignBorders`), relative to its corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Edge {
    pub ax: i32,
    pub ay: i32,
    pub dx: i32,
    pub dy: i32,
    /// The crest (true) or the toe (false) of the wall.
    pub top: bool,
    pub level: i32,
    /// The landing's material.
    pub material: Ground,
}

/// Everything the baker needs about one map cell. Equal tiles bake equal pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// North, east, south and west triangular sectors.
    pub sectors: [Sector; 4],
    pub low: Ground,
    /// Grain variant of a tile with no wall (0 otherwise).
    pub variant: u8,
    /// Corner bits of the bedding variation (0 without a wall).
    pub corners: u8,
    pub contacts: Vec<Contact>,
    /// Sorted by level, side (bottom first), ax, ay, dx, dy.
    pub borders: Vec<Edge>,
}

impl Sector {
    /// `kind === 'lower'`: flat ground at level 0.
    pub fn lower(&self) -> bool {
        !self.wall && self.level == 0
    }
    /// The wall's facing (`'N'`, `'SE'`, ...) as its normal; equal facings have equal normals.
    pub fn facing(&self) -> (i32, i32) {
        (self.nx, self.ny)
    }
}

/// [`compile_with`] for generated scenes, whose lowest floor is grass.
pub fn compile(scene: &crate::Scene) -> Vec<Tile> {
    compile_with(scene, Ground::Grass)
}

/// One tile per cell, row by row. `low` is the scene's lowest ground (the
/// playground's hand-drawn winding cliff stands on sand).
///
/// An open contour (only hand-drawn fixtures have one) is closed off-map to
/// the east of its crest, at `w + 2`, as the playground's fixtures are.
pub fn compile_with(scene: &crate::Scene, low: Ground) -> Vec<Tile> {
    let model = model::Model::new(scene);
    let mut tiles = tiles::assign_tiles(&model, low);
    borders::assign_borders(&model, &mut tiles, low);
    tiles
}
