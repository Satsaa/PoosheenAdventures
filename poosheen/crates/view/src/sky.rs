//! What the sky does to the land beside the light of the hour: bands of light that wander, and lightning. Like all
//! that moves it follows from the clock alone.

use crate::frame::{Dot, DotShape, Lamp, Light, Veil};
use content::mood::{Flashes, Veils};
use content::{Mood, Ref, Set};
use core_::{Point, Rng};

/// Seconds a flash and what it leaves in the eye take. One that came down glows on in the air for as long.
const LASTS: f32 = 1.1;

fn rgb(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Bands of light as the card is told of them.
pub fn veil(v: &Veils, strength: f32) -> Veil {
    let last = v.colors.len().max(1) - 1;
    Veil {
        colors: std::array::from_fn(|i| rgb(v.colors.get(i.min(last)).copied().unwrap_or(0))),
        power: v.power * strength,
        apart: v.apart.max(1.0),
        wanders: v.wanders,
    }
}

/// A flash of lightning at a moment.
#[derive(Clone, Copy, Debug)]
pub struct Flash {
    /// 0 to 1.
    pub bright: f32,
    /// Seconds since it began.
    pub since: f32,
    /// Toward it: degrees clockwise from north.
    pub from: f32,
    /// Belongs to this one.
    seed: Rng,
}

/// How bright a flash is so many seconds after it began: it beats twice, and what is left goes in steps.
fn beat(since: f32) -> f32 {
    match since {
        s if s < 0.0 => 0.0,
        s if s < 0.10 => 1.0,
        s if s < 0.20 => 0.3,
        s if s < 0.34 => 0.8,
        s if s < 0.50 => 0.4,
        s if s < 0.75 => 0.2,
        s if s < LASTS => 0.08,
        _ => 0.0,
    }
}

/// The flash of a moment. There is one in each stretch of time, somewhere in it, but never close to the next.
pub fn flash(f: &Flashes, seconds: f64) -> Option<Flash> {
    let every = f64::from(f.every.max(Flashes::PAUSE));
    let turn = libm::floor(seconds / every);
    let mut own = Rng::new(0).fork("flash").nth(turn as i64 as u64);
    let begins = own.unit() * (every - f64::from(Flashes::PAUSE) * 0.5 - f64::from(LASTS));
    let since = (seconds - turn * every - begins) as f32;
    let bright = beat(since);
    (bright > 0.0).then(|| Flash {
        bright,
        since,
        // From one side or the other: the walls one sees are lit, and shadows fall across the land.
        from: {
            let east = own.range(108.0, 145.0) as f32;
            if own.chance(0.5) { east } else { 360.0 - east }
        },
        seed: own.fork("strikes"),
    })
}

/// The land in a flash: lit from its side, white rather than in the color of the hour, and nothing recedes.
pub fn lit(mut light: Light, f: &Flashes, now: Flash, strength: f32) -> Light {
    let by = now.bright * strength;
    let color = rgb(f.color);
    let (from, up) = (now.from.to_radians(), 38f32.to_radians());
    light.toward = [
        libm::sinf(from) * libm::cosf(up),
        -libm::cosf(from) * libm::cosf(up),
        libm::sinf(up),
    ];
    // The moon is no match for it, so the shadows are all its own.
    light.sun = std::array::from_fn(|i| mix(light.sun[i], color[i], by.sqrt()));
    light.sun_power = mix(light.sun_power * 0.2, f.power, by);
    // Hard shadows: what it does not reach stays as dark as it was.
    light.sky = std::array::from_fn(|i| mix(light.sky[i], color[i], by * 0.35));
    light.sky_power = mix(light.sky_power, 0.46, by);
    light.rim = std::array::from_fn(|i| mix(light.rim[i], color[i], by));
    light.rim_power = mix(light.rim_power, 1.0, by);
    light.soak *= 1.0 - 0.5 * by;
    light.deep *= 1.0 - 0.8 * by;
    light
}

/// Where a flash comes down.
pub struct Strike {
    /// The pixel of the ground.
    pub at: Point,
    pub seed: Rng,
}

/// Where a flash comes down in a box of pixels.
pub fn strikes(f: &Flashes, now: Flash, px: i32, from: Point, to: Point) -> Vec<Strike> {
    let side = Flashes::FIELD * px;
    let mut out = Vec::new();
    for y in from.y.div_euclid(side)..=to.y.div_euclid(side) {
        for x in from.x.div_euclid(side)..=to.x.div_euclid(side) {
            let mut own = now.seed.at(x, y);
            for i in 0..own.poisson(f64::from(f.strikes)) {
                let mut seed = own.nth(i as u64);
                let at = Point::new(
                    x * side + seed.below(side as usize) as i32,
                    y * side + seed.below(side as usize) as i32,
                );
                out.push(Strike { at, seed });
            }
        }
    }
    out
}

/// One way of a bolt: from a pixel above its foot down to another, never straight and never backward.
fn way(
    mut rng: Rng,
    (mut x, from): (f32, i32),
    (goal, to): (f32, i32),
    px: f32,
    mut put: impl FnMut(i32, i32, i32),
) {
    let mut lean = 0.0;
    let mut left = 0;
    let mut up = from;
    while up > to {
        if left == 0 {
            left = 2 + rng.below((px * 0.35) as usize + 2) as i32;
            lean = rng.range(-1.7, 1.7) as f32;
        }
        left -= 1;
        // It finds its foot the surer the nearer it is.
        let rest = (up - to) as f32;
        let before = x;
        x += lean + (goal - x) / rest.max(1.0) * (1.0 + px / rest.max(px * 0.2)).min(3.0);
        let (a, b) = (before.round() as i32, x.round() as i32);
        // Without gaps where it goes sideways.
        put(a.min(b), (b - a).abs().max(1), up);
        up -= 1;
    }
}

/// Draws a bolt: a trunk, and thinner branches that end in the air. Its light falls on what is around its foot.
pub fn bolt(
    f: &Flashes,
    now: Flash,
    strike: &Strike,
    (z, px): (i32, i32),
    dots: &mut Vec<Dot>,
    lamps: &mut Vec<Lamp>,
) {
    let [r, g, b] = rgb(f.color);
    let unit = px as f32;
    let color = |white: f32| [r, g, b].map(|c| (mix(c, 1.0, white) * 255.0) as u8);
    let mut row = |x: i32, wide: i32, up: i32, white: f32, cover: f32| {
        dots.push(Dot {
            at: Point::new(strike.at.x + x + wide / 2, strike.at.y),
            z,
            up,
            color: color(white),
            cover: cover.min(1.0),
            glow: 0.6,
            emits: cover.min(1.0),
            shape: DotShape::Row(wide.clamp(1, 12) as u8),
        });
    };
    let mut rng = strike.seed.fork("bolt");
    let high = 16 * px;
    let begin = rng.range(-3.0, 3.0) as f32 * unit;
    let mut joints = Vec::new();
    let cover = now.bright.sqrt();
    way(rng.nth(0), (begin, high), (0.0, 0), unit, |x, wide, up| {
        // Nearly white, with an edge in its own color. The rest of it still touches from row to row.
        row(x, wide, up, 0.9, cover);
        row(x + wide, 1, up, 0.35, cover);
        if up % (px * 2) == 0 {
            joints.push((x, up));
        }
    });
    for (i, (x, up)) in joints.into_iter().enumerate() {
        if up < 3 * px || !rng.chance(0.55) {
            continue;
        }
        let long = rng.range(1.5, 4.5) as f32 * unit;
        let side = if rng.chance(0.5) { 1.0 } else { -1.0 };
        let goal = x as f32 + side * long * rng.range(0.5, 1.1) as f32;
        let to = (up - long as i32).max(px);
        way(
            rng.nth(9 + i as u64),
            (x as f32, up),
            (goal, to),
            unit,
            |x, wide, at| {
                // It thins out.
                let left = (at - to) as f32 / long;
                row(x, wide, at, 0.4, cover * (0.25 + 0.6 * left));
            },
        );
    }
    lamps.push(Lamp {
        at: strike.at,
        z,
        up: px,
        reach: 9.0 * unit,
        steady: 9.0 * unit,
        color: [r, g, b],
        power: 0.9 * now.bright.sqrt(),
    });
}

/// The strongest of what the moods of a moment say of something.
pub fn strongest<'a, T>(
    moods: &'a Set<Mood>,
    now: &[(Ref<Mood>, f32)],
    says: impl Fn(&'a Mood) -> Option<&'a T>,
) -> Option<(&'a T, f32)> {
    now.iter()
        .filter(|(_, s)| *s > 0.0)
        .filter_map(|(m, s)| Some((says(&moods[*m])?, *s)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::Content;

    fn all() -> Vec<Flashes> {
        let c = Content::embedded().unwrap();
        c.moods.iter().filter_map(|m| m.2.flashes.clone()).collect()
    }

    /// Quick flicker can hurt, so in no second does it get bright more than twice, whatever a file says.
    #[test]
    fn lightning_does_not_flicker() {
        for f in all() {
            let mut rises: Vec<f64> = Vec::new();
            let mut last = 0.0;
            for i in 0..60 * 600 {
                let t = f64::from(i) / 60.0;
                let b = flash(&f, t).map_or(0.0, |f| f.bright);
                if b > last + 0.1 {
                    rises.push(t);
                }
                last = b;
            }
            assert!(rises.len() > 10, "there is some");
            assert!(rises.windows(3).all(|r| r[2] - r[0] > 1.0), "{rises:?}");
        }
    }

    #[test]
    fn a_bolt_has_no_gaps_and_ends_on_the_ground() {
        for f in all() {
            let now = (0..6000)
                .find_map(|i| flash(&f, f64::from(i) * 0.05))
                .unwrap();
            for seed in 0..20 {
                let strike = Strike {
                    at: Point::new(0, 0),
                    seed: Rng::new(seed),
                };
                let (mut dots, mut lamps) = (Vec::new(), Vec::new());
                bolt(&f, now, &strike, (0, 32), &mut dots, &mut lamps);
                assert_eq!(lamps.len(), 1);
                let trunk: Vec<_> = dots[..2 * 16 * 32]
                    .chunks(2)
                    .map(|d| (d[0], d[1]))
                    .collect();
                let ends = |d: &Dot| match d.shape {
                    DotShape::Row(n) => {
                        let west = d.at.x - i32::from(n) / 2;
                        (west, west + i32::from(n))
                    }
                    _ => unreachable!(),
                };
                for (core, edge) in &trunk {
                    assert_eq!(core.up, edge.up);
                    assert_eq!(ends(core).1, ends(edge).0, "the edge is off");
                    assert!(core.color != edge.color, "all of one color");
                }
                for d in trunk.windows(2) {
                    assert_eq!(d[0].0.up, d[1].0.up + 1);
                    let (a, b) = (ends(&d[0].0), ends(&d[1].0));
                    assert!(a.0 <= b.1 && b.0 <= a.1, "{a:?} {b:?}");
                }
                let foot = trunk[trunk.len() - 1].0;
                assert!(foot.up <= 1 && foot.at.x.abs() < 6, "{foot:?}");
            }
        }
    }
}
