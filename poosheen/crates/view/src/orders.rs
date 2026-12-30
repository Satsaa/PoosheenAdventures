//! Pictures that are wanted and not there yet, for whoever makes them: threads (see [`Kiln`](crate::kiln::Kiln)), or a
//! page's workers. What is nearest goes first, and what nobody asks for any more is not made at all.

use crate::frame::{Fetch, StripId};
use std::collections::HashMap;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

enum State {
    Wished {
        far: i32,
        kin: Option<u64>,
        /// When it was last asked for.
        at: u64,
    },
    Making,
    Done(Fetch, u64),
}

#[derive(Default)]
struct List {
    all: HashMap<StripId, State>,
    turn: u64,
    over: bool,
}

/// What there is to do.
pub enum Work {
    Make(Vec<StripId>),
    /// Nothing for a while.
    Rest,
    Over,
}

#[derive(Default)]
pub struct Orders {
    list: Mutex<List>,
    more: Condvar,
}

impl List {
    fn take(&mut self, most: usize, mut fits: impl FnMut(StripId) -> bool) -> Vec<StripId> {
        let mut open: Vec<(i32, StripId, Option<u64>)> = Vec::new();
        for (id, s) in &self.all {
            if let State::Wished { far, kin, .. } = s
                && fits(*id)
            {
                open.push((*far, *id, *kin));
            }
        }
        let Some(&(_, first, kin)) = open.iter().min_by_key(|o| (o.0, o.1)) else {
            return Vec::new();
        };
        // Its kin are half made with it. Others are only handed out together, to save steps.
        open.retain(|o| o.2 == kin);
        if kin.is_none() {
            open.sort_unstable_by_key(|o| (o.0, o.1));
            open.truncate(most.max(1));
        }
        let ids: Vec<StripId> = open.into_iter().map(|o| o.1).collect();
        debug_assert!(ids.contains(&first));
        for id in &ids {
            self.all.insert(*id, State::Making);
        }
        ids
    }
}

impl Orders {
    /// Turns after which a wish that nobody repeated is forgotten. Not at once: where frames have no time left they do
    /// not ask for all they miss.
    const PATIENCE: u64 = 60;
    /// The same for a picture nobody came for.
    const KEPT: u64 = 600;

    fn lock(&self) -> MutexGuard<'_, List> {
        // A maker that panicked has only lost its own picture.
        self.list.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The picture if it is done, handed out once; else it is wished for. `far`: the lower, the sooner. `kin` is a
    /// number that pictures share which are best made together.
    pub fn ask(&self, id: StripId, far: i32, kin: impl FnOnce() -> Option<u64>) -> Fetch {
        let mut list = self.lock();
        let now = list.turn;
        match list.all.get_mut(&id) {
            Some(State::Making) => Fetch::Later,
            Some(State::Wished { far: old, at, .. }) => {
                // Asked for twice in a turn it is as near as the nearer.
                *old = if *at == now { far.min(*old) } else { far };
                *at = now;
                Fetch::Later
            }
            Some(State::Done(..)) => match list.all.remove(&id) {
                Some(State::Done(got, _)) => got,
                _ => Fetch::Later,
            },
            None => {
                drop(list);
                let kin = kin();
                let wish = State::Wished { far, kin, at: now };
                self.lock().all.insert(id, wish);
                self.more.notify_one();
                Fetch::Later
            }
        }
    }

    /// Once for each frame, before anything is asked for.
    pub fn turn(&self) {
        let mut list = self.lock();
        list.turn += 1;
        let now = list.turn;
        list.all.retain(|_, s| match s {
            State::Wished { at, .. } => *at + Self::PATIENCE > now,
            State::Making => true,
            State::Done(_, at) => *at + Self::KEPT > now,
        });
    }

    /// Pictures someone should make now, no more than `most` unless they are kin. Each has to be [`Orders::done`]
    /// some time, or asked for [`Orders::again`].
    pub fn take(&self, most: usize) -> Vec<StripId> {
        self.take_of(most, |_| true)
    }

    /// The same, but only of those that fit.
    pub fn take_of(&self, most: usize, fits: impl FnMut(StripId) -> bool) -> Vec<StripId> {
        self.lock().take(most, fits)
    }

    /// The same for a thread that has nothing else to do.
    pub fn wait(&self, most: usize, rest: Duration) -> Work {
        let mut list = self.lock();
        loop {
            if list.over {
                return Work::Over;
            }
            let ids = list.take(most, |_| true);
            if !ids.is_empty() {
                return Work::Make(ids);
            }
            let (back, late) = self
                .more
                .wait_timeout(list, rest)
                .unwrap_or_else(PoisonError::into_inner);
            if late.timed_out() {
                return Work::Rest;
            }
            list = back;
        }
    }

    /// Drop obsolete pictures, including requests already taken by workers.
    pub(crate) fn retain(&self, keep: impl Fn(StripId) -> bool) {
        self.lock().all.retain(|id, _| keep(*id));
    }

    pub fn done(&self, id: StripId, picture: Fetch) {
        let mut list = self.lock();
        if matches!(list.all.get(&id), Some(State::Making)) {
            let now = list.turn;
            list.all.insert(id, State::Done(picture, now));
        }
    }

    /// Whoever took it could not make it. If it is still wanted it will be asked for in the next frame.
    pub fn again(&self, id: StripId) {
        self.lock().all.remove(&id);
    }

    /// The studio is gone. A worker may still be making one of a whole batch of pictures.
    pub fn close(&self) {
        let mut list = self.lock();
        list.over = true;
        list.all.clear();
        self.more.notify_all();
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn closed(&self) -> bool {
        self.lock().over
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(o: &Orders, id: u32, far: i32) -> Fetch {
        o.ask(StripId(id), far, || {
            (id >= 100).then_some(u64::from(id / 100))
        })
    }

    #[test]
    fn the_nearest_goes_first_and_kin_go_together() {
        let o = Orders::default();
        for (id, far) in [(1, 50), (2, 10), (101, 5), (3, 30), (102, 90), (201, 60)] {
            assert!(matches!(ask(&o, id, far), Fetch::Later));
        }
        let mut first = o.take(2);
        first.sort();
        assert_eq!(first, [StripId(101), StripId(102)]);
        assert_eq!(o.take(2), [StripId(2), StripId(3)]);
        // One came nearer meanwhile.
        o.turn();
        ask(&o, 201, 1);
        assert_eq!(o.take(9), [StripId(201)]);
        assert_eq!(o.take(9), [StripId(1)]);
        assert!(o.take(9).is_empty());
    }

    #[test]
    fn nothing_is_made_that_nobody_asks_for_any_more() {
        let o = Orders::default();
        ask(&o, 1, 0);
        ask(&o, 2, 0);
        for _ in 0..Orders::PATIENCE {
            o.turn();
            ask(&o, 2, 0);
        }
        assert_eq!(o.take(9), [StripId(2)]);
    }

    #[test]
    fn closing_drops_finished_pictures_and_those_still_on_the_way() {
        let o = Orders::default();
        ask(&o, 1, 0);
        ask(&o, 2, 0);
        o.take(2);
        o.done(StripId(1), Fetch::Never);
        o.close();
        o.done(StripId(2), Fetch::Never);
        assert!(o.lock().all.is_empty());
        assert!(matches!(o.wait(1, Duration::ZERO), Work::Over));
    }

    #[test]
    fn obsolete_motion_cannot_come_back_with_a_late_answer() {
        let o = Orders::default();
        for id in 1..=4 {
            ask(&o, id, id as i32);
        }
        o.take(2);
        o.done(StripId(1), Fetch::Never);
        o.retain(|id| id == StripId(4));
        o.done(StripId(2), Fetch::Never);
        assert_eq!(o.take(4), [StripId(4)]);
        assert_eq!(o.lock().all.len(), 1);
    }

    #[test]
    fn each_is_made_once_and_handed_out_once() {
        let o = Orders::default();
        ask(&o, 1, 0);
        assert_eq!(o.take(9).len(), 1);
        ask(&o, 1, 0);
        assert!(o.take(9).is_empty(), "it is being made");
        o.done(StripId(1), Fetch::Never);
        assert!(matches!(ask(&o, 1, 0), Fetch::Never));
        // The renderer has it now. Should it ask again, it is wanted again.
        assert!(matches!(ask(&o, 1, 0), Fetch::Later));
        o.take(9);
        o.again(StripId(1));
        ask(&o, 1, 0);
        assert_eq!(o.take(9).len(), 1);
    }
}
