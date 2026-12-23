//! What lies on a sloping roof: tiles, slates, shakes and straw as solid pieces, each with its thickness, lying on the
//! one below. They are laid along the slope itself, and the picture is what is seen of them from where the viewer is.
//! So nothing is drawn onto the picture and nothing is pulled into shape: the lower end of a tile looks east on a
//! slope to the east, and a spire has them run round it.

use super::look::{At, plain};
use super::{Block, House};
use crate::bake::{Frame, Stock};
use crate::noise::{hash, noise, unit};
use crate::paint::{Ink, MIDDLE, Spot};
use content::{Cover, CoverForm, Material, Pattern};

/// A place on a slope, in pixels of its own length: along its eaves, and up from its edge.
#[derive(Clone, Copy)]
pub struct Lie {
    pub u: f32,
    pub v: f32,
}

/// The piece that is on top at a place.
#[derive(Clone, Copy)]
pub struct Bit {
    /// Pixels from the slope up to its upper side.
    pub high: f32,
    pub id: u32,
    /// Pixels up from its lower end.
    pub from_end: f32,
}

/// What a material is laid as when it does not say.
pub fn cover_of(m: &Material) -> Cover {
    m.cover.unwrap_or_else(|| {
        let of = |form, w, h, thick| Cover {
            form,
            w,
            h,
            thick,
            uneven: 0.2,
        };
        match m.ground.layers.first().map(|l| l.pattern) {
            Some(Pattern::Scales { w, h }) => of(CoverForm::Round, w, h, 0.06),
            Some(Pattern::Thatch { h }) => of(CoverForm::Straw, 0.1, h, 0.1),
            Some(Pattern::Slabs { w, h, .. }) => {
                of(CoverForm::Square, w.min(0.4), h.min(0.4), 0.06)
            }
            _ => of(CoverForm::Turf, 0.4, 0.4, 0.09),
        }
    })
}

/// How far the lower end of a round tile hangs down in its middle, as a share of a course.
const HANG: f32 = 0.42;

pub fn bit(c: &Cover, px: f32, at: Lie, seed: u32) -> Bit {
    let (w, h, thick) = (c.w * px, c.h * px, c.thick * px);
    if matches!(c.form, CoverForm::Turf) {
        let n = noise(at.u / px, at.v / px, c.w, [64.0; 2], seed)
            + 0.4 * c.uneven * noise(at.u / px, at.v / px, 0.09, [64.0; 2], seed ^ 9);
        return Bit {
            high: thick * n,
            id: seed,
            from_end: h,
        };
    }
    // The piece of a course that is over a place: which one, its share across it, and pixels up from its end.
    let of = |row: f32| {
        let x = at.u / w
            + if c.uneven > 0.3 {
                unit(hash(row as i32, 3, seed), 0)
            } else {
                0.5 * row.rem_euclid(2.0)
            };
        let col = x.floor();
        let id = hash(col as i32, row as i32, seed);
        let t = x - col;
        let ends = match c.form {
            CoverForm::Round => HANG * h * (1.0 - (2.0 * t - 1.0).powi(2)),
            CoverForm::Straw => {
                0.3 * h * noise(at.u / px, row * 0.37, 0.09, [64.0; 2], seed)
                    + 0.3 * h * noise(at.u / px, row * 0.37, 0.7, [64.0; 2], seed ^ 1)
            }
            _ => 0.0,
        } + c.uneven * 0.4 * h * unit(id, 2);
        (id, t, at.v - row * h + ends)
    };
    let row = (at.v / h).floor();
    let above = of(row + 1.0);
    let (id, t, from_end) = if above.2 >= 0.0 { above } else { of(row) };
    // Thick at its end and thin where the next one lies on it.
    let mut high = thick * (1.0 - 0.8 * (from_end / h).clamp(0.0, 1.0));
    match c.form {
        CoverForm::Barrel => high += 1.6 * thick * (core::f32::consts::PI * t).sin(),
        CoverForm::Straw => {
            high += 0.5
                * thick
                * noise(
                    at.u / px,
                    at.v / px * 0.12,
                    0.05,
                    [64.0; 2],
                    hash(row as i32, 2, seed),
                );
        }
        _ => {}
    }
    if !matches!(c.form, CoverForm::Straw) {
        high *= 1.0 + c.uneven * (unit(id, 3) - 0.3);
        // Daylight between one and the next.
        if t * w < 1.0 {
            high *= 0.25;
        }
    }
    Bit { high, id, from_end }
}

/// What is seen of a covered slope through a pixel.
pub struct Seen {
    pub bit: Bit,
    pub lie: Lie,
    pub frame: Frame,
    /// Whether it is an end that is seen, not the upper side.
    pub end: bool,
    /// 0 to 1: how much of a piece close by stands over it.
    pub under: f32,
}

/// Follows the line of sight of a pixel down to the first piece it meets. `high` is how high the slope is over a
/// point, with nothing on it, and where on the slope that is.
pub fn seen(
    c: &Cover,
    px: f32,
    seed: u32,
    (x, y, z): (f32, f32, f32),
    caps: impl Fn(f32, f32) -> f32,
    slope: impl Fn(f32, f32) -> Option<(f32, Lie)>,
) -> Option<Seen> {
    let over = |x: f32, y: f32| {
        slope(x, y).map(|(h, at)| {
            let b = bit(c, px, at, seed);
            (h + b.high.max(caps(x, y)), b, at)
        })
    };
    let top = |x: f32, y: f32| over(x, y).map(|o| o.0);
    // A pixel to the south and a pixel up are the same on the picture.
    let line = y - z;
    let meets = |y: f32| top(x, y).is_some_and(|h| h >= y - line);
    let most = 2.6 * c.thick * px + 2.0;
    let (mut clear, mut at) = (y + most, None);
    while clear > y - 3.0 {
        if meets(clear - 0.5) {
            at = Some(clear - 0.5);
            break;
        }
        clear -= 0.5;
    }
    let mut hit = at?;
    for _ in 0..3 {
        let half = (hit + clear) * 0.5;
        if meets(half) {
            hit = half;
        } else {
            clear = half;
        }
    }
    let (_, bit, lie) = over(x, hit)?;
    let here = hit - line;
    let around = |dx: f32, dy: f32| top(x + dx, hit + dy).unwrap_or(here);
    let lean = |a: f32, b: f32| ((a - b) / 1.2).clamp(-2.5, 2.5);
    let bare = |dx: f32, dy: f32| slope(x + dx, hit + dy).map_or(here - bit.high, |s| s.0);
    let plain = [
        lean(bare(-0.6, 0.0), bare(0.6, 0.0)),
        lean(bare(0.0, -0.6), bare(0.0, 0.6)),
    ];
    // Of a slope that is not toward the viewer hardly a pixel is seen of each piece, too few to tell how it lies.
    let much = match plain[1] {
        n if n < -0.2 => 0.2,
        n if n < 0.2 => 0.4,
        _ => 0.8,
    };
    let n = [
        lean(around(-0.6, 0.0), around(0.6, 0.0)),
        lean(around(0.0, -0.6), around(0.0, 0.6)),
    ];
    let n = [
        plain[0] + (n[0] - plain[0]) * much,
        plain[1] + (n[1] - plain[1]) * much,
        1.0,
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt();
    // Whatever ends just uphill of here keeps the light from it.
    let mut under = 0.0f32;
    for up in [1.0, 2.0] {
        let b = bit_up(c, px, lie, up, seed);
        under =
            under.max(((b - bit.high) / (0.5 * c.thick * px).max(0.4) - 0.3 * up).clamp(0.0, 1.0));
    }
    Some(Seen {
        bit,
        lie,
        frame: Frame {
            out: n.map(|v| v / len),
            along: [1.0, 0.0, 0.0],
            down: [0.0, 1.0, 0.0],
        },
        end: n[0].hypot(n[1]) > plain[0].hypot(plain[1]) + 0.7,
        under,
    })
}

fn bit_up(c: &Cover, px: f32, at: Lie, up: f32, seed: u32) -> f32 {
    let at = Lie { v: at.v + up, ..at };
    bit(c, px, at, seed).high
}

/// The color of what is seen: each piece has a tone of its own, a bright lower edge and a dark end.
pub fn ink(stock: &Stock, material: u16, c: &Cover, px: f32, s: &Seen) -> Ink {
    let m = stock.material(material);
    if matches!(c.form, CoverForm::Turf) {
        return stock.ground_ink(
            material,
            &Spot {
                u: s.lie.u / px + 256.0,
                v: 256.0 - s.lie.v / px,
                px: [px; 2],
                period: [8.0, 8.0],
                time: 0.0,
                flow: None,
                variant: 0,
                lively: 1.0,
                patch: None,
            },
        );
    }
    let own = match (unit(s.bit.id, 1) * 100.0) as u32 {
        0..14 => -1.0,
        14..24 => 1.0,
        _ => 0.0,
    };
    let straw = matches!(c.form, CoverForm::Straw);
    let own = if straw {
        // Bundles are all alike, but no two straws are.
        let n = noise(
            s.lie.u / px,
            s.lie.v / px * 0.15,
            0.05,
            [64.0; 2],
            s.lie.v as u32 / 64,
        );
        if n > 0.68 {
            1.0
        } else if n < 0.3 {
            -1.0
        } else {
            0.0
        }
    } else {
        own
    };
    let edge = if s.end {
        -1.0
    } else if s.bit.from_end < 1.4 {
        1.0
    } else {
        0.0
    };
    plain(
        m.ramp.index,
        (MIDDLE + own + edge - (2.0 * s.under).round()).max(0.0),
    )
}

impl House<'_> {
    /// Pixels up a slope from its edge to a point so far in from the wall, by its own length.
    fn up_slope(&self, k: &Block, d: f32) -> f32 {
        if k.tower {
            return (d + self.over) * (1.0f32 + 1.3 * 1.3).sqrt();
        }
        // In a few steps, as most of them bend.
        let n = 6;
        let step = (d + self.over) / n as f32;
        (0..n)
            .map(|i| {
                let at = -self.over + (i as f32 + 0.5) * step;
                let rise = self
                    .line
                    .at(at / k.reach)
                    .1
                    .min(if at < 0.0 { 1.0 } else { 9.0 });
                let rise = rise * self.shell.roof.pitch;
                step * (1.0 + rise * rise).sqrt()
            })
            .sum()
    }

    pub fn lie(&self, k: &Block, x: f32, y: f32) -> Lie {
        let (side, d, _) = k.slope(x, y);
        let (dx, dy) = super::form::SIDES[side];
        Lie {
            u: x * dy - y * dx,
            v: self.up_slope(k, d),
        }
    }

    /// What is seen of a slope at a hit, and what it is made of there.
    pub fn covered(&self, stock: &Stock, h: &At, material: u16) -> Option<(Ink, Frame, u16)> {
        let p = self.px;
        let k = &self.blocks[h.block as usize];
        let (x, y, z) = (h.x as f32 + 0.5, h.y as f32 + 0.5, h.z as f32);
        let mut material = material;
        if !k.tower {
            let c = cover_of(stock.material(material));
            let at = self.lie(k, x, y);
            material = self
                .mended(stock, at.v / (c.h * p), at.u / (c.w * p), &c)
                .unwrap_or(material);
        }
        let c = cover_of(stock.material(material));
        // Round caps, one after the other, along the ridge and the hips.
        let cap = (p * 0.16).max(2.5);
        let cap_high = 1.9 * c.thick.max(0.05) * p;
        let caps = |x: f32, y: f32| {
            let ridge = k.slope(x, y).2.max(0.0) / cap;
            if ridge >= 1.0 {
                return 0.0;
            }
            let along = self.lie(k, x, y).u / (p * 0.3);
            let joint = if along - along.floor() < 0.12 {
                0.7
            } else {
                1.0
            };
            cap_high * joint * (1.0 - ridge * ridge).sqrt()
        };
        let s = seen(&c, p, self.b.seed, (x, y, z), caps, |x, y| {
            (k.nearest(x, y).1 >= -self.over - 0.5)
                .then(|| (k.walls + self.rise(k, x, y), self.lie(k, x, y)))
        })?;
        let mut ink = ink(stock, material, &c, p, &s);
        let ridge = k.slope(x, y).2;
        if ridge < cap && caps(x, y) > s.bit.high {
            let along = s.lie.u / (p * 0.3);
            let joint = along - along.floor() < 0.12;
            ink = plain(
                stock.material(material).ramp.index,
                if joint { MIDDLE - 2.0 } else { MIDDLE + 1.0 },
            );
        }
        Some((ink, s.frame, material))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PX: f32 = 32.0;

    /// A slope that rises one for one away from a side, seen at many places.
    fn all(form: CoverForm, out: (f32, f32)) -> Vec<Seen> {
        let c = Cover {
            form,
            w: 0.25,
            h: 0.25,
            thick: 0.07,
            uneven: 0.1,
        };
        let slope = |x: f32, y: f32| {
            let d = 400.0 - x * out.0 - y * out.1;
            let u = x * out.1 - y * out.0;
            Some((
                0.8 * d,
                Lie {
                    u,
                    v: d * (1.0f32 + 0.64).sqrt(),
                },
            ))
        };
        (0..1600)
            .filter_map(|i| {
                let (x, y) = ((i % 40) as f32 + 0.5, (i / 40) as f32 + 0.5);
                let z = slope(x, y)?.0;
                seen(&c, PX, 7, (x, y, z), |_, _| 0.0, slope)
            })
            .collect()
    }

    /// The ends of tiles look down their own slope, whichever way that goes. A pattern drawn on the picture has them
    /// look the same way on all.
    #[test]
    fn pieces_lie_on_their_own_slope() {
        for form in [CoverForm::Round, CoverForm::Square, CoverForm::Barrel] {
            for out in [(0.0, 1.0), (1.0, 0.0), (-1.0, 0.0)] {
                let all = all(form, out);
                assert_eq!(all.len(), 1600, "{form:?} {out:?}: a hole");
                let down = |s: &Seen| s.frame.out[0] * out.0 + s.frame.out[1] * out.1;
                let mean = |of: &dyn Fn(&&Seen) -> bool| {
                    let some: Vec<f32> = all.iter().filter(of).map(down).collect();
                    (
                        some.iter().sum::<f32>() / some.len().max(1) as f32,
                        some.len(),
                    )
                };
                let (flat, _) = mean(&|s| s.bit.from_end > 3.0);
                let (ends, many) = mean(&|s| s.bit.from_end < 0.5);
                assert!(many > 30, "{form:?} {out:?}: {many} ends");
                assert!(ends > flat + 0.05, "{form:?} {out:?}: {ends} {flat}");
            }
        }
    }

    #[test]
    fn a_piece_is_thickest_at_its_end() {
        let c = Cover {
            form: CoverForm::Square,
            w: 0.3,
            h: 0.25,
            thick: 0.06,
            uneven: 0.0,
        };
        let at = |v: f32| bit(&c, PX, Lie { u: 4.0, v }, 1);
        assert!(at(8.5).high > at(12.0).high && at(12.0).high > at(15.5).high);
        assert!(at(16.2).high > at(15.8).high + 0.5 * c.thick * PX);
    }
}
