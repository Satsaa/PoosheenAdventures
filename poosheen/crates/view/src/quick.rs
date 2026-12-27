//! Maps whose keys are numbers that nobody from outside chooses. What the standard library does against keys chosen to
//! collide took more of a phone's frame than what was looked up.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<Quick>>;

#[derive(Default)]
pub struct Quick(u64);

impl Hasher for Quick {
    fn finish(&self) -> u64 {
        // Maps look at the lowest bits and at the highest ones.
        self.0 ^ self.0 >> 32
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u32(&mut self, v: u32) {
        self.write_u64(u64::from(v));
    }

    fn write_i32(&mut self, v: i32) {
        self.write_u64(u64::from(v as u32));
    }

    fn write_usize(&mut self, v: usize) {
        self.write_u64(v as u64);
    }

    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0 ^ v)
            .wrapping_mul(0x9e37_79b9_7f4a_7c15)
            .rotate_left(23);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::hash::BuildHasher as _;

    #[test]
    fn neighbours_lie_apart() {
        let hash = |x: i32, y: i32| {
            Map::<(u64, i32, i32), ()>::default()
                .hasher()
                .hash_one((7u64, x, y))
        };
        let mut low = vec![0; 1 << 10];
        let mut high = [0; 128];
        for (x, y) in (0..64).flat_map(|y| (0..64).map(move |x| (x, y))) {
            low[hash(x, y) as usize % (1 << 10)] += 1;
            high[(hash(x, y) >> 57) as usize] += 1;
        }
        assert!(low.iter().all(|n| *n < 16), "{low:?}");
        assert!(high.iter().all(|n| *n < 80), "{high:?}");
    }
}
