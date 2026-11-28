//! Parity checkpoints: the same as `demo/src/core/trace.ts`. Stages call [`trace`] at their end;
//! nothing is built unless a harness installed a sink.

use canon::CV;
use std::cell::RefCell;

type Sink = Box<dyn FnMut(&str, &CV)>;

thread_local! {
    static SINK: RefCell<Option<Sink>> = const { RefCell::new(None) };
}

/// Install (or remove, with `None`) the harness's sink.
pub fn set_trace_sink(s: Option<Sink>) {
    SINK.with(|k| *k.borrow_mut() = s);
}

/// Record a checkpoint; `data` is only called while a sink is installed.
pub fn trace(stage: &str, data: impl FnOnce() -> CV) {
    SINK.with(|k| {
        if let Some(sink) = k.borrow_mut().as_mut() {
            let v = data();
            sink(stage, &v);
        }
    });
}
