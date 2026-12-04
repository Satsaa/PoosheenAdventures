//! The motif audit: what rooms ask of the player, read off their tiles, held against what the
//! logic says.
//!  * [`room_faults`], on an interior as the motifs left it (before the zone pass closes floor
//!    nobody owns): every scrap of a motif room's floor is reached from its anchor, walking and by
//!    the moves the player can use there (the free ones, and those the logic is sure they carry),
//!    and its tiles meet the tile table once settled. So no motif leaves a sliver to be closed, a
//!    way in cut off, or raised ground too thin to draw. The interior builds such a room again
//!    with another motif.
//!  * [`audit`], on a finished world: every motif room is one place from each of its ways in, and a
//!    puzzle room needs exactly the move its motif crosses by: never less (its gap is real), never
//!    more than the logic is sure of.
use content::{MotifId, MoveId, MOVES};
use pcore::types::{DimKind, Dimension, HKind, HNode, LocId, ObjKind, World};
use std::collections::{HashMap, HashSet};

use crate::blueprint::InteriorBP;
use crate::flowers::around;
use crate::interior_tiles::InteriorTiles;
use crate::motifs::RoomLogic;
use crate::reach::{gate_tiles, holds, Reach};
use crate::routes::Sure;
use crate::settle::settle_tiles;
use shape::tileset::check_tiles;

/// The motif rooms of an interior that let it down, by room index, with why: floor its anchor does
/// not reach, or a tile the tile table rejects once the walls are settled (on a copy).
pub fn room_faults(bp: &InteriorBP, it: &InteriorTiles, logic: &RoomLogic) -> Vec<(usize, String)> {
    let d = &it.dim;
    let gates: HashSet<usize> = it.barriers.keys().copied().collect();
    let mut out = Vec::new();
    for (ri, room) in bp.rooms.iter().enumerate() {
        let (Some(motif), Some(&anchor)) = (it.motifs[ri], it.anchors.iter().find(|(_, l)| **l == room.loc).map(|(i, _)| i)) else { continue };
        let moves: Vec<Reach> = logic.moves(&room.loc).iter().map(|mv| Reach::new(d, mv.def())).collect();
        let got = flood(d, ri as i16, &[anchor], &moves, &gates);
        let lost = (0..d.ground.len()).filter(|&i| d.region[i] == ri as i16 && d.solid[i] == 0 && !gates.contains(&i) && !got.contains(&i)).count();
        if lost > 0 {
            out.push((ri, format!("{} in {} leaves {lost} tiles of floor out of reach", motif.name(), d.name)));
        }
    }
    let mut settled = d.clone();
    let keep = |i: usize| it.barriers.contains_key(&i) || it.anchors.contains_key(&i);
    settle_tiles(&mut settled, &keep, &|i| it.barriers.contains_key(&i), None);
    for issue in check_tiles(&settled) {
        let ri = settled.region[issue.y as usize * settled.w + issue.x as usize];
        if let Some(motif) = usize::try_from(ri).ok().and_then(|ri| it.motifs.get(ri).copied().flatten()) {
            out.push((ri as usize, format!("{} in {}: {} {}", motif.name(), d.name, issue.what, issue.lacks)));
        }
    }
    out
}

/// A puzzle room as built: what it takes to reach its treasure (an island chest) or all of its
/// floor from every way in (a split room). `None`: walking and free moves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Puzzle {
    pub dim: String,
    pub room: LocId,
    pub motif: MotifId,
    pub needs: Option<MoveId>,
}

/// What the audit found: every room's motif, every puzzle room's need, and the problems.
#[derive(Clone, Debug, Default)]
pub struct Audit {
    pub rooms: Vec<(LocId, MotifId)>,
    pub puzzles: Vec<Puzzle>,
    pub problems: Vec<String>,
}

fn room_motifs(n: &HNode, out: &mut HashMap<String, (LocId, MotifId)>) {
    if n.kind == HKind::Room {
        if let (Some(m), Some(loc)) = (n.meta.motif.as_deref().and_then(MotifId::from_name), n.locs.first()) {
            out.insert(n.id.clone(), (loc.clone(), m));
            out.insert(loc.clone(), (loc.clone(), m));
        }
    }
    for c in &n.children {
        room_motifs(c, out);
    }
}

/// The tiles of room `ri` the player gets to from `starts`, walking and by `moves`.
fn flood(d: &Dimension, ri: i16, starts: &[usize], moves: &[Reach], gates: &HashSet<usize>) -> HashSet<usize> {
    let mut seen: HashSet<usize> = starts.iter().copied().collect();
    let mut todo = starts.to_vec();
    while let Some(i) = todo.pop() {
        let walk = around(d.w, d.h, i).filter(|&j| d.region[j] == ri && d.solid[j] == 0 && !gates.contains(&j));
        let fly = moves.iter().flat_map(|r| r.landings(i, |j| gates.contains(&j)));
        for j in walk.collect::<Vec<_>>().into_iter().chain(fly) {
            if seen.insert(j) {
                todo.push(j);
            }
        }
    }
    seen
}

/// Audit every room of `w` that has a motif.
pub fn audit(w: &World) -> Audit {
    let mut motifs = HashMap::new();
    room_motifs(&w.tree, &mut motifs);
    let sure = Sure::of(&w.graph, &w.items);
    let mut out = Audit::default();
    for d in w.dims.iter().filter(|d| d.kind == DimKind::Interior) {
        let gates = gate_tiles(d);
        let moves = |pred: &dyn Fn(MoveId) -> bool| MOVES.iter().filter(|mv| pred(mv.id)).map(|mv| Reach::new(d, mv)).collect::<Vec<_>>();
        let flower_spot = MoveId::LaunchFlower.def().from;
        for (ri, region) in d.regions.iter().enumerate() {
            let Some((loc, motif)) = motifs.get(&region.id).cloned() else { continue };
            out.rooms.push((loc.clone(), motif));
            let ri = ri as i16;
            let tiles: Vec<usize> = (0..d.ground.len()).filter(|&i| d.region[i] == ri).collect();
            let floor: HashSet<usize> = tiles.iter().copied().filter(|&i| d.solid[i] == 0 && !gates.contains(&i)).collect();
            let at = |o: &pcore::types::MapObject| o.y as usize * d.w + o.x as usize;
            let starts: Vec<usize> = d.objects.iter().filter(|o| o.kind == ObjKind::Entrance && !holds(o, flower_spot) && floor.contains(&at(o))).map(at).collect();
            let usable = moves(&|mv| sure.usable(mv, &loc));
            let free = moves(&|mv| mv.def().needs.is_none());
            let walking: Vec<Reach> = Vec::new();
            let name = format!("{} in {} ({})", motif.name(), region.name, d.name);
            // what a gate shuts off (a sealed grotto's niche) is the logic's to open, not the motif's
            for &s in &starts {
                let got = flood(d, ri, &[s], &usable, &HashSet::new());
                if !floor.is_subset(&got) {
                    out.problems.push(format!("{name}: floor out of reach from a way in"));
                    break;
                }
            }
            let needs = |target: &dyn Fn(&HashSet<usize>) -> bool| -> Result<Option<MoveId>, String> {
                if starts.iter().all(|&s| target(&flood(d, ri, &[s], &walking, &gates))) {
                    return Err(format!("{name} needs no move"));
                }
                if starts.iter().all(|&s| target(&flood(d, ri, &[s], &free, &gates))) {
                    return Ok(None);
                }
                let item = MOVES.iter().filter(|mv| mv.needs.is_some()).find(|mv| {
                    let with = moves(&|m| m == mv.id || m.def().needs.is_none());
                    starts.iter().all(|&s| target(&flood(d, ri, &[s], &with, &gates)))
                });
                match item {
                    Some(mv) if sure.usable(mv.id, &loc) => Ok(Some(mv.id)),
                    Some(mv) => Err(format!("{name} needs the {} where the player may not carry it", mv.name)),
                    None => Err(format!("{name} cannot be crossed")),
                }
            };
            let verdict = match motif {
                MotifId::IslandChest => {
                    let chest = d.objects.iter().filter(|o| o.kind == ObjKind::Chest && d.region[at(o)] == ri).map(at).next();
                    let Some(chest) = chest else {
                        out.problems.push(format!("{name} holds no chest"));
                        continue;
                    };
                    needs(&|got: &HashSet<usize>| got.contains(&chest))
                }
                MotifId::SplitRoom => needs(&|got: &HashSet<usize>| floor.is_subset(got)),
                _ => continue,
            };
            match verdict {
                Ok(needs) => out.puzzles.push(Puzzle { dim: d.id.clone(), room: loc, motif, needs }),
                Err(e) => out.problems.push(e),
            }
        }
    }
    out
}
