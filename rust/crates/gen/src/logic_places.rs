//! Port of `demo/src/gen/logic.ts`, part 2 (of `buildBlueprint`): the stacked worlds a portal
//! spawns (`onPortal`), the built places (`builtPlaces`), and everything placed once the overworld
//! exists: docks, the village, the castle keep and the town's houses, secrets, time of day, enemies, NPCs.

use content::ItemId;
use pcore::types::{BiomeId, PlaceStyle};
use indexmap::{IndexMap, IndexSet};
use content::{biome, gate, under_biome, NameSet, ENEMIES, KEEP_FORMS, NPC_NAMES, TOWN_LINES, WEAPONS};
use pcore::req::{all, at, req_items, use_, NONE};
use pcore::rng::{child_seed, Rng};
use pcore::settings::{count, layer_screens, nearest, SettingKey};
use pcore::types::{CheckKind, DimKind, GateKind, HEdge, ItemKey, Loc, Npc, NpcStage, ObjKind, Phase, Req};
use std::cell::RefCell;
use std::collections::HashSet;

use crate::blueprint::{Ctx, EdgeExtra, Feature, ObjTpl, PId, PayloadKind, RegionId, SubWorld};
use crate::dungeon::{lower_first, single_room};
use crate::lockgraph::LockGraphOutput;
use crate::logic::{bank_themes, centre, connected, kin_stem, mean_level, roomy_banks, Layout};
use crate::npcs::add_npcs;
use crate::places::place_item;
use crate::plan::Plan;
use crate::regions::{build_stack, local_source, StackSpec, Theme};
use crate::spatial::{grow_regions, neighbours, split_by_rivers, trace_rivers, GrowOpts, River, FILL};

/// The castles and the towns, once `builtPlaces` chose them: as many as their densities give this
/// map and the land has sites for, none included. The first town is the one near the start, where
/// the quests that ask for a town go.
#[derive(Default)]
pub(crate) struct Built {
    pub castles: Vec<RegionId>,
    pub towns: Vec<RegionId>,
}

/// 2. a portal payload spawns a stacked world that lines up with the region it starts from
pub(crate) fn on_portal(lay: &Layout, ctx: &mut Ctx, region: RegionId, p: PId) -> Result<(), String> {
    let s = ctx.settings.clone();
    let pl = ctx.payloads[p].clone();
    let data = pl.data.clone().unwrap();
    let kind = data.world.unwrap();
    let kname = if kind == SubWorld::Under { "under" } else { "sky" };
    let (gw, gh, seed) = (lay.gw, lay.gh, lay.seed);
    let mut prng = Rng::new(child_seed(seed, kname));
    let cave_levels = (kind == SubWorld::Under && s.cave_heights).then(|| {
        ctx.landscape
            .as_ref()
            .map_or_else(|| crate::pre_region::screen_levels(lay.terrain_seed, gw, gh, &lay.rect, true), |t| t.cave_levels.clone())
    });
    let sites = &lay.part.regions[region.idx];
    let mut seed_screen = *prng.pick(sites);
    if let Some(levels) = &cave_levels {
        let relief = |sc| neighbours(gw, gh, sc).into_iter().map(|j| i8::abs_diff(levels[j], levels[sc])).max().unwrap_or(0);
        for &sc in sites { if relief(sc) > relief(seed_screen) { seed_screen = sc; } }
    }
    // an island is too small to carry a whole world on its back: what starts there runs on under (or over) the sea
    let anywhere = |_: usize| true;
    let mainland = |sc: usize| lay.mainland(sc);
    let is_land: &dyn Fn(usize) -> bool = if lay.is_isle[seed_screen] != 0 { &anywhere } else { &mainland };
    let size = layer_screens(&s, if kind == SubWorld::Under { SettingKey::UnderworldCoverage } else { SettingKey::SkyCoverage });
    // (the sky: a cloud island for every sixteen screens or so, two at least)
    let max_regions = (if kind == SubWorld::Under { nearest(&s, SettingKey::CaveSystemDensity).max(1) } else { (size / 16).max(2) }).min((size / 3).max(1)) as i32;
    let mut sub = grow_regions(&mut prng, gw, gh, 1, GrowOpts { budget: Some(size as usize), seeds: Some(vec![seed_screen]), allowed: Some(is_land), levels: cave_levels.as_deref() });
    let mut i = 0;
    while i < 6 && max_regions > 1 {
        // (from a fifth of the most there may be, two at least: the standard layer's two to ten.
        // A larger layer is cut as finely, not into anything from two pieces up)
        let n = prng.range(max_regions.min(2).max((f64::from(max_regions) / 5.0).round() as i32), max_regions) as usize;
        let budget = prng.range(size as i32 - 1, size as i32 + 1).max(2) as usize;
        let try_p = grow_regions(&mut prng, gw, gh, n, GrowOpts { budget: Some(budget), seeds: Some(vec![seed_screen]), allowed: Some(is_land), levels: cave_levels.as_deref() });
        // A cave screen also contains its rim and entrances. When splitting
        // a small footprint, keep enough neighbouring floor for both rooms.
        let room_for_places = kind != SubWorld::Under || try_p.regions.iter().all(|cells| cells.len() >= 2);
        if room_for_places && connected(&try_p) {
            sub = try_p;
            break;
        }
        i += 1;
    }
    // (what lies above each region named so far: a cave system beside one below the same biome shares its stem)
    let mut above_of: Vec<BiomeId> = Vec::new();
    let mut names_so_far: Vec<String> = Vec::new();
    let mut theme = |idx: usize| -> Theme {
        if kind == SubWorld::Sky {
            // every cloud island a name of its own
            let names = biome(BiomeId::Sky).and_then(|b| b.names.as_ref()).expect("the sky has names");
            return Theme { biome: BiomeId::Sky, elev: 0.0, name: ctx.names.name(&format!("sky.{idx}"), names, None), color: "#dfe9ff".into() };
        }
        // what lies above decides what the cave is like: lakes flood it, mountains fill it with crystal
        let mut count: IndexMap<BiomeId, usize> = IndexMap::new();
        for &sc in &sub.regions[idx] {
            let c = lay.part.cell[sc];
            let b = if c < 0 { BiomeId::Beach } else { lay.themes.borrow()[c as usize].biome };
            *count.entry(b).or_default() += 1;
        }
        // (the first of the most common: a stable sort by count, descending)
        let mut above: Option<(BiomeId, usize)> = None;
        for (&b, &n) in &count {
            if above.is_none_or(|a| n > a.1) {
                above = Some((b, n));
            }
        }
        let above = above.unwrap().0;
        let u = under_biome(above).unwrap();
        above_of.push(above);
        let kin = kin_stem(&ctx.names, &sub, idx, &names_so_far, |o| above_of[o] == above);
        let name = ctx.names.name(&format!("under.{idx}"), &u.names, kin.as_deref());
        names_so_far.push(name.clone());
        let elev = cave_levels.as_ref().map_or(0.0, |levels| mean_level(levels, &sub.regions[idx]));
        Theme { biome: u.id, elev, name, color: u.color.into() }
    };
    let whole: Vec<Theme> = (0..sub.regions.len()).map(&mut theme).collect();
    drop(theme);
    // rivers run through the underworld too; a cave system cut in two by one becomes two banks
    let cave_rivers = count(&s, SettingKey::CaveRiverDensity, lay.terrain_seed) as usize;
    let under = kind == SubWorld::Under && cave_rivers > 0;
    let sub_rivers: Vec<River> = if under {
        let elev = |r: usize| whole[r].elev;
        let accept = |rs: &[River]| roomy_banks(&sub, lay.min_bank, 1.0, rs);
        trace_rivers(&mut Rng::new(child_seed(seed, "caverivers")), &sub, &elev, cave_rivers, Some(&accept), None)
    } else {
        vec![]
    };
    let sub_cut = split_by_rivers(&sub, &sub_rivers);
    let entry = sub_cut.part.cell[seed_screen] as usize;
    let mut sub_themes = bank_themes(gw, &mut ctx.names, &sub, &sub_cut, &whole, entry);
    if let Some(levels) = &cave_levels {
        for (theme, screens) in sub_themes.iter_mut().zip(&sub_cut.part.regions) {
            theme.elev = mean_level(levels, screens);
        }
    }
    let entry_payloads = usize::from(prng.chance(0.5));
    let mut nested = |_: &mut Ctx, _: RegionId, _: PId| -> Result<(), String> { Err("nested portal".into()) };
    let sub_theme = |i: usize| sub_themes[i].clone();
    let down = kind == SubWorld::Under;
    let si = build_stack(
        ctx,
        StackSpec {
            id: kname.into(),
            kind: if down { DimKind::Underworld } else { DimKind::Sky },
            name: if down { "Underworld" } else { "Sky" }.into(),
            stack: if down { -1 } else { 1 },
            part: sub_cut.part.clone(),
            seed: child_seed(seed, &format!("{kname}w")),
            payloads: data.inner.clone().unwrap(),
            entry_region: entry,
            entry_caps: pl.caps.clone().unwrap_or_default(),
            entry_payloads,
            theme: &sub_theme,
            on_portal: &mut nested,
            rivers: Some(sub_rivers),
            fill: None,
            sea: None,
            after_graph: None,
        },
    )?;
    let sh = ctx.stacks[si].hnode;
    ctx.node_mut(sh).entry_caps = pl.caps.clone().unwrap_or_default();
    let needs = ctx.rnode(region).needs.clone();
    ctx.node_mut(sh).needs = needs;
    let first = RegionId { stack: si, idx: entry };
    let (rid, fid) = (ctx.region(region).id.clone(), ctx.region(first).id.clone());
    let e = ctx.edge(&rid, &fid, NONE, GateKind::Portal, EdgeExtra::default());
    let (style, label) = if down { (PlaceStyle::StairsDown, "Stairs to the Underworld") } else { (PlaceStyle::Beanstalk, "Beanstalk to the Sky") };
    ctx.region_mut(region).feats.push(Feature::Vertical { edge_id: e.id, style, label: label.into(), req: NONE, other: first, optional: None });
    ctx.node_mut(lay.game).edges.push(HEdge { a: "over".into(), b: kname.into(), req: NONE, gate: GateKind::Portal, one_way: None });
    Ok(())
}

/// The names of a region that is built (the castle, the town).
fn built_names(id: BiomeId) -> &'static NameSet {
    biome(id).and_then(|b| b.names.as_ref()).expect("a built region has names")
}

/// 2a. built places. Once the graph says what goes where, one region becomes the castle (the one
///     that holds the Sealed Sanctum if it can, else the deepest) and an early one becomes the town.
pub(crate) fn built_places(lay: &Layout, built: &RefCell<Built>, ctx: &mut Ctx, si: usize, lg: &LockGraphOutput) {
    let s = ctx.settings.clone();
    let gw = lay.gw;
    let part = &lay.part;
    let fits = |ctx: &Ctx, r: RegionId, screens: usize| {
        let reg = ctx.region(r);
        !reg.barren && reg.idx != lay.entry_region && lay.is_isle[part.regions[reg.idx][0]] == 0 && part.regions[reg.idx].len() >= screens
    };
    let become_ = |ctx: &mut Ctx, r: RegionId, biome: BiomeId, name: &str, color: &str| {
        let reg = ctx.region_mut(r);
        reg.biome = biome;
        reg.name = name.into();
        reg.color = color.into();
        let id = reg.id.clone();
        let n = ctx.rnode(r);
        n.name = name.into();
        n.meta.biome = Some(biome);
        ctx.locs.get_mut(&id).unwrap().name = name.into();
        let mut th = lay.themes.borrow_mut();
        th[r.idx] = Theme { biome, name: name.into(), color: color.into(), ..th[r.idx].clone() };
    };
    let tier = |ctx: &Ctx, r: RegionId| lg.tier.get(&ctx.region(r).id).copied().unwrap_or(0);
    let regions: Vec<RegionId> = (0..ctx.stacks[si].regions.len()).map(|idx| RegionId { stack: si, idx }).collect();
    // A further castle or town stands as far as the land allows from those already chosen (in
    // screens, between the regions' middles), so a large map's are spread over it.
    let apart = |ctx: &Ctx, r: RegionId, chosen: &[RegionId]| {
        let (x, y) = centre(gw, &part.regions[ctx.region(r).idx]);
        chosen.iter().map(|&c| centre(gw, &part.regions[ctx.region(c).idx])).map(|(cx, cy)| (x - cx).hypot(y - cy)).fold(f64::INFINITY, f64::min)
    };
    // (the first of the farthest: of two as far, `better` decides)
    let farthest = |ctx: &Ctx, cands: &[RegionId], chosen: &[RegionId], better: &dyn Fn(&Ctx, RegionId) -> usize| {
        let mut best: Option<(f64, usize, RegionId)> = None;
        for &r in cands.iter().filter(|r| !chosen.contains(r)) {
            let key = (apart(ctx, r, chosen), better(ctx, r));
            if best.is_none_or(|(d, b, _)| key.0 > d || key.0 == d && key.1 > b) {
                best = Some((key.0, key.1, r));
            }
        }
        best.map(|(_, _, r)| r)
    };
    let mut castles: Vec<RegionId> = Vec::new();
    let wanted = count(&s, SettingKey::CastleDensity, lay.terrain_seed) as usize;
    if wanted > 0 {
        // a castle's walls are three tiles thick at the sides and four above and below, on both sides
        // of the yard: it needs to be two screens deep everywhere, so every screen of the region must lie
        // in a block of 2 x 2 of its screens. A world with no region that has such a block has no castle.
        let fat = |r: RegionId| {
            // (on the landscape: best a yard wide enough for towers out of the wall, else any yard,
            // which is a plain ring with its corners for towers)
            if let Some(t) = ctx.landscape.as_ref() {
                let yard = t.yards[r.idx];
                return (yard.is_some_and(|(_, _, side)| side >= crate::landscape::castle::TOWERED), yard.is_some());
            }
            let own: HashSet<usize> = part.regions[r.idx].iter().copied().collect();
            let block = |sc: usize| {
                [0i64, -1, -(gw as i64), -(gw as i64) - 1].iter().any(|&o| {
                    let t = sc as i64 + o;
                    if t < 0 {
                        return false;
                    }
                    let t = t as usize;
                    t % gw < gw - 1 && own.contains(&t) && own.contains(&(t + 1)) && own.contains(&(t + gw)) && own.contains(&(t + gw + 1))
                })
            };
            let all = own.iter().all(|&x| block(x));
            let some = own.iter().any(|&x| block(x));
            (all, some)
        };
        // (best a region that is such a block all over; else one that has such a block somewhere, whose
        // yard is there and whose narrower parts are mostly wall)
        // Native regions own individual tiles. The measured level yard already
        // covers the footprint, even if it straddles several partial screens.
        let min_screens = if ctx.landscape.is_some() { 1 } else { 4 };
        let sites: Vec<RegionId> = regions.iter().copied().filter(|&r| fits(ctx, r, min_screens)).collect();
        let best: Vec<RegionId> = sites.iter().copied().filter(|&r| fat(r).0).collect();
        let fair: Vec<RegionId> = sites.iter().copied().filter(|&r| fat(r).1).collect();
        // the first: the one that holds the Sealed Sanctum if it can, else the deepest
        let mut cands = if best.is_empty() { fair.clone() } else { best.clone() };
        let mut first = cands.iter().copied().find(|&r| lg.assign.get(&ctx.region(r).id).unwrap().iter().any(|&p| ctx.payloads[p].kind == PayloadKind::Sanctum));
        if first.is_none() {
            cands.sort_by_key(|&r| std::cmp::Reverse(tier(ctx, r)));
            first = cands.first().copied();
        }
        castles.extend(first);
        // the others: the best sites before the fair ones, each as far from the rest as it can be
        let deeper = |ctx: &Ctx, r: RegionId| tier(ctx, r) as usize;
        while !castles.is_empty() && castles.len() < wanted {
            let Some(next) = farthest(ctx, &best, &castles, &deeper).or_else(|| farthest(ctx, &fair, &castles, &deeper)) else { break };
            castles.push(next);
        }
        for (k, &c) in castles.iter().enumerate() {
            let key = if k == 0 { "castle".to_owned() } else { format!("castle{k}") };
            let name = ctx.names.name(&key, built_names(BiomeId::Castle), None);
            become_(ctx, c, BiomeId::Castle, &name, "#b9b4c6");
            ctx.region_mut(c).blocky = Some(true);
        }
    }
    let mut towns: Vec<RegionId> = Vec::new();
    let wanted = count(&s, SettingKey::TownDensity, lay.terrain_seed) as usize;
    if wanted > 0 {
        let sites: Vec<RegionId> = regions.iter().copied().filter(|&r| {
            if castles.contains(&r) || ctx.region(r).biome == BiomeId::Lake {
                return false;
            }
            if ctx.landscape.is_some() {
                // Houses occupy small local pads. An upland village can fit on
                // a terrace even when the region spans several storeys.
                fits(ctx, r, 2)
            } else {
                fits(ctx, r, 4) && ctx.region(r).elev <= 2.0
            }
        }).collect();
        // the first: near the start, and of the regions that are, the roomiest
        let mut cands = sites.clone();
        if let Some(nearest) = cands.iter().map(|&r| tier(ctx, r)).min() {
            cands.retain(|&r| tier(ctx, r) <= nearest + 1);
        }
        // (on the native terrain a region's screens say little of its room: a shore round ponds can
        // span as many as a meadow, so the walkable ground that the houses and townsfolk need decides)
        let room = |ctx: &Ctx, r: RegionId| ctx.landscape.as_ref().map_or(part.regions[r.idx].len(), |t| t.room[r.idx]);
        cands.sort_by_key(|&r| std::cmp::Reverse(room(ctx, r)));
        towns.extend(cands.first().copied());
        // the others: each as far from the towns and castles there are as it can be
        while !towns.is_empty() && towns.len() < wanted {
            let taken: Vec<RegionId> = towns.iter().chain(&castles).copied().collect();
            let Some(next) = farthest(ctx, &sites, &taken, &room) else { break };
            towns.push(next);
        }
        for (k, &t) in towns.iter().enumerate() {
            let key = if k == 0 { "town".to_owned() } else { format!("town{k}") };
            let name = ctx.names.name(&key, built_names(BiomeId::Town), None);
            become_(ctx, t, BiomeId::Town, &name, "#e0b98a");
        }
    }
    *built.borrow_mut() = Built { castles, towns };
}

fn spot(obj: ObjTpl) -> Feature {
    Feature::Spot { obj }
}

/// Everything after the overworld is built, up to the logic graph: returns the start region and
/// the zones as the graph lists them.
pub(crate) fn after_over(lay: &Layout, ctx: &mut Ctx, plan: &Plan, over: usize, built: Built) -> Result<(RegionId, Vec<Loc>), String> {
    let s = ctx.settings.clone();
    let (gw, gh, seed, part, fill) = (lay.gw, lay.gh, lay.seed, &lay.part, &lay.fill);
    let over_regions: Vec<RegionId> = (0..ctx.stacks[over].regions.len()).map(|idx| RegionId { stack: over, idx }).collect();
    for &r in &over_regions {
        if lay.is_isle[part.regions[r.idx][0]] != 0 {
            ctx.rnode(r).meta.island = Some(true);
        }
    }
    let start = RegionId { stack: over, idx: lay.entry_region };
    let start_id = ctx.region(start).id.clone();
    ctx.start = start_id.clone();
    let regions: Vec<RegionId> = ctx.stacks.iter().enumerate().flat_map(|(si, st)| (0..st.regions.len()).map(move |idx| RegionId { stack: si, idx })).collect();
    let roomy: Vec<RegionId> = regions.iter().copied().filter(|&r| !ctx.region(r).barren).collect();

    // 2b. the sea: regions on a coast may get a dock. With the Boat every dock on a sea is one
    //     hop from the others; a ferryman does the same for a fare. (Built by the tile pass, and
    //     only where a pier fits, so these are extra routes and never part of the tree.)
    if ctx.has_boat || (s.ferries > 0.0 && s.ferry_fare <= ctx.items.get(ItemId::Rupees.name()).unwrap().base_cap.unwrap_or(0)) {
        let mut drng = Rng::new(child_seed(seed, "docks"));
        for &r in &over_regions {
            if ctx.region(r).barren {
                continue;
            }
            let mut seas: IndexSet<usize> = IndexSet::new();
            for &sc in &part.regions[r.idx] {
                for t in neighbours(gw, gh, sc) {
                    if fill.kind[t] == FILL::OCEAN {
                        seas.insert(fill.of[t] as usize);
                    }
                }
            }
            // (a region whose pier already carries the way to an island needs no second one)
            for &f in seas.iter() {
                if drng.chance(s.docks) && !ctx.region(r).feats.iter().any(|x| matches!(x, Feature::Dock { filler, .. } if *filler == f)) {
                    ctx.region_mut(r).feats.push(Feature::Dock { filler: f, edge_id: None, ferry: None });
                }
            }
        }
    }

    // 3. the village: spawn, shop, and a rupee source that needs nothing
    ctx.region_mut(start).feats.push(spot(ObjTpl::new("o.start", ObjKind::Start, "Home (start)")));
    let pots = ctx.source(&start_id, ItemId::Rupees, "Village pots (rupees)", NONE);
    ctx.region_mut(start).feats.push(spot(ObjTpl::source(&pots, "pot", "◆")));
    let shop = single_room(ctx, &format!("{start_id}.shop"), "Village Shop", PlaceStyle::Shop, child_seed(seed, "shop"));
    let se = ctx.edge(&start_id, &shop.entry_loc, NONE, GateKind::Portal, EdgeExtra::default());
    ctx.interiors[shop.interior].entrance_edge = se.id.clone();
    for (ammo, price) in [(ItemId::Bombs, s.price_bombs), (ItemId::Arrows, s.price_arrows)] {
        let label = format!("Shop shelf: {} ({} rupees)", ctx.items.get(ammo.name()).unwrap().name, price);
        let src = ctx.source(&shop.entry_loc, ammo, &label, use_(ItemId::Rupees, Some(price)));
        let icon = ctx.items.get(ammo.name()).unwrap().icon.clone();
        ctx.interiors[shop.interior].rooms[0].objs.push(ObjTpl::source(&src, "pot", &icon));
    }
    let pricey = ctx.check(&shop.entry_loc, ItemId::Heart, CheckKind::Shop, &format!("Shop: heart piece ({} rupees)", s.price_heart), use_(ItemId::Rupees, Some(s.price_heart)));
    ctx.interiors[shop.interior].rooms[0].objs.push(ObjTpl::chest(&pricey));
    ctx.node_mut(shop.node).provides = vec![ItemId::Heart.key()];
    ctx.region_mut(start).feats.push(Feature::Entrance { edge_id: se.id, style: PlaceStyle::Shop, label: "Village Shop".into(), req: NONE, interior: shop.interior });
    ctx.rnode(start).children.push(shop.node);

    // 3b. the castles' keeps and the towns' houses
    let mut lived = Rng::new(child_seed(seed, "lived"));
    for (ci, &big) in built.castles.iter().enumerate() {
        if !ctx.region(big).feats.iter().any(|f| matches!(f, Feature::Entrance { style: PlaceStyle::Sanctum, .. })) {
            // no sanctum to be its keep: the keep is a hall with the royal treasury in it
            let (bid, bname) = (ctx.region(big).id.clone(), ctx.region(big).name.clone());
            let stem = ctx.names.stem_of(&bname).unwrap_or(&bname).to_owned();
            // (the first castle's keys are the only castle's of old; each further one has its own)
            let key = if ci == 0 { "keep".to_owned() } else { format!("keep{ci}") };
            let name = ctx.names.name_with(&key, &[&stem], KEEP_FORMS, None);
            let keep = single_room(ctx, &format!("{bid}.keep"), &name, PlaceStyle::Dungeon, child_seed(seed, &key));
            let e = ctx.edge(&bid, &keep.entry_loc, NONE, GateKind::Portal, EdgeExtra::default());
            ctx.interiors[keep.interior].entrance_edge = e.id.clone();
            let c = ctx.check(&keep.entry_loc, ItemId::Heart, CheckKind::Chest, "Royal treasury (heart piece)", NONE);
            ctx.interiors[keep.interior].rooms[0].objs.push(ObjTpl::chest(&c));
            ctx.node_mut(keep.node).provides = vec![ItemId::Heart.key()];
            let label = ctx.interiors[keep.interior].name.clone();
            ctx.region_mut(big).feats.push(Feature::Entrance { edge_id: e.id, style: PlaceStyle::Dungeon, label, req: NONE, interior: keep.interior });
            ctx.rnode(big).children.push(keep.node);
        }
    }
    // Somebody lives in a few houses of every town, for as long as there are names nobody has yet:
    // the first has a chest, the others pots. The rest of a town's houses are closed.
    let free: Vec<&str> = NPC_NAMES.iter().copied().filter(|n| !ctx.npcs.iter().any(|p| p.name == *n)).collect();
    let names = lived.shuffle(&free);
    let lines = lived.shuffle(TOWN_LINES);
    // (townsfolk and their homes are numbered through all the towns)
    let mut lived_in = 0usize;
    for &burg in &built.towns {
        let homes = (s.town_houses as usize).min(3).min(names.len() - lived_in).min(part.regions[burg.idx].len() / 2);
        let (bid, bdim) = (ctx.region(burg).id.clone(), ctx.stacks[burg.stack].id.clone());
        for house in 0..s.town_houses as usize {
            if house >= homes {
                ctx.region_mut(burg).feats.push(Feature::House);
                continue;
            }
            // a few houses can be entered: somebody lives there, and keeps pots or a little treasure
            let k = lived_in;
            lived_in += 1;
            let who = names[k];
            let home = single_room(ctx, &format!("{bid}.home{k}"), &format!("{who}'s house"), PlaceStyle::House, child_seed(seed, &format!("home{k}")));
            let e = ctx.edge(&bid, &home.entry_loc, NONE, GateKind::Portal, EdgeExtra::default());
            ctx.interiors[home.interior].entrance_edge = e.id.clone();
            if house == 0 {
                let c = ctx.check(&home.entry_loc, ItemId::Heart, CheckKind::Chest, &format!("Chest in {who}'s house (heart piece)"), NONE);
                ctx.interiors[home.interior].rooms[0].objs.push(ObjTpl::chest(&c));
                ctx.node_mut(home.node).provides = vec![ItemId::Heart.key()];
            } else {
                let src = ctx.source(&home.entry_loc, ItemId::Rupees, &format!("{who}'s pots (rupees)"), NONE);
                ctx.interiors[home.interior].rooms[0].objs.push(ObjTpl::source(&src, "pot", "◆"));
            }
            let label = ctx.interiors[home.interior].name.clone();
            ctx.region_mut(burg).feats.push(Feature::Entrance { edge_id: e.id, style: PlaceStyle::House, label, req: NONE, interior: home.interior });
            ctx.rnode(burg).children.push(home.node);
            let stage = NpcStage { when: NONE, loc: bid.clone(), dim: bdim.clone(), x: 0.0, y: 0.0, line: lines[k % lines.len()].into(), offers: vec![], phase: None };
            ctx.npcs.push(Npc { id: format!("town{k}"), name: who.into(), role: "Townsfolk".into(), icon: "☺".into(), color: "#e0b98a".into(), stages: vec![stage] });
        }
    }

    // 4. optional secrets: heart pieces behind ANY tool, so later tools reward backtracking
    for &r in &roomy {
        let mut frng = Rng::new(child_seed(ctx.rnode(r).seed, "filler"));
        if frng.chance(s.secrets) {
            let tools: Vec<ItemKey> = frng.shuffle(&plan.tools).into_iter().take(3).collect();
            place_item(ctx, &mut frng, r, ItemId::Heart, &tools, false, false);
        }
        if r != start && frng.chance(0.4) {
            local_source(ctx, r, ItemId::Rupees);
        }
    }
    // every tool should open something somewhere: a tool no edge asks for gets its own secret alcove
    let mut asked: HashSet<ItemKey> = HashSet::new();
    for e in &ctx.edges {
        req_items(&e.req, &mut asked);
    }
    let mut drng = Rng::new(child_seed(seed, "dead"));
    for t in if s.every_tool_used { plan.tools.clone() } else { vec![] } {
        let Some(g) = gate(&t) else { continue };
        if t == ItemId::Sundial && !s.time_doors {
            continue;
        }
        if asked.contains(&t) || g.spends.as_ref().is_some_and(|sp| asked.contains(sp)) {
            continue;
        }
        let r = *drng.pick(&roomy);
        place_item(ctx, &mut drng, r, ItemId::Heart, std::slice::from_ref(&t), false, true);
    }
    // time of day only matters if the player can ever reach the other half of it
    let time_ok = s.time_flows || plan.tools.iter().any(|t| t == ItemId::Sundial);
    let mut trng = Rng::new(child_seed(seed, "time"));
    if time_ok {
        // moonlit and sunlit chests: some secrets only show themselves at one time of day
        for &r in &roomy {
            for fi in 0..ctx.region(r).feats.len() {
                let check_id = match &ctx.region(r).feats[fi] {
                    Feature::Spot { obj } | Feature::Pocket { obj, .. } => obj.check_id.clone(),
                    _ => continue,
                };
                let Some(ci) = check_id.and_then(|id| ctx.checks.iter().position(|k| k.id == id)) else { continue };
                if ctx.checks[ci].item != ItemId::Heart || ctx.checks[ci].kind != CheckKind::Chest || !trng.chance(s.time_chests) {
                    continue;
                }
                let phase = if trng.chance(0.7) { Phase::Night } else { Phase::Day };
                let c = &mut ctx.checks[ci];
                c.req = all(vec![c.req.clone(), at(phase)]);
                c.label = format!("{} {}", if phase == Phase::Night { "Moonlit" } else { "Sunlit" }, lower_first(&c.label));
                let label = c.label.clone();
                if let Feature::Spot { obj } | Feature::Pocket { obj, .. } = &mut ctx.region_mut(r).feats[fi] {
                    obj.label = label;
                    obj.phase = Some(phase);
                }
            }
        }
        if s.time_shop {
            for src in ctx.sources.iter_mut() {
                if src.loc == shop.entry_loc {
                    src.req = all(vec![at(Phase::Day), src.req.clone()]);
                }
            }
            let c = ctx.check_mut(&pricey.id);
            c.req = all(vec![at(Phase::Day), c.req.clone()]);
            ctx.interiors[shop.interior].name = "Village Shop (open by day)".into();
        }
    }
    // enemies: they roam regions, and beating them is a renewable source of what they drop
    let fight: Option<Req> = WEAPONS.iter().find(|&&w| plan.tools.iter().any(|t| *t == w)).and_then(|&w| content::fight(w)).map(|(req, _)| req);
    for &r in &roomy {
        let mut erng = Rng::new(child_seed(ctx.rnode(r).seed, "enemies"));
        let (rid, biome) = (ctx.region(r).id.clone(), ctx.region(r).biome);
        let pool: Vec<_> = ENEMIES.iter().filter(|e| e.roams(biome) && (!(e.night || e.day) || (time_ok && s.time_creatures > 0.0))).collect();
        let screens = ctx.stacks[r.stack].part.regions[r.idx].len() as f64;
        let count = ((screens * 0.7 * s.enemies * if r == start { 0.4 } else { 1.0 }) + 0.5).floor().min(16.0);
        let mut seen: HashSet<String> = HashSet::new();
        let mut k = 0usize;
        while (k as f64) < count && !pool.is_empty() {
            let e = *erng.weighted(&pool, |x| x.weight * if x.night || x.day { s.time_creatures } else { 1.0 });
            let phase = if e.night {
                Some(Phase::Night)
            } else if e.day {
                Some(Phase::Day)
            } else {
                None
            };
            let obj = ObjTpl { enemy: Some(e.creature.name().into()), icon: Some(e.icon.into()), phase, ..ObjTpl::new(format!("o.en.{rid}.{k}"), ObjKind::Enemy, e.name) };
            ctx.region_mut(r).feats.push(spot(obj));
            k += 1;
            let tag = format!("{}{}", e.drops, match phase {
                Some(Phase::Night) => "night",
                Some(Phase::Day) => "day",
                None => "",
            });
            let Some(fight) = &fight else { continue };
            if seen.contains(&tag) {
                continue;
            }
            seen.insert(tag);
            let label = format!("{} ({})", e.plural, ctx.items.get(e.drops.name()).unwrap().name.to_lowercase());
            let req = match phase {
                Some(ph) => all(vec![fight.clone(), at(ph)]),
                None => fight.clone(),
            };
            ctx.source(&rid, e.drops, &label, req);
            ctx.sources.last_mut().unwrap().enemy = Some(e.creature.name().into());
        }
    }
    // home should look like a village
    for _ in 0..s.village {
        ctx.region_mut(start).feats.push(Feature::House);
    }
    add_npcs(ctx, &mut Rng::new(child_seed(seed, "npc")), plan, &regions, start, built.towns.first().copied())?;
    // the region graph's dead ends hold something worth the walk (see `slots`)
    crate::slots::fill_region_slots(ctx);
    // and a region with nothing to find may have a grotto
    crate::grottos::fill_quiet_regions(ctx);

    let locs = ctx.locs.iter().map(|(id, l)| Loc { id: id.clone(), name: l.name.clone(), hnode: l.hnode.clone(), dim: l.dim.clone(), x: 0.0, y: 0.0 }).collect();
    Ok((start, locs))
}
