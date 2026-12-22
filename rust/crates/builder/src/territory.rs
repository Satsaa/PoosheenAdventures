//! Weighted simultaneous growth on the three sides of each material
//! triangle. The caller supplies owner constraints, site affinities and
//! costs. Region names and content definitions never enter this module.
use crate::atlas::hash2;
use std::collections::BTreeMap;

pub struct Site {
    pub triangle: usize,
    pub multiplier: f64,
    pub uphill: i32,
    pub shore_only: bool,
}
pub struct Survey<'a> {
    pub cols: usize,
    pub pitch: u32,
    pub band: u8,
    pub seed: u32,
    pub draft: bool,
    pub local: bool,
    pub terrace_scale: f64,
    pub sites: &'a [Site],
    pub material: &'a [u8],
    pub lake: &'a [u8],
    pub travel: &'a [u8],
    pub resistance: &'a [u8],
    pub sea_distance: &'a [u32],
    pub parent: &'a [u32],
}

const UNREACHED: i32 = i32::MAX;
impl Survey<'_> {
    fn adjacent(&self, j: usize) -> [usize; 3] {
        let d = 4 * self.cols as isize - 2;
        let delta = [-d, 6, d, -6];
        [
            j.wrapping_add_signed(delta[j & 3]),
            (j & !3) + ((j + 1) & 3),
            (j & !3) + ((j + 3) & 3),
        ]
    }

    fn shore(&self, j: usize) -> bool {
        self.material[j] == 2 && self.sea_distance[j >> 2].saturating_sub(1) * self.pitch <= 5
    }

    fn claim_terrace(
        &self,
        start: usize,
        ids: &mut [i32],
        distance: &mut [i32],
        state: &mut [u8],
        queue: &mut Vec<usize>,
    ) {
        let owner = ids[start];
        let tier = (self.material[start] - 1) % self.band;
        let restrict = self.sites[owner as usize].shore_only;
        queue.clear();
        queue.push(start);
        state[start] = 1;
        let (mut walls, mut rim, mut dry, mut eligible) = (0., 0., false, true);
        let mut h = 0;
        while h < queue.len() {
            let j = queue[h];
            h += 1;
            if (distance[j] == 0 && ids[j] != owner) || restrict && !self.shore(j) {
                eligible = false;
            }
            dry |= self.material[j] <= self.band;
            for (edge, v) in self.adjacent(j).into_iter().enumerate() {
                let m = self.material.get(v).copied().unwrap_or(0);
                let cliff = m != 0 && (m - 1) % self.band != tier;
                if cliff || m == 0 || self.parent[v] != self.parent[j] {
                    let len = if edge == 0 {
                        1.
                    } else {
                        std::f64::consts::FRAC_1_SQRT_2
                    };
                    rim += len;
                    if cliff {
                        walls += len;
                    }
                } else if state[v] == 0 {
                    state[v] = 1;
                    queue.push(v);
                }
            }
        }
        if !eligible || walls == 0. || !dry {
            return;
        }
        let area = queue.len() as f64 * f64::from(self.pitch).powi(2) / 4.;
        let compactness = (std::f64::consts::PI * queue.len() as f64 / (rim * rim)).min(1.);
        let chance = 0.98 * (walls / rim) * (0.8 + 0.2 * compactness)
            / (1. + (area / (self.terrace_scale * (0.5 + compactness))).powf(1.6));
        let sample = hash2(
            start as i32,
            self.seed as i32,
            if self.local { 523 } else { 521 },
        );
        if sample >= chance {
            return;
        }
        for &j in queue.iter() {
            state[j] = 2;
            if ids[j] != owner {
                distance[j] = UNREACHED;
            }
            ids[j] = owner;
        }
    }

    pub fn grow(&self, ids: &mut [i32], distance: &mut [i32], state: &mut [u8]) {
        let pitch = f64::from(self.pitch);
        let cliff = (510. / pitch).round() as i32;
        let bank_cost = (200. / pitch).round();
        let mut queue = Vec::new();
        // Sparse costs can be far apart for extreme size preferences.
        // FIFO order inside each cost preserves seeded ties.
        let mut buckets = BTreeMap::<i32, Vec<usize>>::new();
        ids.fill(-1);
        distance.fill(UNREACHED);
        state.fill(0);
        for (index, s) in self.sites.iter().enumerate() {
            ids[s.triangle] = index as i32;
            distance[s.triangle] = 0;
            buckets.entry(0).or_default().push(s.triangle);
        }
        while let Some((cost, mut batch)) = buckets.pop_first() {
            let mut cursor = 0;
            while cursor < batch.len() {
                let j = batch[cursor];
                cursor += 1;
                if distance[j] != cost {
                    continue;
                }
                if !self.draft && state[j] == 0 {
                    self.claim_terrace(j, ids, distance, state, &mut queue);
                }
                let site = &self.sites[ids[j] as usize];
                let i = j >> 2;
                let m = self.material[j];
                for (edge, v) in self.adjacent(j).into_iter().enumerate() {
                    let Some(&n) = self.material.get(v) else {
                        continue;
                    };
                    if n == 0
                        || self.parent[v] != self.parent[j]
                        || state[v] == 2 && ids[v] != ids[j]
                        || self.local && site.shore_only && !self.shore(v)
                    {
                        continue;
                    }
                    let cell = v >> 2;
                    let bank = if self.draft {
                        bank_cost
                    } else {
                        (f64::from(self.resistance[if m > self.band { i } else { cell }]) / pitch)
                            .round()
                    };
                    let reach =
                        m > self.band && n > self.band && self.lake[i] == 0 && self.lake[cell] == 0;
                    let channel = if reach {
                        1. - 0.52 * bank / bank_cost
                    } else {
                        1.
                    };
                    let travel = ((f64::from(self.travel[i]) + f64::from(self.travel[cell]))
                        * if edge == 0 { 0.7 } else { 0.5 }
                        * channel)
                        .round() as i32;
                    let rise = i32::from((n - 1) % self.band) - i32::from((m - 1) % self.band);
                    let crossing = cliff * rise.abs()
                        + site.uphill * rise.max(0)
                        + if (m > self.band) != (n > self.band) {
                            bank as i32
                        } else {
                            0
                        };
                    let step = if site.multiplier == 1. {
                        travel + crossing
                    } else {
                        (f64::from(travel + crossing) * site.multiplier)
                            .round()
                            .max(1.) as i32
                    };
                    let next = cost.saturating_add(step);
                    if next >= distance[v] {
                        continue;
                    }
                    ids[v] = ids[j];
                    distance[v] = next;
                    if next == cost {
                        batch.push(v);
                    } else {
                        buckets.entry(next).or_default().push(v);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_respects_parent_boundary() {
        let sites = [Site {
            triangle: 0,
            multiplier: 1.,
            uphill: 0,
            shore_only: false,
        }];
        let map = Survey {
            cols: 2,
            pitch: 1,
            band: 127,
            seed: 0,
            draft: false,
            local: true,
            terrace_scale: 120.,
            sites: &sites,
            material: &[2; 8],
            lake: &[0; 2],
            travel: &[3; 2],
            resistance: &[0; 2],
            sea_distance: &[1; 2],
            parent: &[1, 1, 1, 1, 2, 2, 2, 2],
        };
        let mut ids = [0; 8];
        map.grow(&mut ids, &mut [0; 8], &mut [0; 8]);
        assert_eq!(ids, [0, 0, 0, 0, -1, -1, -1, -1]);
    }
}
