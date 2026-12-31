//! Which pixels are lines. Every line is the rim of a solid, one pixel wide, laid on what is outside or
//! behind it, so the solid itself keeps its shape. A rim made of the pixels *beside* a filled shape is
//! unbroken and never doubled, whichever way it runs.

use crate::trace::{Frame, Layer, NOTHING};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Line {
    /// Around the whole.
    Outline,
    /// Where a solid stands clear of another behind it.
    Overlap,
    /// Where two solids touch.
    Seam,
    /// Where a solid passes in front of itself.
    Fold,
}

/// A pixel that is a line, and the solid and pixel it is the rim of.
#[derive(Clone, Copy, Debug)]
pub struct Drawn {
    pub line: Line,
    pub solid: usize,
    pub x: i32,
    pub y: i32,
}

/// Tiles between two surfaces for one to stand clear of the other.
const CLEAR: f32 = 0.16;
/// Tiles for a surface to pass in front of itself.
const FOLD: f32 = 0.06;
const BESIDE: [(i32, i32); 4] = [(0, 1), (-1, 0), (1, 0), (0, -1)];

pub struct Scene<'a> {
    pub frame: Frame,
    pub layers: &'a [Layer],
    /// The nearest solid of each pixel.
    pub top: &'a [Option<u16>],
    /// Solids without lines.
    pub bare: &'a [bool],
    /// Whether it is part of the ground, and so has no line around the whole of it.
    pub ground: bool,
    /// Solids without surface folds, or whose folds are left to their grain.
    pub skip_fold: &'a [bool],
    /// Solids that are one body.
    pub joints: &'a [Joined],
}

/// Two solids that are one body: an arm and the shoulder it comes out of, a thigh and a shin. Around the place where they
/// meet there is no line, and elsewhere only where one stands clear of the other, as where one solid does of itself.
#[derive(Clone, Copy, Debug)]
pub struct Joined {
    pub solids: [usize; 2],
    /// Where on the picture, in pixels, and how far around it.
    pub at: [f32; 2],
    pub around: f32,
    /// Elsewhere than there the two have the lines of any two solids.
    pub stub: bool,
}

impl Scene<'_> {
    /// Whether two solids are one body, and whether they meet at this pixel.
    fn joined(&self, a: usize, b: usize, x: i32, y: i32) -> (bool, bool) {
        let own = |j: &&Joined| j.solids == [a, b] || j.solids == [b, a];
        let mut all = self.joints.iter().filter(own).peekable();
        let one = all.peek().is_some_and(|j| !j.stub);
        let near = all.any(|j| {
            let (dx, dy) = (x as f32 + 0.5 - j.at[0], y as f32 + 0.5 - j.at[1]);
            dx * dx + dy * dy < j.around * j.around
        });
        (one, near)
    }

    fn top(&self, x: i32, y: i32) -> Option<usize> {
        self.frame
            .index(x, y)
            .and_then(|i| self.top[i])
            .map(usize::from)
    }

    pub fn lines(&self) -> Vec<Option<Drawn>> {
        let owner = self.owners();
        let mut out = vec![None; self.top.len()];
        let mut i = 0;
        for y in self.frame.y0..self.frame.y1 {
            for x in self.frame.x0..self.frame.x1 {
                out[i] = match self.top(x, y) {
                    None => self.outline(x, y),
                    Some(b) => self.rim(x, y, b, &owner).or_else(|| self.fold(x, y, b)),
                };
                i += 1;
            }
        }
        self.settle(&mut out);
        out
    }

    fn outline(&self, x: i32, y: i32) -> Option<Drawn> {
        if self.ground {
            return None;
        }
        BESIDE
            .iter()
            .filter_map(|&(dx, dy)| {
                let (qx, qy) = (x + dx, y + dy);
                let a = self.top(qx, qy).filter(|&a| !self.bare[a])?;
                Some((self.layers[a].at(qx, qy), a, qx, qy))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, solid, x, y)| Drawn {
                line: Line::Outline,
                solid,
                x,
                y,
            })
    }

    /// For each two solids that meet, how much more often the first stands before the second than the other
    /// way round. The winner owns the whole line between them, so it does not change sides on the way.
    fn owners(&self) -> Vec<i32> {
        let n = self.layers.len();
        let mut votes = vec![0; n * n];
        for y in self.frame.y0..self.frame.y1 {
            for x in self.frame.x0..self.frame.x1 {
                let Some(b) = self.top(x, y) else { continue };
                for (dx, dy) in BESIDE {
                    let Some(a) = self.top(x + dx, y + dy).filter(|&a| a != b) else {
                        continue;
                    };
                    // `a` ends here with `b` going on behind it: this is an edge of `a`.
                    if self.layers[a].at(x, y) == NOTHING
                        && self.layers[b].at(x + dx, y + dy) < NOTHING
                    {
                        votes[a * n + b] += 1;
                        votes[b * n + a] -= 1;
                    }
                }
            }
        }
        votes
    }

    /// Whether the pixel, showing `b`, is beside a solid that owns the line between them.
    fn rim(&self, x: i32, y: i32, b: usize, owner: &[i32]) -> Option<Drawn> {
        let n = self.layers.len();
        let here = self.layers[b].at(x, y);
        BESIDE
            .iter()
            .filter_map(|&(dx, dy)| {
                let (qx, qy) = (x + dx, y + dy);
                let a = self.top(qx, qy).filter(|&a| a != b && !self.bare[a])?;
                // A colour boundary on one plane has no front or back.
                // Keep both fills, with ink only on their exposed silhouette.
                if self.layers[a].coplanar(&self.layers[b]) {
                    return None;
                }
                let there = self.layers[a].at(qx, qy);
                let gap = here - there;
                let owns = if gap.abs() > CLEAR * 2.0 {
                    gap > 0.0
                } else {
                    let v = owner[a * n + b];
                    v > 0 || (v == 0 && a > b)
                };
                let (one, near) = self.joined(a, b, x, y);
                // Two planar tips can be neighbours without sharing an
                // edge. A seam requires another contact along that edge.
                if self.layers[a].planar()
                    && self.layers[b].planar()
                    && gap.abs() <= CLEAR
                    && ![-1, 1].into_iter().any(|side| {
                        let p = self.top(x + dy * side, y + dx * side);
                        let q = self.top(qx + dy * side, qy + dx * side);
                        p == Some(a) || q == Some(b) || (p == Some(b) && q == Some(a))
                    })
                {
                    return None;
                }
                let line = match gap {
                    _ if near && gap < CLEAR * 2.0 => return None,
                    _ if gap > CLEAR => Line::Overlap,
                    _ if !one => Line::Seam,
                    _ if gap > FOLD => Line::Fold,
                    _ => return None,
                };
                owns.then_some((there, a, qx, qy, line))
            })
            .min_by(|p, q| p.0.total_cmp(&q.0))
            .map(|(_, solid, x, y, line)| Drawn { line, solid, x, y })
    }

    /// Whether the same solid jumps toward the viewer beside this pixel, more than its slope explains.
    fn fold(&self, x: i32, y: i32, b: usize) -> Option<Drawn> {
        if self.bare[b] || self.skip_fold[b] {
            return None;
        }
        let layer = &self.layers[b];
        let here = layer.at(x, y);
        BESIDE
            .iter()
            .filter(|&&(dx, dy)| {
                let jump = here - layer.at(x + dx, y + dy);
                let before = layer.at(x - dx, y - dy);
                let slope = if before < NOTHING {
                    (before - here).abs()
                } else {
                    0.0
                };
                jump < NOTHING && jump > FOLD + slope * 2.0 && self.top(x + dx, y + dy) == Some(b)
            })
            .map(|&(dx, dy)| Drawn {
                line: Line::Fold,
                solid: b,
                x: x + dx,
                y: y + dy,
            })
            .next()
    }

    /// Drops scraps: folds too short to be one, overlaps too short to stand out from the seam around, and
    /// pinholes, which are all outline.
    fn settle(&self, out: &mut [Option<Drawn>]) {
        let mut seen = vec![false; out.len()];
        for ink in [true, false] {
            seen.fill(false);
            for i in 0..out.len() {
                let same = |d: &Option<Drawn>| {
                    d.is_some_and(|d| match d.line {
                        Line::Outline | Line::Overlap => ink,
                        Line::Fold => !ink,
                        Line::Seam => false,
                    })
                };
                if seen[i] || !same(&out[i]) {
                    continue;
                }
                let mut found = vec![i];
                seen[i] = true;
                let mut next = 0;
                while next < found.len() {
                    let at = found[next];
                    next += 1;
                    let wide = self.frame.wide();
                    let (x, y) = (
                        self.frame.x0 + (at % wide) as i32,
                        self.frame.y0 + (at / wide) as i32,
                    );
                    for (dx, dy) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
                        if let Some(k) = self.frame.index(x + dx, y + dy)
                            && !seen[k]
                            && same(&out[k])
                        {
                            seen[k] = true;
                            found.push(k);
                        }
                    }
                }
                if found.len() < 3 {
                    for k in found {
                        let one = |d: &Drawn| {
                            self.top[k]
                                .is_some_and(|b| self.joined(d.solid, usize::from(b), 0, 0).0)
                        };
                        out[k] = match out[k] {
                            Some(d) if ink && !one(&d) => Some(Drawn {
                                line: Line::Seam,
                                ..d
                            }),
                            _ => None,
                        };
                    }
                }
            }
        }
    }
}
