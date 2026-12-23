//! What stands along streets, at doors and on squares. Nothing is ever put on a way, before a door, or so
//! that one could not walk around it.

use crate::lots::suits;
use crate::work::{ALIEN, BUILT, DOOR, PATH, SQUARE, STREET, THING, USED, VEIL, WAY, Work};
use content::settle::{Dressing, Spot};
use content::{Ref, Stands, Tag, Thing};
use core_::{Dir8, Form, Placed, Point, Rng};

/// How much there is of something with these leanings, for each place it could be.
pub fn share(d: &Dressing, wealth: f32, care: f32, words: &[Tag]) -> f32 {
    suits(&d.suits, d.other, words)
        * libm::expf(2.0 * (d.rich * (wealth - 0.5) + d.care * (care - 0.5)))
        / d.every
}

pub fn placed(thing: Ref<Thing>, at: Point, level: i8, seed: u64) -> Placed {
    Placed {
        thing: thing.index,
        at,
        level,
        facing: Dir8::S,
        span: (1, 1),
        seed,
        role: None,
    }
}

impl Work<'_> {
    fn size(&self, thing: Ref<Thing>) -> (i32, i32) {
        let t = &self.content.things[thing];
        (i32::from(t.size.0), i32::from(t.size.1))
    }

    fn wet_free(&self, x: i32, y: i32) -> bool {
        self.g.area.tile(self.world(x, y)).is_some_and(|t| {
            t.cells
                .iter()
                .all(|c| matches!(c.form, Form::Liquid { .. }))
        }) && !self.has(x, y, THING | WAY | ALIEN)
    }

    /// Puts a thing down if all its tiles are to be had. `but` are uses of a tile that do not matter.
    fn put(&mut self, r: &mut Rng, thing: Ref<Thing>, x: i32, y: i32, but: u16) -> bool {
        let (w, h) = self.size(thing);
        let wet = self.content.things[thing].stands == Stands::Liquid;
        let mut tiles = (y..y + h).flat_map(|y| (x..x + w).map(move |x| (x, y)));
        if !tiles.all(|(x, y)| {
            if wet {
                self.wet_free(x, y)
            } else {
                self.open(x, y, but)
            }
        }) {
            return false;
        }
        self.mark([x, y, x + w, y + h], THING);
        let level = self.g.level[self.tile(x, y).unwrap_or(0)];
        let level = if wet { self.site.level } else { level };
        let at = self.world(x, y);
        self.things.push(placed(thing, at, level, r.next_u64()));
        true
    }

    fn pick(d: &Dressing, r: &mut Rng) -> Option<Ref<Thing>> {
        r.weighted(d.things.iter().map(|t| f64::from(t.1)))
            .map(|i| d.things[i].0)
    }

    /// One, or several side by side.
    fn group(&mut self, r: &mut Rng, d: &Dressing, x: i32, y: i32, but: u16) {
        let n = d.group.0 + r.below(usize::from(d.group.1 - d.group.0) + 1) as u8;
        let mut x = x;
        for _ in 0..n {
            let Some(thing) = Self::pick(d, r) else {
                return;
            };
            if !self.put(r, thing, x, y, but) {
                return;
            }
            x += self.size(thing).0;
        }
    }

    pub fn dress(&mut self, gates: &[Point]) {
        const ORDER: [Spot; 13] = [
            Spot::Gate,
            Spot::Fork,
            Spot::Corner,
            Spot::Square,
            Spot::Door,
            Spot::Avenue,
            Spot::Front,
            Spot::Side,
            Spot::Dock,
            Spot::Shore,
            Spot::Street,
            Spot::Back,
            Spot::Green,
        ];
        let rng = self.rng.fork("dress");
        self.signs(&mut rng.fork("own"));
        self.heart(&mut rng.fork("heart"));
        let content = self.content;
        // Its own first, so that these get the best places.
        let all: Vec<(&str, &Dressing)> = self
            .own
            .iter()
            .map(|d| (d.name.as_str(), d))
            .chain(content.dressings.iter().map(|(_, name, d)| (name, d)))
            .collect();
        for spot in ORDER {
            for (name, d) in all.iter().filter(|d| d.1.at == spot) {
                let mut r = rng.fork(name);
                match spot {
                    Spot::Door | Spot::Front | Spot::Side | Spot::Back => self.at_houses(&mut r, d),
                    Spot::Square => self.about(&mut r, d),
                    Spot::Corner => self.corners(&mut r, d),
                    Spot::Avenue => self.avenue(&mut r, d),
                    Spot::Gate => {
                        for g in gates {
                            self.at_gate(&mut r, d, *g);
                        }
                    }
                    Spot::Heart | Spot::Road => {}
                    _ => self.along(&mut r, d),
                }
            }
        }
    }

    /// What belongs to the uses of buildings: signs, anvils, sails.
    fn signs(&mut self, r: &mut Rng) {
        for k in 0..self.houses.len() {
            let h = &self.houses[k];
            let Some(what) = h.purpose.map(|p| &self.content.uses[p]) else {
                continue;
            };
            let (ruin, front) = (h.building.ruin, h.fronts[0]);
            let (x, y) = self.local(front);
            if let Some(thing) = what.wall.filter(|_| ruin < 50) {
                let level = h.building.level;
                let at = Point::new(front.x, front.y - 1);
                self.things.push(placed(thing, at, level, r.next_u64()));
            }
            for (thing, likely) in &what.front {
                if !r.chance(f64::from(*likely) * (1.0 - f64::from(ruin) / 100.0)) {
                    continue;
                }
                let w = self.size(*thing).0;
                let mut spots = [x + 1, x - w, x + 2, x - w - 1, x + 3, x - w - 2];
                if r.chance(0.5) {
                    spots.chunks_mut(2).for_each(<[i32]>::reverse);
                }
                for x in spots {
                    // Before a wall, not before a recess.
                    let wall = (0..w).all(|k| self.has(x + k, y - 1, BUILT));
                    if wall && self.put(r, *thing, x, y, DOOR) {
                        break;
                    }
                }
            }
        }
    }

    /// The one thing in the middle of the square.
    fn heart(&mut self, r: &mut Rng) {
        let Some([x0, y0, x1, y1]) = self.square else {
            return;
        };
        let content = self.content;
        let all: Vec<&Dressing> = content
            .dressings
            .iter()
            .map(|d| d.2)
            .chain(self.own)
            .filter(|d| d.at == Spot::Heart)
            .collect();
        let of: Vec<f64> = all
            .iter()
            .map(|d| f64::from(share(d, self.site.wealth, self.site.care, &self.words)))
            .collect();
        let Some(thing) = r.weighted(of).and_then(|i| Self::pick(all[i], r)) else {
            return;
        };
        let (w, h) = self.size(thing);
        let (x, y) = ((x0 + x1 - w) / 2, (y0 + y1 - h) / 2);
        // Two tiles to walk by on every side.
        if x - x0 >= 2 && y - y0 >= 2 && x1 - x - w >= 2 && y1 - y - h >= 1 {
            self.put(r, thing, x, y, WAY | DOOR);
        }
    }

    /// The corners of the square, all alike, as far as no way comes in there.
    fn corners(&mut self, r: &mut Rng, d: &Dressing) {
        let Some([x0, y0, x1, y1]) = self.square else {
            return;
        };
        let much = share(d, self.site.wealth, self.site.care, &self.words);
        if !r.chance(f64::from(much)) {
            return;
        }
        let Some(thing) = Self::pick(d, r) else {
            return;
        };
        let (w, h) = self.size(thing);
        for (x, y, dx, dy) in [
            (x0, y0, 1, 1),
            (x1 - w, y0, -1, 1),
            (x0, y1 - h, 1, -1),
            (x1 - w, y1 - h, -1, -1),
        ] {
            // Further in where the corner is cut or a way comes in. Where a path ends, its last tile belongs to the
            // square.
            let free = |k: &i32| {
                let (x, y) = (x + k * dx, y + k * dy);
                let came = self.has(x, y, USED)
                    || Dir8::CARDINAL.iter().any(|d| {
                        let (dx, dy) = d.delta();
                        self.has(x + dx, y + dy, STREET | PATH | DOOR)
                    });
                self.square_cells.contains(&(self.world(x, y), 15)) && !came
            };
            if let Some(k) = (0..4).find(free) {
                self.put(r, thing, x + k * dx, y + k * dy, SQUARE);
            }
        }
    }

    /// Whether something would shine where another light does already.
    fn is_bright(&self, thing: Ref<Thing>, x: i32, y: i32) -> bool {
        let shines = |t: Ref<Thing>| {
            let t = &self.content.things[t];
            // Not what goes out when somebody goes home.
            t.light.is_some() && !t.posts.iter().any(|p| p.keeps)
        };
        let p = self.world(x, y);
        shines(thing)
            && self.things.iter().any(|t| {
                (t.at.x - p.x).abs().max((t.at.y - p.y).abs()) < 5 && shines(Ref::new(t.thing))
            })
    }

    /// Along each main street in town, side by side in turn.
    fn avenue(&mut self, r: &mut Rng, d: &Dressing) {
        let much = share(d, self.site.wealth, self.site.care, &self.words);
        if much <= 0.0 {
            return;
        }
        // Nobody lights every stone, however rich.
        let (every, far) = ((1.0 / much).max(4.0), 1.2 * self.core + 4.0);
        let lines: Vec<Vec<(i32, i32)>> = self
            .streets
            .iter()
            .filter(|s| s.main)
            .map(|s| s.line.at.iter().map(|p| self.local(*p)).collect())
            .collect();
        for line in lines {
            let mut gone = every * r.unit() as f32;
            let mut side = if r.chance(0.5) { 1 } else { -1 };
            for step in line.windows(2) {
                let ((x, y), (dx, dy)) = (step[1], (step[1].0 - step[0].0, step[1].1 - step[0].1));
                gone += libm::hypotf(dx as f32, dy as f32);
                if gone < every || self.out(x, y) > far {
                    continue;
                }
                let mut spots: Vec<(i32, i32)> = (-3..=3)
                    .flat_map(|b| (-3..=3).map(move |a| (a, b)))
                    .filter(|(a, b)| (dx * b - dy * a) * side > 0)
                    .filter(|(a, b)| {
                        self.open(x + a, y + b, 0) && self.beside(x + a, y + b, STREET)
                    })
                    .collect();
                spots.sort_by_key(|(a, b)| (a * a + b * b, *a, *b));
                let Some(thing) = Self::pick(d, r) else {
                    return;
                };
                if self.is_bright(thing, x, y) {
                    gone = 0.5 * every;
                    continue;
                }
                // Where there is no room on this side, a little further on.
                if spots
                    .iter()
                    .any(|(a, b)| self.put(r, thing, x + a, y + b, 0))
                {
                    (gone, side) = (0.0, -side);
                }
            }
        }
    }

    /// About the square, each with free ground all around it.
    fn about(&mut self, r: &mut Rng, d: &Dressing) {
        let Some([x0, y0, x1, y1]) = self.square else {
            return;
        };
        let much = share(d, self.site.wealth, self.site.care, &self.words);
        let n = r.poisson(f64::from(much * ((x1 - x0) * (y1 - y0)) as f32));
        for _ in 0..n {
            let Some(thing) = Self::pick(d, r) else {
                return;
            };
            let (w, h) = self.size(thing);
            let mut spots = Vec::new();
            for y in y0 + 1..y1 - h {
                for x in x0 + 1..x1 - w {
                    let free = (y..y + h).all(|y| {
                        (x..x + w).all(|x| {
                            self.has(x, y, SQUARE) && !self.has(x, y, STREET | PATH | DOOR)
                        })
                    });
                    let around = (y - 1..=y + h).all(|y| {
                        (x - 1..=x + w).all(|x| self.has(x, y, SQUARE) && !self.has(x, y, THING))
                    });
                    if free && around {
                        spots.push((x, y));
                    }
                }
            }
            let Some((x, y)) = r.pick(&spots).copied() else {
                return;
            };
            self.put(r, thing, x, y, SQUARE);
        }
    }

    fn at_houses(&mut self, r: &mut Rng, d: &Dressing) {
        for k in 0..self.houses.len() {
            let h = &self.houses[k];
            let Some(what) = h.purpose.map(|p| &self.content.uses[p]) else {
                continue;
            };
            let mut words = self.words.clone();
            words.extend(what.tags.iter().cloned());
            // What a house is counts before where it is.
            let own = d
                .suits
                .iter()
                .any(|(w, _)| what.tags.iter().any(|t| t.0 == w.0));
            let words = if own { &what.tags } else { &words };
            let much = share(d, self.site.wealth, self.site.care, words);
            let mut r = r.nth(k as u64);
            if !r.chance(f64::from(much)) {
                continue;
            }
            let b = &h.building;
            let (x, y) = self.local(b.at);
            let (w, deep) = (i32::from(b.w), i32::from(b.h));
            let (door, front) = self.local(h.fronts[0]);
            if d.at == Spot::Door && b.ruin > 0 {
                continue;
            }
            let mut spots: Vec<(i32, i32)> = match d.at {
                // Before a wall, not before a recess.
                // As close as signs leave room for.
                Spot::Door => [door - 1, door + 1, door - 2, door + 2]
                    .into_iter()
                    .filter(|x| self.has(*x, front - 1, BUILT))
                    .map(|x| (x, front))
                    .collect(),
                Spot::Front => (x..x + w)
                    .filter(|x| (x - door).abs() > 1)
                    .filter_map(|x| {
                        (y + 1..=y + deep)
                            .find(|y| self.has(x, y - 1, BUILT) && !self.has(x, *y, BUILT))
                            .map(|y| (x, y))
                    })
                    .collect(),
                Spot::Side => (y + 1..y + deep)
                    .flat_map(|y| [(x - 1, y), (x + w, y)])
                    .collect(),
                // As near behind it as one sees it past the roof.
                _ => (x..x + w)
                    .filter_map(|x| {
                        let mut rows = (y - 8..y).rev();
                        rows.find(|y| !self.has(x, *y, VEIL)).map(|y| (x, y))
                    })
                    .collect(),
            };
            let but = match d.at {
                Spot::Door => DOOR,
                _ => 0,
            };
            // From a random one on, the first that has room.
            let from = r.below(spots.len().max(1));
            if d.at != Spot::Door {
                spots.rotate_left(from);
            } else if from % 2 == 1 {
                spots.reverse();
                spots.sort_by_key(|s| (s.0 - door).abs());
            }
            for (x, y) in spots {
                let before = self.things.len();
                self.group(&mut r, d, x, y, but);
                if self.things.len() > before {
                    break;
                }
            }
        }
    }

    fn at_gate(&mut self, r: &mut Rng, d: &Dressing, gate: Point) {
        let much = share(d, self.site.wealth, self.site.care, &self.words);
        if !r.chance(f64::from(much)) {
            return;
        }
        let (x, y) = self.local(gate);
        let mut spots: Vec<(i32, i32)> = (-4..4)
            .flat_map(|b| (-4..4).map(move |a| (a, b)))
            .filter(|(a, b)| self.beside(x + a, y + b, STREET))
            .collect();
        spots.sort_by_key(|(a, b)| (a * a + b * b, *a, *b));
        let Some(thing) = Self::pick(d, r) else {
            return;
        };
        let mut first: Option<(i32, i32)> = None;
        for (a, b) in spots {
            // The second on the other side of the way.
            let across = first
                .is_none_or(|(c, e)| (2 * a + 1) * (2 * c + 1) + (2 * b + 1) * (2 * e + 1) < 0);
            if across && self.put(r, thing, x + a, y + b, 0) {
                if first.is_some() || d.group.1 < 2 {
                    return;
                }
                first = Some((a, b));
            }
        }
    }

    fn beside(&self, x: i32, y: i32, what: u16) -> bool {
        Dir8::CARDINAL
            .iter()
            .any(|d| self.has(x + d.delta().0, y + d.delta().1, what))
    }

    /// Everything that goes by how many tiles there are for it.
    fn along(&mut self, r: &mut Rng, d: &Dressing) {
        let much = share(d, self.site.wealth, self.site.care, &self.words);
        if much <= 0.0 {
            return;
        }
        let forks: Vec<(i32, i32)> = self
            .streets
            .iter()
            .filter(|s| !s.road)
            .map(|s| self.local(s.line.at[0]))
            .collect();
        let docks: Vec<(i32, i32)> = self.docks.iter().map(|p| self.local(p.at)).collect();
        let near = |of: &[(i32, i32)], x: i32, y: i32, far: i32| {
            of.iter()
                .any(|(a, b)| (a - x).abs() <= far && (b - y).abs() <= far)
        };
        let far = 1.7 * self.core + 6.0;
        let mut spots: Vec<(u64, i32, i32)> = Vec::new();
        for y in 1..self.g.h - 1 {
            for x in 1..self.g.w - 1 {
                if self.out(x, y) > far {
                    continue;
                }
                let good = match d.at {
                    Spot::Street => self.open(x, y, 0) && self.beside(x, y, STREET),
                    Spot::Fork => {
                        self.open(x, y, 0) && self.beside(x, y, STREET) && near(&forks, x, y, 3)
                    }
                    Spot::Shore => {
                        self.open(x, y, 0)
                            && Dir8::CARDINAL
                                .iter()
                                .any(|k| self.wet_free(x + k.delta().0, y + k.delta().1))
                    }
                    Spot::Dock => {
                        near(&docks, x, y, 6) && (self.wet_free(x, y) || self.open(x, y, 0))
                    }
                    _ => {
                        self.open(x, y, 0)
                            && !self.beside(x, y, WAY)
                            && !self.sums.bare([x - 7, y - 7, x + 8, y + 8])
                    }
                };
                if good {
                    spots.push((r.at(x, y).next_u64(), x, y));
                }
            }
        }
        let n = match d.at {
            // For each fork or dock, not for each tile about it.
            Spot::Fork => r.poisson(f64::from(much) * forks.len() as f64),
            Spot::Dock => r.poisson(f64::from(much) * docks.len() as f64),
            _ => r.poisson(f64::from(much) * spots.len() as f64),
        };
        spots.sort_unstable();
        let apart = (0.55 * d.every.min(12.0)) as i32;
        let mut done: Vec<(i32, i32)> = Vec::new();
        for (_, x, y) in spots {
            if done.len() >= n {
                break;
            }
            let bright = d.at == Spot::Street && self.is_bright(d.things[0].0, x, y);
            if near(&done, x, y, apart) || bright {
                continue;
            }
            let before = self.things.len();
            self.group(r, d, x, y, 0);
            if self.things.len() > before {
                done.push((x, y));
            }
        }
    }
}
