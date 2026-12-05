//! Port of `demo/src/gen/blueprint.ts`.
//! Blueprint = the logic graph plus a list of things the tile pass must realise.
//! Nothing here knows about tiles yet.
//!
//! The TS shares objects between places (a region is in its stack and is the `other` end of a
//! stair; an interior is in `ctx.interiors` and in an entrance feature; hierarchy nodes are in the
//! tree and on their region; payloads are in the plan and handed to the lock graph) and changes
//! them after they were linked. Here each kind lives once, in an arena on [`Ctx`], and the places
//! that share it hold its index: [`RegionId`] (`ctx.stacks[stack].regions[idx]`), [`IId`]
//! (`ctx.interiors`), [`HId`] (`ctx.nodes`), [`PId`] (`ctx.payloads`). The canonical encoding
//! (`encode.rs`) expands them as the TS writer does.

use pcore::types::{BiomeId, PlaceStyle};
use indexmap::IndexMap;
use canon::Canon;
use pcore::record::Record;
use pcore::req::NONE;
use pcore::settings::GenSettings;
use pcore::types::{Check, CheckKind, DimId, DimKind, DimPos, Dir, Edge, GateKind, HEdge, HKind, HMeta, HNode, ItemDef, ItemKey, LocId, Npc, ObjKind, Phase, Quest, Req, Sea, Source};

use crate::spatial::{Fill, Partition, River, WorldShape};

/// Index of a hierarchy node in `ctx.nodes`.
pub type HId = usize;
/// Index of an interior in `ctx.interiors`.
pub type IId = usize;
/// Index of a payload in `ctx.payloads`.
pub type PId = usize;

/// A region: `ctx.stacks[stack].regions[idx]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RegionId {
    pub stack: usize,
    pub idx: usize,
}

/// `ObjTpl = Omit<MapObject, 'x' | 'y'>`
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct ObjTpl {
    pub id: String,
    pub kind: ObjKind,
    pub label: String,
    pub gate: Option<GateKind>,
    pub req: Option<Req>,
    pub edge_id: Option<String>,
    pub check_id: Option<String>,
    pub source_id: Option<String>,
    pub to: Option<DimPos>,
    pub dir: Option<Dir>,
    pub npc_id: Option<String>,
    pub stage: Option<usize>,
    pub enemy: Option<String>,
    pub phase: Option<Phase>,
    pub style: Option<String>,
    pub icon: Option<String>,
}

impl ObjTpl {
    /// `{ id, kind, label }` with every other field left out
    pub fn new(id: impl Into<String>, kind: ObjKind, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind,
            label: label.into(),
            gate: None,
            req: None,
            edge_id: None,
            check_id: None,
            source_id: None,
            to: None,
            dir: None,
            npc_id: None,
            stage: None,
            enemy: None,
            phase: None,
            style: None,
            icon: None,
        }
    }
    /// `{ id: 'o.' + c.id, kind: 'chest', label: c.label, checkId: c.id }`
    pub fn chest(c: &Check) -> Self {
        Self { check_id: Some(c.id.clone()), ..Self::new(format!("o.{}", c.id), ObjKind::Chest, c.label.clone()) }
    }
    /// `{ id: 'o.' + s.id, kind: 'source', label: s.label, sourceId: s.id, style, icon }`
    pub fn source(s: &Source, style: &str, icon: &str) -> Self {
        Self { source_id: Some(s.id.clone()), style: Some(style.into()), icon: Some(icon.into()), ..Self::new(format!("o.{}", s.id), ObjKind::Source, s.label.clone()) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Feature {
    /** an object on any free tile of the region's main zone */
    Spot { obj: ObjTpl },
    /** a one-tile alcove closed by a gate, holding one object */
    Pocket { edge_id: String, gate: GateKind, req: Req, label: String, loc: LocId, obj: ObjTpl },
    /** a building / cave mouth leading to an interior dimension */
    Entrance { edge_id: String, style: PlaceStyle, label: String, req: Req, interior: IId },
    /**
     * a pier out into the sea this region lies on (index of the ocean filler). With an edge it is
     * part of the graph (the way to an island) and must be built; without, it is built where it fits.
     */
    Dock { filler: usize, edge_id: Option<String>, ferry: Option<bool> },
    /** a house nobody needs to enter: it makes the village a village */
    House,
    /** stairs between stacked worlds; realised at the same tile in both */
    Vertical { edge_id: String, style: PlaceStyle, label: String, req: Req, other: RegionId, optional: Option<bool> },
}

impl Feature {
    /// An entrance that stands free on the ground (a grotto's hole), not in a house front or a
    /// cliff face: it takes a spot of its own, the way a chest does.
    pub fn stands_free(&self) -> bool {
        matches!(self, Feature::Entrance { style, .. } if content::entrance(*style).is_some_and(|e| e.free))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RegionBP {
    pub id: String,
    pub idx: usize,
    /** index of its stack in `ctx.stacks` */
    pub stack: usize,
    pub biome: BiomeId,
    pub elev: f64,
    pub name: String,
    pub color: String,
    pub hnode: HId,
    pub feats: Vec<Feature>,
    /** a sliver (one screen or less): connected, but nothing is placed in it */
    pub barren: bool,
    /** built, not grown: its border follows the screen grid in straight lines (a castle) */
    pub blocky: Option<bool>,
    /** how many screens it spans (what it has room for) */
    pub screens: usize,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct OpeningBP {
    pub edge_id: String,
    pub a: usize,
    pub b: usize,
    pub gate: GateKind,
    pub req: Req,
    pub label: String,
    pub one_way: Option<bool>,
    /** a loop, not part of the tree: if the map has no room for it, it is simply left out */
    pub optional: Option<bool>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StackBP {
    pub id: DimId,
    pub kind: DimKind,
    pub name: String,
    pub stack: i8,
    pub part: Partition,
    /** index of the region the world is entered through */
    pub entry: usize,
    pub regions: Vec<RegionBP>,
    pub openings: Vec<OpeningBP>,
    pub hnode: HId,
    /** what lies outside the land: ocean, ranges, thicket, wastes (overworld only) */
    pub fill: Option<Fill>,
    /** river courses on the screen lattice; realised as water bands by the tile pass */
    pub rivers: Option<Vec<River>>,
    /** touching region pairs the tree did not use: candidates for loops and ledges */
    pub unused: Option<Vec<(String, String)>>,
}

/// `far`: an underground river crosses the room, this is the far bank.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct FarBank {
    pub loc: LocId,
    pub edge_id: String,
    pub req: Req,
    pub objs: Vec<ObjTpl>,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct RoomBP {
    pub cell: usize,
    pub loc: LocId,
    pub objs: Vec<ObjTpl>,
    /** an underground river crosses the room: this is the far bank */
    pub far: Option<FarBank>,
    /** height of the room's floor, relative to the lowest room of the interior */
    pub elev: Option<f64>,
    /** the room is a dark passage: pitch black until this is owned (see `GateKindDef::passage`) */
    pub dark: Option<Req>,
    /** the room's own name, shown on its map ("Treasure vault"); empty for an ordinary room */
    pub name: String,
}

/// Stairs to the room directly above or below, on another floor of the same building.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct StairBP {
    pub edge_id: String,
    pub room: usize,
    /** the interior (floor) they lead to */
    pub to: DimId,
    pub up: bool,
    pub gate: GateKind,
    pub req: Req,
    pub label: String,
    /** which of the two stair spots of a room: a room can have stairs up and stairs down */
    pub slot: f64,
    /** the way back toward the entrance floor (always set by the generator) */
    pub home: bool,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct DoorBP {
    pub edge_id: String,
    pub a: usize,
    pub b: usize,
    pub gate: GateKind,
    pub req: Req,
    pub label: String,
}

/// `{ edgeId, room }`: a further way out to the world.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct ExitBP {
    pub edge_id: String,
    pub room: usize,
}

#[derive(Canon, Clone, Debug, PartialEq)]
pub struct InteriorBP {
    /// Biome of the region that owns this place, inherited by every storey.
    pub theme: pcore::types::BiomeId,
    pub furnishing: f64,
    pub id: DimId,
    pub name: String,
    pub style: PlaceStyle,
    pub gw: usize,
    pub gh: usize,
    pub rooms: Vec<RoomBP>,
    pub doors: Vec<DoorBP>,
    pub entry_room: usize,
    pub entrance_edge: String,
    /** adjacent room pairs without a door: candidates for shortcuts */
    pub loops: Option<Vec<(usize, usize)>>,
    /** further ways out to the world, besides the entrance: a tunnel has a mouth at either end */
    pub exits: Option<Vec<ExitBP>>,
    /** floors of one building share a room grid: the entrance floor's id, and this floor's number (0 = entrance) */
    pub group: Option<DimId>,
    pub floor: Option<f64>,
    /** short name of the floor, e.g. "B1" or "2F" */
    pub floor_name: Option<String>,
    pub stairs: Option<Vec<StairBP>>,
    /** rooms may get raised ledges */
    pub heights: Option<bool>,
    /** entered from a magma cave: its pools and pits hold lava */
    pub lava: Option<bool>,
    /** a grotto's way back up: the edge its pedestal lifts the player along, out of the hole the
    entrance edge only drops into (`gen::grottos`) */
    pub rise: Option<String>,
    /** a sealed grotto's niches: gated alcoves that did not fit into the rim of its region above,
    cut into the hollow's walls instead (`gen::grottos::sink_pocket`) */
    pub niches: Vec<NicheBP>,
    /** the ways in (the entrance edge, or an exit's) whose mouth outside is a hole, as no face of
    higher ground took it (`content::SUNK_ENTRANCE`): each is left by a pedestal of light under it,
    as a grotto is */
    #[canon(skip)]
    pub sunk: Vec<String>,
}

/// A chest in a notch of a grotto's back wall, behind a gate along `edge_id` from the hollow to `loc`.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct NicheBP {
    pub edge_id: String,
    pub gate: GateKind,
    pub req: Req,
    pub label: String,
    pub loc: LocId,
    pub obj: ObjTpl,
}

impl InteriorBP {
    pub fn room_portals(&self) -> bool {
        matches!(self.style, PlaceStyle::Dungeon | PlaceStyle::Cave)
    }

    /// `{ id, name, style, gw, gh, rooms, doors: [], entryRoom: 0, entranceEdge: '' }`
    pub fn new(id: &str, name: &str, style: PlaceStyle, gw: usize, gh: usize, rooms: Vec<RoomBP>) -> Self {
        Self {
            theme: pcore::types::BiomeId::Plains,
            furnishing: 1.0,
            id: id.into(),
            name: name.into(),
            style,
            gw,
            gh,
            rooms,
            doors: vec![],
            entry_room: 0,
            entrance_edge: String::new(),
            loops: None,
            exits: None,
            group: None,
            floor: None,
            floor_name: None,
            stairs: None,
            heights: None,
            lava: None,
            rise: None,
            niches: Vec::new(),
            sunk: Vec::new(),
        }
    }
}

// ---------------------------------------------------------------- payloads (lockgraph.ts)

#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum PayloadKind {
    Item,
    Dungeon,
    Portal,
    Sanctum,
    Quest,
    Boss,
}

/// `'under' | 'sky'`
#[derive(Canon, Clone, Copy, Debug, PartialEq, Eq)]
#[canon(rename_all = "lowercase")]
pub enum SubWorld {
    Under,
    Sky,
}

/// `Payload.data` (a `Record<string, unknown>` in the TS): the keys the generator uses.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PayloadData {
    pub gift: Option<bool>,
    pub fixed: Option<bool>,
    /** dungeons: the tool inside (`null` for a dungeon that holds only its medallion) */
    pub tool: Option<Option<ItemKey>>,
    /** dungeons: `d1`, `d2`, ... in the order the player meets them */
    pub scope: Option<String>,
    /** portals: which world, and the payloads inside it */
    pub world: Option<SubWorld>,
    pub inner: Option<Vec<PId>>,
    /** quest steps: the template (index into `content::QUESTS`) and the step */
    pub quest: Option<(usize, usize)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Payload {
    pub id: String,
    pub kind: PayloadKind,
    /** everything the player owns after finishing this payload */
    pub provides: Vec<ItemKey>,
    /** extra requirement on the payload itself (seal, trade item, ...) */
    pub needs: Option<Req>,
    /** nothing may be attached behind the node holding this payload */
    pub terminal: Option<bool>,
    /** filled by the builder: what the player is guaranteed to own when reaching the payload */
    pub caps: Option<Vec<ItemKey>>,
    pub data: Option<PayloadData>,
}

impl Payload {
    pub fn new(id: impl Into<String>, kind: PayloadKind, provides: Vec<ItemKey>) -> Self {
        Self { id: id.into(), kind, provides, needs: None, terminal: None, caps: None, data: None }
    }
}

// ---------------------------------------------------------------- the context

/// `{ name, hnode, dim }`: a zone, before it is placed on the map.
#[derive(Canon, Clone, Debug, PartialEq)]
pub struct LocInfo {
    pub name: String,
    pub hnode: String,
    pub dim: DimId,
}

/// A hierarchy node while the blueprint is built ([`HNode`] with its children by index).
#[derive(Clone, Debug, PartialEq)]
pub struct GNode {
    pub id: String,
    pub kind: HKind,
    pub name: String,
    pub seed: u32,
    pub entry_caps: Vec<ItemKey>,
    pub provides: Vec<ItemKey>,
    pub needs: Req,
    pub edges: Vec<HEdge>,
    pub children: Vec<HId>,
    pub locs: Vec<LocId>,
    pub meta: HMeta,
}

/// `Partial<Edge>` as `ctx.edge` takes it.
#[derive(Clone, Debug, Default)]
pub struct EdgeExtra {
    pub one_way: Option<bool>,
    pub lock: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Ctx {
    pub(crate) landscape: Option<std::sync::Arc<crate::landscape::playable::PlayableTerrain>>,
    pub settings: GenSettings,
    pub items: Record<ItemDef>,
    pub locs: IndexMap<LocId, LocInfo>,
    pub edges: Vec<Edge>,
    pub checks: Vec<Check>,
    pub sources: Vec<Source>,
    pub npcs: Vec<Npc>,
    pub quests: Vec<Quest>,
    pub stacks: Vec<StackBP>,
    pub interiors: Vec<InteriorBP>,
    /** item -> zone where it is obtained, for NPCs that follow the player's progress */
    pub item_home: IndexMap<ItemKey, LocId>,
    /** how the world meets the map edge */
    pub shape: WorldShape,
    /** false when no side of this world is sea: nothing to sail, so no boat */
    pub has_ocean: bool,
    /** the Boat is one of this world's tools */
    pub has_boat: bool,
    /** the Flippers are one of this world's tools: lakes are swum, and the islands in them reached */
    pub swims: bool,
    /** the zone the player starts in */
    pub start: LocId,
    /** what the player is guaranteed to own when the sanctum is placed */
    pub sanctum_caps: Vec<ItemKey>,
    /** the quest templates bound so far, and where their steps went */
    pub bound: Vec<crate::quests::BoundQuest>,
    /** every dead end of every lock graph (dungeon rooms, regions), and what it was given */
    pub slots: Vec<crate::slots::Slot>,
    /** every name the world has given (no two places share one): see `content::naming` */
    pub names: content::Namer,
    seq: u64,
    /** arenas (not fields of the TS class): hierarchy nodes and payloads */
    pub nodes: Vec<GNode>,
    pub payloads: Vec<Payload>,
    /** who is told which stage the generator is at (nobody, by default): see `progress.rs` */
    pub progress: crate::progress::Progress,
}

/// `n.toString(36)` for a non-negative integer.
fn base36(mut n: u64) -> String {
    const DIGITS: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = Vec::new();
    loop {
        out.push(DIGITS[(n % 36) as usize]);
        n /= 36;
        if n == 0 {
            break;
        }
    }
    out.reverse();
    String::from_utf8(out).unwrap()
}

impl Ctx {
    pub fn new(settings: GenSettings) -> Self {
        Self {
            settings,
            items: Record::new(),
            locs: IndexMap::new(),
            edges: vec![],
            checks: vec![],
            sources: vec![],
            npcs: vec![],
            quests: vec![],
            stacks: vec![],
            interiors: vec![],
            item_home: IndexMap::new(),
            shape: WorldShape { landlocked: 0.0, sea: Sea { n: true, e: true, s: true, w: true } },
            landscape: None,
            has_ocean: false,
            has_boat: false,
            swims: false,
            start: String::new(),
            sanctum_caps: vec![],
            bound: vec![],
            slots: vec![],
            names: content::Namer::default(),
            seq: 0,
            nodes: vec![],
            payloads: vec![],
            progress: crate::progress::Progress::default(),
        }
    }
    /// the `seq` counter (a private field of the TS class, written in its canonical encoding)
    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn uid(&mut self, prefix: &str) -> String {
        let s = self.seq;
        self.seq += 1;
        format!("{prefix}{}", base36(s))
    }
    pub fn loc(&mut self, id: &str, name: &str, hnode: &str, dim: &str) -> LocId {
        self.locs.insert(id.to_owned(), LocInfo { name: name.into(), hnode: hnode.into(), dim: dim.into() });
        id.to_owned()
    }
    pub fn edge(&mut self, a: &str, b: &str, req: Req, gate: GateKind, extra: EdgeExtra) -> Edge {
        let e = Edge { id: self.uid("e"), a: a.into(), b: b.into(), req, gate, one_way: extra.one_way, lock: extra.lock };
        self.edges.push(e.clone());
        e
    }
    pub fn check(&mut self, loc: &str, item: impl AsRef<str>, kind: CheckKind, label: &str, req: Req) -> Check {
        let item = item.as_ref();
        let c = Check { id: self.uid("c"), loc: loc.into(), item: item.into(), req, kind, label: label.into() };
        self.checks.push(c.clone());
        if !self.item_home.contains_key(item) {
            self.item_home.insert(item.to_owned(), loc.to_owned());
        }
        c
    }
    pub fn source(&mut self, loc: &str, gives: impl AsRef<str>, label: &str, req: Req) -> Source {
        let gives = gives.as_ref();
        let s = Source { id: self.uid("s"), loc: loc.into(), gives: gives.into(), req, label: label.into(), enemy: None };
        self.sources.push(s.clone());
        s
    }
    pub fn item(&mut self, def: ItemDef) -> ItemKey {
        let id = def.id.clone();
        self.items.set(id.clone(), def);
        id
    }

    // ---------------------------------------------------------------- arena access
    pub fn region(&self, r: RegionId) -> &RegionBP {
        &self.stacks[r.stack].regions[r.idx]
    }
    pub fn region_mut(&mut self, r: RegionId) -> &mut RegionBP {
        &mut self.stacks[r.stack].regions[r.idx]
    }
    pub fn node(&self, h: HId) -> &GNode {
        &self.nodes[h]
    }
    pub fn node_mut(&mut self, h: HId) -> &mut GNode {
        &mut self.nodes[h]
    }
    /// the hierarchy node of a region
    pub fn rnode(&mut self, r: RegionId) -> &mut GNode {
        let h = self.region(r).hnode;
        &mut self.nodes[h]
    }
    /// `ctx.checks.find((c) => c.id === id)`, to change it
    pub fn check_mut(&mut self, id: &str) -> &mut Check {
        self.checks.iter_mut().find(|c| c.id == id).expect("no such check")
    }
    /// The finished tree under `h`, as the world stores it.
    pub fn hnode_tree(&self, h: HId) -> HNode {
        let n = &self.nodes[h];
        HNode {
            id: n.id.clone(),
            kind: n.kind,
            name: n.name.clone(),
            seed: n.seed,
            entry_caps: n.entry_caps.clone(),
            provides: n.provides.clone(),
            needs: n.needs.clone(),
            edges: n.edges.clone(),
            children: n.children.iter().map(|&c| self.hnode_tree(c)).collect(),
            locs: n.locs.clone(),
            meta: n.meta.clone(),
        }
    }
}

pub fn hnode(ctx: &mut Ctx, id: &str, kind: HKind, name: &str, seed: u32, meta: HMeta) -> HId {
    ctx.nodes.push(GNode {
        id: id.into(),
        kind,
        name: name.into(),
        seed,
        entry_caps: vec![],
        provides: vec![],
        needs: NONE,
        edges: vec![],
        children: vec![],
        locs: vec![],
        meta,
    });
    ctx.nodes.len() - 1
}

/// `{ dim }` (and the other meta fields left out)
pub fn meta_dim(dim: &str) -> HMeta {
    HMeta { dim: Some(dim.into()), ..Default::default() }
}

#[cfg(test)]
mod tests {
    #[test]
    fn base36() {
        assert_eq!(super::base36(0), "0");
        assert_eq!(super::base36(35), "z");
        assert_eq!(super::base36(36), "10");
        assert_eq!(super::base36(811), "mj");
    }
}
