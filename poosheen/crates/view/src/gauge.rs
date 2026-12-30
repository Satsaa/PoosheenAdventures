//! Finds out in the open window what each graphics setting costs, for devices where nobody can run `view bench`. What is
//! tried stands in for what was chosen and never takes its place, so there is nothing to put back afterwards.

use crate::render::{Pass, Times};
use crate::settings::{ALL, Graphics, Level, What};
use crate::viewer::Took;
use serde::Serialize;
use std::fmt::Write as _;
use std::time::Duration;

/// Seconds and pictures that a change has to settle, and those that are measured then.
const SETTLE: (f64, usize) = (0.35, 4);
const TAKE: (f64, usize) = (0.85, 5);
/// After so many trials comes what holds now once more, as cards and their clocks change with time.
const AGAIN: usize = 4;
const NOW: &str = "now";
/// Seconds after which pictures that are still being made are waited for no longer.
const PATIENCE: f64 = 3.0;

/// All that a picture depends on besides the settings: area, seed, middle, zoom, window and hour.
pub type Spot = (usize, u64, (f64, f64), usize, (u32, u32), f32);

/// What was heard while one choice held.
#[derive(Default)]
struct Step {
    /// Milliseconds between two pictures.
    gaps: Vec<f64>,
    took: Vec<Took>,
    /// Fewer than pictures, as the card answers late.
    card: Vec<Times>,
}

struct Run {
    trials: Vec<(String, Graphics)>,
    /// Of the trials that are over.
    steps: Vec<Step>,
    now: Step,
    settled: bool,
    /// Seconds and pictures since it last settled or began to.
    since: (f64, usize),
    page: String,
    spot: Spot,
    moved: bool,
}

/// How it stands, for a page.
#[derive(Serialize)]
pub struct Told<'a> {
    /// What is tried, its number, and how many there are.
    pub step: Option<(&'a str, usize, usize)>,
    pub found: Option<&'a str>,
    /// Milliseconds between two pictures, on the card if it says so, and on this side of it.
    pub live: Option<(f64, Option<f64>, f64)>,
}

#[derive(Default)]
pub struct Gauge {
    /// Somebody wants to see all the time how long pictures take.
    pub live: bool,
    run: Option<Run>,
    /// What came of it, as text to send to somebody.
    pub found: Option<String>,
    /// Smoothed, as in [`Told`].
    pace: (f64, Option<f64>, f64),
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

/// What is tried one after the other, with what holds now before, between and after.
fn trials(now: &Graphics) -> Vec<(String, Graphics)> {
    // The screen holds pictures back enough.
    let free = |mut g: Graphics| {
        g.set(What::Rate, usize::MAX);
        g
    };
    let now = free(now.clone());
    let mut all = Vec::new();
    // Other pixels would all have to be made first, and what is shown in place of the picture is none.
    let left_out = |w| {
        matches!(
            w,
            What::Rate | What::Debug | What::Density | What::RigRotation | What::RigPixels
        )
    };
    for s in ALL.iter().filter(|s| !left_out(s.what) && now.on(s.what)) {
        let mut g = now.clone();
        g.set(s.what, 0);
        all.push((format!("{}={}", s.id, s.choices[0].name), g));
    }
    // Of these more than one step tells something: how much each drawing takes.
    for step in ["half", "2x"].into_iter().filter(|_| now.on(What::Motion)) {
        let mut g = now.clone();
        let text = format!("{}={step}", What::Motion.setting().id);
        if g.say(&text).is_ok() {
            all.push((text, g));
        }
    }
    // What no setting saves, and what one kind of shadow adds to that.
    let mut least = now.clone();
    for s in ALL.iter().filter(|s| !left_out(s.what)) {
        least.set(s.what, 0);
    }
    for (name, kept) in [("shadows", What::Sun), ("lamps", What::Lamps)] {
        if now.on(kept) {
            let mut g = least.clone();
            g.set(kept, now.at(kept));
            all.push((format!("all off but {name}"), g));
        }
    }
    all.push(("all off".to_owned(), least));
    for l in Level::ALL {
        let mut g = now.clone();
        // It comes from the list of those there are.
        let _ = g.choose(l.name());
        all.push((format!("preset {}", l.name()), free(g)));
    }
    let mut out = Vec::new();
    for some in all.chunks(AGAIN) {
        out.push((NOW.to_owned(), now.clone()));
        out.extend_from_slice(some);
    }
    out.push((NOW.to_owned(), now));
    out
}

impl Gauge {
    pub const fn busy(&self) -> bool {
        self.run.is_some()
    }

    /// Whether anybody wants to know how long pictures take.
    pub const fn wants(&self) -> bool {
        self.live || self.busy()
    }

    /// `page` is what the host has to say of itself.
    pub fn begin(&mut self, now: &Graphics, page: &str, spot: Spot) {
        self.found = None;
        self.run = Some(Run {
            trials: trials(now),
            steps: Vec::new(),
            now: Step::default(),
            settled: false,
            since: (0.0, 0),
            page: page.to_owned(),
            spot,
            moved: false,
        });
    }

    pub fn stop(&mut self) {
        self.run = None;
    }

    /// What to draw by in place of what was chosen.
    pub fn trial(&self) -> Option<&Graphics> {
        let run = self.run.as_ref()?;
        run.trials.get(run.steps.len()).map(|t| &t.1)
    }

    pub fn told(&self) -> Told<'_> {
        let step = self.run.as_ref().and_then(|r| {
            let at = r.steps.len();
            Some((r.trials.get(at)?.0.as_str(), at + 1, r.trials.len()))
        });
        Told {
            step,
            found: self.found.as_deref(),
            live: self.live.then_some(self.pace),
        }
    }

    pub fn smooth(&mut self, seconds: f64, took: &Took, card: Option<Times>) {
        let near = |to: &mut f64, v: f64| *to += (v - *to) * 0.1;
        near(&mut self.pace.0, seconds * 1e3);
        near(&mut self.pace.2, ms(took.cpu));
        if let Some(t) = card {
            near(self.pace.1.get_or_insert(ms(t.whole)), ms(t.whole));
        }
    }

    /// Hears of a picture. Whether it was the last one: then [`Gauge::end`] wants to be told of the rest.
    pub fn hear(&mut self, seconds: f64, took: &Took, card: Option<Times>, spot: Spot) -> bool {
        let Some(run) = &mut self.run else {
            return false;
        };
        run.moved |= run.spot != spot;
        run.since = (run.since.0 + seconds, run.since.1 + 1);
        let over = |least: (f64, usize)| run.since.0 >= least.0 && run.since.1 >= least.1;
        if !run.settled {
            let waits = took.stats.waiting > 0 && run.since.0 < PATIENCE;
            if over(SETTLE) && !waits {
                run.settled = true;
                run.since = (0.0, 0);
            }
            return false;
        }
        run.now.gaps.push(seconds * 1e3);
        run.now.took.push(*took);
        run.now.card.extend(card);
        if !over(TAKE) {
            return false;
        }
        run.steps.push(std::mem::take(&mut run.now));
        run.settled = false;
        run.since = (0.0, 0);
        run.steps.len() == run.trials.len()
    }

    /// Writes down what was found, below what there is to say of the window: names and what they mean.
    pub fn end(&mut self, about: &[(&str, String)]) {
        self.found = self.run.take().map(|run| run.write(about));
    }
}

/// The mean without the quarter that is least by `by` and the one that is most, so that a few hiccups count for nothing.
/// Not what lies in the middle: browsers round times to a tenth of a millisecond, and only a mean sees between those
/// steps.
fn mean<T: Copy>(all: &[T], by: impl Fn(T) -> f64, of: impl Fn(T) -> f64) -> Option<f64> {
    let mut all = all.to_vec();
    all.sort_unstable_by(|a, b| by(*a).total_cmp(&by(*b)));
    let cut = all.len() / 4;
    let all = &all[cut..all.len() - cut];
    (!all.is_empty()).then(|| all.iter().map(|v| of(*v)).sum::<f64>() / all.len() as f64)
}

/// The least value that so many hundredths are not above.
fn among(all: &[f64], hundredths: usize) -> Option<f64> {
    let mut all = all.to_vec();
    all.sort_unstable_by(f64::total_cmp);
    all.get(all.len() * hundredths / 100).copied()
}

impl Step {
    fn card(&self, of: impl Fn(Times) -> Duration) -> Option<f64> {
        mean(&self.card, |t| ms(t.whole), |t| ms(of(t)))
    }

    fn cpu(&self, of: impl Fn(Took) -> Duration) -> Option<f64> {
        mean(&self.took, |t| ms(t.cpu), |t| ms(of(t)))
    }

    /// What it is compared by.
    fn main(&self, timed: bool) -> Option<f64> {
        if timed {
            self.card(|t| t.whole)
        } else {
            among(&self.gaps, 50)
        }
    }
}

impl Run {
    /// What holds now, by the trials it was measured at.
    fn nows(&self, timed: bool) -> Vec<(usize, f64)> {
        let all = self.trials.iter().zip(&self.steps).enumerate();
        all.filter(|(_, ((name, _), _))| name == NOW)
            .filter_map(|(i, (_, s))| Some((i, s.main(timed)?)))
            .collect()
    }

    fn write(&self, about: &[(&str, String)]) -> String {
        let timed = self.steps.iter().any(|s| !s.card.is_empty());
        let mut out = String::from("What the graphics settings cost here\n");
        let mut line = |name: &str, says: &str| _ = writeln!(out, "{name:<10} {says}");
        line("page", &self.page);
        for (name, says) in about {
            line(name, says);
        }
        if let Some(s) = self.steps.first().and_then(|s| s.took.last()) {
            let s = s.stats;
            line(
                "in view",
                &format!(
                    "{} pixels lit, {} pieces in {} chunks, {} sprites, {} mirrored, {} lamps, {} dots, {} atlas pages",
                    s.pixels, s.pieces, s.chunks, s.sprites, s.mirrored, s.lamps, s.dots, s.pages
                ),
            );
        }
        line(
            "tried",
            "each setting by itself at its cheapest, then the presets, as many pictures a second as the screen takes; \
             density is left out",
        );
        line(
            "times",
            "milliseconds; cpu is all this side does for a picture, of which scene and render are parts, and most the \
             longest of all",
        );
        line(
            "",
            "ground, shadow and submit are parts of render; wait is for the window to give and take a picture, and not \
             in cpu",
        );
        line(
            "",
            if timed {
                "gpu is from the first pass to the last; +- and % compare it to what holds now, as measured before and \
                 after"
            } else {
                "THE CARD GIVES NO TIMES HERE, so there is only the time between pictures (frame), which the screen \
                 rounds up to its own beat; +- and % compare that"
            },
        );
        let nows = self.nows(timed);
        if !nows.is_empty() {
            let all: Vec<_> = nows.iter().map(|n| format!("{:.1}", n.1)).collect();
            line(
                "now",
                &format!(
                    "{}, one after the other: less than they differ by is noise",
                    all.join(" ")
                ),
            );
        }
        if self.moved {
            line(
                "",
                "THE VIEW CHANGED MEANWHILE, so not all lines are of the same picture",
            );
        }
        out.push('\n');
        out + &self.table(timed)
    }

    fn table(&self, timed: bool) -> String {
        let names = Pass::ALL.map(|p| format!("{p:?}").to_lowercase());
        let mut head = vec!["", "+-", "%"];
        if timed {
            head.insert(1, "gpu");
            head.extend(names.iter().map(String::as_str));
        }
        head.extend([
            "cpu", "most", "scene", "render", "ground", "shadow", "submit",
        ]);
        head.extend(["wait", "frame", "95%", "frames"]);
        head.extend(["sprites", "lamps", "dots", "shadow-px", "pictures-mb"].map(|n| n));
        let mut rows = vec![head.into_iter().map(str::to_owned).collect::<Vec<_>>()];
        let number = |v: Option<f64>| v.map_or("-".into(), |v| format!("{v:.2}"));
        let nows = self.nows(timed);
        // As it would have been at a trial, from the ones before and after it.
        let beside = |i: usize| {
            let before = nows.iter().rfind(|n| n.0 < i)?;
            let after = nows.iter().find(|n| n.0 > i).unwrap_or(before);
            let part = (i - before.0) as f64 / (after.0 - before.0).max(1) as f64;
            Some(before.1 + (after.1 - before.1) * part)
        };
        let last = self.steps.len().saturating_sub(1);
        for (i, ((name, _), s)) in self.trials.iter().zip(&self.steps).enumerate() {
            let again = name == NOW;
            if again && i > 0 && i < last {
                continue;
            }
            let main = s.main(timed);
            let mut row = vec![name.clone()];
            if timed {
                row.push(number(main));
            }
            let both = beside(i).zip(main).filter(|(f, _)| !again && *f > 0.0);
            row.extend(both.map_or([String::new(), String::new()], |(f, m)| {
                [
                    format!("{:+.2}", m - f),
                    format!("{:+.0}", 100.0 * (m / f - 1.0)),
                ]
            }));
            if timed {
                row.extend(Pass::ALL.map(|p| number(s.card(|t| t.passes[p as usize]))));
            }
            row.push(number(s.cpu(|t| t.cpu)));
            let most = s.took.iter().map(|t| t.cpu).max();
            row.push(number(most.map(ms)));
            let parts: [fn(Took) -> Duration; 5] = [
                |t| t.stage,
                |t| t.stats.cpu,
                |t| t.stats.ground,
                |t| t.stats.shadows,
                |t| t.stats.submit,
            ];
            row.extend(parts.map(|of| number(s.cpu(of))));
            row.push(number(mean(&s.took, |t| ms(t.wait), |t| ms(t.wait))));
            row.extend([50, 95].map(|n| number(among(&s.gaps, n))));
            row.push(s.gaps.len().to_string());
            let last = s.took.last().map(|t| t.stats).unwrap_or_default();
            row.extend([last.sprites, last.lamps, last.dots].map(|n| n.to_string()));
            let anew = |t: Took| f64::from(t.stats.anew);
            row.push(mean(&s.took, anew, anew).map_or("-".into(), |n| format!("{n:.0}")));
            row.push(format!("{:.0}", last.filled[0] as f64 / f64::from(1 << 20)));
            rows.push(row);
        }
        let wide: Vec<usize> = (0..rows[0].len())
            .map(|i| rows.iter().map(|r| r[i].len()).max().unwrap_or(0))
            .collect();
        let mut out = String::new();
        for r in rows {
            let _ = write!(out, "{:<w$}", r[0], w = wide[0]);
            for (cell, w) in r.iter().zip(&wide).skip(1) {
                let _ = write!(out, "  {cell:>w$}");
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPOT: Spot = (0, 7, (1.0, 2.0), 9, (640, 400), 12.0);

    /// Measures all there is on a card that needs a millisecond for each setting that is on.
    fn measured(now: &Graphics, timed: bool, spot: impl Fn(usize) -> Spot) -> String {
        let mut g = Gauge::default();
        g.begin(now, "a test", SPOT);
        for n in 0..10_000 {
            let on = g.trial().expect("one");
            let on = ALL.iter().filter(|s| on.on(s.what)).count() as u64;
            let mut took = Took::default();
            // Pictures that are still being made are waited for, but not for ever.
            took.stats.waiting = usize::from(n % 100 < 40);
            let times = Times {
                passes: [Duration::from_micros(125 * on); Pass::ALL.len()],
                whole: Duration::from_millis(on),
            };
            // An answer comes with every other picture.
            let card = (timed && n % 2 == 0).then_some(times);
            if g.hear(1.0 / 60.0, &took, card, spot(n)) {
                g.end(&[("card", "none".into())]);
                assert!(!g.wants() && g.trial().is_none());
                return g.found.expect("a text");
            }
        }
        panic!("it never ends");
    }

    #[test]
    fn each_setting_is_tried_by_itself() {
        let mut now = Graphics::default();
        now.set(What::Lamps, 0);
        let all = trials(&now);
        assert_eq!(all[0].1, all[all.len() - 1].1);
        let named = |n: &str| all.iter().find(|t| t.0 == n).map(|t| &t.1);
        let (least, sun) = (named("all off"), named("all off but shadows"));
        let (least, sun) = (least.expect("a trial"), sun.expect("a trial"));
        assert!(named("all off but lamps").is_none());
        for s in ALL
            .iter()
            .filter(|s| all[0].1.at(s.what) != least.at(s.what))
        {
            assert_eq!(least.at(s.what), 0, "{}", s.id);
            assert_eq!(sun.on(s.what), s.what == What::Sun, "{}", s.id);
        }
        for s in ALL.iter().filter(|s| s.what != What::Rate) {
            let tried: Vec<_> = all
                .iter()
                .filter(|t| t.0.split_once('=').is_some_and(|n| n.0 == s.id))
                .collect();
            let there = now.on(s.what) && !matches!(s.what, What::Debug | What::Density);
            let more = if s.what == What::Motion { 2 } else { 0 };
            assert_eq!(tried.len(), usize::from(there) * (1 + more), "{}", s.id);
            for o in ALL.iter().filter(|_| there) {
                let should = if o.what == s.what {
                    0
                } else {
                    all[0].1.at(o.what)
                };
                assert_eq!(tried[0].1.at(o.what), should, "{} for {}", o.id, s.id);
            }
        }
    }

    #[test]
    fn it_says_what_each_setting_costs() {
        let now = Graphics::default();
        let text = measured(&now, true, |_| SPOT);
        println!("{text}");
        let table: Vec<&str> = text
            .split("\n\n")
            .nth(1)
            .expect("a table")
            .lines()
            .collect();
        let tried = trials(&now);
        let nows = tried.iter().filter(|t| t.0 == NOW).count();
        assert!(nows > 3 && tried.chunks(AGAIN + 1).all(|c| c[0].0 == NOW));
        // Only the first and the last of them have a line.
        assert_eq!(table.len(), tried.len() - nows + 2 + 1);
        assert!(table.iter().all(|l| l.len() == table[0].len()), "{text}");
        let lamps = table.iter().find(|l| l.starts_with("lamps=off"));
        assert!(lamps.expect("lamps").contains("-1.00"), "{text}");
        assert!(!text.contains("CHANGED") && !text.contains("NO TIMES"));
        let moved = |n| (n / 500, SPOT.1, SPOT.2, SPOT.3, SPOT.4, SPOT.5);
        let text = measured(&now, false, moved);
        assert!(text.contains("CHANGED") && text.contains("NO TIMES"));
    }
}
