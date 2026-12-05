//! The generator's progress reports (`gen::progress`): every stage is reported, in the order of the
//! stage table, and listening changes nothing in the world.

use gen::index::{generate_world, generate_world_reporting};
use gen::progress::{Event, Progress, Report, Sink, StageId, GENERATED, ONCE, STAGES};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Log(RefCell<Vec<(String, std::time::Instant)>>);

impl Sink for Log {
    fn report(&self, e: &Event) {
        self.0.borrow_mut().push((gen::progress::to_wire(e), std::time::Instant::now()));
    }
}

fn events(log: &Log, mut f: impl FnMut(&Event)) {
    for (line, _) in log.0.borrow().iter() {
        gen::progress::from_wire(line, &mut f);
    }
}

fn bytes(mut w: pcore::types::World) -> Vec<u8> {
    w.stats.ms = 0.0;
    canon::bin::to_bytes(&w)
}

#[test]
fn stages_are_reported_in_order_and_change_nothing() {
    for seed in ["progress-a", "progress-b", "1pk9tes"] {
        let log = Rc::new(Log::default());
        let heard = generate_world_reporting(seed, None, &Progress::to(log.clone())).unwrap();
        let alone = generate_world(seed, None).unwrap();
        let attempts = heard.stats.attempts;
        assert!(bytes(heard) == bytes(alone), "{seed}: a listener changed the world");

        let mut seen = vec![0usize; STAGES.len()];
        let mut last: Option<StageId> = None;
        let mut started = 0;
        let mut report = Report::default();
        let mut fraction = 0.0;
        events(&log, |e| {
            match e {
                Event::Stage { stage, part } => {
                    seen[*stage as usize] += 1;
                    assert!(last.is_none_or(|l| l <= *stage), "{seed}: {stage:?} after {last:?}");
                    assert_eq!((*stage as usize) < ONCE, started == 0, "{seed}: {stage:?} on the wrong side of the first attempt");
                    if let Some((i, n)) = part {
                        assert!(*i >= 1 && i <= n, "{seed}: {stage:?} part {i} of {n}");
                    }
                    last = Some(*stage);
                }
                // an attempt, or a new layout within one, goes through its stages again
                Event::Attempt { n, of, reason } => {
                    started += 1;
                    assert_eq!(*n, started);
                    assert!(n <= of);
                    assert_eq!(reason.is_some(), *n > 1, "{seed}: attempt {n} says why exactly when it is a retry");
                    last = None;
                    fraction = 0.0;
                }
                Event::Layout { n, of, .. } => {
                    assert!(*n >= 2 && n <= of);
                    last = None;
                    fraction = 0.0;
                }
            }
            report.apply(e);
            let f = report.fraction();
            assert!(f >= fraction && f < 1.0, "{seed}: the bar went back within a try ({fraction} to {f}) at {e:?}");
            fraction = f;
            assert!(!report.stage_text().is_empty());
        });
        assert_eq!(started, attempts, "{seed}: one report per attempt");
        for (k, (s, n)) in STAGES.iter().zip(&seen).enumerate() {
            // (the stages after the generator's own are the page's to report)
            assert_eq!(*n >= 1, k < GENERATED, "{seed}: stage {:?} was reported {n} times", s.id);
        }
    }
}

/// Not a check: prints how long each stage takes on the big map the weights were measured on.
/// `cargo test --release -p gen --test progress -- --ignored --nocapture`
#[test]
#[ignore]
fn stage_times_on_a_big_map() {
    let settings = canon::serde_json::json!({ "tileWidth": 579, "tileHeight": 382 });
    for seed in ["1pk9tes", "s1"] {
        let log = Rc::new(Log::default());
        let t0 = std::time::Instant::now();
        let w = generate_world_reporting(seed, Some(&settings), &Progress::to(log.clone())).unwrap();
        let end = std::time::Instant::now();
        let mut ms = vec![0.0; STAGES.len()];
        let mut longest = 0.0f64;
        let log = log.0.borrow();
        for (k, (line, at)) in log.iter().enumerate() {
            let next = log.get(k + 1).map_or(end, |x| x.1);
            let d = (next - *at).as_secs_f64() * 1000.0;
            longest = longest.max(d);
            gen::progress::from_wire(line, |e| {
                if let Event::Stage { stage, .. } = e {
                    ms[*stage as usize] += d;
                }
            });
        }
        println!("{seed}: {:.0} ms, {} attempts, {} reports, longest gap {longest:.0} ms", (end - t0).as_secs_f64() * 1000.0, w.stats.attempts, log.len());
        for (s, t) in STAGES.iter().zip(&ms) {
            println!("  {:>7.0} ms  {}", t, s.text);
        }
    }
}
