//! Work spread over threads where there are threads, done in order where there are none. Every use
//! writes to places of its own, so the result never depends on how the work was spread.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

/// Calls `f` with each run of `size` entries and its number.
pub fn chunks<T: Send>(data: &mut [T], size: usize, f: impl Fn(usize, &mut [T]) + Sync + Send) {
    // Not worth waking anyone for.
    if data.len() < 6000 {
        return data.chunks_mut(size).enumerate().for_each(|(i, c)| f(i, c));
    }
    #[cfg(not(target_arch = "wasm32"))]
    data.par_chunks_mut(size)
        .enumerate()
        .with_min_len(8)
        .for_each(|(i, c)| f(i, c));
    #[cfg(target_arch = "wasm32")]
    data.chunks_mut(size).enumerate().for_each(|(i, c)| f(i, c));
}

/// `f(0), f(1), ...` in order.
pub fn map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync + Send) -> Vec<T> {
    #[cfg(not(target_arch = "wasm32"))]
    return (0..n).into_par_iter().map(f).collect();
    #[cfg(target_arch = "wasm32")]
    (0..n).map(f).collect()
}

/// Splits `0..n` into bands and gives what each found, in order.
pub fn gather<T: Send>(n: usize, f: impl Fn(usize, &mut Vec<T>) + Sync + Send) -> Vec<T> {
    const BAND: usize = 32;
    let found = map(n.div_ceil(BAND), |b| {
        let mut out = Vec::new();
        for i in b * BAND..((b + 1) * BAND).min(n) {
            f(i, &mut out);
        }
        out
    });
    found.into_iter().flatten().collect()
}
