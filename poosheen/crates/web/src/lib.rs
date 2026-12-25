//! The viewer on a page. The page's buttons are plain HTML; they speak to the viewer through [`page::act`] and
//! [`page::state`]. Worlds are made in a worker, which sends them over as bytes.

pub mod wire;

#[cfg(target_arch = "wasm32")]
pub mod bakery;
#[cfg(target_arch = "wasm32")]
pub mod book;
#[cfg(target_arch = "wasm32")]
mod canvas;
#[cfg(target_arch = "wasm32")]
mod crew;
#[cfg(target_arch = "wasm32")]
mod graph;
#[cfg(target_arch = "wasm32")]
pub mod page;
