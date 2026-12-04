//! Where a move of the registry (`content::moves`) can take the player from a tile. Play, zone
//! building and the route check all ask this one function, so the map and the logic agree.
use content::{tile, Move, MoveShape, Spot, TileIs};
use pcore::types::{Dimension, MapObject, ObjKind};
use std::collections::HashSet;

/// `o` is an anchor of this spot.
pub fn holds(o: &MapObject, spot: Spot) -> bool {
    match spot {
        Spot::Floor => false,
        Spot::Anchor(style) => o.kind == ObjKind::Entrance && o.style.as_deref() == Some(style.name()),
    }
}

fn tile_of(dim: &Dimension, o: &MapObject) -> usize {
    o.y as usize * dim.w + o.x as usize
}

/// The tiles of the anchors of `spot` on the map, in object order.
pub fn anchors(dim: &Dimension, spot: Spot) -> Vec<usize> {
    dim.objects.iter().filter(|o| holds(o, spot)).map(|o| tile_of(dim, o)).collect()
}

/// A move can stand on it: open ground that is neither liquid nor a gap.
fn standable(dim: &Dimension, i: usize) -> bool {
    dim.solid[i] == 0 && !matches!(tile(dim.ground[i]).is, TileIs::Liquid | TileIs::Gap)
}

/// One move on one map: the anchors it may start from and land on, looked up once.
pub struct Reach<'a> {
    dim: &'a Dimension,
    pub mv: &'static Move,
    starts: Option<HashSet<usize>>,
    ends: Option<HashSet<usize>>,
}

impl<'a> Reach<'a> {
    pub fn new(dim: &'a Dimension, mv: &'static Move) -> Self {
        let set = |spot: Spot| (spot != Spot::Floor).then(|| anchors(dim, spot).into_iter().collect());
        Reach { dim, mv, starts: set(mv.from), ends: set(mv.lands) }
    }

    /// The map has somewhere this move could land.
    pub fn possible(&self) -> bool {
        self.ends.as_ref().is_none_or(|e| !e.is_empty()) && self.starts.as_ref().is_none_or(|s| !s.is_empty())
    }

    /// It starts on an anchor rather than anywhere on foot.
    pub fn starts_on_anchor(&self) -> bool {
        self.starts.is_some()
    }

    /// Every tile it could start from, in tile order: its anchors, or the floor within its range
    /// of somewhere it could land.
    pub fn origins(&self) -> Vec<usize> {
        let d = self.dim;
        if let Some(starts) = &self.starts {
            let mut v: Vec<_> = starts.iter().copied().collect();
            v.sort_unstable();
            return v;
        }
        let r = self.mv.shape.range() as usize;
        let near = |i: usize| {
            self.ends.as_ref().is_none_or(|ends| ends.iter().any(|&e| (e % d.w).abs_diff(i % d.w) <= r && (e / d.w).abs_diff(i / d.w) <= r))
        };
        (0..d.ground.len()).filter(|&i| standable(d, i) && near(i)).collect()
    }

    /// The tiles it can land on from `from`: in its shape, on a clear line, never through a
    /// `blocked` tile. Ascending for rays; row by row for a disc.
    pub fn landings(&self, from: usize, blocked: impl Fn(usize) -> bool) -> Vec<usize> {
        let (dim, mv) = (self.dim, self.mv);
        let (x, y) = ((from % dim.w) as i32, (from / dim.w) as i32);
        let at = |x: i32, y: i32| y as usize * dim.w + x as usize;
        let region = dim.region[from];
        let clear = |i: usize| {
            dim.region[i] == region
                && !blocked(i)
                && (dim.solid[i] == 0 && dim.elev[i].abs_diff(dim.elev[from]) <= mv.step
                    || mv.over.contains(&tile(dim.ground[i]).is) && dim.elev[i] <= dim.elev[from])
        };
        let lands = |i: usize| standable(dim, i) && clear(i) && self.ends.as_ref().is_none_or(|e| e.contains(&i));
        let mut out = Vec::new();
        if region < 0 || !standable(dim, from) || !clear(from) || self.starts.as_ref().is_some_and(|s| !s.contains(&from)) {
            return out;
        }
        // Supercover from centre to centre. At an exact corner both side cells must be clear.
        let line = |dx: i32, dy: i32| {
            let (ax, ay) = (dx.abs(), dy.abs());
            let (mut ix, mut iy) = (0, 0);
            while ix < ax || iy < ay {
                let (cx, cy) = (x + ix * dx.signum(), y + iy * dy.signum());
                let (tx, ty) = ((2 * ix + 1) * ay, (2 * iy + 1) * ax);
                if tx == ty && (!clear(at(cx + dx.signum(), cy)) || !clear(at(cx, cy + dy.signum()))) {
                    return false;
                }
                if tx <= ty {
                    ix += 1;
                }
                if tx >= ty {
                    iy += 1;
                }
                if !clear(at(x + ix * dx.signum(), y + iy * dy.signum())) {
                    return false;
                }
            }
            true
        };
        let inside = |nx: i32, ny: i32| nx >= 0 && ny >= 0 && nx < dim.w as i32 && ny < dim.h as i32;
        match mv.shape {
            MoveShape::Disc(range) => {
                for ny in (y - range).max(0)..=(y + range).min(dim.h as i32 - 1) {
                    for nx in (x - range).max(0)..=(x + range).min(dim.w as i32 - 1) {
                        let (dx, dy) = (nx - x, ny - y);
                        let d2 = dx * dx + dy * dy;
                        if d2 != 0 && d2 <= range * range && lands(at(nx, ny)) && line(dx, dy) {
                            out.push(at(nx, ny));
                        }
                    }
                }
            }
            MoveShape::Rays { range, cardinal } => {
                const DIRS: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
                let anchored = self.ends.is_some();
                for &(sx, sy) in &DIRS[..if cardinal { 4 } else { 8 }] {
                    for k in 1..=range {
                        let (nx, ny) = (x + k * sx, y + k * sy);
                        if !inside(nx, ny) || !line(k * sx, k * sy) {
                            break;
                        }
                        if lands(at(nx, ny)) {
                            out.push(at(nx, ny));
                            if anchored {
                                break;
                            }
                        }
                    }
                }
                out.sort_unstable();
            }
        }
        out
    }
}

/// The tiles `mv` can land on from `from`, never through a `blocked` tile.
pub fn reach(dim: &Dimension, mv: &'static Move, from: usize, blocked: impl Fn(usize) -> bool) -> Vec<usize> {
    Reach::new(dim, mv).landings(from, blocked)
}

/// The gate tiles of a finished map: what play treats as blocked (the generator's own barriers).
pub fn gate_tiles(dim: &Dimension) -> HashSet<usize> {
    let objects = dim.objects.iter().filter(|o| o.kind == ObjKind::Gate).map(|o| tile_of(dim, o));
    dim.gate_tiles.iter().flatten().copied().chain(objects).collect()
}

/// Where `mv` takes the player from tile `(x, y)` of a finished map in play: geometry, stopped
/// only by gates (the logic agrees, see `move_logic`).
pub fn play_reach(dim: &Dimension, mv: &'static Move, from: (f64, f64)) -> Vec<usize> {
    if from.0 < 0.0 || from.1 < 0.0 || from.0 >= dim.w as f64 || from.1 >= dim.h as f64 {
        return Vec::new();
    }
    let gates = gate_tiles(dim);
    reach(dim, mv, from.1 as usize * dim.w + from.0 as usize, |j| gates.contains(&j))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile_util::{map_obj, new_dim};
    use content::{MoveId, PlaceStyle, T};
    use pcore::types::DimKind;

    fn open(w: usize, h: usize) -> Dimension {
        let mut d = new_dim("aim", "aim", DimKind::Interior, w, h, w, h, None);
        d.region.fill(0);
        d.zone.fill(0);
        d.ground.fill(T::STONE);
        d.solid.fill(0);
        d
    }

    fn flower(d: &mut Dimension, x: usize, y: usize) {
        let mut o = map_obj(format!("flower.{x}.{y}"), ObjKind::Entrance, x, y, "Launch flower");
        o.style = Some(PlaceStyle::LaunchFlower.name().into());
        d.objects.push(o);
    }

    #[test]
    fn disc_respects_corners_water_and_the_full_gate_footprint() {
        let mut d = open(7, 5);
        let at = |x: usize, y: usize| 7 * y + x;
        let start = at(1, 1);
        flower(&mut d, 1, 1);
        let water = at(2, 1);
        d.ground[water] = T::WATER;
        d.solid[water] = 1;
        let mv = MoveId::LaunchFlower.def();
        let open = reach(&d, mv, start, |_| false);
        assert!(open.contains(&at(5, 1)) && open.contains(&at(3, 3)));
        assert!(!open.contains(&water) && !open.contains(&at(6, 1)));
        // The marked center is on the other row of a two-tile flooded gate.
        let footprint = [at(2, 0), water];
        let gate = reach(&d, mv, start, |i| footprint.contains(&i));
        assert!(!gate.contains(&at(5, 1)) && !gate.contains(&at(2, 2)));
        assert!(gate.contains(&at(1, 3)));
        // a launch starts only inside a flower
        assert!(reach(&d, mv, at(1, 3), |_| false).is_empty());
        d.ground[water] = T::CHASM;
        let targets = reach(&d, mv, start, |_| false);
        assert!(targets.contains(&at(5, 1)) && !targets.contains(&water));
        assert!(reach(&d, mv, water, |_| false).is_empty());
    }

    #[test]
    fn disc_climbs_one_level_and_passes_over_lower_gaps_only() {
        let mut d = open(7, 1);
        flower(&mut d, 0, 0);
        let mv = MoveId::LaunchFlower.def();
        d.elev[2] = 2;
        assert_eq!(reach(&d, mv, 0, |_| false), [1]);
        d.elev[2] = 1;
        assert_eq!(reach(&d, mv, 0, |_| false), [1, 2, 3, 4]);
        d.ground[2] = T::CHASM;
        d.solid[2] = 1;
        assert_eq!(reach(&d, mv, 0, |_| false), [1]);
        d.elev[2] = 0;
        assert_eq!(reach(&d, mv, 0, |_| false), [1, 3, 4]);
    }

    #[test]
    fn cardinal_rays_reach_only_straight_lines_and_stop_at_the_first_anchor() {
        let mut d = open(11, 11);
        let at = |x: usize, y: usize| 11 * y + x;
        let mv = MoveId::Hookshot.def();
        // over a chasm, straight east, within range; a diagonal flower is never reached
        for x in 6..9 {
            d.ground[at(x, 5)] = T::CHASM;
            d.solid[at(x, 5)] = 1;
        }
        flower(&mut d, 9, 5);
        flower(&mut d, 7, 7);
        flower(&mut d, 5, 9);
        flower(&mut d, 5, 10);
        assert_eq!(reach(&d, mv, at(5, 5), |_| false), [at(9, 5), at(5, 9)], "the first flower down the column");
        // range 5: one tile further is out of reach
        assert_eq!(reach(&d, mv, at(4, 5), |_| false), [at(9, 5)]);
        assert!(reach(&d, mv, at(3, 5), |_| false).is_empty());
        // a wall or a gate on the line stops it
        d.solid[at(5, 7)] = 1;
        d.ground[at(5, 7)] = T::WALL;
        assert_eq!(reach(&d, mv, at(5, 5), |i| i == at(6, 5)), Vec::<usize>::new());
        // it starts on foot, never from a gap
        assert!(reach(&d, mv, at(7, 5), |_| false).is_empty());
    }

    #[test]
    fn diagonal_rays_follow_the_corner_rule() {
        let mut d = open(6, 6);
        flower(&mut d, 3, 3);
        let mv: &'static Move = Box::leak(Box::new(Move { shape: MoveShape::Rays { range: 4, cardinal: false }, ..*MoveId::Hookshot.def() }));
        assert_eq!(reach(&d, mv, 0, |_| false), [21]);
        d.solid[1] = 1;
        d.ground[1] = T::WALL;
        assert!(reach(&d, mv, 0, |_| false).is_empty(), "a diagonal squeezes past no corner");
    }

    #[test]
    fn origins_are_anchors_or_floor_near_a_landing() {
        let mut d = open(20, 3);
        flower(&mut d, 2, 1);
        let flowers = Reach::new(&d, MoveId::LaunchFlower.def());
        assert_eq!(flowers.origins(), [22]);
        let hook = Reach::new(&d, MoveId::Hookshot.def());
        assert!(hook.possible());
        assert_eq!(hook.origins().len(), 3 * 8);
        d.objects.clear();
        assert!(!Reach::new(&d, MoveId::Hookshot.def()).possible());
    }
}
