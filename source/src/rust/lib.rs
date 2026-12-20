//! Freestanding Windows app. Cargo tests compile these modules directly.
#![cfg(any(windows_app, test))]
#![cfg_attr(not(test), no_std)]
#![deny(unsafe_op_in_unsafe_fn)]

mod behavior;
mod cat_image;
mod catalog;
#[cfg(test)]
#[path = "../../tests/core.rs"]
mod core_tests;
#[cfg_attr(test, allow(dead_code))]
mod desktop;
mod gait;
mod gesture;
mod heart;
mod motion;
mod sprites;
mod text;
#[cfg(test)]
#[cfg_attr(feature = "native", allow(dead_code))]
#[path = "../../tests/traces.rs"]
mod traces;
