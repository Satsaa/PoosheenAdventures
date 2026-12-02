//! Port of `demo/src/gen/logic.ts`: seed -> blueprint (logic graph + features to realise). No tiles yet.
//! Split by size: the shape of the world and its regions are here; what is placed in them once
//! the graph is known (built places, sub-worlds, the village, secrets, enemies) is in
//! `logic_places.rs`; loops and the report up the tree in `logic_loops.rs`.

use content::ItemId;
use pcore::types::BiomeId;
use indexmap::{IndexMap, IndexSet};
use std::collections::{HashMap, HashSet};
use content::{filler_names, BASE_ITEMS, BIOMES, ISLAND_BIOMES, ISLAND_NAMES};
use pcore::rng::{child_seed, Rng};
use pcore::settings::{land_screens, screens_per_region, GenSettings};
use pcore::solver::{solve, SolveOpts};
use pcore::types::{HKind, HMeta, Loc, LogicGraph, Sea, WorldShape};
use std::cell::RefCell;

use crate::blueprint::{hnode, Ctx, HId, RegionId};
use crate::logic_loops::{add_loops, finish_tree};
use crate::logic_places::{after_over, built_places, on_portal, Built};
use crate::plan::{make_plan, Plan};
use crate::regions::{build_stack, SeaSpec, StackSpec, Theme};
use crate::spatial::{add_regions, carve_islands, fillers, grow_regions, land_mask, neighbours, split_by_rivers, trace_rivers, Fill, GrowOpts, Partition, Rect, River, Split, FILL};

/// `{ ctx, plan, tree, graph, start }`. The TS `graph` shares its `edges`, `checks` and `sources`
/// arrays with `ctx` and has its own `locs` (copied when it was made, before the loops were added;
/// the tile pass adds its zones to it): here those are `graph_locs`, and [`Blueprint::graph`]
/// puts the graph together from them and `ctx`.
#[derive(Clone, Debug)]
pub struct Blueprint {
    pub ctx: Ctx,
    pub plan: Plan,
    /** the `game` node of the hierarchy (`ctx.nodes`) */
    pub tree: HId,
    pub graph_locs: Vec<Loc>,
    pub start: RegionId,
}

impl Blueprint {
    /// `bp.graph`, as it reads now
    pub fn graph(&self) -> LogicGraph {
        graph_of(&self.ctx, &self.graph_locs)
    }
}

pub(crate) fn connected(p: &Partition) -> bool {
    let mut seen: HashSet<usize> = HashSet::new();
    seen.insert(0);
    let mut grew = true;
    while grew {
        grew = false;
        for a in &p.adj {
            if seen.contains(&a.a) != seen.contains(&a.b) {
                seen.insert(a.a);
                seen.insert(a.b);
                grew = true;
            }
        }
    }
    seen.len() == p.regions.len()
}

/// What the rest of `buildBlueprint` shares once the land is laid out (the TS closes over these).
pub(crate) struct Layout {
    pub seed: u32,
    pub gw: usize,
    pub gh: usize,
    pub land: canon::U8a,
    pub fill: Fill,
    /** the overworld partition, islands included */
    pub part: Partition,
    pub is_isle: canon::U8a,
    pub entry_region: usize,
    pub min_bank: f64,
    pub themes: RefCell<Vec<Theme>>,
    pub used_names: RefCell<HashSet<String>>,
    /** bank names given so far */
    pub taken: RefCell<HashSet<String>>,
    pub game: HId,
}

impl Layout {
    pub fn mainland(&self, s: usize) -> bool {
        self.land[s] == 1
    }
}

/// `roomyBanks(whole, extra)(rs)`: a course is kept only if it leaves no bank too small to hold
/// anything (wider rivers need wider banks, and so do caves, whose walls are two tiles deep on every side)
pub(crate) fn roomy_banks(whole: &Partition, min_bank: f64, extra: f64, rs: &[River]) -> bool {
    let cut = split_by_rivers(whole, rs);
    cut.part.regions.iter().enumerate().all(|(i, screens)| screens.len() as f64 >= (min_bank + extra).min(whole.regions[cut.origin[i]].len() as f64))
}

fn centre(gw: usize, screens: &[usize]) -> (f64, f64) {
    let n = screens.len() as f64;
    let x = screens.iter().fold(0.0, |a, &c| a + (c % gw) as f64) / n;
    let y = screens.iter().fold(0.0, |a, &c| a + (c / gw) as f64) / n;
    (x, y)
}

/// A split region's parts are named after where they lie: "north bank", "east bank", ...
pub(crate) fn bank_themes(gw: usize, taken: &mut HashSet<String>, whole: &Partition, split: &Split, of: &[Theme], keep: usize) -> Vec<Theme> {
    split
        .origin
        .iter()
        .enumerate()
        .map(|(i, &o)| {
            let t = &of[o];
            let parts = split.origin.iter().filter(|&&x| x == o).count();
            if parts == 1 || i == keep {
                taken.insert(t.name.clone());
                return t.clone();
            }
            let all = centre(gw, &whole.regions[o]);
            let mine = centre(gw, &split.part.regions[i]);
            let (dx, dy) = (mine.0 - all.0, mine.1 - all.1);
            let side = if dx.abs() > dy.abs() {
                if dx > 0.0 {
                    "east"
                } else {
                    "west"
                }
            } else if dy > 0.0 {
                "south"
            } else {
                "north"
            };
            let mut name = format!("{}, {side} bank", t.name);
            let mut k = 2;
            while taken.contains(&name) {
                name = format!("{}, {side} bank {k}", t.name);
                k += 1;
            }
            taken.insert(name.clone());
            Theme { name, ..t.clone() }
        })
        .collect()
}

/// `names[k % n] + (k >= n ? ' ' + (1 + floor(k / n)) : '')`
pub(crate) fn nth_name(names: &[&str], k: usize) -> String {
    let n = names.len();
    names[k % n].to_owned() + &if k >= n { format!(" {}", 1 + k / n) } else { String::new() }
}

/// The logic graph as the TS object `graph` reads at this moment: its `locs` were copied when it
/// was made; `edges`, `checks` and `sources` are `ctx`'s own arrays.
pub fn graph_of(ctx: &Ctx, locs: &[Loc]) -> LogicGraph {
    LogicGraph {
        time_flows: ctx.settings.time_flows,
        start: ctx.start.clone(),
        goal: ItemId::Victory.key(),
        locs: locs.to_vec(),
        edges: ctx.edges.clone(),
        checks: ctx.checks.clone(),
        sources: ctx.sources.clone(),
    }
}

pub fn build_blueprint(seed: u32, s: &GenSettings) -> Result<Blueprint, String> {
    let mut ctx = Ctx::new(s.clone());
    for d in BASE_ITEMS.iter().cloned() {
        ctx.item(d);
    }
    // item settings: how much can be carried
    for id in [ItemId::Bombs, ItemId::Arrows, ItemId::Rupees] {
        let cap = s.items.get(id.name()).and_then(|x| x.cap);
        let def = ctx.items.get_mut(id.name()).unwrap();
        def.base_cap = cap.or(def.base_cap);
    }
    let wallet = s.items.get(ItemId::Wallet.name()).and_then(|x| x.cap).unwrap_or(300);
    ctx.items.get_mut(ItemId::Rupees.name()).unwrap().upgrades.as_mut().unwrap()[0].cap = wallet;
    let mut rng = Rng::new(child_seed(seed, "world"));

    // 0. the shape of the world. Every seed has its own islandiness: each side of the map is sea
    //    with probability 1 - landlocked, so 0 is a full island and 1 has no ocean at all.
    let mut srng = Rng::new(child_seed(seed, "shape"));
    let landlocked = if s.coast_from_seed { srng.next() } else { s.landlocked };
    let sea = Sea { n: srng.next() >= landlocked, e: srng.next() >= landlocked, s: srng.next() >= landlocked, w: srng.next() >= landlocked };
    ctx.shape = WorldShape { landlocked, sea: sea.clone() };
    //    open sea lies beyond the land on every sea side: the map is the land's rectangle plus that margin
    let m = s.ocean_size as usize;
    let x0 = if sea.w { m } else { 0 };
    let y0 = if sea.n { m } else { 0 };
    let rect = Rect { x0, y0, x1: x0 + s.world_w as usize - 1, y1: y0 + s.world_h as usize - 1 };
    let gw = rect.x1 + 1 + if sea.e { m } else { 0 };
    let gh = rect.y1 + 1 + if sea.s { m } else { 0 };
    let land = land_mask(child_seed(seed, "land"), gw, gh, land_screens(s) as usize, &sea, &rect);
    //    what is not land is a filler region: ocean toward sea sides, ranges, thicket or wastes elsewhere
    let mut fill = fillers(child_seed(seed, "fill"), gw, gh, &land, &sea, &rect);
    let mut nth: HashMap<i8, usize> = HashMap::new();
    fill.names = Some(
        fill.list
            .iter()
            .map(|f| {
                let k = nth.get(&f.kind).copied().unwrap_or(0);
                nth.insert(f.kind, k + 1);
                nth_name(filler_names(f.kind).expect("no filler names for this kind"), k)
            })
            .collect(),
    );
    ctx.has_ocean = fill.list.iter().any(|f| f.kind == FILL::OCEAN);
    let plan = make_plan(&mut Rng::new(child_seed(seed, "plan")), &mut ctx);
    ctx.has_boat = plan.tools.iter().any(|t| t == ItemId::Boat);

    // 1. worlds: partition space first
    let mainland = |s: usize| land[s] == 1;
    let land_count: usize = land.iter().map(|&x| usize::from(x)).sum();
    let n = (s.regions as usize).min((land_count as f64 / screens_per_region(s)).floor() as usize).max(1);
    let mut levels = if s.cliffs { crate::pre_region::screen_levels(seed, gw, gh, &rect) } else { vec![1; gw * gh] };
    let coastal = |sc| neighbours(gw, gh, sc).iter().any(|&t| fill.kind[t] == FILL::OCEAN);
    for (sc, height) in levels.iter_mut().enumerate() {
        if land[sc] != 0 && coastal(sc) {
            *height = 1;
        }
    }
    let base = grow_regions(&mut Rng::new(child_seed(seed, "over")), gw, gh, n, GrowOpts { allowed: Some(&mainland), levels: Some(&levels), ..Default::default() });
    // home is the land screen nearest the bottom middle
    let mut start_screen = 0;
    let mut start_dist = i64::MAX;
    for sc in 0..land.len() {
        let d = ((sc % gw) as i64 - ((rect.x0 + rect.x1) >> 1) as i64).abs() + ((sc / gw) as i64 - (rect.y1 as i64 - 1)).abs();
        if land[sc] != 0 && base.cell[sc] >= 0 && d < start_dist {
            start_dist = d;
            start_screen = sc;
        }
    }
    let base_entry = base.cell[start_screen];
    let mut floors: Vec<f64> = base.regions.iter().map(|screens| {
        if screens.iter().any(|&sc| coastal(sc)) { return 1.0; }
        let sum: i32 = screens.iter().map(|&sc| i32::from(levels[sc])).sum();
        (f64::from(sum) / screens.len() as f64).round()
    }).collect();
    // At any point where screens meet, at most two heights: where three or more regions of different
    // heights meet, their walls collide and there is no clean way to shape the ground (one wall is cut
    // short, or a stub of top is left over). The highest of three comes down to the next height below
    // it, until no such point is left. (Sea and plain fillers lie at 1, a mountain range at 4; neither moves.)
    if s.cliffs {
        let level_of = |heights: &[f64], sc: usize| -> f64 {
            if base.cell[sc] >= 0 {
                heights[base.cell[sc] as usize]
            } else if fill.kind[sc] == FILL::RANGE {
                4.0
            } else {
                1.0
            }
        };
        for _round in 0..32 {
            let mut changed = false;
            for cy in 1..gh {
                for cx in 1..gw {
                    let scs = [(cy - 1) * gw + cx - 1, (cy - 1) * gw + cx, cy * gw + cx - 1, cy * gw + cx];
                    let mut lv: Vec<f64> = Vec::new();
                    for &sc in &scs {
                        let l = level_of(&floors, sc);
                        if !lv.contains(&l) {
                            lv.push(l);
                        }
                    }
                    lv.sort_by(f64::total_cmp);
                    if lv.len() <= 2 {
                        continue;
                    }
                    let (top, next) = (lv[lv.len() - 1], lv[lv.len() - 2]);
                    let movable: Vec<usize> = scs.iter().copied().filter(|&sc| base.cell[sc] >= 0 && level_of(&floors, sc) == top).collect();
                    if !movable.is_empty() {
                        for sc in movable {
                            floors[base.cell[sc] as usize] = next;
                        }
                        changed = true;
                        continue;
                    }
                    // (the highest is a fixed range: the regions between come up or down to one of its neighbours' heights)
                    let mid: Vec<usize> = scs.iter().copied().filter(|&sc| base.cell[sc] >= 0 && level_of(&floors, sc) != lv[0] && level_of(&floors, sc) != top).collect();
                    for &sc in &mid {
                        floors[base.cell[sc] as usize] = lv[0];
                    }
                    if !mid.is_empty() {
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }
    let candidates: Vec<_> = BIOMES.iter().filter(|b| b.id != BiomeId::Plains).collect();
    let mut remaining = rng.shuffle(&candidates);
    let mut used_names = HashSet::new();
    let mut base_themes = Vec::new();
    for (i, screens) in base.regions.iter().enumerate() {
        let floor = floors[i];
        let b = if i as i16 == base_entry {
            &BIOMES[0]
        } else {
            if remaining.is_empty() { remaining = rng.shuffle(&candidates); }
            // Prefer a suitable floor and a region whose relief fits the biome's range.
            // Shuffling breaks ties, and drawing without replacement retains variety.
            let best = remaining.iter().enumerate().min_by_key(|(_, b)| {
                let gap = |level: i8| b.elev.iter().map(|&e| level.abs_diff(e as i8) as usize).min().unwrap();
                2 * screens.len() * gap(floor as i8) + screens.iter().map(|&sc| gap(levels[sc])).sum::<usize>()
            }).unwrap().0;
            remaining.remove(best)
        };
        let shuffled = rng.shuffle(b.name);
        let name = shuffled.iter().find(|n| !used_names.contains(**n)).map_or_else(|| format!("{} {i}", b.name[0]), |n| n.to_string());
        used_names.insert(name.clone());
        base_themes.push(Theme { biome: b.id, elev: floor, name, color: b.color.into() });
    }
    // rivers flow downhill over this land; a region cut in two by one becomes two banks
    // (a course that would leave a bank too small to hold anything is not taken; wider rivers need wider
    // banks, and so do caves, whose walls are two tiles deep on every side)
    let min_bank = 1.0 + f64::from(s.river_width);
    let rivers = if s.rivers > 0 {
        let elev = |r: usize| base_themes[r].elev;
        let accept = |rs: &[River]| roomy_banks(&base, min_bank, 1.0, rs);
        let ocean = |sc: usize| fill.kind[sc] == FILL::OCEAN;
        trace_rivers(&mut Rng::new(child_seed(seed, "rivers")), &base, &elev, s.rivers as usize, Some(&accept), Some(&ocean))
    } else {
        vec![]
    };
    let cut = split_by_rivers(&base, &rivers);
    let entry_region = cut.part.cell[start_screen] as usize;
    let mut taken: HashSet<String> = HashSet::new();
    let mut themes = bank_themes(gw, &mut taken, &base, &cut, &base_themes, entry_region);
    // 1b. islands: regions out at sea, with water on every side. Each is tied to the mainland over
    //     its sea, from a coastal region low enough for a pier (or from another island).
    let mut part = cut.part.clone();
    let mut sea_pairs: Vec<(usize, usize, usize)> = Vec::new();
    let sea_of = |fill: &Fill, screens: &[usize]| -> i64 {
        for &sc in screens {
            for t in neighbours(gw, gh, sc) {
                if fill.kind[t] == FILL::OCEAN {
                    return fill.of[t] as i64;
                }
            }
        }
        -1
    };
    let mut is_isle = canon::U8a::new(gw * gh);
    // a ferry is the only way over when the world has no Boat, so the fare must fit in the pouch
    if s.islands > 0 && ctx.has_ocean && (ctx.has_boat || s.ferry_fare <= ctx.items.get(ItemId::Rupees.name()).unwrap().base_cap.unwrap_or(0)) {
        let mut coast: IndexMap<i64, Vec<usize>> = IndexMap::new();
        for (r, screens) in part.regions.iter().enumerate() {
            if themes[r].elev > 2.0 || (screens.len() <= 1 && part.regions.len() > 1) {
                continue;
            }
            let mut seas: IndexSet<i64> = IndexSet::new();
            for &sc in screens {
                for t in neighbours(gw, gh, sc) {
                    if fill.kind[t] == FILL::OCEAN {
                        seas.insert(fill.of[t] as i64);
                    }
                }
            }
            for &f in seas.iter() {
                coast.entry(f).or_default().push(r);
            }
        }
        let mut irng = Rng::new(child_seed(seed, "isles"));
        let isles: Vec<Vec<usize>> = carve_islands(&mut irng, gw, gh, &part.cell, &fill, s.islands as usize, s.island_size as usize).into_iter().filter(|sc| coast.contains_key(&sea_of(&fill, sc))).collect();
        let first = part.regions.len();
        let names = irng.shuffle(ISLAND_NAMES);
        for (k, screens) in isles.iter().enumerate() {
            let f = sea_of(&fill, screens);
            for &r in coast.get(&f).unwrap() {
                sea_pairs.push((first + k, r, f as usize));
            }
            for j in 0..k {
                if sea_of(&fill, &isles[j]) == f {
                    sea_pairs.push((first + k, first + j, f as usize));
                }
            }
            let look = *irng.pick(ISLAND_BIOMES);
            let b = BIOMES.iter().find(|x| x.id == look).unwrap();
            themes.push(Theme { biome: b.id, elev: 1.0, name: nth_name(&names, k), color: b.color.into() });
        }
        for screens in &isles {
            for &sc in screens {
                is_isle[sc] = 1;
                let li = fill.of[sc] as usize;
                fill.list[li].screens.retain(|&x| x != sc);
                fill.kind[sc] = FILL::LAND;
                fill.of[sc] = -1;
            }
        }
        part = add_regions(&part, &isles);
    }
    let game = hnode(&mut ctx, "game", HKind::Game, "Poosheen Adventures", seed, HMeta::default());
    let lay = Layout {
        seed,
        gw,
        gh,
        land: land.clone(),
        fill: fill.clone(),
        part: part.clone(),
        is_isle,
        entry_region,
        min_bank,
        themes: RefCell::new(themes),
        used_names: RefCell::new(used_names),
        taken: RefCell::new(taken),
        game,
    };

    // 2. a portal payload spawns a stacked world that lines up with the region it starts from
    // 2a. built places: see `built_places`
    let built = RefCell::new(Built::default());
    let mut portal = |ctx: &mut Ctx, region: RegionId, p| on_portal(&lay, ctx, region, p);
    let mut after = |ctx: &mut Ctx, si: usize, lg: &crate::lockgraph::LockGraphOutput| built_places(&lay, &built, ctx, si, lg);
    let theme = |i: usize| lay.themes.borrow()[i].clone();
    let boat: Option<String> = if ctx.has_boat { Some(ItemId::Boat.key()) } else { None };
    let over = build_stack(
        &mut ctx,
        StackSpec {
            id: "over".into(),
            kind: pcore::types::DimKind::Overworld,
            name: "Overworld".into(),
            stack: 0,
            part: part.clone(),
            seed: child_seed(seed, "overw"),
            payloads: plan.over.clone(),
            after_graph: Some(&mut after),
            entry_region,
            entry_caps: vec![],
            entry_payloads: plan.gifts,
            theme: &theme,
            on_portal: &mut portal,
            rivers: Some(rivers),
            fill: Some(fill),
            sea: if sea_pairs.is_empty() { None } else { Some(SeaSpec { pairs: sea_pairs, needs: boat }) },
        },
    )?;
    let children: Vec<HId> = ctx.stacks.iter().map(|st| st.hnode).collect();
    ctx.node_mut(game).children = children;
    let built = built.into_inner();
    let (start, mut locs) = after_over(&lay, &mut ctx, &plan, over, built)?;

    let graph = graph_of(&ctx, &locs);
    if !solve(&graph, &ctx.items, &SolveOpts::default()).ok {
        return Err("tree not solvable".into());
    }
    add_loops(&mut ctx, &mut Rng::new(child_seed(seed, "loops")), &mut locs, over);
    finish_tree(game, &mut ctx);
    Ok(Blueprint { ctx, plan, tree: game, graph_locs: locs, start })
}
