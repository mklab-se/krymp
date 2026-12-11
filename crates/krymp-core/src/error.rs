//! Error types for `krymp-core`.

use thiserror::Error;

/// Convenient result alias used throughout the core crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Everything that can go wrong while processing one image.
#[derive(Debug, Error)]
pub enum Error {
    /// The input is not a PNG, JPG or HEIC image.
    #[error("not a PNG, JPG or HEIC image")]
    UnknownFormat,

    /// The image data could not be decoded.
    #[error("could not read the image: {0}")]
    Decode(String),

    /// The image could not be encoded.
    #[error("could not write the image: {0}")]
    Encode(String),

    /// HEIC is not available on this platform.
    #[error("HEIC is only supported on macOS for now")]
    HeicUnsupported,

    /// The size target cannot be met without scaling the image down.
    #[error(
        "cannot get below {} at this resolution without wrecking the picture (smallest: {}); about {2}% of this resolution should fit: --scale {2}%",
        crate::format_size(*target),
        crate::format_size(*smallest),
        suggested_scale(*target, *smallest)
    )]
    CannotReach {
        /// The size that was asked for, in bytes.
        target: u64,
        /// The smallest size krymp could produce, in bytes.
        smallest: u64,
    },

    /// The image is too large for the output format.
    #[error("the image is too large for {0} (limit is 65535 pixels per side)")]
    TooLarge(&'static str),

    /// A size, scale or other user-supplied value did not parse.
    #[error("{0}")]
    Invalid(String),
}

/// A scale (in percent, per side) that should bring `smallest` under `target`.
/// File size follows the pixel count, so the side shrinks by the square root;
/// a tenth is taken off as margin and the result rounded down to a tidy step.
fn suggested_scale(target: u64, smallest: u64) -> u32 {
    let side = (target as f64 / smallest.max(1) as f64).sqrt() * 90.0;
    ((side / 5.0).floor() as u32 * 5).clamp(5, 95)
}
