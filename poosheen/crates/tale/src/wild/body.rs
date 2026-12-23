//! What has to be known of a creature to have it live: its clips, how it gets about, what it can do to others.

use content::Content;
use content::creature::{Moves, Strikes, Temper};
use content::formula::Word;
use life::Creature;
use std::collections::BTreeMap;
use std::sync::Arc;

pub struct Body {
    /// Seconds, and whether it plays once.
    clips: BTreeMap<String, (f32, bool)>,
    pub rooted: bool,
    /// For those that go by leaps: which share of a round is behind them after each drawing.
    pub leaps: Option<Vec<f32>>,
    /// Tiles and seconds of a round of its walk.
    pub stride: f32,
    pub round: f32,
    pub girth: f32,
    pub tall: f32,
    pub blows: Vec<Blow>,
    /// One at least. The first is how it is met.
    pub phases: Vec<Phase>,
    /// See [`content::habit::Habit::fit`].
    pub words: [&'static str; 2],
}

pub struct Blow {
    /// The end of the names of its clips.
    end: String,
    /// Of its three parts.
    pub seconds: [f32; 3],
    /// How far it carries who does it, and how fast at most.
    pub leaps: f32,
    pub shot: Option<Shot>,
    /// Tiles at which it lands.
    pub reach: f32,
}

#[derive(Clone, Copy)]
pub struct Shot {
    pub number: usize,
    pub far: f32,
    pub count: u8,
    pub angle: f32,
    pub speed: f32,
    pub lobbed: bool,
}

pub struct Phase {
    form: Option<String>,
    pub speed: f32,
    /// Those that belong to it, by number.
    pub blows: Vec<usize>,
}

impl Blow {
    pub fn clips(&self) -> [String; 3] {
        ["windup", "attack", "recover"].map(|w| format!("{w}{}", self.end))
    }

    pub fn long(&self) -> f32 {
        self.seconds.iter().sum()
    }
}

impl Body {
    pub fn new(c: &Creature, content: &Content) -> Self {
        let clips = &c.model.clips;
        let clips: BTreeMap<_, _> = clips
            .iter()
            .map(|(name, c)| (name.clone(), (c.seconds, c.once)))
            .collect();
        let blows: Vec<Blow> = c
            .strikes
            .iter()
            .enumerate()
            .map(|(number, s)| {
                let long = |clip: &String| clips.get(clip).map_or(0.3, |c| c.0);
                let mut seconds = [long(&s.windup), long(&s.clip), long(&s.recover)];
                let (mut leaps, mut shot, mut reach) = (0.0, None, 1.0);
                match s.hits {
                    Strikes::Reach { far, .. } | Strikes::Grab { far } => reach = far,
                    Strikes::Ring { far } => reach = far,
                    Strikes::Lunge { far } => (leaps, reach) = (far, far),
                    Strikes::Charge { far, speed } => {
                        (leaps, reach) = (far, far);
                        seconds[1] = seconds[1].max(far / speed.max(0.5));
                    }
                    Strikes::Shot {
                        far,
                        count,
                        angle,
                        speed,
                        lobbed,
                    } => {
                        reach = far * 0.6;
                        shot = s.shot.is_some().then_some(Shot {
                            number: number + 1,
                            far,
                            count,
                            angle,
                            speed,
                            lobbed,
                        });
                    }
                    Strikes::Surface { .. } | Strikes::Call { .. } => {}
                }
                Blow {
                    end: s.clip.trim_start_matches("attack").to_owned(),
                    seconds,
                    leaps,
                    shot,
                    reach,
                }
            })
            .collect();
        let every: Vec<usize> = (0..blows.len()).collect();
        let mut phases = vec![Phase {
            form: None,
            speed: 1.0,
            blows: every.clone(),
        }];
        if let Some(stage) = &c.stage {
            phases = stage
                .phases
                .iter()
                .zip(&stage.forms)
                .map(|(p, form)| {
                    let wanted = |i: &usize| {
                        let of = c.strikes[*i].of;
                        let name = Word::key(content.attacks.name(of));
                        p.attacks.iter().any(|w| w.key == name)
                    };
                    let mut blows: Vec<usize> = every.iter().copied().filter(wanted).collect();
                    if blows.is_empty() {
                        blows.clone_from(&every);
                    }
                    Phase {
                        form: form.clone(),
                        speed: p.speed.max(0.2),
                        blows,
                    }
                })
                .collect();
        }
        let going = &c.going;
        let mut done = 0.0;
        let leaps: Vec<f32> = going
            .pace
            .iter()
            .map(|p| {
                done += p;
                done
            })
            .collect();
        let round = clips.get("walk").map_or(1.0, |c| c.0).max(0.05);
        Self {
            rooted: going.moves == Moves::Rooted || going.stride < 0.05,
            leaps: (going.moves == Moves::Hops && !leaps.is_empty()).then_some(leaps),
            stride: going.stride.max(0.05),
            round,
            girth: c.girth,
            tall: c.tall,
            blows,
            phases,
            words: [
                match c.going.moves {
                    Moves::Walks => "walks",
                    Moves::Hops => "hops",
                    Moves::Slithers => "slithers",
                    Moves::Flies => "flies",
                    Moves::Floats => "floats",
                    Moves::Swims => "swims",
                    Moves::Burrows => "burrows",
                    Moves::Rooted => "rooted",
                },
                temper(c.temper),
            ],
            clips,
        }
    }

    /// Tiles a second at its usual pace.
    pub fn speed(&self) -> f32 {
        self.stride / self.round
    }

    /// The first of some clips that it has: name, seconds, whether it plays once.
    pub fn first(&self, of: &[String]) -> (&str, f32, bool) {
        let known = |name: &String| {
            let (name, c) = self.clips.get_key_value(name)?;
            Some((name.as_str(), c.0, c.1))
        };
        of.iter()
            .find_map(known)
            .or_else(|| known(&"idle".to_owned()))
            .unwrap_or(("idle", 1.0, false))
    }

    /// A clip as it is called in a phase.
    pub fn called(&self, clip: &str, phase: usize) -> Arc<str> {
        match self.phases.get(phase).and_then(|p| p.form.as_ref()) {
            Some(form) => format!("{clip}@{form}").into(),
            None => clip.into(),
        }
    }
}

pub const fn temper(t: Temper) -> &'static str {
    match t {
        Temper::Timid => "timid",
        Temper::Calm => "calm",
        Temper::Curious => "curious",
        Temper::Watchful => "watchful",
        Temper::Lurking => "lurking",
        Temper::Fierce => "fierce",
    }
}
