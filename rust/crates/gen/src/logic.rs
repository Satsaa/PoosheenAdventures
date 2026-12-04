//! Port of `demo/src/gen/logic.ts`: seed -> blueprint (logic graph + features to realise). No tiles yet.
//! Split by size: the shape of the world and its regions are here; what is placed in them once
//! the graph is known (built places, sub-worlds, the village, secrets, enemies) is in
//! `logic_places.rs`; loops and the report up the tree in `logic_loops.rs`.

use content::ItemId;
use std::collections::{HashMap, HashSet};
use content::{filler_names, BASE_ITEMS, BIOMES};
use pcore::rng::{child_seed, Rng};
use pcore::settings::GenSettings;
use pcore::solver::{solve, SolveOpts};
use pcore::types::{HKind, HMeta, Loc, LogicGraph, WorldShape};
use std::cell::RefCell;

use crate::blueprint::{hnode, Ctx, HId, RegionId};
use crate::logic_loops::{add_loops, finish_tree};
use crate::logic_places::{after_over, built_places, on_portal, Built};
use crate::plan::{make_plan, Plan};
use crate::regions::{build_stack, SeaSpec, StackSpec, Theme};
use crate::spatial::{split_by_rivers, Fill, Partition, Rect, River, Split, FILL};

/// `{ ctx, plan, tree, graph, start }`. The TS `graph` shares its `edges`, `checks` and `sources`
/// arrays with `ctx` and has its own `locs` (copied when it was made, before the loops were added;
/// the tile pass adds its zones to it): here those are `graph_locs`, and [`Blueprint::graph`]
/// puts the graph together from them and `ctx`.
#[derive(Clone, Debug)]
pub struct Blueprint {
    pub(crate) terrain_seed: u32,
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

pub(crate) fn mean_level(levels: &[i8], screens: &[usize]) -> f64 {
    let sum: i32 = screens.iter().map(|&sc| i32::from(levels[sc])).sum();
    (f64::from(sum) / screens.len() as f64).round()
}

/// What the rest of `buildBlueprint` shares once the land is laid out (the TS closes over these).
pub(crate) struct Layout {
    pub terrain_seed: u32,
    pub seed: u32,
    pub gw: usize,
    pub gh: usize,
    pub rect: Rect,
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
            let mut k = 0;
            while taken.contains(&name) {
                name = format!("{}, {}", t.name, content::qualified(&format!("{side} bank"), k).to_lowercase());
                k += 1;
            }
            taken.insert(name.clone());
            Theme { name, ..t.clone() }
        })
        .collect()
}

/// `names[k % n]`, told apart by a qualifier from the second round on (`content::qualified`)
pub(crate) fn nth_name(names: &[&str], k: usize) -> String {
    let n = names.len();
    if k < n {
        names[k].to_owned()
    } else {
        content::qualified(names[k % n], k / n - 1)
    }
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
    build_blueprint_on(seed, seed, s, prepare_terrain(seed, s))
}

pub(crate) type PreparedTerrain = std::sync::Arc<crate::landscape::playable::PlayableTerrain>;
pub(crate) fn prepare_terrain(terrain_seed: u32, s: &GenSettings) -> PreparedTerrain {
    std::sync::Arc::new(crate::landscape::playable::PlayableTerrain::new(terrain_seed, s))
}
pub(crate) fn build_blueprint_on(seed: u32, terrain_seed: u32, s: &GenSettings, landscape: PreparedTerrain) -> Result<Blueprint, String> {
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

    let t = &landscape;
    if t.part.regions.iter().any(Vec::is_empty) {
        return Err("The coastline leaves too little land to place the starting region.".into());
    }
    let (gw, gh) = (t.part.gw, t.part.gh);
    let rect = Rect { x0: 0, y0: 0, x1: gw - 1, y1: gh - 1 };
    let land = canon::U8a(t.part.cell.iter().map(|&r| u8::from(r >= 0)).collect());
    let mut fill = t.fill.clone();
    let landlocked = if s.coast_from_seed {
        1.0 - t.bodies.iter().filter(|&&id| id >= 0).count() as f64 / t.bodies.len() as f64
    } else { s.landlocked };
    ctx.shape = WorldShape { landlocked, sea: t.sea.clone() };
    ctx.landscape = Some(landscape.clone());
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
    let plan = make_plan(&mut Rng::new(child_seed(seed, "plan")), &mut ctx)?;
    ctx.has_boat = plan.tools.iter().any(|t| t == ItemId::Boat);

    let mut used_names = HashSet::new();
    let geo_names: HashSet<&str> = t.names.iter().map(String::as_str).collect();
    let themes = t
        .region_types
        .iter()
        .enumerate()
        .map(|(r, &id)| {
            let biome = BIOMES.iter().find(|b| b.id == id).unwrap();
            let names = rng.shuffle(biome.name);
            // The geography names its regions; a repeated name falls back to another of the biome's,
            // never to one the geography gives a region of its own.
            let name = t.names.get(r).filter(|n| !n.is_empty() && !used_names.contains(n.as_str())).cloned().unwrap_or_else(|| {
                names
                    .iter()
                    .find(|n| !used_names.contains(**n) && !geo_names.contains(**n))
                    .map_or_else(|| (0..).map(|k| content::qualified(names[0], k)).find(|n| !used_names.contains(n)).unwrap(), |n| n.to_string())
            });
            used_names.insert(name.clone());
            Theme { biome: id, elev: mean_level(&t.levels, &t.part.regions[r]), name, color: biome.color.into() }
        })
        .collect();
    let sea_pairs = if ctx.has_boat || (s.ferries > 0.0 && s.ferry_fare <= ctx.items.get(ItemId::Rupees.name()).unwrap().base_cap.unwrap_or(0)) {
        t.island_routes.clone()
    } else {
        Vec::new()
    };
    let mut part = t.part.clone();
    let mut is_isle = canon::U8a::new(gw * gh);
    for &(island, mainland, _) in &sea_pairs {
        for &sc in &part.regions[island] {
            is_isle[sc] = 1;
        }
        part.adj.retain(|e| (e.a, e.b) != (island.min(mainland), island.max(mainland)));
    }
    let entry_region = part
        .cell
        .iter()
        .enumerate()
        .filter(|(i, r)| **r >= 0 && is_isle[*i] == 0 && part.regions[**r as usize].len() >= 2)
        .min_by_key(|(i, _)| (i % gw).abs_diff(gw / 2) + (i / gw).abs_diff(gh * 3 / 4))
        .map_or(0, |(_, r)| *r as usize);
    let game = hnode(&mut ctx, "game", HKind::Game, "Poosheen Adventures", seed, HMeta::default());
    let lay = Layout {
        terrain_seed,
        seed,
        gw,
        gh,
        rect,
        land,
        fill: fill.clone(),
        part: part.clone(),
        is_isle,
        entry_region,
        min_bank: 1.0 + f64::from(s.river_width),
        themes: RefCell::new(themes),
        used_names: RefCell::new(used_names),
        taken: RefCell::new(HashSet::new()),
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
            rivers: Some(Vec::new()),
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
    Ok(Blueprint { terrain_seed, ctx, plan, tree: game, graph_locs: locs, start })
}
