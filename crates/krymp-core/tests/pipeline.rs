//! Behaviour tests for the image pipeline: what goes in, what must come out.

use image::{ImageDecoder, ImageEncoder};
use krymp_core::{Error, Format, Job, Scale, process};

/// A 200x120 picture: opaque colourful ellipse on a fully transparent background.
fn transparent_png() -> Vec<u8> {
    let (w, h) = (200u32, 120u32);
    let mut img = image::RgbaImage::new(w, h);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let dx = (x as f32 - 100.0) / 80.0;
        let dy = (y as f32 - 60.0) / 45.0;
        if dx * dx + dy * dy < 1.0 {
            *p = image::Rgba([(x + 40) as u8, (y * 2) as u8, 180, 255]);
        }
    }
    png_bytes(&img)
}

fn png_bytes(img: &image::RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    image::codecs::png::PngEncoder::new(&mut out)
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .unwrap();
    out
}

/// A noisy, photo-like opaque picture that does not compress to nothing.
fn photo(w: u32, h: u32) -> image::RgbImage {
    let mut seed = 0x2545_f491u32;
    image::RgbImage::from_fn(w, h, |x, y| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let n = (seed % 40) as u8;
        image::Rgb([
            (x * 255 / w) as u8 / 2 + n,
            (y * 255 / h) as u8 / 2 + n,
            ((x + y) % 200) as u8 / 2 + n,
        ])
    })
}

fn photo_jpg(w: u32, h: u32, quality: u8) -> Vec<u8> {
    let img = photo(w, h);
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
        .write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8)
        .unwrap();
    out
}

fn decode(bytes: &[u8]) -> image::RgbaImage {
    image::load_from_memory(bytes).unwrap().into_rgba8()
}

#[test]
fn scaling_a_png_halves_it_and_keeps_the_transparent_background() {
    let job = Job {
        scale: Some(Scale::parse("50%").unwrap()),
        ..Job::default()
    };
    let out = process(&transparent_png(), &job).unwrap();
    assert_eq!(out.format, Format::Png);
    assert_eq!(out.src_dims, (200, 120));
    assert_eq!(out.dims, (100, 60));
    let img = decode(&out.bytes);
    assert_eq!(img.dimensions(), (100, 60));
    assert_eq!(img.get_pixel(0, 0)[3], 0, "corner must stay transparent");
    assert_eq!(img.get_pixel(50, 30)[3], 255, "centre must stay opaque");
}

#[test]
fn scaling_does_not_darken_the_edge_of_a_transparent_shape() {
    // White disc on transparent black: a resize that ignores alpha drags the
    // hidden black into the edge pixels.
    let mut img = image::RgbaImage::new(64, 64);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (dx, dy) = (x as f32 - 32.0, y as f32 - 32.0);
        if dx * dx + dy * dy < 400.0 {
            *p = image::Rgba([255, 255, 255, 255]);
        }
    }
    let job = Job {
        scale: Some(Scale::parse("50%").unwrap()),
        ..Job::default()
    };
    let out = decode(&process(&png_bytes(&img), &job).unwrap().bytes);
    for p in out.pixels().filter(|p| p[3] > 40) {
        assert!(p[0] > 235, "edge pixel went dark: {p:?}");
    }
}

#[test]
fn png_to_jpg_puts_transparency_on_white_by_default() {
    let job = Job {
        to: Some(Format::Jpg),
        ..Job::default()
    };
    let out = process(&transparent_png(), &job).unwrap();
    assert_eq!(out.format, Format::Jpg);
    assert_eq!(Format::detect(&out.bytes), Some(Format::Jpg));
    let img = decode(&out.bytes);
    let p = img.get_pixel(2, 2);
    assert!(p[0] > 245 && p[1] > 245 && p[2] > 245, "got {p:?}");
}

#[test]
fn png_to_jpg_uses_the_requested_background() {
    let job = Job {
        to: Some(Format::Jpg),
        background: [255, 0, 0],
        ..Job::default()
    };
    let img = decode(&process(&transparent_png(), &job).unwrap().bytes);
    let p = img.get_pixel(2, 2);
    assert!(p[0] > 230 && p[1] < 30 && p[2] < 30, "got {p:?}");
}

#[test]
fn jpg_shrinks_to_a_size_target_without_changing_resolution() {
    let src = photo_jpg(640, 480, 95);
    let target = (src.len() / 3) as u64;
    let job = Job {
        max_size: Some(target),
        ..Job::default()
    };
    let out = process(&src, &job).unwrap();
    assert!(out.bytes.len() as u64 <= target);
    // The search should land close to the target, not far below it.
    assert!(
        out.bytes.len() as u64 > target * 7 / 10,
        "{}",
        out.bytes.len()
    );
    assert_eq!(out.dims, (640, 480));
    assert_eq!(decode(&out.bytes).dimensions(), (640, 480));
}

#[test]
fn an_unreachable_size_target_is_an_error_that_names_the_smallest_result() {
    let src = photo_jpg(640, 480, 95);
    let job = Job {
        max_size: Some(500),
        ..Job::default()
    };
    match process(&src, &job) {
        Err(Error::CannotReach { target, smallest }) => {
            assert_eq!(target, 500);
            assert!(smallest > 500);
        }
        other => panic!(
            "expected CannotReach, got {:?}",
            other.map(|o| o.bytes.len())
        ),
    }
}

#[test]
fn png_size_target_keeps_resolution_and_transparency() {
    // Photo-like content with an alpha hole: lossless cannot reach the target.
    let rgb = photo(320, 240);
    let img = image::RgbaImage::from_fn(320, 240, |x, y| {
        let p = rgb.get_pixel(x, y);
        let a = if x < 40 && y < 40 { 0 } else { 255 };
        image::Rgba([p[0], p[1], p[2], a])
    });
    let src = png_bytes(&img);
    let target = (src.len() / 3) as u64;
    let job = Job {
        max_size: Some(target),
        ..Job::default()
    };
    let out = process(&src, &job).unwrap();
    assert_eq!(out.format, Format::Png);
    assert!(
        out.bytes.len() as u64 <= target,
        "{} > {target}",
        out.bytes.len()
    );
    let back = decode(&out.bytes);
    assert_eq!(back.dimensions(), (320, 240));
    assert_eq!(back.get_pixel(5, 5)[3], 0);
    assert_eq!(back.get_pixel(200, 200)[3], 255);
    // Still looks like the original: average error per channel stays small.
    let err: u64 = img
        .pixels()
        .zip(back.pixels())
        .filter(|(a, _)| a[3] == 255)
        .map(|(a, b)| (0..3).map(|i| a[i].abs_diff(b[i]) as u64).sum::<u64>())
        .sum();
    let mean = err as f64 / (320.0 * 240.0 * 3.0);
    assert!(mean < 12.0, "mean channel error {mean}");
}

#[test]
fn plain_png_shrink_is_lossless() {
    let src = transparent_png();
    let out = process(&src, &Job::default()).unwrap();
    assert!(out.bytes.len() <= src.len());
    assert_eq!(decode(&out.bytes), decode(&src));
}

#[test]
fn a_file_that_cannot_get_smaller_is_returned_unchanged() {
    let first = process(&photo_jpg(320, 240, 60), &Job::default()).unwrap();
    let again = process(&first.bytes, &Job::default()).unwrap();
    assert!(again.unchanged);
    assert_eq!(again.bytes, first.bytes);
}

#[test]
fn jpg_orientation_from_exif_is_applied_to_the_pixels() {
    // Minimal EXIF: big-endian TIFF, one IFD entry, Orientation (0x0112) = 6 (rotate 90).
    let mut exif = b"MM\x00\x2a\x00\x00\x00\x08\x00\x01".to_vec();
    exif.extend_from_slice(b"\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00");
    exif.extend_from_slice(b"\x00\x00\x00\x00");
    let img = photo(40, 20);
    let mut src = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut src, 90);
    enc.add_exif_metadata(&exif).unwrap();
    enc.encode(img.as_raw(), 40, 20, jpeg_encoder::ColorType::Rgb)
        .unwrap();

    let job = Job {
        to: Some(Format::Png),
        ..Job::default()
    };
    let out = process(&src, &job).unwrap();
    assert_eq!(out.dims, (20, 40));
    assert_eq!(decode(&out.bytes).dimensions(), (20, 40));
}

#[test]
fn the_colour_profile_travels_between_jpg_and_png() {
    let icc: Vec<u8> = (0..300u32).map(|i| (i % 251) as u8).collect();
    let img = photo(32, 32);
    let mut jpg = Vec::new();
    let mut enc = jpeg_encoder::Encoder::new(&mut jpg, 90);
    enc.add_icc_profile(&icc).unwrap();
    enc.encode(img.as_raw(), 32, 32, jpeg_encoder::ColorType::Rgb)
        .unwrap();

    let png = process(
        &jpg,
        &Job {
            to: Some(Format::Png),
            ..Job::default()
        },
    )
    .unwrap();
    let mut dec = image::codecs::png::PngDecoder::new(std::io::Cursor::new(&png.bytes)).unwrap();
    assert_eq!(dec.icc_profile().unwrap(), Some(icc.clone()));

    let back = process(
        &png.bytes,
        &Job {
            to: Some(Format::Jpg),
            ..Job::default()
        },
    )
    .unwrap();
    let mut dec = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(&back.bytes)).unwrap();
    assert_eq!(dec.icc_profile().unwrap(), Some(icc));
}

#[test]
fn a_grayscale_picture_becomes_a_single_channel_jpg() {
    let gray = image::RgbaImage::from_fn(64, 64, |x, y| {
        let v = ((x * 3 + y * 2) % 256) as u8;
        image::Rgba([v, v, v, 255])
    });
    let job = Job {
        to: Some(Format::Jpg),
        ..Job::default()
    };
    let out = process(&png_bytes(&gray), &job).unwrap();
    let dec = image::codecs::jpeg::JpegDecoder::new(std::io::Cursor::new(&out.bytes)).unwrap();
    assert_eq!(dec.color_type(), image::ColorType::L8);
}

#[test]
fn garbage_input_is_reported_as_an_unknown_format() {
    assert!(matches!(
        process(b"definitely not an image", &Job::default()),
        Err(Error::UnknownFormat)
    ));
}

#[cfg(target_os = "macos")]
mod heic {
    use super::*;

    #[test]
    fn png_to_heic_and_back_keeps_size_and_transparency() {
        let job = Job {
            to: Some(Format::Heic),
            ..Job::default()
        };
        let heic = process(&transparent_png(), &job).unwrap();
        assert_eq!(Format::detect(&heic.bytes), Some(Format::Heic));

        let job = Job {
            to: Some(Format::Png),
            ..Job::default()
        };
        let png = process(&heic.bytes, &job).unwrap();
        let img = decode(&png.bytes);
        assert_eq!(img.dimensions(), (200, 120));
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert_eq!(img.get_pixel(100, 60)[3], 255);
        let p = img.get_pixel(100, 60);
        // The ellipse centre was (140, 120, 180).
        assert!(p[0].abs_diff(140) < 12 && p[1].abs_diff(120) < 12 && p[2].abs_diff(180) < 12);
    }

    #[test]
    fn heic_honours_a_size_target() {
        let src = photo_jpg(640, 480, 95);
        let big = process(
            &src,
            &Job {
                to: Some(Format::Heic),
                quality: Some(95),
                ..Job::default()
            },
        )
        .unwrap();
        let target = (big.bytes.len() / 2) as u64;
        let out = process(
            &src,
            &Job {
                to: Some(Format::Heic),
                max_size: Some(target),
                ..Job::default()
            },
        )
        .unwrap();
        assert!(out.bytes.len() as u64 <= target);
    }
}

#[test]
fn an_unreachable_target_suggests_a_scale_that_should_work() {
    let message = Error::CannotReach {
        target: 500_000,
        smallest: 573_000,
    }
    .to_string();
    assert!(message.contains("--scale 80%"), "{message}");
    // Far out of reach: still a usable suggestion, never 0%.
    let message = Error::CannotReach {
        target: 300,
        smallest: 573_000,
    }
    .to_string();
    assert!(message.contains("--scale 5%"), "{message}");
}
