//! Comparison of centre sampling, a four-way vote, and the same four
//! candidates with a preference for the last displayed colour.
use super::{Baker, Canvas, Dir8, Palette, Path, Sky, save};
use art::preview::{Rgb, lit};
type Color = [u8; 3];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Surface {
    piece: usize,
    skin: usize,
    ramp: [u8; 2],
}

#[derive(Clone, Copy)]
struct Sample {
    id: Surface,
    colors: [Color; 4],
    vote: Color,
}
fn rgb(c: Color) -> Rgb {
    c.map(|v| v as f32 / 255.)
}
fn bytes(c: Rgb) -> Color {
    c.map(|v| (v * 255.).round() as u8)
}
fn vote(colors: [Color; 4]) -> Color {
    // The first tied colour in raster order wins. No new shade is mixed.
    let mut best = 0;
    let mut winner = colors[0];
    for c in colors {
        let n = colors.iter().filter(|&&other| other == c).count();
        if n > best {
            best = n;
            winner = c
        }
    }
    winner
}

fn choose(now: Sample, previous: Option<(Surface, Color)>) -> Color {
    if let Some((id, c)) = previous
        && id == now.id
        && now.colors.contains(&c)
    {
        return c;
    }
    now.vote
}

pub(super) fn render(
    baker: &Baker<'_>,
    clip: &str,
    palette: &Palette,
    name: &str,
    seconds: f32,
    path: &Path,
) {
    let mut frames = Vec::new();
    baker.texture_preview(clip, Dir8::SE, |bmp, quads| {
        let mut frame = Canvas::new(bmp.w as usize, bmp.h as usize, [0.14, 0.135, 0.22]);
        frame.put(bmp, bmp.pivot.x, bmp.pivot.y, palette, &Sky::DAY, &[]);
        let mut pixels = vec![None; quads.len()];
        for (i, q) in quads.iter().enumerate() {
            let Some(q) = q else { continue };
            let t = bmp.texels[i];
            assert_eq!(t.cover, art::Cover::Full);
            let colors = q.taps.map(|tap| {
                assert_eq!(
                    art::Texel {
                        tone: t.tone,
                        normal: t.normal,
                        ..tap
                    },
                    t
                );
                // No point lights in the comparison. Position has no bearing on the palette.
                bytes(lit(&tap, [0.; 3], palette, &Sky::DAY, &[]))
            });
            pixels[i] = Some(Sample {
                id: Surface {
                    piece: q.piece,
                    skin: q.skin,
                    ramp: t.ramp,
                },
                colors,
                vote: vote(colors),
            });
        }
        frames.push((frame, pixels));
    });
    let n = frames.len();
    let (w, h) = (frames[0].0.w, frames[0].0.h);
    // Three output rows, four taps and a mask for the pixel inspector.
    let mut out = Canvas::new(w * n, h * 8, [0.; 3]);
    let at = |p: usize, f: usize, row: usize| (row * h + p / w) * w * n + f * w + p % w;
    let mut eligible = 0;
    let mut hits = 0;
    let mut overrides = 0;
    let mut tested = 0;
    let mut jumps = [0usize; 3];
    let mut resets = 0;
    let mut history = vec![None; n];
    for p in 0..w * h {
        // Resolve along the time axis, including the last-to-first transition.
        // Try each possible last-frame colour until the loop closes.
        let last = frames[n - 1].1[p];
        let mut run = |seed: Option<(Surface, Color)>| {
            let mut prev = seed;
            for (f, (_, data)) in frames.iter().enumerate() {
                prev = data[p].map(|s| (s.id, choose(s, prev)));
                history[f] = prev;
            }
            prev == seed
        };
        if !run(last.map(|s| (s.id, s.vote))) {
            let last = last.unwrap();
            if !last.colors.iter().any(|&c| run(Some((last.id, c)))) {
                // A fixed tie-breaker may cycle. Start this pixel cold.
                run(None);
                resets += 1;
            }
        }
        for f in 0..n {
            let center = frames[f].0.pixels[p];
            for row in 0..3 {
                out.pixels[at(p, f, row)] = center
            }
            let Some(s) = frames[f].1[p] else { continue };
            let (_, chosen) = history[f].unwrap();
            assert!(s.colors.contains(&chosen));
            let prev = history[(f + n - 1) % n].filter(|&(id, _)| id == s.id);
            let matched = prev.is_some_and(|(_, c)| s.colors.contains(&c));
            eligible += 1;
            hits += usize::from(matched);
            overrides += usize::from(chosen != s.vote);
            out.pixels[at(p, f, 1)] = rgb(s.vote);
            out.pixels[at(p, f, 2)] = rgb(chosen);
            for (k, c) in s.colors.iter().enumerate() {
                out.pixels[at(p, f, k + 3)] = rgb(*c)
            }
            out.pixels[at(p, f, 7)] = [
                1.,
                u8::from(prev.is_some()) as f32,
                u8::from(matched) as f32,
            ];
        }
        for f in 0..n {
            let a = (f + n - 1) % n;
            let b = (f + 1) % n;
            let Some(s) = frames[f].1[p] else { continue };
            if [a, b]
                .iter()
                .any(|&j| frames[j].1[p].is_none_or(|t| t.id != s.id))
            {
                continue;
            }
            tested += 1;
            for (row, count) in jumps.iter_mut().enumerate() {
                let light = |j| {
                    let [r, g, b] = out.pixels[at(p, j, row)];
                    0.213 * r + 0.715 * g + 0.072 * b
                };
                let (x, y) = (light(f) - light(a), light(f) - light(b));
                *count += usize::from(x * y > 0. && x.abs().min(y.abs()) >= 0.08);
            }
        }
    }
    println!(
        "HISTORY {name} {w} {h} {n} {seconds} {eligible} {hits} {overrides} {tested} {} {} {} {resets}",
        jumps[0], jumps[1], jumps[2]
    );
    save(&out, 1, &path.join(format!("{name}.png")));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_match_overrides_a_majority_only_on_the_same_surface() {
        let id = Surface {
            piece: 2,
            skin: 4,
            ramp: [1, 0],
        };
        let (a, b, c) = ([10; 3], [11; 3], [12; 3]);
        let colors = [a, b, b, b];
        let s = Sample {
            id,
            colors,
            vote: vote(colors),
        };
        assert_eq!(choose(s, Some((id, a))), a);
        assert_eq!(choose(s, Some((id, c))), b);
        assert_eq!(choose(s, None), b);
        assert_eq!(choose(s, Some((Surface { piece: 3, ..id }, a))), b);
        assert_eq!(vote([a, b, b, a]), a);
    }
}
