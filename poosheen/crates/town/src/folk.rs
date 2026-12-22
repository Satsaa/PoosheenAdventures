//! Who lives and works in a town.

use crate::{Folk, House};
use content::Content;
use core_::Rng;

/// People for all houses of a place people live in: first those who live where they work, then the rest find
/// their work among what is left, or have none.
pub fn settle(rng: &Rng, content: &Content, houses: &[House]) -> Vec<Folk> {
    let mut out: Vec<Folk> = Vec::new();
    let mut open: Vec<(u32, &str)> = Vec::new();
    for (k, h) in houses.iter().enumerate() {
        let Some(what) = h.purpose.map(|p| &content.uses[p]) else {
            continue;
        };
        // Nobody lives in a house without a roof.
        if h.building.ruin > 0 {
            continue;
        }
        let mut r = rng.nth(k as u64);
        let mut many = |(a, b): (u8, u8)| usize::from(a) + r.below(usize::from(b - a) + 1);
        let first = open.len();
        for (job, a, b) in &what.work {
            open.extend((0..many((*a, *b))).map(|_| (k as u32, job.as_str())));
        }
        for _ in 0..many(what.home) {
            let own = (open.len() > first).then(|| open.remove(first));
            out.push(Folk {
                job: own.map(|o| o.1.to_owned()),
                home: k as u32,
                work: own.map(|o| o.0),
            });
        }
    }
    let mut idle: Vec<usize> = (0..out.len()).filter(|i| out[*i].job.is_none()).collect();
    let mut r = rng.fork("work");
    for (work, job) in open {
        if idle.is_empty() {
            break;
        }
        let who = idle.swap_remove(r.below(idle.len()));
        out[who].job = Some(job.to_owned());
        out[who].work = Some(work);
    }
    out
}
