//! Makes pictures on other threads, latest wish first: what just came into view is wanted most.

#[cfg(target_arch = "wasm32")]
pub use none::Kiln;
#[cfg(not(target_arch = "wasm32"))]
pub use threads::Kiln;

#[cfg(target_arch = "wasm32")]
mod none {
    use crate::frame::{Fetch, StripId};
    use crate::scene::Art;
    use std::sync::Arc;

    /// A page has no threads to spare; the renderer's patience spreads the work over frames instead.
    pub struct Kiln;

    impl Kiln {
        pub const fn new(_: &Arc<dyn Art>) -> Option<Self> {
            None
        }

        pub const fn ask(&self, _: StripId) -> Fetch {
            Fetch::Never
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod threads {
    use crate::frame::{Fetch, StripId};
    use crate::scene::Art;
    use std::collections::HashMap;
    use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

    #[derive(Default)]
    struct Work {
        wishes: Vec<StripId>,
        /// `None` while it is wished for or being made.
        known: HashMap<StripId, Option<Fetch>>,
        over: bool,
    }

    #[derive(Default)]
    struct Shared {
        work: Mutex<Work>,
        more: Condvar,
    }

    impl Shared {
        fn lock(&self) -> MutexGuard<'_, Work> {
            // A maker that panicked has only lost its own picture.
            self.work.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }

    pub struct Kiln {
        shared: Arc<Shared>,
    }

    impl Kiln {
        pub fn new(art: &Arc<dyn Art>) -> Option<Self> {
            let shared = Arc::new(Shared::default());
            let spare = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
            let mut any = false;
            for _ in 0..spare.clamp(1, 6) {
                let (shared, art) = (shared.clone(), art.clone());
                any |= std::thread::Builder::new()
                    .name("kiln".into())
                    .spawn(move || work(&shared, &*art))
                    .is_ok();
            }
            any.then_some(Self { shared })
        }

        /// The picture if it is done, handed out once; else it is wished for.
        pub fn ask(&self, id: StripId) -> Fetch {
            let mut w = self.shared.lock();
            match w.known.get_mut(&id) {
                Some(None) => Fetch::Later,
                Some(done) => {
                    let done = done.take().unwrap_or(Fetch::Never);
                    w.known.remove(&id);
                    done
                }
                None => {
                    w.known.insert(id, None);
                    w.wishes.push(id);
                    drop(w);
                    self.shared.more.notify_one();
                    Fetch::Later
                }
            }
        }
    }

    fn work(shared: &Shared, art: &dyn Art) {
        loop {
            let id = {
                let mut w = shared.lock();
                loop {
                    if w.over {
                        return;
                    }
                    if let Some(id) = w.wishes.pop() {
                        break id;
                    }
                    w = shared.more.wait(w).unwrap_or_else(PoisonError::into_inner);
                }
            };
            let done = art.strip(id);
            shared.lock().known.insert(id, Some(done));
        }
    }

    impl Drop for Kiln {
        fn drop(&mut self) {
            self.shared.lock().over = true;
            self.shared.more.notify_all();
        }
    }
}
