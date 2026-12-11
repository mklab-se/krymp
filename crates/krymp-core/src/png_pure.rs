//! A PNG writer in pure Rust, for platforms where the C-backed one is not used.
//!
//! oxipng compresses better (it tries more filter strategies and uses
//! libdeflate), but libdeflate is C. This writer needs nothing but Rust. It
//! picks the smallest pixel layout that holds the image (palette, gray, RGB,
//! with or without alpha), tries a few row filters in parallel and keeps the
//! smallest result.

use std::borrow::Cow;

use crate::picture::Picture;
use crate::{Error, Format, Result, codec, quant};

/// Row filters worth trying. Which one wins depends on the picture: flat
/// graphics compress best unfiltered, photos with one of the adaptive ones.
const FILTERS: [png::Filter; 3] = [
    png::Filter::NoFilter,
    png::Filter::Adaptive,
    png::Filter::MinEntropy,
];

/// Encode as a lossless PNG in the smallest layout that fits.
pub fn encode(pic: &Picture) -> Result<Vec<u8>> {
    let icc = pic.icc.as_deref();
    let pixels = pic.rgba.as_chunks::<4>().0;
    let opaque = pixels.iter().all(|p| p[3] == 255);
    let gray = pixels.iter().all(|p| p[0] == p[1] && p[1] == p[2]);

    if let Some((palette, indices)) = quant::exact_palette(&pic.rgba, 256) {
        // A palette index costs as much as a gray sample, and gray needs no
        // palette, so gray wins unless the palette is small enough to use
        // fewer than eight bits per pixel.
        if !(gray && opaque && palette.len() > 16) {
            return encode_palette(pic.width, pic.height, &palette, &indices, icc);
        }
    }
    let (color, data): (png::ColorType, Vec<u8>) = match (gray, opaque) {
        (true, true) => (
            png::ColorType::Grayscale,
            pixels.iter().map(|p| p[0]).collect(),
        ),
        (true, false) => (
            png::ColorType::GrayscaleAlpha,
            pixels.iter().flat_map(|p| [p[0], p[3]]).collect(),
        ),
        (false, true) => (
            png::ColorType::Rgb,
            pixels.iter().flat_map(|p| [p[0], p[1], p[2]]).collect(),
        ),
        // The colour hidden in a fully transparent pixel is never seen:
        // zeroing it makes those areas compress to almost nothing.
        (false, false) => (
            png::ColorType::Rgba,
            pixels
                .iter()
                .flat_map(|p| if p[3] == 0 { [0; 4] } else { *p })
                .collect(),
        ),
    };
    let mut info = png::Info::with_size(pic.width, pic.height);
    info.color_type = color;
    info.bit_depth = png::BitDepth::Eight;
    info.icc_profile = icc.map(Cow::Borrowed);
    smallest(&info, &data)
}

/// Encode an image that has already been reduced to a palette.
pub fn encode_palette(
    width: u32,
    height: u32,
    palette: &[[u8; 4]],
    indices: &[u8],
    icc: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let (depth, bits) = match palette.len() {
        0..=2 => (png::BitDepth::One, 1),
        3..=4 => (png::BitDepth::Two, 2),
        5..=16 => (png::BitDepth::Four, 4),
        _ => (png::BitDepth::Eight, 8),
    };
    let rgb: Vec<u8> = palette.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    // Alpha values are only stored up to the last entry that is not opaque.
    let mut alpha: Vec<u8> = palette.iter().map(|c| c[3]).collect();
    while alpha.last() == Some(&255) {
        alpha.pop();
    }

    let mut info = png::Info::with_size(width, height);
    info.color_type = png::ColorType::Indexed;
    info.bit_depth = depth;
    info.palette = Some(Cow::Owned(rgb));
    info.trns = (!alpha.is_empty()).then_some(Cow::Owned(alpha));
    info.icc_profile = icc.map(Cow::Borrowed);
    if bits == 8 {
        smallest(&info, indices)
    } else {
        smallest(&info, &pack(indices, width as usize, bits))
    }
}

/// Pack one palette index per byte into `bits` per pixel. Every row starts on
/// a byte boundary, first pixel in the highest bits.
fn pack(indices: &[u8], width: usize, bits: usize) -> Vec<u8> {
    let row_bytes = (width * bits).div_ceil(8);
    let mut packed = Vec::with_capacity(row_bytes * (indices.len() / width.max(1)));
    for row in indices.chunks(width.max(1)) {
        let start = packed.len();
        packed.resize(start + row_bytes, 0u8);
        for (x, &index) in row.iter().enumerate() {
            let bit = x * bits;
            packed[start + bit / 8] |= index << (8 - bits - bit % 8);
        }
    }
    packed
}

/// Encode with each filter in [`FILTERS`], in parallel, and keep the smallest.
fn smallest(info: &png::Info, data: &[u8]) -> Result<Vec<u8>> {
    let encode = |filter: png::Filter| -> Result<Vec<u8>> {
        let err = |e: png::EncodingError| Error::Encode(e.to_string());
        let mut out = Vec::new();
        let mut encoder = png::Encoder::with_info(&mut out, info.clone()).map_err(err)?;
        encoder.set_compression(png::Compression::High);
        encoder.set_filter(filter);
        let mut writer = encoder.write_header().map_err(err)?;
        writer.write_image_data(data).map_err(err)?;
        writer.finish().map_err(err)?;
        Ok(out)
    };
    let results: Vec<Result<Vec<u8>>> = std::thread::scope(|scope| {
        let handles: Vec<_> = FILTERS
            .map(|filter| scope.spawn(move || encode(filter)))
            .into_iter()
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("a PNG encoding thread panicked"))
            .collect()
    });
    let mut best: Option<Vec<u8>> = None;
    for result in results {
        let bytes = result?;
        if best.as_ref().is_none_or(|b| bytes.len() < b.len()) {
            best = Some(bytes);
        }
    }
    best.ok_or_else(|| Error::Encode("no PNG filter produced a result".into()))
}

/// Recompress an existing PNG file without changing how it looks. A file this
/// writer cannot improve on safely (16 bits per channel) is returned as it is.
pub fn optimize(data: &[u8]) -> Result<Vec<u8>> {
    // Byte 24 of a PNG is the bit depth. This writer works in 8 bits, and
    // dropping to 8 would not be lossless.
    if data.get(24) == Some(&16) {
        return Ok(data.to_vec());
    }
    encode(&codec::decode(data, Format::Png)?)
}

#[cfg(test)]
mod tests {
    use image::ImageDecoder;

    use super::*;

    fn picture(width: u32, height: u32, pixel: impl Fn(u32, u32) -> [u8; 4]) -> Picture {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend_from_slice(&pixel(x, y));
            }
        }
        Picture {
            width,
            height,
            rgba,
            icc: None,
        }
    }

    fn decoded(png: &[u8]) -> Vec<u8> {
        image::load_from_memory(png)
            .unwrap()
            .into_rgba8()
            .into_raw()
    }

    /// Bit depth and colour type from the PNG header.
    fn layout(png: &[u8]) -> (u8, u8) {
        (png[24], png[25])
    }

    /// Many colours, so no palette fits.
    fn colourful(x: u32, y: u32) -> [u8; 3] {
        [(x * 7) as u8, (y * 5) as u8, (x * y) as u8]
    }

    #[test]
    fn colour_with_alpha_round_trips_as_rgba() {
        let pic = picture(40, 40, |x, y| {
            let [r, g, b] = colourful(x, y);
            [r, g, b, if x < 10 { 0 } else { 200 }]
        });
        let png = encode(&pic).unwrap();
        assert_eq!(layout(&png), (8, 6));
        // Fully transparent pixels may lose their hidden colour; the rest is exact.
        for (a, b) in decoded(&png).chunks(4).zip(pic.rgba.chunks(4)) {
            assert_eq!(a[3], b[3]);
            if b[3] != 0 {
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn opaque_colour_is_written_without_an_alpha_channel() {
        let pic = picture(40, 40, |x, y| {
            let [r, g, b] = colourful(x, y);
            [r, g, b, 255]
        });
        let png = encode(&pic).unwrap();
        assert_eq!(layout(&png), (8, 2));
        assert_eq!(decoded(&png), pic.rgba);
    }

    #[test]
    fn many_grays_are_written_as_one_channel() {
        let pic = picture(64, 64, |x, y| {
            let v = (x * 4 + y % 4) as u8;
            [v, v, v, 255]
        });
        let png = encode(&pic).unwrap();
        assert_eq!(layout(&png), (8, 0));
        assert_eq!(decoded(&png), pic.rgba);
    }

    #[test]
    fn gray_with_alpha_keeps_its_alpha() {
        let pic = picture(64, 64, |x, y| {
            let v = (x * 4) as u8;
            [v, v, v, (y * 4) as u8]
        });
        let png = encode(&pic).unwrap();
        assert_eq!(layout(&png), (8, 4));
        for (a, b) in decoded(&png).chunks(4).zip(pic.rgba.chunks(4)) {
            assert_eq!(a[3], b[3]);
            if b[3] != 0 {
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn two_colours_need_one_bit_per_pixel() {
        // Width 13 is not a multiple of 8, so rows need padding bits.
        let pic = picture(13, 9, |x, y| {
            if (x + y) % 3 == 0 {
                [255, 0, 0, 255]
            } else {
                [0, 0, 0, 0]
            }
        });
        let png = encode(&pic).unwrap();
        assert_eq!(layout(&png), (1, 3));
        for (a, b) in decoded(&png).chunks(4).zip(pic.rgba.chunks(4)) {
            assert_eq!(a[3], b[3]);
            if b[3] != 0 {
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn a_handful_of_colours_use_four_bits() {
        let pic = picture(21, 10, |x, _| [(x % 12 * 20) as u8, 9, 200, 255]);
        let png = encode(&pic).unwrap();
        assert_eq!(layout(&png), (4, 3));
        assert_eq!(decoded(&png), pic.rgba);
    }

    #[test]
    fn a_given_palette_is_written_with_its_transparency() {
        let palette = [[0, 0, 0, 0], [10, 20, 30, 255], [200, 100, 50, 128]];
        let indices: Vec<u8> = (0..60).map(|i| (i % 3) as u8).collect();
        let png = encode_palette(10, 6, &palette, &indices, None).unwrap();
        assert_eq!(layout(&png).1, 3);
        for (i, p) in decoded(&png).chunks(4).enumerate() {
            assert_eq!(p, palette[i % 3]);
        }
    }

    #[test]
    fn the_colour_profile_is_stored() {
        let icc: Vec<u8> = (0..400u32).map(|i| (i % 250) as u8).collect();
        let mut pic = picture(20, 20, |x, y| {
            let [r, g, b] = colourful(x * 9, y * 9);
            [r, g, b, 255]
        });
        pic.icc = Some(icc.clone());
        let png = encode(&pic).unwrap();
        let mut decoder = image::codecs::png::PngDecoder::new(std::io::Cursor::new(&png)).unwrap();
        assert_eq!(decoder.icc_profile().unwrap(), Some(icc));
    }

    #[test]
    fn optimizing_a_wasteful_png_makes_it_smaller_and_changes_no_pixel() {
        use image::ImageEncoder;
        let pic = picture(120, 80, |x, y| {
            [(x / 8 * 20) as u8, (y / 8 * 30) as u8, 40, 255]
        });
        let mut wasteful = Vec::new();
        image::codecs::png::PngEncoder::new_with_quality(
            &mut wasteful,
            image::codecs::png::CompressionType::Fast,
            image::codecs::png::FilterType::NoFilter,
        )
        .write_image(&pic.rgba, 120, 80, image::ExtendedColorType::Rgba8)
        .unwrap();
        let optimized = optimize(&wasteful).unwrap();
        assert!(optimized.len() < wasteful.len());
        assert_eq!(decoded(&optimized), pic.rgba);
    }

    #[test]
    fn a_sixteen_bit_png_is_left_alone() {
        use image::ImageEncoder;
        let samples: Vec<u8> = (0..16 * 16 * 3 * 2).map(|i| (i * 7 % 256) as u8).collect();
        let mut deep = Vec::new();
        image::codecs::png::PngEncoder::new(&mut deep)
            .write_image(&samples, 16, 16, image::ExtendedColorType::Rgb16)
            .unwrap();
        assert_eq!(optimize(&deep).unwrap(), deep);
    }
}
