//! What a country does to its light and its air. Both glide as one goes from one into the next, by how much of
//! each is in view.

use content::{Content, Particle, Ref};
use core_::{Area, Point};

/// The countries about a place, as shares of what is in view.
#[derive(Default)]
pub struct Around(Vec<(u16, f32)>);

/// Places asked along each side of the view.
const ASKED: i32 = 9;

impl Around {
    /// `middle` and `half` the view, in tiles.
    pub fn of(area: &Area, middle: (f32, f32), half: (f32, f32)) -> Self {
        let mut out: Vec<(u16, f32)> = Vec::new();
        let mut all = 0.0;
        let along = |k: i32| (k as f32 + 0.5) / ASKED as f32 * 2.0 - 1.0;
        for (x, y) in (0..ASKED * ASKED).map(|k| (along(k % ASKED), along(k / ASKED))) {
            // The middle counts most, so that nothing jumps when a border comes into view.
            let share = (1.0 - x * x) * (1.0 - y * y);
            all += share;
            let p = Point::new(
                (middle.0 + x * half.0).floor() as i32,
                (middle.1 + y * half.1).floor() as i32,
            );
            let owner = area.has(p).then(|| area.owner.get(area.index(p))).flatten();
            let Some(r) = owner.and_then(|o| area.regions.get(usize::from(o[2]))) else {
                continue;
            };
            match out.iter_mut().find(|b| b.0 == r.biome) {
                Some(b) => b.1 += share,
                None => out.push((r.biome, share)),
            }
        }
        out.iter_mut().for_each(|b| b.1 /= all);
        Self(out)
    }

    /// The color light is dyed in, about 1 in each of red, green and blue. The sea leaves it as it is.
    pub fn tint(&self, content: &Content) -> [f32; 3] {
        let mut out = [1.0; 3];
        for (b, share) in self.known(content) {
            let tint = content.biomes[b].tint;
            for (k, v) in out.iter_mut().enumerate() {
                *v += ((tint >> (16 - 8 * k) & 255) as f32 / 255.0 - 1.0) * share;
            }
        }
        // It changes color only, never how light it is.
        let light = 0.3 * out[0] + 0.55 * out[1] + 0.15 * out[2];
        out.map(|v| v / light.max(0.1))
    }

    /// What is in the air, and how much of it.
    pub fn air(&self, content: &Content) -> Vec<(Ref<Particle>, f32)> {
        self.known(content)
            .flat_map(|(b, share)| {
                let air = &content.biomes[b].air;
                air.iter().map(move |(p, many)| (*p, many * share))
            })
            .collect()
    }

    fn known<'a>(
        &'a self,
        content: &'a Content,
    ) -> impl Iterator<Item = (Ref<content::Biome>, f32)> + 'a {
        let known = self
            .0
            .iter()
            .filter(|b| usize::from(b.0) < content.biomes.len());
        known.map(|(b, share)| (Ref::new(*b), *share))
    }
}
