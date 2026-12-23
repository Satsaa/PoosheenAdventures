//! Rules every picture of a net keeps, on made-up nets and on real ones.

use super::*;
use crate::{Maker as _, Worlds};
use content::Content;
use core_::Rng;
use std::collections::BTreeSet;
use std::sync::{Arc, OnceLock};

/// A net in which every place is joined to one before it, with locks here and there and some ways across.
fn made_up(seed: u64) -> Net {
    let mut r = Rng::new(seed);
    let many = 30 + r.below(60) as u32;
    let mut net = Net::default();
    for k in 0..4 {
        net.keys.push(Key {
            name: format!("key {k}"),
            sort: if k == 3 { "never heard of" } else { "ability" }.into(),
            ..Key::default()
        });
    }
    for n in 0..many {
        net.nodes.push(Node {
            name: format!("place {n}"),
            sort: "ground".into(),
            group: r.below(6) as u32,
            size: 100,
            ..Node::default()
        });
        if n > 0 {
            let keys = net.keys.len();
            let asks = if r.chance(0.3) {
                vec![r.below(keys) as u32]
            } else {
                Vec::new()
            };
            net.ways.push(Way {
                from: r.below(n as usize) as u32,
                to: n,
                asks: vec![asks],
                back: true,
                ..Way::default()
            });
        }
    }
    for _ in 0..many / 4 {
        net.ways.push(Way {
            from: r.below(many as usize) as u32,
            to: r.below(many as usize) as u32,
            asks: vec![Vec::new()],
            back: r.chance(0.5),
            ..Way::default()
        });
    }
    for k in 0..4 {
        net.nodes[r.below(many as usize)].finds.push(Find {
            gives: vec![k],
            ..Find::default()
        });
    }
    net
}

fn real() -> &'static Nets {
    static NETS: OnceLock<Nets> = OnceLock::new();
    NETS.get_or_init(|| {
        let content = Arc::new(Content::embedded().expect("the content is sound"));
        let mut worlds = Worlds::new(content);
        worlds.settings.land = land::Settings::sized(240, 180);
        worlds
            .make(3, &|_, _| true)
            .expect("nobody said stop")
            .guide
            .nets
    })
}

/// No card lies on another, no line of the tree crosses another or a card, and every place is there once.
fn tidy(net: &Net, folded: &BTreeSet<u32>) {
    let walk = net.walk();
    let lay = net.lay(&walk, folded);
    assert_eq!(
        lay,
        net.lay(&walk, folded),
        "the same is always laid out the same"
    );
    let mut there: Vec<u32> = lay
        .cards
        .iter()
        .flat_map(|c| c.nodes.iter().chain(&c.rows))
        .copied()
        .collect();
    there.sort_unstable();
    assert_eq!(there, (0..net.nodes.len() as u32).collect::<Vec<_>>());
    for (i, a) in lay.cards.iter().enumerate() {
        for b in &lay.cards[..i] {
            let apart = (a.y - b.y).abs() >= (a.h + b.h) / 2.0;
            assert!((a.x - b.x).abs() > 1.0 || apart, "{a:?} lies on {b:?}");
        }
    }
    // A line goes over to its height right behind the card it comes from, and then straight on.
    let tree: Vec<_> = lay
        .lines
        .iter()
        .filter(|l| l.tree)
        .map(|l| (&lay.cards[l.from as usize], &lay.cards[l.to as usize]))
        .collect();
    for (i, (a, b)) in tree.iter().enumerate() {
        assert!(a.x < b.x, "one goes on to the right");
        for c in &lay.cards {
            let between = c.x > a.x + 1.0 && c.x + 1.0 < b.x;
            assert!(
                !between || (c.y - b.y).abs() > c.h / 2.0,
                "a line runs through {c:?}"
            );
        }
        for (c, d) in &tree[..i] {
            if (a.x - c.x).abs() < 1.0 {
                let crossed = (a.y - c.y) * (b.y - d.y) < -0.01;
                assert!(!crossed, "two lines cross");
            }
        }
    }
    let reached = lay.cards.iter().filter_map(|c| Some((c.x, c.round?)));
    let mut reached: Vec<_> = reached.collect();
    reached.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        reached.is_sorted_by_key(|c| c.1),
        "later finds lie further on"
    );
}

#[test]
fn a_net_is_laid_out_without_tangles() {
    for seed in 0..40 {
        let net = made_up(seed);
        tidy(&net, &BTreeSet::new());
        tidy(&net, &BTreeSet::from([0, 2, 3]));
        tidy(&net, &(0..6).collect());
    }
}

#[test]
fn real_nets_are_laid_out_without_tangles() {
    let nets = real();
    for net in nets.inner.iter().chain([&nets.world]) {
        tidy(net, &BTreeSet::new());
        tidy(net, &(0..net.groups.len() as u32).collect());
    }
}

#[test]
fn everything_in_a_real_world_is_reached_and_can_be_shown() {
    let nets = real();
    assert_eq!(nets.inner.len(), nets.areas.len());
    for net in nets.inner.iter().chain([&nets.world]) {
        let walk = net.walk();
        for (i, n) in net.nodes.iter().enumerate() {
            // Bare land may lie out of reach, but nothing that anybody would want.
            let land = ["ground", "island", "ledge"].contains(&n.sort.as_str());
            let bare = land && n.finds.is_empty() && n.inside.is_none();
            assert!(walk.base.reached(i as u32) || bare, "{n:?}");
            assert!(!n.name.is_empty() && !n.name.contains("signal"), "{n:?}");
        }
        for w in &net.ways {
            assert!(
                w.asks
                    .iter()
                    .flatten()
                    .all(|k| (*k as usize) < net.keys.len())
            );
        }
        // What an ability opens rests on it, and on where it lies.
        for s in walk.steps.iter().filter(|s| s.key.is_some()) {
            let (Some(k), Some(n)) = (s.key, s.node) else {
                continue;
            };
            let lies = net
                .nodes
                .iter()
                .filter(|n| n.finds.iter().any(|f| f.gives.contains(&k)));
            if lies.count() == 1 && n != net.start {
                let rests = net.without(&walk.base, What::Key(k));
                let place = net.without(&walk.base, What::Node(n));
                assert!(rests.iter().all(|r| place.contains(r)));
            }
        }
    }
    let world = &nets.world;
    let inside: BTreeSet<u32> = world.nodes.iter().filter_map(|n| n.inside).collect();
    assert_eq!(
        inside.len(),
        nets.inner.len(),
        "every place below is on the map of the whole"
    );
    for g in &world.grounds {
        assert_eq!(g.runs.iter().map(|r| r.1).sum::<u32>(), (g.w * g.h) as u32);
    }
}

#[test]
fn weak_spots_are_found() {
    let mut net = Net::default();
    let place = |finds: usize| Node {
        name: "somewhere".into(),
        sort: "ground".into(),
        size: 100,
        finds: vec![Find::default(); finds],
        ..Node::default()
    };
    // 0 - 1 - 2 - 3 - 4 - 5, and 6 behind a key that lies nowhere.
    net.nodes = vec![
        place(1),
        place(1),
        place(0),
        place(1),
        place(1),
        place(0),
        place(1),
    ];
    net.keys = vec![Key {
        name: "Wings".into(),
        sort: "ability".into(),
        ..Key::default()
    }];
    for n in 0..5 {
        net.ways.push(Way {
            from: n,
            to: n + 1,
            asks: vec![Vec::new()],
            back: true,
            ..Way::default()
        });
    }
    net.ways.push(Way {
        from: 0,
        to: 6,
        asks: vec![vec![0]],
        ..Way::default()
    });
    let found = net.weak(&net.walk(), &[], &[]);
    let of = |s: Weakness| {
        found
            .iter()
            .filter(move |w| w.sort == s)
            .collect::<Vec<_>>()
    };
    assert_eq!(of(Weakness::Lost)[0].nodes, [6]);
    assert_eq!(of(Weakness::Unused)[0].ways, [5]);
    assert_eq!(of(Weakness::Line)[0].nodes.len(), 5);
    assert_eq!(of(Weakness::Empty)[0].nodes, [5]);
}
