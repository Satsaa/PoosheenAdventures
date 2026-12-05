//! What the generator is doing right now, for whoever shows it (the page's progress bar and status
//! text). The stages are data ([`STAGES`]: id, plain words, rough share of the time); the generator
//! reports them through a [`Progress`] handle carried in its context, which does nothing unless a
//! [`Sink`] was given. A sink only listens: it takes no part in the world, so a world generated
//! with one is byte for byte the world generated without.

use std::rc::Rc;

/// One stage of a generation: its id, what to call it in plain words, and roughly what share of
/// the whole time it takes (any unit: only the proportions count).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub id: StageId,
    pub text: &'static str,
    pub weight: f64,
}

/// The stages, in the order they run. The first [`ONCE`] are done once for a seed; the generator's
/// others run again on every attempt; the last ones (from [`GENERATED`]) are not the generator's but
/// what follows a finished world on a page: whoever does them reports them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StageId {
    Land,
    Cliffs,
    Water,
    Regions,
    Plan,
    Places,
    Walls,
    Features,
    Paths,
    Scenery,
    Interiors,
    Zones,
    Rivers,
    Settle,
    Routes,
    Check,
    Pack,
    Draw,
}

/// Every stage, indexed by `StageId as usize`. Weights: milliseconds of one pass on a 579x382 world
/// (seed `1pk9tes`, native build, rounded; see the `stage_times_on_a_big_map` test), so the bar
/// moves about evenly with time on a big map.
pub const STAGES: [Stage; 18] = [
    Stage { id: StageId::Land, text: "Shaping the land", weight: 340.0 },
    Stage { id: StageId::Cliffs, text: "Cutting cliffs and slopes", weight: 440.0 },
    Stage { id: StageId::Water, text: "Carving rivers and lakes", weight: 90.0 },
    Stage { id: StageId::Regions, text: "Dividing regions", weight: 250.0 },
    Stage { id: StageId::Plan, text: "Planning the adventure", weight: 10.0 },
    Stage { id: StageId::Places, text: "Placing towns, castles and dungeons", weight: 290.0 },
    Stage { id: StageId::Walls, text: "Raising walls and opening passes", weight: 125.0 },
    Stage { id: StageId::Features, text: "Building houses, doors and treasure", weight: 1660.0 },
    Stage { id: StageId::Paths, text: "Laying paths", weight: 35.0 },
    Stage { id: StageId::Scenery, text: "Growing forests and scenery", weight: 640.0 },
    Stage { id: StageId::Interiors, text: "Building dungeons and interiors", weight: 45.0 },
    Stage { id: StageId::Zones, text: "Marking out the zones", weight: 10.0 },
    Stage { id: StageId::Rivers, text: "Filling rivers and seas", weight: 370.0 },
    Stage { id: StageId::Settle, text: "Settling every tile", weight: 95.0 },
    Stage { id: StageId::Routes, text: "Walking every route", weight: 15.0 },
    Stage { id: StageId::Check, text: "Checking the world can be finished", weight: 470.0 },
    Stage { id: StageId::Pack, text: "Packing the world", weight: 500.0 },
    Stage { id: StageId::Draw, text: "Drawing the map", weight: 300.0 },
];

/// how many of the stages are done once for a seed, before the first attempt
pub const ONCE: usize = 4;
/// how many of the stages are the generator's own (the rest follow a finished world)
pub const GENERATED: usize = 16;

impl StageId {
    pub fn def(self) -> &'static Stage {
        &STAGES[self as usize]
    }
}

/// What a sink is told.
#[derive(Clone, Debug, PartialEq)]
pub enum Event<'a> {
    /// A stage begins, or moves on to part `i` of `n` (1-based) when it has parts.
    Stage { stage: StageId, part: Option<(u32, u32)> },
    /// Attempt `n` of at most `of` begins (1-based). After the first: why the one before was thrown away.
    Attempt { n: u32, of: u32, reason: Option<&'a str> },
    /// Within an attempt, the things on the map are laid out afresh (`n` of `of`, 1-based, from the
    /// second), and why the layout before was not kept.
    Layout { n: u32, of: u32, reason: Option<&'a str> },
}

pub trait Sink {
    fn report(&self, e: &Event);
}

/// The handle the generator reports through. The default reports to nobody.
#[derive(Clone, Default)]
pub struct Progress(Option<Rc<dyn Sink>>);

impl std::fmt::Debug for Progress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_some() { "Progress(sink)" } else { "Progress(none)" })
    }
}

impl Progress {
    pub fn to(sink: Rc<dyn Sink>) -> Self {
        Self(Some(sink))
    }
    pub fn report(&self, e: &Event) {
        if let Some(s) = &self.0 {
            s.report(e);
        }
    }
    pub fn stage(&self, stage: StageId) {
        self.report(&Event::Stage { stage, part: None });
    }
    /// part `i` of `n` (0-based `i`, as loops count) of a stage
    pub fn part(&self, stage: StageId, i: usize, n: usize) {
        self.report(&Event::Stage { stage, part: Some((i as u32 + 1, n as u32)) });
    }
}

/// Where a generation stands: the events so far, folded. The page keeps one and shows its
/// [`text`](Report::text) and [`fraction`](Report::fraction).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub stage: Option<StageId>,
    pub part: Option<(u32, u32)>,
    pub attempt: u32,
    pub attempts: u32,
    pub layout: u32,
    pub layouts: u32,
    /// why the attempt (or the layout) before this one was thrown away
    pub reason: Option<String>,
}

impl Report {
    pub fn apply(&mut self, e: &Event) {
        match e {
            Event::Stage { stage, part } => {
                self.stage = Some(*stage);
                self.part = *part;
            }
            Event::Attempt { n, of, reason } => {
                (self.attempt, self.attempts, self.layout, self.layouts) = (*n, *of, 1, 1);
                self.reason = reason.map(str::to_string);
                (self.stage, self.part) = (None, None);
            }
            Event::Layout { n, of, reason } => {
                (self.layout, self.layouts) = (*n, *of);
                self.reason = reason.map(str::to_string);
                (self.stage, self.part) = (None, None);
            }
        }
    }

    /// The stage in plain words, with its part: "Building dungeons and interiors (4 of 10)".
    pub fn stage_text(&self) -> String {
        match (self.stage, self.part) {
            (Some(s), Some((i, n))) => format!("{} ({i} of {n})", s.def().text),
            (Some(s), None) => s.def().text.to_string(),
            (None, _) => "Starting".to_string(),
        }
    }

    /// Which try this is, once it is not the first, and why the one before was thrown away:
    /// "attempt 2: no room for the castle", "attempt 1, placing everything again (2 of 3): no room for a pier".
    pub fn attempt_text(&self) -> Option<String> {
        if self.attempt <= 1 && self.layout <= 1 {
            return None;
        }
        let layout = if self.layout > 1 { format!(", placing everything again ({} of {})", self.layout, self.layouts) } else { String::new() };
        let reason = self.reason.as_ref().map_or_else(String::new, |r| format!(": {r}"));
        Some(format!("attempt {}{layout}{reason}", self.attempt))
    }

    /// How far the current attempt is, 0 to 1, by the stages' weights (and the part within a stage).
    pub fn fraction(&self) -> f64 {
        // (from 0.0: an empty sum of floats is -0.0)
        let sum = |stages: &[Stage]| stages.iter().fold(0.0, |a, s| a + s.weight);
        let total = sum(&STAGES);
        let Some(stage) = self.stage else {
            // between attempts: what is done once stays done
            let once = if self.attempt > 0 { ONCE } else { 0 };
            return sum(&STAGES[..once]) / total;
        };
        let before = sum(&STAGES[..stage as usize]);
        let within = self.part.map_or(0.0, |(i, n)| f64::from(i.saturating_sub(1)) / f64::from(n.max(1)));
        (before + stage.def().weight * within) / total
    }
}

/// An event as one line of text, to post from a worker ([`from_wire`] reads it back).
pub fn to_wire(e: &Event) -> String {
    match e {
        Event::Stage { stage, part } => {
            let (i, n) = part.unwrap_or((0, 0));
            format!("s\t{}\t{i}\t{n}", *stage as usize)
        }
        Event::Attempt { n, of, reason } => format!("a\t{n}\t{of}\t{}", reason.unwrap_or("")),
        Event::Layout { n, of, reason } => format!("l\t{n}\t{of}\t{}", reason.unwrap_or("")),
    }
}

/// `f` with the event a line of [`to_wire`] stands for (nothing for a line that is none).
pub fn from_wire(line: &str, f: impl FnOnce(&Event)) {
    let mut p = line.splitn(4, '\t');
    let kind = p.next().unwrap_or("");
    let mut num = || p.next().and_then(|x| x.parse::<u32>().ok());
    match kind {
        "s" => {
            let (Some(s), Some(i), Some(n)) = (num(), num(), num()) else { return };
            let Some(stage) = STAGES.get(s as usize) else { return };
            f(&Event::Stage { stage: stage.id, part: (n > 0).then_some((i, n)) });
        }
        "a" => {
            let (Some(n), Some(of)) = (num(), num()) else { return };
            let reason = p.next().filter(|r| !r.is_empty());
            f(&Event::Attempt { n, of, reason });
        }
        "l" => {
            let (Some(n), Some(of)) = (num(), num()) else { return };
            let reason = p.next().filter(|r| !r.is_empty());
            f(&Event::Layout { n, of, reason });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_is_indexed_by_stage() {
        for (i, s) in STAGES.iter().enumerate() {
            assert_eq!(s.id as usize, i, "{:?}", s.id);
            assert!(s.weight > 0.0 && !s.text.is_empty());
        }
    }

    #[test]
    fn events_survive_the_wire() {
        let events = [
            Event::Stage { stage: StageId::Interiors, part: Some((4, 10)) },
            Event::Stage { stage: StageId::Check, part: None },
            Event::Attempt { n: 1, of: 6, reason: None },
            Event::Attempt { n: 2, of: 6, reason: Some("no room for\tthe castle") },
            Event::Layout { n: 2, of: 3, reason: Some("no room for a pier") },
            Event::Layout { n: 3, of: 3, reason: None },
        ];
        for e in &events {
            let mut back = None;
            from_wire(&to_wire(e), |x| back = Some(format!("{x:?}")));
            assert_eq!(back, Some(format!("{e:?}")));
        }
    }

    #[test]
    fn the_fraction_rises_through_an_attempt() {
        let mut r = Report::default();
        r.apply(&Event::Attempt { n: 1, of: 3, reason: None });
        let mut last = -1.0;
        for s in &STAGES {
            for part in [None, Some((1, 2)), Some((2, 2))] {
                r.apply(&Event::Stage { stage: s.id, part });
                let f = r.fraction();
                assert!(f >= last && (0.0..1.0).contains(&f), "{:?} {part:?}: {f} after {last}", s.id);
                last = f;
            }
        }
        r.apply(&Event::Attempt { n: 2, of: 3, reason: Some("too cramped") });
        assert!(r.fraction() < last);
        assert_eq!(r.attempt_text().as_deref(), Some("attempt 2: too cramped"));
    }
}
