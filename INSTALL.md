# Installing krymp

## Homebrew (macOS / Linux)

```sh
brew install mklab-se/tap/krymp
```

Or add the tap once, then install:

```sh
brew tap mklab-se/tap
brew install krymp
```

Upgrade with `brew upgrade krymp`.

## Cargo (from crates.io)

```sh
cargo install krymp
```

Building from source needs a C compiler (Xcode Command Line Tools on macOS, `build-essential` or
similar on Linux, the Visual Studio Build Tools on Windows), because the PNG compressor is written
in C. If you'd rather skip the build tools entirely, use `cargo binstall` or Homebrew: both fetch a
pre-built binary.

With Visual Studio 2026 on Windows, `cargo install` currently fails inside the C library with
"C atomics require C11 or later". Until that library catches up, set
`CFLAGS=/D__STDC_NO_ATOMICS__` before installing, or use a pre-built binary.

HEIC works on macOS only, where krymp uses the system's own encoder and decoder. PNG and JPG work
everywhere.

## cargo-binstall (prebuilt binaries, no compilation)

```sh
cargo binstall krymp
```

## Prebuilt binaries (GitHub Releases)

Download the archive for your platform from the
[latest release](https://github.com/mklab-se/krymp/releases/latest), extract it, and put the
`krymp` binary somewhere on your `PATH`:

| Platform | Archive |
| --- | --- |
| Linux (x86-64) | `krymp-vX.Y.Z-x86_64-unknown-linux-gnu.tar.gz` |
| macOS (Apple Silicon) | `krymp-vX.Y.Z-aarch64-apple-darwin.tar.gz` |
| macOS (Intel) | `krymp-vX.Y.Z-x86_64-apple-darwin.tar.gz` |
| Windows (x86-64) | `krymp-vX.Y.Z-x86_64-pc-windows-msvc.zip` |

## Software bill of materials (SBOM)

Every release asset above has a matching CycloneDX 1.5 SBOM listing the exact crate versions
compiled into that platform's binary:

```
krymp-vX.Y.Z-<target>.cdx.json
```

The binaries are also built with [`cargo auditable`](https://github.com/rust-secure-code/cargo-auditable),
so the dependency list travels inside the executable itself. Check a downloaded binary against the
RustSec advisory database with:

```sh
cargo install cargo-audit --features=fix
cargo audit bin ./krymp
```

`syft` and `trivy` also understand this format.

## From source

```sh
git clone https://github.com/mklab-se/krymp
cd krymp
cargo install --path crates/krymp
```

## Shell completions

```sh
# Static script (write it where your shell loads completions)
krymp completion zsh > ~/.zfunc/_krymp

# Or dynamic completions (re-evaluated on each tab)
source <(COMPLETE=zsh krymp)
```
