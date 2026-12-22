//! Draws a world.
//!
//! - [`Renderer`] draws a [`Frame`]: pictures from a [`Supply`], sprites, lamps, small lights.
//! - [`Scene`] turns an area into frames, with the looks of an [`Art`].
//! - [`Viewer`] is camera, clock and choices; a window, a page or [`offscreen`] shows what it draws.

pub mod app;
mod atlas;
mod away;
mod bins;
pub mod demo;
#[cfg(not(target_arch = "wasm32"))]
pub mod desktop;
mod drift;
mod frame;
mod kiln;
mod looks;
mod maker;
pub mod mood;
#[cfg(not(target_arch = "wasm32"))]
pub mod offscreen;
mod overview;
mod render;
mod scene;
mod shade;
mod things;
mod viewer;
mod worlds;

pub use away::{Asked, Away, Oven};
pub use frame::*;
pub use looks::{Looks, span_thing};
pub use maker::{Maker, Say};
pub use overview::Overview;
pub use render::{MAX_LAMPS, Renderer, Stats, features, limits};
pub use scene::{Art, Body, Clip, Scene, Studio, Who};
pub use shade::Shades;
pub use things::{Outfit, Things};
pub use worlds::Worlds;
pub use viewer::{Settings, Switch, Took, Viewer, ZOOMS, Zoom};
