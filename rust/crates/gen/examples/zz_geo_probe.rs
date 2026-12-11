//! scratch probe (not committed)
use gen::landscape::native::Native;
use pterrain::geography::water;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let w: u32 = a[1].parse().unwrap();
    let h: u32 = a[2].parse().unwrap();
    let seeds: Vec<String> = a[3..].to_vec();
    if let Ok(g) = std::env::var("GRID") {
        let b: Vec<usize> = g.split(',').map(|v| v.parse().unwrap()).collect();
        let mut s = pcore::settings::normalize_settings(None);
        s.tile_width = w;
        s.tile_height = h;
        s.world_w = w.div_ceil(12);
        s.world_h = h.div_ceil(10);
        let nat = Native::generate(pcore::rng::hash_str(&seeds[0]), &s);
        let g = &nat.geo;
        for y in b[1]..=b[3] {
            let row: String = (b[0]..=b[2]).map(|x| { let i = y * nat.w + x; let mut c = b"#o~h=Fr%"[g.water[i] as usize] as char; if g.water[i] == water::FALLS { let f = g.flow[i] as i64 - i as i64; c = if f == nat.w as i64 { 'v' } else if f == -(nat.w as i64) { '^' } else if f == 1 { '>' } else if f == -1 { '<' } else { 'F' }; } if g.water[i] == 0 && g.flat[i] { '.' } else { c } }).collect();
            println!("{y:3} {row}");
        }
        return;
    }
    if std::env::var("ISLES").is_ok() {
        for seed in &seeds {
            let mut s = pcore::settings::normalize_settings(None);
            s.tile_width = w;
            s.tile_height = h;
            s.world_w = w.div_ceil(12);
            s.world_h = h.div_ceil(10);
            let nat = Native::generate(pcore::rng::hash_str(seed), &s);
            struct T { w: usize, h: usize, water: Vec<u8>, elev: Vec<i8>, owner: Vec<usize>, biome: Vec<usize> }
            let t = T { w: nat.w, h: nat.h, water: nat.game_water(), elev: nat.elev(), owner: nat.geo.region.iter().map(|&r| r as usize).collect(), biome: nat.geo.region.iter().map(|&r| r as usize).collect() };
            let _ = t.h;
            let n = t.w * t.h;
            let mut comp = vec![usize::MAX; n];
            let mut ncomp = 0;
            for s0 in 0..n {
                if t.water[s0] != 0 || comp[s0] != usize::MAX { continue; }
                let mut cells = vec![s0];
                comp[s0] = ncomp;
                let mut k = 0;
                let mut wet = std::collections::BTreeMap::<(u8, i8), usize>::new();
                while k < cells.len() {
                    let i = cells[k];
                    for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(t.w), i + t.w] {
                        if j >= n || (j % t.w).abs_diff(i % t.w) > 1 { continue; }
                        if t.water[j] == 0 { if comp[j] == usize::MAX { comp[j] = ncomp; cells.push(j); } } else { *wet.entry((t.water[j], t.elev[j])).or_default() += 1; }
                    }
                    k += 1;
                }
                ncomp += 1;
                if cells.len() < 400 {
                    let mut el = std::collections::BTreeMap::<i8, usize>::new();
                    for &i in &cells { *el.entry(t.elev[i]).or_default() += 1; }
                    let owners: std::collections::BTreeSet<usize> = cells.iter().map(|&i| t.owner[i]).collect();
                    println!("{seed} comp at ({},{}) size {} elev {:?} wet(class,elev) {:?} owners {:?} biome {:?}", cells[0] % t.w, cells[0] / t.w, cells.len(), el, wet, owners, t.biome[cells[0]]);
                }
            }
        }
        return;
    }
    if std::env::var("DRYWALL").is_ok() {
        for seed in &seeds {
            let mut s = pcore::settings::normalize_settings(None);
            s.tile_width = w;
            s.tile_height = h;
            s.world_w = w.div_ceil(12);
            s.world_h = h.div_ceil(10);
            let nat = Native::generate(pcore::rng::hash_str(seed), &s);
            let g = &nat.geo;
            let (w, n) = (nat.w, g.water.len());
            let wet = |i: usize| g.water[i] != 0;
            let mut hits = vec![];
            for i in w..n - w {
                if wet(i) || g.flat[i] {
                    continue;
                }
                // a dry face tile with water directly above and below it, or left and right of it
                let ud = wet(i - w) && wet(i + w);
                let lr = i % w > 0 && i % w + 1 < w && wet(i - 1) && wet(i + 1);
                if ud || lr {
                    hits.push((i % w, i / w));
                }
            }
            let fl = |i: usize| g.water[i] == water::FALLS;
            let gaps: Vec<_> = (w..n - w).filter(|&i| !wet(i) && !g.flat[i] && i % w > 0 && i % w + 1 < w && (fl(i - 1) && fl(i + 1) || fl(i - w) && fl(i + w))).map(|i| (i % w, i / w)).collect();
            println!("{seed} drywall={} fallgap={} {:?} first={:?}", hits.len(), gaps.len(), &gaps[..gaps.len().min(4)], &hits[..hits.len().min(6)]);
            // falls whose lips step diagonally
            let mut lips: std::collections::BTreeMap<i32, Vec<(usize, usize)>> = Default::default();
            pterrain::art::each_sheet(w, n, |i| g.water[i] == water::FALLS, |sheet| {
                let id = sheet[0] as i32;
                for &i in sheet {
                    for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(w), i + w] {
                        if j < n && g.water[j] != 0 && g.water[j] != water::FALLS && g.flow[j] == i as i32 {
                            lips.entry(id).or_default().push((j % w, j / w));
                        }
                    }
                }
            });
            for (id, l) in lips {
                let xs: std::collections::BTreeSet<_> = l.iter().map(|p| p.0).collect();
                let ys: std::collections::BTreeSet<_> = l.iter().map(|p| p.1).collect();
                if xs.len() >= 2 && ys.len() >= 2 {
                    println!("   diagonal lips at sheet {} ({},{}): {:?}", id, id as usize % w, id as usize / w, l);
                }
            }
        }
        return;
    }
    if std::env::var("WORLD").is_ok() {
        for seed in &seeds {
            let t0 = std::time::Instant::now();
            let v = canon::serde_json::json!({"tileWidth": w, "tileHeight": h});
            match gen::index::generate_world(seed, Some(&v)) {
                Ok(wd) => {
                    let d = &wd.dims[0];
                    let mut bi = std::collections::BTreeMap::<String, usize>::new();
                    for r in &d.regions {
                        *bi.entry(format!("{:?}", r.biome)).or_default() += 1;
                    }
                    if let Ok(p) = std::env::var("ISLE") {
                        for xy in p.split(';') {
                            let v: Vec<usize> = xy.split(',').map(|s| s.parse().unwrap()).collect();
                            let i = v[1] * d.w + v[0];
                            let r = d.region[i];
                            let objs = d.objects.iter().filter(|o| { let (ox, oy) = (o.x as i64, o.y as i64); (ox - v[0] as i64).abs() < 6 && (oy - v[1] as i64).abs() < 6 }).count();
                            println!("  isle {:?}: region {} {:?} ground {} solid {} zone {} objects-near {}", v, r, (r >= 0).then(|| (&d.regions[r as usize].name, &d.regions[r as usize].biome)), d.ground[i], d.solid[i], d.zone[i], objs);
                        }
                    }
                    for l in wd.lints.iter().filter(|l| !l.ok) { println!("  lint {} {}: {}", l.id, l.label, &l.detail[..l.detail.len().min(300)]); }
                    if !wd.solution.unreached_checks.is_empty() { println!("  unreached {:?}", &wd.solution.unreached_checks[..wd.solution.unreached_checks.len().min(8)]); }
                    let isl = d.zone_loc.iter().filter(|z| z.contains(".islet")).count();
                    let ich = d.objects.iter().filter(|o| o.label.contains("Islet")).map(|o| format!("({},{})", o.x, o.y)).collect::<Vec<_>>();
                    println!("{seed} ok={} attempts={} regions={} islets={} {:?} biomes={:?} t={:.1}s", wd.ok, wd.stats.attempts, d.regions.len(), isl, ich, bi, t0.elapsed().as_secs_f64());
                }
                Err(e) => println!("{seed} ERR {e} t={:.1}s", t0.elapsed().as_secs_f64()),
            }
        }
        return;
    }
    for seed in seeds {
        let mut s = pcore::settings::normalize_settings(None);
        s.tile_width = w;
        s.tile_height = h;
        s.world_w = w.div_ceil(12);
        s.world_h = h.div_ceil(10);
        let t0 = std::time::Instant::now();
        let hs = pcore::rng::hash_str(&seed);
        let nat = Native::generate(hs, &s);
        let g = &nat.geo;
        let n = g.region.len();
        let mut size = vec![0usize; g.biomes.len()];
        let mut land = 0usize;
        for i in 0..n {
            if g.water[i] == 0 {
                size[g.region[i]] += 1;
                land += 1;
            }
        }
        let lands: Vec<usize> = (0..g.biomes.len()).filter(|&r| g.biomes[r].is_some() && size[r] > 0).collect();
        let big = lands.iter().map(|&r| size[r]).max().unwrap_or(0);
        let mut bio = std::collections::BTreeMap::<String, usize>::new();
        for &r in &lands {
            *bio.entry(format!("{:?}", g.biomes[r].unwrap())).or_default() += size[r];
        }
        let mut bs: Vec<_> = bio.into_iter().collect();
        bs.sort_by_key(|x| std::cmp::Reverse(x.1));
        let bs: Vec<String> = bs.iter().take(4).map(|(b, c)| format!("{b}:{:.0}%", 100.0 * *c as f64 / land as f64)).collect();
        let w = nat.w;
        let mut seen = vec![false; n];
        let (mut comps, mut orphans, mut orphan_tiles, mut river_tiles) = (0, 0, 0, 0);
        for i in 0..n {
            if seen[i] || g.water[i] < water::RIVER {
                continue;
            }
            let mut st = vec![i];
            seen[i] = true;
            let mut cells = vec![];
            let mut touches = false;
            while let Some(c) = st.pop() {
                cells.push(c);
                let (x, y) = (c % w, c / w);
                if x == 0 || y == 0 || x + 1 == w || y + 1 == nat.h {
                    touches = true;
                }
                for j in [c.wrapping_sub(1), c + 1, c.wrapping_sub(w), c + w] {
                    if j >= n || (j % w).abs_diff(x) > 1 {
                        continue;
                    }
                    let k = g.water[j];
                    if k == water::OCEAN || k == water::POND || k == water::HOLE {
                        touches = true;
                    }
                    if k >= water::RIVER && !seen[j] {
                        seen[j] = true;
                        st.push(j);
                    }
                }
            }
            comps += 1;
            river_tiles += cells.len();
            if !touches || cells.len() < 12 {
                orphans += 1;
                orphan_tiles += cells.len();
                println!("   orphan size {} touches {} at {:?}", cells.len(), touches, cells.iter().map(|&c| (c % w, c / w)).min_by_key(|p| (p.1, p.0)));
            }
        }
        // each source: follow flow to the end; what does it end in, how long
        let mut ends = std::collections::BTreeMap::<&str, (usize, usize)>::new();
        for &s0 in &g.sources {
            let mut j = s0;
            let mut len = 0;
            let mut steps = 0;
            while g.flow[j] >= 0 && steps < 100000 {
                j = g.flow[j] as usize;
                len += 1;
                steps += 1;
            }
            let k = match g.water[j] {
                water::OCEAN => "sea",
                water::POND => "pond",
                water::HOLE => "hole",
                _ => "other",
            };
            let e = ends.entry(k).or_default();
            e.0 += 1;
            e.1 += len;
        }
        let ends: Vec<String> = ends.iter().map(|(k, (c, l))| format!("{k}:{c}(avg{})", l / c.max(&1))).collect();
        // still water bodies sizes
        let mut seen2 = vec![false; n];
        let (mut ponds, mut small_ponds) = (0, 0);
        for i in 0..n {
            if seen2[i] || !(g.water[i] == water::POND || g.water[i] == water::HOLE) {
                continue;
            }
            let mut st = vec![i];
            seen2[i] = true;
            let mut c = 0;
            while let Some(q) = st.pop() {
                c += 1;
                for j in [q.wrapping_sub(1), q + 1, q.wrapping_sub(w), q + w] {
                    if j < n && (j % w).abs_diff(q % w) <= 1 && !seen2[j] && (g.water[j] == water::POND || g.water[j] == water::HOLE) {
                        seen2[j] = true;
                        st.push(j);
                    }
                }
            }
            ponds += 1;
            if c < 20 {
                small_ponds += 1;
            }
        }
        if let Ok(dir) = std::env::var("PPM") {
            let mut buf = format!("P6 {} {} 255\n", w, nat.h).into_bytes();
            let walls = nat.wall();
            for i in 0..n {
                let c: [u8; 3] = match g.water[i] {
                    water::OCEAN => [20, 40, 120],
                    water::POND => [60, 160, 230],
                    water::HOLE => [255, 0, 0],
                    water::RIVER => [30, 90, 220],
                    water::FALLS => [255, 255, 255],
                    water::ROCKS => [120, 120, 120],
                    water::RAPIDS => [0, 200, 200],
                    _ => {
                        let r = g.region[i] as u32;
                        let b = g.biomes[g.region[i]].map_or(0, |b| b as u32);
                        let base = [(b * 70 % 200 + 40) as u8, (b * 130 % 200 + 40) as u8, (b * 50 % 200 + 40) as u8];
                        let t = (r * 37 % 40) as u8;
                        if walls[i] { [base[0] / 2, base[1] / 2, base[2] / 2] } else { [base[0].saturating_add(t), base[1].saturating_add(t), base[2]] }
                    }
                };
                buf.extend_from_slice(&c);
            }
            std::fs::write(format!("{dir}/{seed}-{}x{}.ppm", w, nat.h), buf).unwrap();
        }
        // dry pieces with only still water around them: islands in lakes
        let mut seen3 = vec![false; n];
        let mut isles = vec![];
        for i in 0..n {
            if seen3[i] || g.water[i] != 0 {
                continue;
            }
            let mut st = vec![i];
            seen3[i] = true;
            let (mut c, mut lake_only, mut first) = (0, true, i);
            while let Some(q) = st.pop() {
                c += 1;
                first = first.min(q);
                for j in [q.wrapping_sub(1), q + 1, q.wrapping_sub(w), q + w] {
                    if j >= n || (j % w).abs_diff(q % w) > 1 {
                        lake_only = false;
                        continue;
                    }
                    if g.water[j] == 0 {
                        if !seen3[j] {
                            seen3[j] = true;
                            st.push(j);
                        }
                    } else if g.water[j] != water::POND && g.water[j] != water::HOLE {
                        lake_only = false;
                    }
                }
            }
            if lake_only && c < 2000 {
                isles.push((c, first % w, first / w));
            }
        }
        println!("   ends=[{}] still_bodies={ponds} small(<20)={small_ponds} isles={isles:?}", ends.join(" "));
        println!(
            "{seed} {}x{} land_regions={} biggest={:.0}% biomes=[{}] river_comps={comps} orphan={orphans} orphan_tiles={orphan_tiles}/{river_tiles} sources={} t={:.1}s",
            nat.w,
            nat.h,
            lands.len(),
            100.0 * big as f64 / land as f64,
            bs.join(" "),
            g.sources.len(),
            t0.elapsed().as_secs_f64()
        );
    }
}
