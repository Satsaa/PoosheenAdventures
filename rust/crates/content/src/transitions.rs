//! THE TRANSITION TABLE: how every boundary on a map is drawn.
//!
//! Wherever a tile meets something else, the boundary is one of a few [`Relation`]s: two grounds on
//! one level (a blend), a step down (a face), liquid meeting land (a shore), the void beyond the
//! playable area, the edge of the map's rectangle, or a doorway through a wall. Around a tile the neighbours in one relation
//! make a [`Shape`]: a straight edge, an outer or inner corner, a one-tile neck, a T, ...
//!
//! Every ground states, in its registry entry (`TileDef::edges`), how each relation is drawn from its
//! side: a set of baked pieces ([`Piece`]), a renderer rule ([`Rule`]), nothing (with the reason), or
//! never (the generator must not make it; the checker reports it as a generator defect). Each piece
//! set and rule says which shapes it draws, so a corner a treatment cannot draw is found as surely as
//! a missing treatment. Every kind of map states what continues past its rectangle ([`map_edge`]).
//! `cli test edges` lists every boundary that occurs over many worlds, checks each against this
//! table, and checks the treatment really draws it (the piece is in the sheet and not blank, the
//! composed terrain covers the tile).
//!
//! One rule holds for every boundary where ground ends over something lower or beyond the map (a
//! drop, open sky, a pit, the map's edge): [`WHOLE_TILE`]. The ground's own tile is drawn whole, and
//! everything the boundary shows (a cloud's fringe and underside, a face going down, the mass past
//! the map) is drawn outside it, over the drop or past the edge, as far out as it needs to reach.
//! `cli test edges` measures it on the composed terrain of many worlds.

/// The rule every treatment keeps: no piece of a boundary takes anything away from the top of the
/// ground's own tile; what the boundary shows lies off it. (Checked by `cli test edges`.)
pub const WHOLE_TILE: &str = "a tile of ground is drawn whole: what its boundary shows lies outside it";

/// The rule every drop below ground keeps: where ground ends over a drop that lies below it on the
/// screen, what the ground falls away in (its face going down, the body hanging under it) is drawn on
/// the drop along the whole of that edge, so the ground is seen to have depth under it. (Checked by
/// `cli test edges`.)
pub const FACE_BELOW: &str = "ground over a drop below it shows what it falls away in along that whole edge";

use canon::Canon;
use pcore::types::DimKind;

/// The kinds of boundary a map has. (`ALL` order is the order boundaries are listed in.)
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[canon(rename_all = "lowercase")]
pub enum Relation {
    /// two different grounds meet on one level
    Blend = 0,
    /// the tile stands above its neighbour: the face of the step (seen from the upper side)
    Step = 1,
    /// land meets liquid on one level (seen from the land)
    Shore = 2,
    /// the playable area meets the void: what continues beyond it
    Void = 3,
    /// the edge of the map's rectangle: what continues past it
    #[canon(rename = "mapedge")]
    MapEdge = 4,
    /// a doorway: the room's floor meets a passage through the wall (seen from the wall it is cut
    /// through, on the doorway's tile)
    Passage = 5,
}

impl Relation {
    pub const ALL: [Relation; 6] = [Relation::Blend, Relation::Step, Relation::Shore, Relation::Void, Relation::MapEdge, Relation::Passage];
    pub fn name(self) -> &'static str {
        match self {
            Relation::Blend => "blend",
            Relation::Step => "step",
            Relation::Shore => "shore",
            Relation::Void => "void",
            Relation::MapEdge => "map edge",
            Relation::Passage => "passage",
        }
    }
}

/// The shape the neighbours in one relation make around a tile (from its 8-neighbourhood: the four
/// sides, and a diagonal only where both sides beside it are not in the relation).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[canon(rename_all = "lowercase")]
pub enum Shape {
    /// one diagonal neighbour only: an inner corner
    Inner = 0,
    /// two opposite diagonals only: a pinch between two inner corners
    Pinch = 1,
    /// two or more diagonals that are not opposite
    Inners = 2,
    /// one side: a straight edge
    Straight = 3,
    /// one side and an inner corner on the far side: a T junction
    Tee = 4,
    /// two sides that meet: an outer corner
    Outer = 5,
    /// an outer corner and the inner corner across from it
    #[canon(rename = "outerinner")]
    OuterInner = 6,
    /// two opposite sides: a one-tile neck
    Neck = 7,
    /// three sides: the end of a one-tile spit
    End = 8,
    /// all four sides: a one-tile island
    Island = 9,
}

impl Shape {
    pub const ALL: [Shape; 10] =
        [Shape::Inner, Shape::Pinch, Shape::Inners, Shape::Straight, Shape::Tee, Shape::Outer, Shape::OuterInner, Shape::Neck, Shape::End, Shape::Island];

    /// The shape of an 8-neighbour mask: bits 0..3 the sides N E S W, bits 4..7 the diagonals NE SE SW NW.
    pub fn of(mask: u8) -> Shape {
        let c = mask & 15;
        // a diagonal counts where neither side beside it is in the relation
        let inner: Vec<usize> = (0..4).filter(|&k| mask & (16 << k) != 0 && c & (1 << k) == 0 && c & (1 << ((k + 1) % 4)) == 0).collect();
        match c.count_ones() {
            0 => match inner.len() {
                0 | 1 => Shape::Inner,
                2 if inner[1] - inner[0] == 2 => Shape::Pinch,
                _ => Shape::Inners,
            },
            1 => {
                if inner.is_empty() {
                    Shape::Straight
                } else {
                    Shape::Tee
                }
            }
            2 if c == 5 || c == 10 => Shape::Neck,
            2 => {
                if inner.is_empty() {
                    Shape::Outer
                } else {
                    Shape::OuterInner
                }
            }
            3 => Shape::End,
            _ => Shape::Island,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Shape::Inner => "inner corner",
            Shape::Pinch => "pinch",
            Shape::Inners => "inner corners",
            Shape::Straight => "straight",
            Shape::Tee => "T",
            Shape::Outer => "outer corner",
            Shape::OuterInner => "outer + inner corner",
            Shape::Neck => "neck",
            Shape::End => "spit end",
            Shape::Island => "island",
        }
    }
}

/// A set of shapes (bit k for `Shape` k).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shapes(pub u16);

impl Shapes {
    pub const ALL: Shapes = Shapes((1 << Shape::ALL.len()) - 1);
    /// what a piece set of edges and both kinds of corner draws (its pieces combine per corner)
    pub const CORNERS: Shapes = Shapes(
        1 << Shape::Inner as u16
            | 1 << Shape::Pinch as u16
            | 1 << Shape::Inners as u16
            | 1 << Shape::Straight as u16
            | 1 << Shape::Tee as u16
            | 1 << Shape::Outer as u16
            | 1 << Shape::OuterInner as u16,
    );
    pub fn has(self, s: Shape) -> bool {
        self.0 & (1 << s as u16) != 0
    }
}

/// Sets of pieces baked into the asset sheet. Each names the sheet keys it reads (`keys`, in
/// `render`/`bake`), so the checker can see that they are there and not blank.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "kebab-case")]
pub enum Piece {
    /// the wall face texture of a ground (`wall:<face ground>`), shaped by the wall tile model: straight
    /// runs, outer and inner turns and diagonals are triangles cut from it, so it draws every shape
    WallFace,
    /// a flight of stairs (`stairs:<biome>`) laid over the face of its step
    StairFace,
    /// rim and corner pieces of a raised top (`w:<g>:oc<c>`, `w:<g>:ic<c>`, corner masks `wm:<shape>:<cut>`)
    Rims,
    /// the soft border of cloud land over open sky, drawn on the open tiles beside it, per
    /// neighbourhood of the open tile (`shape::cloud_edge`): the fringe bulging out of the cloud (a
    /// mask over the cloud's ground, `cloud-edge`), and its rim and the underside hanging below it
    /// (`cloud-rim`)
    CloudEdge,
    /// the ground's face going down into a pit, drawn on the pit's tiles: below the ground on the
    /// pit's north side its face runs down the screen, darker the deeper, until the pit's dark floor
    /// shows (`pit:<g>`); the ground on its west and east sides shows its face running down beside
    /// it (`pit-side:<g>`). Over open sky only the face's lip shows, as thick as the ground.
    PitFace,
    /// a doorway through a wall, per facing and what lies beyond (a passage, stairs up or down), in
    /// the wall's doorway family (`TileDef::doorway`): jambs and lintel of the wall's stone, and in the
    /// opening the wall's thickness, its reveals and a floor running back into the dark
    Doorway,
}

impl Piece {
    /// the shapes the piece set draws
    pub fn shapes(self) -> Shapes {
        match self {
            Piece::WallFace | Piece::CloudEdge | Piece::PitFace => Shapes::ALL,
            Piece::StairFace => Shapes::ALL,
            // a doorway opens one way, onto the room in front of it
            Piece::Doorway => Shapes(1 << Shape::Straight as u16),
            Piece::Rims => Shapes::CORNERS,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Piece::WallFace => "wall face pieces",
            Piece::StairFace => "stair pieces",
            Piece::Rims => "rim pieces",
            Piece::CloudEdge => "cloud edge pieces",
            Piece::PitFace => "pit face pieces",
            Piece::Doorway => "doorway pieces",
        }
    }
}

/// Boundaries a renderer rule draws, with no piece set of their own.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "kebab-case")]
pub enum Rule {
    /// the higher-priority ground's texture bleeds over the lower one through a blend mask
    /// (`flat_material`): any shape, as the mask is worked out per texel from the 3x3 grounds
    Blend,
    /// foam along the waterline and corners cut at 45 degrees (`flat_material`, the shape's cut tiles)
    Shore,
    /// the baked landform art of the map draws the boundary (overworld terrain tiles)
    Landform,
    /// the open sea continues past the map's edge, and land beyond a land edge as its own colours,
    /// fading with distance (`LIGHT_FS`, its background)
    Surroundings,
    /// open sky: the sky's backdrop continues past the map, with cloud banks drifting far below
    Sky,
    /// the mass at the map's edge (rock, masonry) runs on past it as more of the same: the top of
    /// the wall nearest along the edge, tiled as it is on the map and lit as the rest of the scene
    /// (`render::edges::mass_beyond`)
    Mass,
}

impl Rule {
    pub fn shapes(self) -> Shapes {
        Shapes::ALL
    }
    pub fn name(self) -> &'static str {
        match self {
            Rule::Blend => "blend masks",
            Rule::Shore => "shore foam and cuts",
            Rule::Landform => "landform art",
            Rule::Surroundings => "surroundings past the edge",
            Rule::Sky => "open sky",
            Rule::Mass => "the mass running on past the edge",
        }
    }
}

/// How one relation is drawn from one ground's side.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(tag = "kind", rename_all = "lowercase")]
pub enum Treatment {
    Pieces { piece: Piece },
    Rule { rule: Rule },
    /// nothing has to be drawn, for the reason given
    Nothing { why: &'static str },
    /// the generator never makes it (the reason says what stands between instead); if a map has it,
    /// that is a generator defect
    Never { why: &'static str },
}

impl Treatment {
    /// the shapes it draws (nothing to draw covers every shape; never covers none)
    pub fn shapes(self) -> Shapes {
        match self {
            Treatment::Pieces { piece } => piece.shapes(),
            Treatment::Rule { rule } => rule.shapes(),
            Treatment::Nothing { .. } => Shapes::ALL,
            Treatment::Never { .. } => Shapes(0),
        }
    }
    pub fn name(self) -> String {
        match self {
            Treatment::Pieces { piece } => piece.name().into(),
            Treatment::Rule { rule } => rule.name().into(),
            Treatment::Nothing { why } => format!("nothing ({why})"),
            Treatment::Never { why } => format!("never ({why})"),
        }
    }
}

/// A tier of the body under ground that ends over open sky ([`Underside`]): a row of round billows
/// hanging along every side of the ground that faces down the screen.
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Tier {
    /// how far below the side the centres of its billows hang (px)
    pub drop: f64,
    /// how much a billow's drop varies, either way (px)
    pub vary: f64,
    /// the radii (px) a billow of it can have (at most 12: a billow reaches less than a tile sideways)
    pub radii: &'static [f64],
    /// its colours: the crown of a billow, its body and its foot
    pub tones: [&'static str; 3],
    /// how much of a billow is there at its foot: 1 all of it; less and it thins out toward the foot
    /// (to that share of its texels), into the sky below it
    pub foot: f64,
}

/// The body hanging under ground that ends over open sky (`Piece::CloudEdge`), seen below every side
/// of it that faces down the screen: tiers of billows from just under the ground (the first) down to
/// where it is lost in the sky (the last). All of it is drawn on the open tiles below the ground,
/// never on the ground's own ([`WHOLE_TILE`]). The geometry is `shape::cloud_body`'s; the sheet bakes
/// a billow per tier and radius (`cloud-billow:<g>`).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct Underside {
    pub tiers: &'static [Tier],
}

/// The body of cloud land: thick billows under the edge, in the shade of the land over them, bluer,
/// darker and smaller the deeper, the last of them thinning out into the sky.
pub(crate) const CLOUD_BODY: Underside = Underside {
    tiers: &[
        Tier { drop: 3.0, vary: 1.5, radii: &[9.0, 10.0, 11.0], tones: ["#dfe6fa", "#c4cfee", "#a5b3df"], foot: 1.0 },
        Tier { drop: 12.0, vary: 2.5, radii: &[8.0, 9.0, 11.0], tones: ["#bcc8ec", "#9fafde", "#8395cf"], foot: 1.0 },
        Tier { drop: 22.0, vary: 3.0, radii: &[7.0, 8.0, 10.0], tones: ["#98a9dc", "#7f93cf", "#6a80c3"], foot: 0.7 },
        Tier { drop: 32.0, vary: 4.0, radii: &[5.0, 6.0, 8.0], tones: ["#7a90d0", "#6880c6", "#5b75c0"], foot: 0.25 },
    ],
};

/// How a ground's boundaries are drawn from its side, per relation (the map's edge is the map's:
/// [`map_edge`]).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Edges {
    /// where it meets another ground on its level
    pub blend: Treatment,
    /// where it stands above lower ground
    pub step: Treatment,
    /// where it meets liquid on its level (for a liquid: where land meets it, which the land draws)
    pub shore: Treatment,
    /// where it meets the void
    pub void: Treatment,
    /// where a doorway is cut through it
    pub passage: Treatment,
}

impl Edges {
    pub fn of(&self, r: Relation) -> Option<Treatment> {
        match r {
            Relation::Blend => Some(self.blend),
            Relation::Step => Some(self.step),
            Relation::Shore => Some(self.shore),
            Relation::Void => Some(self.void),
            Relation::Passage => Some(self.passage),
            Relation::MapEdge => None,
        }
    }
}

pub const fn pieces(piece: Piece) -> Treatment {
    Treatment::Pieces { piece }
}
pub const fn rule(rule: Rule) -> Treatment {
    Treatment::Rule { rule }
}

/// What continues past the edge of a map of this kind.
pub fn map_edge(kind: DimKind) -> Treatment {
    match kind {
        DimKind::Overworld => rule(Rule::Surroundings),
        DimKind::Underworld => rule(Rule::Mass),
        DimKind::Sky => rule(Rule::Sky),
        DimKind::Interior => rule(Rule::Mass),
    }
}

/// Who draws the boundaries of a tile the map's baked landform art draws (`render::terrain_art`).
/// Only the overworld has the art.
pub fn art_draws(kind: DimKind) -> Option<Treatment> {
    match kind {
        DimKind::Overworld => Some(rule(Rule::Landform)),
        DimKind::Underworld | DimKind::Sky | DimKind::Interior => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_of_corner_configurations() {
        let (n, e, s, w) = (1u8, 2u8, 4u8, 8u8);
        let (ne, se, sw, nw) = (16u8, 32u8, 64u8, 128u8);
        assert_eq!(Shape::of(ne), Shape::Inner);
        assert_eq!(Shape::of(ne | sw), Shape::Pinch);
        assert_eq!(Shape::of(ne | se), Shape::Inners);
        assert_eq!(Shape::of(n), Shape::Straight);
        // a diagonal beside an open side changes nothing
        assert_eq!(Shape::of(n | ne | nw), Shape::Straight);
        assert_eq!(Shape::of(n | se), Shape::Tee);
        assert_eq!(Shape::of(n | e), Shape::Outer);
        assert_eq!(Shape::of(n | e | sw), Shape::OuterInner);
        assert_eq!(Shape::of(n | s), Shape::Neck);
        assert_eq!(Shape::of(n | e | s), Shape::End);
        assert_eq!(Shape::of(n | e | s | w), Shape::Island);
    }

    /// Every shape is some neighbourhood's, and every neighbourhood with something in the relation
    /// has a shape a full piece set draws.
    #[test]
    fn every_shape_occurs() {
        let mut seen = Shapes(0);
        for m in 1..=255u8 {
            seen.0 |= 1 << Shape::of(m) as u16;
        }
        assert_eq!(seen, Shapes::ALL);
    }

    /// Every kind of map says what runs on past its edge.
    #[test]
    fn every_map_edge_is_drawn() {
        for k in [DimKind::Overworld, DimKind::Underworld, DimKind::Sky, DimKind::Interior] {
            assert!(matches!(map_edge(k), Treatment::Rule { .. }), "{k:?}");
        }
    }
}
