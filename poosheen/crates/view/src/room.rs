//! How far beyond the window the picture goes on. A shadow or a glow in view may come from something
//! that is not, so what may throw one is drawn as well. Else it would come and go as one looks around.

use core_::Point;

/// The longest way a ray toward the sun goes, in pixels along the picture's longer axis: the most that
/// `Knob::ShadowLand` can be. The shadows of things are not looked for pixel by pixel, and may be longer.
pub const RAY: i32 = 150;
/// How far what shines spills over: four times what `bloom.wgsl` reads around a pixel of its small pictures, and the
/// way from one of those to the next.
const GLOW: i32 = 36;
/// How far around a pixel its shadow may be asked for, to blur it: `WIDEST` in `light.wgsl`, and as much more as a spot of
/// coarse shadows is wide.
pub const BLUR: i32 = 24;
/// A pixel of those small pictures is so many wide. The room begins at a multiple of it in the world, or glows would
/// change shape with every pixel one looks further. And at one of the largest spot of shadows, which is wider.
const GRID: i32 = crate::frame::MOST_SPOT as i32;

/// Left, top, right and bottom, the latter two excluded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub from: Point,
    pub to: Point,
}

impl Rect {
    pub fn wider(self, [left, top, right, bottom]: [i32; 4]) -> Self {
        Self {
            from: Point::new(self.from.x - left, self.from.y - top),
            to: Point::new(self.to.x + right, self.to.y + bottom),
        }
    }

    /// How far a spot is from the middle.
    pub fn far(&self, at: Point) -> i32 {
        let off = |from: i32, to: i32, v: i32| (v - (from + to) / 2).abs();
        off(self.from.x, self.to.x, at.x).max(off(self.from.y, self.to.y, at.y))
    }

    /// The same as left, top, width and height, seen from a corner.
    pub const fn within(&self, corner: Point) -> [u32; 4] {
        [
            (self.from.x - corner.x) as u32,
            (self.from.y - corner.y) as u32,
            (self.to.x - self.from.x) as u32,
            (self.to.y - self.from.y) as u32,
        ]
    }

    const fn on_grid(self) -> Self {
        Self {
            from: Point::new(
                self.from.x.div_euclid(GRID) * GRID,
                self.from.y.div_euclid(GRID) * GRID,
            ),
            to: Point::new(
                -(-self.to.x).div_euclid(GRID) * GRID,
                -(-self.to.y).div_euclid(GRID) * GRID,
            ),
        }
    }
}

/// Three rectangles of world pixels, each within the next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Room {
    /// What the window shows.
    pub seen: Rect,
    /// What is lit, as its glow may get there.
    pub lit: Rect,
    /// Where pictures are drawn, as their shadows may get there.
    pub drawn: Rect,
    /// Size of the pictures that hold it. It stays the same as the sun goes round.
    pub size: (u32, u32),
}

impl Room {
    /// `toward` leads to the sun, if that throws shadows. `px` are pixels per tile, and `most` is the largest picture
    /// the card can hold.
    pub fn new(
        corner: Point,
        window: (u32, u32),
        toward: Option<[f32; 3]>,
        px: i32,
        most: u32,
    ) -> Self {
        let seen = Rect {
            from: corner,
            to: Point::new(corner.x + window.0 as i32, corner.y + window.1 as i32),
        };
        // Light on a pixel also asks what is around it: rock that turns, up to half a tile away, and `water.wgsl`
        // whether there is water below a pile, a tile south. What shows in water need not be here: see `mirror.rs`.
        let (side, south_of) = (px * 5 / 8 + 6, px * 5 / 4 + 4);
        let north = side;
        let [east, south] = toward.map_or([0; 2], |t| {
            let [x, y, z] = ray(t);
            [x, y - z].map(|v| (v * RAY as f32) as i32 + v.signum() as i32 * (1 + BLUR))
        });
        let around = [
            side.max(-east),
            north.max(-south),
            side.max(east),
            south_of.max(south),
        ];
        let lit = seen.wider([GLOW; 4]).on_grid();
        let drawn = lit.wider(around).on_grid();
        // The sun is on one side only, whichever.
        let ray = RAY + 1 + BLUR;
        let across = side + side.max(ray);
        let down = (north.max(ray) + south_of).max(north + south_of.max(ray));
        let hold = |n: u32, more: i32| (n + (2 * GLOW + 4 * GRID + more) as u32).min(most);
        let size = (hold(window.0, across), hold(window.1, down));
        Self {
            seen,
            lit,
            drawn,
            size,
        }
        .held()
    }

    /// Whether not all of it could be drawn.
    pub const fn is_cut(&self) -> bool {
        self.drawn.to.x - self.drawn.from.x >= self.size.0 as i32
            || self.drawn.to.y - self.drawn.from.y >= self.size.1 as i32
    }

    /// Where shadows are asked for: around what is lit too, or they would be blurred with what is not there.
    pub fn shaded(&self) -> Rect {
        let (l, d) = (self.lit.wider([BLUR; 4]), self.drawn);
        Rect {
            from: Point::new(l.from.x.max(d.from.x), l.from.y.max(d.from.y)),
            to: Point::new(l.to.x.min(d.to.x), l.to.y.min(d.to.y)),
        }
    }

    /// Whether it begins where spots of so many pixels do, wherever on the map it is.
    pub const fn on_spots(&self, grain: i32) -> bool {
        let at = self.drawn.from;
        at.x.rem_euclid(grain) == 0 && at.y.rem_euclid(grain) == 0
    }

    /// Where that stands whose shadow may get to what is lit, if it is at most `most` steps long. More than is drawn.
    pub fn throws(&self, toward: Option<[f32; 3]>, most: f32) -> Rect {
        let [east, south] = toward.map_or([0; 2], |t| {
            let [x, y, z] = ray(t);
            [x, y - z].map(|v| (v * most).ceil() as i32)
        });
        let l = self.shaded();
        let far = l.wider([-east, -south, east, south].map(|v| v.max(0)));
        let d = self.drawn;
        Rect {
            from: Point::new(d.from.x.min(far.from.x), d.from.y.min(far.from.y)),
            to: Point::new(d.to.x.max(far.to.x), d.to.y.max(far.to.y)),
        }
    }

    /// Cut where the card's largest picture ends, from the outside in. What is seen always fits.
    fn held(mut self) -> Self {
        let cut = |from: &mut i32, to: &mut i32, seen: (i32, i32), size: u32| {
            let size = size as i32;
            if *to - *from > size {
                *from = (*from).max(seen.1 - size).min(seen.0);
                *to = *from + size;
            }
        };
        let (s, size) = (self.seen, self.size);
        for r in [&mut self.drawn, &mut self.lit] {
            cut(&mut r.from.x, &mut r.to.x, (s.from.x, s.to.x), size.0);
            cut(&mut r.from.y, &mut r.to.y, (s.from.y, s.to.y), size.1);
        }
        let d = self.drawn;
        let l = &mut self.lit;
        l.from = Point::new(l.from.x.max(d.from.x), l.from.y.max(d.from.y));
        l.to = Point::new(l.to.x.min(d.to.x), l.to.y.min(d.to.y));
        self
    }
}

/// A step of a ray toward the sun, as the shaders take it: east, south and up, and a pixel long along the longer axis of
/// the picture.
pub fn ray([east, south, up]: [f32; 3]) -> [f32; 3] {
    let long = east.abs().max((south - up).abs()).max(0.35);
    [east, south, up].map(|v| v / long)
}

/// Where the shadow of something ends on the picture, seen from what throws it: `high` pixels over the ground, in a light
/// that `step` leads to, and at most so many steps long.
pub fn falls([x, y, z]: [f32; 3], high: f32, most: f32) -> [i32; 2] {
    let long = (high.max(0.0) / z.max(0.01)).min(most);
    [x, y - z].map(|v| (-v * long).round() as i32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knobs::{Knob, Knobs};

    #[test]
    fn a_room_holds_every_ray_and_never_changes_its_size() {
        let window = (300, 200);
        let size = Room::new(Point::new(0, 0), window, None, 32, 8192).size;
        for i in 0..360 {
            let (sin, cos) = (i as f32).to_radians().sin_cos();
            let up = 0.1 + (i % 9) as f32 * 0.1;
            let flat = (1.0 - up * up).sqrt();
            let toward = [sin * flat, -cos * flat, up];
            let corner = Point::new(i * 7 - 900, 500 - i * 11);
            let r = Room::new(corner, window, Some(toward), 32, 8192);
            assert_eq!(r.size, size);
            let [x, y, z] = ray(toward);
            let step = [x, y - z];
            for (x, y) in [
                (r.lit.from.x, r.lit.from.y),
                (r.lit.to.x - 1, r.lit.to.y - 1),
            ] {
                let end = [x as f32, y as f32];
                let end: [f32; 2] = std::array::from_fn(|k| end[k] + 0.5 + step[k] * RAY as f32);
                assert!(end[0] >= r.drawn.from.x as f32 && end[0] < r.drawn.to.x as f32);
                assert!(end[1] >= r.drawn.from.y as f32 && end[1] < r.drawn.to.y as f32);
            }
            let [_, _, w, h] = r.drawn.within(r.drawn.from);
            assert!(w <= size.0 && h <= size.1, "{w}x{h} in {size:?}");
            assert_eq!(r.drawn.from.x.rem_euclid(GRID), 0);
        }
    }

    #[test]
    fn the_shadow_of_a_tall_tree_is_whole_when_the_sun_is_low() {
        // As low as it gets while it still shines with all its strength, on each side.
        for from in [108.0_f32, 246.0] {
            let ((sin, cos), (up, flat)) =
                (from.to_radians().sin_cos(), 22_f32.to_radians().sin_cos());
            let toward = [sin * flat, -cos * flat, up];
            let step = ray(toward);
            // Five tiles.
            let high = 160.0;
            let most = Knobs::default()[Knob::ShadowLength];
            assert!(
                high / step[2] <= most,
                "{from}: {} of {most}",
                high / step[2]
            );
            assert_eq!(falls(step, high, most), falls(step, high, f32::MAX));
            // Away from the sun, and not without end.
            let [x, _] = falls(step, high, most);
            assert!(x as f32 * step[0] < 0.0);
            assert!(falls(step, 100.0 * high, most)[0].abs() as f32 <= most + 1.0);
            // And it is there while the tree itself is far out of view.
            let r = Room::new(Point::new(0, 0), (300, 200), Some(toward), 32, 8192);
            let all = r.throws(Some(toward), most);
            let [dx, dy] = falls(step, high, most);
            for end in [r.lit.from, Point::new(r.lit.to.x - 1, r.lit.to.y - 1)] {
                let (x, y) = (end.x - dx, end.y - dy);
                assert!(x >= all.from.x && x <= all.to.x, "{from}: {x} of {all:?}");
                assert!(y >= all.from.y && y <= all.to.y, "{from}: {y} of {all:?}");
            }
        }
    }

    #[test]
    fn a_small_card_still_shows_all_of_the_window() {
        for most in [300, 310, 420, 500] {
            let window = (300, 200);
            let r = Room::new(Point::new(5, 7), window, Some([0.9, 0.3, 0.3]), 32, most);
            let [x, y, w, h] = r.seen.within(r.drawn.from);
            let [_, _, dw, dh] = r.drawn.within(r.drawn.from);
            assert!(dw <= r.size.0 && dh <= r.size.1 && r.size.0 <= most);
            assert!(r.drawn.from.x <= 5 && r.drawn.from.y <= 7);
            assert!(x + w <= dw && y + h <= dh);
        }
    }
}
