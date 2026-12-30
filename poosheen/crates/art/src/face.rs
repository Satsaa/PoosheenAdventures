//! Marks that must stay readable, such as eyes: drawn in whole pixels on top of the finished surface. They
//! keep their places to each other and move with their bone as one, and never leave the solid they are on.

use crate::look::{Ink, RIM, ink};
use crate::pose::{Camera, Joint, bone};
use crate::solid::Placed;
use crate::vec::{add, dot, sub, unit};
use content::Model;
use content::model::{Gaze, Mark, Shape, V3};

/// One of the whole pixels of a mark.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Dot {
    pub at: (i32, i32),
    pub skin: usize,
    pub tone: u8,
}

/// The tone of plain paint, of a light in its own color, and of the side of an eye turned down.
const PLAIN: u8 = 128;
pub const LIGHT: u8 = 208;
const LOW: u8 = 92;

/// Whole pixels to paint, if the surface there is what the mark is on.
pub struct Stamp {
    /// The bone that holds it, and the one it is painted on.
    pub own: usize,
    pub on: usize,
    /// Its middle, to tell whether that side is turned to the viewer.
    pub middle: V3,
    pub pixels: Vec<Dot>,
    /// Projected center, for marks that would touch.
    pub at: (i32, i32),
    /// How far the surface may be from `middle`, in tiles.
    pub within: f32,
    /// The skin of the dark, if it is an eye that looks out of one.
    pub dark: Option<usize>,
    /// Least visible iris area, in pixels, to read as an eye after occlusion.
    min_lit: usize,
    /// Full-size eyes get a one-pixel outline on the visible surface.
    rim: bool,
}

impl Stamp {
    pub fn clip(&mut self, visible: impl Fn((i32, i32)) -> bool) {
        self.pixels.retain(|p| visible(p.at));
        let Some(skin) = self.dark else { return };
        let lit = self.pixels.iter().filter(|p| p.skin != skin).count();
        if lit < self.min_lit {
            self.pixels.clear();
            return;
        }
        if !self.rim {
            return;
        }

        // A rim one pixel thick in the socket goes to less than a pixel
        // as the head turns. Trace the visible shape instead, testing each
        // new pixel against the same muzzle, brow and silhouette.
        let mut seen: std::collections::HashSet<_> = self.pixels.iter().map(|p| p.at).collect();
        for i in 0..self.pixels.len() {
            let (x, y) = self.pixels[i].at;
            for at in [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)] {
                if seen.insert(at) && visible(at) {
                    self.pixels.push(Dot {
                        at,
                        skin,
                        tone: PLAIN,
                    });
                }
            }
        }
    }
}

/// Whether two pixels touch, if only at a corner.
pub const fn near(a: (i32, i32), b: (i32, i32)) -> bool {
    (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
}

/// Sample the continuous lid and iris in the final pixel grid. Resampling an
/// already stepped lid gives it teeth when the head rolls. The pupil and
/// reflection each occupy a single run of connected pixels in their own axis.
fn scowl(mark: &Mark, dark: usize, center: [f32; 2], axes: [f32; 4], size: [i32; 2]) -> Vec<Dot> {
    let [a, b, c, d] = axes;
    let [cx, cy] = center;
    let [w, h] = size.map(|n| n as f32);
    let det = a * d - b * c;
    let (rx, ry) = (0.5 * (a * w).hypot(b * h), 0.5 * (c * w).hypot(d * h));
    let mut dots = Vec::new();
    for y in (cy - ry).floor() as i32..(cy + ry).ceil() as i32 {
        for x in (cx - rx).floor() as i32..(cx + rx).ceil() as i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let u = (d * dx - b * dy) * 2.0 / (det * w);
            let v = (a * dy - c * dx) * 2.0 / (det * h);
            if u * u + v * v <= 1.0 && v > -0.30 + 0.45 * u {
                let tone = if v > 0.0 && u * u + (v + 1.6 / h).powi(2) > 1.0 {
                    LOW
                } else {
                    PLAIN
                };
                dots.push(Dot {
                    at: (x, y),
                    skin: mark.skin,
                    tone,
                });
            }
        }
    }
    // Trim isolated points at the two intersections of lid and iris. A
    // narrow eye in profile may only be two pixels across, so leave it alone.
    if dots.len() >= 16 {
        let mask: std::collections::HashSet<_> = dots.iter().map(|p| p.at).collect();
        dots.retain(|p| {
            let (x, y) = p.at;
            [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)]
                .iter()
                .filter(|at| mask.contains(*at))
                .count()
                >= 2
        });
    }
    let project = |u: f32, v: f32| {
        (
            cx + 0.5 * (u * w * a + v * h * b),
            cy + 0.5 * (u * w * c + v * h * d),
        )
    };
    if w >= 8.0 {
        let (mx, my) = project(0.0, 0.31);
        let upright = d.abs() >= b.abs();
        let (major, minor, tilt) = if upright {
            (my, mx, b / d)
        } else {
            (mx, my, d / b)
        };
        let length = (0.30 * h * d.abs().max(b.abs())).round().max(1.0) as i32;
        let width = (0.19 * w * det.abs() / b.hypot(d)).round().max(1.0) as i32;
        let start = (major - 0.5 * length as f32).round() as i32;
        let origin = (minor - 0.5 * width as f32).round() as i32;
        let mut last = None;
        for i in 0..length {
            // Snap the pupil centre once. Otherwise a fractional translation
            // can turn even a tiny tilt into a zigzag across three rows.
            let shift = tilt * (i as f32 - 0.5 * (length - 1) as f32);
            let from = origin + shift.round() as i32;
            let prior = last.unwrap_or(from);
            for j in from.min(prior + width - 1)..=prior.max(from + width - 1) {
                let at = if upright {
                    (j, start + i)
                } else {
                    (start + i, j)
                };
                if let Some(dot) = dots.iter_mut().find(|p| p.at == at) {
                    dot.skin = dark;
                    dot.tone = PLAIN;
                }
            }
            last = Some(from);
        }
    }
    let (lx, ly) = project(-0.54, 0.02);
    let r = if w >= 12.0 { 1.0 } else { 0.5 };
    let (x, y) = ((lx - r).round() as i32, (ly - r).round() as i32);
    for dot in &mut dots {
        if dot.skin != dark
            && (x..x + (2.0 * r) as i32).contains(&dot.at.0)
            && (y..y + (2.0 * r) as i32).contains(&dot.at.1)
        {
            dot.tone = LIGHT;
        }
    }
    dots
}

/// Read the design in the plane of the socket. Both axes turn with the head.
/// The outer corner is column zero on either cheek. A turn foreshortens the
/// whole design, including the pupil, lid and highlight, in the same pass.
fn eye(mark: &Mark, head: &Joint, out: V3, size: [f32; 2], camera: Camera) -> Vec<Dot> {
    let [x, y, _] = head.turn.flipped().times(out);
    let [nx, ny, _] = unit([x, y, 0.0]);
    let normal = head.turn.times([nx, ny, 0.0]);
    // At grazing angles a sliver of the far lid would read as a stray line.
    if dot(normal, camera.away()) >= -0.28 {
        return Vec::new();
    }
    let side = x.signum();
    let [a, c] = camera.flat(head.turn.times([-side * ny, side * nx, 0.0]));
    let [b, d] = camera.flat(head.turn.times([0.0, 0.0, -1.0]));
    let det = a * d - b * c;
    let [w, h] = size.map(|v| v.round().max(1.0) as i32);
    let (w, h) = if mark.look.is_some() {
        (w, h.max(2))
    } else {
        (w, h)
    };
    let sample = |u: i32, v: i32| {
        if let Some((look, dark)) = mark.look {
            return Some(match ink(look, u, v, w, h)? {
                Ink::Dark => (dark, PLAIN),
                Ink::Low => (mark.skin, LOW),
                Ink::Lit => (mark.skin, PLAIN),
                Ink::Bright => (mark.skin, LIGHT),
            });
        }
        if !(0..w).contains(&u) || !(0..h).contains(&v) {
            return None;
        }
        let offset = |k: i32, n: i32| (2 * k + 1 - n) as f32 / n as f32;
        if !matches!(mark.shape, Shape::Box(..))
            && w > 2
            && h > 2
            && offset(u, w).hypot(offset(v, h)) > 1.05
        {
            return None;
        }
        let glint = mark
            .glint
            .filter(|_| w >= 2 && h >= 3 && u == w.min(4) / 4 && v == 1);
        Some((glint.unwrap_or(mark.skin), PLAIN))
    };
    // Place relative to the same snapped joint as the head. Inverse mapping
    // visits each destination pixel once, even when the head rolls.
    let [cx, cy] = camera.flat(add(head.at, out)).map(|p| p * camera.px);
    if let Some((Gaze::Scowl, dark)) = mark.look
        && w.min(h) >= RIM
    {
        return scowl(mark, dark, [cx, cy], [a, b, c, d], [w, h]);
    }
    let extent =
        |u: f32, v: f32| u.abs() * (w as f32 * 0.5 + 1.0) + v.abs() * (h as f32 * 0.5 + 1.0);
    let (rx, ry) = (extent(a, b), extent(c, d));
    // Width of one pixel across the pupil in socket coordinates. A
    // foreshortened pupil still meets one pixel per row (or column as
    // the head rolls), exactly along the projected axis of the eye.
    let half_step = 0.5 * d.abs().max(b.abs()) / det.abs();
    let mut dots = Vec::new();
    for y in (cy - ry).floor() as i32..(cy + ry).ceil() as i32 {
        for x in (cx - rx).floor() as i32..(cx + rx).ceil() as i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let across = (d * dx - b * dy) / det;
            let u = (across + w as f32 * 0.5).floor() as i32;
            let v = ((a * dy - c * dx) / det + h as f32 * 0.5).floor() as i32;
            let pupil = mark.look.is_none()
                && w < h
                && matches!(mark.shape, Shape::Box(..))
                && (-half_step..half_step).contains(&across);
            if let Some((skin, tone)) = sample(if pupil { w / 2 } else { u }, v) {
                dots.push(Dot {
                    at: (x, y),
                    skin,
                    tone,
                });
            }
        }
    }
    // A subpixel eye still occupies the pixel containing its socket.
    if w <= 2 && !dots.iter().any(|d| Some(d.skin) != mark.look.map(|l| l.1)) {
        dots.push(Dot {
            at: (cx.floor() as i32, cy.floor() as i32),
            skin: mark.skin,
            tone: PLAIN,
        });
    }
    dots
}

pub fn stamps(model: &Model, joints: &[Joint], camera: Camera, px: u16) -> Vec<Stamp> {
    let mut stamps = Vec::new();
    for mark in &model.marks {
        if !mark.keep || px < mark.from {
            continue;
        }
        let own = bone(model, &mark.bone);
        let on = mark.on.as_ref().map_or(own, |b| bone(model, b));
        // Whites and pupils can be separate marks on the same socket.
        let socket = !matches!(mark.shape, Shape::Limb { .. })
            && (mark.look.is_some()
                || model
                    .marks
                    .iter()
                    .any(|m| m.bone == mark.bone && m.glint.is_some()));
        for mirrored in [false, true] {
            if mirrored && !mark.mirror {
                continue;
            }
            let Some(placed) = Placed::new(
                mark.shape,
                mark.at,
                mark.turn,
                mirrored,
                &joints[own],
                camera,
            ) else {
                continue;
            };
            let head = &joints[on];
            let out = sub(placed.at, head.at);
            let at = camera
                .flat(placed.at)
                .map(|v| (v * camera.px).floor() as i32);
            let (pixels, within, min_lit, rim) = if socket {
                let size = [0, 2].map(|i| {
                    let mut axis = [0.0; 3];
                    axis[i] = 1.0;
                    2.0 * mark.shape.reach(axis) * joints[own].scale[i] * camera.px
                });
                let reach = (0.65 * size[0].max(size[1]) + 1.0) / camera.px;
                // Count against the unturned design. A nearly hidden eye
                // should not leave a bright streak without a pupil.
                let [w, h] = size.map(|v| v.round().max(1.0) as i32);
                let min_lit = mark.look.map_or(0, |(look, _)| {
                    let area = (0..h)
                        .flat_map(|y| (0..w).map(move |x| (x, y)))
                        .filter(|&(x, y)| {
                            matches!(
                                ink(look, x, y, w, h),
                                Some(Ink::Low | Ink::Lit | Ink::Bright)
                            )
                        })
                        .count();
                    area.div_ceil(3)
                });
                let rim = w.max(h) >= RIM;
                (
                    eye(mark, head, out, size, camera),
                    reach + 0.02,
                    min_lit,
                    rim,
                )
            } else {
                if dot(out, camera.away()) > -0.02 {
                    continue;
                }
                (plain(mark, &placed, head, camera), 0.14, 0, false)
            };
            if !pixels.is_empty() {
                stamps.push(Stamp {
                    own,
                    on,
                    middle: placed.at,
                    pixels,
                    at: (at[0], at[1]),
                    within,
                    min_lit,
                    rim,
                    dark: mark.look.map(|l| l.1),
                });
            }
        }
    }
    stamps
}

fn plain(mark: &Mark, placed: &Placed, head: &Joint, camera: Camera) -> Vec<Dot> {
    // The bone it is on goes to a whole pixel first, so that all its marks go together.
    let base = camera.flat(head.at).map(|v| (v * camera.px).round());
    let local = |p: V3| {
        let [x, y] = camera.flat(p);
        [x * camera.px - base[0], y * camera.px - base[1]]
    };
    let mut pixels = Vec::new();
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
    pixels
        .into_iter()
        .map(|at| Dot {
            at,
            skin: mark.skin,
            tone: PLAIN,
        })
        .collect()
}
