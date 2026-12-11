//! Decoding and encoding of the individual formats.

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder};

use crate::picture::Picture;
use crate::{Error, Format, Result, heic, quant};

/// How hard oxipng works. 2 is its own default: a good trade of time for size.
const PNG_EFFORT: u8 = 2;

/// Decode image data of a known format into upright RGBA pixels.
pub fn decode(data: &[u8], format: Format) -> Result<Picture> {
    let err = |e: image::ImageError| Error::Decode(e.to_string());
    match format {
        Format::Png => {
            from_decoder(image::codecs::png::PngDecoder::new(Cursor::new(data)).map_err(err)?)
        }
        Format::Jpg => {
            from_decoder(image::codecs::jpeg::JpegDecoder::new(Cursor::new(data)).map_err(err)?)
        }
        Format::Heic => heic::decode(data),
    }
}

fn from_decoder(mut decoder: impl ImageDecoder) -> Result<Picture> {
    let err = |e: image::ImageError| Error::Decode(e.to_string());
    // A profile only describes the channels it was made for. Gray sources are
    // expanded to RGB here, so a gray profile would no longer fit: drop it.
    let icc = if decoder.color_type().has_color() {
        decoder.icc_profile().ok().flatten()
    } else {
        None
    };
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(err)?;
    img.apply_orientation(orientation);
    let rgba = img.into_rgba8();
    Ok(Picture {
        width: rgba.width(),
        height: rgba.height(),
        rgba: rgba.into_raw(),
        icc,
    })
}

/// Encode as JPG. See-through areas are laid over `background`.
pub fn encode_jpg(pic: &Picture, quality: u8, background: [u8; 3]) -> Result<Vec<u8>> {
    use jpeg_encoder::{ColorType, Encoder, SamplingFactor};

    let (width, height) = match (u16::try_from(pic.width), u16::try_from(pic.height)) {
        (Ok(w), Ok(h)) => (w, h),
        _ => return Err(Error::TooLarge("JPG")),
    };
    let err = |e: jpeg_encoder::EncodingError| Error::Encode(e.to_string());
    let mut out = Vec::new();
    let mut encoder = Encoder::new(&mut out, quality.clamp(1, 100));
    encoder.set_progressive(true);
    encoder.set_optimized_huffman_tables(true);
    // Full colour resolution at the top of the range, where the eye can still
    // tell; halved below it, where the bytes are better spent on detail.
    encoder.set_sampling_factor(if quality >= 90 {
        SamplingFactor::F_1_1
    } else {
        SamplingFactor::F_2_2
    });
    let rgb = pic.flattened_rgb(background);
    // A colour profile describes three channels, so only drop to one channel
    // when there is no profile to contradict.
    if pic.icc.is_none()
        && rgb
            .as_chunks::<3>()
            .0
            .iter()
            .all(|p| p[0] == p[1] && p[1] == p[2])
    {
        let luma: Vec<u8> = rgb.as_chunks::<3>().0.iter().map(|p| p[0]).collect();
        encoder
            .encode(&luma, width, height, ColorType::Luma)
            .map_err(err)?;
    } else {
        if let Some(icc) = &pic.icc {
            encoder.add_icc_profile(icc).map_err(err)?;
        }
        encoder
            .encode(&rgb, width, height, ColorType::Rgb)
            .map_err(err)?;
    }
    Ok(out)
}

fn png_options() -> oxipng::Options {
    let mut options = oxipng::Options::from_preset(PNG_EFFORT);
    // Drop text, timestamps and the like; keep what affects how it looks
    // (colour profile, gamma, pixel density).
    options.strip = oxipng::StripChunks::Safe;
    options
}

fn png_err(e: oxipng::PngError) -> Error {
    Error::Encode(e.to_string())
}

/// Recompress an existing PNG file without touching a single pixel.
pub fn optimize_png(data: &[u8]) -> Result<Vec<u8>> {
    oxipng::optimize_from_memory(data, &png_options()).map_err(|e| Error::Decode(e.to_string()))
}

/// Encode as a lossless PNG, using the smallest pixel layout that fits.
pub fn encode_png(pic: &Picture) -> Result<Vec<u8>> {
    let mut raw = oxipng::RawImage::new(
        pic.width,
        pic.height,
        oxipng::ColorType::RGBA,
        oxipng::BitDepth::Eight,
        pic.rgba.clone(),
    )
    .map_err(png_err)?;
    if let Some(icc) = &pic.icc {
        raw.add_icc_profile(icc);
    }
    raw.create_optimized_png(&png_options()).map_err(png_err)
}

/// Encode as a PNG with at most `colors` colours (each with its own alpha).
pub fn encode_png_palette(pic: &Picture, colors: usize) -> Result<Vec<u8>> {
    let (palette, indices) = quant::quantize(
        &pic.rgba,
        pic.width as usize,
        pic.height as usize,
        colors.clamp(2, 256),
    );
    let palette = palette
        .into_iter()
        .map(|c| oxipng::RGBA8::new(c[0], c[1], c[2], c[3]))
        .collect();
    let mut raw = oxipng::RawImage::new(
        pic.width,
        pic.height,
        oxipng::ColorType::Indexed { palette },
        oxipng::BitDepth::Eight,
        indices,
    )
    .map_err(png_err)?;
    if let Some(icc) = &pic.icc {
        raw.add_icc_profile(icc);
    }
    raw.create_optimized_png(&png_options()).map_err(png_err)
}

/// Encode as HEIC.
pub fn encode_heic(pic: &Picture, quality: u8) -> Result<Vec<u8>> {
    heic::encode(pic, quality)
}

/// Width and height from a PNG header, without decoding.
pub fn png_dimensions(data: &[u8]) -> Option<(u32, u32)> {
    let ihdr = data.get(16..24)?;
    Some((
        u32::from_be_bytes(ihdr[0..4].try_into().ok()?),
        u32::from_be_bytes(ihdr[4..8].try_into().ok()?),
    ))
}
