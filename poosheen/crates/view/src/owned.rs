//! What is made on a card and given back as soon as nobody needs it. In a browser what is merely dropped stays there until
//! somebody sweeps up, who sees a few bytes and not the hundreds of megabytes behind them. Phones take the card away before.

use std::ops::Deref;
use std::sync::atomic::{AtomicU64, Ordering};

static HELD: AtomicU64 = AtomicU64::new(0);
static MOST: AtomicU64 = AtomicU64::new(0);

/// Megabytes of pictures and lists on the card just now, and the most there ever were.
pub fn held() -> (u64, u64) {
    let of = |v: &AtomicU64| v.load(Ordering::Relaxed).div_ceil(1 << 20);
    (of(&HELD), of(&MOST))
}

/// Something with room of its own on a card.
pub trait Kept {
    fn bytes(&self) -> u64;
    fn give_back(&self);
}

impl Kept for wgpu::Texture {
    fn bytes(&self) -> u64 {
        // Depth has no size to copy by, and is as large as a color.
        let texel = self.format().block_copy_size(None).unwrap_or(4);
        let size = self.size();
        let spots = u64::from(size.width) * u64::from(size.height);
        spots * u64::from(size.depth_or_array_layers * self.sample_count() * texel)
    }

    fn give_back(&self) {
        self.destroy();
    }
}

impl Kept for wgpu::Buffer {
    fn bytes(&self) -> u64 {
        self.size()
    }

    fn give_back(&self) {
        self.destroy();
    }
}

/// Holds the only one that counts: nothing that is still to be sent to the card may use it when this goes.
pub struct Owned<T: Kept>(T);

pub type Texture = Owned<wgpu::Texture>;
pub type Buffer = Owned<wgpu::Buffer>;

impl<T: Kept> From<T> for Owned<T> {
    fn from(it: T) -> Self {
        let now = HELD.fetch_add(it.bytes(), Ordering::Relaxed) + it.bytes();
        MOST.fetch_max(now, Ordering::Relaxed);
        Self(it)
    }
}

impl<T: Kept> Deref for Owned<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Kept> Drop for Owned<T> {
    fn drop(&mut self) {
        HELD.fetch_sub(self.0.bytes(), Ordering::Relaxed);
        self.0.give_back();
    }
}
