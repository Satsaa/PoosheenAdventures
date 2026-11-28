//! Port of the CPU side of `demo/src/render` (see rust/PLAN.md and rust/PORTING.md): one module per
//! TS file (`lit/lights.ts` is `lights`, `lit/compose.ts` is `compose` + `compose_static`).
pub mod graphics;
pub mod objects;
pub mod palette;
pub mod util;
pub mod water;
