//! How far beyond the window the picture goes on. A shadow, a glow or a reflection in view may come from something
//! that is not, so what may throw one is drawn as well. Else it would come and go as one looks around.

use core_::Point;

/// The longest way a ray toward the sun goes, in pixels along the picture's longer axis. `light.wgsl` has the same.
pub const RAY: i32 = 150;
/// How far what shines spills over: four times what `bloom.wgsl` reads around a pixel of its small pictures, and the
/// way from one of those to the next.
const GLOW: i32 = 36;
/// A pixel of those small pictures is so many wide. The room begins at a multiple of it in the world, or glows would
/// change shape with every pixel one looks further.
const GRID: i32 = 4;

/// Left, top, right and bottom, the latter two excluded.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub from: Point,
    pub to: Point,
}

impl Rect {
    fn wider(self, [left, top, right, bottom]: [i32; 4]) -> Self {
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
    /// Where pictures are drawn, as their shadows or reflections may get there.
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
        // what shows in water, twice its `TALL` to the north, and whether there is water below a pile, a tile south.
        let (side, north, south_of) = (px * 5 / 8 + 6, px * 4 + 4, px * 5 / 4 + 4);
        let [east, south] = toward.map_or([0; 2], |t| {
            let step = ray(t);
            step.map(|v| (v * RAY as f32) as i32 + v.signum() as i32)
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
        let ray = RAY + 1;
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

/// A step of a ray toward the sun on the picture, as `light.wgsl` takes it: a pixel along the longer axis.
fn ray([east, south, up]: [f32; 3]) -> [f32; 2] {
    let down = south - up;
    let long = east.abs().max(down.abs()).max(0.35);
    [east / long, down / long]
}

#[cfg(test)]
mod tests {
    use super::*;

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
            let step = ray(toward);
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
