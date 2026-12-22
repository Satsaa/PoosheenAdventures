//! Rooms as machines.
//!
//! A puzzle is not picked from templates. [`compose`](Kit::compose) begins with a room that is solved at a
//! glance and grows it by [`Twist`](content::Twist)s, each of which breaks what one would do first. Twists
//! name sorts of things, never things: any [`Mechanism`](content::Mechanism) of the content fills them whose
//! triggers and effects fit and whose abilities the player has. After each twist the room is searched state
//! by state ([`prove`]): it must be solvable, nobody may ever be stuck in it, and all in it must be needed.
//! How it plays is measured, and leads the choice: whether the obvious plan fails, whether things are used
//! twice, whether something open must be shut again, and how seldom luck gets one through.
//!
//! What holds in every room:
//! - Leaving by the entrance and falling into the void put the room back as it was.
//! - Who carries something cannot use anything else, nor swim.
//! - A block pushed off a ledge lies below. One pushed into a gap is gone until the room is entered again.
//!   None goes onto floor that gives way or into a doorway.
//! - What must be done in an order does nothing before one has been where the order is shown.
//! - Timed things run while one walks, [`PACE`] tiles a second.

mod compose;
mod draft;
pub mod machine;
pub mod mask;
pub mod prove;

pub use compose::{Ask, Kit};
pub use prove::Proof;

use content::{Ability, Content, Ref, Thing};
use core_::{Area, AreaKind, Cell, Dir8, Form, Placed, Point, Tile, Tri};
use mask::{Mask, SIDE, Sides, Spot, point, spot};

/// Tiles walked in a second, for all that is timed. A little less than the hero's best, so that nothing
/// needs perfect running.
pub const PACE: f32 = 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ground {
    Wall,
    Floor,
    Void,
    Liquid,
    /// Floor one tier above the rest.
    Ledge,
    /// The wall of a ledge, one tile deep: lower floor on one side, the ledge on the other.
    Cliff,
}

impl Ground {
    pub const fn walkable(self) -> bool {
        matches!(self, Self::Floor | Self::Ledge)
    }
}

/// The bare room a puzzle goes into.
#[derive(Clone, Debug)]
pub struct Room {
    pub w: i32,
    pub h: i32,
    ground: Vec<Ground>,
    sides: Sides,
    /// Tiles where a diagonal wall leaves only part of the floor. One walks there, but nothing stands there.
    cut: Mask,
    /// Where one comes in.
    pub entrance: Point,
    /// Other ways out that must stay as easy to get to as the entrance.
    pub free: Vec<Point>,
    /// What the puzzle guards: a doorway or the place of a prize.
    pub goal: Point,
    /// Whether walls may be put up inside.
    pub walls: bool,
}

impl Room {
    /// From text: `#` wall, `.` floor, `~` water, space void, `^` ledge, `%` its wall, `I` entrance, `G` goal, `O` another way out.
    ///
    /// # Panics
    /// When it has no `I` or `G` or is larger than 32 by 32.
    pub fn parse(text: &str) -> Self {
        let rows: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        let (h, w) = (rows.len(), rows.iter().map(|r| r.len()).max().unwrap_or(0));
        assert!(w <= SIDE as usize && h <= SIDE as usize);
        let mut ground = vec![Ground::Void; w * h];
        let (mut entrance, mut goal, mut free) = (None, None, vec![]);
        for (y, r) in rows.iter().enumerate() {
            for (x, c) in r.chars().enumerate() {
                let p = Point::new(x as i32, y as i32);
                match c {
                    'I' => entrance = Some(p),
                    'G' => goal = Some(p),
                    'O' => free.push(p),
                    _ => {}
                }
                ground[y * w + x] = match c {
                    '#' => Ground::Wall,
                    '~' => Ground::Liquid,
                    ' ' => Ground::Void,
                    '^' => Ground::Ledge,
                    '%' => Ground::Cliff,
                    _ => Ground::Floor,
                };
            }
        }
        Self {
            w: w as i32,
            h: h as i32,
            ground,
            sides: Sides::ALL,
            cut: Mask::NONE,
            entrance: entrance.expect("an entrance"),
            free,
            goal: goal.expect("a goal"),
            walls: true,
        }
    }

    /// The part of an area whose north-west tile is `corner`. Floor counts at the level of the entrance
    /// and, as a ledge, one above; any other level is as good as wall. `None` when it is larger than 32 by 32 tiles or the entrance or
    /// goal is no floor. Give rooms larger than that in parts.
    pub fn from_area(
        area: &Area,
        corner: Point,
        size: (i32, i32),
        entrance: Point,
        goal: Point,
        free: &[Point],
    ) -> Option<Self> {
        if size.0 > SIDE || size.1 > SIDE {
            return None;
        }
        let level = area.tile(entrance)?.whole()?.level;
        let raised = |p: Point| {
            let c = area.tile(p).and_then(Tile::whole);
            c.is_some_and(|c| c.form == Form::Floor && c.level == level + 1)
        };
        let edge = |p: Point| {
            let wall = area.tile(p).and_then(Tile::whole);
            wall.is_some_and(|c| matches!(c.form, Form::Wall { .. }) && c.level == level)
                && Dir8::CARDINAL.iter().any(|d| raised(p.step(*d)))
        };
        let floor = |p: Point, t: Tri| {
            area.cell(p, t)
                .is_some_and(|c| c.form == Form::Floor && c.level == level)
        };
        let mut room = Self {
            w: size.0,
            h: size.1,
            ground: Vec::new(),
            sides: Sides::ALL,
            cut: Mask::NONE,
            entrance: Point::new(entrance.x - corner.x, entrance.y - corner.y),
            goal: Point::new(goal.x - corner.x, goal.y - corner.y),
            free: free
                .iter()
                .map(|p| Point::new(p.x - corner.x, p.y - corner.y))
                .collect(),
            walls: area.kind == AreaKind::Built,
        };
        for y in 0..size.1 {
            for x in 0..size.0 {
                let p = Point::new(corner.x + x, corner.y + y);
                let here = spot(Point::new(x, y));
                let dry = Tri::ALL.iter().filter(|t| floor(p, **t)).count();
                let opposite =
                    floor(p, Tri::N) && floor(p, Tri::S) || floor(p, Tri::E) && floor(p, Tri::W);
                room.ground.push(match area.tile(p).map(Tile::whole) {
                    _ if dry > 0 && (dry > 2 || !opposite) => Ground::Floor,
                    _ if raised(p) => Ground::Ledge,
                    _ if edge(p) => Ground::Cliff,
                    Some(Some(c)) if c.form == Form::Void => Ground::Void,
                    Some(Some(c)) if matches!(c.form, Form::Liquid { .. }) && c.level <= level => {
                        Ground::Liquid
                    }
                    _ => Ground::Wall,
                });
                if dry > 0 && dry < 4 {
                    room.cut.add(here);
                }
                for (d, a, b) in [(Dir8::E, Tri::E, Tri::W), (Dir8::S, Tri::S, Tri::N)] {
                    let q = p.step(d);
                    let partly = |p, t| {
                        (1..4).contains(&Tri::ALL.iter().filter(|t| floor(p, **t)).count())
                            && !floor(p, t)
                    };
                    if partly(p, a) || partly(q, b) {
                        match d {
                            Dir8::E => room.sides.east.drop(here),
                            _ => room.sides.south.drop(here),
                        }
                    }
                }
            }
        }
        let good = |p: Point| room.at(p) == Ground::Floor;
        (good(room.entrance) && good(room.goal)).then_some(room)
    }

    pub fn at(&self, p: Point) -> Ground {
        if p.x < 0 || p.y < 0 || p.x >= self.w || p.y >= self.h {
            Ground::Wall
        } else {
            self.ground[(p.y * self.w + p.x) as usize]
        }
    }

    fn set(&mut self, s: Spot, g: Ground) {
        let p = point(s);
        self.ground[(p.y * self.w + p.x) as usize] = g;
    }

    /// Everything one can stand on, of either tier.
    pub(crate) fn floor(&self) -> Mask {
        self.all(Ground::Floor).or(&self.all(Ground::Ledge))
    }

    fn all(&self, g: Ground) -> Mask {
        (0..self.h)
            .flat_map(|y| (0..self.w).map(move |x| Point::new(x, y)))
            .filter(|p| self.at(*p) == g)
            .map(spot)
            .collect()
    }
}

/// A mechanism, or anything else, put into a room.
#[derive(Clone, Debug)]
pub struct Part {
    pub thing: Ref<Thing>,
    pub at: Point,
    pub facing: Dir8,
    /// The tiles it acts on: the gap a bridge spans, the pool a sluice drains. Its own tile otherwise.
    pub tiles: Vec<Point>,
    /// The signal it answers, and whether to that being on or off.
    pub hears: Option<(u8, bool)>,
    /// The signal it is a source of.
    pub tells: Option<u8>,
    /// Its turn, among parts to be set in order.
    pub turn: u8,
    /// The sign it carries, among parts to be set in order: what a player tells them apart by.
    pub mark: u8,
    /// Signs it shows, first to last. A plaque, a mosaic or the like.
    pub shows: Vec<u8>,
    /// Looks like the floor around it that gives way, and does not.
    pub firm: bool,
    /// Whether it starts out set.
    pub set: bool,
    /// Parts that make one idea together share a number.
    pub group: u8,
}

/// A finished room. Signals are numbered; each is on when all its sources are set, or, for sources that
/// flip, when an odd number is. Sources that fall back in time stay when several are all set at once.
#[derive(Clone, Debug)]
pub struct Puzzle {
    /// The room with its ground changed.
    pub room: Room,
    pub parts: Vec<Part>,
    /// What the player was taken to have.
    pub have: Vec<Ref<Ability>>,
    pub proof: Proof,
    /// How good the composer thinks it is, for comparing. See `worth` there.
    pub worth: f32,
    /// The twists it grew by.
    pub twists: Vec<String>,
}

impl Puzzle {
    /// The solution as sentences.
    pub fn solution(&self, content: &Content) -> Vec<String> {
        self.proof
            .solution
            .iter()
            .map(|a| a.tell(content, &self.parts))
            .collect()
    }

    /// Writes ground and parts into an area. `make` turns ground of the puzzle into a cell of the area. The
    /// level of a ledge, and level and face of the walls around it, are set here.
    pub fn apply(&self, area: &mut Area, corner: Point, seed: u64, make: impl Fn(Ground) -> Cell) {
        let place = |p: Point| Point::new(p.x + corner.x, p.y + corner.y);
        let area_level = area
            .tile(place(self.room.entrance))
            .map_or(0, |t| t.cells[0].level);
        for y in 0..self.room.h {
            for x in 0..self.room.w {
                let p = Point::new(x, y);
                let new = self.room.at(p);
                let Some(t) = area.tile_mut(place(p)) else {
                    continue;
                };
                let old = match t.whole().map(|c| c.form) {
                    Some(Form::Floor) => {
                        if t.cells[0].level > area_level {
                            Ground::Ledge
                        } else {
                            Ground::Floor
                        }
                    }
                    Some(Form::Void) => Ground::Void,
                    Some(Form::Liquid { .. }) => Ground::Liquid,
                    _ => Ground::Wall,
                };
                // What rises beside a ledge rises from it.
                let beside = |g| {
                    Dir8::ALL
                        .into_iter()
                        .filter(move |d| self.room.at(p.step(*d)) == g)
                };
                let old = if new == Ground::Wall && beside(Ground::Ledge).next().is_some() {
                    let low = |d| self.room.at(p.step(d)) == Ground::Floor;
                    if !Dir8::CARDINAL.into_iter().any(low) {
                        for c in &mut t.cells {
                            c.level = area_level + 1;
                        }
                    }
                    new
                } else {
                    old
                };
                if old != new && !self.room.cut.has(spot(p)) {
                    let mut cell = make(new);
                    if new == Ground::Ledge {
                        cell.level = area_level + 1;
                    }
                    if new == Ground::Cliff {
                        // It looks away from the ledge, at corners from both of its sides.
                        let up = Dir8::CARDINAL.into_iter().chain(Dir8::ALL);
                        let up = up
                            .into_iter()
                            .find(|d| self.room.at(p.step(*d)) == Ground::Ledge);
                        let face = up.unwrap_or(Dir8::N).opposite();
                        cell.form = Form::Wall { face, row: 0 };
                        cell.level = area_level;
                    }
                    *t = Tile::all(cell);
                }
            }
        }
        for (i, part) in self.parts.iter().enumerate() {
            let (mut lo, mut hi) = (part.at, part.at);
            for t in &part.tiles {
                lo = Point::new(lo.x.min(t.x), lo.y.min(t.y));
                hi = Point::new(hi.x.max(t.x), hi.y.max(t.y));
            }
            area.things.push(Placed {
                thing: part.thing.index,
                at: place(lo),
                level: area_level + i8::from(self.room.at(part.at) == Ground::Ledge),
                facing: part.facing,
                span: ((hi.x - lo.x + 1) as u16, (hi.y - lo.y + 1) as u16),
                seed: seed.wrapping_add(i as u64),
                role: part.hears.map(|h| h.0).or(part.tells).map(u32::from),
            });
        }
    }
}
