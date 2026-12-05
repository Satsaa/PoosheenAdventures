//! Port of `demo/src/content/tiles.ts`.
//!
//! THE GROUND REGISTRY. One entry per ground (the T.* ids of a dimension's ground array) holding
//! everything about it: what it is to the rules (floor, wall, liquid), where it belongs, how it
//! blends with its neighbours, how its texture is baked, the face texture under it, the shape of
//! its raised corners, its particles and how its water behaves. Code asks `tile(g).<property>`; it
//! never compares a ground against a list of ids.

use crate::ids::T;
use crate::transitions::{pieces, rule, Edges, Piece, Rule, Treatment, Underside, CLOUD_BODY};
use canon::Canon;
use pcore::types::DimKind;

/// `WallMode` of `core/shape.ts` (`'room' | 'outdoor'`). Defined here because the registry needs it
/// and `core/shape.ts` itself asks the registry (so its port sits above this crate).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum WallMode {
    Room,
    Outdoor,
}

/// How the ground texture is baked (render/bake/ground.ts turns a recipe into texels).
#[derive(Canon, Clone, Copy, Debug, PartialEq)]
#[canon(tag = "kind", rename_all = "lowercase")]
pub enum BakeRecipe {
    /** short meadow grass with grain bumps */
    Grass,
    /** wind ripples */
    Ripples,
    /** earth with pebbles in a voronoi of `cells` cells per tile */
    Pebbles { cells: f64, seed: f64 },
    /** slabs of rock along voronoi edges; `seed` is added to the tile's seed, or `shared` replaces it (one pattern for every variant) */
    Slabs { cells: f64, seed: f64, shared: Option<f64> },
    Snow,
    /** clear, calm water: two close shades in broad blotches */
    Calm,
    /** rough deep water: dark choppy ridges */
    Chop,
    /** square floor tiles of `size` px with grout */
    Tiles { size: f64 },
    /** flagstones of `size` px, rows offset by half a stone */
    Flagstones { size: f64 },
    /** cave floor: voronoi cells with dark cracks */
    Cells { cells: f64, seed: f64 },
    Puffs,
    Chasm,
    /** molten rock with a cooled crust, emissive between the plates */
    Magma { cells: f64, seed: f64 },
    Planks,
    /** marsh: grass tussocks with pools of water between */
    Pools,
}

/// The face texture of a wall under a ground.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum FaceKind {
    Earth,
    Sandstone,
    Rock,
    Ice,
    Brick,
    Cave,
    Cloud,
    Wood,
    /** a flight of stairs: treads and risers across the run */
    Stairs,
    Water,
    Sea,
    Lava,
}

/// How the outer corners of raised ground are cut (render/bake/ground.ts SHAPE_R).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum CornerShape {
    Round,
    Chamfer,
    Rock,
}

/// Material channel of the ground texture (render/bake/sheet.ts MAT).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum GroundMat {
    #[canon(rename = "DIFFUSE")]
    Diffuse,
    #[canon(rename = "WATER")]
    Water,
    #[canon(rename = "LAVA")]
    Lava,
    #[canon(rename = "CLOUD")]
    Cloud,
    #[canon(rename = "FOLIAGE")]
    Foliage,
}

/// Rows of the wall table (core/shape.ts WALL_STYLES) a ground can ask for instead of its map's default.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum WallStyleName {
    Outdoor,
    Rampart,
    Cave,
    Built,
}

/// Ambient particles a ground gives off (render/particles.ts).
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(tag = "kind", rename_all = "camelCase")]
pub enum Emitter {
    /** fireflies and leaves near trees, pollen in the open */
    Meadow { firefly: &'static str },
    Snowfall,
    Embers,
    Dust,
    Wisps,
    Glints,
    /** blown sand */
    SandPollen,
}

/// `TileDef['is']`: floor: can be stood on; wall: built or natural wall; liquid: water, lava; none: nothing there
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum TileIs {
    Floor,
    Wall,
    Liquid,
    Gap,
    None,
}

/// `TileDef['water']`: shallow (ponds, rivers, falls) or deep (the open sea)
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum WaterKind {
    Shallow,
    Deep,
}

/// `Partial<Record<DimKind, WallStyleName>>`: the wall table row per kind of map, where given.
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
pub struct WallsByKind {
    pub overworld: Option<WallStyleName>,
    pub underworld: Option<WallStyleName>,
    pub sky: Option<WallStyleName>,
    pub interior: Option<WallStyleName>,
}

impl WallsByKind {
    /// `walls[kind]`
    pub fn get(&self, kind: DimKind) -> Option<WallStyleName> {
        match kind {
            DimKind::Overworld => self.overworld,
            DimKind::Underworld => self.underworld,
            DimKind::Sky => self.sky,
            DimKind::Interior => self.interior,
        }
    }
}

#[derive(Canon, Clone, Copy, Debug, PartialEq)]
pub struct TileDef {
    pub id: u8,
    /** what the tile checker calls it */
    pub name: &'static str,
    /** floor: can be stood on; wall: built or natural wall; liquid: water, lava; none: nothing there */
    pub is: TileIs,
    /** (is === 'liquid'): flat, low, gets shore foam, never blends with another liquid */
    pub liquid: bool,
    /** (is === 'wall') */
    pub wall: bool,
    /** the kinds of map it belongs on */
    pub on: &'static [DimKind],
    /** wall patterns it has when it stands above its neighbours (every tile also has the lip) */
    pub faces: &'static [WallMode],
    /** blend priority: higher bleeds into lower neighbours; < 0 never blends */
    pub prio: f64,
    /** water: shallow (ponds, rivers, falls) or deep (the open sea) */
    pub water: Option<WaterKind>,
    /** the ground texture's colour ramp, dark to light (none: the stone ramp stands in) */
    pub ramp: Option<&'static [&'static str]>,
    /** the rim colours of a raised top, where they are not the ground's own ramp */
    pub coping: Option<&'static [&'static str]>,
    pub mat: GroundMat,
    pub bake: Option<BakeRecipe>,
    /** the texture of a wall face under this ground */
    pub face: FaceKind,
    /** a wall under this ground shows the face of that ground (earth under what grows or is trodden) */
    pub face_ground: Option<u8>,
    /** a cliff face under it starts with a lip of the ground itself, dripping over the edge */
    pub lip: bool,
    /** corner shape of a raised top */
    pub shape: CornerShape,
    /** outer-corner radius in px of shader-drawn rims (+16 = chamfer instead of round) */
    pub corner_r: f64,
    /** has baked rim pieces for raised edges */
    pub rims: bool,
    /** the ground texture may be drawn mirrored (not for tiled, gridded or wall grounds) */
    pub flip: bool,
    /** the wall table row it follows instead of its map's default */
    pub walls: Option<WallsByKind>,
    pub particles: Option<Emitter>,
    /** built by hand (not natural rock) */
    #[canon(flag)]
    pub built: bool,
    /** molten rock: a liquid, but not water (it sets no water level) */
    #[canon(flag)]
    pub molten: bool,
    /** glows: emissive in the overview, and lights its surroundings */
    #[canon(flag)]
    pub glows: bool,
    /** tint of the shore foam around it */
    pub shore_tint: Option<[f64; 3]>,
    /** foam where it falls from a higher tile of itself onto a lower one */
    #[canon(flag)]
    pub fall_foam: bool,
    /** a deck (bridges and jetties): no wall under it, rails where it spans water */
    #[canon(flag)]
    pub bridge: bool,
    /** natural open ground outdoors (not a path, a marsh or a deck) */
    #[canon(flag)]
    pub natural: bool,
    /** soft ground a path is worn into */
    #[canon(flag)]
    pub soft: bool,
    /** props that have a snowy look use it here */
    #[canon(flag)]
    pub snowy: bool,
    /** open sky: nothing is drawn on it, the sky's backdrop shows through (the ground beside it ends
     * over it as over the void) */
    #[canon(flag)]
    pub open: bool,
    /** how each of its boundaries is drawn from its side (content/transitions.rs) */
    pub edges: Edges,
    /** a wall's doorways: the sheet family their pieces are baked in (`<family>:<facing>:<inside>`,
     * `bake::doorway`), with its own stone */
    pub doorway: Option<&'static str>,
    /** what hangs below it where it ends over open sky (`Piece::CloudEdge`): the body under its edge */
    pub underside: Option<Underside>,
}

/// An entry with what every ground must say (id, name, is, on, faces, prio, edges); the rest is left out
/// (`None`) or takes the default the TS fills in when it builds `TILES`
/// (`liquid`/`wall` from `is`, mat DIFFUSE, face earth, no lip, no rims, round corners of 3 px, flippable).
const fn def(id: u8, name: &'static str, is: TileIs, on: &'static [DimKind], faces: &'static [WallMode], prio: f64, edges: Edges) -> TileDef {
    TileDef {
        id,
        name,
        is,
        liquid: matches!(is, TileIs::Liquid),
        wall: matches!(is, TileIs::Wall),
        on,
        faces,
        prio,
        water: None,
        ramp: None,
        coping: None,
        mat: GroundMat::Diffuse,
        bake: None,
        face: FaceKind::Earth,
        face_ground: None,
        lip: false,
        shape: CornerShape::Round,
        corner_r: 3.0,
        rims: false,
        flip: true,
        walls: None,
        particles: None,
        built: false,
        molten: false,
        glows: false,
        shore_tint: None,
        fall_foam: false,
        bridge: false,
        natural: false,
        soft: false,
        snowy: false,
        open: false,
        edges,
        doorway: None,
        underside: None,
    }
}

use DimKind::{Interior, Overworld, Sky, Underworld};
const ANY: &[DimKind] = &[Overworld, Underworld, Sky, Interior];
const OUT: &[WallMode] = &[WallMode::Outdoor];
const IN: &[WallMode] = &[WallMode::Room];
const BOTH: &[WallMode] = &[WallMode::Room, WallMode::Outdoor];
const COPING: &[&str] = &["#4a4458", "#6a6280", "#8a83a2", "#a8a2c0"];

// ---------------------------------------------------------------- how boundaries are drawn
const NO_PASSAGE: Treatment = Treatment::Never { why: "a doorway is cut only through a wall" };
const NO_VOID_OUTDOORS: Treatment = Treatment::Never { why: "an outdoor map is ground to its edge: there is no void on it" };
const TILE_GRID: Treatment = Treatment::Nothing { why: "it is laid in courses that end square on the tile grid" };
/// natural ground that blends into its neighbours, with a face of its own under it
const NATURAL: Edges = Edges { blend: rule(Rule::Blend), step: pieces(Piece::WallFace), shore: rule(Rule::Shore), void: NO_VOID_OUTDOORS, passage: NO_PASSAGE };
/// natural floor indoors or underground: its face goes down into a chasm beside it, darker the deeper
const CAVERN: Edges = Edges { void: pieces(Piece::PitFace), ..NATURAL };
/// ground laid by hand in courses: no blend
const LAID: Edges = Edges { blend: TILE_GRID, ..CAVERN };
/// a wall's top: the mass it is falls into a chasm as any floor does; a doorway through it shows the
/// wall's thickness, a passage running back into the dark
const MASS: Edges = Edges { passage: pieces(Piece::Doorway), ..LAID };
const NOTHING_THERE: Treatment = Treatment::Nothing { why: "nothing is there: the ground beside it draws the boundary" };
const NOTHING_EDGES: Edges = Edges { blend: NOTHING_THERE, step: NOTHING_THERE, shore: NOTHING_THERE, void: NOTHING_THERE, passage: NO_PASSAGE };
const LIQUID_EDGES: Edges = Edges {
    blend: Treatment::Nothing { why: "liquids meet as their own surfaces: the water model shades across them and never blends one into another" },
    step: pieces(Piece::WallFace),
    shore: Treatment::Nothing { why: "the land beside it draws the shore" },
    // a fall: its face pours over the edge down into the drop (over open sky: its lip)
    void: pieces(Piece::PitFace),
    passage: NO_PASSAGE,
};

/// Every ground by id (ascending: the order grounds are baked and listed in); `TILES[g].id == g`.
pub static TILES: [TileDef; 24] = [
    def(T::VOID, "Nothing", TileIs::None, ANY, BOTH, -1.0, NOTHING_EDGES),
    TileDef {
        natural: true,
        soft: true,
        rims: true,
        lip: true,
        mat: GroundMat::Foliage,
        ramp: Some(&["#1c3a2c", "#265238", "#336c40", "#478a44", "#69a84c"]),
        bake: Some(BakeRecipe::Grass),
        particles: Some(Emitter::Meadow { firefly: "rgb(255,230,120)" }),
        ..def(T::GRASS, "Grass", TileIs::Floor, &[Overworld, Interior], BOTH, 6.0, CAVERN)
    },
    TileDef {
        natural: true,
        soft: true,
        rims: true,
        lip: true,
        face: FaceKind::Sandstone,
        ramp: Some(&["#6a4c36", "#937046", "#ba955a", "#d8b975"]),
        bake: Some(BakeRecipe::Ripples),
        particles: Some(Emitter::SandPollen),
        ..def(T::SAND, "Sand", TileIs::Floor, &[Overworld, Interior], BOTH, 3.0, CAVERN)
    },
    TileDef {
        natural: true,
        soft: true,
        rims: true,
        lip: true,
        face_ground: Some(T::GRASS),
        ramp: Some(&["#38241a", "#52341f", "#6c4729", "#875c36"]),
        bake: Some(BakeRecipe::Pebbles { cells: 4.0, seed: 4.0 }),
        ..def(T::DIRT, "Dirt", TileIs::Floor, &[Overworld], OUT, 4.0, NATURAL)
    },
    TileDef {
        natural: true,
        rims: true,
        face: FaceKind::Rock,
        ramp: Some(&["#2a2a36", "#3b3c4b", "#525465", "#6d7083"]),
        bake: Some(BakeRecipe::Slabs { cells: 2.0, seed: 5.0, shared: None }),
        ..def(T::STONE, "Stone", TileIs::Floor, &[Overworld, Underworld, Interior], BOTH, 3.5, CAVERN)
    },
    TileDef {
        natural: true,
        rims: true,
        lip: true,
        face: FaceKind::Ice,
        snowy: true,
        ramp: Some(&["#6a80a6", "#94abc9", "#c2d3e7", "#e8f1fb"]),
        bake: Some(BakeRecipe::Snow),
        particles: Some(Emitter::Snowfall),
        ..def(T::SNOW, "Snow", TileIs::Floor, &[Overworld, Interior], BOTH, 7.0, CAVERN)
    },
    TileDef {
        water: Some(WaterKind::Shallow),
        mat: GroundMat::Water,
        face: FaceKind::Water,
        fall_foam: true,
        ramp: Some(&["#17507a", "#1f6a96", "#2a85ae", "#3fa3c6"]),
        bake: Some(BakeRecipe::Calm),
        particles: Some(Emitter::Glints),
        ..def(T::WATER, "Water", TileIs::Liquid, ANY, BOTH, 1.0, LIQUID_EDGES)
    },
    TileDef {
        water: Some(WaterKind::Deep),
        mat: GroundMat::Water,
        face: FaceKind::Sea,
        ramp: Some(&["#050f26", "#081a3a", "#0c2550", "#123166"]),
        bake: Some(BakeRecipe::Chop),
        ..def(T::DEEP, "Deep water", TileIs::Liquid, &[Overworld, Interior], BOTH, 0.0, LIQUID_EDGES)
    },
    TileDef {
        rims: true,
        face: FaceKind::Brick,
        shape: CornerShape::Chamfer,
        corner_r: 0.0,
        flip: false,
        ramp: Some(&["#36291f", "#4d3a2b", "#644c37", "#7b6046"]),
        coping: Some(COPING),
        bake: Some(BakeRecipe::Tiles { size: 8.0 }),
        particles: Some(Emitter::Dust),
        // a raised floor in a built room (a ledge) is built: its corners stay square
        walls: Some(WallsByKind { overworld: None, underworld: None, sky: None, interior: Some(WallStyleName::Built) }),
        ..def(T::FLOOR, "Dungeon floor", TileIs::Floor, &[Interior], IN, -1.0, LAID)
    },
    TileDef {
        rims: true,
        face: FaceKind::Brick,
        shape: CornerShape::Chamfer,
        corner_r: 16.0 + 3.0,
        flip: false,
        ramp: Some(&["#2c2838", "#3f394d", "#554e67", "#6d6582"]),
        coping: Some(COPING),
        bake: Some(BakeRecipe::Flagstones { size: 8.0 }),
        // built walls under the open sky are ramparts; indoors, built rooms (in the underworld they follow the cave)
        walls: Some(WallsByKind {
            overworld: Some(WallStyleName::Rampart),
            underworld: None,
            sky: Some(WallStyleName::Rampart),
            interior: Some(WallStyleName::Built),
        }),
        built: true,
        doorway: Some("doorway"),
        ..def(T::WALL, "Built wall", TileIs::Wall, &[Interior, Overworld], BOTH, -1.0, MASS)
    },
    TileDef {
        rims: true,
        face: FaceKind::Cave,
        shape: CornerShape::Rock,
        ramp: Some(&["#16131d", "#1f1a28", "#2a2434", "#362e42"]),
        bake: Some(BakeRecipe::Cells { cells: 3.0, seed: 8.0 }),
        particles: Some(Emitter::Dust),
        ..def(T::CAVE, "Cave floor", TileIs::Floor, &[Underworld, Interior], IN, 3.0, CAVERN)
    },
    TileDef {
        rims: true,
        face: FaceKind::Cave,
        shape: CornerShape::Rock,
        corner_r: 5.0,
        flip: false,
        // cave wall tops: one shared cell pattern for every variant, so a thick wall reads as one rock mass
        ramp: Some(&["#272035", "#372e4c", "#4a3f63", "#5e5279"]),
        bake: Some(BakeRecipe::Slabs { cells: 2.0, seed: 5.0, shared: Some(11.0) }),
        particles: Some(Emitter::Dust),
        doorway: Some("cave-doorway"),
        ..def(T::CAVEWALL, "Cave wall", TileIs::Wall, &[Underworld, Interior], IN, -1.0, MASS)
    },
    TileDef {
        rims: true,
        lip: true,
        mat: GroundMat::Cloud,
        face: FaceKind::Cloud,
        shape: CornerShape::Rock,
        ramp: Some(&["#8d9dd0", "#b5c2ea", "#d9e2fb", "#f3f6ff"]),
        bake: Some(BakeRecipe::Puffs),
        particles: Some(Emitter::Wisps),
        underside: Some(CLOUD_BODY),
        ..def(T::CLOUD, "Cloud", TileIs::Floor, &[Sky], OUT, 2.0, Edges { void: pieces(Piece::CloudEdge), ..NATURAL })
    },
    TileDef {
        rims: true,
        lip: true,
        face_ground: Some(T::GRASS),
        ramp: Some(&["#57402f", "#77593c", "#97744e", "#b08c60"]),
        bake: Some(BakeRecipe::Pebbles { cells: 4.0, seed: 4.0 }),
        ..def(T::PATH, "Path", TileIs::Floor, &[Overworld, Interior], BOTH, 2.0, CAVERN)
    },
    TileDef {
        mat: GroundMat::Lava,
        face: FaceKind::Lava,
        molten: true,
        glows: true,
        shore_tint: Some([1.0, 0.55, 0.2]),
        ramp: Some(&["#3a0e06", "#771c08", "#c03a0b", "#ff7618"]),
        bake: Some(BakeRecipe::Magma { cells: 3.0, seed: 6.0 }),
        particles: Some(Emitter::Embers),
        ..def(T::LAVA, "Lava", TileIs::Liquid, &[Underworld, Interior], IN, 0.0, LIQUID_EDGES)
    },
    TileDef {
        rims: true,
        face: FaceKind::Wood,
        shape: CornerShape::Chamfer,
        corner_r: 0.0,
        flip: false,
        bridge: true,
        ramp: Some(&["#382011", "#58351b", "#784b27", "#916033"]),
        bake: Some(BakeRecipe::Planks),
        ..def(T::PLANK, "Planks", TileIs::Floor, ANY, BOTH, -1.0, LAID)
    },
    TileDef {
        rims: true,
        lip: true,
        face_ground: Some(T::GRASS),
        ramp: Some(&["#18281d", "#233628", "#304731", "#425c3a"]),
        bake: Some(BakeRecipe::Pools),
        particles: Some(Emitter::Meadow { firefly: "rgb(170,255,120)" }),
        ..def(T::SWAMP, "Marsh", TileIs::Floor, &[Overworld, Interior], BOTH, 5.0, CAVERN)
    },
    TileDef {
        // A flight of stairs: walkable ground laid over the whole face of a step, as deep as that face.
        // The terrain model slopes it as it slopes the wall beside it (see `kind_at`), and its face
        // texture is treads and risers, so it climbs the step where the wall would stand.
        face: FaceKind::Stairs,
        built: true,
        shape: CornerShape::Chamfer,
        corner_r: 0.0,
        flip: false,
        ramp: Some(&["#3b3644", "#58526a", "#7a7390", "#9d97b2"]),
        bake: Some(BakeRecipe::Flagstones { size: 8.0 }),
        ..def(T::STAIRS, "Stairs", TileIs::Floor, ANY, BOTH, -1.0, Edges { step: pieces(Piece::StairFace), ..LAID })
    },
    TileDef {
        liquid: true,
        face: FaceKind::Cloud,
        ramp: Some(&["#39495f", "#536682", "#6f829b", "#8698ad"]),
        open: true,
        ..def(T::MIST, "Cloud sea", TileIs::Liquid, &[Sky], OUT, 0.0, NOTHING_EDGES)
    },
    TileDef {
        face: FaceKind::Cave,
        ramp: Some(&["#15131f", "#181622", "#1c1828", "#211c2c"]),
        bake: Some(BakeRecipe::Chasm),
        ..def(T::CHASM, "Cavern chasm", TileIs::Gap, &[Underworld, Interior], IN, -1.0, NOTHING_EDGES)
    },
    TileDef {
        face: FaceKind::Cave,
        natural: true,
        shape: CornerShape::Rock,
        ramp: Some(&["#3e3546", "#554955", "#75616c", "#9c8184"]),
        bake: Some(BakeRecipe::Slabs { cells: 2.0, seed: 31.0, shared: None }),
        ..def(T::FLOATSTONE, "Floating rock", TileIs::Floor, &[Underworld, Interior], IN, -1.0, LAID)
    },
    TileDef {
        built: true,
        flip: false,
        ramp: Some(&["#554c49", "#70655c", "#8c8070", "#aa9a81"]),
        bake: Some(BakeRecipe::Flagstones { size: 8.0 }),
        ..def(T::PAVING, "Courtyard flagstones", TileIs::Floor, &[Overworld], OUT, -1.0, LAID)
    },
    TileDef {
        natural: true,
        soft: true,
        ramp: Some(&["#786345", "#a18a62", "#baa57d"]),
        bake: Some(BakeRecipe::Ripples),
        ..def(T::RAMP, "Cliff opening", TileIs::Floor, &[Overworld], OUT, 4.0, NATURAL)
    },
    TileDef {
        natural: true,
        soft: true,
        ramp: Some(&["#57402f", "#77593c", "#97744e", "#b08c60"]),
        bake: Some(BakeRecipe::Pebbles { cells: 4.0, seed: 4.0 }),
        ..def(T::RAMP_PATH, "Cliff path", TileIs::Floor, &[Overworld], OUT, 4.0, NATURAL)
    },
];

/// The registry entry of ground g (an id outside the table reads as stone).
pub fn tile(g: u8) -> &'static TileDef {
    TILES.get(usize::from(g)).unwrap_or(&TILES[usize::from(T::STONE)])
}

/// every ground that exists, in id order (no VOID: nothing is drawn there)
pub static GROUND_IDS: std::sync::LazyLock<Vec<u8>> = std::sync::LazyLock::new(|| TILES.iter().map(|t| t.id).filter(|&g| g != T::VOID).collect());

/// the void beside and between maps: nothing there
pub fn is_void(g: u8) -> bool {
    g == T::VOID
}

/// Nothing to stand on beyond it, as the transition table reads a map (`Relation::Void`): the void,
/// open sky, a chasm. The ground beside it ends over a drop.
pub fn is_drop(g: u8) -> bool {
    is_void(g) || tile(g).open || tile(g).is == TileIs::Gap
}

/// a flight of stairs: walkable, but shaped as the face of the step it climbs
pub fn is_stairs(g: u8) -> bool {
    g == T::STAIRS
}

/// Ground that can be walked across a change of storey in either direction.
pub fn is_opening(g: u8) -> bool {
    matches!(g, T::RAMP | T::RAMP_PATH)
}

pub fn joins_levels(g: u8) -> bool {
    is_stairs(g) || is_opening(g)
}

/// land: neither nothing nor liquid
pub fn is_land(g: u8) -> bool {
    matches!(tile(g).is, TileIs::Floor | TileIs::Wall)
}
