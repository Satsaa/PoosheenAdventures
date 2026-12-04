//! Port of `demo/src/core/types.ts`.
//! Shared contract between generator, solver, renderer and UI.
//! Everything here is plain data so it ports 1:1 to Rust structs/enums later.
//!
//! The canonical encoding of each type is the one `parity/ts/canon.ts` writes for the TS value
//! (checked on every dumped world by `tests/world_round_trip.rs`). `Record<string, V>` is
//! [`Record`]; typed arrays keep their element type (`canon::U8a`, ...); optional fields are
//! `Option`, left out when `None` (as `undefined` is).

use crate::record::Record;
use crate::settings::GenSettings;
use canon::bin::Bin;
use canon::{Canon, I16a, I32a, I8a, U8a};

/// Any item a world holds, by its name: a registry item (`ItemId::name`: 'sword', 'bombs',
/// 'medallion') or one a world makes ('key:d1', 'bigkey:d1', 'flag:favor').
pub type ItemKey = String;
pub type LocId = String; // one logic node = one walkable zone
pub type DimId = String;

// ---------------------------------------------------------------- requirements
#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum Phase {
    Day,
    Night,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
#[canon(tag = "t")]
pub enum Req {
    #[canon(rename = "none")]
    None,
    /** owns >= n (default 1). Tools, skills, quest flags, counted collectibles. */
    #[canon(rename = "has")]
    Has { item: ItemKey, n: Option<u32> },
    /** spends n of a renewable consumable: needs capacity >= n AND a reachable source. */
    #[canon(rename = "use")]
    Use { item: ItemKey, n: Option<u32> },
    /** only at this time of day. Free where time passes on its own; otherwise needs the time-control item. */
    #[canon(rename = "time")]
    Time { phase: Phase },
    #[canon(rename = "all")]
    All { of: Vec<Req> },
    #[canon(rename = "any")]
    Any { of: Vec<Req> },
}

// ---------------------------------------------------------------- items
#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum ItemKind {
    Tool,
    Skill,
    Consumable,
    Collectible,
    Key,
    Flag,
    Quest,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Upgrade {
    pub item: ItemKey,
    pub cap: u32,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct ItemDef {
    pub id: ItemKey,
    pub name: String,
    pub kind: ItemKind,
    /** single glyph used on the map and in lists */
    pub icon: String,
    pub color: String,
    /** consumables: item that must be owned before any can be carried (bombs -> bombBag) */
    pub container: Option<ItemKey>,
    /** consumables: capacity without upgrades */
    pub base_cap: Option<u32>,
    /** consumables: capacity upgrades, e.g. wallet */
    pub upgrades: Option<Vec<Upgrade>>,
}

// ---------------------------------------------------------------- logic graph
#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[canon(rename_all = "lowercase")]
pub enum GateKind {
    Open,
    Bush,
    Boulder,
    Cracked,
    Water,
    Chasm,
    Dark,
    Eye,
    Locked,
    Bossdoor,
    Seal,
    Guard,
    Stairs,
    Ledge,
    Portal,
    /** river logic: wading in or out at a level bank, and going over a fall */
    Shore,
    Waterfall,
    /** a door that only opens at night; a room that opens once its enemies are beaten */
    Moon,
    Sun,
    Foes,
    /** sailing: a dock joins a region to the sea it lies on */
    Dock,
}

/// Writes a fieldless enum whose canonical form is a fixed string: the enum, `ALL` (in declaration
/// order), `name()` (that string) and `from_name()`. The registries use it as `pcore::named!`.
#[macro_export]
macro_rules! named {
    ($(#[$m:meta])* $name:ident { $($v:ident = $s:literal,)* }) => {
        $(#[$m])*
        #[derive(::canon::Canon, ::canon::bin::Bin, Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $(#[canon(rename = $s)] $v,)*
        }
        impl $name {
            pub const ALL: &[$name] = &[$($name::$v),*];
            pub const fn name(self) -> &'static str {
                match self {
                    $($name::$v => $s,)*
                }
            }
            pub fn from_name(s: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.name() == s)
            }
        }
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                f.write_str(self.name())
            }
        }
    };
}

/// A registry: one entry per id, each written once. Declares the id enum (with [`named!`]: `ALL`,
/// `name()`, `from_name()`), the table of entries in the same order (the entry of `id` is
/// `$table[id as usize]`), and `$id::def()`. An entry is written as the fields of a struct literal
/// (a shared base after `..` fills in what it leaves out); its `id` is the name before it, so an
/// entry and its id cannot drift apart, and naming an id that is not declared does not compile.
#[macro_export]
macro_rules! registry {
    (
        $(#[$m:meta])* $id:ident;
        $(#[$tm:meta])* $table:ident: [$entry:ident] {
            $($v:ident = $s:literal { $($body:tt)* },)*
        }
    ) => {
        $crate::named! { $(#[$m])* $id { $($v = $s,)* } }
        $(#[$tm])*
        pub static $table: &[$entry] = &[$($entry { id: $id::$v, $($body)* },)*];
        impl $id {
            /// The registry entry of this id.
            pub fn def(self) -> &'static $entry {
                &$table[self as usize]
            }
        }
    };
}

named! {
    /// What a region is: a biome of the registry (content/biomes), or one of the waters and wilds
    /// that fill the space between regions.
    BiomeId {
        Plains = "plains",
        Forest = "forest",
        Mountain = "mountain",
        Lake = "lake",
        Desert = "desert",
        Snow = "snow",
        Badlands = "badlands",
        Beach = "beach",
        Cavern = "cavern",
        Flooded = "flooded",
        Crystal = "crystal",
        Magma = "magma",
        Castle = "castle",
        Town = "town",
        Sky = "sky",
        River = "river",
        Ocean = "ocean",
        Range = "range",
        Thicket = "thicket",
        Wastes = "wastes",
    }
}

named! {
    /// The style of a way in, and of the interior it leads to: how its door looks and is lit, what
    /// the rooms behind it are built of. (`grotto`: a hole in the ground dropping into a grotto,
    /// and the grotto; `pedestal`: the pedestal in a grotto's shaft of light that lifts the player
    /// back up to the hole.)
    PlaceStyle {
        House = "house",
        Shop = "shop",
        Dungeon = "dungeon",
        Cave = "cave",
        Dock = "dock",
        Shrine = "shrine",
        Sanctum = "sanctum",
        StairsDown = "stairs-down",
        StairsUp = "stairs-up",
        Beanstalk = "beanstalk",
        Exit = "exit",
        LaunchFlower = "launch-flower",
        Grotto = "grotto",
        Pedestal = "pedestal",
    }
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Loc {
    pub id: LocId,
    pub name: String,
    /** id of the hierarchy node (region / place / room) owning this zone */
    pub hnode: String,
    pub dim: DimId,
    /** representative tile, for camera focus */
    pub x: f64,
    pub y: f64,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Edge {
    pub id: String,
    pub a: LocId,
    pub b: LocId,
    pub req: Req,
    pub gate: GateKind,
    /** traversable a -> b only (ledge drops) */
    pub one_way: Option<bool>,
    /** small-key door of this dungeon scope; consumes one `key:<scope>` (worst-case key logic) */
    pub lock: Option<String>,
}

#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum CheckKind {
    Chest,
    Npc,
    Boss,
    Shop,
    Ground,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Check {
    pub id: String,
    pub loc: LocId,
    pub item: ItemKey,
    pub req: Req,
    pub kind: CheckKind,
    pub label: String,
}

/// Renewable supply of a consumable (grass, pots, shop, merchant).
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Source {
    pub id: String,
    pub loc: LocId,
    pub gives: ItemKey,
    pub req: Req,
    pub label: String,
    /** set when the supply is what an enemy kind drops (see ENEMIES in core/content) */
    pub enemy: Option<String>,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct LogicGraph {
    /** true: day and night alternate by themselves, so time requirements only mean waiting */
    pub time_flows: bool,
    pub start: LocId,
    /** item id that ends the game when collected */
    pub goal: ItemKey,
    pub locs: Vec<Loc>,
    pub edges: Vec<Edge>,
    pub checks: Vec<Check>,
    pub sources: Vec<Source>,
}

// ---------------------------------------------------------------- hierarchy
#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum HKind {
    Game,
    World,
    Region,
    Place,
    Room,
}

/// A connection between direct children of an [`HNode`].
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct HEdge {
    pub a: String,
    pub b: String,
    pub req: Req,
    pub gate: GateKind,
    pub one_way: Option<bool>,
}

#[derive(Canon, Bin, Clone, Debug, Default, PartialEq)]
pub struct HMeta {
    pub biome: Option<BiomeId>,
    pub elev: Option<f64>,
    pub place_kind: Option<String>,
    pub dim: Option<DimId>,
    pub tier: Option<u32>,
    /** a region out at sea, reached by boat or ferry */
    pub island: Option<bool>,
    /** a room's motif: the feature or puzzle it was built with (`content::MOTIFS`) */
    pub motif: Option<String>,
}

/// One node of the World > Region > Place > Room tree. Same interface at every level.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct HNode {
    pub id: String,
    pub kind: HKind,
    pub name: String,
    pub seed: u32,
    /** items guaranteed to be owned when this node is first entered (passed down by parent) */
    pub entry_caps: Vec<ItemKey>,
    /** items collectable anywhere inside (reported up) */
    pub provides: Vec<ItemKey>,
    /** requirement of the cheapest way in (reported up) */
    pub needs: Req,
    /** connections between direct children */
    pub edges: Vec<HEdge>,
    pub children: Vec<HNode>,
    pub locs: Vec<LocId>,
    pub meta: HMeta,
}

// ---------------------------------------------------------------- tiles
/// ground (T) and prop (D) ids: see `crate::ids`, and the `content` crate for what they are
pub use crate::ids::{D, T};

#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum ObjKind {
    Gate,
    Chest,
    Entrance,
    Npc,
    Source,
    Ledge,
    Stairs,
    Boss,
    Start,
    Enemy,
}

/// `'n' | 's' | 'e' | 'w'`
#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum Dir {
    N,
    S,
    E,
    W,
}

impl Dir {
    /// One tile this way, as (dx, dy) on the map (y grows south).
    pub fn delta(self) -> (i64, i64) {
        match self {
            Dir::N => (0, -1),
            Dir::S => (0, 1),
            Dir::E => (1, 0),
            Dir::W => (-1, 0),
        }
    }
}

/// A tile in a dimension: `{ dim, x, y }`.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct DimPos {
    pub dim: DimId,
    pub x: f64,
    pub y: f64,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct MapObject {
    pub id: String,
    pub kind: ObjKind,
    pub x: f64,
    pub y: f64,
    pub label: String,
    pub gate: Option<GateKind>,
    pub req: Option<Req>,
    pub edge_id: Option<String>,
    pub check_id: Option<String>,
    pub source_id: Option<String>,
    /** entrance / stairs: where it leads */
    pub to: Option<DimPos>,
    /**
     * Which way you walk to pass through. Ledges: the direction of the drop. Gates, doors and
     * entrances: the door stands ACROSS this direction, so 'n' and 's' mean a door seen face-on in
     * an east-west wall, 'e' and 'w' a door seen edge-on in a north-south wall.
     */
    pub dir: Option<Dir>,
    /** npc: which npc and which stage stands here */
    pub npc_id: Option<String>,
    pub stage: Option<usize>,
    /** enemy: which kind (see ENEMIES in core/content), e.g. 'knoblin', 'bat', 'wisp' */
    pub enemy: Option<String>,
    /** only present during this part of the day (night creatures, day-time stalls) */
    pub phase: Option<Phase>,
    /** place kind for entrances: house, cave, dungeon, shop, shrine, sanctum */
    pub style: Option<String>,
    pub icon: Option<String>,
}

impl MapObject {
    pub fn is_launch_flower(&self) -> bool {
        self.kind == ObjKind::Entrance && self.style.as_deref() == Some(PlaceStyle::LaunchFlower.name())
    }
}


#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct RegionInfo {
    pub id: String, // hnode id
    pub name: String,
    pub biome: String,
    pub elev: f64,
    /** label anchor in tile coords */
    pub x: f64,
    pub y: f64,
    pub color: String,
}

/// `{ x, y }`
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Xy {
    pub x: f64,
    pub y: f64,
}

/// A building: a footprint of tiles (not always a rectangle) with its door on the south side.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Structure {
    pub id: String,
    /** what it is: house, shop, dungeon, sanctum, cave */
    pub kind: String,
    /** look, e.g. 'timber-red', 'stone-moss', 'marble': the same style always looks the same */
    pub style: String,
    /** tile indices (y * w + x) the building stands on; all have deco D.HOUSE */
    pub tiles: Vec<usize>,
    /** the walkable tile in front of the door; the door is in the wall just north of it */
    pub door: Xy,
    /** floors above ground, 1 or 2: taller buildings have taller walls */
    pub floors: u8,
}

#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum DimKind {
    Overworld,
    Underworld,
    Sky,
    Interior,
}

/// A chamber and its enclosing wall, in storey tile coordinates.
#[derive(Canon, Bin, Clone, Copy, Debug, PartialEq)]
pub struct RoomBounds {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl RoomBounds {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x as f64 && y >= self.y as f64
            && x < (self.x + self.w) as f64 && y < (self.y + self.h) as f64
    }
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Dimension {
    pub id: DimId,
    pub name: String,
    pub kind: DimKind,
    /** size in tiles */
    pub w: usize,
    pub h: usize,
    /** screen size in tiles (rooms / Zelda screens) */
    pub sw: usize,
    pub sh: usize,
    pub ground: U8a, // T.*
    pub deco: U8a,   // D.*
    pub elev: I8a,   // height level; a tile renders elev steps higher, with wall faces below
    pub solid: U8a,  // 1 = not walkable
    /**
     * 1 = this raised tile shows only a thin bevel on its west, east and north sides instead of a
     * wall face (low walls, parapets, kerbs). Its south face is drawn as usual.
     */
    pub lip: Option<U8a>,
    /// Native square terrain recipes for this dimension, shared with the texture workers.
    pub terrain_tiles: Option<U8a>,
    /** per tile: 1 = a corner of raised ground cut at 45 degrees (the wall runs diagonally across the tile) */
    pub cut: Option<U8a>,
    /** which way river water flows on each tile: 0 = still, 1 = north, 2 = east, 3 = south, 4 = west */
    pub flow: Option<U8a>,
    pub region: I16a, // index into regions, -1 = none
    /** walk component -> logic node; -1 for solid tiles. zone[i] indexes zoneLoc */
    pub zone: I32a,
    pub zone_loc: Vec<LocId>,
    /// All gate tiles, including the rest of the footprint of a wide doorway or river.
    pub gate_tiles: Option<Vec<usize>>,
    pub regions: Vec<RegionInfo>,
    pub objects: Vec<MapObject>,
    /** buildings standing in this dimension, built from tiles */
    pub structures: Option<Vec<Structure>>,
    /** stacked worlds share tile coordinates: -1 underworld, 0 overworld, 1 sky */
    pub stack: Option<i8>,
    /** interiors: the entrance that leads here (for a deeper floor: the stairs back toward the entrance floor) */
    pub parent: Option<DimPos>,
    /** floors of one building: the id of its entrance floor, and this floor's short name ("1F", "B2") */
    pub group: Option<DimId>,
    pub floor: Option<String>,
    /// Camera bounds for chambers on this floor, in region order.
    pub rooms: Option<Vec<RoomBounds>>,
    /// The dark passages of this floor: chambers that are pitch black until their light is owned.
    pub dark: Option<Vec<DarkRoom>>,
}

/// A dark passage: a chamber of a room floor (its floor, walls and doorways, every tile whose
/// region is `room`) that is pitch black until `lit_by` holds. No door stands in the way: the logic
/// edge into it asks for the light, and a player without it who steps in turns back.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct DarkRoom {
    pub room: usize,
    pub lit_by: Req,
}

impl Dimension {
    /// Direction from the room through an entrance set in its perimeter wall.
    pub fn wall_door(&self, object: &MapObject) -> Option<Dir> {
        if self.is_room_floor() && object.kind == ObjKind::Entrance && object.to.is_some()
            && matches!(object.style.as_deref(), Some("room-door" | "exit" | "stairs-up" | "stairs-down")) {
            object.dir
        } else {
            None
        }
    }

    /// Does a door at tile (x, y), leading `out` from the floor in front of it, stand in a straight
    /// run of its wall, never where the wall changes direction? Its wall tile (the door's own, cut
    /// into the wall, or the one behind it where it stands on the floor against the wall) has wall
    /// on each side of it, and those face the same floor it does: open in front of them, as it is
    /// (a doorway is drawn in a straight wall only, `content::Piece::Doorway`). A door across a
    /// passage through a wall stands between the passage's two walls, each running straight on past
    /// it both ways. A door shutting a niche one tile deep stands in front of it, the niche's
    /// mouth its wall tile. A door cut into its wall may face its straight run from either side.
    pub fn in_straight_wall(&self, x: usize, y: usize, out: Dir) -> bool {
        let (px, py) = out.delta();
        let solid = |dx: i64, dy: i64| {
            let (nx, ny) = (x as i64 + dx, y as i64 + dy);
            nx < 0 || ny < 0 || nx >= self.w as i64 || ny >= self.h as i64 || self.solid[ny as usize * self.w + nx as usize] != 0
        };
        let niche = solid(2 * px, 2 * py) && solid(px + py, py + px) && solid(px - py, py - px);
        let against = (solid(px, py) || niche) && !solid(py, px) && !solid(-py, -px);
        let (wx, wy) = if against { (px, py) } else { (0, 0) };
        let face_from = |px: i64, py: i64| !solid(wx - px, wy - py) && [1, -1].into_iter().all(|s| solid(wx + s * py, wy + s * px) && !solid(wx + s * py - px, wy + s * px - py));
        // (a door cut into its wall is one run with it seen from either side; the run need face
        // only one of them)
        let face = face_from(px, py) || (!against && face_from(-px, -py));
        let passage = !solid(px, py) && !solid(-px, -py) && [1, -1].into_iter().all(|s| [-1, 0, 1].into_iter().all(|k| solid(s * py + k * px, s * px + k * py)));
        face || passage
    }

    pub fn is_room_floor(&self) -> bool {
        self.rooms.is_some()
    }

    pub fn room_at(&self, x: f64, y: f64) -> Option<usize> {
        self.rooms.as_ref()?.iter().position(|r| r.contains(x, y))
    }

    /// What lights the dark chamber tile `i` is in, if it is in one.
    pub fn dark_at(&self, i: usize) -> Option<&DarkRoom> {
        let room = usize::try_from(*self.region.get(i)?).ok()?;
        self.dark.as_ref()?.iter().find(|d| d.room == room)
    }

    /// What lights the dark chamber at tile (x, y), if it is in one.
    pub fn dark_xy(&self, x: f64, y: f64) -> Option<&DarkRoom> {
        if x < 0.0 || y < 0.0 || x >= self.w as f64 || y >= self.h as f64 {
            return None;
        }
        self.dark_at(y as usize * self.w + x as usize)
    }

    pub fn is_dungeon_floor(&self) -> bool {
        self.is_room_floor() && self.regions.first().is_some_and(|r| r.biome == PlaceStyle::Dungeon.name())
    }
}

// ---------------------------------------------------------------- npcs & quests
/// NPCs are monotone stage machines: the active stage is the last one whose `when` holds.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct NpcStage {
    pub when: Req,
    pub loc: LocId,
    pub dim: DimId,
    pub x: f64,
    pub y: f64,
    pub line: String,
    /** checks offered from this stage onward (carried to later stages) */
    pub offers: Vec<String>,
    /** the NPC is only out during this part of the day */
    pub phase: Option<Phase>,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Npc {
    pub id: String,
    pub name: String,
    pub role: String,
    pub icon: String,
    pub color: String,
    pub stages: Vec<NpcStage>,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct QuestStep {
    pub text: String,
    pub check: Option<String>,
    pub req: Req,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Quest {
    pub id: String,
    pub name: String,
    pub main: bool,
    pub steps: Vec<QuestStep>,
    pub reward: ItemKey,
}

// ---------------------------------------------------------------- solver output
/// `{ check, item }`: one check collected in a sphere.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Collected {
    pub check: String,
    pub item: ItemKey,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Sphere {
    pub index: usize,
    pub new_locs: Vec<LocId>,
    pub collected: Vec<Collected>,
    pub opened: Vec<String>, // edge ids of key doors opened
    pub inv: Record<f64>,
    pub renewable: Vec<ItemKey>,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Solution {
    pub ok: bool,
    pub spheres: Vec<Sphere>,
    pub loc_sphere: Record<usize>,
    pub check_sphere: Record<usize>,
    pub unreached_checks: Vec<String>,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Lint {
    pub id: String,
    pub label: String,
    pub ok: bool,
    pub detail: String,
    /** not ok, but only a warning: the world is still valid and is not generated again */
    pub warn: Option<bool>,
}

/// `{ n, e, s, w }`: which sides of the map are sea.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct Sea {
    pub n: bool,
    pub e: bool,
    pub s: bool,
    pub w: bool,
}

/// How this world meets the edge of the map.
#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct WorldShape {
    /** 0 = island, 1 = landlocked */
    pub landlocked: f64,
    pub sea: Sea,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct WorldStats {
    pub attempts: u32,
    pub ms: f64,
}

#[derive(Canon, Bin, Clone, Debug, PartialEq)]
pub struct World {
    pub seed: String,
    /** the (normalised) settings this world was generated with */
    pub settings: GenSettings,
    pub items: Record<ItemDef>,
    pub dims: Vec<Dimension>,
    pub tree: HNode,
    pub graph: LogicGraph,
    pub npcs: Vec<Npc>,
    pub quests: Vec<Quest>,
    pub solution: Solution,
    pub lints: Vec<Lint>,
    pub ok: bool,
    /** how this world meets the edge of the map: 0 = island, 1 = landlocked, and which sides are sea */
    pub shape: Option<WorldShape>,
    /** generation attempts needed and ms spent */
    pub stats: WorldStats,
}
