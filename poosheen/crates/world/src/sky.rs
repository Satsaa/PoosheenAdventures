//! Islands over the land: each made as a small land is, with nothing where its sea would be, and hung close enough to
//! others for a bridge.

use crate::Settings;
use crate::field::{Field, whole};
use content::{Biome, Content, Ref};
use core_::area::RegionInfo;
use core_::{Area, AreaKind, Cell, Form, Point, Rng, Tile};
use std::collections::{BTreeMap, BTreeSet};

/// Tiles of land below one island hangs over, about.
const OVER: f64 = 17_000.0;
/// The least there has to be between two of them. A little more comes of their shapes.
const APART: i32 = 3;
const MARGIN: i32 = 6;

pub fn islands(rng: &Rng, settings: &Settings, content: &Content) -> Option<Field> {
    let mut rng = rng.fork("sky");
    let aloft: Vec<_> = content
        .biomes
        .iter()
        .filter(|(_, _, b)| b.tags.iter().any(|t| t.0 == "aloft"))
        .map(|b| b.0)
        .collect();
    let mean = f64::from(settings.land.w) * f64::from(settings.land.h) / OVER
        * f64::from(settings.sky.max(0.0));
    let many = rng
        .poisson(mean)
        .max(usize::from(rng.chance((mean / 2.0).min(1.0))));
    if many == 0 || aloft.is_empty() {
        return None;
    }
    let made: Vec<Area> = land::par::map(many, |i| {
        let mut r = rng.fork("island").nth(i as u64);
        let b = aloft[r.below(aloft.len())];
        island(&mut r, content, b)
    });
    let area = hang(made.into_iter().filter(|a| a.w > 0).collect(), &mut rng)?;
    Some(Field::new(area, true))
}

const fn solid(t: &Tile) -> bool {
    !matches!(t.cells[0].form, Form::Void)
        || !matches!(t.cells[1].form, Form::Void)
        || !matches!(t.cells[2].form, Form::Void)
        || !matches!(t.cells[3].form, Form::Void)
}

/// One island of one country, cut out as small as it is.
fn island(rng: &mut Rng, content: &Content, biome: Ref<Biome>) -> Area {
    let shapes = content.biomes[biome].shapes;
    let like = land::Settings {
        w: 64 + rng.below(28) as i32,
        h: 64 + rng.below(20) as i32,
        islandiness: 1.0,
        straightness: 0.3,
        hilliness: 0.75 * shapes.hilliness,
        rivers: 0.0,
        waters: 0.6 * shapes.water,
        water_size: 0.5,
        region_size: 0.5,
        ..land::Settings::default()
    };
    let nothing = Area::new("", AreaKind::Surface, 0, 0);
    let Some(made) = land::make(rng.next_u64(), like, content, &mut |_, _| true) else {
        return nothing;
    };
    let mut area = made.area;
    for (t, o) in area.tiles.iter_mut().zip(&area.owner) {
        for (c, _) in t.cells.iter_mut().zip(o).filter(|(_, o)| **o == u16::MAX) {
            *c = Cell::default();
        }
    }
    if !area
        .tiles
        .iter()
        .any(|t| whole(t).is_some_and(|c| c.form == Form::Floor))
    {
        return nothing;
    }
    paint(&mut area, content, biome, rng);
    let some = |x: i32, y: i32| solid(&area.tiles[area.index(Point::new(x, y))]);
    let (w, h) = (area.w, area.h);
    let xs: Vec<i32> = (0..w).filter(|x| (0..h).any(|y| some(*x, y))).collect();
    let ys: Vec<i32> = (0..h).filter(|y| (0..w).any(|x| some(x, *y))).collect();
    let (Some(x0), Some(y0), Some(x1), Some(y1)) = (xs.first(), ys.first(), xs.last(), ys.last())
    else {
        return nothing;
    };
    let mut out = Area::new("", area.kind, x1 - x0 + 1, y1 - y0 + 1);
    out.owner = vec![[u16::MAX; 4]; out.tiles.len()];
    lay(&mut out, &area, Point::new(-x0, -y0));
    out
}

/// Gives it the grounds, cliffs and names of a country of the sky. Patches of ground stay patches.
fn paint(area: &mut Area, content: &Content, biome: Ref<Biome>, rng: &mut Rng) {
    let b = &content.biomes[biome];
    let mut ground: BTreeMap<u16, u16> = BTreeMap::new();
    for t in &mut area.tiles {
        for c in &mut t.cells {
            match c.form {
                Form::Floor => {
                    c.material = *ground.entry(c.material).or_insert_with(|| {
                        rng.weighted(b.ground.iter().map(|g| f64::from(g.1)))
                            .map_or(c.material, |i| b.ground[i].0.index)
                    });
                }
                Form::Wall { .. } => c.material = b.cliff.index,
                _ => {}
            }
        }
    }
    let mut used: BTreeSet<String> = BTreeSet::new();
    for r in &mut area.regions {
        r.biome = biome.index;
        let part = rng
            .weighted(b.parts.iter().map(|p| f64::from(p.weight)))
            .map(|i| &b.parts[i]);
        let plain = part
            .filter(|_| r.parent.is_some())
            .and_then(|p| rng.pick(&p.names))
            .unwrap_or(&b.name);
        let names: Vec<String> = b
            .words
            .iter()
            .map(|w| format!("{w} {plain}"))
            .filter(|n| !used.contains(n))
            .collect();
        if let Some(n) = rng.pick(&names) {
            r.name.clone_from(n);
            used.insert(n.clone());
        }
    }
}

/// Copies one area into another, where there is something in it.
fn lay(to: &mut Area, from: &Area, by: Point) {
    let first = to.regions.len() as u16;
    to.regions.extend(from.regions.iter().map(|r| RegionInfo {
        parent: r.parent.map(|p| p + first),
        label: Point::new(r.label.x + by.x, r.label.y + by.y),
        ..r.clone()
    }));
    for (i, t) in from.tiles.iter().enumerate().filter(|t| solid(t.1)) {
        let p = Point::new(i as i32 % from.w + by.x, i as i32 / from.w + by.y);
        let k = to.index(p);
        to.tiles[k] = *t;
        to.owner[k] = from.owner[i].map(|o| if o == u16::MAX { o } else { o + first });
    }
}

/// Hangs each beside those there are, as close as it goes.
fn hang(parts: Vec<Area>, rng: &mut Rng) -> Option<Area> {
    let mut taken: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut at: Vec<Point> = Vec::new();
    for a in &parts {
        let tiles: Vec<(i32, i32)> = (0..a.tiles.len())
            .filter(|i| solid(&a.tiles[*i]))
            .map(|i| (i as i32 % a.w, i as i32 / a.w))
            .collect();
        let rim = |p: &&(i32, i32)| {
            let near = [(1, 0), (-1, 0), (0, 1), (0, -1)];
            near.iter().any(|(x, y)| {
                let q = Point::new(p.0 + x, p.1 + y);
                !a.has(q) || !solid(&a.tiles[a.index(q)])
            })
        };
        let rim: Vec<(i32, i32)> = tiles.iter().filter(rim).copied().collect();
        let turn = rng.unit() * std::f64::consts::TAU;
        // Wider than high, as screens are.
        let (dx, dy) = (libm::cos(turn) * 1.3, libm::sin(turn));
        let mut p = Point::new(-a.w / 2, -a.h / 2);
        let mut n = 0;
        while !taken.is_empty() && rim.iter().any(|(x, y)| taken.contains(&(x + p.x, y + p.y))) {
            n += 1;
            p = Point::new(
                (dx * f64::from(n)) as i32 - a.w / 2,
                (dy * f64::from(n)) as i32 - a.h / 2,
            );
        }
        let apart = APART + rng.below(3) as i32;
        for (x, y) in &tiles {
            taken.insert((x + p.x, y + p.y));
        }
        for (x, y) in &rim {
            for (i, j) in (-apart..=apart).flat_map(|i| (-apart..=apart).map(move |j| (i, j))) {
                taken.insert((x + p.x + i, y + p.y + j));
            }
        }
        at.push(p);
    }
    let x0 = at.iter().map(|p| p.x).min()? - MARGIN;
    let y0 = at.iter().map(|p| p.y).min()? - MARGIN;
    let x1 = at.iter().zip(&parts).map(|(p, a)| p.x + a.w).max()? + MARGIN;
    let y1 = at.iter().zip(&parts).map(|(p, a)| p.y + a.h).max()? + MARGIN;
    let mut out = Area::new("Sky", AreaKind::Surface, x1 - x0, y1 - y0);
    out.owner = vec![[u16::MAX; 4]; out.tiles.len()];
    for (p, a) in at.iter().zip(&parts) {
        lay(&mut out, a, Point::new(p.x - x0, p.y - y0));
    }
    Some(out)
}
