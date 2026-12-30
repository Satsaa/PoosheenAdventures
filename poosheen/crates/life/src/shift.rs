//! Changes of shape are a function of the placed individual and the world clock.
//! Both forms share the same path, quest identity and seed. No second spawn is needed.
use crate::{Circumstances, Species};
use content::{Content, Ref, creature::Shift};
use core_::{Grown, Rng};

pub fn rule<'a>(g: &Grown, content: &'a Content) -> Option<&'a Shift> {
    content.breeds[Ref::new(g.breed?)].shift.as_ref()
}

/// Grow only when the alternate appearance is requested by the renderer.
pub fn other(g: &Grown, content: &Content) -> Option<Grown> {
    let rule = rule(g, content)?;
    let c = Circumstances {
        rank: Species::of(g, content)?.rank,
        threat: g.threat,
        hour: Some(content::Hour::Night),
        ..Default::default()
    };
    Some(Species::of_breed(rule.into, &c, g.seed, content).grown(g.member))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Shape {
    Usual,
    Changing(f32),
    Other,
}

/// Each outing occupies part of its own interval. Midnight belongs to the
/// evening it follows, even when jumping backwards from tomorrow's sunrise.
pub fn at(rule: &Shift, seed: u64, hour: f64) -> Shape {
    let (a, b) = rule.hours;
    let start = f64::from(a);
    let elapsed = (hour - start).rem_euclid(24.0);
    let span = (f64::from(b) - start).rem_euclid(24.0);
    if elapsed >= span || rule.outings == 0 {
        return Shape::Usual;
    }
    let night = ((hour - start) / 24.).floor() as i64;
    let mut rng = Rng::new(seed).fork("change of shape").nth(night as u64);
    if !rng.chance(f64::from(rule.chance)) {
        return Shape::Usual;
    }
    let count = 1 + rng.below(usize::from(rule.outings));
    let width = span / count as f64;
    let mut interval = rng.nth((elapsed / width).floor() as u64);
    let before = width * (0.03 + interval.unit() * 0.15);
    let after = width * (0.04 + interval.unit() * 0.16);
    let time = elapsed.rem_euclid(width);
    let inside = (time - before).min(width - time - after);
    // A few in-world minutes of rolling smoke. Both boundaries use the
    // same drawings, played in opposing directions.
    let mist = 0.08_f64.min(width * 0.09);
    if inside < 0.0 {
        Shape::Usual
    } else if inside < mist {
        Shape::Changing((inside / mist) as f32)
    } else {
        Shape::Other
    }
}
