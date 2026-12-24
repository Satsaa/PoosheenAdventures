//! Ground that rises out of a liquid and goes under it again. Below is always the liquid with its banks; the dry
//! ground is laid over it, so many pixels further down the picture as it has sunk, until the liquid closes over it.

use super::Scene;
use crate::frame::{CHUNK, Piece, Raised};
use content::{Content, Effect, Ref, Stands};
use core_::{Area, Form, Point, Tile, Tri};
use std::collections::BTreeMap;

/// Seconds it takes all the way, then until the last ring on the liquid is gone, or all is dry.
const MOVES: f32 = 1.4;
const RINGS: f32 = 1.3;
const DRIES: f32 = 4.0;
/// Tiles below the liquid's surface at which nothing is seen of it any more.
const UNDER: f32 = 0.3;

/// One tile of it.
#[derive(Clone)]
struct Tidal {
    dry: Tile,
    rises: bool,
    /// How far up it was when it last changed its way, 0 to 1, and how wet.
    from: f32,
    moist: f32,
    /// When that was, or none while its pictures are still being made.
    since: Option<f64>,
    /// Pixels its banks stand over the liquid, and how far down it goes.
    bank: f32,
    deep: f32,
    foam: u16,
    /// The liquid triangles of it, and of the tile south of it: there only it shows as it sinks.
    own: u8,
    south: u8,
}

struct Now {
    up: f32,
    moist: f32,
    /// Seconds since it has arrived, less than 0 on the way.
    rests: f32,
}

impl Tidal {
    fn now(&self, now: f64) -> Now {
        let Some(since) = self.since else {
            return Now {
                up: self.from,
                moist: self.moist,
                rests: -1.0,
            };
        };
        let went = ((now - since) as f32).max(0.0);
        let (way, sign) = if self.rises {
            (1.0 - self.from, 1.0)
        } else {
            (self.from, -1.0)
        };
        let rests = went - way * MOVES;
        Now {
            up: (self.from + sign * went / MOVES).clamp(0.0, 1.0),
            moist: if self.rises && rests > 0.0 {
                (self.moist - rests / DRIES).max(0.0)
            } else {
                self.moist
            },
            rests,
        }
    }

    fn is_over(&self, now: f64) -> bool {
        let lasts = if self.rises {
            DRIES * self.moist
        } else {
            RINGS
        };
        self.now(now).rests >= lasts
    }

    /// Pixels it lies lower than when it is up.
    fn down(&self, up: f32) -> f32 {
        (1.0 - up) * (self.bank + self.deep)
    }

    /// How much of it the liquid has closed over, 0 to 1.
    fn drowned(&self, up: f32) -> f32 {
        ((self.down(up) - self.bank) / self.deep).clamp(0.0, 1.0)
    }

    /// Goes the other way from where it is.
    fn turns(&mut self, rises: bool, since: Option<f64>, now: f64) {
        let is = self.now(now);
        // What has been under comes out wet.
        self.moist = if self.drowned(is.up) > 0.0 {
            1.0
        } else {
            is.moist
        };
        (self.from, self.rises, self.since) = (is.up, rises, since);
    }
}

#[derive(Default)]
pub(super) struct Tide {
    /// By row and column.
    tiles: BTreeMap<(i32, i32), Tidal>,
    /// What parts of puzzles have made of the ground so far.
    pub(super) made: Vec<(Point, Tile)>,
    /// The pictures of the dry ground, each with its tile.
    pieces: Vec<((i32, i32), Piece)>,
    /// As it is just now.
    pub(super) shown: Vec<Raised>,
    /// Counts up whenever something begins to move that has to be there first.
    pub(super) turn: u64,
}

const fn key(p: Point) -> (i32, i32) {
    (p.y, p.x)
}

/// The liquid triangles of a tile, a bit each by [`Tri`].
fn liquid(t: &Tile) -> u8 {
    let wet = |i: &Tri| matches!(t.cells[*i as usize].form, Form::Liquid { .. });
    let all = Tri::ALL.into_iter().filter(wet);
    all.fold(0, |m, i| m | 1 << i as u8)
}

impl Tide {
    pub(super) fn moves(&self, p: Point) -> bool {
        self.tiles.contains_key(&key(p))
    }

    /// Takes in what parts of puzzles make of the ground from now on. Without a moment all is there at once.
    /// `waits` says that pictures take their time.
    pub(super) fn follow(
        &mut self,
        (own, content): (&Area, &Content),
        made: Vec<(Point, Tile)>,
        now: Option<f64>,
        waits: bool,
        px: i32,
    ) {
        let old = std::mem::replace(&mut self.made, made);
        let tiles = |all: &[(Point, Tile)]| -> BTreeMap<(i32, i32), Tile> {
            all.iter().map(|(p, t)| (key(*p), *t)).collect()
        };
        let (old, new) = (tiles(&old), tiles(&self.made));
        let since = now.filter(|_| !waits);
        let mut some = false;
        for k in old
            .keys()
            .chain(new.keys().filter(|k| !old.contains_key(k)))
        {
            let Some(is) = own.tile(Point::new(k.1, k.0)) else {
                continue;
            };
            let (a, b) = (old.get(k).unwrap_or(is), new.get(k).unwrap_or(is));
            if a == b {
                continue;
            }
            let Some(now) = now else {
                self.tiles.remove(k);
                continue;
            };
            let (wa, wb) = (liquid(a), liquid(b));
            let rises = wb & !wa == 0;
            // Anything but a liquid that becomes ground, or ground that becomes one, has a way of its own to do so.
            let dry = if rises { b } else { a };
            let turns = |i: &Tri| (wa ^ wb) >> *i as u8 & 1 == 1;
            let firm = Tri::ALL.into_iter().filter(turns);
            let mut firm = firm.map(|i| dry.cells[i as usize].form);
            if wa == wb || !rises && wa & !wb != 0 || !firm.all(|f| f == Form::Floor) {
                self.tiles.remove(k);
                continue;
            }
            some = true;
            if let Some(t) = self.tiles.get_mut(k) {
                t.turns(rises, since, now);
                continue;
            }
            let (low, dry) = if rises { (a, *b) } else { (b, *a) };
            let bit = (wa ^ wb).trailing_zeros() as usize;
            let known = |m: u16| {
                let known = usize::from(m) < content.materials.len();
                known.then(|| &content.materials[Ref::new(m)])
            };
            let wet = low.cells[bit].material;
            let foam = known(wet).map_or(0, |m| {
                m.liquid
                    .and_then(|l| l.foam)
                    .map_or(m.ramp.index, |f| f.index)
            });
            let bank = known(dry.cells[bit].material).map_or(0.0, |m| m.bank);
            let up = if rises { 0.0 } else { 1.0 };
            let t = Tidal {
                dry,
                rises,
                from: up,
                moist: 1.0 - up,
                since,
                bank: (bank * px as f32).round(),
                deep: (UNDER * px as f32).max(1.0),
                foam,
                own: wa ^ wb,
                south: 0,
            };
            self.tiles.insert(*k, t);
        }
        self.turn += u64::from(some);
    }

    /// Finds the pictures of the dry ground. `low` is the area as it lies below, `high` as it is with all up.
    fn lay(
        &mut self,
        low: &Area,
        high: &Area,
        px: i32,
        pieces: impl Fn(&Area, Point) -> Vec<Piece>,
    ) {
        for (k, t) in &mut self.tiles {
            t.south = low.tile(Point::new(k.1, k.0 + 1)).map_or(0, liquid);
        }
        let mut chunks: Vec<(i32, i32)> = self
            .tiles
            .keys()
            .map(|k| (k.0.div_euclid(CHUNK), k.1.div_euclid(CHUNK)))
            .collect();
        chunks.sort_unstable();
        chunks.dedup();
        self.pieces.clear();
        for (y, x) in chunks {
            for p in pieces(high, Point::new(x, y)) {
                let at = (p.at.y.div_euclid(px), p.at.x.div_euclid(px));
                let flat = p.layer < tiles::Layer::Support as u8 && p.stands.is_none();
                if flat && self.tiles.contains_key(&at) {
                    self.pieces.push((at, p));
                }
            }
        }
        // As the ground itself is drawn: layer over layer, each in the order it came in.
        self.pieces.sort_by_key(|(_, p)| p.layer);
    }

    /// Everything as it is at a moment.
    fn show(&mut self, now: f64) {
        self.shown.clear();
        self.shown
            .extend(self.pieces.iter().filter_map(|(k, piece)| {
                let t = self.tiles.get(k)?;
                let n = t.now(now);
                Some(Raised {
                    piece: *piece,
                    down: t.down(n.up).round() as u8,
                    drowned: t.drowned(n.up),
                    rings: (!t.rises && n.rests >= 0.0).then(|| (n.rests / RINGS).min(1.0)),
                    moist: n.moist,
                    foam: t.foam,
                    own: t.own,
                    south: t.south,
                })
            }));
    }
}

/// What a thing needs below it, if it cannot do without.
fn needs(content: &Content, thing: u16) -> Option<bool> {
    if content.grown_of(thing).is_some() {
        return Some(false);
    }
    let thing = content.things.iter().nth(usize::from(thing))?.2;
    // What makes the ground it is on, or reaches over where there is none, needs none.
    let makes = |e: &Effect| matches!(e, Effect::Spans | Effect::Crumbles { .. });
    if thing.mechanism.iter().any(|m| m.does.iter().any(makes)) {
        return None;
    }
    match thing.stands {
        Stands::Floor => Some(false),
        Stands::Liquid => Some(true),
        _ => None,
    }
}

impl Scene {
    /// Lays the dry ground over the liquid, wherever one of them is on its way to the other.
    pub(super) fn lay_tide(&mut self) {
        let mut tide = std::mem::take(&mut self.tide);
        if tide.tiles.is_empty() {
            tide.pieces.clear();
        } else {
            let mut high = self.area().clone();
            for (k, t) in &tide.tiles {
                if let Some(own) = high.tile_mut(Point::new(k.1, k.0)) {
                    *own = t.dry;
                }
            }
            let art = &self.studio.art;
            tide.lay(self.area(), &high, art.px(), |a, c| art.pieces(a, c));
        }
        self.tide = tide;
    }

    /// Takes the ground and what stands on it up to a moment.
    pub(super) fn ebb(&mut self, now: f64) {
        if self.seen.load(std::sync::atomic::Ordering::Relaxed) >= self.tide.turn {
            for t in self.tide.tiles.values_mut() {
                t.since.get_or_insert(now);
            }
        }
        let before = self.tide.tiles.len();
        self.tide.tiles.retain(|_, t| !t.is_over(now));
        if self.tide.tiles.len() != before {
            self.lay(Some(now));
        }
        self.tide.show(now);
        self.float(now);
    }

    /// Nothing floats. What needs firm ground, or a liquid, is only there while there is some where it stands: it goes
    /// down with ground that sinks until the liquid closes over it, and comes up with it again. What was never on such
    /// a tile is not looked at.
    fn float(&mut self, now: f64) {
        let mut were = Vec::new();
        for k in std::mem::take(&mut self.afloat) {
            if self.things[k].lost {
                were.push(k);
            }
            (self.things[k].lost, self.things[k].sunk) = (false, 0);
        }
        if self.turned.is_none() && self.tide.tiles.is_empty() && !self.rig.drains() {
            if !were.is_empty() {
                self.memory.forget();
            }
            return;
        }
        let own = &self.world.areas[self.index];
        let px = self.studio.art.px();
        let mut changes: std::collections::BTreeSet<(i32, i32)> =
            self.rig.pools().map(key).collect();
        changes.extend(self.turn.0.iter().map(|t| key(t.0)));
        changes.extend(self.tide.tiles.keys());
        let state = |at: Point| {
            if let Some(t) = self.tide.tiles.get(&key(at)) {
                let up = t.now(now).up;
                let wet = t.drowned(up) > 0.5;
                return (wet, !wet, t.down(up).round() as i32);
            }
            let tile = self.area().tile(at).copied().unwrap_or_default();
            let any = |f: fn(&Form) -> bool| tile.cells.iter().any(|c| f(&c.form));
            (
                any(|f| matches!(f, Form::Liquid { .. })),
                any(|f| matches!(f, Form::Floor)),
                0,
            )
        };
        let mut found = Vec::new();
        for (k, t) in self.things.iter().enumerate() {
            let super::Who::Thing(i) = t.who else {
                continue;
            };
            // Whoever walks is where it is now, and minds its own way.
            let at = if t.roams {
                Point::new(t.at.x.div_euclid(px), (t.at.y - 1).div_euclid(px))
            } else {
                own.things[i].at
            };
            if !changes.contains(&key(at)) {
                continue;
            }
            let Some(liquid) = needs(&self.content, t.thing) else {
                continue;
            };
            let (wet, dry, down) = state(at);
            let holds = if t.roams {
                wet || dry
            } else if liquid {
                wet
            } else {
                dry
            };
            found.push((k, !holds, if liquid || !dry { 0 } else { down }));
        }
        let are = found.iter().filter(|f| f.1).map(|f| f.0);
        if !are.eq(were) {
            // Shadows are remembered.
            self.memory.forget();
        }
        for (k, lost, sunk) in found {
            (self.things[k].lost, self.things[k].sunk) = (lost, sunk);
            self.afloat.push(k);
        }
    }

    /// Whether the ground has gone from under somebody who acts.
    pub(super) fn hangs(&self, who: &super::Standing) -> bool {
        let Some(area) = &self.turned else {
            return false;
        };
        let px = self.studio.art.px();
        let at = Point::new(who.at.x.div_euclid(px), (who.at.y - 1).div_euclid(px));
        let empty = |a: &Area| a.tile(at).and_then(Tile::whole).map(|c| c.form) == Some(Form::Void);
        empty(area) && !empty(&self.world.areas[self.index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tile(rises: bool) -> Tidal {
        Tidal {
            dry: Tile::default(),
            rises,
            from: if rises { 0.0 } else { 1.0 },
            moist: if rises { 1.0 } else { 0.0 },
            since: Some(0.0),
            bank: 5.0,
            deep: 10.0,
            foam: 0,
            own: 15,
            south: 15,
        }
    }

    #[test]
    fn it_goes_both_ways_alike_and_turns_back_from_where_it_is() {
        let (up, down) = (tile(true), tile(false));
        for i in 0..=20 {
            let t = f64::from(i) * f64::from(MOVES) / 20.0;
            assert!((up.now(t).up + down.now(t).up - 1.0).abs() < 1e-5);
        }
        assert!(up.now(9.0).up == 1.0 && down.now(9.0).up == 0.0);
        let mut t = tile(false);
        for now in [0.3, 0.7, 0.9, 1.6] {
            let before = t.now(now).up;
            let rises = !t.rises;
            t.turns(rises, Some(now), now);
            assert!((t.now(now).up - before).abs() < 1e-5, "a leap at {now}");
        }
        assert!(!t.is_over(1.7) && t.is_over(20.0));
    }

    #[test]
    fn it_waits_for_its_pictures() {
        let mut t = tile(false);
        t.since = None;
        assert!(t.now(99.0).up == 1.0 && !t.is_over(99.0));
    }
}
