//! A scene as it is to be put down: one of its drawings by hand, or one made by its steps.

use crate::dress::stays_whole;
use crate::field::Field;
use content::{Bit, Content, Ref, Scene, Shell, Stroke, Thing};
use core_::{Dir8, Point, Rng};
use pact::Use;
use std::collections::BTreeMap;

pub struct Sketch {
    rows: Vec<Vec<char>>,
    /// Which way things look that lie along a line.
    faces: BTreeMap<(i32, i32), Dir8>,
    pub w: i32,
    pub h: i32,
    pub mirrored: bool,
    /// How far gone all of it is.
    pub decay: f64,
}

impl Sketch {
    /// One of the scene's drawings, whichever way round.
    pub fn draw(s: &Scene, content: &Content, rng: &mut Rng) -> Self {
        let by_hand = [&s.lay].into_iter().chain(&s.lays);
        let by_hand: Vec<_> = by_hand.filter(|l| !l.is_empty()).collect();
        let weights = by_hand
            .iter()
            .map(|_| 1.0)
            .chain(s.grown.iter().map(|g| f64::from(g.0)));
        let n = rng.weighted(weights.collect::<Vec<_>>()).unwrap_or(0);
        let (rows, faces) = match by_hand.get(n) {
            Some(lay) => (
                lay.iter().map(|l| l.chars().collect()).collect(),
                BTreeMap::new(),
            ),
            None => {
                let mut c = Canvas {
                    scene: s,
                    content,
                    tiles: BTreeMap::new(),
                    faces: BTreeMap::new(),
                };
                let steps = s.grown.get(n - by_hand.len()).map_or(&[][..], |g| &g.1);
                steps.iter().for_each(|x| c.step(x, rng));
                c.cut()
            }
        };
        let w = rows.iter().map(Vec::len).max().unwrap_or(0) as i32;
        Self {
            h: rows.len() as i32,
            rows,
            faces,
            w,
            // What looks some way along a line would look the wrong way in a mirror, and houses do not turn.
            mirrored: s.ruins.is_empty() && n < by_hand.len() && rng.chance(0.5),
            decay: rng.range(f64::from(s.decay.0), f64::from(s.decay.1)),
        }
    }

    pub fn letter(&self, x: i32, y: i32) -> char {
        let row = &self.rows[y as usize];
        let x = if self.mirrored { self.w - 1 - x } else { x };
        row.get(x as usize).copied().unwrap_or(' ')
    }

    pub fn face(&self, x: i32, y: i32) -> Dir8 {
        self.faces.get(&(x, y)).copied().unwrap_or(Dir8::S)
    }

    /// Whether there is room for it with its north-west tile here, and nobody is shut in by it.
    pub fn fits(&self, f: &Field, content: &Content, s: &Scene, z: u32, at: Point) -> bool {
        let solid = |t: &Ref<Thing>| content.things[*t].solid;
        // What something wide covers may be as solid as whatever is.
        let shuts: BTreeMap<char, bool> = s
            .key
            .keys()
            .map(|c| {
                let bits = s.bits(*c);
                let shut =
                    |b: &&Bit| matches!(b, Bit::Pool) || b.things(&s.keepsakes).iter().any(solid);
                (*c, bits.iter().any(shut))
            })
            .collect();
        let shut = |c: char| c == '_' || shuts.get(&c).copied().unwrap_or(false);
        let ruin = |x: i32, y: i32| {
            s.ruins.iter().any(|r| {
                let (rx, ry) = (x - i32::from(r.at.0), y - i32::from(r.at.1));
                (0..i32::from(r.size.0)).contains(&rx) && (0..i32::from(r.size.1)).contains(&ry)
            })
        };
        let free = (0..self.h).all(|y| {
            (0..self.w).all(|x| {
                let q = Point::new(at.x + x, at.y + y);
                self.letter(x, y) == ' ' && !ruin(x, y)
                    || f.use_at(q) == Use::Free && f.zone_at(q) == z
            })
        });
        free && stays_whole(f, at, self.w, self.h, |x, y| {
            shut(self.letter(x, y)) || ruin(x, y)
        }) && !hides(f, content, s, at)
    }
}

/// Whether something is there already that one of its houses would hide.
fn hides(f: &Field, content: &Content, s: &Scene, at: Point) -> bool {
    if s.ruins.is_empty() {
        return false;
    }
    let shown = f.shown(content);
    s.ruins.iter().any(|r| {
        let (w, h) = r.size;
        let rows = |s: &(Ref<Shell>, f32)| content::hidden(&content.shells[s.0], w, h, 1);
        let rows = i32::from(r.shells.iter().map(rows).max().unwrap_or(0));
        let (x, y) = (at.x + i32::from(r.at.0), at.y + i32::from(r.at.1));
        (y - rows..y).any(|y| (x..x + i32::from(w)).any(|x| shown.contains(&Point::new(x, y))))
    })
}

/// What a scene is drawn on, its middle at 0, 0.
struct Canvas<'a> {
    scene: &'a Scene,
    content: &'a Content,
    tiles: BTreeMap<(i32, i32), char>,
    faces: BTreeMap<(i32, i32), Dir8>,
}

type Rows = (Vec<Vec<char>>, BTreeMap<(i32, i32), Dir8>);

fn between(of: (f32, f32), rng: &mut Rng) -> f64 {
    rng.range(f64::from(of.0), f64::from(of.1.max(of.0)))
}

fn some(of: (u8, u8), rng: &mut Rng) -> i32 {
    i32::from(of.0) + rng.below(usize::from(of.1.saturating_sub(of.0)) + 1) as i32
}

const TURN: f64 = std::f64::consts::TAU;

impl Canvas<'_> {
    fn open(&self, p: (i32, i32)) -> bool {
        self.tiles.get(&p).is_none_or(|c| *c == '.')
    }

    /// Puts a letter there with all it covers, if nothing is in the way.
    fn put(&mut self, (x, y): (i32, i32), c: char) -> bool {
        let (w, h) = self.scene.size(c, |t| self.content.things[t].size);
        let all = move || (0..h).flat_map(move |dy| (0..w).map(move |dx| (x + dx, y + dy)));
        if !all().all(|p| self.open(p)) {
            return false;
        }
        for p in all() {
            self.tiles.insert(p, if p == (x, y) { c } else { '_' });
        }
        true
    }

    fn step(&mut self, s: &Stroke, rng: &mut Rng) {
        match s {
            Stroke::Maybe(likely, s) => {
                if rng.chance(f64::from(*likely)) {
                    self.step(s, rng);
                }
            }
            Stroke::Patch {
                of,
                wide,
                deep,
                ragged,
                at,
            } => {
                let (a, b) = (between(*wide, rng), between(*deep, rng));
                let turns = [rng.range(0.0, TURN), rng.range(0.0, TURN)];
                let on = |x: i32, y: i32| {
                    let (u, v) = (f64::from(x), f64::from(y));
                    let way = libm::atan2(v, u);
                    let wave = libm::sin(2.0 * way + turns[0]) + libm::sin(3.0 * way + turns[1]);
                    let rim = 1.0 + 0.25 * f64::from(*ragged) * wave;
                    libm::hypot(u / (a + 0.3), v / (b + 0.3)) <= rim
                };
                let far = libm::ceil(a.max(b) * 1.6) as i32 + 1;
                for y in -far..=far {
                    for x in -far..=far {
                        // Nothing a single tile wide sticks out of it.
                        let whole = [(0, 0), (-1, 0), (0, -1), (-1, -1)].iter().any(|(i, j)| {
                            [(0, 0), (1, 0), (0, 1), (1, 1)]
                                .iter()
                                .all(|(k, l)| on(x + i + k, y + j + l))
                        });
                        let p = (x + i32::from(at.0), y + i32::from(at.1));
                        if whole && self.open(p) {
                            self.tiles.insert(p, *of);
                        }
                    }
                }
            }
            Stroke::Ring {
                of,
                far,
                every,
                flat,
                gaps,
            } => {
                let (r, flat) = (between(*far, rng), f64::from(*flat));
                let step = between(*every, rng).max(1.0);
                let around = TURN * r * libm::sqrt(f64::midpoint(1.0, flat * flat));
                let many = (libm::round(around / step) as i32).max(3);
                let first = rng.range(0.0, TURN);
                for i in 0..many {
                    let way = first + TURN * f64::from(i) / f64::from(many);
                    let p = (
                        libm::round(r * libm::cos(way)) as i32,
                        libm::round(r * flat * libm::sin(way)) as i32,
                    );
                    if !rng.chance(f64::from(*gaps)) {
                        self.put(p, *of);
                    }
                }
            }
            Stroke::Rows {
                of,
                many,
                rows,
                every,
                gaps,
                off,
            } => {
                let (n, m) = (some(*many, rng), some(*rows, rng));
                let (dx, dy) = (i32::from(every.0), i32::from(every.1));
                for j in 0..m {
                    for i in 0..n {
                        let mut p = (i * dx - (n - 1) * dx / 2, j * dy - (m - 1) * dy / 2);
                        if rng.chance(f64::from(*off)) {
                            p.0 += rng.below(3) as i32 - 1;
                            p.1 += rng.below(3) as i32 - 1;
                        }
                        if !rng.chance(f64::from(*gaps)) {
                            self.put(p, *of);
                        }
                    }
                }
            }
            Stroke::Strew { of, many, far } => {
                for _ in 0..some(*many, rng) {
                    let away = |p: &(i32, i32)| libm::hypotf(p.0 as f32, p.1 as f32);
                    let within =
                        |p: &(i32, i32)| far.1 <= 0.0 || (far.0..=far.1).contains(&away(p));
                    let ground = self.tiles.iter().filter(|t| *t.1 == '.' && within(t.0));
                    let mut ground: Vec<(i32, i32)> = ground.map(|t| *t.0).collect();
                    // What is wide does not fit everywhere.
                    while !ground.is_empty() {
                        let p = ground.swap_remove(rng.below(ground.len()));
                        if self.put(p, *of) {
                            break;
                        }
                    }
                }
            }
            Stroke::At { of, at } => {
                self.put((i32::from(at.0), i32::from(at.1)), *of);
            }
            Stroke::Beside { of, what } => {
                let Some(p) = self.one(*what, rng) else {
                    return;
                };
                let (w, h) = self.scene.size(*what, |t| self.content.things[t].size);
                let side = if rng.chance(0.5) { -1 } else { w };
                for q in [
                    (p.0 + (w - 1) / 2, p.1 + h),
                    (p.0 + side, p.1 + h),
                    (p.0 + side, p.1 + h - 1),
                    (p.0 + w - 1 - side, p.1 + h - 1),
                ] {
                    if self.put(q, *of) {
                        break;
                    }
                }
            }
            Stroke::Trail {
                of,
                from,
                long,
                every,
                winds,
                to,
            } => {
                let start = from.and_then(|c| self.one(c, rng)).unwrap_or((0, 0));
                // On outward from where it begins, or anywhere from the middle.
                let mut d = if start == (0, 0) {
                    Dir8::ALL[rng.below(8)]
                } else {
                    let way = libm::atan2(f64::from(start.0), f64::from(-start.1));
                    let eighth = libm::round(way / TURN * 8.0) as i32;
                    Dir8::ALL[eighth.rem_euclid(8) as usize]
                };
                let mut p = start;
                let mut last = 0;
                for n in 0..some(*long, rng) {
                    // It bends now and then, but never straight back after a bend.
                    if n > 0 && rng.chance(f64::from(*winds)) {
                        let by = if last == 0 {
                            1 - 2 * rng.below(2) as i32
                        } else {
                            -last
                        };
                        d = d.turn(by);
                        last = by;
                    }
                    let (dx, dy) = d.delta();
                    p = (p.0 + dx, p.1 + dy);
                    if n % i32::from((*every).max(1)) == 0 && self.put(p, *of) {
                        self.faces.insert(p, d);
                    }
                }
                if let Some(c) = to {
                    let (dx, dy) = d.delta();
                    let end = |n: i32| (p.0 + dx * n, p.1 + dy * n);
                    let _ = (1..4).any(|n| self.put(end(n), *c));
                }
            }
        }
    }

    /// The tile of one of those with a letter.
    fn one(&self, c: char, rng: &mut Rng) -> Option<(i32, i32)> {
        let all: Vec<_> = self.tiles.iter().filter(|t| *t.1 == c).collect();
        rng.pick(&all).map(|t| *t.0)
    }

    fn cut(self) -> Rows {
        let xs = self.tiles.keys().map(|p| p.0);
        let ys = self.tiles.keys().map(|p| p.1);
        let (Some(x0), Some(x1)) = (xs.clone().min(), xs.max()) else {
            return Rows::default();
        };
        let (Some(y0), Some(y1)) = (ys.clone().min(), ys.max()) else {
            return Rows::default();
        };
        let at = |x: i32, y: i32| self.tiles.get(&(x, y)).copied().unwrap_or(' ');
        let rows = (y0..=y1).map(|y| (x0..=x1).map(|x| at(x, y)).collect());
        let faces = self.faces.iter().map(|(p, d)| ((p.0 - x0, p.1 - y0), *d));
        (rows.collect(), faces.collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use std::sync::LazyLock;

    static CONTENT: LazyLock<Content> =
        LazyLock::new(|| Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));

    /// Whatever is drawn is whole: what covers several tiles has all of them, and nothing lies over anything else.
    #[test]
    fn everything_drawn_has_its_room() {
        for (_, name, s) in CONTENT.scenes.iter() {
            let mut looks = BTreeSet::new();
            for i in 0..40 {
                let k = Sketch::draw(s, &CONTENT, &mut Rng::new(i));
                assert!(k.w > 0 && k.h > 0, "{name} is nothing");
                assert!(k.w <= 40 && k.h <= 40, "{name}: {} by {}", k.w, k.h);
                looks.insert(k.rows.clone());
                if !k.faces.is_empty() || !s.grown.is_empty() {
                    let covered = k.rows.iter().flatten().filter(|c| **c == '_').count();
                    let wants: i32 = k
                        .rows
                        .iter()
                        .flatten()
                        .filter(|c| !matches!(c, ' ' | '.' | '_'))
                        .map(|c| s.size(*c, |t| CONTENT.things[t].size))
                        .map(|(w, h)| w * h - 1)
                        .sum();
                    let by_hand = s.lay.iter().chain(s.lays.iter().flatten());
                    let same = by_hand.count() > 0 || covered as i32 == wants;
                    assert!(same, "{name}: {covered} covered, {wants} wanted");
                }
            }
            // Each sort that is found by itself looks different from one time to the next.
            if s.often > 0.0 && !s.only.iter().any(|w| w.ends_with("-land")) && s.ruins.is_empty() {
                assert!(looks.len() > 2, "{name} looks the same every time");
            }
        }
    }

    #[test]
    fn no_house_of_a_scene_hides_what_is_there() {
        let mut area = core_::Area::new("", core_::AreaKind::Surface, 24, 24);
        for t in &mut area.tiles {
            *t = core_::Tile::all(core_::Cell {
                form: core_::Form::Floor,
                level: 0,
                material: 0,
            });
        }
        let mut f = Field::new(area, false);
        f.zone.fill(0);
        let r = CONTENT.scenes.find("old-house").expect("there is one");
        let s = &CONTENT.scenes[r];
        let k = Sketch::draw(s, &CONTENT, &mut Rng::new(1));
        let at = Point::new(8, 10);
        let chest = |y: i32| core_::Placed {
            thing: CONTENT.things.find("chest").expect("there are some").index,
            at: Point::new(at.x + i32::from(s.ruins[0].at.0) + 1, y),
            level: 0,
            facing: Dir8::S,
            span: (1, 1),
            seed: 0,
            role: None,
        };
        f.area.things.push(chest(1));
        assert!(k.fits(&f, &CONTENT, s, 0, at));
        f.area.things.push(chest(at.y - 1));
        assert!(!k.fits(&f, &CONTENT, s, 0, at));
    }
}
