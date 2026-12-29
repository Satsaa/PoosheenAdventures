//! Marks that must stay readable, such as eyes: drawn in whole pixels on top of the finished surface. They
//! keep their places to each other and move with their bone as one, and never leave the solid they are on.

use crate::look::{Ink, ink};
use crate::pose::{Camera, Joint, bone};
use crate::solid::Placed;
use crate::vec::{dot, sub};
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
    /// Which way it looks out from its bone.
    pub out: V3,
    /// Its middle, to tell whether that side is turned to the viewer.
    pub middle: V3,
    pub pixels: Vec<Dot>,
    /// Middle of the pixels.
    pub at: (i32, i32),
    /// How far the surface may be from `middle`, in tiles.
    pub within: f32,
    /// The skin of the dark, if it is an eye that looks out of one.
    pub dark: Option<usize>,
    /// It and the one before it are a pair, both of them seen.
    pub paired: bool,
}

impl Stamp {
    /// Its pixels that are not dark, moved so far along the picture.
    pub fn lit(&self, by: i32) -> Vec<(i32, i32)> {
        let dots = self.pixels.iter().filter(|d| Some(d.skin) != self.dark);
        dots.map(|d| (d.at.0 + by, d.at.1)).collect()
    }

    /// Whether light of one touches light of the other, each moved so far.
    pub fn meets(&self, by: i32, other: &Self, its: i32) -> bool {
        let its = other.lit(its);
        self.lit(by)
            .iter()
            .any(|a| its.iter().any(|b| near(*a, *b)))
    }
}

/// The pixels a mark covers, before they are painted.
struct Spot<'a> {
    mark: &'a Mark,
    own: usize,
    on: usize,
    out: V3,
    middle: V3,
    pixels: Vec<(i32, i32)>,
    /// Which way along the picture it looks: ahead, or at the viewer and so to the other of a pair.
    way: i32,
    paired: bool,
}

/// Whether two pixels touch, if only at a corner.
pub const fn near(a: (i32, i32), b: (i32, i32)) -> bool {
    (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
}

/// The first and last column of some pixels.
fn sides(pixels: &[(i32, i32)]) -> (i32, i32) {
    let of = |s: (i32, i32), p: &(i32, i32)| (s.0.min(p.0), s.1.max(p.0));
    pixels.iter().fold((i32::MAX, i32::MIN), of)
}

impl Spot<'_> {
    fn meets(&self, other: &Self) -> bool {
        let its = &other.pixels;
        self.pixels.iter().any(|a| its.iter().any(|b| near(*a, *b)))
    }

    const fn is_stroke(&self) -> bool {
        matches!(self.mark.shape, Shape::Limb { .. })
    }

    const fn is_eye(&self) -> bool {
        self.mark.look.is_some()
    }

    /// Seen from the front, the two of a pair on a narrow head give way to each other, so that a pixel of face is
    /// between them: they grow narrower, and are moved apart where they are narrow already.
    fn part(&mut self, other: &mut Self) {
        let middle = |s: &Self| {
            let (l, r) = sides(&s.pixels);
            l + r
        };
        let self_stroke = self.is_stroke();
        let (l, r) = if middle(self) <= middle(other) {
            (self, other)
        } else {
            (other, self)
        };
        // Two strokes that nearly touch read as one line.
        let gap = if self_stroke { 2 } else { 1 };
        loop {
            let (a, b) = (sides(&l.pixels), sides(&r.pixels));
            if a.1 + gap < b.0 {
                return;
            }
            if a.1 - a.0 < 2 || b.1 - b.0 < 2 {
                let over = a.1 + gap + 1 - b.0;
                l.pixels.iter_mut().for_each(|p| p.0 -= over / 2);
                r.pixels.iter_mut().for_each(|p| p.0 += over - over / 2);
                return;
            }
            l.pixels.retain(|p| p.0 < a.1);
            r.pixels.retain(|p| p.0 > b.0);
        }
    }

    /// An eye as big as these pixels are, and its rim.
    fn eye(&self, look: Gaze, dark: usize) -> Vec<Dot> {
        let (left, right) = sides(&self.pixels);
        let of = |s: (i32, i32), p: &(i32, i32)| (s.0.min(p.1), s.1.max(p.1));
        let (top, bottom) = self.pixels.iter().fold((i32::MAX, i32::MIN), of);
        let (wide, high) = (right - left + 1, bottom - top + 1);
        let mut dots = Vec::new();
        for y in -1..=high {
            for x in -1..=wide {
                let Some(ink) = ink(look, x, y, wide, high) else {
                    continue;
                };
                let (skin, tone) = match ink {
                    Ink::Dark => (dark, PLAIN),
                    Ink::Low => (self.mark.skin, LOW),
                    Ink::Lit => (self.mark.skin, PLAIN),
                    Ink::Bright => (self.mark.skin, LIGHT),
                };
                let x = if self.way > 0 { left + x } else { right - x };
                dots.push(Dot {
                    at: (x, top + y),
                    skin,
                    tone,
                });
            }
        }
        dots
    }

    fn painted(self) -> Stamp {
        let plain = |&at: &(i32, i32)| Dot {
            at,
            skin: self.mark.skin,
            tone: PLAIN,
        };
        let dots: Vec<Dot> = if let Some((look, dark)) = self.mark.look {
            self.eye(look, dark)
        } else {
            let (left, right) = sides(&self.pixels);
            let top = self.pixels.iter().map(|p| p.1).min().unwrap_or(0);
            let high = self.pixels.iter().map(|p| p.1 - top + 1).max();
            let (wide, high) = (right - left + 1, high.unwrap_or(0));
            let glint = self
                .mark
                .glint
                .filter(|_| wide >= 2 && high >= 3 && !self.is_stroke());
            let at = (left + wide.min(4) / 4, top + 1);
            let lit = |d: Dot| match glint {
                Some(skin) if d.at == at => Dot { skin, ..d },
                _ => d,
            };
            self.pixels.iter().map(plain).map(lit).collect()
        };
        let n = self.pixels.len().max(1) as i32;
        let at = (
            self.pixels.iter().map(|p| p.0).sum::<i32>().div_euclid(n),
            self.pixels.iter().map(|p| p.1).sum::<i32>().div_euclid(n),
        );
        Stamp {
            own: self.own,
            on: self.on,
            out: self.out,
            middle: self.middle,
            pixels: dots,
            at,
            within: 0.14,
            dark: self.mark.look.map(|l| l.1),
            paired: self.paired,
        }
    }
}

pub fn stamps(model: &Model, joints: &[Joint], camera: Camera, px: u16) -> Vec<Stamp> {
    let mut out: Vec<Spot> = Vec::new();
    for mark in &model.marks {
        if !mark.keep || px < mark.from {
            continue;
        }
        let own = bone(model, &mark.bone);
        let on = mark.on.as_ref().map_or(own, |b| bone(model, b));
        let first = out.len();
        for mirrored in [false, true] {
            if mirrored && !mark.mirror {
                continue;
            }
            let Some(mut s) = spot(mark, own, on, mirrored, joints, camera) else {
                continue;
            };
            // Of many eyes, one that would run into another before it stays shut.
            if s.is_eye() && out[..first].iter().any(|o| o.is_eye() && o.meets(&s)) {
                continue;
            }
            let stroke = s.is_stroke() && !s.is_eye();
            if mirrored
                && !stroke
                && out.len() > first
                && let Some(mut twin) = out.pop_if(|t| t.meets(&s))
            {
                let depth = |s: &Spot| dot(s.out, camera.away());
                let apart = sub(s.out, twin.out);
                let turned = depth(&s) - depth(&twin);
                // From the side the two of a pair run into each other: then only the nearer is drawn.
                if turned.abs() > 0.4 * dot(apart, apart).sqrt() {
                    out.push(if turned > 0.0 { twin } else { s });
                } else {
                    twin.part(&mut s);
                    s.paired = true;
                    out.extend([twin, s]);
                }
            } else {
                // Apart here, they may still be moved together when they are fitted to the face.
                s.paired = mirrored && s.is_eye() && out.len() > first;
                out.push(s);
            }
        }
    }
    out.into_iter().map(Spot::painted).collect()
}

fn spot<'a>(
    mark: &'a Mark,
    own: usize,
    on: usize,
    mirrored: bool,
    joints: &[Joint],
    camera: Camera,
) -> Option<Spot<'a>> {
    // How deep it goes is not to be seen as how high or wide it is.
    let shape = match mark.shape {
        Shape::Egg([x, y, z]) if mark.look.is_some() => Shape::Egg([x, y.min(x).min(z), z]),
        Shape::Box([x, y, z], r) if mark.look.is_some() => Shape::Box([x, y.min(x).min(z), z], r),
        shape => shape,
    };
    let placed = Placed::new(shape, mark.at, mark.turn, mirrored, &joints[own], camera)?;
    // The bone it is on goes to a whole pixel first, so that all its marks go together.
    let base = camera.flat(joints[on].at).map(|v| (v * camera.px).round());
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
                if round && mark.look.is_none() && w > 2 && h > 2 && u * u + v * v > 1.12 {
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
    let out = sub(placed.at, joints[on].at);
    let ahead = joints[on].turn.times([0.0, 1.0, 0.0])[0];
    let way = if ahead.abs() > 0.3 { ahead } else { -out[0] };
    Some(Spot {
        mark,
        own,
        on,
        out,
        middle: placed.at,
        pixels,
        way: if way > 0.0 { 1 } else { -1 },
        paired: false,
    })
}
