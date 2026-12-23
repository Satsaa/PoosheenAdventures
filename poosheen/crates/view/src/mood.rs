//! The light of an hour, mixed from the content's moods.

use crate::frame::{Light, Veil};
use crate::sky;
use content::mood::{Key, Over};
use content::{Mood, Ref, Set};

/// A mood read at an hour: what it says, and nothing where it says nothing.
#[derive(Clone, Copy)]
struct Said {
    numbers: [Option<f32>; 11],
    colors: [Option<[f32; 3]>; 3],
}

/// Darker than anybody waits for.
const NIGHT: f32 = 2.0;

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
    let shade = events.iter().fold(([0.0; 3], 0.0), |was, (m, s)| {
        let Some((color, much)) = moods[*m].shade.filter(|c| c.1 * s > was.1) else {
            return was;
        };
        (rgb(color), much * s)
    });
    let kindles = events.iter().map(|(m, s)| moods[*m].kindles * s);
    let veil = sky::strongest(moods, events, |m| m.veils.as_ref());
    let (from, up) = (n(FROM, 330.0).to_radians(), n(2, 50.0).to_radians());
    let light = Light {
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
        dusk: if over == Over::Sky {
            // A storm at night dims the lamps, but nobody puts them out for it. One by day makes people light them.
            let usual = covering(moods, over).and_then(|m| read(&moods[m], hour).numbers[6]);
            usual.unwrap_or(1.0).max(n(6, 1.0))
        } else {
            NIGHT
        },
        haze: n(7, 0.0),
        soak: n(8, 0.4),
        own: n(9, 0.0),
        deep: n(10, 0.0),
        open: true,
        wet: 0.0,
        white: 0.0,
        rain: 0.0,
        shade,
        kindles: kindles.fold(0.0, f32::max),
        veil: veil.map_or(Veil::NONE, |(v, s)| sky::veil(v, s)),
    };
    if over == Over::Sky {
        readable(light)
    } else {
        light
    }
}

/// How bright level ground under the open sky is at least, however dark an hour and whatever weather come together:
/// a night in which shapes can still be read.
const DARKEST: f32 = 0.36;

/// The brightness of the light that falls on level ground.
fn falls(l: &Light) -> f32 {
    let gray = |c: [f32; 3]| c[0] * 0.3 + c[1] * 0.59 + c[2] * 0.11;
    gray(l.sky) * l.sky_power + gray(l.sun) * l.sun_power * l.toward[2].max(0.0)
}

fn readable(mut light: Light) -> Light {
    let lacks = DARKEST - falls(&light);
    if lacks > 0.0 {
        let gray = light.sky[0] * 0.3 + light.sky[1] * 0.59 + light.sky[2] * 0.11;
        light.sky_power += lacks / gray.max(0.1);
    }
    light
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
        for over in [Over::Sky, Over::Under] {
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

    /// Whatever the weather: nobody burns oil at noon, all do at night, and not all houses light up at once.
    #[test]
    fn lamps_are_lit_by_the_hour() {
        use crate::frame::{dusk, is_lit};
        let c = Content::embedded().unwrap();
        let lit = |hour: f32, on: &[(Ref<Mood>, f32)]| {
            let now = light(&c.moods, Over::Sky, hour, on).dusk;
            (0..200).filter(|s| is_lit(dusk(*s), now)).count()
        };
        let events = c.moods.iter().filter(|m| m.2.over == Over::Event);
        for on in events.map(|m| vec![(m.0, 1.0)]).chain([Vec::new()]) {
            for night in [21.0, 23.0, 0.0, 2.0, 4.0] {
                assert_eq!(lit(night, &on), 200, "{on:?} at {night}");
            }
        }
        for day in [9.0, 11.0, 13.0, 15.0] {
            assert_eq!(lit(day, &[]), 0, "at {day}");
        }
        let half = (160..210).filter(|h| (20..180).contains(&lit(*h as f32 / 10.0, &[])));
        assert!(half.count() >= 5, "they are lit one after the other");
        assert_eq!(light(&c.moods, Over::Under, 13.0, &[]).dusk, NIGHT);
    }

    #[test]
    fn no_night_is_too_dark_to_read() {
        let c = Content::embedded().unwrap();
        let events: Vec<_> = c.moods.iter().filter(|m| m.2.over == Over::Event).collect();
        for hour in 0..24 {
            for (a, name, _) in &events {
                for (b, other, _) in &events {
                    let l = light(&c.moods, Over::Sky, hour as f32, &[(*a, 1.0), (*b, 0.6)]);
                    assert!(falls(&l) > DARKEST - 0.01, "{name} and {other} at {hour}");
                    // Bright enough by its hue alone would be a blinding sky.
                    assert!(
                        l.sky_power < 1.3,
                        "{name} and {other} at {hour}: {}",
                        l.sky_power
                    );
                }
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
