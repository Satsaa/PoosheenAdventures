//! What test-features.ts measures on each world (`add(key, value)`, in the order it adds them).

use content::{tile, T};
use std::collections::HashSet;
use pcore::solver::{required_for, solve, SolveOpts};
use pcore::types::{DimKind, Dimension, GateKind, ObjKind, Phase, Req, World};

pub const KEYS: [&str; N] = [
    "timeReqs", "moonDoors", "foesDoors", "enemies", "nightThings", "houses", "oddHouses", "seaShare", "peakShare", "seaZones", "docks", "ferrymen", "outcrops", "islands", "isleScreens", "isleNeedsSea", "isleChecks", "floors", "floorStairs", "tunnels", "optionalTunnels", "tunnelMouths", "caveSteps", "underLevels", "caveRivers", "caveWater", "lava", "castle", "town", "townHouses", "castleWall", "boat", "seaSides", "fillers", "edgeLand", "dialRequired",
];

/// how many measures there are
pub const N: usize = 36;

/// A tunnel the settings asked for (`tunnels`), not one the landscape needs (`needed`, the
/// landscape's own pairs of regions it joins by a tunnel whatever the setting). It is named
/// `Tunnel, <region> to <region>`.
fn optional_tunnel(over: &Dimension, tunnel: &Dimension, needed: &HashSet<(usize, usize)>) -> bool {
    let place = tunnel.name.split_once(": ").map_or(tunnel.name.as_str(), |(place, _)| place);
    let named = |k: usize| over.regions[k].name.as_str();
    let Some((a, b)) = (0..over.regions.len())
        .flat_map(|a| (0..over.regions.len()).map(move |b| (a, b)))
        .find(|&(a, b)| place == format!("Tunnel, {} to {}", named(a), named(b)))
    else {
        return true;
    };
    !needed.contains(&(a.min(b), a.max(b)))
}

/// `JSON.stringify(r).includes('"time"')`: a time-of-day requirement anywhere in it
fn has_time(r: &Req) -> bool {
    match r {
        Req::Time { .. } => true,
        Req::All { of } | Req::Any { of } => of.iter().any(has_time),
        _ => false,
    }
}

/// tiles of region `id` (`findIndex`: -1 when there is none, which counts the tiles of no region)
fn region_tiles(d: &Dimension, id: &str) -> f64 {
    let k = d.regions.iter().position(|r| r.id == id).map_or(-1, |k| k as i16);
    d.region.iter().filter(|&&r| r == k).count() as f64
}

fn count<T>(xs: &[T], f: impl Fn(&T) -> bool) -> f64 {
    xs.iter().filter(|x| f(x)).count() as f64
}

fn sum_dims(w: &World, f: impl Fn(&Dimension) -> f64) -> f64 {
    w.dims.iter().map(f).sum()
}

fn odd_house(d: &Dimension, tiles: &[usize]) -> bool {
    let xs: Vec<f64> = tiles.iter().map(|&t| (t as f64) % (d.w as f64)).collect();
    let ys: Vec<f64> = tiles.iter().map(|&t| (t as f64 / d.w as f64).trunc()).collect();
    let span = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max) - v.iter().copied().fold(f64::INFINITY, f64::min) + 1.0;
    tiles.len() as f64 != span(&xs) * span(&ys)
}

pub fn measure(w: &World) -> [f64; N] {
    let d = &w.dims[0];
    let g = &w.graph;
    let reqs: Vec<&Req> = g.edges.iter().map(|e| &e.req).chain(g.checks.iter().map(|c| &c.req)).chain(g.sources.iter().map(|s| &s.req)).collect();
    let structures = d.structures.as_deref().unwrap_or(&[]);
    let native = d.terrain_tiles.as_ref().map(|bytes| pterrain::art::Layer::decode(bytes).expect("native terrain"));
    let (mut sea, mut peaks) = (0.0, 0.0);
    for t in 0..d.ground.len() {
        if let Some(layer) = &native {
            // A pond or an inland river can have no playable region owner too.
            if layer.material(t) == gen::landscape::native::water::OCEAN {
                sea += 1.0;
            }
        } else if d.region[t] < 0 {
            if tile(d.ground[t]).water.is_some() {
                sea += 1.0;
            } else {
                peaks += 1.0;
            }
        }
    }
    let len = d.ground.len() as f64;
    let isles: Vec<_> = w.tree.children[0].children.iter().filter(|c| c.meta.island == Some(true)).collect();
    let dry = (!isles.is_empty()).then(|| {
        let without: HashSet<String> = ["boat", "rupees"].iter().map(|s| s.to_string()).collect();
        solve(g, &w.items, &SolveOpts { without: Some(&without), ..Default::default() })
    });
    let tunnel_rooms: Vec<_> = w.dims.iter().filter(|x| x.name.starts_with("Tunnel, ")).collect();
    let tunnels: Vec<_> = tunnel_rooms.iter().copied().filter(|x| x.group.as_ref().is_none_or(|group| group == &x.id)).collect();
    let under = w.dims.iter().find(|x| x.kind == DimKind::Underworld);
    let count_ground = |x: &Dimension, t: u8| x.ground.iter().filter(|&&g| g == t).count() as f64;
    let town_houses = match d.regions.iter().position(|r| r.biome == "town") {
        None => 0.0,
        Some(k) => count(structures, |s| i32::from(d.region[(s.door.y * d.w as f64 + s.door.x) as usize]) == k as i32),
    };
    let edge_land = {
        let (w_, h) = (d.w, d.h);
        let mut n = 0.0;
        for x in 0..w_ {
            n += f64::from(u8::from(d.region[w_ + x] >= 0)) + f64::from(u8::from(d.region[(h - 2) * w_ + x] >= 0));
        }
        for y in 0..h {
            n += f64::from(u8::from(d.region[y * w_ + 1] >= 0)) + f64::from(u8::from(d.region[y * w_ + w_ - 2] >= 0));
        }
        n / (2.0 * (d.w as f64 + d.h as f64))
    };
    let goal = &g.checks.iter().find(|c| c.item == g.goal).expect("the goal's check").loc;
    let some = |s: &Option<String>| s.as_deref().is_some_and(|s| !s.is_empty());
    [
        count(&reqs, |r| has_time(r)),
        count(&g.edges, |e| e.gate == GateKind::Moon || e.gate == GateKind::Sun),
        count(&g.edges, |e| e.gate == GateKind::Foes),
        sum_dims(w, |x| count(&x.objects, |o| o.kind == ObjKind::Enemy)),
        sum_dims(w, |x| count(&x.objects, |o| o.phase == Some(Phase::Night))),
        structures.len() as f64,
        count(structures, |s| odd_house(d, &s.tiles)),
        sea / len,
        peaks / len,
        count(&g.locs, |l| l.id.contains(".fill")),
        count(&d.objects, |o| o.style.as_deref() == Some("dock")),
        count(&w.npcs, |x| x.role == "Ferry"),
        count(&g.locs, |l| l.id.contains(".outcrop")),
        isles.len() as f64,
        if isles.is_empty() { 0.0 } else { isles.iter().map(|c| region_tiles(d, &c.id)).sum::<f64>() / isles.len() as f64 / 120.0 },
        count(&isles, |c| !dry.as_ref().unwrap().loc_sphere.has(&c.id)),
        count(&g.checks, |c| isles.iter().any(|n| c.loc == n.id || c.loc.starts_with(&format!("{}.", n.id)))),
        w.dims.iter().filter(|x| some(&x.group) && some(&x.floor) && x.floor.as_deref() != Some("1F")).map(|d| (&d.group,&d.floor)).collect::<HashSet<_>>().len() as f64,
        sum_dims(w, |x| if some(&x.group) { count(&x.objects, |o| o.kind == ObjKind::Entrance && o.id.starts_with("v.") && o.style.as_deref().unwrap_or("").starts_with("stairs")) } else { 0.0 }),
        tunnels.len() as f64,
        {
            let needed = if tunnels.is_empty() { HashSet::new() } else { gen::landscape::needed_tunnels(&w.seed, &w.settings) };
            count(&tunnels, |t| optional_tunnel(d, t, &needed))
        },
        tunnel_rooms.iter().map(|x| count(&x.objects, |o| o.style.as_deref() == Some("exit"))).sum(),
        sum_dims(w, |x| if x.kind == DimKind::Interior { x.ground.iter().filter(|&&g| content::is_stairs(g)).count() as f64
            + count(&x.objects, |o| x.is_portal_room() && !x.is_dungeon_room() && o.style.as_deref() == Some("stairs-up")) } else { 0.0 }),
        under.map_or(0.0, |u| {
            let mut levels: Vec<f64> = Vec::new();
            for r in u.regions.iter().filter(|r| r.biome != "river") {
                if !levels.contains(&r.elev) {
                    levels.push(r.elev);
                }
            }
            levels.len() as f64
        }),
        under.map_or(0.0, |u| count(&u.regions, |r| r.biome == "river")),
        sum_dims(w, |x| if x.kind != DimKind::Interior && x.kind != DimKind::Underworld { 0.0 } else { count_ground(x, T::WATER) }),
        under.map_or(0.0, |u| count_ground(u, T::LAVA)),
        count(&d.regions, |r| r.biome == "castle"),
        count(&d.regions, |r| r.biome == "town"),
        town_houses,
        count_ground(d, T::WALL),
        if g.checks.iter().any(|c| c.item == "boat") { 1.0 } else { 0.0 },
        w.shape.as_ref().map_or(0.0, |s| [s.sea.n, s.sea.e, s.sea.s, s.sea.w].iter().filter(|&&b| b).count() as f64),
        count(&d.regions, |r| ["ocean", "range", "thicket", "wastes"].contains(&r.biome.as_str())),
        edge_land,
        if w.items.has("sundial") && !required_for(g, &w.items, goal, &["sundial".to_string()]).is_empty() { 1.0 } else { 0.0 },
    ]
}
