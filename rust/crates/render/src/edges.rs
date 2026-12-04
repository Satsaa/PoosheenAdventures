//! The pieces of the transition table (`content::transitions::Piece`) as the sheet keys they read,
//! and the pieces drawn where ground ends over a drop (`Relation::Void`): the cloud's scalloped
//! border over open sky, and a face falling into a chasm or the sky. The composer draws with these,
//! and the coverage check (`cli test edges`) asks for the same keys.

use crate::compose::{flag, InstBuf, P};
use bake::drops::{BEYOND, CLOUD_EDGE, CLOUD_RIM, CLOUD_UNDER};
use bake::Frame;
use content::{is_drop, pieces, tile, Piece};
use shape::cloud_edge::{blob, hangs};
use indexmap::IndexMap;

/// The sheet keys piece set `piece` reads for ground `g` (every one must be in the sheet).
pub fn piece_keys(piece: Piece, g: u8) -> Vec<String> {
    let face = format!("wall:{}", tile(g).face_ground.unwrap_or(g));
    match piece {
        Piece::WallFace => vec![face],
        Piece::StairFace => content::BiomeId::ALL.iter().map(|b| format!("stairs:{}", b.name())).collect(),
        Piece::Rims => (0..4).flat_map(|c| [format!("w:{g}:oc{c}"), format!("w:{g}:ic{c}")]).collect(),
        Piece::FloatingRock => vec!["floating-rock".into(), "floating-top".into()],
        Piece::CloudEdge => vec![CLOUD_EDGE.into(), CLOUD_RIM.into(), CLOUD_UNDER.into()],
        Piece::Beyond => vec![BEYOND.into(), face],
        Piece::Doorway => tile(g).doorway.map_or_else(Vec::new, bake::doorway::keys),
    }
}

/// Is the piece set seen on a boundary whose drops are `mask` (8 neighbours, as `shape::boundary`)?
/// A face falling into a drop is seen only where the drop is below it on the screen; the others turn
/// away from the viewer.
pub fn seen(piece: Piece, mask: u8) -> bool {
    piece != Piece::Beyond || mask & 4 != 0
}

/// Which of the 8 neighbours of (x, y) are drops (`content::is_drop`); off the map is not.
pub fn drop_mask(ground_at: impl Fn(i64, i64) -> Option<u8>, x: i64, y: i64) -> u8 {
    shape::boundary::N8.iter().enumerate().fold(0, |m, (k, &(dx, dy))| if ground_at(x + i64::from(dx), y + i64::from(dy)).is_some_and(is_drop) { m | 1 << k } else { m })
}

/// Draws ground ending over a drop.
pub struct Drops<'a> {
    atlas: &'a IndexMap<String, Vec<Frame>>,
}

impl<'a> Drops<'a> {
    pub fn new(atlas: &'a IndexMap<String, Vec<Frame>>) -> Self {
        Drops { atlas }
    }

    fn frame(&self, key: &str, i: usize) -> Option<Frame> {
        self.atlas.get(key).and_then(|fs| fs.get(i)).copied()
    }

    /// The mask a border tile of ground `g` with drops `mask` draws its ground through, if its edge
    /// over a drop is the cloud's.
    pub fn cloud_mask(&self, g: u8, mask: u8) -> Option<Frame> {
        if tile(g).edges.void != pieces(Piece::CloudEdge) {
            return None;
        }
        self.frame(CLOUD_EDGE, blob(mask)?)
    }

    /// The cloud border's rim, and its underside hanging into the tile below, over the ground drawn
    /// through `cloud_mask` (tile (x, y) at screen (px, py), lift `l` px).
    pub fn cloud_border(&self, inst: &mut InstBuf, mask: u8, px: f64, py: f64, l: f64, x: f64, y: f64) {
        let Some(b) = blob(mask) else { return };
        if let Some(f) = self.frame(CLOUD_RIM, b) {
            inst.push(px, py, P, P, f.x, f.y, -1.0, 0.0, l / P, x, y, 0.0, 1.0, 1.0, 1.0, 1.0);
        }
        if hangs(mask) {
            if let Some(f) = self.frame(CLOUD_UNDER, b) {
                inst.push(px, py, P, 2.0 * P, f.x, f.y, -1.0, 0.0, l / P, x, y, 0.0, 1.0, 1.0, 1.0, 1.0);
            }
        }
    }

    /// The face of ground `above` falling into drop tile (x, y) below it, dithered away into the
    /// dark (a chasm's floor, or the sky's backdrop), if that ground's edge over a drop is a face.
    pub fn face_into(&self, inst: &mut InstBuf, above: u8, px: f64, py: f64, l: f64, x: f64, y: f64) {
        if is_drop(above) || tile(above).edges.void != pieces(Piece::Beyond) {
            return;
        }
        let face = format!("wall:{}", tile(above).face_ground.unwrap_or(above));
        if let (Some(f), Some(m)) = (self.frame(&face, 0), self.frame(BEYOND, 0)) {
            inst.push(px, py, P, P, f.x, f.y, m.x, m.y, l / P, x, y, f64::from(flag::TINTALL), 0.62, 0.62, 0.66, 1.0);
        }
    }
}

/// What the lighting pass shows where nothing is drawn on a map of this kind (its `uBeyond`), from
/// what the transition table says continues past its edge: 1 the surroundings, 2 open sky, 3 the
/// mass at the edge running on into the dark.
pub fn beyond_mode(kind: pcore::types::DimKind) -> f64 {
    match content::map_edge(kind) {
        content::Treatment::Rule { rule: content::Rule::Surroundings } => 1.0,
        content::Treatment::Rule { rule: content::Rule::Sky } => 2.0,
        content::Treatment::Rule { rule: content::Rule::Mass } => 3.0,
        _ => 0.0,
    }
}
