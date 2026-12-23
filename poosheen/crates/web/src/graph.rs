//! What the graph inspector asks for. Nothing is worked out before somebody opens it.

use pa_view::inspect::{Net, Nets, Step, Tie, Walk, Weak, What};
use pa_view::{Guide, Viewer};
use pact::stage::Stage;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::Arc;
use wasm_bindgen::prelude::*;

/// The net that is looked at: the world's own, or that of a place within.
struct Open {
    inner: Option<usize>,
    walk: Walk,
}

#[derive(Default)]
struct Shown {
    guide: Arc<Guide>,
    stage: Option<Arc<dyn Stage>>,
    open: Option<Open>,
}

thread_local! {
    static SHOWN: RefCell<Shown> = RefCell::default();
}

/// Holds on to what is known of a new world.
pub fn keep(v: &Viewer) {
    let (guide, stage) = v.known();
    SHOWN.set(Shown {
        guide,
        stage,
        open: None,
    });
}

fn pick(nets: &Nets, inner: Option<usize>) -> Option<&Net> {
    match inner {
        Some(i) => nets.inner.get(i),
        None => Some(&nets.world),
    }
}

#[derive(Serialize)]
struct Told<'a> {
    net: &'a Net,
    steps: &'a [Step],
    /// By place, the keys that everybody has who gets there.
    sure: Vec<Option<Vec<u32>>>,
    weak: Vec<Weak>,
    ties: Vec<Tie>,
    /// By key, the places that ask for it within.
    within: Vec<Vec<u32>>,
}

fn text(what: &impl Serialize) -> String {
    serde_json::to_string(what).unwrap_or_default()
}

/// Opens the graph of a place within by its number, or of the world with a negative one. Gives all that is known of
/// it as JSON, or nothing where there is none.
#[wasm_bindgen]
pub fn graph_open(inner: i32) -> String {
    SHOWN.with_borrow_mut(|s| {
        let nets = &s.guide.nets;
        let inner = usize::try_from(inner).ok();
        let Some(net) = pick(nets, inner).filter(|n| !n.nodes.is_empty()) else {
            return String::new();
        };
        let walk = net.walk();
        let errands = match (&s.stage, inner) {
            (Some(stage), None) => stage.errands(),
            _ => Vec::new(),
        };
        let ties = net.ties(nets, errands);
        let has = |b: &::graph::solve::Bits| {
            let all = 0..net.keys.len() as u32;
            all.filter(|k| b.has(*k)).collect()
        };
        let sure = walk.solver.certain(&walk.base);
        let below: &[Net] = if inner.is_none() { &nets.inner } else { &[] };
        let within = net.keys.iter().map(|k| {
            let asks = |n: &Net| {
                let own = |a: &u32| {
                    let o = &n.keys[*a as usize];
                    (&o.name, &o.sort) == (&k.name, &k.sort)
                };
                n.ways.iter().flat_map(|w| &w.asks).flatten().any(own)
            };
            let nodes = net.nodes.iter().zip(0..);
            let inside = nodes.filter_map(|(n, i)| Some((below.get(n.inside? as usize)?, i)));
            inside.filter(|(n, _)| asks(n)).map(|(_, i)| i).collect()
        });
        let told = text(&Told {
            within: within.collect(),
            net,
            steps: &walk.steps,
            sure: sure.iter().map(|s| s.as_ref().map(has)).collect(),
            weak: net.weak(&walk, &ties, below),
            ties,
        });
        s.open = Some(Open { inner, walk });
        told
    })
}

fn with_open<T: Default>(f: impl FnOnce(&Net, &Walk) -> T) -> T {
    SHOWN.with_borrow(|s| {
        let open = s.open.as_ref();
        let net = open.and_then(|o| pick(&s.guide.nets, o.inner));
        net.zip(open)
            .map_or_else(T::default, |(n, o)| f(n, &o.walk))
    })
}

/// Where everything goes, with these groups folded, as JSON.
#[wasm_bindgen]
pub fn graph_lay(folded: Vec<u32>) -> String {
    let folded: BTreeSet<u32> = folded.into_iter().collect();
    with_open(|net, walk| text(&net.lay(walk, &folded)))
}

/// The places nobody gets to without a "node", "way" or "key".
#[wasm_bindgen]
pub fn graph_rests(sort: &str, id: u32) -> Vec<u32> {
    with_open(|net, walk| {
        let (what, many) = match sort {
            "node" => (What::Node(id), net.nodes.len()),
            "way" => (What::Way(id), net.ways.len()),
            "key" => (What::Key(id), net.keys.len()),
            _ => return Vec::new(),
        };
        if (id as usize) < many {
            net.without(&walk.base, what)
        } else {
            Vec::new()
        }
    })
}
