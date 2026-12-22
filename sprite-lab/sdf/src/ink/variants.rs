// Alternate stroke selection passes use the same material vote and pose.
use super::*;
type Map = Vec<Option<Stroke>>;
fn fixed(c: &[Option<Stroke>]) -> Map {
    c.iter()
        .map(|s| s.filter(|t| matches!(t.kind, Origin::Mark | Origin::Outside)))
        .collect()
}
fn free(p: Pixel) -> bool {
    matches!(p.paint, Wood | Fur | Cloth)
}
fn outside(c: &[Option<Stroke>], i: usize) -> bool {
    c[i].is_some_and(|s| s.kind == Origin::Outside)
}

// 04. Treat a stroke as a path. Grow a chain along its tangent, allow
// one-pixel diagonal turns, and bridge a missing sample only with evidence
// on both sides. A one-pixel hole must belong to the same material.
pub(super) fn chains(g: &[Pixel], w: usize, pitch: usize, c: &[Option<Stroke>]) -> Map {
    let mut out = fixed(c);
    for a in [1, w] {
        let b = if a == 1 { w } else { 1 };
        let mut nodes = vec![None; g.len()];
        for (i, s) in c.iter().enumerate() {
            let Some(t) = s else { continue };
            if t.axis != a || !free(g[i]) || outside(c, i - b) || outside(c, i + b) {
                continue;
            }
            if g[i].detail && pitch == 16 {
                continue;
            }
            nodes[i] = Some(*t);
        }
        for i in 2 * w + 2..g.len() - 2 * w - 2 {
            if nodes[i].is_some() || !free(g[i]) || outside(c, i - b) || outside(c, i + b) {
                continue;
            }
            if let (Some(left), Some(right)) = (nodes[i - a], nodes[i + a]) {
                if left.kind == right.kind
                    && g[i].paint == g[i - a].paint
                    && g[i].paint == g[i + a].paint
                {
                    nodes[i] = Some(Stroke {
                        axis: a,
                        kind: Origin::Join,
                        strength: 40,
                    });
                }
            }
        }
        // Longest monotone stroke through a site, computed from both ends.
        // Turns cost one step. A gap does not count towards length.
        let mut span = vec![0; g.len()];
        for rev in [false, true] {
            let mut lengths = vec![0u32; g.len()];
            for k in w + 1..g.len() - w - 1 {
                let i = if rev { g.len() - 1 - k } else { k };
                let Some(t) = nodes[i] else { continue };
                let j = if rev { i + a } else { i - a };
                let straight = lengths[j];
                let diagonal = lengths[j - b].max(lengths[j + b]).saturating_sub(1);
                let added = if t.kind == Origin::Join { 0 } else { 2 };
                lengths[i] = added + straight.max(diagonal);
                span[i] += lengths[i] - if rev { added } else { 0 };
            }
        }
        for (i, t) in nodes.iter().enumerate() {
            let Some(t) = t else { continue };
            if span[i] < if pitch == 16 { 4 } else { 6 } {
                continue;
            }
            // Resolve parallel runs in favour of the best supported line.
            if span[i - b] >= span[i] || span[i + b] > span[i] {
                continue;
            }
            out[i] = Some(*t);
        }
    }
    out
}

// 05. Pair a highlight on the light-facing surface with an inked shadow
// on the receding side. Distinguish ridges from valleys by the signed change
// of their normals along the screen-space edge normal.
pub(super) fn bevels(g: &[Pixel], w: usize, pitch: usize, c: &[Option<Stroke>]) -> Map {
    let mut out = fixed(c);
    for i in w + 1..g.len() - w - 1 {
        let p = g[i];
        if !matches!(p.paint, Wood | Gold | Fur | Cloth) {
            continue;
        }
        let mut best = None;
        for (j, u, v, axis) in [
            (i + 1, 1., 0., w),
            (i - 1, -1., 0., w),
            (i + w, 0., 1., 1),
            (i - w, 0., -1., 1),
        ] {
            let q = g[j];
            let sun = -0.52 * u - 0.8 * v;
            let lit = p.shade >= 2;
            let bend = (q.normal[0] - p.normal[0]) * u + (q.normal[1] - p.normal[1]) * v;
            let contrast = dot(p.normal, q.normal);
            let geom = geometry(p, q, u, v, pitch);
            let edge = if q.paint == Air {
                (lit && sun > 0.4).then_some((Origin::Highlight, 60))
            } else if geom == Some(Origin::Overlap) && p.paint != Gold {
                Some((Origin::Overlap, 90))
            } else if p.paint == Gold && q.paint == Wood && (sun > 0.35 || p.shade > q.shade) {
                Some((Origin::Highlight, 75))
            } else if seam(p.paint, q.paint) && sun > 0.4 && p.paint != Cloth {
                Some((Origin::Seam, 70))
            } else if contrast < 0.72
                && bend > 0.32
                && lit
                && p.shade > q.shade
                && !matches!(q.paint, Ink | Rose | Glint)
            {
                Some((Origin::Highlight, 50))
            } else if contrast < 0.72 && bend < -0.32 && p.shade < q.shade && p.paint == q.paint {
                Some((Origin::Fold, 55))
            } else {
                None
            };
            if let Some((kind, strength)) = edge {
                if best.is_none_or(|t: Stroke| t.strength < strength) {
                    best = Some(Stroke {
                        kind,
                        axis,
                        strength,
                    });
                }
            }
        }
        out[i] = best;
    }
    out
}

// 06. Trace on the four-times finer grid *before* selecting the output
// pixels. Integrate along both stroke axes. A line straddling a pixel
// boundary competes across the normal so it only receives one ink pixel.
pub(super) fn subpixel(
    g: &[Pixel],
    w: usize,
    c: &[Option<Stroke>],
    fine_grid: &[Pixel],
    fine: &[Option<Stroke>],
) -> Map {
    let mut out = fixed(c);
    let fw = w * 4;
    // Quantize the silhouette from fine coverage. A barely occupied boundary
    // pixel can carry the contour itself, leaving room outside fine details.
    let mut counts = vec![0u8; g.len()];
    for (i, n) in counts.iter_mut().enumerate() {
        let base = (i / w * fw + i % w) * 4;
        for v in 0..4 {
            for u in 0..4 {
                if fine_grid[base + v * fw + u].paint != Air {
                    *n += 1;
                }
            }
        }
    }
    for i in w + 1..g.len() - w - 1 {
        let neighbors = [i - 1, i + 1, i - w, i + w];
        if g[i].paint == Air {
            if out[i].is_some()
                && neighbors
                    .iter()
                    .all(|&j| counts[j] <= 10 && !matches!(g[j].paint, Gold | Cloth | Rose))
            {
                out[i] = None;
            }
        } else if counts[i] <= 10
            && free(g[i])
            && g[i].paint != Cloth
            && neighbors.iter().any(|&j| g[j].paint == Air)
        {
            out[i] = Some(Stroke {
                kind: Origin::Outside,
                strength: 100,
                axis: 1,
            });
        }
    }
    for a in [1, w] {
        let b = if a == w { 1 } else { w };
        let mut votes = vec![0; g.len()];
        let mut directions = vec![Origin::Seam; g.len()];
        for (i, p) in g.iter().enumerate() {
            if !free(*p) || outside(c, i - b) || outside(c, i + b) {
                continue;
            }
            let base = (i / w * fw + i % w) * 4;
            let mut evidence = [0; 3];
            for u in 0..4 {
                for v in 0..4 {
                    let Some(t) = fine[base + v * fw + u] else {
                        continue;
                    };
                    if (t.axis == 1) != (a == 1) {
                        continue;
                    }
                    let k = match t.kind {
                        Origin::Overlap => 0,
                        Origin::Fold => 1,
                        Origin::Seam => 2,
                        _ => continue,
                    };
                    evidence[k] += 1;
                }
            }
            let (k, &score) = evidence.iter().enumerate().max_by_key(|(_, n)| *n).unwrap();
            directions[i] = [Origin::Overlap, Origin::Fold, Origin::Seam][k];
            votes[i] = score;
        }
        for i in w + 1..g.len() - w - 1 {
            if votes[i] < 2 {
                continue;
            }
            let along = votes[i - a] + votes[i + a];
            if votes[i] + along < 6 || votes[i - b] >= votes[i] || votes[i + b] > votes[i] {
                continue;
            }
            let strength = votes[i] * 3 + along;
            if out[i].is_none_or(|t| t.strength < strength) {
                out[i] = Some(Stroke {
                    kind: directions[i],
                    axis: a,
                    strength,
                });
            }
        }
    }
    out
}

pub(super) fn color(style: Style, g: &[Pixel], w: usize, i: usize, s: Stroke) -> u32 {
    let p = g[i];
    if s.kind == Origin::Outside {
        let lit = g[i + w].paint != Air || g[i + 1].paint != Air;
        return match style {
            Style::Strokes => 0x271933,
            Style::Bevels if lit => 0x804041,
            Style::Subpixel => {
                // Choose a secondary outline tone from the nearest visible plane.
                let sample = if p.paint != Air {
                    p
                } else {
                    [g[i + w], g[i + 1], g[i - 1], g[i - w]]
                        .into_iter()
                        .find(|q| q.paint != Air)
                        .unwrap_or_default()
                };
                match sample.paint {
                    Fur | Rose if lit && sample.shade >= 2 => 0xad6262,
                    Gold | Wood if lit && sample.shade >= 2 => 0x8d4224,
                    Gold | Wood => 0x522231,
                    Cloth => 0x1d3e48,
                    _ => 0x392239,
                }
            }
            _ => INK,
        };
    }
    match style {
        Style::Strokes => match p.paint {
            Wood => 0x642435,
            _ => 0x49203a,
        },
        Style::Bevels if s.kind == Origin::Highlight => match p.paint {
            Gold => 0xfff9c2,
            Wood => 0xffbf5c,
            Cloth => 0x9ffbd2,
            _ => 0xfff3db,
        },
        Style::Bevels => match p.paint {
            Wood => 0x722332,
            Fur => 0x854450,
            _ => 0x163948,
        },
        Style::Subpixel => match p.paint {
            Wood if s.strength >= 20 => 0x7f3422,
            Wood => 0xae5026,
            Cloth => 0x1b4a54,
            Fur if s.kind == Origin::Overlap => 0x593449,
            _ => 0x844854,
        },
        _ => INK,
    }
}
