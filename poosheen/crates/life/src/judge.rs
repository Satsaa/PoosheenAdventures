//! How well a creature reads, told from its picture.

use art::{Baker, Bitmap, Cover, Palette, Texel};
use content::Model;
use core_::geom::Dir8;

const GRID: usize = 12;
/// Pixels per tile it is looked at with.
const SMALL: u16 = 16;

/// What the eye gets of a creature at 16 pixels a tile, seen from the front.
#[derive(Clone, Debug)]
pub struct Look {
    /// How much of its outline's box it fills. Threads and scattered bits fill little.
    pub compact: f32,
    /// Share of its eyes that is to be seen from the south and its sides.
    pub face: f32,
    /// Spread between its dark and light, 0 to 1.
    pub contrast: f32,
    /// Its shape on a coarse grid, and its mean color.
    shape: [f32; GRID * GRID],
    color: [f32; 3],
}

fn shown(b: &Bitmap) -> impl Iterator<Item = (i32, i32, &Texel)> {
    (0..i32::from(b.h))
        .flat_map(move |y| (0..i32::from(b.w)).map(move |x| (x, y)))
        .filter_map(|(x, y)| Some((x, y, b.get(x, y).filter(|t| t.cover != Cover::None)?)))
}

/// How many pixels of its eyes are to be seen from a side.
pub fn face(model: &Model, px: u16, view: Dir8) -> usize {
    blind(model).map_or(0, |b| {
        eyes(&Baker::new(model, px).bake("idle", 0, view), &b, px, view)
    })
}

/// The pixels in which a drawing differs from the same without eyes.
fn eyes(seen: &Bitmap, blind: &Model, px: u16, view: Dir8) -> usize {
    let b = Baker::new(blind, px).bake("idle", 0, view);
    let pairs = seen.texels.iter().zip(&b.texels);
    pairs.filter(|(p, q)| p != q).count()
}

/// The same without its eyes, if it has any.
fn blind(model: &Model) -> Option<Model> {
    // Eyes are what glints, what is on the same bone, and marks with the same skins.
    let eyes: Vec<String> = model
        .marks
        .iter()
        .filter(|m| m.glint.is_some())
        .map(|m| m.bone.clone())
        .collect();
    if eyes.is_empty() {
        return None;
    }
    let mut blind = model.clone();
    let skins: Vec<usize> = model
        .marks
        .iter()
        .filter(|m| eyes.contains(&m.bone))
        .map(|m| m.skin)
        .collect();
    blind
        .marks
        .retain(|m| !eyes.contains(&m.bone) && !skins.contains(&m.skin));
    blind.parts.retain(|p| !eyes.contains(&p.bone));
    Some(blind)
}

pub fn look(model: &Model, palette: &Palette) -> Look {
    let (mut out, front) = glance(model, palette);
    out.face = faces(model, &front);
    out
}

/// All but the face, which is dear to find out about, and the picture from the front.
pub fn glance(model: &Model, palette: &Palette) -> (Look, Bitmap) {
    let b = Baker::new(model, SMALL).bake("idle", 0, Dir8::S);
    let mut out = Look {
        compact: 0.0,
        face: 0.0,
        contrast: 0.0,
        shape: [0.0; GRID * GRID],
        color: [0.0; 3],
    };
    let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    let mut n = 0.0;
    for (x, y, _) in shown(&b) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        n += 1.0;
    }
    if n == 0.0 {
        return (out, b);
    }
    let (w, h) = ((x1 - x0 + 1) as f32, (y1 - y0 + 1) as f32);
    out.compact = n / (w * h);
    let cell = w.max(h) / GRID as f32;
    let (left, up) = ((w.max(h) - w) * 0.5, (w.max(h) - h) * 0.5);
    let mut tones = Vec::new();
    for (x, y, t) in shown(&b) {
        let at = |v: i32, from: i32, pad: f32| (((v - from) as f32 + pad) / cell) as usize;
        let i = at(y, y0, up).min(GRID - 1) * GRID + at(x, x0, left).min(GRID - 1);
        out.shape[i] += 1.0 / (cell * cell);
        if t.cover == Cover::Full {
            let row = &palette.rows[usize::from(u16::from_le_bytes(t.ramp))];
            let c = row[usize::from(t.tone) * (Palette::STEPS - 1) / 255];
            for k in 0..3 {
                out.color[k] += f32::from(c[k]) / 255.0;
            }
            tones.push(
                (0.3 * f32::from(c[0]) + 0.59 * f32::from(c[1]) + 0.11 * f32::from(c[2])) / 255.0,
            );
        }
    }
    let full = tones.len().max(1) as f32;
    out.color.iter_mut().for_each(|v| *v /= full);
    tones.sort_unstable_by(f32::total_cmp);
    if let Some(last) = tones.len().checked_sub(1) {
        out.contrast = tones[last * 9 / 10] - tones[last / 10];
    }
    (out, b)
}

/// The share of its eyes that is to be seen, given its picture from the front.
pub fn faces(model: &Model, front: &Bitmap) -> f32 {
    let Some(blind) = blind(model) else {
        return 0.0;
    };
    if front.texels.iter().all(|t| t.cover == Cover::None) {
        return 0.0;
    }
    let baker = Baker::new(model, SMALL);
    let aside = [Dir8::SE, Dir8::SW].into_iter();
    let aside = aside.filter(|v| eyes(&baker.bake("idle", 0, *v), &blind, SMALL, *v) > 0);
    let seen = usize::from(eyes(front, &blind, SMALL, Dir8::S) > 0) + aside.count();
    seen as f32 / 3.0
}

impl Look {
    pub fn score(&self) -> f32 {
        self.face + (self.compact / 0.6).min(1.0) + (self.contrast / 0.35).min(1.0)
    }

    /// How different two of them look, 0 to about 1.
    pub fn apart(&self, o: &Self) -> f32 {
        let shape = self.shape.iter().zip(&o.shape).map(|(a, b)| (a - b).abs());
        let most: f32 = self
            .shape
            .iter()
            .zip(&o.shape)
            .map(|(a, b)| a.max(*b))
            .sum();
        let color = (0..3)
            .map(|k| (self.color[k] - o.color[k]).powi(2))
            .sum::<f32>()
            .sqrt();
        shape.sum::<f32>() / most.max(1e-3) * 0.6 + color.min(0.5) * 0.8
    }
}
