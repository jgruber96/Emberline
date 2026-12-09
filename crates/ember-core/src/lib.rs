//! Shared types for the Emberline engine.
//!
//! Every other crate depends on this one and on nothing else of Emberline's,
//! so what is defined here is the vocabulary the engine crates, the command
//! line and the app agree on. It has no UI, no platform code, and no
//! algorithms beyond what the types themselves need.
//!
//! | Module | What it defines |
//! |---|---|
//! | [`units`] | [`Mm`], [`Px`] and [`LineInterval`], the machine grid |
//! | [`geometry`] | [`Size`] in millimetres, [`PixelSize`] in pixels |
//! | [`machine`] | [`MachineProfile`] and its modules, riser and rotary |
//! | [`material`] | [`Material`], [`MaterialFamily`] and [`BurnResult`] |
//! | [`safety`] | the do-not-laser list, and the lookup that matches a material's name |
//! | [`settings`] | [`LaserSettings`] and where each value came from |
//! | [`tone`] | [`ToneCurve`], and the tone chain from picture to burn |
//! | [`color`] | the sRGB curve between image files and linear light |
//! | [`object`] | [`ObjectShape`]: flat, cylinder or tapered tumbler |
//! | [`job`] | [`Job`], [`JobLayer`], [`Operation`], [`SourceKind`] |
//! | [`raster`] | [`Raster`], a [`Picture`] as read from a file, and the machine-ready [`BurnRaster`] |
//! | [`vector`] | [`VectorArt`] and its paths |
//! | [`warp`] | [`Warp`]: where the design goes on an object that is not flat |
//! | [`json`] | the document form files are stored in |
//! | [`error`] | [`Error`], [`Result`] and the [`Problems`] collector |
//! | [`id`] | [`ModuleId`] and [`MaterialId`] |
//!
//! # Conventions
//!
//! - **Units.** Physical quantities are millimetres. Scalars at API
//!   boundaries are typed ([`Mm`], [`LineInterval`]); bulk path coordinates
//!   are bare `f64` millimetres ([`vector`]).
//! - **Axes.** `x` runs right and `y` runs down, for rasters and vectors
//!   alike. A raster row is one laser scan line.
//! - **The machine grid.** A raster for the machine has a pixel pitch equal
//!   to its layer's line interval. Sizes are snapped to that grid in one
//!   place only: [`LineInterval::pixel_count`].
//! - **Tone.** Luminance, mark and burn are three different things, all in
//!   linear light; see [`tone`] for the chain,
//!   [`BurnResult::mark_for_luminance`] for the inversion rule, and [`color`]
//!   for getting from an image file's values to linear light and back.
//! - **Errors.** Everything fallible returns [`Result`]. Validation reports
//!   every problem at once, addressed by field.
//! - **No invented numbers.** Settings are optional and carry their origin
//!   ([`settings`]); nothing here supplies a power or a speed.

pub mod color;
pub mod error;
pub mod geometry;
pub mod id;
pub mod job;
pub mod json;
pub mod machine;
pub mod material;
pub mod object;
pub mod raster;
pub mod safety;
pub mod settings;
pub mod tone;
pub mod units;
pub mod vector;
pub mod warp;

pub use error::{Error, ErrorKind, Problem, Problems, Result};
pub use geometry::{PixelSize, Size};
pub use id::{MaterialId, ModuleId};
pub use job::{Job, JobLayer, Operation, SourceKind};
pub use machine::{LaserKind, LaserModule, MachineProfile, RotaryMode};
pub use material::{BurnResult, Material, MaterialFamily};
pub use object::ObjectShape;
pub use raster::{
    BitImage, BurnPixels, BurnRaster, GrayImage, LinearImage, Picture, Raster, RgbImage, RgbaImage,
};
pub use settings::{LaserSettings, Setting, SettingOrigin};
pub use tone::ToneCurve;
pub use units::{LineInterval, Mm, Px};
pub use vector::VectorArt;
pub use warp::Warp;

/// The product's display name.
///
/// This is the one place the name is written in code: the command line, the
/// app's window title and its interface all read it from here, so a rename is
/// a change to this line. The only other copy is `productName` in
/// `app/src-tauri/tauri.conf.json`, which Tauri reads as static JSON; a test
/// in the app crate fails if the two differ.
pub const APP_NAME: &str = "Emberline";

/// The version of the engine: this crate's version, which the whole workspace
/// shares.
pub const ENGINE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_and_version_are_set() {
        assert_eq!(APP_NAME, "Emberline");
        assert!(!ENGINE_VERSION.is_empty());
        assert_eq!(ENGINE_VERSION.split('.').count(), 3);
    }
}
