//! Signs of writing that nobody can read. Each magic has a hand of its own ([`Script`]), and its signs are drawn by
//! that hand from their number alone, so there are as many as anybody asks for and nobody has to draw one.

use crate::model::{Bone, Join, Mark, Model, Part, Shape, V3};
use crate::{Magic, Ref, Set};
use core_::Rng;
use serde::Deserialize;

/// How a hand writes. Signs are strokes between the crossings of a small grid.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Script {
    pub pen: Pen,
    /// Crossings across and up, 2 to 5 each.
    #[serde(default = "grid")]
    pub grid: (u8, u8),
    /// Strokes in a sign, from and to.
    pub strokes: (u8, u8),
    /// How likely a sign is the same on its left and its right.
    #[serde(default)]
    pub mirrored: f32,
    /// How likely it has a dot or two beside its strokes.
    #[serde(default)]
    pub dots: f32,
    /// How likely all of it hangs on one long stroke.
    #[serde(default)]
    pub stem: f32,
    /// Half as wide as a stroke, where the sign is 2 wide.
    #[serde(default = "nib")]
    pub nib: f32,
}

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pen {
    /// Up and across only: cut with a chisel.
    Square,
    /// Slanting too: scratched.
    Slanted,
    /// Bows: written with a brush, or grown.
    Round,
}

/// A sign as strokes and dots, from -1 to 1 across and up.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Glyph {
    pub strokes: Vec<([f32; 2], [f32; 2])>,
    pub dots: Vec<[f32; 2]>,
}

/// Where a model has a sign of a magic: made upright, looking south, from -1 to 1 in x and z.
#[derive(Deserialize, Debug, Clone)]
#[serde(deny_unknown_fields)]
pub struct Rune {
    pub of: Ref<Magic>,
    /// Which of the signs. All numbers have one.
    pub sign: u32,
    #[serde(default = "root")]
    pub bone: String,
    pub skin: usize,
    #[serde(default)]
    pub at: V3,
    #[serde(default)]
    pub turn: V3,
    /// Half as wide as the sign.
    pub size: f32,
    /// Its strokes by the nib of the script: great signs would look clumsy with a broad one.
    #[serde(default = "one")]
    pub bold: f32,
    /// Painted on the parts of its bone, this deep to the front and back, rather than standing by itself.
    #[serde(default)]
    pub carved: f32,
}

impl Script {
    pub(crate) fn problems(&self, out: &mut Vec<String>) {
        let fits = |n: u8| (2..=5).contains(&n);
        if !fits(self.grid.0) || !fits(self.grid.1) {
            out.push("the grid of a script is 2 to 5 crossings each way".into());
        }
        if self.strokes.0 == 0 || self.strokes.0 > self.strokes.1 {
            out.push("strokes go from 1 or more upward".into());
        }
        if !(0.03..=0.4).contains(&self.nib) {
            out.push("a nib is 0.03 to 0.4 wide".into());
        }
    }

    /// The `n`th sign of a hand, by the name of whose it is.
    pub fn glyph(&self, of: &str, n: u32) -> Glyph {
        let mut rng = Rng::new(0).fork("script").fork(of).nth(u64::from(n));
        let (w, h) = (i32::from(self.grid.0), i32::from(self.grid.1));
        let spot = |(x, y): (i32, i32)| -> [f32; 2] {
            let on = |v: i32, n: i32| v as f32 / (n - 1) as f32 * 2.0 - 1.0;
            [on(x, w), on(y, h)]
        };
        let mut out = Glyph::default();
        let mut met: Vec<(i32, i32)> = Vec::new();
        let mut drawn: Vec<((i32, i32), (i32, i32))> = Vec::new();
        if rng.chance(f64::from(self.stem)) {
            let x = rng.below(w as usize) as i32;
            for y in 0..h {
                met.push((x, y));
                if y > 0 {
                    drawn.push(((x, y - 1), (x, y)));
                }
            }
            out.strokes.push((spot((x, 0)), spot((x, h - 1))));
        } else {
            met.push((rng.below(w as usize) as i32, rng.below(h as usize) as i32));
        }
        let many =
            self.strokes.0 + rng.below(usize::from(self.strokes.1 - self.strokes.0) + 1) as u8;
        for _ in 0..many {
            // On from where the pen has been, to where it has not gone the same way.
            let mut open = Vec::new();
            for &a in &met {
                for dx in -1..=1 {
                    for dy in -1..=1 {
                        let b = (a.0 + dx, a.1 + dy);
                        let there = (0..w).contains(&b.0) && (0..h).contains(&b.1) && a != b;
                        let slants = dx != 0 && dy != 0;
                        let known = drawn.iter().any(|d| *d == (a, b) || *d == (b, a));
                        if there && !known && !(slants && self.pen == Pen::Square) {
                            // Somewhere new is better, or a sign becomes a net.
                            let new = !met.contains(&b);
                            let slant = if slants { 1.5 } else { 1.0 };
                            open.push((a, b, slant * if new { 4.0 } else { 1.0 }));
                        }
                    }
                }
            }
            let Some(i) = rng.weighted(open.iter().map(|o| o.2)) else {
                break;
            };
            let (a, b, _) = open[i];
            drawn.push((a, b));
            if !met.contains(&b) {
                met.push(b);
            }
            let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
            self.stroke(spot(a), spot(b), side, &mut out);
        }
        if rng.chance(f64::from(self.dots)) {
            let mut free: Vec<(i32, i32)> = (0..w)
                .flat_map(|x| (0..h).map(move |y| (x, y)))
                .filter(|p| !met.contains(p))
                .collect();
            for _ in 0..1 + rng.below(2) {
                if free.is_empty() {
                    break;
                }
                let p = free.swap_remove(rng.below(free.len()));
                out.dots.push(spot(p));
            }
        }
        if rng.chance(f64::from(self.mirrored)) {
            let other = |p: [f32; 2]| [-p[0], p[1]];
            let more: Vec<_> = out
                .strokes
                .iter()
                .map(|(a, b)| (other(*a), other(*b)))
                .filter(|(a, b)| {
                    !out.strokes.contains(&(*a, *b)) && !out.strokes.contains(&(*b, *a))
                })
                .collect();
            out.strokes.extend(more);
            let more: Vec<_> = out.dots.iter().map(|p| other(*p)).collect();
            out.dots
                .extend(more.into_iter().filter(|p| p[0].abs() > 0.01));
        }
        out
    }

    fn stroke(&self, a: [f32; 2], b: [f32; 2], side: f32, out: &mut Glyph) {
        if self.pen != Pen::Round {
            out.strokes.push((a, b));
            return;
        }
        // A bow over the straight way, in short pieces.
        const PIECES: i32 = 4;
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let at = |i: i32| {
            let t = i as f32 / PIECES as f32;
            let out = libm::sinf(t * std::f32::consts::PI) * 0.36 * side;
            // Not beyond the sign.
            [a[0] + dx * t - dy * out, a[1] + dy * t + dx * out].map(|v| v.clamp(-1.0, 1.0))
        };
        out.strokes.extend((0..PIECES).map(|i| (at(i), at(i + 1))));
    }
}

impl Rune {
    /// The same place on another of the family, that says something else.
    pub(crate) fn of_member(&self, who: u8) -> Self {
        const APART: u32 = 1000;
        Self {
            sign: self.sign + u32::from(who) * APART,
            ..self.clone()
        }
    }
}

/// Writes the signs of a model and its family into it, after which it is a model like any other.
pub(crate) fn engrave(model: &mut Model, magics: &Set<Magic>) {
    if model.kin.iter().any(|k| !k.runes.is_empty()) {
        for k in std::sync::Arc::make_mut(&mut model.kin) {
            engrave(k, magics);
        }
    }
    for (i, r) in std::mem::take(&mut model.runes).into_iter().enumerate() {
        let script = &magics[r.of].script;
        let glyph = script.glyph(magics.name(r.of), r.sign);
        let name = format!("{}-rune-{i}", r.bone);
        model.bones.push(Bone {
            name: name.clone(),
            parent: Some(r.bone.clone()),
            at: r.at,
            turn: r.turn,
            ..Bone::default()
        });
        let nib = script.nib * r.size * r.bold;
        let deep = if r.carved > 0.0 { r.carved } else { nib * 0.6 };
        let strokes = glyph.strokes.iter().map(|(a, b)| {
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let long = libm::hypotf(dx, dz) * r.size;
            let mid = [
                (a[0] + b[0]) / 2.0 * r.size,
                0.0,
                (a[1] + b[1]) / 2.0 * r.size,
            ];
            // Ends reach over the crossings, so that corners are closed.
            let shape = Shape::Box([long / 2.0 + nib * 0.8, deep, nib], 0.0);
            (shape, mid, [0.0, -libm::atan2f(dz, dx).to_degrees(), 0.0])
        });
        let dots = glyph.dots.iter().map(|p| {
            let at = [p[0] * r.size, 0.0, p[1] * r.size];
            (Shape::Box([nib * 1.3, deep, nib * 1.3], 0.0), at, [0.0; 3])
        });
        for (shape, at, turn) in strokes.chain(dots) {
            if r.carved > 0.0 {
                model.marks.push(Mark {
                    bone: name.clone(),
                    skin: r.skin,
                    shape,
                    at,
                    turn,
                    mirror: false,
                    keep: false,
                    on: Some(r.bone.clone()),
                    from: 0,
                    glint: None,
                    pupil: None,
                });
            } else {
                model.parts.push(Part {
                    bone: name.clone(),
                    skin: r.skin,
                    shape,
                    at,
                    turn,
                    mirror: false,
                    join: Join::Soft(0.0),
                    toward: None,
                    and: None,
                    link: false,
                });
            }
        }
    }
}

const fn grid() -> (u8, u8) {
    (3, 4)
}
const fn one() -> f32 {
    1.0
}
const fn nib() -> f32 {
    0.14
}
fn root() -> String {
    "root".into()
}
