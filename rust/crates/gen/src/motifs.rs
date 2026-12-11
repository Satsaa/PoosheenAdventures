//! Room motifs: the fit test and the paint of every entry of the motif registry
//! (`content::motifs`), and the choice of one motif per room.
//!
//! A room is described to its motif as a [`Site`]: its rectangle, the tiles where its ways in
//! arrive, what the logic says about it (does it hold a slot's treasure, which moves can the player
//! use there) and the kind of place it is in. A motif fits where the registry's `Fit` holds and its
//! own geometry finds room; it paints through the room's [`Build`] (which keeps the tiles that must
//! stay clear) and may still decline. The choice is the registry's: rolls first, then a draw by
//! weight among the motifs that fit; nothing painted is plain.

use content::{Fill, Motif, MotifId, MoveId, Pick, MOTIFS, MOVES};
use pcore::rng::Rng;
use pcore::types::{Edge, GateKind, LocId, LogicGraph, PlaceStyle, Req};
use std::collections::HashSet;

use crate::blueprint::Ctx;
use crate::interior_tiles::{Build, Rect};
use crate::motif_puzzles::{bands, island_chest, isles, split_room};
use crate::routes::Sure;
use crate::slots::SlotFill;
use crate::tile_util::{flight_depth, lay_flight};

/// What the logic says about rooms that their motifs build on: the rooms that hold a dead end's
/// heart piece (the treasure of the costliest slots), and where the player is sure to carry what a
/// move needs.
#[derive(Clone, Debug, Default)]
pub struct RoomLogic {
    pub treasure: HashSet<LocId>,
    pub sure: Sure,
}

impl RoomLogic {
    /// From the blueprint as it stands before its tiles: its slots, and its logic graph. The tile
    /// pass adds outdoor routes later (rivers, seas, docks, waterfalls) that can open new ways to an
    /// interior, so only an interior's own gates make a move sure here: every outdoor place counts
    /// as reached without the item.
    pub fn of(ctx: &Ctx, g: &LogicGraph) -> RoomLogic {
        let treasure = ctx.slots.iter().filter(|s| s.fill == SlotFill::Heart).map(|s| s.node.clone()).collect();
        let indoor: HashSet<&str> = ctx.interiors.iter().map(|ib| ib.id.as_str()).collect();
        let mut open = g.clone();
        let outdoor = g.locs.iter().filter(|l| !indoor.contains(l.dim.as_str()));
        open.edges.extend(outdoor.enumerate().map(|(i, l)| Edge {
            id: format!("outdoor{i}"),
            a: g.start.clone(),
            b: l.id.clone(),
            req: Req::None,
            gate: GateKind::Open,
            one_way: Some(true),
            lock: None,
        }));
        RoomLogic { treasure, sure: Sure::of(&open, &ctx.items) }
    }
    /// The moves the player can use in `loc`, in registry order.
    pub fn moves(&self, loc: &str) -> Vec<MoveId> {
        MOVES.iter().filter(|mv| self.sure.usable(mv.id, loc)).map(|mv| mv.id).collect()
    }
}

/// A room as its motif sees it.
pub(crate) struct Site<'a> {
    /// the room's index on its map (its region)
    pub ri: usize,
    pub rect: Rect,
    pub style: PlaceStyle,
    pub theme: &'a content::interior_themes::InteriorTheme,
    /// the only room on its map
    pub lone: bool,
    /// the interior allows raised floors
    pub heights: bool,
    /// stairs come into the room
    pub stairs: bool,
    /// its pools and pits hold lava
    pub molten: bool,
    /// it holds a dead end's treasure (`slots`)
    pub treasure: bool,
    /// a chest is among what will be dropped in it
    pub reward: bool,
    /// the moves the player can use in it: the free ones, and those whose item the logic is sure
    /// they carry there
    pub moves: &'a [MoveId],
    /// how many objects will be dropped in it
    pub objs: usize,
    /// the prop its pillars are made of
    pub pillar: u8,
    /// the motifs of the rooms next door given theirs already
    pub near: &'a [MotifId],
    /// the motifs this room already failed with (`interior_tiles::realise_interior_with`)
    pub banned: &'a [MotifId],
}

impl Site<'_> {
    pub fn size(&self) -> (i64, i64) {
        (self.rect.x1 - self.rect.x0 + 1, self.rect.y1 - self.rect.y0 + 1)
    }
    /// The move a motif crosses by here: the first of its moves the player can use.
    pub(crate) fn crossing(&self, m: &Motif) -> Option<MoveId> {
        m.fit.moves.iter().copied().find(|mv| self.moves.contains(mv))
    }
    /// The registry's `Fit` holds for `m` here.
    fn holds(&self, m: &Motif) -> bool {
        let f = &m.fit;
        let (w, h) = self.size();
        w >= f.w && h >= f.h && !(f.no_stairs && self.stairs) && (!f.heights || self.heights) && (!f.treasure || self.treasure) && (!f.reward || self.reward) && (f.moves.is_empty() || self.crossing(m).is_some())
    }
}

/// What a paint left: where the room's treasure must stand, if the motif decided that.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Painted {
    pub payload: Option<usize>,
}

/// A motif's code: its own fit test (geometry the registry cannot say) and its paint, which may
/// still decline (`None`: the room is left as it was).
struct Art {
    fits: Fits,
    paint: Paint,
}

type Fits = fn(&Site, &Build, &Motif) -> bool;
type Paint = fn(&Site, &mut Build, &mut Rng, &Motif) -> Option<Painted>;

fn always(_: &Site, _: &Build, _: &Motif) -> bool {
    true
}

/// The code of every motif of the registry.
fn art(id: MotifId) -> Art {
    let (fits, paint): (Fits, Paint) = match id {
        MotifId::IslandChest => (|site, b, m| !isles(site, b, m).is_empty(), island_chest),
        MotifId::SplitRoom => (|site, b, m| !bands(site, b, m, true).is_empty() || !bands(site, b, m, false).is_empty(), split_room),
        MotifId::FlowerChasm => (always, flower_chasm),
        MotifId::Notch => (always, notch),
        MotifId::Plain => (always, |_, _, _, _| Some(Painted::default())),
        MotifId::Pillars => (always, pillars),
        MotifId::Pool | MotifId::Pit => (always, basin),
        MotifId::Corners => (always, corners),
        MotifId::Rows => (always, rows),
        MotifId::Ledge => (ledge_fits, ledge),
    };
    Art { fits, paint }
}

fn fits(m: &Motif, site: &Site, b: &Build) -> bool {
    !site.banned.contains(&m.id) && site.holds(m) && (art(m.id).fits)(site, b, m)
}

/// Give the room its motif: every roll that fits is tried in registry order, then one weighted
/// motif that fits is drawn (only those with a weight there, in registry order). A motif of a room
/// next door is passed over (plain excepted) while another fits, and a motif the room has failed
/// with ([`Site::banned`]) never comes back. Returns the motif painted (plain when none was) and
/// what it left.
pub(crate) fn choose(site: &Site, b: &mut Build, rng: &mut Rng) -> (MotifId, Painted) {
    let weight = |m: &Motif| m.pick.weight(site.style, site.lone) * site.theme.motif_weight(m.id);
    let fresh = |m: &Motif| m.id == MotifId::Plain || !site.near.contains(&m.id);
    for m in MOTIFS.iter().filter(|m| matches!(m.pick, Pick::Roll(_))) {
        let p = weight(m);
        if p > 0.0 && fresh(m) && fits(m, site, b) && rng.chance(p) {
            if let Some(done) = (art(m.id).paint)(site, b, rng, m) {
                return (m.id, done);
            }
        }
    }
    let mut drawn: Vec<&Motif> = MOTIFS.iter().filter(|m| matches!(m.pick, Pick::Weight(_)) && weight(m) > 0.0 && fits(m, site, b)).collect();
    if drawn.iter().any(|m| fresh(m)) {
        drawn.retain(|m| fresh(m));
    }
    if let Some(m) = rng.weighted_opt(&drawn, |m| weight(m)) {
        if let Some(done) = (art(m.id).paint)(site, b, rng, m) {
            return (m.id, done);
        }
    }
    (MotifId::Plain, Painted::default())
}

/// The tile of `f` over `i`: solid, kept clear of anything else.
pub(crate) fn flood(b: &mut Build, i: usize, f: Fill) {
    b.dim.solid[i] = 1;
    b.taken.insert(i as i64);
    b.dim.ground[i] = f.tile;
}

fn block(site: &Site, b: &mut Build, i: usize) {
    b.dim.solid[i] = 1;
    b.dim.deco[i] = site.pillar;
    b.taken.insert(i as i64);
}

fn pillars(site: &Site, b: &mut Build, _: &mut Rng, _: &Motif) -> Option<Painted> {
    let r = site.rect;
    for (px, py) in [(r.x0 + 2, r.y0 + 1), (r.x1 - 2, r.y0 + 1), (r.x0 + 2, r.y1 - 1), (r.x1 - 2, r.y1 - 1)] {
        let i = b.at(px, py);
        if b.free(i) {
            block(site, b, i);
        }
    }
    Some(Painted::default())
}

fn rows(site: &Site, b: &mut Build, _: &mut Rng, _: &Motif) -> Option<Painted> {
    let (r, (_, rh)) = (site.rect, site.size());
    let mut x = r.x0 + 2;
    while x <= r.x1 - 2 {
        for y in [r.y0 + 1, r.y1 - 1] {
            let i = b.at(x, y);
            if b.free(i) && rh >= 5 {
                block(site, b, i);
            }
        }
        x += 2;
    }
    Some(Painted::default())
}

/// A pool or a pit in the middle, with at least two tiles of floor all the way round.
fn basin(site: &Site, b: &mut Build, rng: &mut Rng, m: &Motif) -> Option<Painted> {
    let r = site.rect;
    let fill = m.fill(site.molten, |n| rng.int(n))?;
    for y in r.y0 + 2..=r.y1 - 2 {
        for x in r.x0 + 2..=r.x1 - 2 {
            let i = b.at(x, y);
            flood(b, i, fill);
        }
    }
    Some(Painted::default())
}

/// The back of the room is a ledge one step up. Its edge is a row that cannot be walked (a height
/// step never lies between two walkable tiles) with a gap for the stairs. It fits only where no
/// door or stair comes in at that height, so every passage still meets level floor. (Where a door
/// below leaves the wall beside the edge too thin, the room's check turns the ledge down.)
fn ledge_fits(site: &Site, b: &Build, _: &Motif) -> bool {
    let r = site.rect;
    let deep = flight_depth(&b.dim, (0, -1), 1.0);
    (r.y0..=r.y0 + 1 + deep).all(|y| (r.x0..=r.x1).all(|x| !b.taken.contains(&(y * b.w + x))))
}

fn ledge(site: &Site, b: &mut Build, rng: &mut Rng, _: &Motif) -> Option<Painted> {
    let r = site.rect;
    // (the edge is as deep as the face the ledge shows into the room, which looks south: the wall table's depth for one level)
    let deep = flight_depth(&b.dim, (0, -1), 1.0);
    let e = b.elev_of(site.ri);
    let sx = i64::from(rng.range((r.x0 + 1) as i32, (r.x1 - 1) as i32));
    // (two rows of top, then the edge)
    let edge = r.y0 + 2;
    let foot = edge + deep - 1;
    for y in r.y0..=foot {
        for x in r.x0..=r.x1 {
            let i = b.at(x, y);
            b.dim.elev[i] = (e + 1.0) as i8;
        }
    }
    for ey in edge..=foot {
        for x in r.x0..=r.x1 {
            let i = b.at(x, ey);
            b.dim.solid[i] = 1;
            b.taken.insert(i as i64);
        }
    }
    // the stairs: a flight down through the edge, laid over the face it would have (all its rows),
    // at the ledge's own height, so the ledge's top stays whole behind them and the edge beside
    // them has no face into them; they come down to the floor at their foot.
    let foot_i = b.at(sx, foot);
    lay_flight(&mut b.dim, foot_i, (0, -1), 1.0, e + 1.0);
    b.taken.insert((edge - 1) * b.w + sx);
    b.taken.insert((foot + 1) * b.w + sx);
    // the room's chest stands on the ledge, in the middle of its back row: the reason to climb it
    Some(Painted { payload: Some(b.at((r.x0 + r.x1) / 2, r.y0)) })
}

/// One or two corner cutouts leave an L or a T, with straight walls at the recess.
fn notch(site: &Site, b: &mut Build, rng: &mut Rng, _: &Motif) -> Option<Painted> {
    let (r, (rw, rh)) = (site.rect, site.size());
    let (cx, sx) = if rng.chance(0.5) { (r.x0, 1) } else { (r.x1, -1) };
    let (cy, sy) = if rng.chance(0.5) { (r.y0, 1) } else { (r.y1, -1) };
    let ends = if rng.chance(0.35) { 2 } else { 1 };
    for end in 0..ends {
        let (x, dx) = if end == 0 { (cx, sx) } else { (r.x0 + r.x1 - cx, -sx) };
        let cells: Vec<_> = (0..rh / 2).flat_map(|j| (0..rw / 3).map(move |k| (x + dx * k, cy + sy * j))).map(|(x, y)| b.at(x, y)).collect();
        if cells.iter().all(|&i| b.free(i)) {
            for i in cells {
                b.wall(i, b.elev_of(site.ri));
            }
        }
    }
    Some(Painted::default())
}

/// Cut corners make an eight-sided room.
fn corners(site: &Site, b: &mut Build, _: &mut Rng, _: &Motif) -> Option<Painted> {
    let r = site.rect;
    for (cx, cy, sx, sy) in [(r.x0, r.y0, 1, 1), (r.x1, r.y0, -1, 1), (r.x0, r.y1, 1, -1), (r.x1, r.y1, -1, -1)] {
        for (ox, oy) in [(0, 0), (1, 0), (0, 1)] {
            let i = b.at(cx + ox * sx, cy + oy * sy);
            if b.free(i) {
                let e = b.elev_of(site.ri);
                b.wall(i, e);
            }
        }
    }
    Some(Painted::default())
}

/// An archipelago carved between the room's door approaches, crossed by launch flowers.
fn flower_chasm(site: &Site, b: &mut Build, rng: &mut Rng, _: &Motif) -> Option<Painted> {
    let horizontal = rng.chance(0.5);
    (flower_platforms(site, b, rng, horizontal) || flower_platforms(site, b, rng, !horizontal)).then(Painted::default)
}

fn flower_platforms(site: &Site, b: &mut Build, rng: &mut Rng, horizontal: bool) -> bool {
    let r = site.rect;
    let (width, height) = ((r.x1 - r.x0 + 1) as usize, (r.y1 - r.y0 + 1) as usize);
    let (w, h) = if horizontal { (width, height) } else { (height, width) };
    let tiles: Vec<_> = (0..h * w)
        .map(|i| {
            let (u, v) = ((i % w) as i64, (i / w) as i64);
            if horizontal {
                b.at(r.x0 + u, r.y0 + v)
            } else {
                b.at(r.x0 + v, r.y0 + u)
            }
        })
        .collect();
    let free: Vec<_> = tiles.iter().map(|&i| b.free(i)).collect();
    let Some(plan) = crate::flowers::chasm_layout(w, h, false, &free, rng) else {
        return false;
    };
    let capacity = (0..tiles.len())
        .filter(|&k| {
            let y = tiles[k] as i64 / b.w;
            free[k] && plan.cells[k] >= 0 && !plan.flowers.contains(&k) && y > r.y0 && y < r.y1
        })
        .count();
    if capacity < site.objs + 1 {
        return false;
    }
    crate::flowers::paint_chasm(&mut b.dim, &tiles, &plan);
    for site in plan.flowers {
        b.taken.insert(tiles[site] as i64);
    }
    true
}
