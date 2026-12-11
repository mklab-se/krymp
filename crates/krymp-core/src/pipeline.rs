//! The one entry point: image bytes and a [`Job`] in, image bytes out.

use crate::picture::Picture;
use crate::{Error, Format, Result, Scale, codec};

/// Quality used for JPG and HEIC when none is asked for.
pub const DEFAULT_QUALITY: u8 = 80;
/// The highest quality tried when searching for a size target.
const MAX_SEARCH_QUALITY: u8 = 92;
/// Below this, lossy formats visibly fall apart. A size target that needs
/// less is refused, and the caller is told to scale down instead.
const MIN_QUALITY: u8 = 25;
/// Palette sizes tried, in order, when a PNG must hit a size target.
const PALETTE_LADDER: [usize; 5] = [256, 128, 64, 32, 16];

/// What to do with one image.
#[derive(Debug, Clone)]
pub struct Job {
    /// Output format. `None` keeps the format of the input.
    pub to: Option<Format>,
    /// Reduce resolution. `None` keeps it.
    pub scale: Option<Scale>,
    /// Quality from 1 to 100. For PNG, anything below 100 reduces the image
    /// to a palette. `None` means: the default for lossy formats, lossless
    /// for PNG.
    pub quality: Option<u8>,
    /// The result must not be larger than this many bytes.
    pub max_size: Option<u64>,
    /// Colour laid under see-through areas when the output has no alpha (JPG).
    pub background: [u8; 3],
}

impl Default for Job {
    fn default() -> Self {
        Job {
            to: None,
            scale: None,
            quality: None,
            max_size: None,
            background: [255, 255, 255],
        }
    }
}

/// The result of processing one image.
#[derive(Debug)]
pub struct Outcome {
    /// The bytes of the output file.
    pub bytes: Vec<u8>,
    /// The format of the input.
    pub src_format: Format,
    /// The format of the output.
    pub format: Format,
    /// Width and height of the input, upright.
    pub src_dims: (u32, u32),
    /// Width and height of the output.
    pub dims: (u32, u32),
    /// True when krymp could not make the file any smaller and `bytes` is the
    /// input, untouched.
    pub unchanged: bool,
    /// How the output was encoded, for people: `quality 74`, `lossless`,
    /// `64 colours`.
    pub detail: String,
}

/// Convert, scale and shrink one image according to `job`.
pub fn process(input: &[u8], job: &Job) -> Result<Outcome> {
    let src_format = Format::detect(input).ok_or(Error::UnknownFormat)?;
    let format = job.to.unwrap_or(src_format);
    let same_format = format == src_format;
    let fits = |len: usize| job.max_size.is_none_or(|max| len as u64 <= max);
    let untouched = |dims: (u32, u32)| Outcome {
        bytes: input.to_vec(),
        src_format,
        format,
        src_dims: dims,
        dims,
        unchanged: true,
        detail: "already as small as it gets".into(),
    };

    // A PNG that only needs to get smaller: recompress the file as it is.
    // Nothing is decoded and re-encoded, so not even 16-bit depth is lost.
    if same_format && format == Format::Png && job.scale.is_none() && job.quality.is_none() {
        let optimized = codec::optimize_png(input)?;
        if fits(optimized.len().min(input.len())) {
            let dims = codec::png_dimensions(input).unwrap_or((0, 0));
            if optimized.len() >= input.len() {
                return Ok(untouched(dims));
            }
            return Ok(Outcome {
                bytes: optimized,
                src_format,
                format,
                src_dims: dims,
                dims,
                unchanged: false,
                detail: "lossless".into(),
            });
        }
    }

    let mut pic = codec::decode(input, src_format)?;
    let src_dims = (pic.width, pic.height);
    let dims = job
        .scale
        .map_or(src_dims, |s| s.apply(pic.width, pic.height));
    let only_shrinking = same_format && dims == src_dims;

    // Already under the size target and nothing else was asked for.
    if only_shrinking && job.quality.is_none() && job.max_size.is_some() && fits(input.len()) {
        return Ok(untouched(src_dims));
    }
    if dims != src_dims {
        pic = pic.resized(dims.0, dims.1)?;
    }

    let (bytes, detail) = match format {
        Format::Jpg => lossy(job, |q| codec::encode_jpg(&pic, q, job.background))?,
        Format::Heic => lossy(job, |q| codec::encode_heic(&pic, q))?,
        Format::Png => png(job, &pic)?,
    };

    if only_shrinking && bytes.len() >= input.len() && fits(input.len()) {
        return Ok(untouched(src_dims));
    }
    Ok(Outcome {
        bytes,
        src_format,
        format,
        src_dims,
        dims,
        unchanged: false,
        detail,
    })
}

/// Encode a lossy format: at the asked or default quality, or at the highest
/// quality that meets the size target.
fn lossy(job: &Job, encode: impl FnMut(u8) -> Result<Vec<u8>>) -> Result<(Vec<u8>, String)> {
    let mut encode = encode;
    let (bytes, quality) = match job.max_size {
        None => {
            let q = job.quality.unwrap_or(DEFAULT_QUALITY);
            (encode(q)?, q)
        }
        Some(max) => {
            let top = job.quality.unwrap_or(MAX_SEARCH_QUALITY);
            fit_quality(max, MIN_QUALITY.min(top), top, encode)?
        }
    };
    Ok((bytes, format!("quality {quality}")))
}

/// Binary search for the highest quality in `low..=high` whose output is at
/// most `max` bytes.
fn fit_quality(
    max: u64,
    low: u8,
    high: u8,
    mut encode: impl FnMut(u8) -> Result<Vec<u8>>,
) -> Result<(Vec<u8>, u8)> {
    let fits = |bytes: &Vec<u8>| bytes.len() as u64 <= max;
    let top = encode(high)?;
    if fits(&top) {
        return Ok((top, high));
    }
    let bottom = encode(low)?;
    if !fits(&bottom) {
        return Err(Error::CannotReach {
            target: max,
            smallest: bottom.len() as u64,
        });
    }
    let mut best = (bottom, low);
    let (mut lo, mut hi) = (low + 1, high - 1);
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        let bytes = encode(mid)?;
        if fits(&bytes) {
            best = (bytes, mid);
            lo = mid + 1;
        } else {
            hi = mid - 1;
        }
    }
    Ok(best)
}

/// Encode a PNG: lossless unless a quality or a size target calls for a
/// palette, and then with as many colours as the target allows.
fn png(job: &Job, pic: &Picture) -> Result<(Vec<u8>, String)> {
    let fits = |bytes: &Vec<u8>| job.max_size.is_none_or(|max| bytes.len() as u64 <= max);
    let mut smallest = u64::MAX;
    let mut ladder: Vec<usize> = PALETTE_LADDER.to_vec();

    match job.quality {
        Some(q) if q < 100 => {
            // Quality maps to a palette size: 99 keeps 250 colours, 50 keeps 65.
            let colors = (2.0 + 254.0 * (q as f64 / 100.0).powi(2)).round() as usize;
            ladder.retain(|&c| c < colors);
            ladder.insert(0, colors);
        }
        _ => {
            let bytes = codec::encode_png(pic)?;
            if fits(&bytes) {
                return Ok((bytes, "lossless".into()));
            }
            smallest = bytes.len() as u64;
        }
    }
    for colors in ladder {
        let bytes = codec::encode_png_palette(pic, colors)?;
        if fits(&bytes) {
            return Ok((bytes, format!("{colors} colours")));
        }
        smallest = smallest.min(bytes.len() as u64);
    }
    Err(Error::CannotReach {
        target: job.max_size.unwrap_or(0),
        smallest,
    })
}
