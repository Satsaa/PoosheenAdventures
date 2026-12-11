use canon::serde_json::json;
use pcore::types::DimKind;
use std::time::Instant;
fn main() {
    let count: usize = std::env::args().nth(1).and_then(|n| n.parse().ok()).unwrap_or(40);
    let mut valid = 0;
    let mut times = Vec::new();
    for i in 0..count {
        let seed = match i {0=>"1pk9tes".to_string(),1=>"poosheen".into(),2=>"tidal-4".into(),3=>"tidal-9".into(),_=>format!("native-check-{i}")};
        let settings = match i % 10 {
            2|3 if i < 10=>json!({"worldW":3,"worldH":3,"landCoverage":0.3,"landlocked":0,"coastFromSeed":false}),
            4=>json!({"tileWidth":104,"tileHeight":80}),
            5=>json!({"tileWidth":224,"tileHeight":168}),
            6=>json!({"ridges":2,"levels":3,"riverWeight":0,"seaWeight":0}),
            7=>json!({"tileWidth":105,"tileHeight":81,"beachFrequency":4,"marshFrequency":0}),
            _=>json!({})
        };
        let start=Instant::now();
        match gen::index::generate_world(&seed,Some(&settings)){
          Ok(w)=> {
            if w.ok && w.solution.ok && w.lints.iter().all(|l| l.id!="tileset"||l.ok) { valid+=1; }
            else {println!("{seed} {settings} attempts {} {:?}",w.stats.attempts,w.lints.iter().filter(|l| !l.ok).map(|l| (&l.id,&l.detail)).collect::<Vec<_>>());}
            let d=w.dims.iter().find(|d| d.kind==DimKind::Overworld).unwrap();
            assert!(d.terrain_tiles.is_some());
          }
          Err(e)=>println!("{seed} {settings}: {e}")
        }
        times.push(start.elapsed().as_millis());
    }
    times.sort_unstable();
    println!("{valid}/{count} fully valid, median {}ms, slowest {}ms",times[count/2],times[count-1]);
}
