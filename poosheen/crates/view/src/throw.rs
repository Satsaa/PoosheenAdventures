//! Which shapes throw which shadows. Each caster in the light of the sun, and each near a lamp, gives its shapes once,
//! and `mask.wgsl` lays the shadow of each onto the picture. Lights whose light may meet have a color each there, so
//! that the light pass finds the shadows of one in one place: see [`Plan`].

use crate::frame::Lamp;
use crate::shade::{length, stands_in_light};
use bytemuck::{Pod, Zeroable};
use std::ops::Range;
use std::sync::Arc;

/// Lights whose shadows one layer of the mask holds, one in each of its colors.
const COLORS: usize = 4;
/// The least layers a mask may have: old cards take an array of one for a plain picture.
pub const LEAST_LAYERS: usize = 2;
/// The most, so shadows of so many times [`COLORS`] lights can lie on one spot. Weaker lamps beyond have none.
pub const MOST_LAYERS: usize = 4;

/// Something that throws shadows.
pub struct Caster {
    /// Where it stands in space, in pixels: east, south, up.
    pub at: [i32; 3],
    /// See [`crate::Sprite::girth`].
    pub girth: f32,
    /// Its shapes, as numbers in [`crate::parts::Parts`].
    pub heads: Arc<[u32]>,
}

/// A shape in the light of one lamp or the sun, as `mask.wgsl` reads it.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug, PartialEq, Eq)]
pub struct Cast {
    at: [i32; 2],
    /// Height, and which lamp or -1.
    what: [i16; 2],
    part: u32,
    /// How long the shadow is in 1/16 pixels, and which color it goes to.
    long: [u16; 2],
}

pub const LAYOUT: [wgpu::VertexAttribute; 4] =
    wgpu::vertex_attr_array![0 => Sint32x2, 1 => Sint16x2, 2 => Uint32, 3 => Uint16x2];

/// All shadows of a picture.
#[derive(Default)]
pub struct Plan {
    pub list: Vec<Cast>,
    /// What of the list goes to which layer.
    pub layers: Vec<Range<u32>>,
    /// For each lamp the color that holds its shadows, counted from 1 over all layers, or 0 for none.
    pub lamps: Vec<u8>,
    /// Whether the first color of all holds the shadows of the sun.
    pub sun: bool,
}

impl Plan {
    /// Only the first `many` lamps throw any, `longer` times as long as usual.
    pub fn new(
        casters: &[Caster],
        sun: bool,
        (lamps, many): (&[Lamp], usize),
        longer: f32,
    ) -> Self {
        let mut colors: Vec<Vec<Cast>> = vec![Vec::new(); MOST_LAYERS * COLORS];
        let mut add = |c: &Caster, lamp: i16, long: f32, color: usize| {
            let [x, y, z] = c.at;
            colors[color].extend(c.heads.iter().map(|part| Cast {
                at: [x, y],
                what: [z as i16, lamp],
                part: *part,
                long: [(long * 16.0) as u16, (color % COLORS) as u16],
            }));
        };
        let sun = sun && casters.iter().any(|c| !c.heads.is_empty());
        if sun {
            for c in casters {
                add(c, -1, 0.0, 0);
            }
        }
        // The strongest first, then by where they are, so that who has none does not change with the order.
        let lamps_near = &lamps[..many.min(lamps.len())];
        let mut order: Vec<usize> = (0..lamps_near.len()).collect();
        order.sort_by(|a, b| {
            let of = |i: &usize| (&lamps[*i], lamps[*i].reach * lamps[*i].power);
            let ((a, p), (b, q)) = (of(a), of(b));
            q.total_cmp(&p)
                .then((a.at.y, a.at.x, a.z).cmp(&(b.at.y, b.at.x, b.z)))
        });
        let mut out = vec![0; lamps.len()];
        let mut taken: Vec<Vec<usize>> = vec![Vec::new(); MOST_LAYERS * COLORS];
        for i in order {
            let l = &lamps[i];
            let near = |c: &&Caster| {
                let [x, y, z] = c.at;
                let (dx, dy) = ((x - l.at.x) as f32, (y - l.at.y - l.z) as f32);
                let far = (dx * dx + dy * dy).sqrt();
                // Of what stands on another floor the head may still reach into the light.
                far < l.reach + c.girth
                    && stands_in_light(c.girth, far)
                    && (z as f32) < (l.z + l.up) as f32 + l.reach
            };
            let mut all = casters.iter().filter(near).peekable();
            if all.peek().is_none() {
                continue;
            }
            let free = (usize::from(sun)..taken.len())
                .find(|c| taken[*c].iter().all(|o| !meet(l, &lamps[*o])));
            let Some(color) = free else { continue };
            taken[color].push(i);
            out[i] = color as u8 + 1;
            for c in all {
                add(c, i as i16, length(c.girth) * longer, color);
            }
        }
        let mut list = Vec::with_capacity(colors.iter().map(Vec::len).sum());
        let mut layers = Vec::new();
        for layer in colors.chunks(COLORS) {
            let from = list.len() as u32;
            layer.iter().for_each(|c| list.extend(c));
            layers.push(from..list.len() as u32);
        }
        while layers.last().is_some_and(Range::is_empty) {
            layers.pop();
        }
        Self {
            list,
            layers,
            lamps: out,
            sun,
        }
    }
}

/// Whether there may be a pixel of the picture that both light. How high it is may make up for how far south it is.
fn meet(a: &Lamp, b: &Lamp) -> bool {
    let up = |l: &Lamp| l.at.y - l.up;
    let (dx, dy) = ((a.at.x - b.at.x) as f32, (up(a) - up(b)) as f32);
    let r = a.reach + b.reach;
    dx * dx + dy * dy * 0.5 < r * r
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_::Point;

    fn lamp(x: i32, power: f32) -> Lamp {
        Lamp {
            at: Point::new(x, 0),
            z: 0,
            up: 20,
            reach: 100.0,
            color: [1.0; 3],
            power,
        }
    }

    fn caster(x: i32, y: i32) -> Caster {
        Caster {
            at: [x, y, 0],
            girth: 5.0,
            heads: Arc::from([1, 4, 6]),
        }
    }

    #[test]
    fn lamps_that_meet_have_colors_of_their_own() {
        let lamps: Vec<Lamp> = (0..40).map(|i| lamp(i * 50, 1.0)).collect();
        let all: Vec<Caster> = (0..40).map(|i| caster(i * 50 + 20, 10)).collect();
        for sun in [false, true] {
            let p = Plan::new(&all, sun, (&lamps, 40), 1.0);
            assert_eq!(p.sun, sun);
            for (i, a) in p.lamps.iter().enumerate() {
                assert!(*a > u8::from(sun), "lamp {i}");
                for (k, b) in p.lamps.iter().enumerate().filter(|(k, _)| *k != i) {
                    assert!(a != b || !meet(&lamps[i], &lamps[k]), "{i} and {k}");
                }
            }
            for (l, range) in p.layers.iter().enumerate() {
                for c in &p.list[range.start as usize..range.end as usize] {
                    let color = l * COLORS + usize::from(c.long[1]);
                    let own = usize::try_from(c.what[1]).map_or(1, |i| usize::from(p.lamps[i]));
                    assert_eq!(color + 1, own);
                }
            }
        }
    }

    #[test]
    fn where_there_are_too_many_the_strong_ones_keep_theirs() {
        let lamps: Vec<Lamp> = (0..30).map(|i| lamp(i, i as f32)).collect();
        let p = Plan::new(&[caster(50, 0)], true, (&lamps, 30), 1.0);
        assert!(p.lamps[..15].iter().all(|c| *c == 0));
        assert!(p.lamps[15..].iter().all(|c| *c > 0));
    }

    #[test]
    fn what_carries_a_lamp_or_is_far_from_it_is_not_in_its_way() {
        let p = Plan::new(
            &[caster(1, 0), caster(200, 0)],
            false,
            (&[lamp(0, 1.0)], 1),
            1.0,
        );
        assert!(p.list.is_empty() && p.layers.is_empty() && p.lamps == [0]);
        let mut thin = caster(30, 0);
        thin.girth = 0.0;
        assert!(
            Plan::new(&[thin], false, (&[lamp(0, 1.0)], 1), 1.0)
                .list
                .is_empty()
        );
    }
}
