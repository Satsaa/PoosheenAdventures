//! Native parallelism for work whose result must not depend on it: the results come back in the
//! order of the inputs, whatever thread made them and whenever it finished.
//!
//! The ported code keeps the TS's module state in thread-locals (`trace` sink, `env`, the settings
//! defaults, the render crate's wall shape). A thread starts with all of them at their defaults,
//! as the single-threaded program does: so [`jobs`] runs each job on a thread of its own, made for
//! it, and the job sets up what the single-threaded path would have set up at that point.
//! [`map_init`] reuses its threads, for pure work (baking) with per-thread scratch state.
//!
//! Inside a worker (and in wasm, and with `POOSHEEN_THREADS=1`) everything runs in order on the
//! calling thread, so nested calls do not multiply the threads.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

thread_local! {
    static IN_WORKER: Cell<bool> = const { Cell::new(false) };
}

/// stack of the worker threads (the generator recurses; the main thread has 8 MB, the TS runs with
/// `--stack-size=8000`)
const STACK: usize = 256 << 20;

/// How many threads parallel work may use here: `POOSHEEN_THREADS`, else the machine's; 1 in wasm
/// and inside a worker.
pub fn threads() -> usize {
    if cfg!(target_arch = "wasm32") || IN_WORKER.with(Cell::get) {
        return 1;
    }
    std::env::var("POOSHEEN_THREADS").ok().and_then(|v| v.parse().ok()).filter(|&n: &usize| n > 0).unwrap_or_else(|| std::thread::available_parallelism().map_or(1, |n| n.get()))
}

/// `f(state, i)` for `i` in `0..n`, in order of `i`; each worker thread makes its `state` once with
/// `init`. For work that does not read or change thread-local state.
pub fn map_init<S, T: Send>(n: usize, init: impl Fn() -> S + Sync, f: impl Fn(&mut S, usize) -> T + Sync) -> Vec<T> {
    let k = threads().min(n);
    if k <= 1 {
        let mut s = init();
        return (0..n).map(|i| f(&mut s, i)).collect();
    }
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<T>>> = Mutex::new((0..n).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..k {
            std::thread::Builder::new()
                .stack_size(STACK)
                .spawn_scoped(scope, || {
                    IN_WORKER.with(|w| w.set(true));
                    let mut s = init();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= n {
                            break;
                        }
                        let v = f(&mut s, i);
                        out.lock().unwrap()[i] = Some(v);
                    }
                })
                .expect("spawn a worker thread");
        }
    });
    out.into_inner().unwrap().into_iter().map(|v| v.expect("every item made")).collect()
}

/// `f(i)` for `i` in `0..n`, in order of `i`.
pub fn map<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    map_init(n, || (), |_, i| f(i))
}

/// `f()` on a fresh thread (its thread-locals at their defaults) that may itself use all the
/// threads: for a big job among the small ones [`jobs`] runs. In wasm, on this thread.
pub fn solo<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    if cfg!(target_arch = "wasm32") {
        return f();
    }
    std::thread::scope(|scope| std::thread::Builder::new().stack_size(STACK).spawn_scoped(scope, f).expect("spawn a thread").join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
}

/// `f(i)` for `i` in `0..n`, each on a fresh thread (its thread-locals at their defaults), at most
/// [`threads`] at a time; results in order of `i`. Run in order on this thread, the jobs would see
/// each other's thread-local state: only use this where each job sets up all it reads.
pub fn jobs<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let k = threads().min(n);
    if k <= 1 {
        return (0..n).map(&f).collect();
    }
    let f = &f;
    map_init(
        n,
        || (),
        |_, i| {
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(STACK)
                    .spawn_scoped(scope, move || {
                        IN_WORKER.with(|w| w.set(true));
                        f(i)
                    })
                    .expect("spawn a job thread")
                    .join()
                    .unwrap_or_else(|e| std::panic::resume_unwind(e))
            })
        },
    )
}
