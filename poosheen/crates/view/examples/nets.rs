//! What is weak about the way worlds hang together: `cargo run -p pa_view --example nets -- 1 2 3`.

use content::Content;
use pa_view::{Maker as _, Worlds};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let content = Arc::new(Content::embedded().unwrap_or_else(|p| panic!("{}", p.join("\n"))));
    let maker = Worlds::new(content);
    for seed in std::env::args().skip(1).filter_map(|a| a.parse().ok()) {
        let Some(found) = maker.make(seed, &|_, _| true) else {
            continue;
        };
        let nets = &found.guide.nets;
        let bytes = core_::wire::write(nets).len();
        let stage = maker.stage(&Arc::new(found.world));
        let watch = Instant::now();
        let net = &nets.world;
        let walk = net.walk();
        let ties = net.ties(nets, stage.map_or_else(Vec::new, |s| s.errands()));
        let weak = net.weak(&walk, &ties, &nets.inner);
        let thought = watch.elapsed();
        let lay = net.lay(&walk, &BTreeSet::new());
        println!(
            "== Seed {seed}: {} places, {} ways, {} below, {} cards in {:.0} by {:.0}, {} quests and events; {bytes} bytes, {thought:?} to think, {:?} with laying out",
            net.nodes.len(),
            net.ways.len(),
            nets.inner.len(),
            lay.cards.len(),
            lay.right,
            lay.bottom - lay.top,
            ties.len(),
            watch.elapsed()
        );
        for w in weak {
            println!("  {:?}: {}", w.sort, w.says);
        }
        let mut within: BTreeMap<String, (usize, String)> = BTreeMap::new();
        for n in &nets.inner {
            for w in n.weak(&n.walk(), &[], &[]) {
                let of = within.entry(format!("{:?}", w.sort)).or_default();
                of.0 += 1;
                of.1 = format!("{}: {}", n.name, w.says);
            }
        }
        for (sort, (many, one)) in within {
            println!("  within, {many} times {sort}, such as {one}");
        }
    }
}
