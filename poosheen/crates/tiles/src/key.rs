//! Names of pieces. A key holds everything a piece's pixels depend on, and nothing else, so equal
//! surroundings share a piece and a piece can be baked anywhere, at any time, in any order.

use crate::north::{North, Shift, Slope};
use core_::{Dir8, Tri, wire, wire_choices};

/// Tiles after which the noise in a ground repeats at its edges. Amid it chance decides, see [`crate::paint::Dice`].
pub const GROUND_PERIOD: u8 = 4;
/// Tiles after which a wall repeats along its length.
pub const WALL_PERIOD: u8 = 8;
/// The same for one of grown rock or earth, eastward and southward: more than a view shows of it. Whole numbers of
/// the other two periods, for ground and water lie along them.
pub const ROCK_PERIOD: [u8; 2] = [32, 24];
/// Arrangements of strewn things.
pub const HEAPS: u8 = 12;
/// Tiles of dark a skirt or an underside reaches down.
pub const REACH: i32 = 3;

/// A set of a tile's triangles, a bit each.
pub type Mask = u8;
pub const WHOLE: Mask = 15;

pub type Phase = (u8, u8);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Key {
    Ground {
        material: u16,
        phase: Phase,
        /// What chance says at the corners of the tile, two bits each, clockwise from north-west: see
        /// [`crate::paint::Dice`].
        corners: u8,
        mask: Mask,
    },
    /// Loose things of one layer of a ground or a liquid, a few together or one alone, that lie across tile sides.
    Strew {
        material: u16,
        layer: u8,
        variant: u8,
        lone: bool,
        /// For what a stream carries along.
        flow: Option<Dir8>,
    },
    /// A ragged patch of one ground that lies on another, see [`crate::scraps`].
    Scrap {
        material: u16,
        size: u8,
        shape: u8,
    },
    /// All of a liquid is alike. What there is to see on it is strewn.
    Liquid {
        material: u16,
        mask: Mask,
    },
    Fall {
        /// For an underground spring, the rock above it and run to each bank.
        spring: Option<(u16, Phase)>,
        material: u16,
        flow: Dir8,
        phase: Phase,
        north: Option<North>,
        mask: Mask,
    },
    Wall(Wall),
    /// Rock between rooms.
    Cap {
        material: u16,
        phase: Phase,
        /// What falls away into the dark, on the tile and those around it, row by row from the north-west.
        open: [Mask; 9],
        mask: Mask,
    },
    Skirt(Skirt),
    Hang(Hang),
    Band(Band),
    Stair(Stair),
    Span(SpanPart),
    /// What stands on one row of tiles of a building, in one of its upright strips of [`crate::Plan::STRIP`] tiles.
    /// `plan` numbers the buildings that look alike.
    Shell {
        plan: u32,
        row: u8,
        part: u8,
    },
}

/// How a wall ends at its top or bottom.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Rim {
    /// At ground: a lip above, a dark foot below.
    Ends,
    /// Into the wall of the next tier, which is of this material.
    Goes(u16),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Wall {
    pub material: u16,
    pub face: Dir8,
    pub row: u8,
    pub depth: u8,
    /// Tiles of texture to a tier.
    pub units: u8,
    pub phase: u8,
    /// Where the tile is across the wall's length, for its stones lie as the map does.
    pub drift: u8,
    /// Its level, as far as its stones come back: they go on from one tier into the next.
    pub lies: u8,
    /// Set where a cliff that looks away from the viewer is near.
    pub north: Option<North>,
    pub top: Rim,
    pub foot: Rim,
    /// Set where a wall of another sort of rock or earth goes on beside it.
    pub mix: Option<Mix>,
    /// Two bits for each of the eight edges of the tile's triangles, see [`Mitre`].
    pub mitre: u16,
    /// The walls it turns into.
    pub turns: Turns,
    /// Liquid in a tunnel at the foot and distances to its two banks.
    pub mouth: Option<(u16, Phase)>,
    pub mask: Mask,
}

/// The walls of the same tier that one turns into near a tile. Stones reach over a turn, so the pieces on both sides of
/// it have to agree on which of them there are.
pub type Turns = [Option<Turn>; 3];

/// A wall as a slope that goes on for ever, for one that turns into it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct Turn {
    pub face: Dir8,
    /// Tiles across it from its foot to the north-west corner of the piece's tile.
    pub foot: i8,
    /// Tiles across it from foot to top.
    pub deep: u8,
    /// Whether the two enclose lower ground, not rock.
    pub inside: bool,
}

impl Turn {
    /// How high it is at a place on the picture, in tiers. The place is in tiles from the tile's north-west corner.
    pub fn up(self, [x, y]: [f32; 2]) -> f32 {
        let (dx, dy) = self.face.delta();
        (f32::from(self.foot) - dx as f32 * x - dy as f32 * y) / f32::from(self.deep)
    }
}

/// Where two sorts of rock meet along a wall. All pieces about the place know the same nine tiles, so they agree on which
/// is where, and stones of one lie in the other without a line between them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Mix {
    pub other: u16,
    /// The tile and those around it, a bit each, row by row from the north-west: those with a wall of either sort, and
    /// those where it is of the other one.
    pub walls: u16,
    pub others: u16,
}

impl Mix {
    /// How far a place belongs to the piece's own sort: 1 amid it, -1 amid the other. In tiles from the north-west corner
    /// of the piece's tile.
    pub fn own(self, at: [f32; 2]) -> f32 {
        let [x, y] = at.map(|v| (v + 0.5).clamp(0.0, 2.0));
        let (mut sum, mut all) = (0.0, 0.0);
        for k in 0..9_u16 {
            if self.walls >> k & 1 == 0 {
                continue;
            }
            let near = |v: f32, i: u16| (1.0 - (v - f32::from(i)).abs()).max(0.0);
            let share = near(x, k % 3) * near(y, k / 3);
            all += share;
            sum += if self.others >> k & 1 == 1 {
                -share
            } else {
                share
            };
        }
        if all > 1e-4 { sum / all } else { 1.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u16)]
pub enum Mitre {
    Outside = 1,
    Inside = 2,
}

/// The outside of a room, going down into the dark.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Skirt {
    pub material: u16,
    pub face: Dir8,
    /// Tiles from the edge; tile diagonals for a face that looks diagonally.
    pub row: u8,
    pub phase: u8,
    /// Where the tile is across its length: its ragged end goes on around corners.
    pub drift: u8,
    /// Below the foot of a wall inside a room, where lamps of the room still light it.
    pub pit: bool,
    pub mask: Mask,
}

/// Halves of a tile that a [`Hang`] knows of to each side of its own two. A stone is seen a tile off at most, and what
/// kind it is is decided half a tile farther.
pub const AROUND: usize = 3;

/// What hangs below a floating edge. Stones reach from tile to tile, so it knows the edge beside its own tile too, and
/// all that show a stone agree on it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Hang {
    /// The edge above every half of a tile from west to east, [`AROUND`] of them before the tile's own and after it.
    /// Beside the tile only where it matters.
    pub under: [Option<Over>; 2 * AROUND + 2],
    /// The halves without an edge where land stands before the others, a bit each.
    pub before: u8,
    pub phase: u8,
    /// Where the tile is from north to south.
    pub drift: u8,
    pub mask: Mask,
}

impl Hang {
    /// The edge above the tile's left or right half.
    pub const fn own(&self, right: bool) -> Option<Over> {
        self.under[AROUND + right as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Over {
    pub material: u16,
    pub edge: Edge,
    /// Tiles down from the tile that has the edge.
    pub down: u8,
    /// Liquid pours over it.
    pub pours: bool,
    /// A floor indoors: it only shows how thick it is. Land in the sky has a whole underside.
    pub laid: bool,
}

impl Over {
    /// The row of the edge in a half of a tile, `along` from 0 at that half's west end to 1 at its east end, in tiles
    /// from the top of the tile the piece lies on.
    pub fn row(&self, right: bool, along: f32) -> f32 {
        let x = 0.5 * (f32::from(u8::from(right)) + along);
        let from = match self.edge {
            Edge::Side => 1.0,
            Edge::Falling => x,
            Edge::Rising => 1.0 - x,
        };
        from - f32::from(self.down)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Edge {
    Side,
    /// From the tile's north-west to its south-east corner.
    Falling,
    Rising,
}

/// A strip along one edge of a triangle, over the lower of the two surfaces that meet there.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Band {
    pub style: Style,
    /// The triangle it lies on.
    pub tri: Tri,
    /// 0 its tile side, 1 the cut toward the next triangle, 2 the cut toward the one before.
    pub edge: u8,
    /// Angles at which it ends, in sixteenths of a turn from the edge.
    pub ends: (u8, u8),
    /// Whether a stair or door lies past an end, so that nothing may lie loose there.
    pub quiet: (bool, bool),
    /// How it has moved down the picture along its tile.
    pub moved: Shift,
    /// Quarters of a tile it is longer at its ends than its edge is.
    pub more: (i8, i8),
    /// The level of the rock it shows, as in [`Wall`].
    pub lies: u8,
    /// Those of the wall whose stones it shows.
    pub turns: Turns,
    pub phase: Phase,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Style {
    /// A material growing over a lower one. The lower one is [`PLAIN`] unless it has a verge of its own.
    Grow {
        over: u16,
        under: u16,
    },
    /// One of two grounds that pass into each other, on the other. Both reach out, the one that covers more is `strong`.
    Pass {
        over: u16,
        strong: bool,
    },
    /// Land above liquid: growth, bank, foam.
    Shore {
        land: u16,
        liquid: u16,
    },
    /// Liquid against a wall.
    Wash(u16),
    /// One liquid over another.
    Shoal(u16),
    /// The foot of a wall of rock, whose stones stand out onto the ground. `deep` quarters of a tile lie between its foot
    /// and top. The ground before it is `on`.
    Foot {
        rock: u16,
        deep: u8,
        on: u16,
    },
    /// Stones of a room's wall that stand up over its top, before the dark behind it. The wall looks `face`.
    Rise {
        rock: u16,
        face: Dir8,
    },
    /// Ground hanging over the top of a wall or into the void. Over `rock` it is a body of its own, see `bake::eave`;
    /// [`PLAIN`] elsewhere.
    Crest {
        over: u16,
        rock: u16,
        /// Tiles from its foot to its top, 0 when it hangs into the void.
        deep: u8,
    },
    /// Ground that climbs unevenly over the foot of a wall of rock, `deep` as in [`Style::Foot`].
    Climb {
        over: u16,
        rock: u16,
        deep: u8,
    },
    /// Border of floating ground where its underside is not seen.
    Border(u16),
    /// Foot of a fall.
    Froth(u16),
    /// Where liquid tips over.
    Brink(u16),
    /// Sides of a fall, on it: beside ground, and within the wall it runs down.
    Spray(u16),
    Spill(u16),
    /// Before the foot of a fall.
    Mist(u16),
}

/// No verge.
pub const PLAIN: u16 = u16::MAX;

impl Style {
    /// Whether it shows the stones of a wall, or ground broken off over them.
    pub fn rocky(self) -> bool {
        matches!(
            self,
            Self::Foot { .. } | Self::Climb { .. } | Self::Rise { .. }
        ) || matches!(self, Self::Crest { rock, .. } if rock != PLAIN)
    }

    /// Whether two bands are one that goes on around a corner.
    pub fn goes_on_as(self, other: Self) -> bool {
        match (self, other) {
            (Self::Grow { over: a, .. }, Self::Grow { over: b, .. })
            | (Self::Pass { over: a, .. }, Self::Pass { over: b, .. })
            | (Self::Crest { over: a, .. }, Self::Crest { over: b, .. }) => a == b,
            // However steep the two are.
            (Self::Foot { rock: a, .. }, Self::Foot { rock: b, .. })
            | (Self::Climb { rock: a, .. }, Self::Climb { rock: b, .. })
            | (Self::Rise { rock: a, .. }, Self::Rise { rock: b, .. }) => a == b,
            _ => self == other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Stair {
    pub span: u16,
    /// Of the wall it climbs.
    pub material: u16,
    pub face: Dir8,
    pub row: u8,
    pub depth: u8,
    /// Tiles (or tile diagonals) from its left and right side, at most 1.
    pub left: u8,
    pub right: u8,
    /// Whether this is its lowest and highest part.
    pub foot: bool,
    pub top: bool,
    /// Tiles (or tile diagonals) from its left side, for the stones.
    pub phase: u8,
    pub north: Option<North>,
    pub mask: Mask,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpanPart {
    pub span: u16,
    pub facing: Dir8,
    pub long: u16,
    pub wide: u8,
    pub part: u16,
    pub layer: Layer,
}

/// Drawn in this order over the whole view: all of one layer in every chunk before the next.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
#[repr(u8)]
pub enum Layer {
    /// Covers every triangle that is not void exactly once.
    Ground,
    /// Cracks and ripples in a ground, where grounds pass into each other, and scraps of one on another.
    Worn,
    /// Tufts and stones that lie across tile sides, on their own ground and what it passes into.
    Strew,
    /// Bands where surfaces meet. Hardly ever overlap; `order` says which wins.
    Edge,
    Stair,
    /// What carries a bridge. Over liquids, under whoever swims there.
    Support,
    Deck,
    /// Far rail, behind whoever walks.
    Back,
    /// Near rails and buildings, before or behind whoever walks. Sort them with the sprites by `order`, a
    /// pixel row.
    Front,
}

/// One blit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Instance {
    pub piece: u32,
    /// Where the piece's pivot goes, in pixels from the area's north-west corner.
    pub x: i32,
    pub y: i32,
    pub layer: Layer,
    pub order: i32,
    /// Height in tiers of what the piece stands on, for shadows.
    pub level: i8,
    /// 1 stands still. The frame shown is that of the piece's loop at the world's time.
    pub frames: u8,
    /// How far its loop is ahead of the world's time, in 64ths of a second, so that wind goes through a meadow.
    pub ahead: u16,
}

// A key is all it takes to bake a piece elsewhere, or to find it again later.
wire! {
    Wall { material, face, row, depth, units, phase, drift, lies, north, top, foot, mix, mitre, turns, mouth, mask }
    Turn { face, foot, deep, inside }
    Mix { other, walls, others }
    North { tiles }
    Shift { west, own, east }
    Skirt { material, face, row, phase, drift, pit, mask }
    Hang { under, before, phase, drift, mask }
    Over { material, edge, down, pours, laid }
    Band { style, tri, edge, ends, quiet, moved, more, lies, turns, phase }
    Stair { span, material, face, row, depth, left, right, foot, top, phase, north, mask }
    SpanPart { span, facing, long, wide, part, layer }
}
wire_choices! {
    Key {
        0 Ground { material, phase, corners, mask },
        1 Strew { material, layer, variant, lone, flow },
        2 Scrap { material, size, shape },
        3 Liquid { material, mask },
        4 Fall { spring, material, flow, phase, north, mask },
        5 Wall(w),
        6 Cap { material, phase, open, mask },
        7 Skirt(s),
        8 Hang(h),
        9 Band(b),
        10 Stair(s),
        11 Span(s),
        12 Shell { plan, row, part },
    }
    Rim { 0 Ends, 1 Goes(m) }
    Slope {
        0 Other,
        1 Open,
        2 Steep { face, below, material, top, foot },
    }
    Edge { 0 Side, 1 Falling, 2 Rising }
    Style {
        0 Grow { over, under },
        1 Pass { over, strong },
        2 Shore { land, liquid },
        3 Wash(m),
        4 Shoal(m),
        5 Foot { rock, deep, on },
        6 Crest { over, rock, deep },
        7 Climb { over, rock, deep },
        9 Border(m),
        10 Froth(m),
        11 Brink(m),
        12 Spray(m),
        13 Spill(m),
        14 Mist(m),
        15 Rise { rock, face },
    }
    Layer {
        0 Ground,
        1 Worn,
        2 Strew,
        3 Edge,
        4 Stair,
        5 Support,
        6 Deck,
        7 Back,
        8 Front,
    }
}
