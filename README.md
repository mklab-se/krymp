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
  <strong>krymp 0.0.1</strong> is here: the first release, which reserves the name. Image conversion,
  scaling and shrinking come next.<br>
  <a href="CHANGELOG.md"><strong>What's new</strong></a>
</p>

# krymp

A very small, fast command-line tool that converts images between formats, scales them down and
makes them smaller on disk. The name is Swedish: "krympa" means to shrink.

> **Status:** early. Version 0.0.1 reserves the name; the image features below are planned and not
> implemented yet.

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

The image commands are not released yet (see the status note above). Today krymp answers to:

```sh
krymp                   # banner and version
krymp --help            # all commands and flags
krymp completion zsh    # shell completions (bash, zsh, fish, powershell)
```

krymp checks crates.io for a newer version in the background; set `KRYMP_NO_UPDATE_CHECK` to turn
that off.

## Coming

- Convert to and from PNG, JPG and HEIF/HEIC
- Scale down: reduce the resolution of an image
- Shrink: make the file smaller on disk without changing its resolution, ideally towards a target
  such as `--max-size 500k`
- Keep the visual appearance as close to the original as possible when scaling or shrinking,
  including transparent backgrounds
- Stay a small, fast binary

## Contributing

Issues and pull requests are welcome at [mklab-se/krymp](https://github.com/mklab-se/krymp/issues).
To build from source, see [INSTALL.md](INSTALL.md#from-source).

## License

[MIT](LICENSE) © Kristofer Liljeblad
