//! What a card was given last and how long it took over it, for when it is lost: its own words tell nothing, and it
//! happens on devices that nobody can look into.

use crate::work::{Many, Work};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use web_time::{Duration, Instant};

/// One picture.
struct Given {
    at: Instant,
    /// Since the one before.
    after: Duration,
    /// When the card had finished it.
    done: Option<Instant>,
    /// Megabytes moved on the card, bytes and drawings brought there, and pixels of shadows drawn anew.
    moved: u64,
    bytes: u64,
    drawings: u64,
    shadows: u32,
}

/// The last pictures, and what else happened to the card.
#[derive(Default)]
pub struct Trail {
    given: Arc<Mutex<VecDeque<(u64, Given)>>>,
    many: u64,
    events: VecDeque<(Instant, String)>,
}

impl Trail {
    /// So many pictures are remembered, and so many events.
    const PICTURES: usize = 240;
    const EVENTS: usize = 5;
    /// Pictures farther apart than this stood still: the page was hidden, or somebody was busy.
    const STILL: Duration = Duration::from_millis(1500);

    /// Something out of the ordinary, such as a window of another size.
    pub fn event(&mut self, what: impl Into<String>) {
        if self.events.len() == Self::EVENTS {
            self.events.pop_front();
        }
        self.events.push_back((Instant::now(), what.into()));
    }

    /// A picture was given to the card. What comes back is to be called when it is finished.
    pub fn give(&mut self, work: &Work, shadows: u32) -> impl FnOnce() + Send + use<> {
        let at = Instant::now();
        let number = self.many;
        self.many += 1;
        let after = {
            let mut given = lock(&self.given);
            let after = given.back().map_or(Duration::ZERO, |(_, g)| at - g.at);
            if given.len() == Self::PICTURES {
                given.pop_front();
            }
            given.push_back((
                number,
                Given {
                    at,
                    after,
                    done: None,
                    moved: work.count(Many::Moved),
                    bytes: work.count(Many::Bytes),
                    drawings: work.count(Many::Drawings),
                    shadows,
                },
            ));
            after
        };
        if after > Self::STILL {
            self.event(format!("no picture for {:.1} s", after.as_secs_f64()));
        }
        let given = self.given.clone();
        move || {
            let mut given = lock(&given);
            if let Some((_, g)) = given.iter_mut().find(|g| g.0 == number) {
                g.done = Some(Instant::now());
            }
        }
    }

    /// All of it in a few lines, for a card that said at `end` that it is gone.
    pub fn tell(&self, end: Instant) -> String {
        let given = lock(&self.given);
        // Whatever still was on its way is called finished when the card goes.
        let took = |g: &Given| {
            g.done
                .filter(|d| *d + Duration::from_millis(5) < end)
                .map(|d| d.saturating_duration_since(g.at).as_millis())
        };
        let mut says = String::new();
        let last: Vec<_> = given.iter().rev().take(8).collect();
        let each: Vec<String> = last
            .iter()
            .rev()
            .map(|(_, g)| took(g).map_or_else(|| "?".into(), |t| t.to_string()))
            .collect();
        let _ = write!(says, "pictures given: {}", self.many);
        let _ = write!(says, "\nms the last took: {}", each.join(" "));
        if let Some((_, g)) = given.iter().find(|(_, g)| took(g).is_none()) {
            let since = end.saturating_duration_since(g.at).as_millis();
            let _ = write!(says, "\nmute for {since} ms");
        }
        if let Some((t, g)) = given
            .iter()
            .filter_map(|(_, g)| Some((took(g)?, g)))
            .max_by_key(|m| m.0)
        {
            let _ = write!(says, "\nslowest: {t} ms, {}", ago(g.at, end));
        }
        for (many, name) in [(8, "last 8"), (Self::PICTURES, "last 240")] {
            let of = || given.iter().rev().take(many).map(|(_, g)| g);
            let _ = write!(
                says,
                "\n{name}: {} drawings, {:.1} MB sent, {} MB moved, {:.1} M shadow pixels, {} ms between at most",
                of().map(|g| g.drawings).sum::<u64>(),
                of().map(|g| g.bytes).sum::<u64>() as f64 / f64::from(1 << 20),
                of().map(|g| g.moved).sum::<u64>(),
                of().map(|g| f64::from(g.shadows)).sum::<f64>() / 1e6,
                of().map(|g| g.after.as_millis()).max().unwrap_or(0),
            );
        }
        for (at, what) in self.events.iter().rev() {
            let _ = write!(says, "\n{}: {what}", ago(*at, end));
        }
        says
    }
}

fn ago(at: Instant, end: Instant) -> String {
    let s = end.saturating_duration_since(at).as_secs_f64();
    format!("{s:.1} s before")
}

fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_card_never_finished_is_told() {
        let mut t = Trail::default();
        t.event("window 10x20");
        let done = t.give(&Work::ZERO, 0);
        done();
        drop(t.give(&Work::ZERO, 2_000_000));
        let says = t.tell(Instant::now() + Duration::from_secs(3));
        assert!(says.contains("pictures given: 2"), "{says}");
        assert!(says.contains("ms the last took: 0 ?"), "{says}");
        assert!(says.contains("mute for 300"), "{says}");
        assert!(says.contains("2.0 M shadow pixels"), "{says}");
        assert!(says.contains("before: window 10x20"), "{says}");
    }

    #[test]
    fn what_ends_with_the_card_was_not_finished() {
        let mut t = Trail::default();
        let done = t.give(&Work::ZERO, 0);
        done();
        assert!(t.tell(Instant::now()).contains("took: ?"));
    }

    #[test]
    fn only_the_last_are_remembered() {
        let mut t = Trail::default();
        for i in 0..1000 {
            t.event(i.to_string());
            t.give(&Work::ZERO, 0)();
        }
        assert_eq!(lock(&t.given).len(), Trail::PICTURES);
        assert_eq!(t.events.len(), Trail::EVENTS);
    }
}
