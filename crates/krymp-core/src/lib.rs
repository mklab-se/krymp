//! The image pipeline behind `krymp`.
//!
//! This crate knows nothing about the command line. It takes the bytes of an
//! image and a [`Job`] describing what to do (convert, scale down, shrink) and
//! returns the bytes of the result. PNG and JPG are handled in pure Rust; HEIC
//! goes through the operating system (ImageIO on macOS).
//!
//! The rule that shapes everything here: the result must look like the
//! original as far as possible. Transparency survives scaling and shrinking,
//! EXIF orientation is applied to the pixels, and colour profiles travel along.

mod codec;
mod error;
mod format;
mod heic;
mod picture;
mod pipeline;
// Compiled everywhere so its tests run everywhere; used where the cfg in `codec` says.
#[cfg_attr(
    not(any(feature = "pure-png", all(windows, target_env = "msvc"))),
    allow(dead_code)
)]
mod png_pure;
pub mod quant;
mod scale;
mod units;

pub use error::{Error, Result};
pub use format::Format;
pub use pipeline::{DEFAULT_QUALITY, Job, Outcome, process};
pub use scale::Scale;
pub use units::{format_size, parse_size};
