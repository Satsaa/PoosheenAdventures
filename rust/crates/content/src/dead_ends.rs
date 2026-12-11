//! What a dead end is on a painted map, and what becomes of one (`gen::dead_ends`): ground that
//! leads off the rest and ends with nothing in it is either a place worth the walk, which gets
//! something, or it is not there at all.

/// The measures of a dead end, in tiles and steps.
#[derive(Clone, Copy, Debug)]
pub struct DeadEnds {
    /// a block this many tiles square of walkable ground is a place, not a passage
    pub place: usize,
    /// a place with nothing in it of at most this many tiles is an alcove: it can end a dead end
    pub pocket: usize,
    /// a dead end is entered through a cross-section at most this many tiles wide...
    pub neck: usize,
    /// ...and runs at least this many steps on from it, and a step more for each tile it is wider
    /// than one (a short run two wide is the corner of a field, not a passage)
    pub min_len: u32,
    /// what is worth walking to holds the ground this many steps around it: nobody asks what the
    /// last steps past a chest are for
    pub halo: u32,
    /// a dead end that widens to at least this many tiles is a nook: ground worth keeping, which is
    /// given something to find; a smaller one is closed as part of the land around it
    pub nook: usize,
    /// closing a dead end can leave the ground it hung from as a shorter one: how many times a
    /// map's land is shaped again without them before what is left stays
    pub rounds: usize,
    /// the share of closed ground at another height than the ground beside it (a top or a hollow
    /// that its faces close) that grows its region's rim growth; the rest is bare
    pub growth: f64,
}

pub const DEAD_ENDS: DeadEnds = DeadEnds { place: 4, pocket: 30, neck: 2, min_len: 3, halo: 4, nook: 16, rounds: 4, growth: 0.3 };
