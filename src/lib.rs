//! Lattice Generator: turns a block, pipe, cylinder or cone into a printable lattice.
pub mod gltf;
pub mod mesher;
pub mod pattern;
pub mod plan;
pub mod shape;
pub mod sheet;
pub mod sizes;
pub mod tidy;
pub mod web;
#[cfg(target_arch = "wasm32")]
mod guest;
