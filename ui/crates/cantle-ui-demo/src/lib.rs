//! Cantle UI demo: screens, benchmark and web-demo generator.
//!
//! The library half exists so that integration tests and the `cantle-ui-demo`
//! binary share the same screen registry.

#[cfg(not(target_arch = "wasm32"))]
pub mod app;
pub mod bench;
pub mod frames;
pub mod live;
pub mod screens;
pub mod web;
