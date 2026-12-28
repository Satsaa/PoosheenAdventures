//! What a graphics card says by itself: that it is gone, or that it refuses what it was asked for. On a page nobody else
//! hears of it, and the picture would stand still or stay black without a word.

use std::sync::{Arc, Mutex, MutexGuard, Once, PoisonError};
use web_time::Instant;

/// What was said since somebody last asked.
#[derive(Default)]
pub struct Said {
    /// Why the card is gone.
    pub lost: Option<(String, Instant)>,
    /// The first thing it ever refused.
    pub wrong: Option<String>,
}

/// Listens to one card for as long as it is used.
#[derive(Clone, Default)]
pub struct Watch(Arc<Mutex<Said>>);

impl Watch {
    pub fn over(device: &wgpu::Device) -> Self {
        let watch = Self::default();
        let lost = watch.clone();
        device.set_device_lost_callback(move |why, text| {
            // That it ends when nobody uses it any more is as it should be.
            if why != wgpu::DeviceLostReason::Destroyed {
                lost.said().lost = Some((text, Instant::now()));
            }
        });
        let (wrong, first) = (watch.clone(), Once::new());
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            // What follows is mostly due to the first, and may come with every picture.
            first.call_once(|| wrong.said().wrong = Some(e.to_string()));
        }));
        watch
    }

    pub fn take(&self) -> Said {
        std::mem::take(&mut *self.said())
    }

    fn said(&self) -> MutexGuard<'_, Said> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Makes something on a card, and hears whether the card takes it: browsers only say so later.
///
/// # Errors
/// With the card's own words when it refuses any of it, such as a shader.
pub async fn tried<T>(device: &wgpu::Device, make: impl FnOnce() -> T) -> Result<T, String> {
    use wgpu::ErrorFilter as Of;
    let scopes =
        [Of::OutOfMemory, Of::Internal, Of::Validation].map(|of| device.push_error_scope(of));
    let made = make();
    // All are closed before any answer is waited for, the last one opened first.
    let answers: Vec<_> = scopes.into_iter().rev().map(|s| s.pop()).collect();
    let mut wrong = None;
    for a in answers {
        if let Some(e) = a.await {
            wrong.get_or_insert_with(|| e.to_string());
        }
    }
    wrong.map_or(Ok(made), Err)
}

/// What to do while there is no card.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    Wait,
    /// Get a new one now.
    Begin,
    GiveUp,
}

/// Decides when a picture whose card was lost begins again: by itself, but not over and over.
#[derive(Default)]
pub struct Rescue {
    /// Seconds without a card, while a new one is still to be asked for.
    without: Option<f64>,
    /// Seconds since it last began again.
    since: Option<f64>,
}

impl Rescue {
    /// A browser first says that the card is gone and then that the canvas is, or the other way round.
    const PAUSE: f64 = 0.5;
    const PATIENCE: f64 = 15.0;
    /// If it is lost again within so many seconds, it will not get better by itself.
    const TRIAL: f64 = 60.0;

    /// The card is lost. Whether to try again.
    pub fn lose(&mut self) -> bool {
        let again = self.since.is_none_or(|s| s >= Self::TRIAL);
        self.without = again.then_some(0.0);
        again
    }

    /// Time went by. `there`: the window can be drawn to.
    pub fn pass(&mut self, seconds: f64, there: bool) -> Next {
        // Nothing goes on in a hidden tab, so that time does not count.
        let seconds = seconds.min(1.0);
        if let Some(s) = &mut self.since {
            *s += seconds;
        }
        let Some(without) = &mut self.without else {
            return Next::Wait;
        };
        *without += seconds;
        if there && *without >= Self::PAUSE {
            self.without = None;
            self.since = Some(0.0);
            Next::Begin
        } else if *without > Self::PATIENCE {
            self.without = None;
            Next::GiveUp
        } else {
            Next::Wait
        }
    }

    /// Whether the picture ever had to begin again.
    pub const fn was_needed(&self) -> bool {
        self.since.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(r: &mut Rescue, there: bool) -> (Next, usize) {
        (1..1000)
            .map(|i| (r.pass(0.1, there), i))
            .find(|n| n.0 != Next::Wait)
            .unwrap_or((Next::Wait, 0))
    }

    #[test]
    fn a_lost_card_is_replaced_once() {
        let mut r = Rescue::default();
        assert_eq!(next(&mut r, true).0, Next::Wait);
        assert!(!r.was_needed());
        assert!(r.lose());
        let (what, after) = next(&mut r, true);
        assert_eq!(what, Next::Begin);
        assert!(after > 1, "too soon to know whether the canvas is gone too");
        assert!(r.was_needed());
        // It is only asked for once.
        assert_eq!(r.pass(0.1, true), Next::Wait);
        assert!(!r.lose(), "lost again at once");
    }

    #[test]
    fn after_it_went_well_it_may_be_lost_again() {
        let mut r = Rescue::default();
        assert!(r.lose());
        assert_eq!(next(&mut r, true).0, Next::Begin);
        for _ in 0..70 {
            r.pass(1.0, true);
        }
        assert!(r.lose());
        assert_eq!(next(&mut r, true).0, Next::Begin);
    }

    #[test]
    fn a_canvas_that_stays_away_is_given_up() {
        let mut r = Rescue::default();
        assert!(r.lose());
        // An hour in a hidden tab is one step.
        assert_eq!(r.pass(3600.0, false), Next::Wait);
        assert_eq!(next(&mut r, false).0, Next::GiveUp);
    }
}
