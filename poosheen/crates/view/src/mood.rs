//! The light of an hour, mixed from the content's moods.

use crate::frame::Light;
use content::mood::{Key, Over};
use content::{Mood, Ref, Set};

/// A mood read at an hour: what it says, and nothing where it says nothing.
#[derive(Clone, Copy)]
struct Said {
    numbers: [Option<f32>; 11],
    colors: [Option<[f32; 3]>; 3],
}

/// Where the direction is among [`Key::numbers`]: it turns the short way round.
const FROM: usize = 1;

fn rgb(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn turn(a: f32, b: f32, t: f32) -> f32 {
    let way = (b - a + 180.0).rem_euclid(360.0) - 180.0;
    (a + way * t).rem_euclid(360.0)
}

impl Said {
    fn of(k: &Key) -> Self {
        Self {
            numbers: k.numbers(),
            colors: k.colors().map(|c| c.map(rgb)),
        }
    }

    /// Toward `b` by `t`. Where only one of the two says something, that one is right.
    fn toward(self, b: Self, t: f32) -> Self {
        let both = |i: usize| match (self.numbers[i], b.numbers[i]) {
            (Some(x), Some(y)) if i == FROM => Some(turn(x, y, t)),
            (Some(x), Some(y)) => Some(mix(x, y, t)),
            (x, y) => x.or(y),
        };
        let color = |i: usize| match (self.colors[i], b.colors[i]) {
            (Some(x), Some(y)) => Some(std::array::from_fn(|k| mix(x[k], y[k], t))),
            (x, y) => x.or(y),
        };
        Self {
            numbers: std::array::from_fn(both),
            colors: std::array::from_fn(color),
        }
    }
}

fn read(mood: &Mood, hour: f32) -> Said {
    let hour = hour.rem_euclid(24.0);
    let after = mood.keys.iter().position(|k| k.at > hour);
    let n = mood.keys.len();
    let (a, b) = match after {
        Some(0) | None => (n - 1, 0),
        Some(i) => (i - 1, i),
    };
    let (a, b) = (&mood.keys[a], &mood.keys[b]);
    let gap = (b.at - a.at).rem_euclid(24.0);
    let t = if gap > 0.0 {
        (hour - a.at).rem_euclid(24.0) / gap
    } else {
        0.0
    };
    Said::of(a).toward(Said::of(b), t)
}

/// The mood that covers a sort of place. The first by name, should there be several.
pub fn covering(moods: &Set<Mood>, over: Over) -> Option<Ref<Mood>> {
    moods
        .iter()
        .find(|(_, _, m)| m.over == over)
        .map(|(r, ..)| r)
}

/// The light at an hour with events laid over it, each by its strength from 0 to 1.
pub fn light(moods: &Set<Mood>, over: Over, hour: f32, events: &[(Ref<Mood>, f32)]) -> Light {
    let mut said = covering(moods, over).map_or(
        Said {
            numbers: [None; 11],
            colors: [None; 3],
        },
        |m| read(&moods[m], hour),
    );
    for &(event, strength) in events {
        if strength > 0.0 {
            said = said.toward(read(&moods[event], hour), strength.min(1.0));
        }
    }
    let n = |i: usize, other: f32| said.numbers[i].unwrap_or(other);
    let c = |i: usize| said.colors[i].unwrap_or([1.0; 3]);
    let (from, up) = (n(FROM, 330.0).to_radians(), n(2, 50.0).to_radians());
    Light {
        sun: c(0),
        sun_power: n(0, 0.8),
        toward: [
            libm::sinf(from) * libm::cosf(up),
            -libm::cosf(from) * libm::cosf(up),
            libm::sinf(up),
        ],
        sky: c(1),
        sky_power: n(3, 0.5),
        rim: c(2),
        rim_power: n(4, 0.3),
        shift: n(5, 0.0),
        lamps: n(6, 1.0),
        haze: n(7, 0.0),
        soak: n(8, 0.4),
        own: n(9, 0.0),
        deep: n(10, 0.0),
        open: true,
        wet: 0.0,
        white: 0.0,
        rain: 0.0,
    }
}

/// A place's own light in the dark: caves say how dim they are.
pub fn dimmed(mut light: Light, dim: Option<f32>) -> Light {
    if let Some(d) = dim {
        light.open = false;
        // The mood describes a cave of middling dimness.
        let by = 0.25 + d.clamp(0.0, 1.0) * 1.5;
        light.sun_power *= by;
        light.sky_power *= by;
        light.rim_power *= by.min(1.0);
    }
    light
}

#[cfg(test)]
mod tests {
    use super::*;
    use content::Content;

    #[test]
    fn a_day_has_no_jumps() {
        let c = Content::embedded().unwrap();
        for over in [Over::Sky, Over::Under, Over::Home] {
            let mut last = light(&c.moods, over, 0.0, &[]);
            for i in 1..=24 * 600 {
                let l = light(&c.moods, over, i as f32 / 600.0, &[]);
                // How strongly each direction is lit, so that a sun that has set may move house unseen.
                for k in 0..3 {
                    let step = l.toward[k] * l.sun_power - last.toward[k] * last.sun_power;
                    assert!(step.abs() < 0.02, "hour {} {step}", i as f32 / 600.0);
                    assert!((l.sky[k] - last.sky[k]).abs() < 0.02);
                }
                assert!((l.sky_power - last.sky_power).abs() < 0.02);
                last = l;
            }
        }
    }

    #[test]
    fn an_event_changes_only_what_it_says_and_only_when_on() {
        let c = Content::embedded().unwrap();
        for (event, _, m) in c.moods.iter().filter(|m| m.2.over == Over::Event) {
            let plain = light(&c.moods, Over::Sky, 22.0, &[]);
            assert_eq!(plain, light(&c.moods, Over::Sky, 22.0, &[(event, 0.0)]));
            let on = light(&c.moods, Over::Sky, 22.0, &[(event, 1.0)]);
            assert_ne!(plain, on);
            if m.keys[0].sun.is_none() {
                assert_eq!(plain.sun, on.sun);
            }
        }
    }
}
