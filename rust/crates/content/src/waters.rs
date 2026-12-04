//! The overworld's water bodies as data: where a river course begins and where it ends, what
//! standing water is big enough to be a lake, when a lake has islands, and what stands in a river.
//! The watershed (`pterrain::geography::watershed`) and the terrain art read these; neither names a
//! kind of end or a size of its own.

/// What a river course can begin or end at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndKind {
    /// a spring on open ground
    Spring,
    /// a lake: a course can rise as a lake's outflow and can end in a lake
    Lake,
    /// the sea (or the map's edge, where the sea lies beyond)
    Sea,
}

/// One kind of course end.
#[derive(Clone, Copy, Debug)]
pub struct CourseEnd {
    pub kind: EndKind,
    /// the share of courses that begin here (the shares of all ends add up to one)
    pub source: f64,
    /// a course can end here (a sink a course runs into becomes this)
    pub mouth: bool,
    /// a lake's radius in tiles, least and most, where the end is a lake made for the course
    pub lake_radius: Option<[f64; 2]>,
}

pub const COURSE_ENDS: &[CourseEnd] = &[
    CourseEnd { kind: EndKind::Spring, source: 0.6, mouth: false, lake_radius: None },
    CourseEnd { kind: EndKind::Lake, source: 0.4, mouth: true, lake_radius: Some([2.5, 4.5]) },
    CourseEnd { kind: EndKind::Sea, source: 0.0, mouth: true, lake_radius: None },
];

/// The end of `kind`.
pub fn course_end(kind: EndKind) -> &'static CourseEnd {
    COURSE_ENDS.iter().find(|e| e.kind == kind).expect("every end kind has an entry")
}

/// A river course: shorter runs are not drawn (a stub of a stream is a dash on the map).
pub const COURSE_MIN_LENGTH: usize = 12;

/// Standing water no course runs into or out of is a lake only from this size on; smaller pools dry
/// up. A lake is broad somewhere: at least one tile of it has water all round (a strip of pond
/// along a ledge is not a lake).
pub const LAKE_MIN_AREA: usize = 30;

/// Islands in a lake.
#[derive(Clone, Copy, Debug)]
pub struct LakeIslands {
    /// a lake this big may have islands
    pub min_lake: usize,
    /// the chance that a big enough lake has any
    pub chance: f64,
    /// lake tiles per island at most (a bigger lake can have more)
    pub per_island: usize,
    /// an island's radius in tiles, least and most
    pub radius: [f64; 2],
    /// open water kept between an island and the shore, and between islands
    pub channel: usize,
    /// the least tiles an island has (a smaller one is a rock in the water, and is left out)
    pub min_island: usize,
    /// the chance that a tip of a walkable island's outline grows a clump of its region's rim growth
    pub clump: f64,
    /// the share of a closed island's ground (one nobody reaches: above the lake, or in a lake the
    /// land has no way into) that grows its region's rim growth; the rest is bare
    pub growth: f64,
}

/// Boulders standing in a river: in its rocky shallows, and as the odd blockage on a waterfall. They
/// are real rock, in the cliffs' own colours, rising from the water with foam at their foot.
#[derive(Clone, Copy, Debug)]
pub struct Boulders {
    /// boulders per tile of rocky water, at most
    pub per_tile: f64,
    /// a boulder's radius in tiles, least and most
    pub radius: [f64; 2],
    /// its depth as a share of its width, least and most
    pub squash: [f64; 2],
    /// the foam ring around a boulder, as a share of its radius beyond its rock
    pub foam: f64,
    /// the share of a waterfall's tiles blocked by a boulder on their face
    pub on_falls: f64,
    /// a blockage boulder's radius in tiles, least and most
    pub falls_radius: [f64; 2],
}

pub const BOULDERS: Boulders =
    Boulders { per_tile: 2.2, radius: [0.12, 0.28], squash: [0.55, 0.9], foam: 0.6, on_falls: 0.12, falls_radius: [0.22, 0.3] };

pub const LAKE_ISLANDS: LakeIslands = LakeIslands { min_lake: 140, chance: 0.6, per_island: 500, radius: [2.5, 4.5], channel: 2, min_island: 9, clump: 0.7, growth: 0.3 };
