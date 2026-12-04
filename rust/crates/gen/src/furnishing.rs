//! Survey spare floor into furnishing slots, then fill the room-use recipe from its biome's data.
//! Each solid placement must preserve local reach; protected motif/object/door tiles and their
//! approaches are never candidates. A pair is transactional so ceremonial rooms stay symmetric.
use crate::blueprint::InteriorBP;
use crate::interior_tiles::{Build, Rect};
use crate::settle::spare;
use content::furnishings::{furnishings, FurniturePool, FurnitureSlot, RoomUse};
use content::{interior, prop, tile, TileIs};
use pcore::rng::{child_seed, Rng};
use pcore::types::ObjKind;
use shape::tileset::{need, tile_ctx};

fn slots(b: &Build, r: Rect, slot: FurnitureSlot) -> Vec<Vec<usize>> {
    let at = |x: i64, y: i64| y as usize * b.dim.w + x as usize;
    let wall = |x, y| tile(b.dim.ground[at(x, y)]).is == TileIs::Wall;
    let sides = |x, y| (wall(x - 1, y) || wall(x + 1, y), wall(x, y - 1) || wall(x, y + 1));
    let spans = match slot {
        FurnitureSlot::BackRow { widths, .. } => widths,
        _ => &[1],
    };
    let mut out = Vec::new();
    for &span in spans {
        for y in r.y0..=r.y1 {
            for x in r.x0..=r.x1 {
                let (edge_x, edge_y) = sides(x, y);
                let fits = match slot {
                    FurnitureSlot::Wall => edge_x || edge_y,
                    FurnitureSlot::Corner => edge_x && edge_y,
                    FurnitureSlot::Center => (2 * x - r.x0 - r.x1).abs() <= 2 && (2 * y - r.y0 - r.y1).abs() <= 2,
                    FurnitureSlot::BackRow { depth, .. } => y > r.y0 && y <= r.y0 + depth as i64 && x > r.x0 && x + span as i64 <= r.x1,
                    FurnitureSlot::Pair => {
                        let opposite = sides(r.x0 + r.x1 - x, y);
                        (edge_x || edge_y) && (opposite.0 || opposite.1) && x < (r.x0 + r.x1) / 2
                    },
                };
                if fits {
                    let mut cells: Vec<_> = (0..span).map(|k| at(x + k as i64, y)).collect();
                    if slot == FurnitureSlot::Pair {
                        cells.push(at(r.x0 + r.x1 - x, y));
                    }
                    out.push(cells);
                }
            }
        }
    }
    out
}

fn fits(b: &Build, i: usize, id: u8) -> bool {
    let p = prop(id).expect("furnishing prop");
    if !b.free(i) || b.dim.deco[i] != 0 || tile(b.dim.ground[i]).is != TileIs::Floor {
        return false;
    }
    // Reserve all puzzle elements, chests and doors, including one tile around each. The Build's
    // taken set also includes stair approaches, anchors and motif crossings/landings.
    let w = b.dim.w;
    if [i - w, i + 1, i + w, i - 1].iter().any(|j| b.taken.contains(&(*j as i64))) {
        return false;
    }
    let ctx = tile_ctx(&b.dim);
    if !p.on.contains(&b.dim.kind) || p.needs.iter().any(|&n| !(need(n).holds)(&ctx, i)) {
        return false;
    }
    !p.solid || spare(&b.dim, i, &|j| b.taken.contains(&(j as i64)))
}

pub(crate) fn furnish(b: &mut Build, bp: &InteriorBP, rects: &[Rect], seed: u32) {
    if bp.furnishing <= 0.0 {
        return;
    }
    let theme = &content::biome(bp.theme).expect("interior biome").interior;
    let default = interior(bp.style).expect("interior style").furnishing;
    for (ri, room) in bp.rooms.iter().enumerate() {
        let kind = if room.objs.iter().any(|o| o.kind == ObjKind::Boss) {
            RoomUse::Boss
        } else if default == RoomUse::Chamber && ri == bp.entry_room {
            RoomUse::Hall
        } else {
            default
        };
        let mut rng = Rng::new(child_seed(child_seed(seed, "furnishing"), &room.loc));
        for recipe in furnishings(kind) {
            let candidates = slots(b, rects[ri], recipe.slot);
            let mut candidates = rng.shuffle(&candidates);
            if let FurnitureSlot::BackRow { depth, .. } = recipe.slot {
                let r = rects[ri];
                candidates.sort_by_key(|s| {
                    let center = (r.x0 + r.x1 - s.len() as i64 + 1) / 2;
                    (
                        std::cmp::Reverse(s.len()),
                        ((s[0] / b.dim.w) as i64 - r.y0 - (depth as i64 + 1) / 2).abs(),
                        ((s[0] % b.dim.w) as i64 - center).abs(),
                    )
                });
            }
            let count = (recipe.count as f64 * bp.furnishing.min(2.0)).ceil() as usize;
            let mut filled = 0;
            for cells in candidates {
                if filled >= count {
                    break;
                }
                let id = match recipe.pool {
                    FurniturePool::Theme => rng.weighted(theme.clutter, |(_, w)| *w).0,
                    FurniturePool::Ceremonial => *rng.pick(theme.ceremonial),
                    FurniturePool::Props(props) => rng.weighted(props, |(_, w)| *w).0,
                };
                let mut placed = Vec::new();
                for &i in &cells {
                    if !fits(b, i, id) {
                        break;
                    }
                    b.dim.deco[i] = id;
                    b.dim.solid[i] = u8::from(prop(id).unwrap().solid);
                    placed.push(i);
                }
                if placed.len() == cells.len() {
                    b.taken.extend(placed.iter().map(|&i| i as i64));
                    filled += 1;
                } else {
                    for i in placed {
                        b.dim.deco[i] = 0;
                        b.dim.solid[i] = 0;
                    }
                }
            }
        }
    }
}
