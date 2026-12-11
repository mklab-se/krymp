//! How far to scale an image down.

use crate::{Error, Result};

/// A request to reduce resolution. krymp only ever scales down: a scale that
/// would enlarge the image leaves it at its original size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scale {
    /// A percentage of the original size, above 0 and at most 100.
    Percent(f64),
    /// Fit inside a box, keeping the aspect ratio. Either side may be open.
    Fit {
        /// Maximum width in pixels, if limited.
        width: Option<u32>,
        /// Maximum height in pixels, if limited.
        height: Option<u32>,
    },
    /// Limit the longest side to this many pixels.
    LongSide(u32),
}

impl Scale {
    /// Parse `50%`, `1920x1080`, `1920x`, `x1080` or `1600` (longest side).
    pub fn parse(input: &str) -> Result<Self> {
        let bad = |why: &str| {
            Error::Invalid(format!(
                "'{input}' is not a scale{why} (try 50%, 1920x1080, 1920x, x1080 or 1600)"
            ))
        };
        let s = input.trim().to_ascii_lowercase();
        let pixels = |part: &str| -> Result<u32> {
            match part.parse::<u32>() {
                Ok(n) if n > 0 => Ok(n),
                _ => Err(bad("")),
            }
        };
        if let Some(number) = s.strip_suffix('%') {
            let percent: f64 = number.trim().parse().map_err(|_| bad(""))?;
            if percent.is_nan() || percent <= 0.0 {
                return Err(bad(""));
            }
            if percent > 100.0 {
                return Err(bad(": krymp only scales down"));
            }
            return Ok(Scale::Percent(percent));
        }
        if let Some((w, h)) = s.split_once('x') {
            let width = if w.is_empty() { None } else { Some(pixels(w)?) };
            let height = if h.is_empty() { None } else { Some(pixels(h)?) };
            if width.is_none() && height.is_none() {
                return Err(bad(""));
            }
            return Ok(Scale::Fit { width, height });
        }
        Ok(Scale::LongSide(pixels(&s)?))
    }

    /// The size an image of `width` x `height` ends up with. Never larger than
    /// the original and never smaller than one pixel per side.
    pub fn apply(&self, width: u32, height: u32) -> (u32, u32) {
        let (w, h) = (width as f64, height as f64);
        let ratio = match *self {
            Scale::Percent(p) => p / 100.0,
            Scale::Fit { width, height } => {
                let rw = width.map_or(f64::INFINITY, |limit| limit as f64 / w);
                let rh = height.map_or(f64::INFINITY, |limit| limit as f64 / h);
                rw.min(rh)
            }
            Scale::LongSide(limit) => limit as f64 / w.max(h),
        };
        if ratio >= 1.0 {
            return (width, height);
        }
        let side = |v: f64| ((v * ratio).round() as u32).max(1);
        (side(w), side(h))
    }
}
