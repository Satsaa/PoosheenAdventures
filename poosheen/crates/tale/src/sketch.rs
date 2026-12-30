//! A small made-up world, to try tales on before there is a real one, and to test them on many. It only knows
//! general words of the content, never an entry by name.

use crate::facts::{Facts, Lies, Place, PlaceId, Region, Spot, Way, carries};
use content::tale::Site;
use content::{Ability, Content, Ref, Thing};
use core_::{Point, Rng};
use graph::plan::{Bar, Gift};

/// Sides of a region, in tiles.
const SIDE: i32 = 90;

/// A world of `across` by `across` regions.
pub fn world(seed: u64, across: i32, content: &Content) -> Facts {
    let rng = Rng::new(seed).fork("sketch");
    let mut f = Facts {
        seed,
        ..Facts::default()
    };
    let sites: Vec<(Ref<Site>, &Site)> = content.sites.iter().map(|(r, _, s)| (r, s)).collect();
    let tagged = |tag: &str| -> Vec<Ref<Site>> {
        let all = sites.iter().filter(|(r, _)| carries(content, &[*r], tag));
        all.map(|s| s.0).collect()
    };
    let (wild, towns, inner) = (tagged("wild"), tagged("town-site"), tagged("in-town"));
    let choose = |r: &mut Rng, of: &[Ref<Site>], words: &[String]| {
        let weights: Vec<f64> = of
            .iter()
            .map(|s| {
                let s = &content.sites[*s];
                f64::from(s.weight) * s.suits.weigh(|w| words.iter().any(|x| x == w))
            })
            .collect();
        r.weighted(weights).map(|i| of[i])
    };
    for y in 0..across {
        for x in 0..across {
            let mut r = rng.at(x, y);
            let weights: Vec<f64> = content
                .biomes
                .iter()
                .map(|b| f64::from(b.2.weight))
                .collect();
            let Some(b) = r.weighted(weights) else {
                continue;
            };
            let biome = &content.biomes[Ref::new(b as u16)];
            let word = |r: &mut Rng| r.pick(&biome.words).cloned().unwrap_or_default();
            let part = r
                .pick(&biome.parts)
                .and_then(|p| r.fork("part").pick(&p.names).cloned());
            let region = f.regions.len() as u32;
            f.regions.push(Region {
                name: format!("{} {}", word(&mut r), part.unwrap_or_default()),
                words: biome.tags.iter().map(|t| t.0.clone()).collect(),
            });
            let words = f.regions[region as usize].words.clone();
            let mut used = Vec::new();
            let at = |r: &mut Rng| {
                Point::new(
                    x * SIDE + r.below(SIDE as usize) as i32,
                    y * SIDE + r.below(SIDE as usize) as i32,
                )
            };
            // Some landscapes only occur inside another. Give them one of the
            // wild sites while keeping the parent region and its town.
            let mut neighbours = Vec::new();
            let enclave = content.biomes.iter().find_map(|(_, key, inner)| {
                let (hosts, chance) = inner.within.as_ref()?;
                let mut draw = r.fork("within").fork(key);
                if !hosts.iter().any(|w| words.contains(&w.0)) || !draw.chance(f64::from(*chance)) {
                    return None;
                }
                let name = draw.pick(&inner.words)?;
                let part = draw.pick(&draw.fork("part").pick(&inner.parts)?.names)?;
                let index = f.regions.len() as u32;
                f.regions.push(Region {
                    name: format!("{name} {part}"),
                    words: inner.tags.iter().map(|t| t.0.clone()).collect(),
                });
                neighbours.extend(inner.neighbours.iter().map(|t| t.0.clone()));
                Some(index)
            });
            for i in 0..1 + r.poisson(3.2) {
                let region = enclave.filter(|_| i == 0).unwrap_or(region);
                let Some(s) = choose(&mut r, &wild, &f.regions[region as usize].words) else {
                    break;
                };
                let bare = content.sites[s].name.trim_start_matches("the ");
                let mut name = word(&mut r);
                if used.contains(&name) || bare.contains(&name.to_lowercase()) {
                    name = word(&mut r);
                }
                used.push(name.clone());
                let point = at(&mut r);
                place(
                    &mut f,
                    format!("{name} {}", title(bare)),
                    s,
                    region,
                    None,
                    point,
                    (0, 5, 8),
                );
            }
            let first = x == across / 2 && y == across / 2;
            if first || r.chance(0.4) {
                let Some(s) = choose(&mut r, &towns, &words).or_else(|| towns.first().copied())
                else {
                    continue;
                };
                let ends = ["wick", "stead", "ford", "ton", "holm", "thorpe"];
                let name = word(&mut r).replace(' ', "") + r.pick(&ends).copied().unwrap_or("");
                let point = at(&mut r);
                let town = place(&mut f, name, s, region, None, point, (0, 4, 4));
                if !neighbours.is_empty() {
                    f.customs.insert(town, neighbours);
                }
                if first {
                    f.start = town;
                }
                fill(&mut f, town, &inner, content, &mut r.fork("town"));
            }
        }
    }
    join(&mut f, content, &rng);
    f
}

pub(crate) fn title(name: &str) -> String {
    name.split(' ')
        .map(|w| w[..1].to_uppercase() + &w[1..])
        .collect::<Vec<_>>()
        .join(" ")
}

/// `many`: beds, tiles to stand on, tiles for things.
fn place(
    f: &mut Facts,
    name: String,
    sort: Ref<Site>,
    region: u32,
    within: Option<PlaceId>,
    at: Point,
    many: (u8, u16, u16),
) -> PlaceId {
    let id = f.places.len() as u32;
    // Every place has an area to itself here, so that nothing can overlap.
    let row = |y: i32, n: u16| {
        let tiles = 0..i32::from(n);
        tiles
            .map(|x| Spot {
                area: id,
                at: Point::new(x, y),
            })
            .collect()
    };
    f.places.push(Place {
        name,
        sorts: vec![sort],
        region,
        ground: within.unwrap_or(id),
        within,
        at,
        beds: many.0,
        spots: row(0, many.1),
        free: row(1, many.2),
        posts: std::collections::BTreeMap::new(),
        step: None,
    });
    id
}

fn fill(f: &mut Facts, town: PlaceId, inner: &[Ref<Site>], content: &Content, r: &mut Rng) {
    let (region, at) = (f.places[town as usize].region, f.places[town as usize].at);
    let near = |r: &mut Rng| {
        Point::new(
            at.x + r.below(24) as i32 - 12,
            at.y + r.below(24) as i32 - 12,
        )
    };
    for s in inner {
        let site = &content.sites[*s];
        let is = |w: &str| carries(content, &[*s], w);
        let many = if is("home") {
            3 + r.poisson(6.0)
        } else if is("gathering") {
            1
        } else {
            usize::from(r.chance(0.55 * f64::from(site.weight)))
        };
        for _ in 0..many {
            let p = near(r);
            let size = if is("home") {
                let beds = 1 + r.below(5) as u8;
                (beds, u16::from(beds), 2)
            } else if is("outdoors") {
                (0, 10 + r.below(20) as u16, 6)
            } else {
                (0, 4, 5)
            };
            place(f, String::new(), *s, region, Some(town), p, size);
        }
    }
}

/// Ways from the start outward, each hurdle after what it takes, then some more to go round by, and some that
/// are not there yet.
fn join(f: &mut Facts, content: &Content, rng: &Rng) {
    let mut r = rng.fork("ways");
    let apart = |f: &Facts, a: u32, b: u32| f.apart(a, b);
    let mut left: Vec<u32> = (0..f.places.len() as u32)
        .filter(|p| f.places[*p as usize].within.is_none() && *p != f.start)
        .collect();
    left.sort_by(|a, b| {
        apart(f, f.start, *a)
            .total_cmp(&apart(f, f.start, *b))
            .then(a.cmp(b))
    });
    let roads: Vec<Ref<Site>> = content
        .sites
        .iter()
        .filter(|(s, ..)| carries(content, &[*s], "road"))
        .map(|s| s.0)
        .collect();
    let latent: Vec<(Ref<Site>, &Site)> = content
        .sites
        .iter()
        .filter(|(s, ..)| carries(content, &[*s], "latent"))
        .map(|s| (s.0, s.2))
        .collect();
    // Abilities by the thing that brings them; one after the other they come into play.
    let mut coming: Vec<(Ref<Ability>, Ref<Thing>)> = Vec::new();
    for (t, _, thing) in content.things.iter() {
        for a in thing.item.iter().flat_map(|i| &i.grants) {
            if !coming.iter().any(|c| c.0 == *a) {
                coming.push((*a, t));
            }
        }
    }
    for i in (1..coming.len()).rev() {
        let j = r.below(i + 1);
        coming.swap(i, j);
    }
    let mut can: Vec<Ref<Ability>> = Vec::new();
    let mut joined = vec![f.start];
    let give = |f: &mut Facts, t: Ref<Thing>, at: PlaceId, sold: bool| {
        f.gifts.push(Lies {
            what: Gift::Item(t),
            at,
            sold,
        });
    };
    if let Some((a, t)) = coming.pop() {
        can.push(a);
        give(f, t, f.start, false);
    }
    for p in left {
        let from = *joined
            .iter()
            .min_by(|a, b| apart(f, **a, p).total_cmp(&apart(f, **b, p)))
            .unwrap_or(&f.start);
        let bar = if !r.chance(0.3) {
            Bar::Open
        } else if can.len() > 1 && r.chance(0.5) {
            Bar::Can(can[r.below(can.len())])
        } else if let Some((a, t)) = coming.pop() {
            // What is new lies anywhere one can be already; now and then it is for sale.
            let at = joined[r.below(joined.len())];
            let shops: Vec<u32> = (0..f.places.len() as u32)
                .filter(|q| {
                    f.places[*q as usize].within == Some(at) && f.has(content, *q, "shopping")
                })
                .collect();
            let shop = r.pick(&shops).copied().filter(|_| r.chance(0.6));
            give(f, t, shop.unwrap_or(at), shop.is_some());
            can.push(a);
            Bar::Can(a)
        } else {
            Bar::Open
        };
        let sorts = r.pick(&roads).copied().into_iter().collect();
        f.ways.push(Way {
            ends: (from, p),
            from,
            to: p,
            at: None,
            span: None,
            quiet: false,
            bar,
            drop: false,
            secret: false,
            sorts,
            latent: false,
        });
        joined.push(p);
    }
    // Other ways round, and those that come and go.
    let close = |f: &Facts, p: u32, r: &mut Rng| {
        let mut all: Vec<u32> = joined.iter().copied().filter(|q| *q != p).collect();
        all.sort_by(|a, b| apart(f, p, *a).total_cmp(&apart(f, p, *b)).then(a.cmp(b)));
        all.truncate(6);
        r.pick(&all).copied()
    };
    for p in &joined {
        let mut r = r.nth(u64::from(*p));
        if r.chance(0.35)
            && let Some(to) = close(f, *p, &mut r)
        {
            let sorts = r.pick(&roads).copied().into_iter().collect();
            f.ways.push(Way {
                ends: (*p, to),
                from: *p,
                to,
                at: None,
                span: None,
                quiet: false,
                bar: Bar::Open,
                drop: false,
                secret: false,
                sorts,
                latent: false,
            });
        }
        for (s, site) in &latent {
            let fits = |q: u32| site.suits.weigh(|w| f.has(content, q, w)) > 0.0;
            if !fits(*p) || !r.chance(0.3 * f64::from(site.weight)) {
                continue;
            }
            let others: Vec<u32> = joined
                .iter()
                .copied()
                .filter(|q| q != p && fits(*q))
                .collect();
            let mut others = others;
            others.sort_by(|a, b| apart(f, *p, *a).total_cmp(&apart(f, *p, *b)).then(a.cmp(b)));
            others.truncate(5);
            if let Some(to) = r.pick(&others) {
                f.ways.push(Way {
                    ends: (*p, *to),
                    from: *p,
                    to: *to,
                    at: None,
                    span: None,
                    quiet: false,
                    bar: Bar::Open,
                    drop: false,
                    secret: false,
                    sorts: vec![*s],
                    latent: true,
                });
            }
        }
    }
    // Something worth a walk at some of the ends.
    let worth: Vec<Ref<Thing>> = content
        .things
        .iter()
        .filter(|x| x.2.item.is_some() && x.2.tags.iter().any(|t| t.0 == "treasure"))
        .map(|x| x.0)
        .collect();
    for p in &joined {
        let mut r = r.fork("worth").nth(u64::from(*p));
        if r.chance(0.25)
            && let Some(t) = r.pick(&worth)
        {
            give(f, *t, *p, false);
        }
    }
}
