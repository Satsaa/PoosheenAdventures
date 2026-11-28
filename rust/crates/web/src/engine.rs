//! The page's glue to F's renderer: the engine behind it is [`gl::engine::EngineSources`]; these are
//! the small conversions from the render crate's values to the renderer's.

use canon::Canon;
use gl::sources::Light;
use render::lights;

/// a value of one crate's struct as the same-shaped struct of another (small structs only)
pub fn via<A: Canon, B: Canon>(a: &A) -> B {
    canon::parse(&canon::to_string(a)).expect("same-shaped structs")
}

pub fn light(l: &lights::Light) -> Light {
    Light { x: l.x, y: l.y, z: l.z, r: l.r, c: l.c.to_vec(), pulse: l.pulse, id: l.id.clone() }
}
