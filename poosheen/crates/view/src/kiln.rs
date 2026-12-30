//! Makes the pictures of [`Orders`] on other threads, or takes them from the disk.

#[cfg(target_arch = "wasm32")]
pub use none::{Kiln, Store};
#[cfg(not(target_arch = "wasm32"))]
pub use threads::{Kiln, Store};

#[cfg(target_arch = "wasm32")]
mod none {
    use crate::orders::Orders;
    use crate::scene::Art;
    use std::sync::Arc;

    /// A page keeps nothing by itself: a worker of its does.
    #[derive(Clone)]
    pub enum Store {}

    /// A page has no threads to spare; the renderer's patience spreads the work over frames instead.
    pub struct Kiln;

    impl Kiln {
        pub const fn new(_: &Arc<dyn Art>, _: &Arc<Orders>, _: Option<Store>) -> Option<Self> {
            None
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod threads {
    use crate::frame::{Fetch, StripId};
    use crate::kept;
    use crate::orders::{Orders, Work};
    use crate::scene::Art;
    use std::sync::Arc;
    use std::time::Duration;
    use store::Folder;

    pub type Store = Arc<Folder>;

    /// How many pictures a thread takes at once, and how long it has to have nothing to do before what is new is
    /// written down.
    const HANDS: usize = 4;
    const REST: Duration = Duration::from_secs(2);

    pub struct Kiln {
        orders: Arc<Orders>,
    }

    impl Kiln {
        pub fn new(art: &Arc<dyn Art>, orders: &Arc<Orders>, store: Option<Store>) -> Option<Self> {
            // A few are enough, and the rest of the machine has its own to do.
            let spare = std::thread::available_parallelism().map_or(1, |n| n.get() / 2);
            let mut any = false;
            for _ in 0..spare.clamp(1, 3) {
                let (orders, art, store) = (orders.clone(), art.clone(), store.clone());
                any |= std::thread::Builder::new()
                    .name("kiln".into())
                    .spawn(move || work(&orders, &*art, store.as_deref()))
                    .is_ok();
            }
            any.then(|| Self {
                orders: orders.clone(),
            })
        }
    }

    fn work(orders: &Orders, art: &dyn Art, store: Option<&Folder>) {
        loop {
            match orders.wait(HANDS, REST) {
                Work::Over => return,
                Work::Rest => {
                    if let Some(s) = store {
                        s.flush();
                    }
                }
                Work::Make(ids) => {
                    for id in ids {
                        if orders.closed() {
                            return;
                        }
                        orders.done(id, picture(art, store, id));
                    }
                }
            }
        }
    }

    fn picture(art: &dyn Art, store: Option<&Folder>, id: StripId) -> Fetch {
        let name = store.and_then(|s| Some((s, kept::picture(art.px(), &art.recipe(id)?))));
        let Some((store, name)) = name else {
            return art.strip(id);
        };
        let found = store.find(name).and_then(|b| kept::get_strip(&b));
        found.unwrap_or_else(|| {
            let made = art.strip(id);
            store.put(name, &kept::put_strip(&made), kept::STEP);
            made
        })
    }

    impl Drop for Kiln {
        fn drop(&mut self) {
            self.orders.close();
        }
    }
}
