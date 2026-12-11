# CLAUDE.md

Guidance for Claude Code (and other agents) working in this repository.

## What this is

`krymp` (Swedish "krympa", to shrink) is a very small, fast CLI that converts images between PNG,
JPG and HEIF/HEIC, scales them down in resolution, and reduces their size on disk by recompressing.
Binary size and speed are core goals (the release binary is about 1.7 MB), so weigh every new
dependency against them.

**Design requirement (from Kristofer, 2026-12-11):** when krymp changes size on disk and/or
resolution, the result must keep the visual appearance of the original as far as possible. That
includes transparent backgrounds: an alpha channel must survive scaling and shrinking, and a
conversion to a format without alpha (JPG) must be handled deliberately, never by silently
turning transparency black.

**Differences from the rusty-tmpl scaffold, on purpose:** no Ailloy `ai` command, no update
checker, no tokio/reqwest/serde/tracing, no config file. They would have multiplied the binary
size for a tool that needs none of them. Do not port them back in from the template unless a
feature really needs them. `-q` is `--quality` here (not `--quiet`, which has no short form), and
there is no `-v`.

## Template lineage

> **Note:** this section intentionally still points at the upstream template, not at this tool.

- **Upstream template:** https://github.com/mklab-se/rusty-tmpl
- **Likely local clone:** `../rusty-tmpl/` (sibling directory under the same parent)

This repository was scaffolded from that template, which carries the shared MKLab CLI conventions
(workspace layout, clap CLI, Ailloy `ai` command, update checker, CI/release pipeline, `/release`
skill). Use the lineage in both directions:

- **Pulling improvements in:** when the template gains a fix or new convention, compare against
  `../rusty-tmpl/` and port the relevant change here, adapting the `rusty-tmpl` name to this tool.
- **Pushing improvements back:** if you discover a fix or better pattern here that is *generic*
  (not specific to this tool's domain), consider contributing it upstream to `mklab-se/rusty-tmpl`
  so every future tool benefits. Generalize it (strip tool-specific names/logic) before doing so.

When working from the local clone, prefer reading `../rusty-tmpl/` directly to diff conventions; fall
back to the GitHub URL if the sibling directory isn't present.

## Architecture

A two-crate Cargo workspace:

- `crates/krymp-core/`: the image pipeline, no clap. Bytes in, bytes out; it never touches files.
  - `pipeline.rs`: `process(input, &Job) -> Outcome`, the one entry point. Decides between the
    lossless PNG fast path, the quality search for a size target (`fit_quality`, a binary search)
    and the PNG palette ladder, and returns the input untouched (`unchanged`) when it cannot be
    made smaller.
  - `codec.rs`: decode and encode per format. PNG/JPG decode through the `image` crate (EXIF
    orientation applied, ICC profile kept); JPG encode through `jpeg-encoder` (progressive,
    optimised Huffman tables, 4:2:0 below quality 90). PNG writing goes through one of two
    backends with the same three functions (`png_backend`): `oxipng` everywhere except Windows
    MSVC, and `png_pure.rs` there.
  - `png_pure.rs`: pure-Rust PNG writer on the `png` crate (layout reduction, bit packing, three
    filters tried in parallel). Its output is 7 to 14 percent larger than oxipng's. It exists
    because oxipng needs libdeflate (C), and libdeflate-sys 1.27 does not compile with the MSVC in
    Visual Studio 2026 (`cargo install krymp` failed on Kristofer's Windows machine, 2026-12-11).
    Once a libdeflate release fixes that and oxipng picks it up, Windows can go back to oxipng and
    this file can go. Until then, the `pure-png` feature of krymp-core selects this writer on any
    platform: run `cargo test --workspace --features krymp-core/pure-png` when touching PNG code.
  - `heic.rs`: HEIC through macOS ImageIO, by hand-written FFI (no binding crates). Other
    platforms return `Error::HeicUnsupported`. Every `unsafe` block carries a `SAFETY` comment.
  - `quant.rs`: RGBA palette quantizer (median cut, k-means, Floyd-Steinberg dithering) written
    for krymp because the good MIT-licensed crates have no alpha support and `imagequant` is GPL.
  - `picture.rs`: `Picture`, the decoded image (8-bit RGBA, straight alpha, optional ICC), with
    alpha-aware Lanczos resizing through `fast_image_resize`.
  - `scale.rs`, `units.rs`, `format.rs`, `error.rs`: `--scale` parsing and maths, file sizes,
    format detection, the error enum (its messages are shown to users as they are).
- `crates/krymp/`: the CLI binary.
  - `main.rs`: parses arguments, handles dynamic completions and `--no-color`, calls `Cli::run`.
  - `cli.rs`: clap-derive `Cli` (files and options at the top level, plus the `completion` and
    `version` subcommands). Without arguments it prints the help.
  - `commands/convert.rs`: reads each file, calls `krymp_core::process`, decides the output path,
    writes atomically, prints one line per file. Files run in parallel on scoped threads.
  - `commands/completion.rs`, `banner.rs`: shell completions and the block-letter banner.

Tests describe behaviour: `crates/krymp-core/tests/` for the pipeline and the small parts,
`crates/krymp/tests/cli.rs` runs the real binary on generated images. HEIC tests are
`#[cfg(target_os = "macos")]`. Write the test first.

## Adding an option or a format

- A new option: add the field to `Cli` in `cli.rs`, carry it into `Job` in `convert.rs` if the
  pipeline needs it, and add it to the options table in `README.md`.
- A new format: a variant in `Format` (extension, magic bytes), decode/encode in `codec.rs`, an
  arm in `pipeline.rs`, and a row in the README's format table.

## Conventions

- Edition 2024, MSRV 1.88 (`[workspace.package]`, inherited from the template).
- All deps are declared in the root `[workspace.dependencies]` and inherited with `.workspace = true`.
  Current majors: clap 4.6, colored 3, thiserror 2, image 0.25, jpeg-encoder 0.7,
  fast_image_resize 6, oxipng 10.
- The release profile is tuned for a small, fast binary: `opt-level = 3`, fat LTO, one codegen
  unit, `panic = "abort"`, stripped. Check the size of `target/release/krymp` after adding a
  dependency.
- Building from source needs a C compiler on macOS and Linux (oxipng's deflate library is C)
  and none on Windows. `cargo install krymp` must work on a stock machine on every platform:
  do not add a dependency that breaks that.
- CI gates: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`,
  `cargo test --workspace` (the tests run on Linux, macOS and Windows). CI runs the latest stable toolchain, so run the gates on an up-to-date
  local toolchain (new clippy lints otherwise surface only in CI).
- `README.md` opens with the logo, the badges and then a centred "What's new" callout
  (`<strong>tool X.Y</strong> is here: ...` plus a `What's new` link to `CHANGELOG.md`). Refresh the
  callout on every minor/major release.
- Releases go through the `/release` skill (`.claude/skills/release/`) → tag push → `release.yml`. The
  skill updates the toolchain and dependencies first, then watches the workflow. `release.yml` builds
  binaries with `cargo auditable` and attaches a per-target CycloneDX SBOM (`.cdx.json`) to the
  GitHub Release alongside the archives.

## Development

```sh
cargo run -- photo.jpg       # shrink a picture
cargo fmt --all              # format
cargo clippy --workspace --all-targets -- -D warnings   # lint (matches CI)
cargo test --workspace       # test
```

## Releasing (maintainers)

Releases are driven by the [`/release`](.claude/skills/release/SKILL.md) skill (run it in Claude
Code with `major`, `minor`, or `patch`). It updates the toolchain and dependencies, runs the CI
gates, bumps the version, updates the changelog, then commits, pushes, and tags `vX.Y.Z`. Pushing
the tag triggers `.github/workflows/release.yml`, which:

1. Re-runs the full CI suite
2. Builds [auditable](https://github.com/rust-secure-code/cargo-auditable) binaries for Linux, macOS
   (Intel + ARM), and Windows, with a CycloneDX SBOM per target
3. Creates a GitHub Release with the archives and SBOMs (see
   [INSTALL.md](INSTALL.md#software-bill-of-materials-sbom) for how to read them)
4. Publishes `krymp-core` then `krymp` to crates.io
5. Updates the Homebrew formula in [`mklab-se/homebrew-tap`](https://github.com/mklab-se/homebrew-tap)

### Required secrets

Configure these once on the GitHub repository (these are the same secrets used by the other MKLab tools):

| Secret | Where | Purpose | How to create |
| --- | --- | --- | --- |
| `CARGO_REGISTRY_TOKEN` | Environment **`crates-io`** | Publish to crates.io | [crates.io/settings/tokens](https://crates.io/settings/tokens) → new token with publish scope |
| `HOMEBREW_TAP_TOKEN` | Repository secret | Push the formula to the tap | A GitHub PAT with `repo` scope for `mklab-se/homebrew-tap` |

If `HOMEBREW_TAP_TOKEN` is missing, the release still succeeds; the Homebrew step just logs a warning.

## README is for users

`README.md` is written for people who find krymp and want to use it: what it does, how to install
it, how to use it. Maintainer material (releasing, secrets, architecture, dev commands) belongs in
this file, not in the README (Kristofer, 2026-12-11).

## Writing style

- **No em-dashes (U+2014), anywhere:** docs, CHANGELOG, code comments, doc comments, CLI help text,
  error messages, test strings, commit messages and PR descriptions. Use a comma where it works;
  otherwise a colon, parentheses, or a new sentence. If Rust code genuinely needs the character at
  runtime, write the escape `\u{2014}`, never the literal. CI enforces this (the "No em-dashes"
  step in `ci.yml`); check locally with `git grep -nIP '\x{2014}'`.

## Dependency Policy

We keep this tool's dependencies at their latest compatible versions, not just the versions that
happen to still compile. Staying current is the default, not something we get to eventually:
letting dependencies drift is how technical debt accumulates unnoticed until a security advisory or
a forced breaking upgrade makes it urgent. When a newer major is available and there's no concrete,
documented reason not to take it (see any `# Stays on ...` comments in `Cargo.toml` for the current
exceptions and why), take it during the next maintenance round rather than deferring it. This
applies to every tool scaffolded from the template; the cross-repo `maintaining-rust-tools`
skill drives it for the whole fleet (ailloy + cosq + deemer + honk + krymp + mdeck + pidge + rigg + skiss + stafett + rusty-tmpl).
