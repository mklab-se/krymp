//! End-to-end tests: run the real `krymp` binary on real files.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tempfile::TempDir;

fn krymp(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_krymp"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("krymp should run")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A noisy picture, so that files have a realistic size.
fn picture(w: u32, h: u32) -> image::RgbImage {
    let mut seed = 0x9e37_79b9u32;
    image::RgbImage::from_fn(w, h, |x, y| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        let n = (seed % 50) as u8;
        image::Rgb([(x % 200) as u8 + n, (y % 200) as u8 + n, 90 + n])
    })
}

/// A directory holding `photo.jpg` (320x240) and `logo.png` (64x64, transparent corner).
fn fixtures() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let mut jpg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpg, 95)
        .encode_image(&picture(320, 240))
        .unwrap();
    std::fs::write(dir.path().join("photo.jpg"), jpg).unwrap();

    let logo = image::RgbaImage::from_fn(64, 64, |x, y| {
        if x < 16 && y < 16 {
            image::Rgba([0, 0, 0, 0])
        } else {
            image::Rgba([200, (x * 3) as u8, (y * 3) as u8, 255])
        }
    });
    logo.save(dir.path().join("logo.png")).unwrap();
    dir
}

fn dims(path: PathBuf) -> (u32, u32) {
    image::image_dimensions(path).unwrap()
}

#[test]
fn converting_writes_a_file_with_the_new_extension_next_to_the_original() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["logo.png", "--to", "jpg"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(dims(dir.path().join("logo.jpg")), (64, 64));
    assert!(dir.path().join("logo.png").exists(), "original must stay");
    assert!(stdout(&out).contains("logo.jpg"), "{}", stdout(&out));
}

#[test]
fn shrinking_in_the_same_format_writes_a_krymp_copy_and_leaves_the_original() {
    let dir = fixtures();
    let before = std::fs::read(dir.path().join("photo.jpg")).unwrap();
    let out = krymp(dir.path(), &["photo.jpg"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let after = std::fs::read(dir.path().join("photo-krymp.jpg")).unwrap();
    assert!(after.len() < before.len());
    assert_eq!(std::fs::read(dir.path().join("photo.jpg")).unwrap(), before);
}

#[test]
fn an_existing_output_is_not_overwritten_without_force() {
    let dir = fixtures();
    std::fs::write(dir.path().join("logo.jpg"), b"precious").unwrap();
    let out = krymp(dir.path(), &["logo.png", "--to", "jpg"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--force"), "{}", stderr(&out));
    assert_eq!(
        std::fs::read(dir.path().join("logo.jpg")).unwrap(),
        b"precious"
    );

    let out = krymp(dir.path(), &["logo.png", "--to", "jpg", "--force"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(dims(dir.path().join("logo.jpg")), (64, 64));
}

#[test]
fn scale_reduces_the_resolution() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["photo.jpg", "--scale", "50%"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(dims(dir.path().join("photo-krymp.jpg")), (160, 120));
}

#[test]
fn max_size_is_met_at_the_original_resolution() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["photo.jpg", "--max-size", "12k"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let result = dir.path().join("photo-krymp.jpg");
    assert!(std::fs::metadata(&result).unwrap().len() <= 12_000);
    assert_eq!(dims(result), (320, 240));
}

#[test]
fn an_impossible_max_size_fails_writes_nothing_and_suggests_scaling() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["photo.jpg", "--max-size", "300"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("--scale"), "{}", stderr(&out));
    assert!(!dir.path().join("photo-krymp.jpg").exists());
}

#[test]
fn output_file_name_decides_the_format() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["photo.jpg", "-o", "result.png"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let bytes = std::fs::read(dir.path().join("result.png")).unwrap();
    assert!(bytes.starts_with(b"\x89PNG"));
}

#[test]
fn several_files_go_into_an_output_directory() {
    let dir = fixtures();
    let out = krymp(
        dir.path(),
        &["photo.jpg", "logo.png", "--to", "png", "-o", "small"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.path().join("small/photo.png").exists());
    assert!(dir.path().join("small/logo.png").exists());
}

#[test]
fn in_place_replaces_the_original() {
    let dir = fixtures();
    let before = std::fs::metadata(dir.path().join("photo.jpg"))
        .unwrap()
        .len();
    let out = krymp(dir.path(), &["photo.jpg", "--in-place"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        std::fs::metadata(dir.path().join("photo.jpg"))
            .unwrap()
            .len()
            < before
    );
    assert!(!dir.path().join("photo-krymp.jpg").exists());
}

#[test]
fn in_place_conversion_removes_the_old_file() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["logo.png", "--to", "jpg", "--in-place"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(dir.path().join("logo.jpg").exists());
    assert!(!dir.path().join("logo.png").exists());
}

#[test]
fn background_colours_the_transparent_areas_of_a_jpg() {
    let dir = fixtures();
    let out = krymp(
        dir.path(),
        &[
            "logo.png",
            "--to",
            "jpg",
            "--background",
            "#00ff00",
            "-q",
            "95",
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let img = image::open(dir.path().join("logo.jpg"))
        .unwrap()
        .into_rgb8();
    let p = img.get_pixel(4, 4);
    assert!(p[0] < 40 && p[1] > 215 && p[2] < 40, "{p:?}");
}

#[test]
fn a_png_keeps_its_transparent_corner_when_scaled() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["logo.png", "--scale", "32"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let img = image::open(dir.path().join("logo-krymp.png"))
        .unwrap()
        .into_rgba8();
    assert_eq!(img.dimensions(), (32, 32));
    assert_eq!(img.get_pixel(1, 1)[3], 0);
    assert_eq!(img.get_pixel(20, 20)[3], 255);
}

#[test]
fn a_file_that_cannot_shrink_is_left_alone_and_said_so() {
    let dir = fixtures();
    assert!(
        krymp(dir.path(), &["photo.jpg", "-q", "40", "--in-place"])
            .status
            .success()
    );
    let before = std::fs::read(dir.path().join("photo.jpg")).unwrap();
    let out = krymp(dir.path(), &["photo.jpg"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("already"), "{}", stdout(&out));
    assert!(!dir.path().join("photo-krymp.jpg").exists());
    assert_eq!(std::fs::read(dir.path().join("photo.jpg")).unwrap(), before);
}

#[test]
fn one_bad_file_does_not_stop_the_others_but_fails_the_run() {
    let dir = fixtures();
    std::fs::write(dir.path().join("notes.png"), b"not an image").unwrap();
    let out = krymp(
        dir.path(),
        &["missing.jpg", "notes.png", "logo.png", "--to", "jpg"],
    );
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(
        err.contains("missing.jpg") && err.contains("notes.png"),
        "{err}"
    );
    assert!(dir.path().join("logo.jpg").exists());
}

#[test]
fn quiet_prints_nothing_on_success() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["logo.png", "--to", "jpg", "--quiet"]);
    assert!(out.status.success());
    assert_eq!(stdout(&out), "");
    assert_eq!(stderr(&out), "");
}

#[test]
fn bad_option_values_are_rejected_with_a_hint() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["logo.png", "--scale", "150%"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(
        stderr(&out).contains("only scales down"),
        "{}",
        stderr(&out)
    );
    let out = krymp(dir.path(), &["logo.png", "--to", "gif"]);
    assert_eq!(out.status.code(), Some(2));
    let out = krymp(dir.path(), &["logo.png", "--max-size", "big"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn without_arguments_it_shows_how_to_use_it() {
    let dir = fixtures();
    let out = krymp(dir.path(), &[]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("Usage:"), "{}", stdout(&out));
}

#[test]
fn completion_and_version_still_work() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["completion", "zsh"]);
    assert!(out.status.success());
    assert!(stdout(&out).contains("krymp"));
    let out = krymp(dir.path(), &["version"]);
    assert!(stdout(&out).contains(env!("CARGO_PKG_VERSION")));
}

#[cfg(target_os = "macos")]
#[test]
fn heic_round_trip_on_macos() {
    let dir = fixtures();
    let out = krymp(dir.path(), &["photo.jpg", "--to", "heic"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let out = krymp(dir.path(), &["photo.heic", "-o", "back.png"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(dims(dir.path().join("back.png")), (320, 240));
}
