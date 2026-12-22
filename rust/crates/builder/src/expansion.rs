//! Multi-source least-cost expansion over potential crossings.
//! Equal distances settle in node order, independent of edge input order.
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[derive(Clone, Copy, Debug)]
pub struct Link {
    pub a: usize,
    pub b: usize,
    pub cost: f64,
}

pub fn expansion(
    count: usize,
    roots: &[u32],
    links: impl Iterator<Item = Link>,
) -> (Vec<u32>, Vec<i32>) {
    let mut adj = vec![Vec::new(); count];
    for Link { a, b, cost } in links {
        assert!(cost.is_finite() && cost > 0.);
        adj[a].push((b, cost));
        adj[b].push((a, cost));
    }
    let mut best = vec![f64::INFINITY; count];
    let mut parent = vec![-1; count];
    let mut finished = vec![false; count];
    let mut order = Vec::new();
    let mut heap = BinaryHeap::new();
    for &r in roots {
        let i = r as usize;
        best[i] = 0.;
        heap.push(Reverse((0_u64, i)));
    }
    while let Some(Reverse((bits, a))) = heap.pop() {
        if finished[a] {
            continue;
        }
        finished[a] = true;
        order.push(a as u32);
        let distance = f64::from_bits(bits);
        for &(b, cost) in &adj[a] {
            if finished[b] {
                continue;
            }
            let d = distance + cost;
            if d < best[b] {
                best[b] = d;
                parent[b] = a as i32;
                // Nonnegative finite IEEE values sort in unsigned bit order.
                heap.push(Reverse((d.to_bits(), b)));
            } else if d == best[b] && (a as i32) < parent[b] {
                parent[b] = a as i32;
            }
        }
    }
    (order, parent)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cheaper_detour_and_multiple_roots() {
        let links = [(1, 2, 12.), (3, 2, 2.), (1, 3, 1.), (4, 2, 2.), (5, 4, 1.)]
            .map(|(a, b, cost)| Link { a, b, cost });
        let (order, parent) = expansion(7, &[5, 1], links.into_iter());
        assert_eq!(order, [1, 5, 3, 4, 2]);
        assert_eq!(parent, [-1, -1, 3, 1, 5, -1, -1]);
    }
}
