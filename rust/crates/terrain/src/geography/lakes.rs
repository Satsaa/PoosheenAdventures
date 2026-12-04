//! Lakes made for river courses, standing water too small to be a lake, and islands in lakes, by
//! the rules of `content::waters`. Run on the watershed once its courses are traced and before
//! their channels widen.
use super::neighbours;
use super::watershed::water;
use content::waters::{course_end, EndKind, COURSE_ENDS, LAKE_ISLANDS, LAKE_MIN_AREA};
use pcore::rng::{value_noise, Rng};

pub(super) struct Water<'a> {
    pub w: usize,
    pub hash: u32,
    pub bed: &'a [f32],
    pub flat: &'a [u8],
    pub protected: &'a [u8],
    pub water: &'a mut [u8],
    pub flow: &'a mut [i32],
    pub basin_floor: &'a mut [u8],
}

fn still(k: u8) -> bool {
    k == water::POND || k == water::HOLE
}

impl Water<'_> {
    fn n(&self) -> usize {
        self.water.len()
    }

    /// Grow a lake from `center` over the dry level floor around it, within a wobbly `radius`;
    /// `own` also lets it take tiles of the course it is made for. Returns its tiles.
    fn grow(&mut self, center: usize, radius: f64, own: &dyn Fn(usize) -> bool) -> Vec<usize> {
        let (w, n) = (self.w, self.n());
        let (cx, cy) = ((center % w) as f64, (center / w) as f64);
        let mut lake = vec![center];
        self.water[center] = water::POND;
        self.flow[center] = -1;
        let mut a = 0;
        while a < lake.len() {
            for j in neighbours(lake[a], w, n) {
                let Ok(j) = usize::try_from(j) else { continue };
                if !(self.water[j] == water::DRY || own(j) && self.water[j] != water::POND)
                    || self.protected[j] != 0
                    || self.flat[j] == 0
                    || self.bed[j] != self.bed[center]
                {
                    continue;
                }
                // (a lake keeps clear of the water it is not made with)
                if neighbours(j, w, n).into_iter().any(|k| usize::try_from(k).is_ok_and(|k| self.water[k] != water::DRY && self.water[k] != water::POND && !own(k))) {
                    continue;
                }
                let (x, y) = ((j % w) as f64, (j / w) as f64);
                let r = radius * (0.7 + 0.6 * value_noise(self.hash ^ 0x1a4e, x / 4.0, y / 4.0));
                if super::js_hypot(x - cx, y - cy) > r {
                    continue;
                }
                self.water[j] = water::POND;
                self.flow[j] = -1;
                lake.push(j);
            }
            a += 1;
        }
        lake
    }

    /// The standing water bodies, each a list of tiles.
    fn bodies(&self) -> Vec<Vec<usize>> {
        let (w, n) = (self.w, self.n());
        let mut seen = vec![false; n];
        let mut out = Vec::new();
        for i in 0..n {
            if seen[i] || !still(self.water[i]) {
                continue;
            }
            seen[i] = true;
            let mut body = vec![i];
            let mut a = 0;
            while a < body.len() {
                for j in neighbours(body[a], w, n) {
                    if let Ok(j) = usize::try_from(j) {
                        if !seen[j] && still(self.water[j]) {
                            seen[j] = true;
                            body.push(j);
                        }
                    }
                }
                a += 1;
            }
            out.push(body);
        }
        out
    }

    /// How far each tile of `body` is from its shore (1 on the shore).
    fn shore_distance(&self, body: &[usize]) -> Vec<(usize, u32)> {
        let (w, n) = (self.w, self.n());
        let mut at = vec![usize::MAX; n];
        for (k, &i) in body.iter().enumerate() {
            at[i] = k;
        }
        let inside = |j: usize| (at[j] != usize::MAX).then_some(at[j]);
        let mut dist = vec![0u32; body.len()];
        let mut queue = Vec::new();
        for (k, &i) in body.iter().enumerate() {
            let shore = neighbours(i, w, n).into_iter().any(|j| usize::try_from(j).map_or(true, |j| inside(j).is_none()));
            if shore {
                dist[k] = 1;
                queue.push(i);
            }
        }
        let mut a = 0;
        while a < queue.len() {
            let i = queue[a];
            let d = dist[at[i]];
            for j in neighbours(i, w, n) {
                if let Some(k) = usize::try_from(j).ok().and_then(inside) {
                    if dist[k] == 0 {
                        dist[k] = d + 1;
                        queue.push(body[k]);
                    }
                }
            }
            a += 1;
        }
        body.iter().copied().zip(dist).collect()
    }
}

/// Each course begins at a spring or as a lake's outflow (drawn by the ends' shares), and every sink a
/// course runs into is a lake. `sources` are the courses' first tiles; a course that rises from a lake
/// begins where it leaves the lake, and its entry is moved there.
pub(super) fn course_lakes(wt: &mut Water, rng: &mut Rng, sources: &mut [usize]) {
    let n = wt.n();
    for source in sources.iter_mut() {
        let mut roll = rng.next();
        let end = COURSE_ENDS.iter().find(|e| {
            roll -= e.source;
            roll < 0.0
        });
        let Some([lo, hi]) = end.and_then(|e| e.lake_radius) else { continue };
        let radius = lo + (hi - lo) * rng.next();
        // the course down to where it first leaves level ground
        let mut course = vec![*source];
        while let Ok(next) = usize::try_from(wt.flow[course[course.len() - 1]]) {
            if wt.flat[next] == 0 || wt.bed[next] != wt.bed[*source] || course.len() > 2 * radius as usize + 2 {
                break;
            }
            course.push(next);
        }
        wt.grow(*source, radius, &|j| course.contains(&j));
        // the course begins at its first tile past the lake
        match course.iter().position(|&i| wt.water[i] != water::POND) {
            Some(k) => *source = course[k],
            None => {
                // the whole level run is lake: the course leaves from its last tile
                let last = course[course.len() - 1];
                *source = usize::try_from(wt.flow[last]).unwrap_or(last);
            }
        }
    }
    if let Some([lo, hi]) = Some(course_end(EndKind::Lake)).filter(|e| e.mouth).and_then(|e| e.lake_radius) {
        let fed: Vec<usize> = (0..n).filter(|&i| wt.water[i] == water::HOLE && wt.basin_floor[i] == 0).collect();
        for sink in fed {
            let radius = lo + (hi - lo) * rng.next();
            wt.grow(sink, radius, &|_| false);
        }
    }
}

/// Standing water no course runs into or out of dries up unless it is a lake: big enough, and broad
/// somewhere.
pub(super) fn dry_pools(wt: &mut Water) {
    let (w, n) = (wt.w, wt.n());
    for body in wt.bodies() {
        let fed = body.iter().any(|&i| neighbours(i, w, n).into_iter().any(|j| usize::try_from(j).is_ok_and(|j| wt.water[j] >= water::RIVER)));
        if fed {
            continue;
        }
        let broad = wt.shore_distance(&body).iter().any(|&(_, d)| d >= 2);
        if body.len() >= LAKE_MIN_AREA && broad {
            continue;
        }
        for i in body {
            wt.water[i] = water::DRY;
            wt.basin_floor[i] = 0;
            wt.flow[i] = -1;
        }
    }
}

/// Some big lakes get islands: level ground at the lake's own height, with open water all round.
pub(super) fn lake_islands(wt: &mut Water, rng: &mut Rng) {
    let rule = LAKE_ISLANDS;
    let (w, hash) = (wt.w, wt.hash);
    for body in wt.bodies() {
        if body.len() < rule.min_lake || !rng.chance(rule.chance) {
            continue;
        }
        let mut dist = wt.shore_distance(&body);
        let count = 1 + rng.int((body.len() / rule.per_island).max(1));
        for _ in 0..count {
            let radius = rule.radius[0] + (rule.radius[1] - rule.radius[0]) * rng.next();
            let clear = rule.channel as u32 + radius.ceil() as u32 + 1;
            // the middle of the widest open water left
            let Some(&(center, d)) = dist.iter().max_by_key(|&&(i, d)| (d, std::cmp::Reverse(i))) else { break };
            if d < clear {
                break;
            }
            let (cx, cy) = ((center % w) as f64, (center / w) as f64);
            let at = |i: usize| {
                let (x, y) = ((i % w) as f64, (i / w) as f64);
                let r = radius * (0.8 + 0.4 * value_noise(hash ^ 0x2b17, x / 3.0, y / 3.0));
                (super::js_hypot(x - cx, y - cy), r)
            };
            let island: Vec<usize> = dist.iter().filter(|&&(i, d)| d > rule.channel as u32 && at(i).0 <= at(i).1).map(|&(i, _)| i).collect();
            if island.len() >= rule.min_island {
                for &i in &island {
                    wt.water[i] = water::DRY;
                    wt.basin_floor[i] = 0;
                    wt.flow[i] = -1;
                }
            }
            for (i, d) in dist.iter_mut() {
                let (far, r) = at(*i);
                // (the next island keeps its channel from this one)
                if far <= r + rule.channel as f64 + 1.0 {
                    *d = 0;
                }
            }
        }
    }
}
