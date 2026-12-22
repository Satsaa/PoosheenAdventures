//! Native tile connectivity and directed travel with visit prerequisites.

#[derive(Debug, PartialEq)]
pub struct Area {
    pub tier: u8,
    pub quarters: u32,
    pub necks: Vec<Neck>,
}
#[derive(Debug, PartialEq)]
pub struct Neck {
    pub i: usize,
    pub parent: usize,
    pub quarters: u32,
}

/// Match the builder's iterative, N/E/S/W traversal. Each mask has four
/// triangles. A shared point alone does not permit crossing a cliff.
/// Discovery times are in quarter tiles, so bridge cuts keep exact weights.
pub fn partition(width: usize, levels: &[u8], masks: &[u8], cells: &mut [i32]) -> Vec<Area> {
    assert!(width > 0 && levels.len().is_multiple_of(width));
    assert_eq!(levels.len(), masks.len());
    assert_eq!(levels.len(), cells.len());
    cells.fill(0);
    let mut areas = Vec::new();
    let mut stack = Vec::<u32>::new();
    let stride = width as isize;
    let delta = [-stride, 1, stride, -1];
    let mut cuts = Vec::new();
    for root in 0..cells.len() {
        let level = levels[root];
        if level == 0 || masks[root] == 0 || cells[root] != 0 {
            continue;
        }
        let id = (areas.len() + 1) as i32;
        let mut i = root;
        let mut weight = masks[i].count_ones() as i32;
        cells[i] = 1;
        // The active frame carries its own low link and next edge. Every
        // stored parent can be located by reversing its last edge.
        let mut low = 1;
        let mut dir = 0_usize;
        loop {
            if dir < 4 {
                let d = dir;
                dir += 1;
                if masks[i] & (1 << d) == 0
                    || d == 1 && i % width == width - 1
                    || d == 3 && i.is_multiple_of(width)
                {
                    continue;
                }
                let j = i.wrapping_add_signed(delta[d]);
                if levels.get(j) != Some(&level) || masks[j] & (1 << (d ^ 2)) == 0 {
                    continue;
                }
                if cells[j] != 0 {
                    if cells[j] > 0
                        && stack
                            .last()
                            .is_none_or(|&frame| frame as usize & 3 != d ^ 2)
                    {
                        low = low.min(cells[j]);
                    }
                    continue;
                }
                stack.push((low as u32) << 2 | d as u32);
                i = j;
                dir = 0;
                low = weight + 1;
                cells[i] = low;
                weight += masks[i].count_ones() as i32;
                continue;
            }
            let detached = weight - cells[i] + 1;
            cells[i] = -id;
            let Some(frame) = stack.pop() else {
                break;
            };
            let parent_low = (frame >> 2) as i32;
            let edge = frame as usize & 3;
            let parent = i.wrapping_add_signed(-delta[edge]);
            if low > cells[parent] && detached >= 16 {
                cuts.push(Neck {
                    i,
                    parent,
                    quarters: detached as u32,
                });
            }
            low = parent_low.min(low);
            dir = edge + 1;
            i = parent;
        }
        let quarters = weight as u32;
        let necks = cuts
            .drain(..)
            .filter_map(|mut neck| {
                neck.quarters = neck.quarters.min(quarters - neck.quarters);
                (neck.quarters >= 16).then_some(neck)
            })
            .collect();
        areas.push(Area {
            tier: level - 1,
            quarters,
            necks,
        });
    }
    for i in cells {
        *i = -*i;
    }
    areas
}

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub one_way: bool,
    pub requires: Option<usize>,
}

/// Build adjacency in input order. Releasing pending links when a visit
/// arrives makes traversal linear even for long chains of prerequisites.
pub fn reachable(start: usize, count: usize, edges: impl Iterator<Item = Edge>) -> Vec<u32> {
    let mut adj = vec![Vec::new(); count];
    let mut pending = vec![Vec::new(); count];
    for e in edges {
        adj[e.from].push((e.to, e.requires));
        if !e.one_way {
            adj[e.to].push((e.from, e.requires));
        }
    }
    let mut seen = vec![false; count];
    let mut result = Vec::new();
    let visit = |i: usize, seen: &mut [bool], result: &mut Vec<u32>| {
        if !seen[i] {
            seen[i] = true;
            result.push(i as u32);
        }
    };
    visit(start, &mut seen, &mut result);
    let mut head = 0;
    while head < result.len() {
        let i = result[head] as usize;
        head += 1;
        for &j in &pending[i] {
            visit(j, &mut seen, &mut result);
        }
        for &(j, required) in &adj[i] {
            if let Some(req) = required.filter(|&req| !seen[req]) {
                pending[req].push(j);
            } else {
                visit(j, &mut seen, &mut result);
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lane_and_cut_weights() {
        let mut cells = [0; 12];
        let areas = partition(12, &[1; 12], &[15; 12], &mut cells);
        assert_eq!(
            areas[0]
                .necks
                .iter()
                .map(|n| n.quarters)
                .collect::<Vec<_>>(),
            [16, 20, 24, 20, 16]
        );
        let areas = partition(2, &[1; 4], &[6, 12, 3, 9], &mut cells[..4]);
        assert_eq!(areas.len(), 1);
        assert_eq!(areas[0].quarters, 8);
        partition(2, &[1; 4], &[15, 0, 0, 15], &mut cells[..4]);
        assert_eq!(cells[..4], [1, 0, 0, 2]);
    }
    #[test]
    fn order_and_unmet_prerequisite_cycle() {
        let edges = [
            (0, 1, Some(2)),
            (0, 2, None),
            (2, 3, Some(4)),
            (2, 4, Some(3)),
        ]
        .map(|(from, to, requires)| Edge {
            from,
            to,
            one_way: true,
            requires,
        });
        assert_eq!(reachable(0, 5, edges.into_iter()), [0, 2, 1]);
        assert_eq!(reachable(1, 5, edges.into_iter()), [1]);
    }
}
