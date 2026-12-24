//! What a span is made of, part by part.

use super::{height, right};
use crate::bake::{Stock, heading};
use crate::key::{Layer, SpanPart};
use crate::noise::{hash, noise, unit};
use crate::span::solid::{BODY, HEAP, Place, Shape, Solid};
use content::{Build, Rail, Span, Support};
use core::ops::RangeInclusive;
use core_::Dir8;

const END: i32 = 4;

/// Parts after which a flat deck repeats.
fn repeat(span: &Span) -> i32 {
    let every = span.support.map_or(1, |s| i32::from(s.every()));
    (1..).map(|k| 4 * k).find(|n| n % every == 0).unwrap_or(4)
}

/// A shorter span whose part looks the same, so that long ones need no pieces of their own. One that sags
/// or stands on arches is shaped by its whole length, and is its own likeness.
pub fn likeness(span: &Span, long: i32, part: i32) -> (i32, i32) {
    let q = repeat(span);
    let short = 2 * END + 2 * q + (long - 2 * END).rem_euclid(q);
    if span.sag.0 > 0.0 || matches!(span.support, Some(Support::Arches { .. })) || long <= short {
        (long, part)
    } else if part < END {
        (short, part)
    } else if part >= long - END {
        (short, short - (long - part))
    } else {
        (short, END + (part - END) % q)
    }
}

pub struct Builder<'a> {
    span: &'a Span,
    facing: Dir8,
    layer: Layer,
    part: i32,
    parts: i32,
    /// Pixels: of a tile, of a part, of the whole length and width.
    p: f32,
    step: f32,
    long: f32,
    wide: f32,
    repeat: i32,
}

impl<'a> Builder<'a> {
    pub fn new(stock: &'a Stock, span: &'a Span, s: &SpanPart) -> Self {
        let p = stock.px as f32;
        let step = if s.facing.diagonal() {
            p * core::f32::consts::FRAC_1_SQRT_2
        } else {
            p
        };
        Self {
            span,
            facing: s.facing,
            layer: s.layer,
            part: i32::from(s.part),
            parts: i32::from(s.long),
            p,
            step,
            long: step * f32::from(s.long),
            wide: step * f32::from(s.wide),
            repeat: repeat(span),
        }
    }

    pub fn place(&self) -> Place {
        Place {
            repeat: self.repeat as f32,
            step: self.step,
            along: heading(self.facing),
            right: heading(right(self.facing)),
            // The picture is placed at the start of its part.
            from: self.part as f32 * self.step,
            long: self.long,
            open: self.span.open,
            under: None,
        }
    }

    fn top(&self, a: f32) -> f32 {
        (height(self.span, self.long / self.p, a / self.p) * self.p).round()
    }

    fn dice(&self, part: i32, n: i32) -> u32 {
        hash(part.rem_euclid(self.repeat), n, 0xb71d)
    }

    pub fn parts(&self, range: RangeInclusive<i32>) -> Vec<Solid> {
        let mut out = Vec::new();
        for part in range {
            if !(0..self.parts).contains(&part) {
                continue;
            }
            match self.layer {
                Layer::Deck => self.deck(part, &mut out),
                Layer::Support => self.piles(part, &mut out),
                Layer::Back | Layer::Front => self.sides(part, &mut out),
                _ => {}
            }
        }
        out
    }

    fn material(&self, m: Option<content::Ref<content::Material>>) -> u16 {
        m.or(self.span.deck.material).map_or(0, |m| m.index)
    }

    fn inset(&self) -> f32 {
        (self.p * 0.06).round()
    }

    fn deck(&self, part: i32, out: &mut Vec<Solid>) {
        let deck = &self.span.deck;
        let material = self.material(None);
        let thick = (deck.thick * self.p).round().max(2.0);
        let start = part as f32 * self.step;
        let inset = self.inset();
        let solid = |shape: Shape, group: u32, shade: f32| Solid {
            shape,
            material,
            group,
            shade,
            owner: part,
            arch: None,
        };
        match deck.build {
            Build::Boards { per_tile, gap } => {
                let n = ((f32::from(per_tile) * self.step / self.p).round() as i32).max(1);
                let w = self.step / n as f32;
                let open = (gap * w).round().max(if gap > 0.0 { 1.0 } else { 0.0 });
                for i in 0..n {
                    let id = self.dice(part, i);
                    // Rounded within the part, so that parts of a kind are the same to the pixel.
                    let a = start + (i as f32 * w).round();
                    let next = if i + 1 == n {
                        start + self.step
                    } else {
                        start + ((i + 1) as f32 * w).round()
                    };
                    let b = next - open;
                    let slip = |k: u32| (unit(id, k) * deck.uneven * 0.16 * self.p).round();
                    let z = self.top((a + b) / 2.0)
                        - if unit(id, 3) < deck.uneven * 0.4 {
                            1.0
                        } else {
                            0.0
                        };
                    out.push(solid(
                        Shape::Block {
                            a: [a, b],
                            c: [inset + slip(1), self.wide - inset - slip(2)],
                            z: [z - thick, z],
                        },
                        id,
                        [0.0, 0.0, 1.0, -1.0, 0.0][(unit(id, 4) * 5.0) as usize % 5],
                    ));
                    // The bearers the boards lie on, seen between them.
                    for c in [0.2, 0.8] {
                        let c = (c * self.wide).round();
                        out.push(solid(
                            Shape::Block {
                                a: [a, next],
                                c: [c - 1.5, c + 1.5],
                                z: [z - thick - 2.0, z - thick],
                            },
                            c as u32,
                            -1.0,
                        ));
                    }
                }
            }
            Build::Logs { per_tile } => {
                let n = ((f32::from(per_tile) * self.wide / self.p).round() as i32).max(1);
                let w = (self.wide - 2.0 * inset) / n as f32;
                // Seen from their end they show a round, from the side an oval.
                let steep = self.place().along[1].abs();
                for i in 0..n {
                    let id = hash(i, 3, 0x109);
                    let r = w / 2.0 * (1.0 - 0.14 * unit(id, 1));
                    let over = |k: u32| ((0.1 + 0.26 * unit(id, k)) * self.p).round();
                    let cut = |last: bool| {
                        if last && steep < 0.8 {
                            (r * 0.7 * (1.0 - steep * 0.5)).round()
                        } else {
                            0.0
                        }
                    };
                    out.push(solid(
                        Shape::Trunk {
                            a: [
                                if part == 0 { -over(2) } else { start },
                                if part + 1 == self.parts {
                                    self.long + over(3)
                                } else {
                                    start + self.step
                                },
                            ],
                            c: inset + (i as f32 + 0.5) * w,
                            // Lying on the bank rather than let into it.
                            z: self.top(start + self.step / 2.0) + (r * 0.8).round(),
                            r,
                            cut: [cut(part == 0), cut(part + 1 == self.parts)],
                        },
                        i as u32,
                        0.0,
                    ));
                }
            }
            _ => self.body(part, material, thick, out),
        }
        if let Some(bed) = self.span.ends.and_then(|e| e.bed) {
            self.bed(part, bed.index, out);
        }
    }

    /// Ground heaped at the ends, irregular in outline, with a few loose stones about it.
    fn bed(&self, part: i32, material: u16, out: &mut Vec<Solid>) {
        let long = 0.52 * self.p;
        let mut end = |at: f32, way: f32, side: i32| {
            let mut heap = |a: f32, c: f32, reach: [f32; 2], tall: f32, id: u32| {
                let n = reach[0].ceil() as i32;
                for i in -n..n {
                    let d = i as f32 + 0.5;
                    let bow = (1.0 - (d / reach[0]).powi(2)).max(0.0).sqrt();
                    let ragged = |k: u32| {
                        (noise(d / self.p + 8.0, 0.5, 0.2, [16.0, 1.0], id ^ k) - 0.6)
                            * reach[1].min(self.p * 0.5)
                            * 0.5
                    };
                    let from = (c - reach[1] * bow - ragged(1)).round();
                    let to = (c + reach[1] * bow + ragged(2)).round();
                    let x = (a + way * d).round();
                    // Only on the bank.
                    let on = if side == 0 { x < 0.0 } else { x >= 0.0 };
                    if to - from < 2.0 || !on {
                        continue;
                    }
                    out.push(Solid {
                        shape: Shape::Block {
                            // Whole pixels from the end, so that equal ends are equal wherever they are.
                            a: [at + x, at + x + 1.0],
                            c: [from, to],
                            z: [0.0, 1.0 + (tall * bow).round()],
                        },
                        material,
                        group: HEAP,
                        shade: 0.0,
                        owner: part,
                        arch: None,
                    });
                }
            };
            let id = hash(side, i32::from(material), 0xbed);
            // One body runs out on the bank by itself.
            if self.span.deck.build != Build::Solid {
                let reach = [long, self.wide / 2.0 + 0.04 * self.p];
                heap(0.0, self.wide / 2.0, reach, 0.0, id);
            }
            for k in 0..3 {
                let id = hash(k, side, id);
                let r = (0.05 + 0.05 * unit(id, 1)) * self.p;
                heap(
                    way * long * (0.5 + 0.6 * unit(id, 2)),
                    self.wide * unit(id, 3),
                    [r, r],
                    r * 0.8,
                    id,
                );
            }
        };
        if part == 0 {
            end(0.0, -1.0, 0);
        }
        if part + 1 == self.parts && !self.span.open {
            end(self.long, 1.0, 1);
        }
    }

    /// One mass, a pixel of its length at a time.
    fn body(&self, part: i32, material: u16, thick: f32, out: &mut Vec<Solid>) {
        let uneven = self.span.deck.uneven;
        let start = part as f32 * self.step;
        let columns = self.step.ceil();
        let slim = self.step / columns;
        // A natural bridge reaches onto its banks, so it does not end in a line.
        let onto = (uneven * 0.9 * self.p) as i32;
        let from = if part == 0 { -onto } else { 0 };
        let to = columns as i32 + if part + 1 == self.parts { onto } else { 0 };
        let around = self.repeat as f32 * self.step / self.p;
        let edge = |a: f32, s: u32| {
            let n = noise(a / self.p, 0.5, 0.45, [around, 1.0], s) * 0.7
                + noise(a / self.p, 0.5, 0.15, [around, 1.0], s ^ 3) * 0.3;
            (n * uneven * 0.42 * self.p).round()
        };
        for i in from..to {
            let a = start + i as f32 * slim;
            let top = self.top(a + 0.5);
            let (mut low, mut arch) = (top - thick - edge(a, 5) * 1.2, None);
            if let Some(Support::Arches { every, down }) = self.span.support {
                let bays = (self.long / self.p / f32::from(every)).round().max(1.0);
                let bay = self.long / bays;
                let x = ((a + 0.5) / bay).fract() * 2.0 - 1.0;
                let foot = -down * self.p;
                // Piers take a part of each bay, the arch the rest.
                let half = 1.0 - (0.26 * self.p / bay).min(0.5);
                if x.abs() < half {
                    let k = x / half;
                    let crown = self.top((((a + 0.5) / bay).floor() + 0.5) * bay) - thick;
                    let spring = foot + (crown - foot) * 0.3;
                    low = (spring + (crown - spring) * (1.0 - k * k).max(0.0).sqrt()).round();
                    arch = Some(low);
                } else {
                    low = foot;
                }
            }
            // The ends widen where they grow out of the bank, and run out on it in a ragged round.
            let flare = if onto > 0 {
                let d = (a + 0.5).min(self.long - a - 0.5) / self.p;
                if d < 0.0 {
                    let x = -d * self.p / (onto as f32 + 0.5);
                    let bow = (1.0 - x * x).max(0.0).sqrt();
                    (0.22 * self.p - (1.0 - bow) * (self.wide / 2.0 + 0.22 * self.p)).round()
                } else {
                    ((0.45 - d).max(0.0) * 0.5 * self.p).round()
                }
            } else {
                0.0
            };
            let c = [edge(a, 1) - flare, self.wide - edge(a, 2) + flare];
            if c[1] - c[0] < 2.0 {
                continue;
            }
            out.push(Solid {
                shape: Shape::Block {
                    a: [a, a + slim],
                    c,
                    z: [low, top],
                },
                material,
                group: BODY,
                shade: 0.0,
                owner: part,
                arch,
            });
        }
    }

    fn piles(&self, part: i32, out: &mut Vec<Solid>) {
        let Some(Support::Piles {
            every,
            size,
            down,
            material,
        }) = self.span.support
        else {
            return;
        };
        let half = (size * self.p / 2.0).max(1.5);
        let thick = self.span.deck.thick * self.p;
        let mut at: Vec<(f32, i32)> = Vec::new();
        if part > 0 && part % i32::from(every) == 0 {
            at.push((part as f32 * self.step, part.rem_euclid(self.repeat)));
        }
        if self.span.open && part + 1 == self.parts {
            at.push((self.long - half - 1.0, -1));
        }
        for (a, id) in at {
            for c in [self.inset() + half, self.wide - self.inset() - half] {
                let c = c.round();
                out.push(Solid {
                    shape: Shape::Block {
                        a: [a - half, a + half],
                        c: [c - half, c + half],
                        z: [(-down * self.p).round(), self.top(a) - thick],
                    },
                    material: material.index,
                    group: hash(id, c as i32, 1),
                    shade: -1.0,
                    owner: part,
                    arch: None,
                });
            }
        }
    }

    fn sides(&self, part: i32, out: &mut Vec<Solid>) {
        let (_, across) = right(self.facing).delta();
        for near in [false, true] {
            // `near` is the right side. The one farther south stands in front; side by side, both are behind.
            let front = if near { across > 0 } else { across < 0 };
            if front == (self.layer == Layer::Front) {
                self.rail(part, near, out);
                self.ends(part, near, out);
            }
        }
    }

    fn rail(&self, part: i32, near: bool, out: &mut Vec<Solid>) {
        let Some(rails) = &self.span.rails else {
            return;
        };
        let material = self.material(rails.material);
        let thick = (rails.thick * self.p).round().max(2.0);
        // The rail before the deck is low and open, and stands at its very edge, so the deck stays in sight.
        let front = self.layer == Layer::Front && rails.build != Rail::Parapet;
        let c0 = match (near, front) {
            (true, true) => self.wide - 1.0,
            (true, false) => self.wide - thick,
            (false, true) => 1.0 - thick,
            (false, false) => 0.0,
        };
        let share = if front { rails.near } else { 1.0 };
        let tall = (rails.height * share * self.p).round();
        let start = part as f32 * self.step;
        let (n, extra) = rails.posts;
        let n = i32::from(n);
        let side = u32::from(near);
        let block = |a: [f32; 2], c: [f32; 2], z: [f32; 2], group: u32, shade: f32| Solid {
            shape: Shape::Block { a, c, z },
            material,
            group: group * 2 + side,
            shade,
            owner: part,
            arch: None,
        };
        if n > 0 {
            let half = if front {
                1.0
            } else {
                ((rails.thick * 1.3 * self.p).round().max(3.0) / 2.0).max(1.5)
            };
            let mut post = |a: f32, id: u32| {
                let a = a.clamp(half, self.long - half);
                let z = self.top(a);
                let c = c0 + thick / 2.0;
                out.push(block(
                    [a - half, a + half],
                    [c - half, c + half],
                    [z - 2.0, z + tall + (extra * self.p).round()],
                    100 + id,
                    1.0,
                ));
            };
            for i in 0..n {
                post(
                    start + (i as f32 * self.step / n as f32).round(),
                    (part.rem_euclid(self.repeat) * n + i) as u32,
                );
            }
            if part + 1 == self.parts {
                post(self.long, (self.repeat * n) as u32);
            }
        }
        let columns = self.step.ceil();
        let slim = self.step / columns;
        for i in 0..columns as i32 {
            let a = [start + i as f32 * slim, start + (i + 1) as f32 * slim];
            let mid = a[0] + slim / 2.0;
            let z = self.top(mid);
            match rails.build {
                Rail::Rope => {
                    let t = if n > 0 {
                        (mid / (self.step / n as f32)).fract()
                    } else {
                        0.0
                    };
                    let slack = (0.32 * share * t * (1.0 - t) * self.p).round();
                    let twist = if i.rem_euclid(3) == 0 { -1.0 } else { 0.0 };
                    let c = [c0 + thick / 2.0 - 1.0, c0 + thick / 2.0 + 1.0];
                    let lines = if front { 1 } else { 2 };
                    for (h, id) in [(tall, 1), ((tall * 0.5).round(), 2)]
                        .into_iter()
                        .take(lines)
                    {
                        let z = z + h - slack;
                        out.push(block(a, c, [z - 2.0, z], id, twist));
                    }
                }
                Rail::Beams(k) => {
                    let k = if front { k.min(1) } else { k };
                    let wide = (self.p * 0.1).round().max(2.0);
                    for b in 0..k {
                        let z = z + (tall * f32::from(b + 1) / f32::from(k)).round();
                        out.push(block(
                            a,
                            [c0, c0 + thick],
                            [z - wide, z],
                            1 + u32::from(b),
                            0.0,
                        ));
                    }
                }
                Rail::Parapet => {
                    out.push(block(a, [c0, c0 + thick], [z - 1.0, z + tall], 1, 0.0));
                }
            }
        }
    }

    fn ends(&self, part: i32, near: bool, out: &mut Vec<Solid>) {
        let Some(ends) = &self.span.ends else { return };
        if ends.size <= 0.0 {
            return;
        }
        let size = (ends.size * self.p).round().max(3.0);
        let c = if near { self.wide } else { 0.0 };
        // Blocks stand a little outside the rail, on the bank.
        let c = [c - size / 2.0, c + size / 2.0].map(f32::round);
        let material = self.material(ends.material);
        let mut put = |a: [f32; 2], c: [f32; 2], tall: f32, group: u32| {
            out.push(Solid {
                shape: Shape::Block {
                    a,
                    c,
                    z: [0.0, (tall * self.p).round()],
                },
                material,
                group: 1000 + group * 2 + u32::from(near),
                shade: 1.0,
                owner: part,
                arch: None,
            });
        };
        let sill = (self.p * 0.16).round();
        let first = matches!(self.layer, Layer::Back) && ends.sill;
        if part == 0 {
            put([-size, 0.0], c, ends.height, 1);
            if first {
                put([-sill, 0.0], [0.0, self.wide], 0.06, 2);
            }
        }
        if part + 1 == self.parts && !self.span.open {
            put([self.long, self.long + size], c, ends.height, 3);
            if first {
                put([self.long, self.long + sill], [0.0, self.wide], 0.06, 4);
            }
        }
    }
}
