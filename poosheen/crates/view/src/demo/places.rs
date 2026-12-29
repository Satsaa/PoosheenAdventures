//! The areas themselves.

use super::thing;
use content::{Content, Role, Stands, Thing};
use core_::{Area, AreaKind, Building, Cell, Dir8, Form, Placed, Point, Rng, Tri};
use tiles::sketch::{cell, fill, octagon, raise};

pub struct Sketch<'a> {
    content: &'a Content,
    rng: Rng,
}

type Corners = Vec<(i32, i32)>;

fn back(mut p: Corners) -> Corners {
    p.reverse();
    p
}

impl<'a> Sketch<'a> {
    pub const fn new(content: &'a Content, rng: Rng) -> Self {
        Self { content, rng }
    }

    fn m(&self, name: &str) -> u16 {
        self.content.materials.find(name).map_or(0, |r| r.index)
    }

    fn floor(&self, name: &str, level: i8) -> Cell {
        cell(Form::Floor, level, self.m(name))
    }

    fn liquid(&self, name: &str, depth: u8, level: i8) -> Cell {
        cell(Form::Liquid { depth }, level, self.m(name))
    }

    /// One of the things that fit, by chance.
    fn any(&mut self, fits: impl Fn(&Thing) -> bool) -> Option<u16> {
        let all: Vec<u16> = self
            .content
            .things
            .iter()
            .filter(|t| (!t.2.models.is_empty() || t.2.span.is_some()) && fits(t.2))
            .map(|t| t.0.index)
            .collect();
        self.rng.pick(&all).copied()
    }

    /// One of those that carry all of some tags, written with spaces between them, and of these those that carry no
    /// others where there are any.
    fn tagged(&mut self, tags: &str, stands: Stands) -> Option<u16> {
        let words: Vec<&str> = tags.split(' ').collect();
        let fits = |t: &Thing| {
            t.stands == stands && words.iter().all(|w| t.tags.iter().any(|have| have.0 == *w))
        };
        self.any(|t| fits(t) && t.tags.len() == words.len())
            .or_else(|| self.any(fits))
    }

    fn folk(&mut self, a: &mut Area, role: Role, x: i32, y: i32, facing: Dir8) {
        let kind = self.any(|t| t.actor.as_ref().is_some_and(|a| a.role == role));
        self.place(a, kind, x, y, facing);
    }

    /// Something with these tags. It stands at the level of the ground there.
    fn some(&mut self, a: &mut Area, tags: &str, x: i32, y: i32) {
        let stands = match a.cell(Point::new(x, y), Tri::S).map(|c| c.form) {
            Some(Form::Wall { .. }) => Stands::Wall,
            Some(Form::Liquid { .. }) => Stands::Liquid,
            _ => Stands::Floor,
        };
        let kind = self.tagged(tags, stands);
        self.place(a, kind, x, y, Dir8::S);
    }

    /// This very thing, for what no tag tells apart.
    fn put(&mut self, a: &mut Area, name: &str, x: i32, y: i32) {
        let kind = self.content.things.find(name).map(|r| r.index);
        self.place(a, kind, x, y, Dir8::S);
    }

    fn place(&mut self, a: &mut Area, kind: Option<u16>, x: i32, y: i32, facing: Dir8) {
        let Some(kind) = kind else { return };
        let level = a.cell(Point::new(x, y), Tri::S).map_or(0, |c| c.level);
        let seed = self.rng.next_u64();
        a.things.push(Placed {
            facing,
            ..thing(kind, x, y, level, seed)
        });
    }

    /// The same thing next to itself, as fences are.
    fn row(&mut self, a: &mut Area, tags: &str, at: &[(i32, i32)]) {
        let kind = self.tagged(tags, Stands::Floor);
        for (x, y) in at {
            self.place(a, kind, *x, *y, Dir8::S);
        }
    }

    fn span(&mut self, a: &mut Area, tag: &str, at: (i32, i32), facing: Dir8, span: (u16, u16)) {
        let stands = if tag == "stairs" {
            Stands::Up
        } else {
            Stands::Across
        };
        let kind = self.tagged(tag, stands);
        self.place(a, kind, at.0, at.1, facing);
        if let (Some(_), Some(t)) = (kind, a.things.last_mut()) {
            t.span = span;
        }
    }

    /// Water straight south through whatever is there: down walls it falls.
    fn stream(&self, a: &mut Area, xs: std::ops::Range<i32>, ys: std::ops::Range<i32>, of: &str) {
        let m = self.m(of);
        if a.flow.is_empty() {
            a.flow = vec![None; (a.w * a.h) as usize];
        }
        for y in ys {
            for x in xs.clone() {
                let i = a.index(Point::new(x, y));
                for c in &mut a.tiles[i].cells {
                    *c = match c.form {
                        Form::Wall { row, .. } => {
                            let flow = Dir8::S;
                            cell(Form::Fall { flow, row }, c.level, m)
                        }
                        _ => cell(Form::Liquid { depth: 1 }, c.level, m),
                    };
                }
                a.flow[i] = Some(Dir8::S);
            }
        }
    }

    /// Scatters things that live on a ground, away from everything that is there already.
    fn scatter(&mut self, a: &mut Area, on: &str, names: &[(&str, f64)], share: f64) {
        let ground = self.m(on);
        let mut taken: Vec<Point> = a.things.iter().map(|t| t.at).collect();
        for y in 1..a.h - 1 {
            for x in 1..a.w - 1 {
                let p = Point::new(x, y);
                let built = |q: Point| {
                    let on = |b: &Building| b.cell(q.x - b.at.x, q.y - b.at.y) != 0;
                    a.buildings.iter().any(on)
                };
                let fits = |q: Point| {
                    !built(q)
                        && a.tile(q)
                            .and_then(core_::Tile::whole)
                            .is_some_and(|c| c.form == Form::Floor && c.material == ground)
                };
                if !fits(p) || !fits(Point::new(x, y + 1)) || !self.rng.chance(share) {
                    continue;
                }
                let near = |t: &Point| (t.x - x).abs() < 2 && (-1..=1).contains(&(t.y - y));
                if taken.iter().any(near) {
                    continue;
                }
                let Some(i) = self.rng.weighted(names.iter().map(|n| n.1)) else {
                    continue;
                };
                self.put(a, names[i].0, x, y);
                taken.push(p);
            }
        }
    }

    /// A building of a kind with its door in the south. `x`, `y` is its north-west tile.
    fn house(&mut self, a: &mut Area, tag: &str, at: (i32, i32), w: u8, h: u8, floors: u8) {
        let shells = self.content.shells.iter();
        let fits: Vec<u16> = shells
            .filter(|s| s.2.tags.iter().any(|t| t.0 == tag))
            .map(|s| s.0.index)
            .collect();
        let Some(shell) = self.rng.pick(&fits).copied() else {
            return;
        };
        a.buildings.push(Building {
            shell,
            at: Point::new(at.0, at.1),
            w,
            h,
            cells: vec![15; usize::from(w) * usize::from(h)],
            floors,
            doors: vec![(w / 2, h - 1)],
            level: a
                .cell(Point::new(at.0, at.1), Tri::S)
                .map_or(0, |c| c.level),
            family: 1,
            seed: self.rng.next_u64() as u32,
            ruin: 0,
            stands: Vec::new(),
        });
    }
}

fn blank(name: &str, kind: AreaKind, w: i32, h: i32, c: Cell) -> Area {
    let mut a = Area::new(name, kind, w, h);
    fill(&mut a, &octagon(0, 0, w, h, 0), c);
    a
}

/// Things sorted for good, none twice on one tile unless it is set into a wall.
fn done(mut a: Area) -> Area {
    a.things.sort_by_key(|t| (t.at.y, t.at.x));
    a
}

/// The valley, the door in its cliff, and the hole in its hill.
pub fn valley(mut s: Sketch) -> (Area, Point, Point) {
    let mut a = blank("Valley", AreaKind::Surface, 96, 80, s.floor("grass", 0));
    let (rock, grass) = (s.m("rock"), s.m("grass"));
    // The high land in the north, with a hill on it.
    let edge = vec![
        (-20, -20),
        (120, -20),
        (120, 18),
        (70, 18),
        (66, 22),
        (54, 22),
        (50, 18),
        (28, 18),
        (22, 24),
        (-20, 24),
    ];
    raise(&mut a, &edge, 0, rock, grass);
    raise(
        &mut a,
        &octagon(4, 4, 15, 12, 3),
        1,
        s.m("mossy_rock"),
        s.m("forest_floor"),
    );
    // Snow in the north-east.
    fill(&mut a, &octagon(72, -4, 30, 17, 4), s.floor("snow", 1));
    raise(
        &mut a,
        &octagon(80, 0, 14, 10, 3),
        1,
        s.m("snow"),
        s.m("snow"),
    );
    // The river, down the cliff, under the bridges and into the sea.
    s.stream(&mut a, 38..42, 0..60, "water");
    // The sea in the south with its beach.
    for (up, c) in [
        (6, s.floor("sand", 0)),
        (3, s.liquid("water", 1, 0)),
        (1, s.liquid("water", 2, 0)),
        (-2, s.liquid("water", 3, 0)),
        (-6, s.liquid("water", 4, 0)),
    ] {
        let y = 62 - up;
        let shore = [
            (-20, y + 4),
            (10, y + 4),
            (14, y),
            (44, y),
            (48, y + 4),
            (70, y + 4),
            (76, y - 2),
            (120, y - 2),
            (120, 110),
            (-20, 110),
        ];
        fill(&mut a, &shore, c);
    }
    s.stream(&mut a, 38..42, 52..60, "water");
    // Dry land in the east.
    fill(&mut a, &octagon(74, 26, 40, 24, 6), s.floor("badlands", 0));
    raise(
        &mut a,
        &octagon(80, 28, 13, 11, 3),
        0,
        s.m("badlands"),
        s.m("badlands"),
    );
    // A wood in the west, and a pond.
    fill(
        &mut a,
        &octagon(-4, 28, 18, 22, 5),
        s.floor("forest_floor", 0),
    );
    fill(&mut a, &octagon(52, 44, 9, 6, 2), s.liquid("water", 1, 0));
    // Paths.
    let path = s.floor("dirt", 0);
    fill(&mut a, &octagon(16, 37, 54, 2, 0), path);
    fill(&mut a, &octagon(25, 20, 2, 18, 0), path);
    fill(&mut a, &octagon(28, 39, 2, 16, 0), path);
    fill(&mut a, &octagon(60, 24, 2, 13, 0), path);
    fill(&mut a, &octagon(26, 34, 9, 7, 2), s.floor("plaza", 0));
    s.stream(&mut a, 38..42, 36..40, "water");
    // Again, for the path was laid over its foot.
    raise(&mut a, &edge, 0, rock, grass);
    raise(
        &mut a,
        &octagon(4, 4, 15, 12, 3),
        1,
        s.m("mossy_rock"),
        s.m("forest_floor"),
    );
    fill(&mut a, &octagon(72, -4, 30, 17, 4), s.floor("snow", 1));
    raise(
        &mut a,
        &octagon(80, 0, 14, 10, 3),
        1,
        s.m("snow"),
        s.m("snow"),
    );
    s.stream(&mut a, 38..42, 0..24, "water");

    s.span(&mut a, "stairs", (31, 16), Dir8::S, (2, 2));
    s.span(&mut a, "bridge", (38, 37), Dir8::E, (4, 2));
    s.span(&mut a, "bridge", (38, 27), Dir8::E, (4, 1));
    s.span(&mut a, "bridge", (38, 10), Dir8::E, (4, 1));
    s.span(&mut a, "dock", (18, 59), Dir8::S, (2, 6));

    let door = Point::new(60, 21);
    s.some(&mut a, "door", door.x - 1, door.y);
    for x in [57, 64] {
        s.some(&mut a, "lamp", x, 23);
    }
    let hole = Point::new(86, 38);
    s.some(&mut a, "door", hole.x, hole.y);
    s.some(&mut a, "lamp", hole.x + 2, hole.y + 1);

    // The village.
    s.house(&mut a, "village", (15, 29), 6, 4, 1);
    s.house(&mut a, "town", (44, 30), 7, 4, 2);
    s.house(&mut a, "grand", (76, 47), 15, 9, 2);
    s.some(&mut a, "town", 30, 36);
    s.some(&mut a, "ruin", 27, 35);
    s.some(&mut a, "shop", 32, 42);
    s.some(&mut a, "shop", 35, 42);
    s.some(&mut a, "writing", 24, 40);
    s.some(&mut a, "farm", 21, 42);
    s.some(&mut a, "camp lamp", 22, 46);
    for (tags, x, y) in [
        ("container", 22, 34),
        ("container", 23, 34),
        ("container", 22, 35),
        ("container clay", 14, 34),
        ("container clay", 51, 35),
        ("container", 43, 35),
        ("container", 63, 26),
        ("town", 34, 34),
    ] {
        s.some(&mut a, tags, x, y);
    }
    s.put(&mut a, "block", 56, 25);
    let mut yard: Vec<(i32, i32)> = (15..21).flat_map(|x| [(x, 45), (x, 49)]).collect();
    yard.extend((46..49).map(|y| (15, y)));
    s.row(&mut a, "fence", &yard);
    let hedge: Vec<_> = (44..50).map(|x| (x, 41)).collect();
    s.row(&mut a, "plant fence", &hedge);
    for (x, y) in [
        (25, 36),
        (36, 36),
        (36, 39),
        (43, 36),
        (52, 39),
        (24, 31),
        (33, 47),
    ] {
        s.some(&mut a, "lamp", x, y);
    }
    s.folk(&mut a, Role::Hero, 31, 39, Dir8::S);
    for (role, x, y, facing) in [
        (Role::Folk, 29, 38, Dir8::SE),
        (Role::Folk, 23, 47, Dir8::S),
        (Role::Folk, 33, 43, Dir8::S),
        (Role::Folk, 21, 47, Dir8::E),
        (Role::Hero, 40, 37, Dir8::E),
        (Role::Folk, 27, 38, Dir8::E),
        (Role::Folk, 25, 60, Dir8::W),
        (Role::Folk, 47, 38, Dir8::W),
        (Role::Folk, 19, 62, Dir8::S),
        (Role::Folk, 58, 25, Dir8::S),
    ] {
        s.folk(&mut a, role, x, y, facing);
    }
    s.some(&mut a, "dock", 21, 65);
    s.some(&mut a, "beach", 32, 58);
    for (x, y) in [(53, 46), (55, 47), (57, 45), (58, 47)] {
        s.some(&mut a, "plant waterside", x, y);
    }
    s.scatter(
        &mut a,
        "forest_floor",
        &[
            ("tree", 5.0),
            ("pine", 5.0),
            ("mushroom", 2.0),
            ("bush", 1.0),
            ("dead-tree", 0.7),
        ],
        0.4,
    );
    s.scatter(
        &mut a,
        "grass",
        &[
            ("tree", 3.0),
            ("flowers", 4.0),
            ("bush", 2.0),
            ("rock", 1.0),
            ("launch-flower", 0.3),
            ("reeds", 0.4),
        ],
        0.075,
    );
    s.scatter(
        &mut a,
        "snow",
        &[("snow-pine", 5.0), ("snow-bush", 2.0), ("ice-block", 1.0)],
        0.16,
    );
    s.scatter(
        &mut a,
        "badlands",
        &[
            ("cactus", 4.0),
            ("rock", 2.0),
            ("bomb-flower", 1.0),
            ("dead-tree", 1.0),
        ],
        0.1,
    );
    s.scatter(
        &mut a,
        "sand",
        &[
            ("palm", 5.0),
            ("shell", 3.0),
            ("driftwood", 1.0),
            ("rock", 1.0),
        ],
        0.12,
    );
    (done(a), door, hole)
}

pub fn sky(mut s: Sketch) -> (Area, Point) {
    let mut a = Area::new("Islands in the sky", AreaKind::Surface, 48, 34);
    let up = |p: Corners| -> Corners { p.into_iter().map(|(x, y)| (x + 3, y + 3)).collect() };
    fill(&mut a, &up(octagon(2, 2, 13, 9, 3)), s.floor("grass", 0));
    fill(&mut a, &up(octagon(6, 4, 5, 4, 1)), s.liquid("cloud", 1, 0));
    fill(&mut a, &up(octagon(20, 1, 14, 8, 2)), s.floor("meadow", 0));
    raise(
        &mut a,
        &up(octagon(24, 2, 7, 6, 1)),
        0,
        s.m("rock"),
        s.m("meadow"),
    );
    let ruin = [(5, 17), (16, 17), (16, 21), (12, 21), (12, 23), (5, 23)];
    fill(&mut a, &up(ruin.to_vec()), s.floor("plaza", 0));
    fill(&mut a, &up(octagon(22, 14, 12, 8, 2)), s.floor("snow", 0));
    fill(
        &mut a,
        &up(octagon(26, 17, 3, 5, 0)),
        s.liquid("water", 1, 0),
    );
    s.span(&mut a, "bridge", (18, 8), Dir8::E, (5, 1));
    s.span(&mut a, "bridge", (19, 21), Dir8::E, (6, 1));
    s.span(&mut a, "bridge", (11, 14), Dir8::S, (1, 6));
    for (tags, x, y) in [
        ("ruin", 9, 21),
        ("lamp", 16, 21),
        ("lamp", 16, 7),
        ("crystal cave", 13, 24),
        ("container", 30, 6),
        ("plant turbo-launcher", 24, 10),
        ("crystal cave", 34, 20),
        ("lift", 15, 22),
    ] {
        s.some(&mut a, tags, x, y);
    }
    s.put(&mut a, "tree", 6, 9);
    s.folk(&mut a, Role::Hero, 20, 8, Dir8::E);
    s.folk(&mut a, Role::Folk, 12, 22, Dir8::S);
    s.scatter(
        &mut a,
        "grass",
        &[("tree", 2.0), ("flowers", 3.0), ("launch-flower", 1.0)],
        0.16,
    );
    s.scatter(
        &mut a,
        "meadow",
        &[("flowers", 3.0), ("bush", 1.0), ("tree", 1.0)],
        0.2,
    );
    s.scatter(
        &mut a,
        "snow",
        &[("snow-pine", 2.0), ("snow-bush", 1.0)],
        0.2,
    );
    (done(a), Point::new(12, 21))
}

fn room(s: &Sketch, a: &mut Area, toe: &[(i32, i32)], wall: &str, floor: &str) {
    raise(a, &back(toe.to_vec()), 0, s.m(wall), s.m(floor));
}

pub fn dungeon(mut s: Sketch) -> (Area, Point) {
    let mut a = Area::new("Dungeon", AreaKind::Built, 44, 24);
    a.dim = Some(0.4);
    room(
        &s,
        &mut a,
        &octagon(4, 4, 12, 9, 0),
        "calm_tiles",
        "calm_tiles",
    );
    fill(&mut a, &octagon(8, 7, 4, 3, 0), s.liquid("water", 1, 0));
    let ell = [(20, 4), (39, 4), (39, 10), (28, 10), (28, 18), (20, 18)];
    room(&s, &mut a, &ell, "fierce_tiles", "fierce_tiles");
    fill(&mut a, &octagon(22, 11, 4, 4, 1), Cell::default());
    fill(&mut a, &octagon(31, 6, 5, 2, 0), s.liquid("lava", 1, 0));
    room(
        &s,
        &mut a,
        &octagon(32, 14, 9, 7, 2),
        "old_tiles",
        "old_tiles",
    );
    room(&s, &mut a, &octagon(4, 17, 11, 4, 0), "castle", "planks");
    // The way in, and ways that go on.
    s.some(&mut a, "door", 9, 3);
    s.some(&mut a, "door", 23, 3);
    s.some(&mut a, "house door", 9, 16);
    s.some(&mut a, "door", 36, 13);
    for (tags, x, y) in [
        ("lamp", 6, 4),
        ("lamp", 13, 4),
        ("container clay", 4, 4),
        ("container clay", 5, 4),
        ("container clay", 15, 12),
        ("container", 13, 7),
        ("lamp", 21, 5),
        ("lamp", 26, 5),
        ("ruin", 20, 9),
        ("ruin", 27, 9),
        ("small-key", 26, 16),
        ("lift", 36, 17),
        ("lamp", 34, 15),
        ("lamp", 39, 15),
        ("container", 36, 19),
        ("furniture", 5, 17),
        ("furniture", 11, 18),
        ("furniture", 10, 18),
        ("furniture", 13, 17),
        ("furniture", 7, 17),
        ("furniture", 8, 19),
        ("container", 4, 20),
    ] {
        s.some(&mut a, tags, x, y);
    }
    for (n, x, y) in [
        ("block", 6, 10),
        ("floor-button", 13, 10),
        ("crystal-switch", 29, 5),
        ("eye-target", 37, 5),
        ("bomb", 21, 16),
        ("lantern", 12, 19),
    ] {
        s.put(&mut a, n, x, y);
    }
    s.folk(&mut a, Role::Hero, 10, 11, Dir8::S);
    s.folk(&mut a, Role::Folk, 9, 18, Dir8::E);
    s.folk(&mut a, Role::Hero, 25, 8, Dir8::SW);
    (done(a), Point::new(9, 4))
}

pub fn cave(mut s: Sketch) -> (Area, Point) {
    let mut a = Area::new("Crystal cave", AreaKind::Cave, 34, 26);
    a.dim = Some(0.42);
    let hall = [
        (7, 5),
        (24, 5),
        (28, 9),
        (28, 15),
        (26, 17),
        (22, 17),
        (20, 19),
        (20, 20),
        (18, 22),
        (9, 22),
        (5, 18),
        (5, 7),
    ];
    room(&s, &mut a, &hall, "cave_floor", "cave_floor");
    fill(&mut a, &octagon(9, 14, 7, 6, 2), s.liquid("water", 1, 0));
    raise(
        &mut a,
        &octagon(15, 7, 9, 7, 2),
        0,
        s.m("crystal"),
        s.m("crystal"),
    );
    s.some(&mut a, "door", 9, 4);
    for (tags, x, y) in [
        ("lamp", 8, 6),
        ("lamp", 25, 13),
        ("camp lamp", 17, 18),
        ("crystal cave", 7, 12),
        ("crystal cave", 18, 9),
        ("crystal cave", 26, 9),
        ("rock cave", 6, 9),
        ("rock cave", 12, 6),
        ("rock cave", 23, 15),
        ("rock cave", 8, 19),
        ("container", 20, 9),
    ] {
        s.some(&mut a, tags, x, y);
    }
    for (n, x, y) in [("rock", 13, 11), ("mushroom", 6, 16)] {
        s.put(&mut a, n, x, y);
    }
    s.folk(&mut a, Role::Hero, 11, 9, Dir8::SE);
    s.folk(&mut a, Role::Folk, 16, 19, Dir8::S);
    (done(a), Point::new(9, 5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::Stands;

    #[test]
    fn things_stand_where_their_kind_does() {
        let content = Content::embedded().unwrap();
        let sketch = |k| Sketch::new(&content, Rng::new(1).nth(k));
        let areas = [
            valley(sketch(0)).0,
            sky(sketch(1)).0,
            dungeon(sketch(2)).0,
            cave(sketch(3)).0,
        ];
        let mut wrong = Vec::new();
        for a in &areas {
            for t in &a.things {
                if usize::from(t.thing) >= content.things.len() {
                    continue;
                }
                let thing = &content.things[content::Ref::new(t.thing)];
                let form = a.cell(t.at, Tri::S).map(|c| c.form);
                let bridged = || a.things.iter().any(|s| s.span != (1, 1));
                let fits = match thing.stands {
                    Stands::Floor => {
                        matches!(form, Some(Form::Floor)) || thing.actor.is_some() && bridged()
                    }
                    Stands::Liquid => matches!(form, Some(Form::Liquid { .. })),
                    Stands::Wall => matches!(form, Some(Form::Wall { .. })),
                    Stands::Across | Stands::Up => true,
                };
                if !fits {
                    wrong.push(format!(
                        "{} at {:?} in {}: {form:?}",
                        thing.name, t.at, a.name
                    ));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
}
