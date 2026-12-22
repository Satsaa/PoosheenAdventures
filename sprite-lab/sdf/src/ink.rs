// Fixed-camera, native pitch line study. Source material IDs, heights and
// normals are read before any final lighting, filtering or outlining.
use super::{render_model, Model, Sprite, HEIGHT_OFF, HEIGHT_SCALE, TILE_PX};
use std::fs;
pub mod rim;
mod variants;
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    Selective,
    Strokes,
    Bevels,
    Subpixel,
}
impl Style {
    fn folder(self) -> &'static str {
        match self {
            Self::Selective => "selective",
            Self::Strokes => "strokes",
            Self::Bevels => "bevels",
            Self::Subpixel => "subpixel",
        }
    }
}
const SS: usize = 16;
const INK: u32 = 0x291e30;
use super::subjects::{Paint, Paint::*, SWATCHES};
impl Paint {
    fn palette(self) -> [u32; 4] {
        match self {
            Fur => [0x716073, 0xa295a0, 0xcabeb8, 0xeee0cd],
            Gold => [0x96451a, 0xd57b23, 0xffba39, 0xffed86],
            Wood => [0x7f1536, 0xb41f38, 0xe63533, 0xff6d37],
            Cloth => [0x163948, 0x166065, 0x23a38f, 0x75dfaa],
            Ink => [0x241527, 0x28192b, 0x362239, 0x452a3d],
            Rose => [0xf39592; 4],
            Glint => [0xfff9d4; 4],
            Groove => [0x854026; 4],
            Void => [0x241328; 4],
            Cream => [0x9e8792, 0xcdbdb6, 0xffebd8, 0xfff8e4],
            Stripe => [0x46374b, 0x584556, 0x6a5560, 0x806970],
            Trim => [0x359e94, 0x4bcfa9, 0x7affcc, 0xc0ffe3],
            Shade => [0x33152e, 0x50203a, 0x7f2631, 0x962d28],
            Velvet => [0x280f29, 0x451338, 0x68183f, 0x9c2948],
            Luster => [0xffc054, 0xffdd66, 0xffea80, 0xfffebf],
            Air => [0; 4],
        }
    }
}
#[derive(Default, Clone, Copy)]
struct Pixel {
    paint: Paint,
    normal: [f64; 3],
    height: f64,
    shade: usize,
    detail: bool,
}
fn material(id: usize) -> Paint {
    SWATCHES[id]
}
// Select visible material by coverage. Preserve fine paint strokes and brass
// even when most samples fall on the surrounding surface.
fn sample(s: &Sprite, x: usize, y: usize, pitch: usize, hero: bool) -> Pixel {
    let side = SS * TILE_PX as usize / pitch;
    let mut hits = [0usize; SWATCHES.len()];
    let mut norm = [[0.; 3]; SWATCHES.len()];
    let mut height = [0.; SWATCHES.len()];
    let mut coverage = 0;
    for v in 0..side {
        for u in 0..side {
            let px = (x * side + u + s.ox as usize)
                .checked_sub(4 * SS + if hero { side / 2 } else { 0 });
            let py = (y * side + v + s.oy as usize).checked_sub(10 * SS);
            let (Some(a), Some(b)) = (px, py) else {
                continue;
            };
            if a >= s.w || b >= s.h {
                continue;
            }
            let i = 4 * (a + b * s.w);
            if s.alb[i + 3] == 0 {
                continue;
            }
            let id = s.emi[i + 3] as usize;
            coverage += 1;
            hits[id] += 1;
            for (j, component) in norm[id].iter_mut().enumerate() {
                *component += s.nrm[i + j] as f64 / 127.5 - 1.;
            }
            height[id] += s.nrm[i + 3] as f64 / HEIGHT_SCALE - HEIGHT_OFF;
        }
    }
    if coverage * 100 < side * side * 44 {
        return Pixel::default();
    }
    let (id, &count) = hits
        .iter()
        .enumerate()
        .filter(|(_, c)| **c != 0)
        .max_by_key(|(id, c)| {
            let priority = match material(*id) {
                Ink => 2,
                Cloth => 4,
                Rose | Gold => 2,
                Void => 3,
                Glint => {
                    if pitch == 16 {
                        2
                    } else {
                        5
                    }
                }
                Groove => 1,
                _ => 1,
            };
            **c * priority
        })
        .unwrap();
    let paint = material(id);
    let len = dot(norm[id], norm[id]).sqrt().max(1e-8);
    let normal = norm[id].map(|v| v / len);
    let [nx, ny, nz] = normal;
    // Bring the key forward for the gray coat so the eyes stay on a light plane.
    let light = if hero {
        -0.29 * nx + 0.56 * ny + 0.775 * nz
    } else {
        -0.48 * nx + 0.33 * ny + 0.8 * nz
    };
    let shade = if light > 0.72 {
        3
    } else if light > 0.32 {
        2
    } else if light > 0.01 {
        1
    } else {
        0
    };
    Pixel {
        paint,
        normal,
        height: height[id] / count as f64,
        shade,
        detail: !hero && paint == Wood && hits[Groove as usize] * 8 >= coverage,
    }
}
fn write(name: &str, w: usize, rgba: &[u8]) {
    let f = fs::File::create(name).unwrap();
    let mut enc = png::Encoder::new(f, w as u32, w as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgba).unwrap();
}
// The stationary body is one layer shared by both lid poses. Reuse
// its final strokes too, so neighboring samples on the moving lid cannot
// cause a different line decision on the latch or fixed lower trim.
#[derive(Default)]
pub struct ChestBase(std::collections::BTreeMap<(&'static str, usize, &'static str), Vec<u8>>);
impl ChestBase {
    fn apply(&mut self, name: &str, key: (&'static str, usize, &'static str), bytes: &mut [u8]) {
        let pitch = key.1;
        // Front edge of the rotating hoop, projected in cabinet space.
        let seam = super::subjects::FRONT + 0.017 - super::subjects::RIM;
        let start = (pitch * 10 / 16 + (seam * pitch as f64).ceil() as usize) * (pitch * 3 / 2) * 4;
        match name {
            "chest" => {
                self.0.insert(key, bytes[start..].to_vec());
            }
            "open" => bytes[start..].copy_from_slice(&self.0[&key]),
            _ => {}
        }
    }
}
fn material_buffer(model: &mut Model) -> Sprite {
    assert_eq!(model.mats.len(), SWATCHES.len());
    // Use the material byte as a local lookup into the model. This copy
    // is exclusive to the offline study and never enters the game atlas.
    for (i, m) in model.mats.iter_mut().enumerate() {
        m.id = Some(i as f64);
    }
    render_model(model, 1., SS as f64)
}

pub fn bake(name: &str, mut model: Model, body: &mut ChestBase) {
    let hero = name == "cat";
    let s = material_buffer(&mut model);
    let resolve = |pitch: usize| {
        let w = pitch * 3 / 2;
        let mut grid: Vec<_> = (0..w * w)
            .map(|i| sample(&s, i % w, i / w, pitch, hero))
            .collect();
        for pixel in &mut grid {
            if pixel.paint == Groove {
                pixel.paint = Wood;
                pixel.shade = 1;
                pixel.detail = true;
            }
        }
        grid
    };
    for pitch in [16, 32] {
        let w = pitch * 3 / 2;
        let mut grid = resolve(pitch);
        settle_paint(&mut grid, w);
        let proposals = candidates(&grid, w, pitch);
        let mut fine = resolve(4 * pitch);
        // Quantize the plank spacing once. Sample its fine geometry only
        // along the supported row, keeping it off the neighboring row.
        for (i, p) in fine.iter_mut().enumerate() {
            let front = grid[(i / (w * 4) / 4) * w + (i % (w * 4)) / 4];
            if p.detail && !front.detail {
                p.detail = false;
            }
        }
        if pitch == 16 {
            for pixel in &mut fine {
                pixel.detail = false;
            }
        }
        let detailed = candidates(&fine, w * 4, pitch * 4);
        for (style, strokes) in [
            (Style::Selective, selective(&grid, w, &proposals)),
            (
                Style::Strokes,
                variants::chains(&grid, w, pitch, &proposals),
            ),
            (Style::Bevels, variants::bevels(&grid, w, pitch, &proposals)),
            (
                Style::Subpixel,
                variants::subpixel(&grid, w, &proposals, &fine, &detailed),
            ),
        ] {
            render(&grid, w, pitch, style, name, &strokes, body);
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Origin {
    Outside,
    Mark,
    Seam,
    Fold,
    Overlap,
    Highlight,
    Join,
}
#[derive(Clone, Copy)]
struct Stroke {
    kind: Origin,
    strength: u16,
    axis: usize,
}

fn seam(p: Paint, q: Paint) -> bool {
    // Order names the ink-bearing surface. Never overwrite small hardware,
    // the painted face or the narrow fabric with the separator.
    matches!(
        (p, q),
        (Wood, Gold) | (Fur, Cloth) | (Cloth, Gold) | (Wood, Void)
    )
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
// In this projection a step (u,v) between samples is (u,v+dh,dh)
// in world space. A sloping but continuous surface has nearly zero
// displacement normal to its tangent plane, even at grazing angles.
fn geometry(p: Pixel, q: Pixel, u: f64, v: f64, pitch: usize) -> Option<Origin> {
    let dh = (q.height - p.height) * pitch as f64;
    let delta = [u, v + dh, dh];
    let error = dot(p.normal, delta).abs().min(dot(q.normal, delta).abs());
    // The packed height rounds each endpoint. At fine pitch, allow one
    // whole height bin of uncertainty projected onto both tangent normals.
    let bound = |n: [f64; 3]| (n[1] + n[2]).abs() * pitch as f64 / HEIGHT_SCALE;
    let resolved = pitch <= 32
        || (dot(p.normal, delta).abs() > bound(p.normal) + 0.3
            && dot(q.normal, delta).abs() > bound(q.normal) + 0.3);
    if dh > 0. && error > 0.94 && resolved {
        return Some(Origin::Overlap);
    }
    let divergence = dot(p.normal, q.normal);
    // Keep one side of sharp turns. The dark plane takes the stroke.
    if divergence < 0.52 && p.shade < q.shade {
        return Some(Origin::Fold);
    }
    None
}

fn candidates(grid: &[Pixel], w: usize, pitch: usize) -> Vec<Option<Stroke>> {
    let mut strokes = vec![None; grid.len()];
    for i in w + 1..w * w - w - 1 {
        let p = grid[i];
        for (j, u, v, axis) in [
            (i + 1, 1., 0., w),
            (i - 1, -1., 0., w),
            (i + w, 0., 1., 1),
            (i - w, 0., -1., 1),
        ] {
            let q = grid[j];
            if q.paint == Air {
                continue;
            }
            let candidate = if p.paint == Air {
                // Whiskers and other thin markings are already inked. Expanding
                // their contour turns a one-pixel stroke into a three-pixel block.
                if q.paint == Ink && q.height > 0.35 {
                    None
                } else {
                    Some((Origin::Outside, 100))
                }
            } else if p.paint == Ink {
                Some((Origin::Mark, 100))
            } else if seam(p.paint, q.paint) || pitch >= 32 && p.detail && u == 0. && v > 0. {
                Some((Origin::Seam, 70))
            } else if !matches!(p.paint, Glint | Void | Rose) {
                geometry(p, q, u, v, pitch)
                    .map(|kind| (kind, if kind == Origin::Overlap { 65 } else { 45 }))
            } else {
                None
            };
            if let Some((kind, strength)) = candidate {
                if strokes[i].is_none_or(|s: Stroke| s.strength < strength) {
                    strokes[i] = Some(Stroke {
                        kind,
                        strength,
                        axis,
                    });
                }
            }
        }
    }
    strokes
}

fn selective(grid: &[Pixel], w: usize, candidates: &[Option<Stroke>]) -> Vec<Option<Stroke>> {
    let mut strokes = candidates.to_vec();
    // Preserve long runs. Remove isolated noise and parallel doubles on
    // thin parts where the outline already separates the two shapes.

    for (i, s) in candidates.iter().enumerate() {
        let Some(s) = s else { continue };
        if matches!(s.kind, Origin::Mark | Origin::Outside) {
            continue;
        }
        let a = s.axis;
        let across = if a == w { 1 } else { w };
        let runs =
            [i - a, i + a].map(|j| candidates[j].is_some_and(|t| t.axis == a && t.kind == s.kind));
        let flank = [i - across, i + across].map(|j| candidates[j]);
        let outline = flank
            .iter()
            .any(|t| t.is_some_and(|z| z.kind == Origin::Outside));
        let another = flank.iter().enumerate().any(|(side, t)| {
            t.is_some_and(|z| {
                z.axis == a && (z.strength > s.strength || side == 0 && z.strength == s.strength)
            })
        });
        let protected = matches!(grid[i].paint, Gold | Luster)
            || grid[i].paint == Cloth && s.kind != Origin::Overlap;
        let diagonal = [
            i - a - across,
            i - a + across,
            i + a - across,
            i + a + across,
        ]
        .into_iter()
        .filter_map(|j| candidates[j])
        .any(|t| t.kind == s.kind);
        let too_small = !runs[0] && !runs[1] && !diagonal;

        if outline || another || protected || too_small {
            strokes[i] = None;
        }
    }
    strokes
}

fn render(
    grid: &[Pixel],
    w: usize,
    pitch: usize,
    style: Style,
    name: &str,
    strokes: &[Option<Stroke>],
    body: &mut ChestBase,
) {
    let mode = style.folder();
    let mut rgba = vec![0; 4 * w * w];
    let mut lines = rgba.clone();
    let mut kinds = rgba.clone();
    for (i, p) in grid.iter().enumerate() {
        let mut c = p.paint.palette()[p.shade];
        if let Some(stroke) = strokes[i] {
            let code: u32 = match stroke.kind {
                Origin::Outside => 0xd5e6f4,
                Origin::Mark => 0xff95bc,
                Origin::Overlap => 0x51d4de,
                Origin::Fold => 0xa996f8,
                Origin::Seam => 0xffc15f,
                Origin::Highlight => 0xfff99a,
                Origin::Join => 0x85e885,
            };
            if stroke.kind != Origin::Mark {
                c = if style != Style::Selective {
                    variants::color(style, grid, w, i, stroke)
                } else if stroke.kind == Origin::Outside {
                    let lit = grid[i + w].paint != Air || grid[i + 1].paint != Air;
                    if lit {
                        if name == "cat" {
                            0x473448
                        } else {
                            0x633444
                        }
                    } else {
                        INK
                    }
                } else {
                    match (p.paint, stroke.kind) {
                        (Fur, Origin::Overlap) => 0x653d51,
                        (Fur, _) => 0x978490,
                        (Wood, Origin::Seam) => 0x83371e,
                        (Wood, _) => 0x602332,
                        _ => 0x473142,
                    }
                };
            }
            kinds[4 * i..4 * i + 4].copy_from_slice(&[
                (code >> 16) as u8,
                (code >> 8) as u8,
                code as u8,
                255,
            ]);
            lines[4 * i..4 * i + 4].copy_from_slice(&[
                (c >> 16) as u8,
                (c >> 8) as u8,
                c as u8,
                255,
            ]);
        } else if p.paint == Air {
            continue;
        }
        rgba[4 * i..4 * i + 4].copy_from_slice(&[(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]);
    }
    let dir = format!("../ink/{mode}/{pitch}");
    fs::create_dir_all(&dir).unwrap();
    for (suffix, mut bytes) in [("", rgba), ("-lines", lines), ("-origins", kinds)] {
        body.apply(name, (mode, pitch, suffix), &mut bytes);
        write(&format!("{dir}/{name}{suffix}.png"), w, &bytes);
    }
}

// Merge neighboring samples of a shallow groove into one supporting
// row per wooden span. Brass divides spans, so trim stays intact.
fn settle_paint(grid: &mut [Pixel], w: usize) {
    for y in 1..w - 1 {
        let mut i = y * w;
        while i < (y + 1) * w {
            if grid[i].paint != Wood {
                i += 1;
                continue;
            }
            let start = i;
            while i < (y + 1) * w && grid[i].paint == Wood {
                i += 1;
            }
            let span = start..i;
            let n = span.len();
            let support = span.clone().filter(|&j| grid[j].detail).count();
            if support == 0 {
                continue;
            }
            if n < 3 {
                for j in span {
                    grid[j].detail = false;
                }
                continue;
            }
            // Treat a two-row wobble as a single stroke when most of the
            // run agrees. Do not extend through a different surface.
            let paired = span.clone().all(|j| grid[j + w].paint == Wood);
            let below = span.clone().filter(|&j| grid[j + w].detail).count();
            if paired
                && below > 0
                && span
                    .clone()
                    .filter(|&j| grid[j].detail || grid[j + w].detail)
                    .count()
                    * 4
                    >= 3 * n
            {
                for j in span {
                    grid[j].detail = support >= below;
                    grid[j + w].detail = support < below;
                }
            } else if support * 4 >= n * 3 {
                for j in span {
                    grid[j].detail = true;
                }
            }
        }
    }
    // A subpixel glint can straddle rows. Keep the sample most enclosed
    // by the painted eye and return the remaining samples to the ink.
    for i in w + 1..grid.len() - w - 1 {
        if grid[i].paint != Glint {
            continue;
        }
        let Some(j) = [i + 1, i + w].into_iter().find(|&j| grid[j].paint == Glint) else {
            continue;
        };
        let surround = |i: usize| {
            [
                i - 1,
                i + 1,
                i - w,
                i + w,
                i - w - 1,
                i - w + 1,
                i + w - 1,
                i + w + 1,
            ]
            .into_iter()
            .filter(|&j| grid[j].paint == Ink)
            .count()
        };
        // Only condense glints surrounded by eye ink. Keep brass reflections intact.
        if surround(i) == 0 && surround(j) == 0 {
            continue;
        }
        let other = if surround(i) >= surround(j) { j } else { i };
        grid[other].paint = Ink;
        grid[other].shade = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn continuous_steep_plane_is_uninked() {
        let p = Pixel {
            normal: [-3. / 5., 0., 4. / 5.],
            ..Default::default()
        };
        let q = Pixel {
            height: 0.75 / 16.,
            ..p
        };
        assert_eq!(geometry(p, q, 1., 0., 16), None);
        let p = Pixel {
            normal: [-4. / 17f64.sqrt(), 0., 1. / 17f64.sqrt()],
            ..Default::default()
        };
        let q = Pixel {
            height: 4. / 16.,
            ..p
        };
        assert_eq!(geometry(p, q, 1., 0., 16), None);
    }
    #[test]
    fn overlap_inks_background_only() {
        let p = Pixel {
            normal: [0., 0., 1.],
            ..Default::default()
        };
        let q = Pixel { height: 0.25, ..p };
        assert_eq!(geometry(p, q, 1., 0., 16), Some(Origin::Overlap));
        assert_eq!(geometry(q, p, -1., 0., 16), None);
    }
    #[test]
    fn flush_brass_has_one_owner() {
        assert!(seam(Wood, Gold));
        assert!(!seam(Gold, Wood));
        assert!(!seam(Fur, Rose));
    }
    #[test]
    fn crease_follows_dark_plane_even_at_equal_height() {
        let p = Pixel {
            normal: [0., 1., 0.],
            shade: 1,
            ..Default::default()
        };
        let q = Pixel {
            normal: [0., 0., 1.],
            shade: 3,
            ..Default::default()
        };
        assert_eq!(geometry(p, q, 0., 1., 16), Some(Origin::Fold));
        assert_eq!(geometry(q, p, 0., -1., 16), None);
    }
    #[test]
    fn shallow_groove_uses_one_row() {
        let w = 12;
        let mut g = vec![Pixel::default(); w * w];
        for x in 2..10 {
            for y in 4..=5 {
                g[y * w + x] = Pixel {
                    paint: Wood,
                    detail: y == if x < 5 { 4 } else { 5 },
                    ..Default::default()
                };
            }
        }
        settle_paint(&mut g, w);
        assert!((2..10).all(|x| !g[4 * w + x].detail && g[5 * w + x].detail));
    }
    #[test]
    fn brass_glints_keep_their_color() {
        let mut g = vec![
            Pixel {
                paint: Gold,
                ..Default::default()
            };
            64
        ];
        g[26].paint = Glint;
        g[34].paint = Glint;
        settle_paint(&mut g, 8);
        assert!(g[26].paint == Glint && g[34].paint == Glint);
    }
    #[test]
    fn eye_has_one_glint() {
        let mut g = vec![
            Pixel {
                paint: Ink,
                ..Default::default()
            };
            64
        ];
        g[26].paint = Glint;
        g[34].paint = Glint;
        settle_paint(&mut g, 8);
        assert_eq!(g.iter().filter(|p| p.paint == Glint).count(), 1);
    }
    #[test]
    fn fine_grid_does_not_turn_rounding_into_overlap() {
        let p = Pixel {
            normal: [0., 0., 1.],
            ..Default::default()
        };
        let q = Pixel {
            height: 1. / HEIGHT_SCALE,
            ..p
        };
        assert_eq!(geometry(p, q, 1., 0., 128), None);
    }
    #[test]
    fn one_pixel_gap_does_not_cross_metal() {
        let w = 16;
        let mut g = vec![Pixel::default(); w * w];
        let mut map = vec![None; w * w];
        let mid = 8 * w + 8;
        for i in mid - 3..=mid + 3 {
            g[i].paint = Wood;
            map[i] = Some(Stroke {
                kind: Origin::Seam,
                axis: 1,
                strength: 70,
            });
        }
        map[mid] = None;
        assert_eq!(
            variants::chains(&g, w, 32, &map)[mid].unwrap().kind,
            Origin::Join
        );
        g[mid].paint = Gold;
        assert!(variants::chains(&g, w, 32, &map)[mid].is_none());
    }
}
