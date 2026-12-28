//! Who throws which shadows. Each caster in the light of the sun, and each near a lamp, gives its shapes, and `mask.wgsl`
//! lays the shadow of each onto the picture. Lights whose light may meet have a color each there, so
//! that the light pass finds the shadows of one in one place: see [`Plan`].

use crate::frame::Lamp;
use crate::held::{Span, key};
use crate::parts::Parts;
use crate::shade::{length, stands_in_light};
use art::Part;
use bytemuck::{Pod, Zeroable};
use std::ops::Range;
use std::sync::Arc;

/// Lights whose shadows one layer of the mask holds, one in each of its colors.
const COLORS: usize = 4;
/// The least layers for lamps. The land's own shadow is one more, so the picture is never a plain one, which old cards would make of an array of one.
pub const LEAST_LAYERS: usize = 1;
/// The most, so shadows of so many times [`COLORS`] lights can lie on one spot. Weaker lamps beyond have none.
pub const MOST_LAYERS: usize = 4;
/// So many pixels from where it was a lamp is still the same one.
const SAME: i32 = 8;
/// How much stronger a lamp counts that has a color already: more than a flame loses for a moment in [`crate::Scene::lamps`].
const FIRM: f32 = 1.7;

/// No ground counts as lower or higher.
const LOWEST: i32 = -8192;
const HIGHEST: i32 = 8191;
/// Side of a spot of [`Lows`] in pixels, and how far around it is asked: what stands for a cliff may begin at its top.
const LOW: i32 = 64;
const AROUND: i32 = 96;

/// The lowest ground there is, spot by spot. Shadows are looked for no farther than to there.
#[derive(Default, PartialEq, Eq)]
pub struct Lows {
    /// The first spot, and how many there are across.
    from: [i32; 2],
    wide: i32,
    /// Row by row, [`NOWHERE`] where no ground is known. No row or column more than there are known spots in.
    spots: Vec<i32>,
    all: Option<i32>,
}

/// In place of a height.
const NOWHERE: i32 = i32::MAX;

impl Lows {
    const fn high(&self) -> i32 {
        if self.wide == 0 {
            0
        } else {
            self.spots.len() as i32 / self.wide
        }
    }

    /// Makes room for spots, the last ones excluded.
    fn hold(&mut self, [left, up, right, down]: Span) {
        let [x, y] = self.from;
        let had = [x, y, x + self.wide, y + self.high()];
        let to = if self.wide == 0 {
            [left, up, right, down]
        } else {
            [
                left.min(had[0]),
                up.min(had[1]),
                right.max(had[2]),
                down.max(had[3]),
            ]
        };
        if to == had {
            return;
        }
        let wide = to[2] - to[0];
        let mut spots = vec![NOWHERE; (wide * (to[3] - to[1])) as usize];
        if self.wide > 0 {
            for (i, row) in self.spots.chunks_exact(self.wide as usize).enumerate() {
                let at = (had[1] - to[1] + i as i32) * wide + had[0] - to[0];
                spots[at as usize..][..row.len()].copy_from_slice(row);
            }
        }
        (self.from, self.wide, self.spots) = ([to[0], to[1]], wide, spots);
    }

    /// Takes in ground of a height that shows there.
    pub fn add(&mut self, span: Span, z: i32) {
        let z = z.clamp(LOWEST, HIGHEST);
        self.all = Some(self.all.map_or(z, |a| a.min(z)));
        let [left, up, right, down] =
            [span[0], span[1], span[2] - 1, span[3] - 1].map(|v| v.div_euclid(LOW));
        if right < left || down < up {
            return;
        }
        self.hold([left, up, right + 1, down + 1]);
        for y in up - self.from[1]..=down - self.from[1] {
            let row = &mut self.spots[(y * self.wide) as usize..];
            for low in &mut row[(left - self.from[0]) as usize..=(right - self.from[0]) as usize] {
                *low = z.min(*low);
            }
        }
    }

    /// Takes in all that another one knows.
    pub fn join(&mut self, other: &Self) {
        self.all = self.all.into_iter().chain(other.all).min();
        if other.wide == 0 {
            return;
        }
        let [x, y] = other.from;
        self.hold([x, y, x + other.wide, y + other.high()]);
        for (i, row) in other.spots.chunks_exact(other.wide as usize).enumerate() {
            let at = (y - self.from[1] + i as i32) * self.wide + x - self.from[0];
            for (low, z) in self.spots[at as usize..].iter_mut().zip(row) {
                *low = (*low).min(*z);
            }
        }
    }

    /// Where on the map another one may say something else than this, in parts, or `None` where it may do so anywhere.
    pub fn news(&self, old: &Self) -> Option<Vec<Span>> {
        if self == old {
            return Some(Vec::new());
        }
        if self.all != old.all {
            return None;
        }
        let at = |l: &Self, x: i32, y: i32| {
            let (x, y) = (x - l.from[0], y - l.from[1]);
            let there = (0..l.wide).contains(&x) && (0..l.high()).contains(&y);
            if there {
                l.spots[(y * l.wide + x) as usize]
            } else {
                NOWHERE
            }
        };
        let known = [self, old].into_iter().filter(|l| l.wide > 0);
        let sides = known.map(|l| {
            let [x, y] = l.from;
            [x, y, x + l.wide, y + l.high()]
        });
        let both = sides.reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
        let [left, up, right, down] = both.unwrap_or_default();
        let mut out = Vec::new();
        for y in up..down {
            let new = |x: &i32| at(self, *x, y) != at(old, *x, y);
            let (first, last) = ((left..right).find(new), (left..right).rev().find(new));
            if let (Some(a), Some(b)) = (first, last) {
                // From as far as `under` asks for it.
                let more = AROUND + 1;
                out.push([
                    a * LOW - more,
                    y * LOW - more,
                    (b + 1) * LOW + more,
                    (y + 1) * LOW + more,
                ]);
            }
        }
        Some(out)
    }

    fn all(&self) -> i32 {
        self.all.unwrap_or(LOWEST)
    }

    /// The lowest in and around a part of the map. Where nothing is known it may be as low as anywhere.
    fn under(&self, [left, up, right, down]: Span) -> i32 {
        let [left, up, right, down] =
            [left - AROUND, up - AROUND, right + AROUND, down + AROUND].map(|v| v.div_euclid(LOW));
        let across = (left - self.from[0]).max(0)..(right + 1 - self.from[0]).min(self.wide);
        let rows = (up - self.from[1]).max(0)..(down + 1 - self.from[1]).min(self.high());
        if across.is_empty() {
            return self.all();
        }
        let of = |y: i32| {
            let row = &self.spots[(y * self.wide) as usize..];
            row[across.start as usize..across.end as usize].iter().min()
        };
        let low = rows.filter_map(of).min().copied();
        low.filter(|z| *z != NOWHERE).unwrap_or_else(|| self.all())
    }
}

/// Something that throws shadows.
pub struct Caster {
    /// Where it stands in space, in pixels: east, south, up.
    pub at: [i32; 3],
    /// See [`crate::Sprite::girth`].
    pub girth: f32,
    /// What of it stands in the light of the sun.
    pub sun: Shape,
    /// The same for lamps: another one where their shadows are kept.
    pub lamps: Shape,
}

/// The form of something as one drawing shows it.
#[derive(Clone)]
pub struct Shape {
    /// Its parts, as numbers in [`crate::parts::Parts`].
    pub heads: Arc<[u32]>,
    /// Another one for each drawing.
    pub look: u64,
}

/// A shape in the light of one lamp or the sun, as `mask.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq, Eq)]
pub struct Cast {
    pub at: [i32; 2],
    /// Height, and which lamp or -1.
    pub what: [i16; 2],
    pub part: u32,
    /// How long the shadow is in 1/16 pixels. Then which color it goes to, and from bit 2 on the lowest ground it may lie on,
    /// from [`LOWEST`] on.
    pub long: [u16; 2],
    /// From a pixel of the picture to where the mask holds it.
    pub shift: [i16; 2],
}

pub const LAYOUT: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint16x2, 2 => Uint32, 3 => Uint16x2, 4 => Sint16x2];

/// The sun as shadows know it.
#[derive(Clone, Copy)]
pub struct Sun {
    /// See [`crate::room::ray`].
    pub way: [f32; 3],
    /// How many of those a shadow reaches at most.
    pub most: f32,
    /// How soft the edge of any shadow is, and how much softer for each pixel that what throws it is off.
    pub soft: [f32; 2],
}

/// The widest that an edge is, to each side.
const WIDEST: f32 = 12.0;
/// How long the shadow of a lamp counts as for that.
const LAMP_LONG: f32 = 48.0;

impl Sun {
    /// `edge_of` in `mask.wgsl`.
    fn edge(&self, far: f32) -> f32 {
        1.1 * (self.soft[0] + self.soft[1] * far).min(WIDEST)
    }
}

/// Somebody in the light of one lamp or the sun.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    /// Its number among the casters.
    pub caster: usize,
    /// Which lamp, or `None` for the sun.
    pub lamp: Option<usize>,
    /// How long the shadow gets.
    pub long: f32,
    /// Of all colors of all layers, from 0.
    pub color: usize,
}

impl Pair {
    /// Which program lays the shadow of a shape: the first for the common sort, in the sun and with nothing taken out,
    /// the second for the others in the sun, and the last for those of lamps.
    pub fn sort(&self, p: &Part) -> usize {
        match self.lamp {
            None => usize::from(p.cuts() > 0),
            Some(_) => 2,
        }
    }

    pub const fn shape<'a>(&self, c: &'a Caster) -> &'a Shape {
        match self.lamp {
            None => &c.sun,
            Some(_) => &c.lamps,
        }
    }

    pub const fn layer(&self) -> usize {
        self.color / COLORS
    }

    /// The same number for as long as the shadow stays as it is, but for what it falls on.
    pub fn key(&self, casters: &[Caster], sun: Sun, lamps: &[Lamp]) -> u64 {
        let c = &casters[self.caster];
        let bits = |v: f32| u64::from(v.to_bits());
        let light = self.lamp.map_or_else(
            || {
                let [x, y, z] = sun.way.map(bits);
                [x, y, z, bits(sun.most)]
            },
            |i| {
                let l = &lamps[i];
                [
                    l.at.x as u64,
                    (l.at.y + l.z) as u64,
                    (l.z + l.up) as u64,
                    bits(l.steady),
                ]
            },
        );
        let shape = self.shape(c);
        let own = [
            shape.look,
            shape.heads.len() as u64,
            self.color as u64,
            bits(self.long),
        ];
        key(c.at.map(|v| v as u64).into_iter().chain(own).chain(light))
    }

    /// The shape for the card. `shift` leads into the mask.
    pub fn cast(&self, c: &Caster, part: u32, low: i32, shift: [i32; 2]) -> Cast {
        Cast {
            at: [c.at[0], c.at[1]],
            what: [c.at[2] as i16, self.lamp.map_or(-1, |i| i as i16)],
            part,
            long: [
                (self.long * 16.0) as u16,
                ((low - LOWEST) << 2) as u16 | (self.color % COLORS) as u16,
            ],
            shift: shift.map(|v| v as i16),
        }
    }

    /// Where the shadow of each of its shapes may lie, and the lowest ground there. Then all of the map that this was
    /// asked of.
    pub fn spans(
        &self,
        c: &Caster,
        parts: &Parts,
        sun: Sun,
        lamps: &[Lamp],
        lows: &Lows,
    ) -> (Box<[(Span, i32)]>, Span) {
        let mut asked = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
        let of = |h: &u32| {
            let p = parts.at(*h);
            let span = |low: i32| self.span(c, &p, sun, lamps, low as f32);
            // The lower the ground the farther a shadow gets, and there the ground may be higher.
            let mut low = lows.all();
            let mut reaches = span(low);
            for _ in 0..2 {
                let [a, b, c, d] = reaches;
                let [e, f, g, h] = asked;
                asked = [a.min(e), b.min(f), c.max(g), d.max(h)];
                let under = lows.under(reaches);
                if under == low {
                    break;
                }
                low = under;
                reaches = span(low);
            }
            (reaches, low)
        };
        let all = self.shape(c).heads.iter().map(of).collect();
        (all, asked)
    }

    /// Where on the map the shadow of one of its shapes may lie: all that `mask.wgsl` covers,
    /// reckoned the same way. `low` is the lowest ground there is.
    pub fn span(&self, c: &Caster, p: &Part, sun: Sun, lamps: &[Lamp], low: f32) -> Span {
        let reach = |way| reach(p, way);
        let wide = |[x, y]: [f32; 2]| reach([x, y, -y]);
        let [x, y, up] = p.at();
        let ground = c.at[2] as f32;
        let middle = [x, y, ground + up];
        let top = middle[2] + reach([0.0, 0.0, 1.0]);
        let (falls, grows, soft) = match self.lamp {
            None => {
                let [x, y, z] = sun.way;
                let long = ((top - low) / z.max(0.01)).clamp(0.0, sun.most.max(0.0));
                {
                    // Near what throws it it is harder: see `mask.wgsl`.
                    let falls = [-x, z - y];
                    let step = falls[0].hypot(falls[1]);
                    let mut soft = [sun.edge(long); 2];
                    if step > 0.5 {
                        let along = falls.map(|v| v / step);
                        let first = 1.1 * sun.soft[0];
                        let far = long + (2.0 * wide(along) + first + soft[1]) / step;
                        let last = 1.1 * (sun.soft[0] + sun.soft[1] * far);
                        if last < 2.0 * soft[1] {
                            soft = [first, last];
                        }
                    }
                    (falls.map(|v| v * long), 1.0, soft)
                }
            }
            Some(i) => {
                let l = &lamps[i];
                let from = [
                    (l.at.x - c.at[0]) as f32 + 0.5,
                    (l.at.y + l.z - c.at[1]) as f32 + 0.5,
                    (l.z + l.up) as f32,
                ];
                let [x, y, z]: [f32; 3] = std::array::from_fn(|k| middle[k] - from[k]);
                let side = reach([1.0, 0.0, 0.0]).max(reach([0.0, 1.0, 0.0]));
                let mut long = self.long / (x.hypot(y) - side).max(4.0);
                let under = from[2] - top;
                if under > 0.5 {
                    long = long.min((top - low) / under);
                }
                let far = (x * x + y * y + z * z).sqrt();
                let long = long.clamp(0.0, l.steady.max(1.0) / far.max(1.0));
                (
                    [x * long, (y - z) * long],
                    1.0 + long,
                    [sun.edge(LAMP_LONG); 2],
                )
            }
        };
        let far = falls[0].hypot(falls[1]);
        let along = if far > 0.01 {
            falls.map(|v| v / far)
        } else {
            [1.0, 0.0]
        };
        let aside = [-along[1], along[0]];
        let halves = soft.map(|s| wide(aside) * grows + s + 2.5);
        let ends = [
            -wide(along) - soft[0] - 2.5,
            far + wide(along) * grows + soft[1] + 2.5,
        ];
        let middle = [middle[0], middle[1] - middle[2]];
        let edge = |k: usize| {
            let v: [f32; 4] = std::array::from_fn(|i| {
                let side = if i < 2 { -1.0 } else { 1.0 };
                middle[k] + along[k] * ends[i % 2] + aside[k] * halves[i % 2] * side
            });
            let to = c.at[k];
            [
                to + v.into_iter().fold(f32::MAX, f32::min).floor() as i32 - 1,
                to + v.into_iter().fold(f32::MIN, f32::max).ceil() as i32 + 1,
            ]
        };
        let ([left, right], [up, down]) = (edge(0), edge(1));
        [left, up, right, down]
    }
}

/// How far a shape reaches from its middle in a direction, as in `mask.wgsl`.
fn reach(p: &Part, way: [f32; 3]) -> f32 {
    let [x, y, z] = [0, 1, 2].map(|i| {
        let a = p.axis(i);
        (a[0] * way[0] + a[1] * way[1] + a[2] * way[2]).abs()
    });
    let whole = (x * x + y * y + z * z).sqrt();
    match p.kind() {
        art::cast::BOX => x + y + z,
        art::cast::CONE => x.hypot(y) + z,
        art::cast::LIMB => whole + z * p.form().2,
        _ => whole,
    }
}

/// How many programs there are for shadows: see [`Pair::sort`].
pub const SORTS: usize = 3;

/// One number to order casts by, for a shape so high: what is low lies near its shadow, which is darker there, and comes
/// last. Then by where they are and what they are.
pub fn order_of(high: i32, c: &Cast) -> u128 {
    let up = |v: i32| u128::from(v as u32 ^ 1 << 31);
    up(-high) << 96 | up(c.at[0]) << 64 | up(c.at[1]) << 32 | u128::from(c.part)
}

/// A part of a layer of the mask to draw anew, and its shapes among all of them.
pub struct Anew {
    pub layer: usize,
    /// Left, top, width and height in the mask.
    pub at: [u32; 4],
    /// By [`Pair::sort`].
    pub casts: [Range<u32>; SORTS],
}

/// All shadows of a picture.
#[derive(Default)]
pub struct Plan {
    pub pairs: Vec<Pair>,
    /// How many layers hold any.
    pub layers: usize,
    /// For each lamp the color that holds its shadows, counted from 1 over all layers, or 0 for none.
    pub lamps: Vec<u8>,
    /// Whether the first color of all holds the shadows of the sun.
    pub sun: bool,
}

impl Plan {
    /// Only the first `many` lamps throw any, `longer` times as long as usual. `had` are those of the last picture with
    /// their colors, which they keep if they can. `kept` says that shadows of lamps stay as they are: then lamps that
    /// move throw none, and no layer has some of a lamp beside those of the sun, which are drawn anew all the time.
    pub fn new(
        casters: &[Caster],
        sun: bool,
        (lamps, many): (&[Lamp], usize),
        longer: f32,
        had: &[(Lamp, u8)],
        kept: bool,
    ) -> Self {
        let sun = sun && !casters.is_empty();
        let first = match (sun, kept) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => COLORS,
        };
        let mut pairs = Vec::new();
        if sun {
            pairs.extend((0..casters.len()).map(|caster| Pair {
                caster,
                lamp: None,
                long: 0.0,
                color: 0,
            }));
        }
        // The strongest first, then by where they are, so that who has none changes neither with the order nor with the
        // flicker.
        let lamps_near = &lamps[..many.min(lamps.len())];
        let strong: Vec<f32> = lamps_near
            .iter()
            .map(|l| {
                let firm = had.iter().any(|(o, _)| apart(o, l) <= SAME);
                l.steady * l.power * if firm { FIRM } else { 1.0 }
            })
            .collect();
        let mut order: Vec<usize> = (0..lamps_near.len())
            .filter(|i| !(kept && lamps_near[*i].moves))
            .collect();
        order.sort_by(|a, b| {
            let of = |i: &usize| (&lamps[*i], strong[*i]);
            let ((a, p), (b, q)) = (of(a), of(b));
            q.total_cmp(&p)
                .then((a.at.y, a.at.x, a.z).cmp(&(b.at.y, b.at.x, b.z)))
        });
        let mut out = vec![0; lamps.len()];
        let mut taken: Vec<Vec<usize>> = vec![Vec::new(); MOST_LAYERS * COLORS];
        for i in order {
            let l = &lamps[i];
            let near = |c: &usize| {
                let c = &casters[*c];
                let [x, y, z] = c.at;
                let (dx, dy) = ((x - l.at.x) as f32, (y - l.at.y - l.z) as f32);
                let far = (dx * dx + dy * dy).sqrt();
                // Of what stands on another floor the head may still reach into the light.
                far < l.steady + c.girth
                    && stands_in_light(c.girth, far)
                    && (z as f32) < (l.z + l.up) as f32 + l.steady
            };
            let mut all = (0..casters.len()).filter(near).peekable();
            if all.peek().is_none() {
                continue;
            }
            // Another color would mean to lay all its shadows anew, and so would taking that of another one.
            let mut wished = [false; MOST_LAYERS * COLORS];
            let mut own: Option<(i32, usize)> = None;
            for (o, color) in had {
                let color = usize::from(*color) - 1;
                let far = apart(o, l);
                if far <= SAME {
                    if own.is_none_or(|k| far < k.0) {
                        own = Some((far, color));
                    }
                } else if meet(o, l) {
                    wished[color] = true;
                }
            }
            let free = |c: &usize| taken[*c].iter().all(|o| !meet(l, &lamps[*o]));
            let any = || (first..taken.len()).filter(free);
            let color = own
                .map(|k| k.1)
                .filter(|c| *c >= first && free(c))
                .or_else(|| any().find(|c| !wished[*c]))
                .or_else(|| any().next());
            let Some(color) = color else { continue };
            taken[color].push(i);
            out[i] = color as u8 + 1;
            pairs.extend(all.map(|caster| Pair {
                caster,
                lamp: Some(i),
                long: length(casters[caster].girth) * longer,
                color,
            }));
        }
        Self {
            layers: pairs.iter().map(|p| p.layer() + 1).max().unwrap_or(0),
            pairs,
            lamps: out,
            sun,
        }
    }
}

fn apart(a: &Lamp, b: &Lamp) -> i32 {
    let south = |l: &Lamp| l.at.y + l.z;
    let (dx, dy) = (a.at.x - b.at.x, south(a) - south(b));
    dx.abs().max(dy.abs())
}

/// Whether there may be a pixel of the picture that both light. How high it is may make up for how far south it is.
fn meet(a: &Lamp, b: &Lamp) -> bool {
    let up = |l: &Lamp| l.at.y - l.up;
    let (dx, dy) = ((a.at.x - b.at.x) as f32, (up(a) - up(b)) as f32);
    let r = a.steady + b.steady;
    dx * dx + dy * dy * 0.5 < r * r
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Point;

    fn lamp(x: i32, power: f32) -> Lamp {
        Lamp {
            moves: false,
            before: 0,
            at: Point::new(x, 0),
            z: 0,
            up: 20,
            reach: 100.0,
            steady: 100.0,
            color: [1.0; 3],
            power,
        }
    }

    fn caster(x: i32, y: i32) -> Caster {
        let shape = Shape {
            heads: Arc::from([1, 4, 6]),
            look: 1,
        };
        Caster {
            at: [x, y, 0],
            girth: 5.0,
            sun: shape.clone(),
            lamps: shape,
        }
    }

    #[test]
    fn news_are_wherever_the_lowest_ground_may_be_another() {
        let mut rng = core_::Rng::new(3);
        let mut kept = 0;
        for _ in 0..300 {
            let mut any = |from: i32, to: i32| from + rng.below((to - from) as usize) as i32;
            let mut old = Lows::default();
            old.add([0, 0, 64, 64], -40);
            let mut new = Lows::default();
            new.add([0, 0, 64, 64], -40);
            for i in 0..14 {
                let (x, y) = (any(-900, 900), any(-900, 900));
                let ground = [x, y, x + any(1, 300), y + any(1, 300)];
                let z = any(-39, 90);
                if i != 0 {
                    old.add(ground, z);
                }
                if i != 1 {
                    new.add(ground, z);
                }
            }
            let news = new.news(&old).expect("as low at the lowest");
            for _ in 0..200 {
                let (x, y) = (any(-1300, 1300), any(-1300, 1300));
                let span = [x, y, x + any(1, 200), y + any(1, 200)];
                if !news.iter().any(|n| crate::held::meet(*n, span)) {
                    assert_eq!(new.under(span), old.under(span), "{span:?}");
                    kept += 1;
                }
            }
            new.add([500, 500, 510, 510], -41);
            assert!(new.news(&old).is_none());
        }
        assert!(kept > 10_000, "{kept}");
    }

    #[test]
    fn casts_are_ordered_from_above() {
        let cast = |x, y, part| Cast {
            at: [x, y],
            what: [0, -1],
            part,
            long: [0; 2],
            shift: [0; 2],
        };
        let mut all = Vec::new();
        for high in [-70, -1, 0, 5, 300] {
            for x in [-9, 0, 4000] {
                for y in [-2000, -1, 8] {
                    all.extend([0, 7, 70_000].map(|part| (high, cast(x, y, part))));
                }
            }
        }
        for (high, a) in &all {
            for (low, b) in &all {
                let known = (-high, a.at, a.part).cmp(&(-low, b.at, b.part));
                assert_eq!(order_of(*high, a).cmp(&order_of(*low, b)), known);
            }
        }
    }

    #[test]
    fn the_lowest_ground_is_known_spot_by_spot() {
        let mut all = Lows::default();
        assert_eq!(all.under([0, 0, 1, 1]), all.all());
        // Two chunks, one far to the north-west of the other and lower, and nothing between them.
        let (mut near, mut far) = (Lows::default(), Lows::default());
        near.add([0, 0, 4 * LOW, 2 * LOW], 64);
        near.add([LOW, 0, 2 * LOW, LOW], 32);
        far.add([-90 * LOW, -80 * LOW, -89 * LOW, -79 * LOW], -96);
        all.join(&near);
        all.join(&far);
        let mut other = Lows::default();
        other.join(&far);
        other.join(&near);
        assert!(all == other);
        let spot = |x: i32, y: i32| [x * LOW + AROUND, y * LOW + AROUND].map(|v| v + 1);
        // Asked without what is around, it says what lies right there.
        let at = |x, y| {
            let [x, y] = spot(x, y);
            all.under([x, y, x + 1 - 2 * AROUND, y + 1 - 2 * AROUND])
        };
        assert_eq!([at(0, 0), at(1, 0), at(3, 1)], [64, 32, 64]);
        assert_eq!(at(-90, -80), -96);
        assert_eq!(
            at(-40, -40),
            -96,
            "where nothing is known it may be as low as anywhere"
        );
        assert_eq!(all.under([0, 0, LOW, LOW]), 32);
    }

    #[test]
    fn lamps_that_meet_have_colors_of_their_own() {
        let lamps: Vec<Lamp> = (0..40).map(|i| lamp(i * 50, 1.0)).collect();
        let all: Vec<Caster> = (0..40).map(|i| caster(i * 50 + 20, 10)).collect();
        for sun in [false, true] {
            let p = Plan::new(&all, sun, (&lamps, 40), 1.0, &[], false);
            assert_eq!(p.sun, sun);
            for (i, a) in p.lamps.iter().enumerate() {
                assert!(*a > u8::from(sun), "lamp {i}");
                for (k, b) in p.lamps.iter().enumerate().filter(|(k, _)| *k != i) {
                    assert!(a != b || !meet(&lamps[i], &lamps[k]), "{i} and {k}");
                }
            }
            for c in &p.pairs {
                let own = c.lamp.map_or(1, |i| usize::from(p.lamps[i]));
                assert_eq!(c.color + 1, own);
                assert!(c.layer() < p.layers);
            }
        }
    }

    #[test]
    fn lamps_whose_shadows_are_kept_have_layers_without_the_sun() {
        let mut lamps: Vec<Lamp> = (0..6).map(|i| lamp(i * 50, 1.0)).collect();
        lamps[2].moves = true;
        let all: Vec<Caster> = (0..6).map(|i| caster(i * 50 + 20, 10)).collect();
        let p = Plan::new(&all, true, (&lamps, 6), 1.0, &[], true);
        assert!(p.pairs.iter().all(|p| p.lamp.is_none() == (p.layer() == 0)));
        let none: Vec<usize> = (0..6).filter(|i| p.lamps[*i] == 0).collect();
        assert_eq!(none, [2], "only one that is carried throws none");
        // Without the sun there is room in the first as well.
        let p = Plan::new(&all, false, (&lamps, 6), 1.0, &[], true);
        assert!(p.pairs.iter().any(|p| p.layer() == 0));
    }

    #[test]
    fn where_there_are_too_many_the_strong_ones_keep_theirs() {
        let lamps: Vec<Lamp> = (0..30).map(|i| lamp(i, i as f32)).collect();
        let p = Plan::new(&[caster(50, 0)], true, (&lamps, 30), 1.0, &[], false);
        assert!(p.lamps[..15].iter().all(|c| *c == 0));
        assert!(p.lamps[15..].iter().all(|c| *c > 0));
    }

    #[test]
    fn where_there_are_too_many_a_flicker_changes_nothing() {
        let mut lamps: Vec<Lamp> = (0..17).map(|i| lamp(i * 10, 1.0)).collect();
        lamps[16].power = 0.9;
        let all = [caster(80, 10)];
        let first = Plan::new(&all, false, (&lamps, 17), 1.0, &[], false);
        assert_eq!(first.lamps.iter().filter(|c| **c == 0).count(), 1);
        assert_eq!(first.lamps[16], 0);
        let had: Vec<(Lamp, u8)> = lamps[..16]
            .iter()
            .copied()
            .zip(first.lamps.clone())
            .collect();
        // As low as a flame gets, and the one without at its brightest.
        lamps[..16].iter_mut().for_each(|l| l.power = 0.6);
        lamps[16].power = 1.0;
        let then = Plan::new(&all, false, (&lamps, 17), 1.0, &had, false);
        assert_eq!(then.lamps, first.lamps);
        // One that is much stronger has its shadows all the same.
        lamps[16].power = 3.0;
        let then = Plan::new(&all, false, (&lamps, 17), 1.0, &had, false);
        assert!(then.lamps[16] > 0);
    }

    #[test]
    fn what_carries_a_lamp_or_is_far_from_it_is_not_in_its_way() {
        let p = Plan::new(
            &[caster(1, 0), caster(200, 0)],
            false,
            (&[lamp(0, 1.0)], 1),
            1.0,
            &[],
            false,
        );
        assert!(p.pairs.is_empty() && p.layers == 0 && p.lamps == [0]);
        let mut thin = caster(30, 0);
        thin.girth = 0.0;
        assert!(
            Plan::new(&[thin], false, (&[lamp(0, 1.0)], 1), 1.0, &[], false)
                .pairs
                .is_empty()
        );
    }

    #[test]
    fn a_lamp_keeps_its_color_whoever_comes_and_goes() {
        let all = [caster(20, 10), caster(90, 10), caster(160, 10)];
        let mut lamps = vec![lamp(0, 1.0), lamp(70, 1.2), lamp(140, 1.4)];
        let first = Plan::new(&all, true, (&lamps, 3), 1.0, &[], false);
        let had: Vec<(Lamp, u8)> = lamps.iter().copied().zip(first.lamps.clone()).collect();
        // Now the weakest is the strongest, and a new one is stronger still.
        lamps[0].power = 9.0;
        lamps.insert(0, lamp(100, 20.0));
        let then = Plan::new(&all, true, (&lamps, 4), 1.0, &had, false);
        assert_eq!(then.lamps[1..], first.lamps);
        assert!(!first.lamps.contains(&then.lamps[0]));
    }

    /// What is drawn anew is found by where shadows may lie.
    #[test]
    fn a_span_holds_the_shape_and_its_shadow() {
        let sun = Sun {
            way: [0.5, 0.2, 0.7],
            most: 150.0,
            soft: [0.0; 2],
        };
        let block = Part::block([0.0, 0.0, 20.0], [4.0, 4.0, 20.0]);
        let of = |lamp, long| Pair {
            caster: 0,
            lamp,
            long,
            color: 0,
        };
        let c = caster(1000, 500);
        let [left, up, right, down] = of(None, 0.0).span(&c, &block, sun, &[], 0.0);
        // It is 40 high, so its shadow ends 40 / 0.7 * 0.5 pixels to the west.
        assert!(left <= 1000 - 4 - 28 && right >= 1004);
        assert!(up <= 500 - 44 && down >= 504);
        assert!(left > 930 && right < 1040 && up > 430 && down < 550);
        let lit = [lamp(960, 1.0)];
        let [left, _, right, _] = of(Some(0), 24.0).span(&caster(1000, 0), &block, sun, &lit, 0.0);
        assert!(left <= 996 && right >= 1004 + 12, "{left} to {right}");
    }
}
