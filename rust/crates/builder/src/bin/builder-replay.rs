//! Replay native walking partition and route traversal against an exported
//! reference survey. Benchmark timings exclude file I/O and verification.
use std::io::{self, Error, Read};
use std::time::{Duration, Instant};
use world_builder::travel::{partition, reachable, Edge};

fn invalid(message: &str) -> Error {
    Error::new(io::ErrorKind::InvalidData, message.to_owned())
}

fn word(data: &mut &[u8]) -> io::Result<u32> {
    let mut b = [0; 4];
    data.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn replay(mut input: &[u8], iterations: usize) -> io::Result<()> {
    input = input
        .strip_prefix(b"WB01")
        .ok_or_else(|| invalid("Expected World Builder survey WB01"))?;
    let width = word(&mut input)? as usize;
    let height = word(&mut input)? as usize;
    if !(1..=8000).contains(&width) || !(1..=6000).contains(&height) {
        return Err(invalid("Invalid map dimensions"));
    }
    let count = width * height;
    let start = word(&mut input)? as usize;
    let areas = word(&mut input)? as usize;
    let links = word(&mut input)? as usize;
    let visits = word(&mut input)? as usize;
    if areas > count
        || start > areas
        || visits > areas
        || links > input.len() / 16
        || 6 * count + 16 * links + 4 * visits != input.len()
    {
        return Err(invalid("Invalid survey lengths"));
    }
    let (levels, rest) = input.split_at(count);
    let (masks, rest) = rest.split_at(count);
    if masks.iter().any(|&m| m > 15) {
        return Err(invalid("Invalid triangle mask"));
    }
    let (labels, mut data) = rest.split_at(4 * count);
    let mut edges = Vec::with_capacity(links);
    for _ in 0..links {
        let from = word(&mut data)? as usize;
        let to = word(&mut data)? as usize;
        let one_way = word(&mut data)? != 0;
        let req = word(&mut data)?;
        let requires = (req != u32::MAX).then_some(req as usize);
        if from > areas || to > areas || requires.is_some_and(|id| id > areas) {
            return Err(invalid("Unknown area in travel edge"));
        }
        edges.push(Edge {
            from,
            to,
            one_way,
            requires,
        });
    }
    let expected = (0..visits)
        .map(|_| word(&mut data))
        .collect::<Result<Vec<_>, _>>()?;
    let mut cells = vec![0; count];
    let mut partition_time = Duration::ZERO;
    let mut traversal_time = Duration::ZERO;
    let mut necks = 0;
    for _ in 0..iterations {
        let t = Instant::now();
        let result = partition(width, levels, masks, &mut cells);
        partition_time += t.elapsed();
        let t = Instant::now();
        let seen = if start > 0 {
            reachable(start, areas + 1, edges.iter().copied())
        } else {
            Vec::new()
        };
        traversal_time += t.elapsed();
        if result.len() != areas {
            return Err(invalid("Area count mismatch"));
        }
        necks = result.iter().map(|a| a.necks.len()).sum::<usize>();
        for (i, &label) in labels.as_chunks::<4>().0.iter().enumerate() {
            if cells[i] != i32::from_le_bytes(label) {
                return Err(invalid(&format!(
                    "Walking area mismatch at {},{}",
                    i % width,
                    i / width
                )));
            }
        }
        if seen != expected {
            return Err(invalid("Visited areas or order differed"));
        }
    }
    let ms = |t: Duration| t.as_secs_f64() * 1000. / iterations as f64;
    println!("{width}x{height}, {areas} areas, {necks} bottlenecks, {links} links, {visits} reachable. Labels and visits matched. Mean of {iterations}: {:.3} ms partition, {:.3} ms traversal.",ms(partition_time),ms(traversal_time));
    Ok(())
}

fn main() -> io::Result<()> {
    let mut args = std::env::args().skip(1);
    let file = args
        .next()
        .ok_or_else(|| invalid("Usage: builder-replay FILE [ITERATIONS]"))?;
    let iterations = match args.next() {
        Some(n) => n
            .parse::<usize>()
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| invalid("Expected a positive iteration count"))?,
        None => 1,
    };
    replay(&std::fs::read(file)?, iterations)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_fails_on_unmatched_label() {
        let mut data = b"WB01".to_vec();
        for v in [1_u32, 1, 1, 1, 0, 1] {
            data.extend(v.to_le_bytes());
        }
        data.extend([1, 15, 1, 0, 0, 0, 1, 0, 0, 0]);
        replay(&data, 2).unwrap();
        data[30] = 0;
        assert!(replay(&data, 1).is_err());
    }
}
