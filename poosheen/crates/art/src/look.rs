//! How an eye is drawn, pixel by pixel, at the size it has. A small one is a pixel or two, a middling one a few, and
//! only a big one has all there is to an eye. Nothing is drawn large and made smaller.

use std::sync::OnceLock;

/// What a pixel of an eye is painted with: a skin of the mark, and how light.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    /// The dark around it and in its pupil.
    Dark,
    /// Its color: in shade, plain, and at its brightest.
    Low,
    Lit,
    Bright,
    /// The white of it, plain and in shade.
    Pale,
    Shade,
}

/// The ways to draw one. `EYES` in the environment picks one of them by name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    /// A dark hollow with a small light in it.
    Ember,
    /// All its color, with an upright pupil.
    Cat,
    /// White, with an iris and a pupil.
    Pale,
    /// Its color under a heavy brow.
    Scowl,
    /// A narrow cut of light.
    Slit,
}

impl Look {
    pub fn chosen() -> Self {
        static CHOSEN: OnceLock<Look> = OnceLock::new();
        *CHOSEN.get_or_init(|| match std::env::var("EYES").as_deref() {
            Ok("ember") => Self::Ember,
            Ok("pale") => Self::Pale,
            Ok("scowl") => Self::Scowl,
            Ok("slit") => Self::Slit,
            _ => Self::Cat,
        })
    }

    /// The pixel in this column and row of an eye so many wide and high. The first columns are those away from the
    /// other eye. What lies one outside is its rim.
    pub fn ink(self, x: i32, y: i32, wide: i32, high: i32) -> Option<Ink> {
        let size = high.max(wide);
        match size {
            ..=2 => self.small(x, y, wide),
            3..=4 => self.middling(x, y, wide, size),
            _ => self.big(x, y, wide, size),
        }
    }

    /// One or two pixels, and dark over them.
    fn small(self, x: i32, y: i32, wide: i32) -> Option<Ink> {
        let last = wide - 1;
        if !(0..=last).contains(&x) {
            return None;
        }
        match (self, y) {
            (Self::Ember, 1) if x == last => Some(Ink::Lit),
            (Self::Cat, 0 | 1) if x == last => Some(Ink::Lit),
            (Self::Pale, 1) if x == last && wide > 1 => Some(Ink::Dark),
            (Self::Pale, 1) => Some(Ink::Pale),
            (Self::Scowl, 0) if x == 0 && wide > 1 => Some(Ink::Lit),
            (Self::Scowl, 1) if x == last => Some(Ink::Lit),
            (Self::Slit, 1) => Some(Ink::Lit),
            (Self::Ember | Self::Pale | Self::Scowl | Self::Slit, 0) | (Self::Cat, -1) => {
                Some(Ink::Dark)
            }
            _ => None,
        }
    }

    /// Three or four across: a shape of its own, with one thing in it.
    fn middling(self, x: i32, y: i32, wide: i32, size: i32) -> Option<Ink> {
        let last = wide - 1;
        if !(0..=last).contains(&x) {
            return None;
        }
        // The pupil's column, nearer the other eye.
        let pupil = wide / 2;
        match self {
            Self::Ember => {
                let corner = (x == 0 || x == last) && (y == 0 || y == size - 1) && size > 3;
                let within = (0..size).contains(&y) && !corner;
                let lit = (x == pupil || size > 3 && x == pupil - 1) && (1..=size / 2).contains(&y);
                within.then_some(if lit { Ink::Lit } else { Ink::Dark })
            }
            Self::Cat | Self::Pale => {
                let four = size > 3;
                let corner = four && (x == 0 || x == last) && (y == size - 1 || y == 0) && wide > 3;
                let dark = if four { -1 } else { 0 };
                let white = self == Self::Pale;
                match y {
                    _ if y == dark || white && four && y == 0 => Some(Ink::Dark),
                    _ if y < dark || y >= size || corner => None,
                    // Two columns have no room for a pupil: only a white eye has a dark pixel in it.
                    _ if wide < 3 && white && x == last && y == size / 2 => Some(Ink::Dark),
                    _ if wide < 3 => Some(if white { Ink::Pale } else { Ink::Lit }),
                    _ if x == pupil && y < size - 1 && y > dark + i32::from(four) => {
                        Some(Ink::Dark)
                    }
                    _ if white && wide > 3 && x == pupil - 1 && y < size - 1 => Some(Ink::Lit),
                    _ if !four && y == size - 1 => Some(if white { Ink::Shade } else { Ink::Low }),
                    _ => Some(if white { Ink::Pale } else { Ink::Lit }),
                }
            }
            Self::Scowl => {
                // One row lower for every two columns to the middle.
                let brow = if wide < 3 { x } else { x / 2 };
                match y - brow {
                    0 => Some(Ink::Dark),
                    _ if y < brow || y >= size => None,
                    _ => Some(Ink::Lit),
                }
            }
            Self::Slit => {
                let cut = size / 2 - i32::from(x == 0) + i32::from(size > 3 && x == last);
                match y - cut {
                    -1 => Some(Ink::Dark),
                    0 => Some(Ink::Lit),
                    _ => None,
                }
            }
        }
    }

    /// Five and more: round, with all that belongs to an eye. From eight on it also has a rim all around, a ring in
    /// its iris and a larger light.
    fn big(self, x: i32, y: i32, wide: i32, size: i32) -> Option<Ink> {
        let great = size >= 8;
        let (u, v) = (part(x, wide), part(y, size));
        let within = |x: i32, y: i32| {
            let (u, v) = (part(x, wide), part(y, size));
            self.within(u, v)
        };
        if !within(x, y) {
            let below = within(x, y + 1);
            let beside = within(x - 1, y) || within(x + 1, y);
            let above = within(x, y - 1);
            let rim = below || beside || great && above;
            return rim.then_some(Ink::Dark);
        }
        let step = 2.0 / size as f32;
        let near = |a: f32, b: f32, r: f32| (u - a).hypot(v - b) < r;
        // Pixels of a light, counted so that it is as large as it should be and never cut.
        let light = |from: (f32, f32)| {
            let at = |v: f32, n: i32| ((v + 1.0) * 0.5 * n as f32) as i32;
            let (a, b) = (at(from.0, wide), at(from.1, size));
            let far = i32::from(size >= 12);
            (a..=a + far).contains(&x) && (b..=b + far).contains(&y)
        };
        let bottom = !within(x, y + 1);
        // A pupil in the very middle, whichever number of columns there is.
        let slit = if wide % 2 == 0 {
            2
        } else {
            1 + 2 * i32::from(wide >= 13)
        };
        let upright = (2 * x + 1 - wide).abs() < slit;
        Some(match self {
            Self::Ember => {
                if near(0.1, 0.05, 0.24_f32.max(step * 0.75)) {
                    Ink::Bright
                } else if near(0.1, 0.05, 0.46) {
                    Ink::Lit
                } else if great && near(0.1, 0.05, 0.62) {
                    Ink::Low
                } else {
                    Ink::Dark
                }
            }
            Self::Cat => {
                if upright && v.abs() < 0.74 {
                    Ink::Dark
                } else if light((-0.5, -0.5)) {
                    Ink::Bright
                } else if bottom || great && u.hypot(v) > 0.80 {
                    Ink::Low
                } else {
                    Ink::Lit
                }
            }
            Self::Pale => {
                if light((-0.2, -0.4)) {
                    Ink::Pale
                } else if near(0.15, 0.05, 0.28_f32.max(step * 0.6)) {
                    Ink::Dark
                } else if near(0.15, 0.05, 0.62) {
                    if great && !near(0.15, 0.05, 0.62 - step) {
                        Ink::Low
                    } else {
                        Ink::Lit
                    }
                } else if bottom || great && v > 0.55 {
                    Ink::Shade
                } else {
                    Ink::Pale
                }
            }
            Self::Scowl => {
                if great && upright && (0.05..0.6).contains(&v) {
                    Ink::Dark
                } else if light((-0.6, 0.0)) {
                    Ink::Bright
                } else if bottom {
                    Ink::Low
                } else {
                    Ink::Lit
                }
            }
            Self::Slit => {
                let off = (v - tilt(u)).abs();
                if off < 0.12 && u.abs() < 0.6 {
                    Ink::Bright
                } else {
                    Ink::Lit
                }
            }
        })
    }

    fn within(self, u: f32, v: f32) -> bool {
        let round = u * u + v * v <= 1.06;
        match self {
            Self::Ember | Self::Cat => round,
            Self::Pale => (u * u + v * v * 1.35) <= 1.06,
            Self::Scowl => round && v > -0.30 + 0.45 * u,
            Self::Slit => u.abs() < 1.0 && (v - tilt(u)).abs() < 0.34 * (1.0 - u * u * 0.8),
        }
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
