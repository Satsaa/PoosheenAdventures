//! Cul-de-sacs on a tile map: the one-tile-wide passages that lead nowhere. The slots of the logic
//! graph ([`crate::slots`]) are whole rooms and regions; these are the dead ends a player meets
//! inside one, between walls, trees and cliffs. A reward placed in a region goes to the end of its
//! longest free one, and the slots suite counts the long ones left empty.
//!
//! A passage is found by peeling: a walkable tile with one walkable neighbour is a tip; take it
//! away and its neighbour may become one. What is left is the region's open ground and the ways
//! between what leads on (doors, gates, stairs), which are never peeled.

use pcore::types::{Dimension, MapObject, ObjKind};

/// A cul-de-sac at least this many tiles long is one a player notices (and walks to the end of).
pub const NOTABLE: u32 = 4;

/// One cul-de-sac: the tile it leaves the open ground from, its tiles and the tile at its far end.
#[derive(Clone, Debug, PartialEq)]
pub struct CulDeSac {
    /// the first peeled tile, beside ground that stays
    pub mouth: usize,
    /// the tile farthest in, from the mouth
    pub tip: usize,
    /// tiles from the mouth to the tip, both counted
    pub len: u32,
    /// every tile of it (a forked one has more than `len`), mouth first
    pub tiles: Vec<usize>,
}

/// Does this object lead somewhere (so a passage ending at it is no dead end)?
pub fn leads_on(o: &MapObject) -> bool {
    matches!(o.kind, ObjKind::Gate | ObjKind::Entrance | ObjKind::Ledge | ObjKind::Stairs | ObjKind::Start)
}

/// Does this object make a dead end worth the walk?
pub fn rewards(o: &MapObject) -> bool {
    matches!(o.kind, ObjKind::Chest | ObjKind::Source | ObjKind::Npc | ObjKind::Boss)
}

/// The tile an object stands on.
pub fn tile(dim: &Dimension, o: &MapObject) -> usize {
    o.y as usize * dim.w + o.x as usize
}

/// The cul-de-sacs of a `w`-wide map of `n` tiles: `open` says which tiles are walkable, `keep`
/// which lead on and are never peeled. In order of their mouths' tile index.
pub fn find(w: usize, n: usize, open: &dyn Fn(usize) -> bool, keep: &dyn Fn(usize) -> bool) -> Vec<CulDeSac> {
    let nbrs = |i: usize| {
        let x = i % w;
        [(x > 0).then(|| i - 1), (x + 1 < w).then(|| i + 1), i.checked_sub(w), (i + w < n).then_some(i + w)].into_iter().flatten().filter(|&j| open(j))
    };
    let mut deg: Vec<u8> = (0..n).map(|i| if open(i) { nbrs(i).count() as u8 } else { 0 }).collect();
    let mut gone = vec![false; n];
    // the neighbour each peeled tile hung from, and the longest way in behind it
    let mut via = vec![usize::MAX; n];
    let mut len = vec![1u32; n];
    let mut queue: Vec<usize> = (0..n).filter(|&i| open(i) && deg[i] == 1 && !keep(i)).collect();
    let mut k = 0;
    while k < queue.len() {
        let i = queue[k];
        k += 1;
        let Some(j) = nbrs(i).find(|&j| !gone[j]) else { continue };
        gone[i] = true;
        via[i] = j;
        len[j] = len[j].max(len[i] + 1);
        deg[j] -= 1;
        if deg[j] == 1 && !keep(j) {
            queue.push(j);
        }
    }
    // each peeled tile belongs to the passage whose mouth its chain of `via` reaches
    let mut root = vec![usize::MAX; n];
    let mut depth = vec![0u32; n];
    let mut out: Vec<CulDeSac> = Vec::new();
    let mut at: indexmap::IndexMap<usize, usize> = indexmap::IndexMap::new();
    // (peeled in reverse: a tile's `via` was peeled after it, or stays)
    for &i in queue.iter().rev() {
        if !gone[i] {
            continue;
        }
        let j = via[i];
        if gone[j] {
            root[i] = root[j];
            depth[i] = depth[j] + 1;
        } else {
            root[i] = i;
            depth[i] = 1;
        }
    }
    for i in 0..n {
        if !gone[i] || root[i] == usize::MAX {
            continue;
        }
        let r = root[i];
        let k = *at.entry(r).or_insert_with(|| {
            out.push(CulDeSac { mouth: r, tip: r, len: len[r], tiles: vec![] });
            out.len() - 1
        });
        let c = &mut out[k];
        c.tiles.push(i);
        if depth[i] > depth[c.tip] {
            c.tip = i;
        }
    }
    out.sort_by_key(|c| c.mouth);
    for c in &mut out {
        c.tiles.sort_by_key(|&i| (depth[i], i));
    }
    out
}

/// The cul-de-sacs of a finished dimension: its walkable zones, kept open where something leads on.
pub fn of_dim(dim: &Dimension) -> Vec<CulDeSac> {
    let n = dim.w * dim.h;
    let mut keep = vec![false; n];
    for o in dim.objects.iter().filter(|o| leads_on(o)) {
        let i = tile(dim, o);
        if i < n {
            keep[i] = true;
        }
    }
    find(dim.w, n, &|i| dim.solid[i] == 0 && dim.zone.get(i).is_some_and(|&z| z >= 0), &|i| keep[i])
}

/// A reward in this passage or beside its tip. Shared by the finished-map audit and scenery's
/// cleanup, so they agree about which branches are worth keeping.
pub fn has_reward(dim: &Dimension, c: &CulDeSac) -> bool {
    let (i, w) = (c.tip, dim.w);
    let near = [i, i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w];
    dim.objects.iter().filter(|o| rewards(o)).any(|o| {
        let at = tile(dim, o);
        at < dim.w * dim.h && (c.tiles.contains(&at) || near.contains(&at))
    })
}

/// The notable cul-de-sacs of a finished dimension with nothing in them (or beside their tip).
pub fn empty_notable(dim: &Dimension) -> Vec<CulDeSac> {
    of_dim(dim).into_iter().filter(|c| c.len >= NOTABLE && !has_reward(dim, c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// a map from rows: '.' walkable, '#' not, 'D' walkable and leading on
    fn run(rows: &[&str]) -> Vec<CulDeSac> {
        let w = rows[0].len();
        let t: Vec<u8> = rows.concat().into_bytes();
        find(w, t.len(), &|i| t[i] != b'#', &|i| t[i] == b'D')
    }

    #[test]
    fn a_passage_off_open_ground_is_found_with_its_length_and_tip() {
        let c = run(&["#######", "#...###", "#......", "#...###", "#######"]);
        assert_eq!(c.len(), 1);
        // the mouth beside the open 3x3, the tip at the map's edge
        assert_eq!((c[0].mouth, c[0].tip, c[0].len), (2 * 7 + 4, 2 * 7 + 6, 3));
        assert_eq!(c[0].tiles, vec![18, 19, 20]);
    }

    #[test]
    fn a_way_to_a_door_is_no_dead_end() {
        assert!(run(&["#######", "#...###", "#.....D", "#...###", "#######"]).is_empty());
    }

    #[test]
    fn a_forked_passage_is_one_cul_de_sac_measured_by_its_longer_arm() {
        let c = run(&["#########", "#...#####", "#.......#", "#...##.##", "######.##", "######.##"]);
        assert_eq!(c.len(), 1);
        // mouth (2,4), fork at (2,6): one arm east to (2,7), the longer south to (5,6)
        assert_eq!(c[0].len, 6);
        assert_eq!(c[0].tip, 5 * 9 + 6);
        assert_eq!(c[0].tiles.len(), 7);
    }

    #[test]
    fn open_ground_and_loops_have_none() {
        assert!(run(&["#####", "#...#", "#.#.#", "#...#", "#####"]).is_empty());
        assert!(run(&["....", "....", "...."]).is_empty());
    }
}
