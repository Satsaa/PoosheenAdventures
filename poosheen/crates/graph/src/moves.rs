//! Where a move can end.
//!
//! One function for planning, puzzles and play: [`reach`] gives every landing of a [`Move`] over real
//! ground, by the triangle. Bearings are not sampled. What a ray crosses can only change where it passes a
//! corner of a triangle or where the ring cuts a side, so between two such bearings one ray speaks for all.

use content::{Content, Move, Reach, Ref, Thing};
use core_::{Area, Cell, Dir8, Form, Point, Tri};
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::TAU;

/// Ground to move over.
pub trait Ground {
    /// `None` beyond the edge.
    fn cell(&self, p: Point, t: Tri) -> Option<Cell>;
    /// Whether something solid stands on the tile, so that nobody can land there.
    fn blocked(&self, p: Point) -> bool;
    fn swimmable(&self, c: Cell) -> bool;
    /// Whether a thing a move can hold on to (its `to`) is on the tile.
    fn holds(&self, p: Point, m: &Move) -> bool;
}

/// An area with its things.
pub struct Land<'a> {
    pub area: &'a Area,
    pub content: &'a Content,
    things: BTreeMap<Point, Vec<Ref<Thing>>>,
}

impl<'a> Land<'a> {
    pub fn new(area: &'a Area, content: &'a Content) -> Self {
        let mut things: BTreeMap<Point, Vec<Ref<Thing>>> = BTreeMap::new();
        // Numbers behind the things are of creatures. They move, and so neither shut nor carry anything.
        let still = |p: &&core_::Placed| usize::from(p.thing) < content.things.len();
        for p in area.things.iter().filter(still) {
            for y in 0..i32::from(p.span.1) {
                for x in 0..i32::from(p.span.0) {
                    let at = Point::new(p.at.x + x, p.at.y + y);
                    things.entry(at).or_default().push(Ref::new(p.thing));
                }
            }
        }
        Self {
            area,
            content,
            things,
        }
    }

    fn at(&self, p: Point) -> impl Iterator<Item = &Thing> {
        let refs = self.things.get(&p).map_or(&[][..], Vec::as_slice);
        refs.iter().map(|r| &self.content.things[*r])
    }
}

impl Ground for Land<'_> {
    fn cell(&self, p: Point, t: Tri) -> Option<Cell> {
        let cell = self.area.cell(p, t)?;
        // What shuts a way shuts it for those who fly, too.
        let shut = self.at(p).any(|t| {
            let opens = |m: &content::Mechanism| m.does.contains(&content::Effect::Opens);
            t.solid && (t.gate.is_some() || t.mechanism.as_ref().is_some_and(opens))
        });
        Some(if shut {
            Cell {
                form: Form::Wall {
                    face: Dir8::S,
                    row: 0,
                },
                ..cell
            }
        } else {
            cell
        })
    }
    fn blocked(&self, p: Point) -> bool {
        self.at(p).any(|t| t.solid)
    }
    fn swimmable(&self, c: Cell) -> bool {
        matches!(c.form, Form::Liquid { .. })
            && usize::from(c.material) < self.content.materials.len()
            && self.content.materials[Ref::new(c.material)]
                .liquid
                .is_some_and(|l| l.swimmable)
    }
    fn holds(&self, p: Point, m: &Move) -> bool {
        self.at(p)
            .any(|t| m.to.iter().any(|w| t.tags.iter().any(|x| x.0 == w.0)))
    }
}

/// Where somebody stands: a point on the map in tiles, and the tier.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stand {
    pub x: f32,
    pub y: f32,
    pub level: i8,
}

impl Stand {
    /// In the middle of a tile.
    pub const fn on(p: Point, level: i8) -> Self {
        Self {
            x: p.x as f32 + 0.5,
            y: p.y as f32 + 0.5,
            level,
        }
    }
    pub fn tile(self) -> (Point, Tri) {
        tile(self.x, self.y)
    }
}

fn tile(x: f32, y: f32) -> (Point, Tri) {
    let (fx, fy) = (libm::floorf(x), libm::floorf(y));
    (Point::new(fx as i32, fy as i32), Tri::at(x - fx, y - fy))
}

/// A triangle of floor a move can end on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Landing {
    pub at: Point,
    pub tri: Tri,
    pub level: i8,
    /// A bearing that gets there and how far to go: clockwise from east (y is down), in radians and tiles.
    /// For a swim, straight there as the crow flies.
    pub bearing: f32,
    pub distance: f32,
    /// How much of the full turn around leads there. A small share is a hard aim.
    pub share: f32,
}

/// Every landing of a move from a stand, once per triangle, in map order.
pub fn reach(ground: &impl Ground, m: &Move, from: Stand) -> Vec<Landing> {
    let mut found: BTreeMap<(i32, i32, Tri), Landing> = BTreeMap::new();
    let mut add = |l: Landing| {
        found
            .entry((l.at.y, l.at.x, l.tri))
            .and_modify(|o| o.share += l.share)
            .or_insert(l);
    };
    match m.reach {
        Reach::Swim => swim(ground, m, from, &mut add),
        Reach::Cross(range) => {
            for d in Dir8::CARDINAL {
                cross(ground, m, from, d, range, &mut add);
            }
        }
        Reach::Ring(range) | Reach::Disc(range) => {
            let ring = matches!(m.reach, Reach::Ring(_));
            for climbed in 0..=m.climbs {
                let range = range * libm::powf(m.climb_range, f32::from(climbed));
                let top = from.level + climbed as i8;
                for (bearing, share) in bearings(ground, m, from, range, ring, top) {
                    ray(ground, m, from, bearing, range, top, |p, t, c, at| {
                        // Lower ground is reached at full range, higher only on the flight that climbs so far.
                        let level = if climbed == 0 {
                            c.level <= top
                        } else {
                            c.level == top
                        };
                        let here = !ring || at.0 <= range && range < at.1;
                        let holds = m.to.is_empty() || ground.holds(p, m);
                        if level && here && holds && c.form == Form::Floor && !ground.blocked(p) {
                            let distance = if ring {
                                range
                            } else {
                                (at.0 + at.1.min(range)) / 2.0
                            };
                            add(Landing {
                                at: p,
                                tri: t,
                                level: c.level,
                                bearing,
                                distance,
                                share,
                            });
                        }
                    });
                }
            }
        }
    }
    let own = from.tile();
    found
        .into_values()
        .filter(|l| (l.at, l.tri) != own)
        .collect()
}

/// Middles of the arcs between all bearings at which anything can change, with their share of the turn.
///
/// Where a ring ends only depends on the ring itself and on what may stop the flight before, so of all
/// the corners within it only those of such cells matter.
fn bearings(
    ground: &impl Ground,
    m: &Move,
    from: Stand,
    range: f32,
    ring: bool,
    top: i8,
) -> Vec<(f32, f32)> {
    let hinders = |p: Point| {
        Tri::ALL
            .iter()
            .any(|t| ground.cell(p, *t).is_none_or(|c| stops(m, c, top)))
    };
    let mut turns: Vec<f32> = Vec::new();
    let r = libm::ceilf(range) as i32 + 1;
    let (cx, cy) = (libm::floorf(from.x) as i32, libm::floorf(from.y) as i32);
    let mut turn = |dx: f32, dy: f32| {
        let a = libm::atan2f(dy, dx);
        turns.push(if a < 0.0 { a + TAU } else { a });
    };
    // Corners and middles of tiles.
    for y in cy - r..=cy + r {
        for x in cx - r..=cx + r {
            for half in [0.0, 0.5] {
                let (dx, dy) = (x as f32 + half - from.x, y as f32 + half - from.y);
                let d = dx * dx + dy * dy;
                let near = d > 1e-6 && d <= (range + 1e-3) * (range + 1e-3);
                let matters = |half: f32| {
                    if half > 0.0 {
                        return hinders(Point::new(x, y));
                    }
                    [(0, 0), (-1, 0), (0, -1), (-1, -1)]
                        .iter()
                        .any(|(i, j)| hinders(Point::new(x + i, y + j)))
                };
                if near && (!ring || matters(half)) {
                    turn(dx, dy);
                }
            }
        }
    }
    // Where the ring cuts the lines all sides lie on: x = i, y = i, x + y = i, x - y = i.
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    for (nx, ny) in [
        (1.0, 0.0),
        (0.0, 1.0),
        (diagonal, diagonal),
        (diagonal, -diagonal),
    ] {
        let scale = if ny == 0.0 || nx == 0.0 {
            1.0
        } else {
            diagonal
        };
        let mid = from.x * nx + from.y * ny;
        let (lo, hi) = ((mid - range) / scale, (mid + range) / scale);
        for i in libm::ceilf(lo) as i32..=libm::floorf(hi) as i32 {
            let d = i as f32 * scale - mid;
            let along = libm::sqrtf((range * range - d * d).max(0.0));
            for s in [-along, along] {
                turn(nx * d - ny * s, ny * d + nx * s);
            }
        }
    }
    turns.sort_unstable_by(f32::total_cmp);
    turns.dedup_by(|a, b| *a - *b < 1e-5);
    let n = turns.len();
    (0..n)
        .map(|i| {
            let next = if i + 1 < n {
                turns[i + 1]
            } else {
                turns[0] + TAU
            };
            let mid = (turns[i] + next) / 2.0;
            (
                if mid >= TAU { mid - TAU } else { mid },
                (next - turns[i]) / TAU,
            )
        })
        .collect()
}

/// Whether a flight at a tier is stopped by a cell.
fn stops(m: &Move, c: Cell, top: i8) -> bool {
    match c.form {
        Form::Void | Form::Liquid { .. } => !m.flies || c.level > top && c.form != Form::Void,
        Form::Floor => c.level > top || !m.flies && c.level < top - m.climbs as i8,
        // From its own level up to the next.
        Form::Wall { .. } | Form::Fall { .. } => c.level >= top,
    }
}

/// Follows a bearing through every triangle until something stops it or the range ends.
fn ray(
    ground: &impl Ground,
    m: &Move,
    from: Stand,
    bearing: f32,
    range: f32,
    top: i8,
    mut visit: impl FnMut(Point, Tri, Cell, (f32, f32)),
) {
    let (dx, dy) = (libm::cosf(bearing), libm::sinf(bearing));
    // Distances at which the ray crosses the next line of each family.
    let families = [
        (from.x, dx),
        (from.y, dy),
        (from.x + from.y, dx + dy),
        (from.x - from.y, dx - dy),
    ];
    let mut next = families.map(|(at, v)| {
        if v.abs() < 1e-6 {
            (f32::INFINITY, f32::INFINITY)
        } else {
            let edge = if v > 0.0 {
                libm::floorf(at) + 1.0
            } else {
                libm::ceilf(at) - 1.0
            };
            ((edge - at) / v, 1.0 / v.abs())
        }
    });
    let mut at = 0.0;
    while at < range {
        let k = (0..4).fold(0, |b, i| if next[i].0 < next[b].0 { i } else { b });
        let end = next[k].0;
        next[k].0 += next[k].1;
        if end - at < 1e-5 {
            continue;
        }
        let mid = (at + end) / 2.0;
        let (p, t) = tile(from.x + dx * mid, from.y + dy * mid);
        let Some(c) = ground.cell(p, t) else { return };
        if stops(m, c, top) {
            return;
        }
        visit(p, t, c, (at, end));
        at = end;
    }
}

/// Straight along a row or column of tiles. With something to hold on to, it ends just before that.
fn cross(
    ground: &impl Ground,
    m: &Move,
    from: Stand,
    d: Dir8,
    range: f32,
    add: &mut impl FnMut(Landing),
) {
    let (home, _) = from.tile();
    let top = from.level + m.climbs as i8;
    let (dx, dy) = d.delta();
    let bearing = libm::atan2f(dy as f32, dx as f32);
    let enter = Tri::ALL[(d as usize / 2 + 2) % 4];
    let leave = Tri::ALL[d as usize / 2];
    let mut last: Option<Landing> = None;
    let mut p = home;
    for i in 0..=libm::floorf(range) as i32 {
        if i > 0 {
            p = p.step(d);
            if !m.to.is_empty() && ground.holds(p, m) {
                last.into_iter().for_each(&mut *add);
                return;
            }
            if ground.blocked(p) {
                return;
            }
        }
        for t in &[enter, leave][usize::from(i == 0)..] {
            let Some(c) = ground.cell(p, *t) else { return };
            let climbs = !m.flies && matches!(c.form, Form::Wall { .. }) && c.level < top;
            if stops(m, c, top) && !climbs {
                return;
            }
            if i > 0 {
                let up = c.level - from.level;
                let far = range * libm::powf(m.climb_range, f32::from(up.max(0)));
                last = (c.form == Form::Floor && i as f32 <= far).then_some(Landing {
                    at: p,
                    tri: *t,
                    level: c.level,
                    bearing,
                    distance: i as f32,
                    share: 0.25,
                });
                if m.to.is_empty()
                    && let Some(l) = last
                {
                    add(l);
                }
            }
        }
    }
}

fn swim(ground: &impl Ground, m: &Move, from: Stand, add: &mut impl FnMut(Landing)) {
    let (p, t) = from.tile();
    let mut seen = BTreeSet::from([(p, t)]);
    let mut open = vec![(p, t)];
    // Across the floor of the own tile first, to all water it touches.
    let wet = |c: Cell| ground.swimmable(c) && c.level == from.level;
    while let Some((p, t)) = open.pop() {
        for (q, u) in t.neighbours(p) {
            let Some(c) = ground.cell(q, u) else { continue };
            if !seen.contains(&(q, u)) && (wet(c) || q == from.tile().0 && c.form == Form::Floor) {
                seen.insert((q, u));
                open.push((q, u));
            } else if c.form == Form::Floor
                && c.level <= from.level + m.climbs as i8
                && ground.cell(p, t).is_some_and(wet)
                && !ground.blocked(q)
            {
                let (x, y) = (q.x as f32 + 0.5 - from.x, q.y as f32 + 0.5 - from.y);
                add(Landing {
                    at: q,
                    tri: u,
                    level: c.level,
                    bearing: libm::atan2f(y, x),
                    distance: libm::sqrtf(x * x + y * y),
                    share: 0.0,
                });
            }
        }
    }
}

/// All floor walked to from a triangle, at its level, around what is solid.
pub fn walk(ground: &impl Ground, from: (Point, Tri)) -> BTreeSet<(Point, Tri)> {
    let floor = |p, t| ground.cell(p, t).filter(|c| c.form == Form::Floor);
    let Some(start) = floor(from.0, from.1) else {
        return BTreeSet::new();
    };
    let mut seen = BTreeSet::from([from]);
    let mut open = vec![from];
    while let Some((p, t)) = open.pop() {
        for (q, u) in t.neighbours(p) {
            if floor(q, u).is_some_and(|c| c.level == start.level)
                && !ground.blocked(q)
                && seen.insert((q, u))
            {
                open.push((q, u));
            }
        }
    }
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::{AreaKind, Placed, Rng, Tile};

    /// `.` floor, `#` wall (level 0), `~` water, space void, `1` and `2` floor that much higher, `/` floor
    /// in its lower right half, `h` a post on floor.
    fn area(rows: &[&str], content: &Content) -> Area {
        let mut a = Area::new(
            "t",
            AreaKind::Built,
            rows[0].len() as i32,
            rows.len() as i32,
        );
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                let cell = |form, level| Cell {
                    form,
                    level,
                    material: 0,
                };
                let floor = cell(Form::Floor, 0);
                let wall = Form::Wall {
                    face: Dir8::S,
                    row: 0,
                };
                let p = Point::new(x as i32, y as i32);
                let mut t = Tile::all(match c {
                    ' ' => Cell::default(),
                    '#' => cell(wall, 0),
                    '~' => cell(Form::Liquid { depth: 1 }, 0),
                    '1' => cell(Form::Floor, 1),
                    '2' => cell(Form::Floor, 2),
                    _ => floor,
                });
                if c == '/' {
                    t.cells[Tri::N as usize] = Cell::default();
                    t.cells[Tri::W as usize] = Cell::default();
                }
                if c == 'h' {
                    a.things.push(Placed {
                        thing: content.things.find("hook-post").unwrap().index,
                        at: p,
                        level: 0,
                        facing: Dir8::S,
                        span: (1, 1),
                        seed: 0,
                        role: None,
                    });
                }
                *a.tile_mut(p).unwrap() = t;
            }
        }
        a
    }

    struct Wet<'a>(Land<'a>);
    impl Ground for Wet<'_> {
        fn cell(&self, p: Point, t: Tri) -> Option<Cell> {
            self.0.cell(p, t)
        }
        fn blocked(&self, p: Point) -> bool {
            self.0.blocked(p)
        }
        fn swimmable(&self, c: Cell) -> bool {
            matches!(c.form, Form::Liquid { .. })
        }
        fn holds(&self, p: Point, m: &Move) -> bool {
            self.0.holds(p, m)
        }
    }

    fn named<'c>(c: &'c Content, m: &str) -> &'c Move {
        &c.moves[c.moves.find(m).unwrap()]
    }

    fn tiles(l: &[Landing]) -> BTreeSet<(i32, i32)> {
        l.iter().map(|l| (l.at.x, l.at.y)).collect()
    }

    #[test]
    fn a_launch_lands_at_its_exact_distance_in_every_bearing() {
        let c = Content::embedded().unwrap();
        let a = area(&["..............."; 15], &c);
        let land = Land::new(&a, &c);
        let from = Stand::on(Point::new(7, 7), 0);
        let l = reach(&land, named(&c, "launch"), from);
        // Exactly the triangles the ring passes, found here by brute force.
        let mut ring = BTreeMap::new();
        for i in 0..200_000 {
            let b = i as f32 / 200_000.0 * TAU;
            *ring
                .entry(tile(
                    from.x + 5.0 * libm::cosf(b),
                    from.y + 5.0 * libm::sinf(b),
                ))
                .or_insert(0) += 1;
        }
        // One bearing alone is the ring touching the tip of a triangle.
        let ring: BTreeSet<_> = ring.into_iter().filter(|r| r.1 > 3).map(|r| r.0).collect();
        let got: BTreeSet<_> = l.iter().map(|l| (l.at, l.tri)).collect();
        let missed: Vec<_> = ring.difference(&got).collect();
        assert!(missed.is_empty(), "{missed:?}");
        assert!((l.iter().map(|l| l.share).sum::<f32>() - 1.0).abs() < 1e-3);
        for l in &l {
            assert_eq!(l.distance, 5.0);
            let end = tile(
                from.x + 5.0 * libm::cosf(l.bearing),
                from.y + 5.0 * libm::sinf(l.bearing),
            );
            assert_eq!(end, (l.at, l.tri));
        }
    }

    #[test]
    fn flight_agrees_with_sampling_on_random_ground() {
        let c = Content::embedded().unwrap();
        let m = named(&c, "launch");
        for seed in 0..25 {
            let mut r = Rng::new(seed);
            let rows: Vec<String> = (0..13)
                .map(|_| (0..13).map(|_| b"....  ~#/"[r.below(9)] as char).collect())
                .collect();
            let mut rows: Vec<&str> = rows.iter().map(String::as_str).collect();
            rows[6] = "......./.....";
            let a = area(&rows, &c);
            let land = Land::new(&a, &c);
            let from = Stand::on(Point::new(6, 6), 0);
            let got: BTreeSet<_> = reach(&land, m, from)
                .iter()
                .map(|l| (l.at, l.tri))
                .collect();
            let mut sampled = BTreeMap::new();
            'ray: for i in 0..20_000 {
                let b = i as f32 / 20_000.0 * TAU + 1e-5;
                let at = |d: f32| tile(from.x + d * libm::cosf(b), from.y + d * libm::sinf(b));
                for k in 0..500 {
                    let (p, t) = at(k as f32 / 100.0);
                    if land
                        .cell(p, t)
                        .is_none_or(|c| matches!(c.form, Form::Wall { .. }))
                    {
                        continue 'ray;
                    }
                }
                let (p, t) = at(5.0);
                if land.cell(p, t).unwrap().form == Form::Floor {
                    *sampled.entry((p, t)).or_insert(0) += 1;
                }
            }
            // Steps of a hundredth slip past the very tip of a wall, so a few bearings alone prove nothing.
            for (at, n) in &sampled {
                assert!(
                    *n < 20 || got.contains(at),
                    "seed {seed}: missed {at:?}, seen {n} times"
                );
            }
            for at in &got {
                assert!(sampled.contains_key(at), "seed {seed}: {at:?} is not there");
            }
        }
    }

    #[test]
    fn launches_climb_at_reduced_range() {
        let c = Content::embedded().unwrap();
        let a = area(
            &[
                "111111111",
                "111111111",
                "#########",
                ".........",
                ".........",
                ".........",
            ],
            &c,
        );
        let land = Land::new(&a, &c);
        // Half of five reaches a tile and a half past the wall from beside it, and nothing from further off.
        let up = |y| {
            let l = reach(&land, named(&c, "launch"), Stand::on(Point::new(4, y), 0));
            l.iter().filter(|l| l.level == 1).count()
        };
        assert!(up(3) > 0);
        assert_eq!(up(5), 0);
        let a = area(
            &[
                "222222222",
                "222222222",
                "222222222",
                "222222222",
                "#########",
                ".........",
            ],
            &c,
        );
        let land = Land::new(&a, &c);
        let two = |m| {
            reach(&land, named(&c, m), Stand::on(Point::new(4, 5), 0))
                .iter()
                .any(|l| l.level == 2)
        };
        assert!(!two("launch") && two("turbo-launch"));
    }

    #[test]
    fn a_hook_flies_over_nothing_to_its_post_and_not_through_walls() {
        let c = Content::embedded().unwrap();
        let hook = named(&c, "hook");
        let go = |row: &str| {
            let a = area(&[row], &c);
            tiles(&reach(
                &Land::new(&a, &c),
                hook,
                Stand::on(Point::new(0, 0), 0),
            ))
        };
        assert_eq!(go(".   .h"), BTreeSet::from([(4, 0)]));
        assert!(go(". # .h").is_empty());
        assert!(go(".    h").is_empty(), "nowhere to stand before it");
        assert!(go(".       .h").is_empty(), "too far");
        assert!(go(".  ...").is_empty(), "nothing to hold on to");
    }

    #[test]
    fn swimming_gets_to_every_shore_of_calm_water() {
        let c = Content::embedded().unwrap();
        let a = area(&[".~~.#.", ".~~~~.", "...  ."], &c);
        let l = tiles(&reach(
            &Wet(Land::new(&a, &c)),
            named(&c, "swim"),
            Stand::on(Point::new(0, 0), 0),
        ));
        assert!(l.contains(&(3, 0)) && l.contains(&(5, 1)));
        assert!(!l.contains(&(5, 2)));
    }

    #[test]
    fn walking_minds_diagonals() {
        let c = Content::embedded().unwrap();
        // The cut tile is floor to the south and east only.
        let a = area(&[". .", "./.", "..."], &c);
        let w = walk(&Land::new(&a, &c), (Point::new(1, 1), Tri::E));
        assert!(w.contains(&(Point::new(2, 1), Tri::W)));
        assert!(!w.contains(&(Point::new(1, 1), Tri::N)));
        let a = area(&["   ", "./ ", "   "], &c);
        let w = walk(&Land::new(&a, &c), (Point::new(0, 1), Tri::E));
        assert!(
            !w.contains(&(Point::new(1, 1), Tri::E)),
            "its west side is cut off"
        );
    }
}
