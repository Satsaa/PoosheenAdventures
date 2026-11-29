//! Port of `demo/src/core/req.ts`.

use crate::record::Record;
use crate::types::{ItemDef, ItemId, Phase, Req};
use indexmap::{IndexMap, IndexSet};
use jsnum::math;

/// The item that sets the time of day at will.
pub const TIME_ITEM: &str = "sundial";

pub const NONE: Req = Req::None;

/// `n && n > 1 ? ... n : ...` (an `n` of 1 or less, or none, is left out)
fn count(n: Option<f64>) -> Option<f64> {
    n.filter(|&n| n != 0.0 && !n.is_nan() && n > 1.0)
}
pub fn has(item: &str, n: Option<f64>) -> Req {
    Req::Has { item: item.to_owned(), n: count(n) }
}
pub fn use_(item: &str, n: Option<f64>) -> Req {
    Req::Use { item: item.to_owned(), n: count(n) }
}
pub fn at(phase: Phase) -> Req {
    Req::Time { phase }
}

pub fn all(of: Vec<Req>) -> Req {
    let flat: Vec<Req> = of
        .into_iter()
        .flat_map(|r| match r {
            Req::All { of } => of,
            Req::None => vec![],
            r => vec![r],
        })
        .collect();
    match flat.len() {
        0 => NONE,
        1 => flat.into_iter().next().unwrap(),
        _ => Req::All { of: flat },
    }
}
pub fn any(of: Vec<Req>) -> Req {
    if of.iter().any(|r| matches!(r, Req::None)) {
        return NONE;
    }
    let mut flat: Vec<Req> = of
        .into_iter()
        .flat_map(|r| match r {
            Req::Any { of } => of,
            r => vec![r],
        })
        .collect();
    if flat.len() == 1 {
        flat.pop().unwrap()
    } else {
        Req::Any { of: flat }
    }
}

/// What the solver knows at a point in time. Both keep the order items arrived in: spheres
/// record them in that order.
#[derive(Clone, Debug, Default)]
pub struct Caps {
    pub inv: IndexMap<ItemId, f64>,
    /** consumables with an owned container and a reachable source */
    pub renewable: IndexSet<ItemId>,
    /** time passes on its own in this world, so any time of day can simply be waited for */
    pub any_time: Option<bool>,
}

/// `inv.get(item)` read as a truth value (`undefined` and 0 are false).
pub(crate) fn owned(inv: &IndexMap<ItemId, f64>, item: &str) -> bool {
    inv.get(item).is_some_and(|&x| x != 0.0 && !x.is_nan())
}

pub fn capacity(items: &Record<ItemDef>, inv: &IndexMap<ItemId, f64>, item: &str) -> f64 {
    let Some(def) = items.get(item) else { return 0.0 };
    if let Some(c) = def.container.as_deref().filter(|c| !c.is_empty()) {
        if !owned(inv, c) {
            return 0.0;
        }
    }
    let mut cap = def.base_cap.unwrap_or(0.0);
    for u in def.upgrades.iter().flatten() {
        if owned(inv, &u.item) {
            cap = math::max(cap, u.cap);
        }
    }
    cap
}

pub fn eval_req(req: &Req, caps: &Caps, items: &Record<ItemDef>) -> bool {
    match req {
        Req::None => true,
        Req::Has { item, n } => caps.inv.get(item.as_str()).copied().unwrap_or(0.0) >= n.unwrap_or(1.0),
        Req::Use { item, n } => caps.renewable.contains(item.as_str()) && capacity(items, &caps.inv, item) >= n.unwrap_or(1.0),
        Req::Time { .. } => caps.any_time == Some(true) || caps.inv.get(TIME_ITEM).copied().unwrap_or(0.0) > 0.0,
        Req::All { of } => of.iter().all(|r| eval_req(r, caps, items)),
        Req::Any { of } => of.iter().any(|r| eval_req(r, caps, items)),
    }
}

/**
 * Like evalReq, but for this very moment: a time requirement only holds if it is that time of
 * day right now. evalReq answers "can the player ever meet this", openNow "is it met as we speak".
 */
pub fn open_now(req: &Req, caps: &Caps, items: &Record<ItemDef>, phase: Phase) -> bool {
    match req {
        Req::Time { phase: p } => *p == phase,
        Req::All { of } => of.iter().all(|r| open_now(r, caps, items, phase)),
        Req::Any { of } => of.iter().any(|r| open_now(r, caps, items, phase)),
        _ => eval_req(req, caps, items),
    }
}

/// Every item id mentioned anywhere in the requirement, in the order they appear.
pub fn req_items(req: &Req, out: &mut impl Extend<ItemId>) {
    match req {
        Req::Has { item, .. } | Req::Use { item, .. } => {
            out.extend([item.clone()]);
        }
        Req::Time { .. } => {
            out.extend([TIME_ITEM.to_owned()]);
        }
        Req::All { of } | Req::Any { of } => {
            for r in of {
                req_items(r, out);
            }
        }
        Req::None => {}
    }
}

pub fn fmt_req(req: &Req, items: &Record<ItemDef>) -> String {
    let name = |id: &str| items.get(id).map_or_else(|| id.to_owned(), |d| d.name.clone());
    match req {
        Req::None => "free".into(),
        Req::Has { item, n } => match count(*n) {
            Some(n) => format!("{}× {}", jsnum::to_js_string(n), name(item)),
            None => name(item),
        },
        Req::Use { item, n } => match count(*n) {
            Some(n) => format!("spend {} {}", jsnum::to_js_string(n), name(item)),
            None => format!("spend {}", name(item)),
        },
        Req::Time { phase } => (if *phase == Phase::Night { "at night" } else { "by day" }).into(),
        Req::All { of } => of
            .iter()
            .map(|r| if matches!(r, Req::Any { .. }) { format!("({})", fmt_req(r, items)) } else { fmt_req(r, items) })
            .collect::<Vec<_>>()
            .join(" + "),
        Req::Any { of } => of
            .iter()
            .map(|r| if matches!(r, Req::All { .. }) { format!("({})", fmt_req(r, items)) } else { fmt_req(r, items) })
            .collect::<Vec<_>>()
            .join(" or "),
    }
}
