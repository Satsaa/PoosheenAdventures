//! The map format: what the generator writes and what everything else reads.
//! A [`World`] is a set of [`Area`]s (the surface, each cave, dungeon floor, house floor) joined by [`Link`]s.
//! Content is referred to by number; the numbers are those of the loaded content.

use crate::geom::{Dir8, Point, Tri};
use std::collections::BTreeMap;

/// What a triangle of a tile is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Form {
    /// Nothing: chasm, the dark around a room, open sky. What borders it continues down into it.
    #[default]
    Void,
    /// Level ground at the cell's level.
    Floor,
    /// A wall rising from the cell's level to the next, looking `face`. `row` counts the tiles from its
    /// foot, so a wall two tiles deep has rows 0 and 1. Not walkable by itself.
    Wall { face: Dir8, row: u8 },
    /// Liquid whose surface lies at the cell's level, `depth` tiles deep.
    Liquid { depth: u8 },
    /// Liquid falling one level along a wall, always straight along `flow`, never at the wall's angle
    /// when the two differ.
    Fall { flow: Dir8, row: u8 },
}

/// A triangle of a tile.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Cell {
    pub form: Form,
    /// Height in tiers. For walls and falls, that of the lower ground.
    pub level: i8,
    /// Index into the content's materials.
    pub material: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Tile {
    /// By [`Tri`].
    pub cells: [Cell; 4],
}

impl Tile {
    pub const fn all(cell: Cell) -> Self {
        Self { cells: [cell; 4] }
    }

    pub fn whole(&self) -> Option<Cell> {
        self.cells
            .iter()
            .all(|c| *c == self.cells[0])
            .then_some(self.cells[0])
    }

    /// The wall, one tile deep, beside raised ground that lies `up` of it. Where that is only diagonally so, at a corner
    /// that sticks out, two walls meet there, along the line from the corner of the foot to that of the edge.
    pub fn rising(up: Dir8, wall: Cell) -> Self {
        let side = |face: Dir8| Cell {
            form: Form::Wall { face, row: 0 },
            ..wall
        };
        if !up.diagonal() {
            return Self::all(side(up.opposite()));
        }
        // Each half lies toward the side it looks to.
        let faces = [up.turn(3), up.turn(-3)];
        Self {
            cells: Tri::ALL.map(|t| {
                let own = faces.into_iter().find(|f| *f == t.side());
                let beside = |f: &Dir8| f.apart(t.side()) == 2;
                side(own.or_else(|| faces.into_iter().find(beside)).unwrap_or(up))
            }),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AreaKind {
    /// Walls facing south are two tiles deep per tier, others one. Edges turn 45° at most.
    Surface,
    /// Walls are one tile deep whichever way they face, and turn 45° at most. Rooms float in rock.
    Cave,
    /// Walls are one tile deep whichever way they face. Corners may be square.
    Built,
}

/// A thing put in an area: a chest, a tree, an enemy, a door, a bridge, a person.
#[derive(Clone, PartialEq, Debug)]
pub struct Placed {
    /// Index into the content's things. Behind them come the content's spans, then the world's [`Grown`]: see
    /// `Content::grown`.
    pub thing: u16,
    /// North-west tile of its footprint. For a span that runs diagonally: the tile whose north-west
    /// corner is where its left side begins, seen along `facing`.
    pub at: Point,
    pub level: i8,
    pub facing: Dir8,
    /// Tiles covered, for things that span (bridges, stairs). (1, 1) for most. For a span that runs
    /// diagonally: how many tile diagonals it is long and wide, each 0.7 tiles.
    pub span: (u16, u16),
    /// Picks among looks. Same seed, same look.
    pub seed: u64,
    /// The world check, gate or signal it stands for, when it matters to progression.
    pub role: Option<u32>,
}

/// A building on an area: its outside, put together from a shell of the content for just this footprint.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Building {
    /// Index into the content's shells.
    pub shell: u16,
    /// North-west tile of its footprint, which is `w` by `h` tiles.
    pub at: Point,
    pub w: u8,
    pub h: u8,
    /// The triangles of each tile it covers, a bit each by [`Tri`], row by row. Rectangles with corners cut
    /// along tile diagonals, joined in any way.
    pub cells: Vec<u8>,
    pub floors: u8,
    /// Tiles of the footprint that have a door in their south side.
    pub doors: Vec<(u8, u8)>,
    pub level: i8,
    /// Buildings of one family, such as a town, share materials and habits.
    pub family: u32,
    /// Everything else that sets it apart.
    pub seed: u32,
    /// How much of it has fallen in, in percent.
    pub ruin: u8,
    /// For a wall that goes on over land and water, how each tile of the footprint stands, row by row. Empty for
    /// every other building.
    pub stands: Vec<Stand>,
}

/// What passes through a town wall on land.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Opening {
    Doors,
    #[default]
    Postern,
    Breach,
    Closed,
    Freestanding,
    FreestandingClosed,
}

impl Opening {
    /// Only street gates have moving leaves. The construction stays the same.
    pub const fn toggled(self) -> Option<Self> {
        match self {
            Self::Doors => Some(Self::Closed),
            Self::Closed => Some(Self::Doors),
            Self::Freestanding => Some(Self::FreestandingClosed),
            Self::FreestandingClosed => Some(Self::Freestanding),
            Self::Breach | Self::Postern => None,
        }
    }

    pub const fn closed(self) -> bool {
        matches!(self, Self::Closed | Self::FreestandingClosed)
    }

    pub const fn freestanding(self) -> bool {
        matches!(self, Self::Freestanding | Self::FreestandingClosed)
    }
}

/// A passage in a town wall. Open gates have empty cells at street level.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Gate {
    pub kind: Opening,
    /// Whether the wall runs from west to east.
    pub row: bool,
    /// Tile number from the west or north and length of the opening, including across pieces. Set by [`join`].
    pub at: u8,
    pub wide: u8,
}

/// How a tile of a wall that goes on over land and water stands.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Stand {
    /// Tiers its ground is above the building's level. On the side of a cliff, those of the lower end.
    pub up: i8,
    /// How far the ground at its north and its south side is above that, in [`Stand::PARTS`].
    pub ground: [i16; 2],
    /// The same for the walk on top: at its west and its east side where the wall runs along a row, and else at its
    /// north and its south side. The next tile has the same height there.
    pub walk: [i16; 2],
    /// Sides where the wall goes on, a bit each as in [`Tri`].
    pub joins: u8,
    /// Where a wall along a row leads up a cliff it goes on in the next row, and both tiles there are the same bit of it.
    /// 1 or 2: it goes on in the row to the north, toward the east or the west. -1 or -2: in the row to the south.
    pub jog: i8,
    /// By side, as in [`Tri`]: the height of the walk and that of the ground at the far side of the next tile there.
    pub next: [[i16; 2]; 4],
    /// Water runs through below it.
    pub arch: bool,
    pub gate: Option<Gate>,
    /// From west to east at each eighth of the tile, how far above its ground the wall comes out of the land on the
    /// picture, in [`Stand::PARTS`]: less than 0 where the land falls away before its front, and more where that lies
    /// over its foot. See [`feet`].
    pub foot: [i16; 9],
}

impl Stand {
    /// Parts of a tile in which heights are counted.
    pub const PARTS: i32 = 120;

    /// The side on which it goes on in another row, and how many rows further down that is.
    pub const fn turns(&self) -> Option<(Tri, i32)> {
        let side = match self.jog {
            0 => return None,
            1 | -1 => Tri::E,
            _ => Tri::W,
        };
        Some((side, if self.jog > 0 { -1 } else { 1 }))
    }
}

impl Building {
    /// How a tile counted from the footprint's corner stands.
    pub fn stand(&self, x: i32, y: i32) -> Stand {
        let i = y * i32::from(self.w) + x;
        let within = (0..i32::from(self.w)).contains(&x) && y >= 0;
        let of = self.stands.get(i as usize).filter(|_| within);
        of.copied().unwrap_or_default()
    }

    /// The level of the ground under such a tile.
    pub fn level_at(&self, x: i32, y: i32) -> i8 {
        self.level + self.stand(x, y).up
    }

    /// The triangles of a tile, counted from the footprint's corner, that it covers.
    pub fn cell(&self, x: i32, y: i32) -> u8 {
        if (0..i32::from(self.w)).contains(&x) && (0..i32::from(self.h)).contains(&y) {
            let i = y * i32::from(self.w) + x;
            self.cells.get(i as usize).copied().unwrap_or(0)
        } else {
            0
        }
    }
}

/// Finds out for all long walls among some buildings on which sides each tile goes on in the next one, and how high that
/// one is.
pub fn join(all: &mut [Building]) {
    let walls = all.iter().filter(|b| !b.stands.is_empty());
    let there: BTreeMap<Point, (i32, Stand)> = walls
        .flat_map(|b| {
            let tiles = (0..i32::from(b.h)).flat_map(|y| (0..i32::from(b.w)).map(move |x| (x, y)));
            let on = tiles.filter(|(x, y)| b.cell(*x, *y) != 0 || b.stand(*x, *y).gate.is_some());
            on.map(|(x, y)| {
                let p = Point::new(b.at.x + x, b.at.y + y);
                (p, (i32::from(b.level_at(x, y)), b.stand(x, y)))
            })
        })
        .collect();
    for b in all {
        for (i, s) in b.stands.iter_mut().enumerate() {
            let w = i32::from(b.w).max(1);
            let p = Point::new(b.at.x + i as i32 % w, b.at.y + i as i32 / w);
            let own = i32::from(b.level) + i32::from(s.up);
            if let Some(gate) = &mut s.gate {
                // A gate can straddle two pieces. Count the adjoining tiles before the picture is split into strips.
                let along = |way: i32| {
                    let mut q = p;
                    let mut count = 0u8;
                    while count < u8::MAX {
                        if gate.row {
                            q.x += way;
                        } else {
                            q.y += way;
                        }
                        let Some((level, other)) = there.get(&q) else {
                            break;
                        };
                        let same = |g: Gate| g.row == gate.row && g.kind == gate.kind;
                        if *level != own || !other.gate.is_some_and(same) {
                            break;
                        }
                        count += 1;
                    }
                    count
                };
                let (before, after) = (along(-1), along(1));
                gate.at = before;
                gate.wide = before.saturating_add(after).saturating_add(1);
            }
            (s.joins, s.next) = (0, [[0; 2]; 4]);
            for t in Tri::ALL {
                let to = match s.turns() {
                    // The tile that is the same bit of wall, and rather the one after it.
                    Some((side, by)) if side == t => {
                        let twin = Point::new(p.x, p.y + by);
                        let after = there.get(&twin.step(t.side()));
                        there.get(&twin).map(|twin| after.unwrap_or(twin))
                    }
                    Some(_) if matches!(t, Tri::N | Tri::S) => None,
                    _ => there.get(&p.step(t.side())),
                };
                let Some((level, far)) = to else {
                    continue;
                };
                s.joins |= 1 << t as u8;
                let end = usize::from(matches!(t, Tri::E | Tri::S));
                let up = (level - own) * Stand::PARTS;
                let of = |v: i16| (i32::from(v) + up) as i16;
                s.next[t as usize] = [of(far.walk[end]), of(far.ground[end])];
            }
        }
    }
}

/// Finds out for all long walls where their fronts come out of the land. A picture shows what is higher further up, so
/// where a cliff passes under a wall this line climbs as steeply as the cliff itself does behind its own edge.
pub fn feet(all: &mut [Building], area: &Area) {
    /// How finely, and how far down and up, in tiles.
    const FINE: i32 = 32;
    const FAR: i32 = 2 * FINE;
    let parts = |k: i32| (k * Stand::PARTS / FINE) as i16;
    for b in all {
        for k in 0..b.stands.len() {
            let w = i32::from(b.w).max(1);
            let (x, y) = (k as i32 % w, k as i32 / w);
            b.stands[k].foot = [0; 9];
            // Only a front has one, or the tile that goes on in the row below it.
            if b.cell(x, y) == 0 || b.cell(x, y + 1) != 0 || b.stands[k].joins & 4 != 0 {
                continue;
            }
            let own = f32::from(b.level_at(x, y));
            let line = (b.at.y + y + 1) as f32;
            let at = |x: f32, down: f32| area.surface(x, line + down).map(|h| h - own);
            b.stands[k].foot = core::array::from_fn(|i| {
                let x = (b.at.x + x) as f32 + (i as f32 / 8.0).clamp(0.01, 0.99);
                let far = |k: i32| (k as f32 + 0.5) / FINE as f32;
                // Of land that lies behind the front one sees the wall instead.
                let behind = |k: &i32| at(x, far(*k)).is_some_and(|h| h < -far(*k) - 0.001);
                let down = (0..FAR).take_while(behind).count() as i32;
                if down > 0 {
                    return if down == FAR { 0 } else { -parts(down) };
                }
                let before = |k: &i32| at(x, -far(*k)).is_some_and(|h| h > far(*k) + 0.001);
                parts((0..FINE).take_while(before).count() as i32)
            });
        }
    }
}

/// A way from a tile of one area to a tile of another.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link {
    pub from: (u32, Point),
    pub to: (u32, Point),
    pub back: bool,
}

#[derive(Clone, Debug)]
pub struct Area {
    pub name: String,
    pub kind: AreaKind,
    pub w: i32,
    pub h: i32,
    pub tiles: Vec<Tile>,
    pub things: Vec<Placed>,
    pub buildings: Vec<Building>,
    /// Region per tile triangle (index into `regions`), `u16::MAX` for none. Empty when the area has none.
    pub owner: Vec<[u16; 4]>,
    pub regions: Vec<RegionInfo>,
    /// Which way the liquid of a tile runs. Empty when all of it is still.
    pub flow: Vec<Option<Dir8>>,
    /// Light where no lamp and no sky reaches, 0 to 1. `None` under open sky, where the hour decides.
    pub dim: Option<f32>,
    /// By tile, a factor on `dim` for rooms darker than the rest. Empty when all are alike.
    pub shade: Vec<f32>,
    /// Index into the content's moods: the light of this place, where it has one of its own.
    pub mood: Option<u16>,
    /// Whether it is the inside of a house.
    pub home: bool,
    /// Which floor of its place it is: -2, -1, 1, 2 or 3. The open has 1, as has whatever one enters at the height of
    /// its door. All floors of a place have the same tiles over each other.
    pub floor: i8,
}

/// The lowest and the highest floor there is. None has the number 0.
pub const FLOORS: (i8, i8) = (-2, 3);

/// How many floors one goes up from one to the other: from 1 to -1 it is one down.
pub const fn rise(from: i8, to: i8) -> i32 {
    const fn height(floor: i8) -> i32 {
        floor as i32 - (floor > 0) as i32
    }
    height(to) - height(from)
}

/// The floor that many above.
pub const fn floor_above(from: i8, up: i32) -> i8 {
    let height = from as i32 - (from > 0) as i32 + up;
    (height + (height >= 0) as i32) as i8
}

#[derive(Clone, Debug)]
pub struct RegionInfo {
    pub name: String,
    /// Index into the content's biomes.
    pub biome: u16,
    /// The region this is a part of.
    pub parent: Option<u16>,
    pub label: Point,
}

impl Area {
    pub fn new(name: impl Into<String>, kind: AreaKind, w: i32, h: i32) -> Self {
        Self {
            name: name.into(),
            kind,
            w,
            h,
            tiles: vec![Tile::default(); (w * h) as usize],
            things: Vec::new(),
            buildings: Vec::new(),
            owner: Vec::new(),
            regions: Vec::new(),
            flow: Vec::new(),
            dim: None,
            shade: Vec::new(),
            mood: None,
            home: false,
            floor: 1,
        }
    }

    pub const fn has(&self, p: Point) -> bool {
        p.x >= 0 && p.y >= 0 && p.x < self.w && p.y < self.h
    }

    pub const fn index(&self, p: Point) -> usize {
        (p.y * self.w + p.x) as usize
    }

    pub fn tile(&self, p: Point) -> Option<&Tile> {
        if self.has(p) {
            self.tiles.get(self.index(p))
        } else {
            None
        }
    }

    pub fn tile_mut(&mut self, p: Point) -> Option<&mut Tile> {
        let i = self.index(p);
        if self.has(p) {
            self.tiles.get_mut(i)
        } else {
            None
        }
    }

    pub fn cell(&self, p: Point, t: Tri) -> Option<Cell> {
        self.tile(p).map(|x| x.cells[t as usize])
    }

    pub fn flow_at(&self, p: Point) -> Option<Dir8> {
        if self.has(p) {
            self.flow.get(self.index(p)).copied().flatten()
        } else {
            None
        }
    }

    /// The level of the liquid in any part of a tile.
    pub fn wet(&self, p: Point) -> Option<i8> {
        let cells = self.tile(p)?.cells;
        let liquid = |c: &&Cell| matches!(c.form, Form::Liquid { .. });
        cells.iter().find(liquid).map(|c| c.level)
    }

    /// All of the pool a tile lies in or, where it is dry, that lies beside it: what drains when a pool does.
    pub fn pool(&self, at: Point) -> Vec<Point> {
        let mut out: Vec<Point> = if self.wet(at).is_some() {
            vec![at]
        } else {
            let round = Dir8::ALL.iter().map(|d| at.step(*d));
            round.filter(|p| self.wet(*p).is_some()).collect()
        };
        let mut seen: std::collections::BTreeSet<_> = out.iter().map(|p| (p.y, p.x)).collect();
        let mut i = 0;
        while i < out.len() {
            let p = out[i];
            i += 1;
            for q in Dir8::CARDINAL.map(|d| p.step(d)) {
                if self.wet(q).is_some() && self.wet(q) == self.wet(p) && seen.insert((q.y, q.x)) {
                    out.push(q);
                }
            }
        }
        out
    }

    /// The height of the land at a point of the map, in tiers. None where there is none.
    pub fn surface(&self, x: f32, y: f32) -> Option<f32> {
        let p = Point::new(x.floor() as i32, y.floor() as i32);
        let (x, y) = (x - p.x as f32, y - p.y as f32);
        let t = match (x > y, x + y > 1.0) {
            (true, false) => Tri::N,
            (true, true) => Tri::E,
            (false, true) => Tri::S,
            (false, false) => Tri::W,
        };
        let c = self.tile(p)?.cells[t as usize];
        let up = match c.form {
            Form::Void => return None,
            // On the land these are drawn lower, and the ground before them goes on.
            Form::Wall { face: Dir8::N, .. } if self.kind == AreaKind::Surface => (y - 0.25) / 0.75,
            Form::Wall { face, row } => {
                let (dx, dy) = face.delta();
                // The half of a slanted one that lies toward its foot begins there.
                let near = i32::from(face.diagonal() && !Tri::toward(face).contains(&t));
                let foot = i32::from(row) - near + dx.max(0) + dy.max(0);
                (foot as f32 - dx as f32 * x - dy as f32 * y) / f32::from(self.wall_depth(face))
            }
            _ => 0.0,
        };
        Some(f32::from(c.level) + up.clamp(0.0, 1.0))
    }

    /// Tiles a wall of this area is deep per tier when it looks `face`.
    pub const fn wall_depth(&self, face: Dir8) -> u8 {
        match self.kind {
            AreaKind::Surface => {
                if face.southward() {
                    2
                } else {
                    1
                }
            }
            AreaKind::Cave | AreaKind::Built => 1,
        }
    }
}

/// A creature as the design it is grown from: the builder of creatures makes the same one from this, anywhere and as
/// often as wanted. Numbers are those of the content, as in the builder's own species.
#[derive(Clone, PartialEq, Debug)]
pub struct Grown {
    pub seed: u64,
    /// Which one of its kind.
    pub member: u64,
    pub plan: u16,
    pub way: u16,
    pub breed: Option<u16>,
    pub variant: Option<u16>,
    pub showdown: Option<u16>,
    pub rank: u8,
    pub threat: f32,
    /// The words its design has gathered, each as its key.
    pub words: Vec<u64>,
}

impl World {
    /// Whether a link is a door from room to room of one floor, which one sees through and walks through, and no way
    /// that takes one elsewhere: a hatch may well come up again on its own floor.
    pub fn next_room(&self, l: &Link) -> bool {
        /// Doors in a row through a thick wall.
        const NEAR: i32 = 4;
        let kind = self.areas.get(l.from.0 as usize).map(|a| a.kind);
        let (dx, dy) = (l.to.1.x - l.from.1.x, l.to.1.y - l.from.1.y);
        l.from.0 == l.to.0
            && kind != Some(AreaKind::Surface)
            && (dx == 0 || dy == 0)
            && dx.abs() + dy.abs() <= NEAR
    }
}

#[derive(Clone, Debug, Default)]
pub struct World {
    pub seed: u64,
    /// Area 0 is the surface.
    pub areas: Vec<Area>,
    pub links: Vec<Link>,
    pub start: Point,
    /// What to look at first, around the start: the north-west tile of a box, and how wide and high it is.
    pub sight: Option<(Point, (u16, u16))>,
    pub grown: Vec<Grown>,
    /// What those who tell of its people have to remember, in a form of their own.
    pub notes: Vec<u8>,
}
