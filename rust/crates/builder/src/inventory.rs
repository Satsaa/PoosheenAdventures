//! Permanent ability progression over the actual directed multigraph.
//! All indices are supplied by the host. No object or ability names are built in.
use crate::travel::{reachable, Edge};

pub type Alternatives = Vec<Vec<usize>>;

pub struct Route {
    pub edge: Edge,
    pub gate: Option<usize>,
    pub needs: Option<Alternatives>,
}

pub struct Pickup {
    pub node: usize,
    pub grants: Vec<usize>,
}

#[derive(Default, Debug, PartialEq)]
pub struct Wave {
    pub reached: Vec<u32>,
    pub found: Vec<u32>,
    pub opened: Vec<u32>,
}

fn allows(needs: &Alternatives, held: &[bool]) -> bool {
    needs.iter().any(|group| group.iter().all(|&id| held[id]))
}

/// A pickup is usable on the *next* pass. Returning the last breadth-first
/// order separately preserves order even if a late ability adds a shortcut.
pub fn solve(
    start: usize,
    count: usize,
    abilities: usize,
    routes: &[Route],
    gates: &[Alternatives],
    pickups: &[Pickup],
) -> (Vec<Wave>, Vec<u32>) {
    let mut held = vec![false; abilities];
    let mut visited = vec![false; count];
    let mut collected = vec![false; pickups.len()];
    let mut opened = vec![false; gates.len()];
    let mut waves = Vec::new();
    loop {
        let enabled: Vec<_> = gates.iter().map(|g| allows(g, &held)).collect();
        let available = || {
            routes.iter().filter(|r| {
                r.gate.is_none_or(|i| enabled[i])
                    && r.needs.as_ref().is_none_or(|n| allows(n, &held))
            })
        };
        let seen = reachable(start, count, available().map(|r| r.edge));
        let mut wave = Wave::default();
        for &i in &seen {
            if !std::mem::replace(&mut visited[i as usize], true) {
                wave.reached.push(i);
            }
        }
        let mut accessible = vec![false; gates.len()];
        for route in available() {
            if let Some(i) = route.gate {
                let e = route.edge;
                accessible[i] |=
                    visited[e.from] && visited[e.to] && e.requires.is_none_or(|a| visited[a]);
            }
        }
        for (i, ok) in accessible.into_iter().enumerate() {
            if ok && !std::mem::replace(&mut opened[i], true) {
                wave.opened.push(i as u32);
            }
        }
        for (i, p) in pickups.iter().enumerate() {
            if visited[p.node] && !std::mem::replace(&mut collected[i], true) {
                wave.found.push(i as u32);
                for &k in &p.grants {
                    held[k] = true;
                }
            }
        }
        let done = wave.found.is_empty();
        waves.push(wave);
        if done {
            return (waves, seen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movement_and_gate_are_independent() {
        let route = Route {
            edge: Edge {
                from: 0,
                to: 1,
                one_way: true,
                requires: None,
            },
            gate: Some(0),
            needs: Some(vec![vec![2]]),
        };
        let pickups = [
            Pickup {
                node: 0,
                grants: vec![0, 2],
            },
            Pickup {
                node: 1,
                grants: vec![1],
            },
        ];
        let gates = [vec![vec![0, 1], vec![0, 2]]];
        let (waves, seen) = solve(0, 2, 3, &[route], &gates, &pickups);
        assert_eq!(seen, [0, 1]);
        assert_eq!(waves.len(), 3);
        assert_eq!(waves[0].found, [0]);
        assert!(waves[0].opened.is_empty());
        assert_eq!(waves[1].opened, [0]);
        assert_eq!(waves[1].found, [1]);
    }
}
