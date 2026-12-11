//! Test support for Emberline: the synthetic test images and their ground
//! truth.
//!
//! The engine has to be provable without a laser and without any third-party
//! artwork in the repository (brief section 7), so every test image is drawn
//! by the code in this crate. It serves two purposes:
//!
//! - **The committed fixtures.** [`catalog`] defines the images kept under
//!   `testdata/fixtures`; `cargo fixtures` writes them and a test checks that
//!   what is committed is exactly what the generator makes.
//! - **A library for tests.** Any crate can list this one under
//!   `[dev-dependencies]` and draw what its tests need: a fixture with its
//!   ground truth ([`catalog::build`]), a shape or a line of text at any size
//!   ([`shapes`], [`font`]), a font collection made of single fonts
//!   ([`font_files::collection`]), a 45-megapixel synthetic photo
//!   ([`ramps::synthetic_photo`]), the picture of a traced result to compare
//!   with its input ([`render::rasterize`]), a JPEG file of any of those
//!   ([`jpeg::encode`]), a photograph whose subject is known exactly
//!   ([`subject`]), or a count of the memory a piece of code takes
//!   ([`alloc::Counting`]).
//!
//! This crate is never a normal dependency of shipped code.
//!
//! # Reproducible to the bit
//!
//! A fixture must come out identical on Windows, macOS and Linux, or the
//! committed files could not be checked in CI. So nothing here uses the
//! standard library's `sin`, `cos`, `exp`, `ln` or `powf`, whose last bits
//! vary by platform: randomness comes from [`rng`], rotation from [`math`],
//! and everything else from arithmetic and square roots, which are exact
//! everywhere.

pub mod alloc;
pub mod catalog;
pub mod font;
pub mod font_files;
pub mod heic;
mod hevc;
pub mod jpeg;
pub mod math;
pub mod paper;
pub mod png_io;
pub mod ramps;
pub mod render;
pub mod rng;
pub mod shapes;
pub mod store;
pub mod subject;

pub use catalog::{Fixture, PIXELS_PER_MM, Truth};
pub use png_io::Pixels;
