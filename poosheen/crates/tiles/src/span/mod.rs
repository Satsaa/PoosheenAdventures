//! Bridges, docks and other decks: solid parts put together from a [`Span`], cut into pieces a tile long.
//!
//! A piece shows exactly the pixels whose nearest part belongs to it, so the pieces of a bridge laid side
//! by side are the bridge, whatever leans over from one to the next.

mod build;
mod solid;

use crate::bake::Stock;
use crate::key::{Key, Layer, SpanPart};
use crate::lay::Laid;
use art::Bitmap;
use content::{Build, Rail, Span, Support};
use core::f32::consts::FRAC_1_SQRT_2;
use core_::{Dir8, Placed, Point, Tri};

/// The ground a span covers: a strip from its left near corner, `long` and `wide` in tiles, or in tile
/// diagonals when it runs diagonally.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Strip {
    /// A tile corner.
    pub from: Point,
    pub facing: Dir8,
    pub long: i32,
    pub wide: i32,
}

/// Right of a direction, as seen looking along it.
const fn right(d: Dir8) -> Dir8 {
    d.turn(2)
}

impl Strip {
    pub fn of(p: &Placed) -> Self {
        let (w, h) = (i32::from(p.span.0), i32::from(p.span.1));
        let (x, y) = match p.facing {
            Dir8::S => (w, 0),
            Dir8::W => (w, h),
            Dir8::N => (0, h),
            _ => (0, 0),
        };
        let (long, wide) = if matches!(p.facing, Dir8::N | Dir8::S) {
            (h, w)
        } else {
            (w, h)
        };
        Self {
            from: Point::new(p.at.x + x, p.at.y + y),
            facing: p.facing,
            long,
            wide,
        }
    }

    /// Tiles (or tile diagonals) along and across from its corner, of the triangle's place.
    pub fn place(&self, p: Point, t: Tri) -> (i32, i32) {
        // In sixths, from the corner to the middle of the triangle.
        let (mx, my) = match t {
            Tri::N => (3, 1),
            Tri::E => (5, 3),
            Tri::S => (3, 5),
            Tri::W => (1, 3),
        };
        let (x, y) = ((p.x - self.from.x) * 6 + mx, (p.y - self.from.y) * 6 + my);
        let ((ax, ay), (bx, by)) = (self.facing.delta(), right(self.facing).delta());
        (
            (x * ax + y * ay).div_euclid(6),
            (x * bx + y * by).div_euclid(6),
        )
    }

    pub fn covers(&self, p: Point, t: Tri) -> bool {
        let (a, c) = self.place(p, t);
        (0..self.long).contains(&a) && (0..self.wide).contains(&c)
    }

    /// Every tile it touches, with the triangles it covers.
    pub fn tiles(&self) -> Vec<(Point, u8)> {
        let ((ax, ay), (bx, by)) = (self.facing.delta(), right(self.facing).delta());
        // Going one tile diagonal along moves half a tile each way.
        let k = if self.facing.diagonal() { 2 } else { 1 };
        let ends = |a: i32, b: i32, from: i32| {
            let c = [
                0,
                a * self.long,
                b * self.wide,
                a * self.long + b * self.wide,
            ];
            let (lo, hi) = (c.iter().min().unwrap(), c.iter().max().unwrap());
            (from + lo.div_euclid(k) - 1, from + hi.div_euclid(k) + 1)
        };
        let (x0, x1) = ends(ax, bx, self.from.x);
        let (y0, y1) = ends(ay, by, self.from.y);
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let p = Point::new(x, y);
                let mask = Tri::ALL
                    .iter()
                    .filter(|t| self.covers(p, **t))
                    .fold(0, |m, t| m | 1 << *t as u8);
                if mask != 0 {
                    out.push((p, mask));
                }
            }
        }
        out
    }

    /// Length of one step along or across, in tiles.
    pub const fn step(&self) -> f32 {
        if self.facing.diagonal() {
            FRAC_1_SQRT_2
        } else {
            1.0
        }
    }
}

/// How high the deck is above its banks, `along` tiles from its start. For whoever walks on it.
pub fn height(span: &Span, long: f32, along: f32) -> f32 {
    let t = (along / long).clamp(0.0, 1.0);
    let (each, most) = span.sag;
    let sag = (each * long).min(most) * 4.0 * t * (1.0 - t);
    let (rise, over) = span.rise;
    let up = if rise == 0.0 {
        0.0
    } else {
        // Short ones only climb as far as they get.
        let over = over.min(long / 2.0).max(0.01);
        let k = ((along.min(long - along)) / over).clamp(0.0, 1.0);
        rise * (over / span.rise.1.max(0.01)).min(1.0) * k * (2.0 - k)
    };
    // Level at both banks and in the middle, so there is no bend anywhere.
    let (each, most) = span.bow;
    let k = 1.0 - (2.0 * t - 1.0).abs();
    let bow = (each * long).min(most) * k * k * (3.0 - 2.0 * k);
    up + bow - sag
}

/// Names the pieces of a span and says where they go. `level` is that of its banks.
pub fn lay(span: &Span, index: u16, s: &Strip, level: i8, px: i32, out: &mut Vec<Laid>) {
    let mut layers = vec![Layer::Deck];
    if matches!(span.support, Some(Support::Piles { .. })) {
        layers.push(Layer::Support);
    }
    if span.rails.is_some() || span.ends.is_some() {
        layers.push(Layer::Back);
        if !matches!(s.facing, Dir8::N | Dir8::S) {
            layers.push(Layer::Front);
        }
    }
    let side = right(s.facing).delta();
    for i in 0..s.long {
        let (long, part) = build::likeness(span, s.long, i);
        // The front rail's foot, for sorting.
        let (_, dy) = s.facing.delta();
        let k = if s.facing.diagonal() { 2 } else { 1 };
        let near = (side.1 * s.wide).max(0);
        let foot = s.from.y * px + (dy * (2 * i + 1) * px / 2 + near * px) / k;
        for layer in &layers {
            out.push(Laid {
                key: Key::Span(SpanPart {
                    span: index,
                    facing: s.facing,
                    long: long as u16,
                    wide: s.wide as u8,
                    part: part as u16,
                    layer: *layer,
                }),
                at: s.from,
                // Drawn from where the part begins, half a tile on for each on a diagonal.
                by: Point::new(s.facing.delta().0 * i * px / k, dy * i * px / k),
                layer: *layer,
                order: foot,
                level,
            });
        }
    }
}

/// Pixels below the banks from which the heights of a layer count. Piles and piers go down there. What stands
/// before whoever walks does not, and is sorted by its foot on the bank.
pub const fn below(layer: Layer, px: i32) -> i32 {
    if matches!(layer, Layer::Front) { 0 } else { px }
}

pub fn climbs(span: &Span) -> bool {
    matches!(span.deck.build, Build::Steps { .. } | Build::Rungs { .. })
}

/// All that hides or shades within a picture of a layer.
fn picture(
    stock: &Stock,
    s: &SpanPart,
    range: core::ops::RangeInclusive<i32>,
    part: Option<i32>,
) -> Bitmap {
    let span = &stock.spans[s.span as usize];
    let b = build::Builder::new(stock, span, s);
    let solids = b.parts(range.clone());
    // Light passes only where no layer is in its way, so each has to know of the others.
    let others: Vec<solid::Solid> = [Layer::Deck, Layer::Support, Layer::Back, Layer::Front]
        .into_iter()
        .filter(|l| *l != s.layer)
        .flat_map(|layer| {
            build::Builder::new(stock, span, &SpanPart { layer, ..*s }).parts(range.clone())
        })
        .collect();
    let round = !matches!(span.rails.map(|r| r.build), Some(Rail::Parapet));
    solid::draw(
        stock,
        &b.place(),
        &solids,
        &others,
        part,
        round,
        below(s.layer, stock.px),
    )
}

pub fn bake(stock: &Stock, s: &SpanPart) -> Bitmap {
    let part = i32::from(s.part);
    picture(stock, s, part - 3..=part + 3, Some(part))
}

/// Pixels water lies lower than the banks for whatever spans it. `water.wgsl` has the same.
pub const fn drop(px: i32) -> i32 {
    px * 36 / 100
}

/// What water that lies [`drop`] below the banks sees of a part: its underside, and the sides that look at the viewer.
/// Heights count from the water, and rows from where its foot would touch that.
pub fn bake_mirrored(stock: &Stock, s: &SpanPart) -> Bitmap {
    let span = &stock.spans[s.span as usize];
    let b = build::Builder::new(stock, span, s);
    let part = i32::from(s.part);
    let solids = b.parts(part - 3..=part + 3);
    let round = !matches!(span.rails.map(|r| r.build), Some(Rail::Parapet));
    let down = drop(stock.px);
    let place = solid::Place {
        under: Some(down as f32),
        ..b.place()
    };
    let mut out = solid::draw(stock, &place, &solids, &[], Some(part), round, down);
    out.pivot.y -= 2 * down;
    out
}

#[cfg(test)]
pub fn bake_whole(stock: &Stock, s: &SpanPart) -> Bitmap {
    picture(
        stock,
        &SpanPart { part: 0, ..*s },
        0..=i32::from(s.long),
        None,
    )
}
