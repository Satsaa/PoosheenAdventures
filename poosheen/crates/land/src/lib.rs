//! Climate, height, walls, water and regions.
pub mod bits;
pub mod check;
pub mod climate;
pub mod contour;
pub mod country;
pub mod noise;
pub mod path;
pub mod par;
pub mod relief;
pub mod rough;
pub mod settings;
pub mod surface;
pub mod water;

pub use check::{Breach, Rule, check};
pub use settings::Settings;

pub fn draft(seed: u64, s: Settings, content: &content::Content) -> core_::Area {
    let s = s.sane();
    let rng = core_::Rng::new(seed);
    let t = std::time::Instant::now();
    let rough = rough::make(&rng.fork("rough"), &s);
    eprintln!("rough {:?}", t.elapsed());
    let air = climate::make(&rng.fork("climate"), &s, &rough);
    let country = country::make(&rng.fork("country"), &s, content, &rough, &air);
    let height = country::shaped(&rng.fork("shape"), &s, &rough, &country);
    eprintln!("shaped {:?}", t.elapsed());
    let r = relief::make(&rng.fork("relief"), &s, &rough.shore, &height, &mut |_| true).unwrap();
    eprintln!("relief {:?} tiers {} runs {}", t.elapsed(), r.tiers.len(), r.runs.len());
    let mut a = surface::tiles("Land", s.w, s.h, &r);
    eprintln!("tiles {:?}", t.elapsed());
    let g = water::Givens { settings: &s, rough: &rough, height: &height, air: &air, country: &country, relief: &r };
    let w = water::make(&rng.fork("water"), &g, &mut a, &mut |_| { eprintln!(" w {:?}", t.elapsed()); true }).unwrap();
    eprintln!("water {:?} lakes {} rivers {}", t.elapsed(), w.lakes.len(), w.rivers.len());
    a
}
