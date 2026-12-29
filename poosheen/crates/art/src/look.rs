//! How an eye is drawn, pixel by pixel, at the size it has. A small one is a pixel or two, a middling one a few, and
//! only a big one has all there is to an eye. Nothing is drawn large and made smaller.

use content::model::Gaze;

/// What a pixel of an eye is painted with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    /// The dark around it and in its pupil.
    Dark,
    /// Its color: in shade, plain, and at its brightest.
    Low,
    Lit,
    Bright,
}

/// The pixel in this column and row of an eye so many wide and high. The first columns are those away from the
/// other eye. What lies one outside is its rim.
pub fn ink(look: Gaze, x: i32, y: i32, wide: i32, high: i32) -> Option<Ink> {
    let size = high.max(wide);
    match (look, size) {
        (Gaze::Cat, 3) if wide == 3 => cat(x, y),
        (Gaze::Cat, _) => ink(Gaze::Slit, x, y, wide, high),
        (_, ..=2) => small(look, x, y, wide),
        (_, 3..=4) => middling(look, x, y, wide, size),
        _ => big(look, x, y, wide, size),
    }
}

/// Three by three, under a lid.
fn cat(x: i32, y: i32) -> Option<Ink> {
    match (x, y) {
        (0..=2, 0) | (1, 1) => Some(Ink::Dark),
        (0 | 2, 1) => Some(Ink::Lit),
        (0..=2, 2) => Some(Ink::Low),
        _ => None,
    }
}

/// One or two pixels, and dark over them.
fn small(look: Gaze, x: i32, y: i32, wide: i32) -> Option<Ink> {
    let last = wide - 1;
    if !(0..=last).contains(&x) {
        return None;
    }
    match (look, y) {
        (Gaze::Ember, 1) if x == last => Some(Ink::Lit),
        (Gaze::Scowl, 0) if x == 0 && wide > 1 => Some(Ink::Lit),
        (Gaze::Scowl, 1) if x == last => Some(Ink::Lit),
        (Gaze::Slit, 1) => Some(Ink::Lit),
        (_, 0) => Some(Ink::Dark),
        _ => None,
    }
}

/// Three or four across: a shape of its own.
fn middling(look: Gaze, x: i32, y: i32, wide: i32, size: i32) -> Option<Ink> {
    let last = wide - 1;
    if !(0..=last).contains(&x) {
        return None;
    }
    match look {
        Gaze::Ember => {
            let corner = (x == 0 || x == last) && (y == 0 || y == size - 1) && size > 3;
            let within = (0..size).contains(&y) && !corner;
            // Nearer the other eye.
            let middle = wide / 2;
            let lit = (x == middle || wide > 3 && x == middle - 1) && (1..=size / 2).contains(&y);
            within.then_some(if lit { Ink::Lit } else { Ink::Dark })
        }
        Gaze::Scowl => {
            // One row lower for every two columns to the middle.
            let brow = if wide < 3 { x } else { x / 2 };
            match y - brow {
                0 => Some(Ink::Dark),
                _ if y < brow || y >= size => None,
                _ => Some(Ink::Lit),
            }
        }
        Gaze::Slit | Gaze::Cat => {
            let cut = size / 2 - i32::from(x == 0) + i32::from(size > 3 && x == last);
            match y - cut {
                -1 => Some(Ink::Dark),
                0 => Some(Ink::Lit),
                _ => None,
            }
        }
    }
}

/// Five and more: round, with all that belongs to an eye. From eight on it also has a rim all around, and more in it.
fn big(look: Gaze, x: i32, y: i32, wide: i32, size: i32) -> Option<Ink> {
    let great = size >= 8;
    let (u, v) = (part(x, wide), part(y, size));
    let within = |x: i32, y: i32| inside(look, part(x, wide), part(y, size));
    if !within(x, y) {
        let below = within(x, y + 1);
        let beside = within(x - 1, y) || within(x + 1, y);
        let above = within(x, y - 1);
        return (below || beside || great && above).then_some(Ink::Dark);
    }
    Some(match look {
        Gaze::Ember => {
            let step = 2.0 / size as f32;
            let off = (u - 0.1).hypot(v - 0.05);
            if off < 0.24_f32.max(step * 0.75) {
                Ink::Bright
            } else if off < 0.46 {
                Ink::Lit
            } else if great && off < 0.62 {
                Ink::Low
            } else {
                Ink::Dark
            }
        }
        Gaze::Scowl => {
            // A pupil in the very middle, whichever number of columns there is.
            let slit = match wide {
                13.. if wide % 2 == 1 => 3,
                _ => 2 - wide % 2,
            };
            let upright = (2 * x + 1 - wide).abs() < slit;
            // Pixels of a light, counted so that it is as large as it should be and never cut.
            let at = |v: f32, n: i32| ((v + 1.0) * 0.5 * n as f32) as i32;
            let (a, b) = (at(-0.6, wide), at(0.0, size));
            let far = i32::from(size >= 12);
            if great && upright && (0.05..0.6).contains(&v) {
                Ink::Dark
            } else if (a..=a + far).contains(&x) && (b..=b + far).contains(&y) {
                Ink::Bright
            } else if !within(x, y + 1) {
                Ink::Low
            } else {
                Ink::Lit
            }
        }
        Gaze::Slit | Gaze::Cat => {
            if (v - tilt(u)).abs() < 0.12 && u.abs() < 0.6 {
                Ink::Bright
            } else {
                Ink::Lit
            }
        }
    })
}

/// Whether a place from -1 to 1 is in a big eye.
fn inside(look: Gaze, u: f32, v: f32) -> bool {
    let round = u * u + v * v <= 1.06;
    match look {
        Gaze::Ember => round,
        Gaze::Scowl => round && v > -0.30 + 0.45 * u,
        Gaze::Slit | Gaze::Cat => u.abs() < 1.0 && (v - tilt(u)).abs() < 0.34 * (1.0 - u * u * 0.8),
    }
}

/// How far down a cut that slants to the middle is.
fn tilt(u: f32) -> f32 {
    0.05 + 0.32 * u
}

/// Where the middle of a pixel is, from -1 to 1.
fn part(at: i32, of: i32) -> f32 {
    (at as f32 + 0.5) / of as f32 * 2.0 - 1.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(look: Gaze, wide: i32, high: i32) -> Vec<(i32, i32)> {
        let all = (-1..=high).flat_map(|y| (-1..=wide).map(move |x| (x, y)));
        all.filter(|&(x, y)| ink(look, x, y, wide, high).is_some_and(|i| i != Ink::Dark))
            .collect()
    }

    #[test]
    fn an_eye_has_light_at_every_size_and_never_fills_it() {
        for look in [Gaze::Ember, Gaze::Cat, Gaze::Scowl, Gaze::Slit] {
            for wide in 1..24 {
                for high in [wide, wide + 1, (wide - 1).max(1)] {
                    let n = lit(look, wide, high).len();
                    assert!(n > 0, "{look:?} is dark at {wide}x{high}");
                    assert!(
                        wide.max(high) < 3 || n < (wide * high) as usize,
                        "{look:?} is a flat patch at {wide}x{high}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_cat_s_eye_is_three_wide_or_a_slit() {
        assert_ne!(lit(Gaze::Cat, 3, 3), lit(Gaze::Slit, 3, 3));
        for n in (1..24).filter(|&n| n != 3) {
            assert_eq!(lit(Gaze::Cat, n, n), lit(Gaze::Slit, n, n));
        }
    }
}
