//! Marks that must stay readable, such as eyes: drawn in whole pixels on top of the finished surface. They
//! keep their places to each other and move with their bone as one, and never leave the solid they are on.

use crate::pose::{Camera, Joint, bone};
use crate::solid::Placed;
use crate::vec::{dot, sub};
use content::Model;
use content::model::{Mark, Shape, V3};

/// Whole pixels to paint with a skin, if the surface there is what the mark is on.
pub struct Stamp {
    pub skin: usize,
    pub on: usize,
    /// Which way it looks out from its bone.
    pub out: V3,
    /// The skin of one pixel in it, and which.
    pub glint: Option<(usize, (i32, i32))>,
    /// Its middle, to tell whether that side is turned to the viewer.
    pub middle: V3,
    pub pixels: Vec<(i32, i32)>,
    /// Middle of the pixels.
    pub at: (i32, i32),
    /// How far the surface may be from `middle`, in tiles.
    pub within: f32,
}

impl Stamp {
    fn meets(&self, other: &Self) -> bool {
        self.pixels.iter().any(|a| {
            let near = |b: &(i32, i32)| (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1;
            other.pixels.iter().any(near)
        })
    }
}

pub fn stamps(model: &Model, joints: &[Joint], camera: Camera, px: u16) -> Vec<Stamp> {
    let mut out = Vec::new();
    for mark in &model.marks {
        if !mark.keep || px < mark.from {
            continue;
        }
        let own = bone(model, &mark.bone);
        let on = mark.on.as_ref().map_or(own, |b| bone(model, b));
        for mirrored in [false, true] {
            if mirrored && !mark.mirror {
                continue;
            }
            let Some(s) = stamp(mark, own, on, mirrored, joints, camera) else {
                continue;
            };
            // From the side the two of a pair run into each other: then only the nearer is drawn.
            if mirrored
                && !matches!(mark.shape, Shape::Limb { .. })
                && let Some(twin) = out.pop_if(|t: &mut Stamp| t.meets(&s))
            {
                let depth = |s: &Stamp| dot(s.out, camera.away());
                out.push(if depth(&twin) < depth(&s) { twin } else { s });
            } else {
                out.push(s);
            }
        }
    }
    out
}

fn stamp(
    mark: &Mark,
    own: usize,
    on: usize,
    mirrored: bool,
    joints: &[Joint],
    camera: Camera,
) -> Option<Stamp> {
    let placed = Placed::new(
        mark.shape,
        mark.at,
        mark.turn,
        mirrored,
        &joints[own],
        camera,
    )?;
    // The bone it is on goes to a whole pixel first, so that all its marks go together.
    let base = camera.flat(joints[on].at).map(|v| (v * camera.px).round());
    let local = |p: V3| {
        let [x, y] = camera.flat(p);
        [x * camera.px - base[0], y * camera.px - base[1]]
    };
    let mut pixels = Vec::new();
    let mut glint = None;
    let base = base.map(|v| v as i32);
    if let Shape::Limb { to, from_r, .. } = mark.shape {
        // A stroke.
        let (a, b) = (local(placed.at), local(placed.world(to)));
        let wide = (from_r * 2.0 * camera.px).round().max(1.0) as i32;
        let cell = |v: f32| if v < 0.0 { -((-v).ceil()) } else { v.floor() } as i32;
        let (a, b) = (a.map(cell), b.map(cell));
        let steps = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()).max(1);
        for s in 0..=steps {
            let along =
                |i: usize| a[i] + ((b[i] - a[i]) as f32 * s as f32 / steps as f32).round() as i32;
            for k in 0..wide {
                pixels.push((base[0] + along(0), base[1] + along(1) + k));
            }
        }
    } else {
        let r = placed.reach(camera).map(|v| v * camera.px);
        let size = [r[2] - r[0], r[3] - r[1]].map(|s| s.round().max(1.0));
        let corner: [f32; 2] = std::array::from_fn(|i| {
            ((r[i] + r[i + 2]) * 0.5 - base[i] as f32 - size[i] * 0.5).round()
        });
        let [w, h] = size.map(|s| s as i32);
        if w >= 2 && h >= 3 {
            let at = [w.min(4) / 4, 1].map(|v| v.max(0));
            let at = (
                base[0] + corner[0] as i32 + at[0],
                base[1] + corner[1] as i32 + at[1],
            );
            glint = mark.glint.map(|skin| (skin, at));
        }
        let round = !matches!(mark.shape, Shape::Box(..));
        for y in 0..h {
            for x in 0..w {
                let from_middle = |v: i32, n: i32| (v as f32 + 0.5) / n as f32 * 2.0 - 1.0;
                let (u, v) = (from_middle(x, w), from_middle(y, h));
                if round && w > 2 && h > 2 && u * u + v * v > 1.12 {
                    continue;
                }
                pixels.push((
                    base[0] + corner[0] as i32 + x,
                    base[1] + corner[1] as i32 + y,
                ));
            }
        }
    }
    pixels.sort_unstable();
    pixels.dedup();
    let n = pixels.len() as i32;
    let at = (
        pixels.iter().map(|p| p.0).sum::<i32>().div_euclid(n),
        pixels.iter().map(|p| p.1).sum::<i32>().div_euclid(n),
    );
    Some(Stamp {
        skin: mark.skin,
        on,
        out: sub(placed.at, joints[on].at),
        glint,
        middle: placed.at,
        pixels,
        at,
        within: 0.14,
    })
}
