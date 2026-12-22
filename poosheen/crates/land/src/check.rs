//! Holds a surface against the terrain rules of the design. Written from those rules and knowing only
//! the map format, so it is of use for any surface, however it was made.
//!
//! Everything is read off the triangles. Around a tile corner lie eight of them; a shape's outline
//! turns 45° at most where three, four or five in a row belong to it.

use core_::{Area, AreaKind, Cell, Dir8, Form, Point, Tri};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Hash)]
pub enum Rule {
    /// An edge of ground, wall or water turns by more than 45°, touches itself or ends inside a tile.
    Turn,
    /// Toe and crest are not as far apart as a wall of that facing is deep, a wall stops, two tiers
    /// overlap, or a corner is not joined along its mitre.
    Wall,
    /// A wall triangle says it faces elsewhere, or stands in another row, than it does.
    Facing,
    /// Ground of two levels meets without a wall.
    Step,
    /// A summit or basin without a whole flat tile.
    Summit,
    /// A fall that is bent, narrower or wider than its river, or does not start and end in water.
    Fall,
    /// A river runs against itself, up a wall, or gets narrower on its way.
    Flow,
    /// Water that is a mere fleck, or falls and then ends nowhere.
    Detached,
    /// A narrow water's bank goes in steps.
    Teeth,
    /// Land without an owner, or sea with one.
    Owner,
    /// A region in pieces on one island.
    Pieces,
    /// A region with one neighbour all around it.
    Enclave,
    /// A region or part without any two by two tiles, on land that has them.
    Sliver,
    /// A border that turns back on itself.
    Spike,
    /// Two regions of one biome side by side.
    Same,
    /// A part name twice in a region.
    Name,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Breach {
    pub rule: Rule,
    pub at: Point,
    pub what: String,
}

impl fmt::Display for Breach {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?} at {},{}: {}",
            self.rule, self.at.x, self.at.y, self.what
        )
    }
}

/// The triangle clockwise of each direction around a corner, as offset of its tile and which it is.
const AROUND: [(i32, i32, Tri); 8] = [
    (0, -1, Tri::W),
    (0, -1, Tri::S),
    (0, 0, Tri::N),
    (0, 0, Tri::W),
    (-1, 0, Tri::E),
    (-1, 0, Tri::N),
    (-1, -1, Tri::S),
    (-1, -1, Tri::E),
];

/// First of the triangles in the shape and how many follow, when they are all in one run.
/// `Err` when there are several runs, `Ok(None)` when all or none are in.
fn run(inside: [bool; 8]) -> Result<Option<(usize, usize)>, ()> {
    let starts: Vec<usize> = (0..8)
        .filter(|i| inside[*i] && !inside[(i + 7) % 8])
        .collect();
    match starts[..] {
        [] => Ok(None),
        [s] => Ok(Some((s, inside.iter().filter(|b| **b).count()))),
        _ => Err(()),
    }
}

/// The facings of the two edges that meet in a corner, coming in and going out with the shape on the
/// right.
fn facings((s, n): (usize, usize)) -> (Dir8, Dir8) {
    (Dir8::ALL[(s + n + 2) % 8], Dir8::ALL[(s + 6) % 8])
}

/// How deep a wall is: along y where it faces north or south at all, else along x.
const fn depth(face: Dir8) -> i32 {
    if face.southward() { 2 } else { 1 }
}

/// The crest corner for a toe corner between two facings: where the two crest lines cross.
fn crest(p: Point, a: Dir8, b: Dir8) -> Option<Point> {
    // A crest line is nx * x + ny * y = c.
    let line = |f: Dir8| {
        let (nx, ny) = f.delta();
        (nx, ny, nx * p.x + ny * p.y - depth(f))
    };
    let ((a0, a1, a2), (b0, b1, b2)) = (line(a), line(b));
    let det = a0 * b1 - a1 * b0;
    if det == 0 {
        let (nx, ny) = a.delta();
        return Some(if ny == 0 {
            Point::new(p.x - nx * depth(a), p.y)
        } else {
            Point::new(p.x, p.y - ny * depth(a))
        });
    }
    let (x, y) = (a2 * b1 - a1 * b2, a0 * b2 - a2 * b0);
    (x % det == 0 && y % det == 0).then(|| Point::new(x / det, y / det))
}

const fn climbs(c: Cell) -> bool {
    matches!(c.form, Form::Wall { .. } | Form::Fall { .. })
}
const fn wet(c: Cell) -> bool {
    matches!(c.form, Form::Liquid { .. } | Form::Fall { .. })
}
/// On the upper ground of the step from `level`, or above.
const fn over(c: Cell, level: i8) -> bool {
    c.level > level && !matches!(c.form, Form::Void)
}
/// The same, or on its wall.
const fn on(c: Cell, level: i8) -> bool {
    over(c, level) || c.level == level && climbs(c)
}

struct Checker<'a> {
    a: &'a Area,
    out: Vec<Breach>,
}

/// Everything about a surface that breaks a rule of the terrain, with its place. Wall geometry and
/// water are checked for [`AreaKind::Surface`] only.
pub fn check(area: &Area) -> Vec<Breach> {
    let mut c = Checker {
        a: area,
        out: Vec::new(),
    };
    if area.kind == AreaKind::Surface {
        c.corners();
        c.middles();
        c.sides();
        c.pieces();
        c.falls();
        c.flows();
    }
    if !area.owner.is_empty() {
        c.regions();
    }
    c.out.sort_by_key(|b| (b.rule, b.at.y, b.at.x));
    c.out
}

impl Checker<'_> {
    fn say(&mut self, rule: Rule, at: Point, what: impl Into<String>) {
        self.out.push(Breach {
            rule,
            at,
            what: what.into(),
        });
    }

    fn cells(&self, x: i32, y: i32) -> Option<[Cell; 8]> {
        // Along the frame nothing is asked: walls and water may end there.
        if x < 1 || y < 1 || x >= self.a.w || y >= self.a.h {
            return None;
        }
        Some(AROUND.map(|(dx, dy, t)| {
            self.a.tiles[self.a.index(Point::new(x + dx, y + dy))].cells[t as usize]
        }))
    }

    fn corners(&mut self) {
        let mut covered: HashMap<(Point, Tri), (i8, Dir8, u8)> = HashMap::new();
        for y in 1..self.a.h {
            for x in 1..self.a.w {
                let p = Point::new(x, y);
                let Some(cells) = self.cells(x, y) else {
                    continue;
                };
                if cells.iter().all(|c| *c == cells[0]) && !climbs(cells[0]) {
                    continue;
                }
                let low = cells.iter().map(|c| c.level).min().unwrap_or(0);
                let high = cells
                    .iter()
                    .map(|c| c.level + i8::from(climbs(*c)))
                    .max()
                    .unwrap_or(0);
                for level in low..high {
                    self.wall_corner(p, level, cells, &mut covered);
                }
                self.bank_corner(p, cells);
            }
        }
        // Every wall triangle belongs to exactly one stretch, and says so.
        for (i, tile) in self.a.tiles.iter().enumerate() {
            let p = Point::new(i as i32 % self.a.w, i as i32 / self.a.w);
            for t in Tri::ALL {
                let c = tile.cells[t as usize];
                let found = covered.get(&(p, t)).copied();
                match (c.form, found) {
                    (Form::Wall { face, row }, Some((l, f, r))) => {
                        if (l, f, r) != (c.level, face, row) {
                            self.say(
                                Rule::Facing,
                                p,
                                format!(
                                    "{face:?} row {row} level {} should be {f:?} row {r} level {l}",
                                    c.level
                                ),
                            );
                        }
                    }
                    (Form::Fall { row, .. }, Some((l, _, r))) => {
                        if (l, r) != (c.level, row) {
                            self.say(
                                Rule::Facing,
                                p,
                                format!("fall in row {row} should be in {r}"),
                            );
                        }
                    }
                    (Form::Wall { .. } | Form::Fall { .. }, None) => {
                        if p.x > 1 && p.y > 2 && p.x + 2 < self.a.w && p.y + 2 < self.a.h {
                            self.say(Rule::Wall, p, "wall that no toe explains");
                        }
                    }
                    (_, Some(_)) => self.say(Rule::Wall, p, "no wall where its toe asks for one"),
                    _ => {}
                }
            }
        }
    }

    fn wall_corner(
        &mut self,
        p: Point,
        level: i8,
        cells: [Cell; 8],
        covered: &mut HashMap<(Point, Tri), (i8, Dir8, u8)>,
    ) {
        let toe = run(cells.map(|c| on(c, level)));
        let top = run(cells.map(|c| over(c, level)));
        for (what, line) in [("toe", toe), ("crest", top)] {
            match line {
                Err(()) => self.say(
                    Rule::Turn,
                    p,
                    format!("{what} of the wall on {level} touches itself"),
                ),
                Ok(Some((_, n))) if !(3..=5).contains(&n) => {
                    self.say(
                        Rule::Turn,
                        p,
                        format!(
                            "{what} of the wall on {level} turns {}°",
                            45 * (n as i32 - 4).abs()
                        ),
                    );
                }
                _ => {}
            }
        }
        let edges = |line: Result<Option<(usize, usize)>, ()>| line.ok().flatten().map(facings);
        if let Some((a, b)) = edges(toe).filter(|(a, b)| a.apart(*b) <= 1) {
            let there = crest(p, a, b);
            let same = there.is_some_and(|q| {
                let same_line = self
                    .cells(q.x, q.y)
                    .map(|c| edges(run(c.map(|c| over(c, level)))));
                // A straight piece may meet the crest where that turns already.
                same_line.is_none_or(|s| {
                    s.is_some_and(|(c, d)| {
                        if a == b {
                            c == a || d == a
                        } else {
                            (c, d) == (a, b)
                        }
                    })
                })
            });
            if !same {
                self.say(
                    Rule::Wall,
                    p,
                    format!("no crest {a:?}-{b:?} above the toe on {level}"),
                );
            } else if let Some(q) = there {
                // The stretch from here to the next corner of the toe.
                let ahead = p.step(b.turn(2));
                let next = self
                    .cells(ahead.x, ahead.y)
                    .and_then(|c| edges(run(c.map(|c| on(c, level)))));
                if let Some((_, e)) = next.filter(|(d, e)| *d == b && d.apart(*e) <= 1)
                    && let Some(r) = crest(ahead, b, e)
                {
                    self.cover([p, ahead, r, q], b, level, covered);
                }
            }
        }
        if let Some((a, b)) = edges(top).filter(|(a, b)| a != b && a.apart(*b) == 1) {
            // And back: each corner of the crest has one of the toe.
            let foot = crest(Point::new(0, 0), a, b).map(|v| Point::new(p.x - v.x, p.y - v.y));
            let same = foot.is_some_and(|q| {
                self.cells(q.x, q.y)
                    .is_none_or(|c| edges(run(c.map(|c| on(c, level)))) == Some((a, b)))
            });
            if !same {
                self.say(
                    Rule::Wall,
                    p,
                    format!("no toe {a:?}-{b:?} below the crest over {level}"),
                );
            }
        }
    }

    fn cover(
        &mut self,
        quad: [Point; 4],
        face: Dir8,
        level: i8,
        covered: &mut HashMap<(Point, Tri), (i8, Dir8, u8)>,
    ) {
        let xs = quad.map(|p| p.x);
        let ys = quad.map(|p| p.y);
        let (nx, ny) = face.delta();
        let line = 6 * (nx * quad[0].x + ny * quad[0].y);
        for y in ys.iter().copied().min().unwrap_or(0)..ys.iter().copied().max().unwrap_or(0) {
            for x in xs.iter().copied().min().unwrap_or(0)..xs.iter().copied().max().unwrap_or(0) {
                for (t, (cx, cy)) in Tri::ALL.into_iter().zip([(3, 1), (5, 3), (3, 5), (1, 3)]) {
                    let (sx, sy) = (6 * x + cx, 6 * y + cy);
                    let inside = (0..4).all(|i| {
                        let (a, b) = (quad[i], quad[(i + 1) % 4]);
                        a == b || (b.x - a.x) * (sy - 6 * a.y) > (b.y - a.y) * (sx - 6 * a.x)
                    });
                    if !inside {
                        continue;
                    }
                    let row = ((line - nx * sx - ny * sy) / 6) as u8;
                    if let Some(old) = covered.insert((Point::new(x, y), t), (level, face, row)) {
                        self.say(
                            Rule::Wall,
                            Point::new(x, y),
                            format!("walls {old:?} and {face:?} on {level} overlap"),
                        );
                    }
                }
            }
        }
    }

    fn bank_corner(&mut self, p: Point, cells: [Cell; 8]) {
        // Beside a fall the bank runs into the wall; there the fall's own rules hold.
        if cells.iter().any(|c| climbs(*c)) {
            return;
        }
        match run(cells.map(wet)) {
            Err(()) => self.say(Rule::Turn, p, "water touches itself"),
            Ok(Some((_, n))) if !(3..=5).contains(&n) => {
                self.say(
                    Rule::Turn,
                    p,
                    format!("bank turns {}°", 45 * (n as i32 - 4).abs()),
                );
            }
            _ => {}
        }
    }

    /// Edges may cross a tile from corner to corner but not turn in its middle.
    fn middles(&mut self) {
        for i in 0..self.a.tiles.len() {
            let p = Point::new(i as i32 % self.a.w, i as i32 / self.a.w);
            let c = self.a.tiles[i].cells;
            if c.iter().all(|x| *x == c[0]) {
                continue;
            }
            let bent = |f: &dyn Fn(Cell) -> bool| {
                let b = c.map(f);
                let n = b.iter().filter(|b| **b).count();
                n == 1 || n == 3 || (n == 2 && b[0] == b[2])
            };
            let levels: BTreeSet<i8> = c.iter().map(|c| c.level).collect();
            if levels
                .iter()
                .any(|l| bent(&|c| on(c, *l)) || bent(&|c| over(c, *l)))
                || (!c.iter().any(|c| climbs(*c)) && bent(&wet))
            {
                self.say(Rule::Turn, p, "an edge turns inside the tile");
            }
        }
    }

    /// Across every side there is the same level, or a wall between.
    fn sides(&mut self) {
        for i in 0..self.a.tiles.len() {
            let p = Point::new(i as i32 % self.a.w, i as i32 / self.a.w);
            for t in Tri::ALL {
                let c = self.a.tiles[i].cells[t as usize];
                for (q, u) in t.neighbours(p) {
                    if (q, u) < (p, t) {
                        continue;
                    }
                    let Some(d) = self.a.cell(q, u) else { continue };
                    let bad = match (climbs(c), climbs(d)) {
                        (false, false) => c.level != d.level,
                        (true, true) => c.level.abs_diff(d.level) > 1,
                        (true, false) => d.level != c.level && d.level != c.level + 1,
                        (false, true) => c.level != d.level && c.level != d.level + 1,
                    };
                    if bad {
                        self.say(Rule::Step, p, format!("{c:?} beside {d:?}"));
                    }
                }
            }
        }
    }

    fn at(&self, k: usize) -> (Point, Tri) {
        let i = (k / 4) as i32;
        (Point::new(i % self.a.w, i / self.a.w), Tri::ALL[k % 4])
    }

    /// Triangles joined across sides wherever `same` says so, as a number for each and one member of
    /// each piece. Left out are those `keep` refuses.
    fn pieces_by(
        &self,
        keep: impl Fn(usize) -> bool,
        same: impl Fn(usize, usize) -> bool,
    ) -> (Vec<u32>, Vec<usize>) {
        let n = self.a.tiles.len() * 4;
        let mut number = vec![u32::MAX; n];
        let mut first = Vec::new();
        let mut open = Vec::new();
        for k in 0..n {
            if number[k] != u32::MAX || !keep(k) {
                continue;
            }
            let me = first.len() as u32;
            first.push(k);
            number[k] = me;
            open.push(k);
            while let Some(k) = open.pop() {
                let (p, t) = self.at(k);
                for (q, u) in t.neighbours(p) {
                    if !self.a.has(q) {
                        continue;
                    }
                    let j = self.a.index(q) * 4 + u as usize;
                    if number[j] == u32::MAX && keep(j) && same(k, j) {
                        number[j] = me;
                        open.push(j);
                    }
                }
            }
        }
        (number, first)
    }

    fn pieces(&mut self) {
        let cell = |k: usize| self.a.tiles[k / 4].cells[k % 4];
        // Level ground, water included.
        let level = |k: usize| matches!(cell(k).form, Form::Floor | Form::Liquid { .. });
        let (number, first) = self.pieces_by(level, |a, b| cell(a).level == cell(b).level);
        let mut whole = vec![false; first.len()];
        let mut up = vec![false; first.len()];
        let mut down = vec![false; first.len()];
        for k in 0..number.len() {
            let n = number[k];
            if n == u32::MAX {
                continue;
            }
            let i = k / 4 * 4;
            whole[n as usize] |= (0..4).all(|j| number[i + j] == n);
            let (p, t) = self.at(k);
            for (q, u) in t.neighbours(p) {
                if let Some(c) = self.a.cell(q, u).filter(|c| climbs(*c)) {
                    if c.level == cell(k).level {
                        up[n as usize] = true;
                    } else {
                        down[n as usize] = true;
                    }
                }
            }
        }
        let mut found = Vec::new();
        for (i, k) in first.iter().enumerate() {
            if !whole[i] && up[i] != down[i] {
                let what = if up[i] { "basin" } else { "summit" };
                found.push((
                    Rule::Summit,
                    self.at(*k).0,
                    format!("{what} without a whole tile"),
                ));
            }
        }

        // Water, joined over falls.
        let (number, first) = self.pieces_by(|k| wet(cell(k)), |_, _| true);
        let mut size = vec![0u32; first.len()];
        let mut foot = vec![i8::MAX; first.len()];
        let mut out = vec![false; first.len()];
        for (k, n) in number.iter().enumerate() {
            if *n != u32::MAX {
                size[*n as usize] += 1;
                foot[*n as usize] = foot[*n as usize].min(cell(k).level);
                // What reaches the frame may go on beyond it.
                let p = self.at(k).0;
                out[*n as usize] |=
                    p.x == 0 || p.y == 0 || p.x + 1 == self.a.w || p.y + 1 == self.a.h;
            }
        }
        // The lowest water of a piece must be water that lies: three by three tiles somewhere.
        let mut lies = vec![false; first.len()];
        for y in 0..self.a.h - 2 {
            for x in 0..self.a.w - 2 {
                let k = self.a.index(Point::new(x + 1, y + 1)) * 4;
                let n = number[k];
                if n == u32::MAX || lies[n as usize] || cell(k).level != foot[n as usize] {
                    continue;
                }
                // Its corners may be cut.
                lies[n as usize] = (0..9).all(|i| {
                    let corner = i % 2 == 0 && i != 4;
                    let j = self.a.index(Point::new(x + i % 3, y + i / 3)) * 4;
                    corner || (0..4).all(|t| number[j + t] == n && !climbs(cell(j + t)))
                });
            }
        }
        for (i, k) in first.iter().enumerate() {
            if out[i] {
                continue;
            }
            if size[i] < 16 {
                found.push((
                    Rule::Detached,
                    self.at(*k).0,
                    format!("{} triangles of water by themselves", size[i]),
                ));
            } else if !lies[i] {
                found.push((
                    Rule::Detached,
                    self.at(*k).0,
                    "a river that ends nowhere".into(),
                ));
            }
        }
        for (rule, at, what) in found {
            self.say(rule, at, what);
        }
        self.teeth();
    }

    /// Steps of one tile, one after the other, on the bank of a narrow water.
    fn teeth(&mut self) {
        // Tiles of water from a bank straight across to the other one.
        let narrow = |c: &Self, bank: Point, across: Dir8| {
            let (dx, dy) = across.delta();
            (0..7).any(|i| {
                let p = Point::new(
                    bank.x + dx * i - i32::from(dx < 0),
                    bank.y + dy * i - i32::from(dy < 0),
                );
                i > 0
                    && c.a
                        .tile(p)
                        .is_some_and(|t| t.cells.iter().all(|c| !wet(*c)))
            })
        };
        let line = |c: &Self, p: Point| {
            let cells = c.cells(p.x, p.y)?;
            if cells.iter().any(|c| climbs(*c)) {
                return None;
            }
            run(cells.map(wet)).ok().flatten().map(facings)
        };
        for y in 1..self.a.h {
            for x in 1..self.a.w {
                let mut p = Point::new(x, y);
                let Some((a, b)) = line(self, p) else {
                    continue;
                };
                if a == b {
                    continue;
                }
                let mut last = (b as i32 - a as i32).rem_euclid(8);
                let mut steps = 1;
                let mut face = b;
                loop {
                    p = p.step(face.turn(2));
                    let Some((_, next)) = line(self, p) else {
                        break;
                    };
                    let turn = (next as i32 - face as i32).rem_euclid(8);
                    if turn == 0 || turn == last {
                        break;
                    }
                    (last, face) = (turn, next);
                    steps += 1;
                    if steps == 5 {
                        let q = Point::new(x, y);
                        if narrow(self, q, b.opposite()) {
                            self.say(Rule::Teeth, q, "bank in steps of one tile");
                        }
                        break;
                    }
                }
            }
        }
    }

    fn falls(&mut self) {
        let cell = |k: usize| self.a.tiles[k / 4].cells[k % 4];
        let fall = |k: usize| matches!(cell(k).form, Form::Fall { .. });
        let (number, first) = self.pieces_by(fall, |a, b| cell(a).level == cell(b).level);
        let mut members: Vec<Vec<usize>> = vec![Vec::new(); first.len()];
        for (k, n) in number.iter().enumerate() {
            if *n != u32::MAX {
                members[*n as usize].push(k);
            }
        }
        let mut found = Vec::new();
        for (piece, k) in members.iter().zip(&first) {
            let at = self.at(*k).0;
            let c = cell(*k);
            let Form::Fall { flow, .. } = c.form else {
                continue;
            };
            let mut wrong = |what: String| found.push((Rule::Fall, at, what));
            if piece
                .iter()
                .any(|k| !matches!(cell(*k).form, Form::Fall { flow: f, .. } if f == flow))
            {
                wrong("water falls in several directions".into());
                continue;
            }
            if flow.diagonal() {
                // Lanes run from corner to corner; the sides are checked by the turns of the banks.
                continue;
            }
            // Lanes along the flow, one tile wide.
            let (dx, dy) = flow.delta();
            let lane = |p: Point| if dx == 0 { p.x } else { p.y };
            let along = |p: Point| p.x * dx + p.y * dy;
            let mut lanes: BTreeMap<i32, (i32, i32)> = BTreeMap::new();
            for k in piece {
                let p = self.at(*k).0;
                let e = lanes.entry(lane(p)).or_insert((i32::MAX, i32::MIN));
                *e = (e.0.min(along(p)), e.1.max(along(p)));
            }
            let place = |l: i32, a: i32| {
                if dx == 0 {
                    Point::new(l, a * dy)
                } else {
                    Point::new(a * dx, l)
                }
            };
            let (Some((left, _)), Some((right, _))) =
                (lanes.first_key_value(), lanes.last_key_value())
            else {
                continue;
            };
            let (left, right) = (*left, *right);
            // Water of this level, or another fall straight into or out of this one. Where walls touch
            // on a slant, the tile that holds such a fall holds the water beyond it too.
            let wetness = |p: Point, level: i8, other: i8, beyond: i8| {
                self.a.tile(p).is_some_and(|t| {
                    let falls = |c: &Cell, l: i8| {
                        matches!(c.form, Form::Fall { flow: f, .. } if f == flow) && c.level == l
                    };
                    let touching = t.cells.iter().any(|d| falls(d, other));
                    t.cells.iter().all(|d| match d.form {
                        Form::Liquid { .. } => d.level == level || touching && d.level == beyond,
                        Form::Fall { .. } => falls(d, c.level) || falls(d, other),
                        _ => false,
                    })
                })
            };
            for (l, (from, to)) in &lanes {
                let (up, low) = (c.level + 1, c.level);
                if !wetness(place(*l, from - 1), up, up, up + 1) {
                    wrong(format!("lane {l} does not start in water on {up}"));
                }
                if !wetness(place(*l, to + 1), low, low - 1, low - 1) {
                    wrong(format!("lane {l} does not end in water on {low}"));
                }
            }
            if lanes.len() as i32 != right - left + 1 {
                wrong("a gap between its lanes".into());
            }
        }
        // Water at the top of a wall falls: no fall is narrower than its river.
        for k in 0..number.len() {
            let c = cell(k);
            if !matches!(c.form, Form::Liquid { .. }) {
                continue;
            }
            let (p, t) = self.at(k);
            for (q, u) in t.neighbours(p) {
                if self
                    .a
                    .cell(q, u)
                    .is_some_and(|d| matches!(d.form, Form::Wall { .. }) && d.level < c.level)
                {
                    found.push((Rule::Fall, p, "water at the top of a wall".into()));
                }
            }
        }
        for (rule, at, what) in found {
            self.say(rule, at, what);
        }
    }

    /// Rivers by the direction their tiles say. A river's banks are straight and parallel between bends,
    /// so its width can be read off wherever it runs along the grid.
    fn flows(&mut self) {
        let runs = |p: Point, f: Dir8| {
            self.a.flow_at(p) == Some(f)
                && self
                    .a
                    .tile(p)
                    .is_some_and(|t| t.cells.iter().all(|c| wet(*c)))
        };
        let dry = |p: Point| {
            self.a
                .tile(p)
                .is_some_and(|t| t.cells.iter().all(|c| !wet(*c)))
        };
        let mut found = Vec::new();
        for (i, flow) in self.a.flow.iter().enumerate() {
            let Some(f) = *flow else { continue };
            let p = Point::new(i as i32 % self.a.w, i as i32 / self.a.w);
            if !self.a.tiles[i].cells.iter().any(|c| wet(*c)) {
                found.push((p, "dry ground that flows".to_owned()));
                continue;
            }
            let q = p.step(f);
            let level = |p: Point| {
                self.a
                    .tile(p)
                    .map(|t| t.cells.iter().filter(|c| wet(**c)).map(|c| c.level).max())
            };
            if let (Some(Some(a)), Some(Some(b))) = (level(p), level(q))
                && b > a
            {
                found.push((p, format!("runs up from {a} to {b}")));
            }
            if self.a.flow_at(q) == Some(f.opposite()) {
                found.push((p, "runs against itself".to_owned()));
            }
            if f.diagonal() {
                continue;
            }
            // Tiles from bank to bank, seen from the left one.
            let across = f.turn(2);
            let width = |mut p: Point| {
                if !dry(p.step(across.opposite())) {
                    return None;
                }
                let mut n = 0;
                while runs(p, f) {
                    p = p.step(across);
                    n += 1;
                }
                (n > 0 && dry(p)).then_some(n)
            };
            let Some(wide) = width(p) else { continue };
            // A stretch that ends here, longer than a spring's pool.
            let long = std::iter::successors(Some(p), |p| Some(p.step(f.opposite())))
                .take_while(|p| width(*p) == Some(wide))
                .take(40)
                .count();
            if long < wide + 3 || width(q) == Some(wide) {
                continue;
            }
            // The next clean stretch straight ahead, a step or two aside.
            for ahead in 1..4 {
                for aside in 0..wide as i32 {
                    let mut r = p;
                    for _ in 0..ahead {
                        r = r.step(f);
                    }
                    for _ in 0..aside {
                        r = r.step(across);
                    }
                    if let Some(n) = width(r).filter(|n| *n < wide) {
                        found.push((p, format!("narrows from {wide} to {n}")));
                    }
                }
            }
        }
        for (at, what) in found {
            self.say(Rule::Flow, at, what);
        }
    }

    fn regions(&mut self) {
        let owner = |k: usize| self.a.owner[k / 4][k % 4];
        let info = &self.a.regions;
        let region = |k: usize| {
            let o = owner(k);
            info.get(o as usize)
                .map_or(u16::MAX, |r| r.parent.unwrap_or(o))
        };
        let cell = |k: usize| self.a.tiles[k / 4].cells[k % 4];
        // The sea is the water joined to the frame, or without an owner.
        let n = self.a.tiles.len() * 4;
        let mut found = Vec::new();
        for k in 0..n {
            let c = cell(k);
            if owner(k) == u16::MAX && !matches!(c.form, Form::Liquid { .. } | Form::Void) {
                found.push((
                    Rule::Owner,
                    self.at(k).0,
                    "land without an owner".to_owned(),
                ));
            }
        }
        let owned = |k: usize| owner(k) != u16::MAX;
        let (island, islands) = self.pieces_by(owned, |_, _| true);
        let roomy = |number: &[u32], count: usize| {
            let mut out = vec![false; count];
            for y in 0..self.a.h - 1 {
                for x in 0..self.a.w - 1 {
                    let k = self.a.index(Point::new(x, y)) * 4;
                    let me = number[k];
                    if me != u32::MAX && !out[me as usize] {
                        let block = [0, 4, self.a.w as usize * 4, self.a.w as usize * 4 + 4];
                        out[me as usize] = block
                            .iter()
                            .all(|b| (0..4).all(|t| number[k + b + t] == me));
                    }
                }
            }
            out
        };
        let wide_island = roomy(&island, islands.len());

        for (what, of) in [
            ("region", &region as &dyn Fn(usize) -> u16),
            ("part", &owner),
        ] {
            let (number, first) = self.pieces_by(owned, |a, b| of(a) == of(b));
            let wide = roomy(&number, first.len());
            let mut seen: HashMap<(u16, u32), usize> = HashMap::new();
            let mut beside: Vec<BTreeSet<u16>> = vec![BTreeSet::new(); first.len()];
            let mut open = vec![false; first.len()];
            for k in 0..n {
                let me = number[k];
                if me == u32::MAX {
                    continue;
                }
                let (p, t) = self.at(k);
                for (q, u) in t.neighbours(p) {
                    match self.a.has(q).then(|| self.a.index(q) * 4 + u as usize) {
                        Some(j) if owned(j) => {
                            if of(j) != of(k) {
                                beside[me as usize].insert(of(j));
                            }
                        }
                        _ => open[me as usize] = true,
                    }
                }
            }
            for (i, k) in first.iter().enumerate() {
                let at = self.at(*k).0;
                let name = info.get(of(*k) as usize).map_or("?", |r| r.name.as_str());
                if seen.insert((of(*k), island[*k]), i).is_some() {
                    found.push((Rule::Pieces, at, format!("{what} {name} is in pieces")));
                }
                if beside[i].len() == 1 && !open[i] {
                    found.push((
                        Rule::Enclave,
                        at,
                        format!("{what} {name} lies inside another"),
                    ));
                }
                if !wide[i] && wide_island[island[*k] as usize] {
                    found.push((Rule::Sliver, at, format!("{what} {name} is a sliver")));
                }
                if what == "region" {
                    let biome = |r: u16| info.get(r as usize).map(|r| r.biome);
                    for b in &beside[i] {
                        if *b > of(*k) && biome(*b) == biome(of(*k)) {
                            found.push((
                                Rule::Same,
                                at,
                                format!("{name} beside a region of the same biome"),
                            ));
                        }
                    }
                }
            }
        }
        for y in 1..self.a.h {
            for x in 1..self.a.w {
                let o = AROUND.map(|(dx, dy, t)| {
                    owner(self.a.index(Point::new(x + dx, y + dy)) * 4 + t as usize)
                });
                let all: BTreeSet<u16> = o.iter().copied().collect();
                if all.len() == 2 && !all.contains(&u16::MAX) {
                    let one = o[0];
                    if !matches!(run(o.map(|v| v == one)), Ok(Some((_, 2..=6)))) {
                        found.push((Rule::Spike, Point::new(x, y), "a border turns back".into()));
                    }
                }
            }
        }
        let mut names = BTreeSet::new();
        for r in info.iter() {
            if let Some(parent) = r.parent
                && !names.insert((parent, r.name.as_str()))
            {
                found.push((
                    Rule::Name,
                    r.label,
                    format!("second {} in its region", r.name),
                ));
            }
        }
        for (rule, at, what) in found {
            self.say(rule, at, what);
        }
    }
}
