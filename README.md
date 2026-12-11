<p align="center"><img src="https://raw.githubusercontent.com/mklab-se/krymp/main/media/krymp-horizontal.png" width="600"></p>

<p align="center">
<a href="https://github.com/mklab-se/krymp/actions/workflows/ci.yml"><img src="https://github.com/mklab-se/krymp/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
<a href="https://crates.io/crates/krymp"><img src="https://img.shields.io/crates/v/krymp.svg" alt="crates.io"></a>
<a href="https://github.com/mklab-se/krymp/releases/latest"><img src="https://img.shields.io/github/v/release/mklab-se/krymp" alt="GitHub Release"></a>
<a href="https://github.com/mklab-se/homebrew-tap/blob/main/Formula/krymp.rb"><img src="https://img.shields.io/badge/dynamic/regex?url=https%3A%2F%2Fraw.githubusercontent.com%2Fmklab-se%2Fhomebrew-tap%2Fmain%2FFormula%2Fkrymp.rb&search=%5Cd%2B%5C.%5Cd%2B%5C.%5Cd%2B&label=homebrew&prefix=v&color=orange" alt="Homebrew"></a>
<a href="https://github.com/mklab-se/krymp/blob/main/LICENSE"><img src="https://img.shields.io/crates/l/krymp.svg" alt="License"></a>
</p>

<!-- "What's new" callout: keep it right after the badges and refresh it on every minor/major
     release (version and a one-line summary of the headline changes). Only link CHANGELOG.md. -->
<p align="center">
  <strong>krymp 0.1</strong> is here: convert between PNG, JPG and HEIC, scale images down, and
  shrink them to a size you choose, in a 1.7 MB binary.<br>
  <a href="CHANGELOG.md"><strong>What's new</strong></a>
</p>

# krymp

A very small, fast command-line tool that converts images between PNG, JPG and HEIC, scales them
down, and makes them smaller on disk. The name is Swedish: "krympa" means to shrink.

```sh
krymp photo.heic --to jpg          # convert
krymp photo.jpg --scale 50%        # lower the resolution
krymp photo.jpg --max-size 500k    # smaller file, same resolution
```

## Install

```sh
brew install mklab-se/tap/krymp
```

or

```sh
cargo install krymp
```

Prebuilt binaries for macOS, Linux and Windows, `cargo binstall` and shell completions are covered
in [INSTALL.md](INSTALL.md).

## Usage

Give krymp one or more images and say what you want. Your originals are never changed unless you
ask for it with `--in-place`.

### Convert

```sh
krymp photo.heic --to jpg        # writes photo.jpg next to the original
krymp scan.png --to heic         # writes scan.heic
krymp photo.heic -o cover.png    # the output name decides the format
```

### Scale down

```sh
krymp photo.jpg --scale 50%          # half the width and half the height
krymp photo.jpg --scale 1600         # longest side becomes 1600 pixels
krymp photo.jpg --scale 1920x1080    # fit inside 1920x1080, keeping the shape
krymp photo.jpg --scale 1920x        # 1920 wide
krymp photo.jpg --scale x1080        # 1080 high
```

krymp only scales down. A scale that would enlarge the image leaves it at its size.

### Shrink the file, keep the resolution

```sh
krymp photo.jpg                     # smaller with sensible defaults
krymp photo.jpg --max-size 500k     # the best quality that fits in 500 kB
krymp photo.jpg --quality 60        # pick the quality yourself (1 to 100)
krymp screenshot.png                # PNG: lossless, not one pixel changes
krymp screenshot.png -m 200k        # PNG: fewer colours, only as far as needed
```

With `--max-size`, krymp searches for the highest quality that fits. If the target cannot be met
without visibly damaging the picture, it stops, tells you the smallest size it could reach, and
suggests a `--scale` that will get you there. If a file cannot be made smaller at all, krymp says
so and leaves it alone.

### Combine, and work on many files

```sh
krymp *.heic --to jpg --scale 1600 --max-size 400k -o web/
krymp shots/*.png --in-place
```

Several files are processed at the same time, one per CPU core.

### Where the result goes

| You run | krymp writes |
| --- | --- |
| `krymp a.heic --to jpg` | `a.jpg` next to the original |
| `krymp a.jpg` (same format) | `a-krymp.jpg` next to the original |
| `krymp a.jpg -o b.jpg` | `b.jpg` |
| `krymp a.jpg b.jpg -o out/` | `out/a.jpg` and `out/b.jpg` |
| `krymp a.jpg --in-place` | `a.jpg`, replacing the original |

An existing file is not overwritten unless you add `--force`.

### All options

| Option | What it does |
| --- | --- |
| `-t`, `--to <FORMAT>` | Convert to `png`, `jpg` or `heic` |
| `-s`, `--scale <SCALE>` | Scale down: `50%`, `1600`, `1920x1080`, `1920x`, `x1080` |
| `-m`, `--max-size <SIZE>` | Largest allowed file, such as `500k` or `1.5MB` |
| `-q`, `--quality <1-100>` | Quality. Default: 80 for JPG and HEIC, lossless for PNG |
| `-o`, `--output <PATH>` | Output file, or folder when there are several inputs |
| `--in-place` | Replace the originals |
| `-f`, `--force` | Overwrite existing output files |
| `--background <COLOUR>` | Colour behind transparent areas in a JPG: `white` (default), `black`, `#1a2b3c` |
| `--quiet` | Print nothing but errors |
| `--no-color` | No colours in the output |

`krymp --help` shows the same with examples, and `krymp completion <shell>` prints a completion
script for bash, zsh, fish or PowerShell.

## It should still look the same

krymp changes the size of a picture, not its looks:

- **Transparency is kept.** A PNG with a transparent background stays transparent when it is scaled
  or shrunk, also as HEIC. Edges do not pick up dark fringes. JPG cannot be transparent, so there
  the see-through areas are laid over white, or the colour you give with `--background`.
- **Photos stay upright.** Phones store photos sideways with a note saying how to turn them. krymp
  turns the pixels, so the result looks right everywhere.
- **Colours stay true.** Colour profiles are carried over between PNG and JPG. HEIC photos in wide
  colour (Display P3) are converted to standard sRGB.
- **Resolution is only reduced when you ask.** Shrinking with `--max-size` or `--quality` never
  changes the pixel dimensions.
- **Other metadata is dropped.** Camera data, GPS position and the like are not copied to the
  result. That makes files smaller and safer to share.

## Formats

| Format | Read | Write | Notes |
| --- | --- | --- | --- |
| PNG | yes | yes | Lossless by default. With a size target or `--quality` below 100 it uses a palette of up to 256 colours, each with its own transparency. PNG files come out a little larger on Windows, where krymp uses a different compressor |
| JPG | yes | yes | Progressive, optimised |
| HEIC / HEIF | macOS | macOS | Uses the encoder and decoder built into macOS. On Linux and Windows krymp says HEIC is unavailable |

## Contributing

Issues and pull requests are welcome at [mklab-se/krymp](https://github.com/mklab-se/krymp/issues).
To build from source, see [INSTALL.md](INSTALL.md#from-source).

## License

[MIT](LICENSE) © Kristofer Liljeblad
