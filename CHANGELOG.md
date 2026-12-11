# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.1] - 2026-12-11

### Fixed

- `cargo install krymp` failed on Windows with Visual Studio 2026 ("C atomics require C11 or
  later"), because the C library behind the PNG compressor does not compile there. On Windows
  krymp now writes PNG with a pure-Rust compressor and needs no C compiler at all. PNG files come
  out 7 to 14 percent larger than on macOS and Linux, which keep the stronger compressor.

## [0.1.0] - 2026-12-11

### Added

- Convert images between PNG, JPG and HEIC with `--to`, or by naming the output file (`-o out.png`).
- Scale down with `--scale`: a percentage (`50%`), the longest side (`1600`), a box to fit inside
  (`1920x1080`), or one side (`1920x`, `x1080`). krymp never enlarges.
- Shrink a file without changing its resolution: sensible defaults when run with just a file,
  `--quality` to choose, and `--max-size 500k` to get the best quality that fits. When a target
  cannot be met without damaging the picture, krymp says how small it could get and suggests a
  scale that will fit.
- PNG shrinking is lossless by default and switches to a palette of up to 256 colours (each with
  its own transparency) only when a size target or `--quality` asks for it.
- The result keeps the look of the original: transparency survives scaling and shrinking, photos
  are turned upright from their EXIF orientation, and colour profiles are carried over. For JPG,
  transparent areas are laid over white or the colour given with `--background`.
- HEIC through the encoder and decoder built into macOS. On Linux and Windows krymp reports that
  HEIC is unavailable.
- Batches: several files at once, processed in parallel, into a folder with `-o`, or replacing
  the originals with `--in-place`. Existing files are only overwritten with `--force`.

### Changed

- `-q` now means `--quality`. `--quiet` has no short form, and `-v`/`--verbose` is gone.
- Running `krymp` without arguments prints the help.
- Building from source needs a C compiler on all platforms, and no longer needs NASM or CMake on
  Windows.

### Removed

- The `krymp ai` commands (Ailloy) and the background update checker. Neither was used by an
  image tool, and without them the binary is about 1.7 MB.

## [0.0.1] - 2026-12-11

### Added

- Initial release that reserves the `krymp` name on crates.io and Homebrew. It ships the plumbing
  only: the `krymp ai` commands (backed by Ailloy), shell completions, the `version` command and
  the background update checker (`KRYMP_NO_UPDATE_CHECK` turns it off). Image conversion, scaling
  and shrinking come in a later release.

[Unreleased]: https://github.com/mklab-se/krymp/compare/v0.1.1...HEAD
[0.1.1]: https://github.com/mklab-se/krymp/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/mklab-se/krymp/compare/v0.0.1...v0.1.0
[0.0.1]: https://github.com/mklab-se/krymp/releases/tag/v0.0.1
