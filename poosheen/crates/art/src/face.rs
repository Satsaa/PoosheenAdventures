//! Marks that must stay readable, such as eyes: drawn in whole pixels on top of the finished surface. They
//! keep their places to each other and move with their bone as one, and never leave the solid they are on.

use crate::look::{Ink, RIM, ink};
use crate::pose::{Camera, Joint, bone};
use crate::solid::Placed;
use crate::vec::{Mat, add, dot, sub, unit};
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

/// A sample of a socket, measured in the plane of the head. Coverage
/// determines which pixels are kept, never the colour they are painted.
struct Cell {
    at: (i32, i32),
    u: f32,
    v: f32,
    cover: u16,
}

fn edge(a: (i32, i32), b: (i32, i32)) -> bool {
    (a.0 - b.0).abs() + (a.1 - b.1).abs() == 1
}

/// Keep the area of the projected design to the nearest pixel. In a thin
/// diagonal cut two high-coverage cells can meet at a corner. Grow through
/// the best shared edge first so a highlight cannot break off in motion.
fn contiguous(cells: &mut [Cell], count: usize) -> usize {
    let count = count.min(cells.len());
    for i in 1..count {
        let (kept, rest) = cells.split_at_mut(i);
        let Some(next) = rest
            .iter()
            .position(|p| kept.iter().any(|q| edge(p.at, q.at)))
        else {
            return i;
        };
        rest[..=next].rotate_right(1);
    }
    count
}

/// A tip or the outside corner of a filled 2×2 block can be
/// removed without breaking the stroke. Bridges must stay.
fn removable(p: &Cell, kept: &[Cell], allow_tip: bool) -> bool {
    let (x, y) = p.at;
    let (mut dx, mut dy, mut degree) = (0, 0, 0);
    for q in kept {
        if edge(p.at, q.at) {
            dx += q.at.0 - x;
            dy += q.at.1 - y;
            degree += 1;
        }
    }
    (allow_tip && degree == 1)
        || (degree == 2 && dx != 0 && dy != 0 && kept.iter().any(|q| q.at == (x + dx, y + dy)))
}

/// A short diagonal may need an extra pixel to bridge two rows. Choose
/// between adjacent whole-pixel areas by comparing centre and spread
/// against the subpixel coverage. Spread keeps both tips of the cut.
fn slit_len(cells: &mut [Cell], n_max: usize, target: usize) -> usize {
    if target < 3 || n_max < target {
        return n_max.min(target);
    }
    let mut total = 0.;
    let mut x = 0.;
    let mut y = 0.;
    for p in cells.iter() {
        let w = p.cover as f32;
        total += w;
        x += w * p.at.0 as f32;
        y += w * p.at.1 as f32;
    }
    let offset = |p: &Cell| (p.at.0 as f32 - x / total, p.at.1 as f32 - y / total);
    let radius = (cells
        .iter()
        .map(|p| {
            let (x, y) = offset(p);
            (x * x + y * y) * p.cover as f32
        })
        .sum::<f32>()
        / total)
        .sqrt();
    let cost = |n: usize, omit: usize| {
        let (mut x, mut y, mut r) = (0., 0., 0.);
        for (i, p) in cells[..n].iter().enumerate() {
            if i == omit {
                continue;
            }
            let (dx, dy) = offset(p);
            x += dx;
            y += dy;
            r += dx * dx + dy * dy;
        }
        let count = (n - usize::from(omit < n)) as f32;
        (x * x + y * y) / (count * count)
            + 2. * ((r / count).sqrt() - radius).powi(2)
            + 0.06 * (count - target as f32).abs()
    };
    let mut best = cost(target, target);
    let mut result = (target, target);
    for n in target..=n_max {
        for (i, p) in cells[..n].iter().enumerate() {
            if !removable(p, &cells[..n], true) {
                continue;
            }
            let score = cost(n, i) + 0.005 * (p.cover as f32 - cells[n - 1].cover as f32).max(0.);
            if score < best {
                best = score;
                result = (n - 1, i);
            }
        }
        let score = cost(n, n);
        if score < best {
            best = score;
            result = (n, n);
        }
    }
    let (n, i) = result;
    if i < n {
        cells.swap(i, n);
    }
    n
}

/// Equal area can still leave an isolated tooth on a long flat edge,
/// or a plus sign where a pupil should be. Move a tip into a corner
/// with two neighbours. Preserve the count and never remove a bridge.
fn smooth(cells: &mut [Cell], n: usize, pupil: bool) {
    if n < 4 || n >= cells.len() {
        return;
    }
    let neighbours = |p: &Cell, kept: &[Cell]| kept.iter().filter(|q| edge(p.at, q.at)).count();
    for _ in 0..3 {
        let (kept, rest) = cells.split_at_mut(n);
        let swap = kept.iter().enumerate().rev().take(24).find_map(|(i, tip)| {
            if neighbours(tip, kept) != 1 {
                return None;
            }
            let j = rest.iter().position(|p| {
                (pupil || tip.cover <= p.cover + 8)
                    && !edge(p.at, tip.at)
                    && neighbours(p, kept) >= 2
            })?;
            Some((i, j))
        });
        let Some((tip, next)) = swap else {
            break;
        };
        std::mem::swap(&mut kept[tip], &mut rest[next]);
    }
}

/// Project the shape once, using the original (unrounded) socket radii.
/// Classifying a second grid of already rounded eye pixels lets a rotating
/// lid grow teeth, especially when the eye is wider than it is tall.
fn projected(
    mark: &Mark,
    look: Gaze,
    dark: usize,
    center: [f32; 2],
    axes: [f32; 4],
    size: [f32; 2],
) -> Vec<Dot> {
    let [a, b, c, d] = axes;
    let [cx, cy] = center;
    let [w, h] = size;
    let det = a * d - b * c;
    let (rx, ry) = (
        0.5 * (a.abs() * w + b.abs() * h),
        0.5 * (c.abs() * w + d.abs() * h),
    );
    let large = w.round().max(h.round()) >= 8.;
    let uv = |x: f32, y: f32| {
        (
            (d * x - b * y) * 2. / (det * w),
            (a * y - c * x) * 2. / (det * h),
        )
    };
    let aperture = |u: f32, v: f32| match look {
        Gaze::Scowl => u * u + v * v <= 1. && v > -0.30 + 0.45 * u,
        Gaze::Slit | Gaze::Cat => {
            u.abs() < 1. && (v - 0.05 - 0.32 * u).abs() < 0.34 * (1. - 0.8 * u * u)
        }
        Gaze::Ember => {
            (u - 0.1).powi(2) + (v - 0.05).powi(2) < if large { 0.62 * 0.62 } else { 0.46 * 0.46 }
        }
    };
    const S: usize = 6;
    let taps: [[(_, _); S]; S] = std::array::from_fn(|i| {
        std::array::from_fn(|j| {
            let sub = |n: usize| (n as f32 + 0.5) / S as f32 - 0.5;
            uv(sub(i), sub(j))
        })
    });
    let mut cells = Vec::new();
    let mut socket = Vec::new();
    let mut total = 0usize;
    for y in (cy - ry).floor() as i32..(cy + ry).ceil() as i32 {
        for x in (cx - rx).floor() as i32..(cx + rx).ceil() as i32 {
            let (u, v) = uv(x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let cover = taps
                .iter()
                .flatten()
                .filter(|&&(du, dv)| aperture(u + du, v + dv))
                .count();
            if look == Gaze::Ember && u * u + v * v <= 1. {
                socket.push((x, y));
            }
            if cover > 0 {
                cells.push(Cell {
                    at: (x, y),
                    u,
                    v,
                    cover: cover as u16,
                });
                total += cover;
            }
        }
    }
    cells.sort_by(|p, q| {
        q.cover.cmp(&p.cover).then_with(|| {
            let dist = |p: &Cell| p.u * p.u + p.v * p.v;
            dist(p).total_cmp(&dist(q))
        })
    });
    let cut = matches!(look, Gaze::Slit | Gaze::Cat);
    // Integrate the tapered cut over the full width before rounding.
    let target = if cut {
        (w * h * det.abs() * 0.34 * (1. - 0.8 / 3.)).round() as usize
    } else {
        (total + S * S / 2) / (S * S)
    };
    let count = if cut && target <= 32 {
        let n = contiguous(&mut cells, target + 1);
        slit_len(&mut cells, n, target)
    } else {
        contiguous(&mut cells, target)
    };
    if !cut {
        smooth(&mut cells, count, false);
    }
    cells.truncate(count);
    if cut && count >= target && count >= 4 {
        // Rounding up the area can fill an outside corner of a stair
        // step. Keep the two tips of the taper and drop the weakest
        // redundant corner when most of it lies outside the slit.
        let corner = cells
            .iter()
            .enumerate()
            .filter(|(_, p)| 2 * usize::from(p.cover) < S * S)
            .filter(|(_, p)| removable(p, &cells, false))
            .min_by_key(|(_, p)| p.cover)
            .map(|(i, _)| i);
        if let Some(i) = corner {
            cells.swap_remove(i);
        }
    }
    let mut dots: Vec<_> = cells
        .iter()
        .map(|p| {
            let tone = match look {
                Gaze::Scowl => {
                    if p.v > 0. && p.u * p.u + (p.v + 1.6 / h).powi(2) > 1. {
                        LOW
                    } else {
                        PLAIN
                    }
                }
                Gaze::Ember => {
                    let r = (p.u - 0.1).hypot(p.v - 0.05);
                    if r < 0.24 {
                        LIGHT
                    } else if r < 0.46 {
                        PLAIN
                    } else {
                        LOW
                    }
                }
                Gaze::Cat | Gaze::Slit => {
                    if (p.v - 0.05 - 0.32 * p.u).abs() < 0.12 && p.u.abs() < 0.6 {
                        LIGHT
                    } else {
                        PLAIN
                    }
                }
            };
            Dot {
                at: p.at,
                skin: mark.skin,
                tone,
            }
        })
        .collect();
    if look == Gaze::Ember {
        // The glimmer sits inside a larger dark, round socket.
        for at in socket {
            if !cells.iter().any(|cell| cell.at == at) {
                dots.push(Dot {
                    at,
                    skin: dark,
                    tone: PLAIN,
                });
            }
        }
    }
    if look == Gaze::Scowl {
        if large {
            // The dark pupil covers 19% by 30% of the socket. Allocate
            // that area once, rather than rounding both axes independently.
            // Leave one coloured pixel between pupil and eyelid.
            let goal = (0.19 * 0.30 * w * h * det.abs()).round() as usize;
            cells.retain(|p| dots.iter().filter(|q| edge(p.at, q.at)).count() == 4);
            let score = |p: &Cell| (p.u / 0.19).powi(2) + ((p.v - 0.31) / 0.30).powi(2);
            cells.sort_by(|p, q| score(p).total_cmp(&score(q)));
            let n = contiguous(&mut cells, goal);
            smooth(&mut cells, n, true);
            for dot in &mut dots {
                if cells[..n].iter().any(|p| dot.at == p.at) {
                    dot.skin = dark;
                    dot.tone = PLAIN;
                }
            }
        }
        let r = if w >= 12. { 1.0 } else { 0.5 };
        let x = (cx - 0.27 * w * a + 0.01 * h * b - r).round() as i32;
        let y = (cy - 0.27 * w * c + 0.01 * h * d - r).round() as i32;
        for dot in &mut dots {
            if dot.skin != dark
                && (x..x + (2. * r) as i32).contains(&dot.at.0)
                && (y..y + (2. * r) as i32).contains(&dot.at.1)
            {
                dot.tone = LIGHT;
            }
        }
    }
    dots
}

/// Independent controls for the preview. Quantize the socket frame
/// (outward direction and twist) without rotating the head or moving
/// the eye's centre around the skull.
#[derive(Clone, Copy, Default)]
pub(crate) struct EyeSnap {
    pub degrees: f32,
    pub grid: f32,
}

impl EyeSnap {
    fn axes(self, normal: V3, right: V3, up: V3) -> (V3, V3) {
        if self.degrees <= 0. {
            return (right, up);
        }
        let snap = |r: f32| (r.to_degrees() / self.degrees).round() * self.degrees;
        let yaw = snap(libm::atan2f(-normal[0], normal[1]));
        let pitch = snap(libm::asinf(normal[2].clamp(-1., 1.)));
        let twist = snap(libm::atan2f(-right[2], up[2]));
        let basis = Mat::turn([pitch, 0., yaw]).then(&Mat::turn([0., twist, 0.]));
        let [across, forward, vertical] = basis.flipped().0;
        // Never fold a near-profile eye inside out at a coarse step.
        if dot(forward, normal) > 0. {
            (across, vertical)
        } else {
            (right, up)
        }
    }
}

/// Read the design in the plane of the socket. Both axes turn with the head.
/// The outer corner is column zero on either cheek. A turn foreshortens the
/// whole design, including the pupil, lid and highlight, in the same pass.
fn eye(
    mark: &Mark,
    head: &Joint,
    out: V3,
    size: [f32; 2],
    camera: Camera,
    snap: EyeSnap,
) -> Vec<Dot> {
    let [x, y, _] = head.turn.flipped().times(out);
    let [nx, ny, _] = unit([x, y, 0.0]);
    let normal = head.turn.times([nx, ny, 0.0]);
    // At grazing angles a sliver of the far lid would read as a stray line.
    if dot(normal, camera.away()) >= -0.28 {
        return Vec::new();
    }
    let side = x.signum();
    let right = head.turn.times([ny, -nx, 0.]);
    let up = head.turn.times([0., 0., 1.]);
    let (right, up) = snap.axes(normal, right, up);
    let [a, c] = camera.flat(crate::vec::mul(right, -side));
    let [b, d] = camera.flat(crate::vec::mul(up, -1.));
    let det = a * d - b * c;
    if snap.degrees > 0. && det * side >= -0.1 {
        return Vec::new();
    }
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
    let [cx, cy] = camera.flat(add(head.at, out)).map(|p| {
        let v = p * camera.px;
        if snap.grid > 0. {
            (v / snap.grid + 0.5).floor() * snap.grid
        } else {
            v
        }
    });
    if let Some((look, dark)) = mark.look
        && w.min(h) >= RIM
    {
        return projected(mark, look, dark, [cx, cy], [a, b, c, d], size);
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

// Whites and pupils can be separate marks on the same socket.
pub(crate) fn socket(model: &Model, mark: &Mark) -> bool {
    !matches!(mark.shape, Shape::Limb { .. })
        && (mark.look.is_some()
            || model
                .marks
                .iter()
                .any(|m| m.bone == mark.bone && m.glint.is_some()))
}

/// The offset belongs to the skull. The eye bone can blink or widen
/// without pulling the socket towards its pivot. Placed::new scales the
/// whole local offset, so undo just the eye's stretch on that offset.
pub(crate) fn socket_offset(
    model: &Model,
    mark: &Mark,
    joints: &[Joint],
    own: usize,
    on: usize,
) -> V3 {
    if own == on || own == 0 {
        return mark.at;
    }
    let rest = model.bones[own - 1].swell;
    std::array::from_fn(|k| {
        let scale = joints[own].scale[k];
        if scale < 0.02 {
            return mark.at[k];
        }
        mark.at[k] * joints[on].scale[k] * (1.0 + rest[k]).max(0.0) / scale
    })
}

pub fn stamps(
    model: &Model,
    joints: &[Joint],
    camera: Camera,
    px: u16,
    snap: EyeSnap,
) -> Vec<Stamp> {
    let mut stamps = Vec::new();
    for mark in &model.marks {
        if !mark.keep || px < mark.from {
            continue;
        }
        let own = bone(model, &mark.bone);
        let on = mark.on.as_ref().map_or(own, |b| bone(model, b));
        let socket = socket(model, mark);
        let offset = if socket {
            socket_offset(model, mark, joints, own, on)
        } else {
            mark.at
        };
        for mirrored in [false, true] {
            if mirrored && !mark.mirror {
                continue;
            }
            let Some(placed) = Placed::new(
                mark.shape,
                offset,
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
                let [w, h] = size.map(|v| v.round().max(1.0) as i32);
                let pixels = eye(mark, head, out, size, camera, snap);
                let min_lit = mark.look.map_or(0, |(look, dark)| {
                    // Occlusion is relative to the projected aperture. A
                    // turned eye may already be much thinner than the design.
                    if w.min(h) >= RIM {
                        return pixels
                            .iter()
                            .filter(|p| p.skin != dark)
                            .count()
                            .div_ceil(3)
                            .max(2);
                    }
                    (0..h)
                        .flat_map(|y| (0..w).map(move |x| (x, y)))
                        .filter(|&(x, y)| {
                            matches!(
                                ink(look, x, y, w, h),
                                Some(Ink::Low | Ink::Lit | Ink::Bright)
                            )
                        })
                        .count()
                        .div_ceil(3)
                });
                (pixels, reach + 0.02, min_lit, w.max(h) >= RIM)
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
