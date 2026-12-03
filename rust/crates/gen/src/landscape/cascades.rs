//! A traversal follows one continuous sheet from its lip to the level water below.
use pcore::types::Dir;
use pterrain::geography::{neighbours, water, Geography};
use std::cmp::Reverse;

#[derive(Clone, Copy, Debug)]
pub struct Cascade {
    pub lip: usize,
    pub landing: usize,
    pub dir: Dir,
}

pub fn trace(w: usize, geo: &Geography) -> Vec<Cascade> {
    let n = geo.water.len();
    let mut cascades = Vec::new();
    pterrain::art::each_sheet(w, n, |i| geo.water[i] == water::FALLS, |sheet| {
        // Trace backward from every wet landing. Each cell has one downstream link,
        // so each candidate lip is paired with the landing its own water reaches.
        let mut lanes = Vec::new();
        for &i in sheet {
            let Ok(j) = usize::try_from(geo.flow[i]) else { continue };
            if geo.water[j] != water::DRY && geo.water[j] != water::FALLS {
                lanes.push((i, j));
            }
        }
        let count = sheet.len() as i64;
        let sum_x: i64 = sheet.iter().map(|&i| (i % w) as i64).sum();
        let sum_y: i64 = sheet.iter().map(|&i| (i / w) as i64).sum();
        let mut best = None;
        while let Some((i, landing)) = lanes.pop() {
            for (side, near) in neighbours(i, w, n).into_iter().enumerate() {
                let Ok(lip) = usize::try_from(near) else { continue };
                if geo.flow[lip] != i as i32 { continue; }
                if geo.water[lip] == water::FALLS {
                    lanes.push((lip, landing));
                } else if geo.water[lip] != water::DRY && geo.bed[lip] > geo.bed[landing] {
                    let dir = [Dir::S, Dir::W, Dir::N, Dir::E][side];
                    let centered = match dir {
                        Dir::N | Dir::S => (count * (lip % w) as i64 - sum_x).abs(),
                        _ => (count * (lip / w) as i64 - sum_y).abs(),
                    };
                    let rank = (geo.bed[lip], -geo.bed[landing], Reverse(centered), Reverse(lip));
                    if best.as_ref().is_none_or(|(old, _)| rank > *old) {
                        best = Some((rank, Cascade { lip, landing, dir }));
                    }
                }
            }
        }
        if let Some((_, fall)) = best { cascades.push(fall); }
    });
    cascades
}
