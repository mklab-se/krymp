//! Tests for the small building blocks: sizes, scales, formats, palettes.

use krymp_core::{Format, Scale, format_size, parse_size, quant};

#[test]
fn sizes_parse_with_decimal_and_binary_units() {
    assert_eq!(parse_size("500k").unwrap(), 500_000);
    assert_eq!(parse_size("500KB").unwrap(), 500_000);
    assert_eq!(parse_size("1.5MB").unwrap(), 1_500_000);
    assert_eq!(parse_size("2m").unwrap(), 2_000_000);
    assert_eq!(parse_size("800").unwrap(), 800);
    assert_eq!(parse_size("1KiB").unwrap(), 1024);
    assert_eq!(parse_size("10 kb").unwrap(), 10_000);
    assert_eq!(parse_size("1g").unwrap(), 1_000_000_000);
}

#[test]
fn bad_sizes_are_rejected() {
    for bad in ["abc", "", "0", "-5k", "5 parsecs", "k"] {
        assert!(parse_size(bad).is_err(), "{bad:?} should not parse");
    }
}

#[test]
fn sizes_format_for_people() {
    assert_eq!(format_size(900), "900 B");
    assert_eq!(format_size(412_000), "412 kB");
    assert_eq!(format_size(3_200_000), "3.2 MB");
    assert_eq!(format_size(12_340_000), "12 MB");
    assert_eq!(format_size(1_500), "1.5 kB");
}

#[test]
fn scales_parse_and_apply() {
    let dims = |s: &str| Scale::parse(s).unwrap().apply(4000, 3000);
    assert_eq!(dims("50%"), (2000, 1500));
    assert_eq!(dims("1920x1080"), (1440, 1080));
    assert_eq!(dims("1920x"), (1920, 1440));
    assert_eq!(dims("x1080"), (1440, 1080));
    assert_eq!(dims("1600"), (1600, 1200));
    assert_eq!(dims("12.5%"), (500, 375));
}

#[test]
fn scaling_never_enlarges() {
    for s in ["8000x8000", "9000", "x5000", "100%"] {
        assert_eq!(Scale::parse(s).unwrap().apply(4000, 3000), (4000, 3000));
    }
}

#[test]
fn scaling_never_goes_below_one_pixel() {
    assert_eq!(Scale::parse("1%").unwrap().apply(10, 2000), (1, 20));
}

#[test]
fn bad_scales_are_rejected() {
    for bad in ["0%", "150%", "abc", "", "x", "0x0", "-3", "0"] {
        assert!(Scale::parse(bad).is_err(), "{bad:?} should not parse");
    }
}

#[test]
fn formats_come_from_extensions_and_names() {
    assert_eq!(Format::from_extension("PNG"), Some(Format::Png));
    assert_eq!(Format::from_extension("jpeg"), Some(Format::Jpg));
    assert_eq!(Format::from_extension("jpg"), Some(Format::Jpg));
    assert_eq!(Format::from_extension("heic"), Some(Format::Heic));
    assert_eq!(Format::from_extension("HEIF"), Some(Format::Heic));
    assert_eq!(Format::from_extension("gif"), None);
    assert_eq!(Format::Jpg.extension(), "jpg");
    assert_eq!(Format::Heic.extension(), "heic");
}

#[test]
fn formats_are_detected_from_content() {
    assert_eq!(
        Format::detect(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"),
        Some(Format::Png)
    );
    assert_eq!(
        Format::detect(b"\xff\xd8\xff\xe0\0\x10JFIF"),
        Some(Format::Jpg)
    );
    assert_eq!(
        Format::detect(b"\0\0\0\x18ftypheic\0\0\0\0mif1heic"),
        Some(Format::Heic)
    );
    assert_eq!(
        Format::detect(b"\0\0\0\x18ftypmif1\0\0\0\0mif1heic"),
        Some(Format::Heic)
    );
    assert_eq!(Format::detect(b"GIF89a"), None);
    assert_eq!(Format::detect(b""), None);
}

#[test]
fn few_colours_get_an_exact_palette() {
    // Red, blue and fully transparent: nothing may be lost.
    let mut rgba = Vec::new();
    for i in 0..300 {
        rgba.extend_from_slice(match i % 3 {
            0 => &[255, 0, 0, 255],
            1 => &[0, 0, 255, 255],
            _ => &[9, 9, 9, 0],
        });
    }
    let (palette, indices) = quant::quantize(&rgba, 30, 10, 256);
    assert_eq!(palette.len(), 3);
    assert_eq!(indices.len(), 300);
    for (i, &ix) in indices.iter().enumerate() {
        let c = palette[ix as usize];
        match i % 3 {
            0 => assert_eq!(c, [255, 0, 0, 255]),
            1 => assert_eq!(c, [0, 0, 255, 255]),
            _ => assert_eq!(c[3], 0),
        }
    }
}

#[test]
fn many_colours_are_reduced_to_the_requested_palette_size() {
    let mut rgba = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            rgba.extend_from_slice(&[(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8, 255]);
        }
    }
    let (palette, indices) = quant::quantize(&rgba, 64, 64, 16);
    assert!(
        palette.len() <= 16 && palette.len() >= 8,
        "{}",
        palette.len()
    );
    assert!(indices.iter().all(|&i| (i as usize) < palette.len()));
}

#[test]
fn transparent_pixels_stay_fully_transparent_after_quantizing() {
    let mut rgba = Vec::new();
    for y in 0..64u32 {
        for x in 0..64u32 {
            let a = if x < 8 { 0 } else { 255 };
            rgba.extend_from_slice(&[(x * 4) as u8, (y * 4) as u8, (x * y % 256) as u8, a]);
        }
    }
    let (palette, indices) = quant::quantize(&rgba, 64, 64, 32);
    for y in 0..64 {
        for x in 0..64 {
            let a = palette[indices[y * 64 + x] as usize][3];
            if x < 8 {
                assert_eq!(a, 0);
            } else {
                assert_eq!(a, 255, "opaque pixel became see-through at {x},{y}");
            }
        }
    }
}
