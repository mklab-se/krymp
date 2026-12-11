//! CLI argument definitions using clap.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use krymp_core::{Format, Scale};

const EXAMPLES: &str = "\
Examples:
  krymp photo.heic --to jpg             Convert; writes photo.jpg
  krymp photo.jpg                       Shrink; writes photo-krymp.jpg
  krymp photo.jpg --max-size 500k       Shrink to at most 500 kB, same resolution
  krymp photo.png --scale 50%           Half the width and height
  krymp *.heic --to jpg -s 1600 -o out  Convert a batch into the folder out/
  krymp shot.png --in-place             Replace the original with the smaller file

Scale: 50% (of each side), 1600 (longest side), 1920x1080 (fit inside),
1920x (width), x1080 (height). krymp never enlarges.

By default krymp keeps the picture looking the same: transparency survives,
photos are turned the way the camera meant, and colour profiles travel along.";

/// Convert, scale down and shrink images (PNG, JPG, HEIC).
#[derive(Parser)]
#[command(name = "krymp")]
#[command(author, version, about)]
#[command(
    long_about = "Convert, scale down and shrink images (PNG, JPG, HEIC).\n\n\
    Give krymp one or more images. Without options it makes each one smaller on \
    disk at the same resolution. Originals are never touched unless you pass \
    --in-place."
)]
#[command(after_help = EXAMPLES)]
#[command(args_conflicts_with_subcommands = true)]
#[command(propagate_version = true)]
pub struct Cli {
    /// Images to process
    #[arg(value_name = "FILE")]
    pub files: Vec<PathBuf>,

    /// Convert to this format: png, jpg or heic (default: keep the format)
    #[arg(short, long, value_name = "FORMAT", value_parser = parse_format)]
    pub to: Option<Format>,

    /// Scale down: 50%, 1600 (longest side), 1920x1080, 1920x or x1080
    #[arg(short, long, value_name = "SCALE", value_parser = Scale::parse)]
    pub scale: Option<Scale>,

    /// Make the file at most this big, e.g. 500k or 1.5MB, keeping the resolution
    #[arg(short, long, value_name = "SIZE", value_parser = krymp_core::parse_size)]
    pub max_size: Option<u64>,

    /// Quality from 1 to 100 (default: 80 for jpg and heic, lossless for png)
    #[arg(short, long, value_name = "1-100", value_parser = clap::value_parser!(u8).range(1..=100))]
    pub quality: Option<u8>,

    /// Write to this file, or into this folder
    #[arg(short, long, value_name = "PATH")]
    pub output: Option<PathBuf>,

    /// Replace the original files instead of writing new ones
    #[arg(long, conflicts_with = "output")]
    pub in_place: bool,

    /// Overwrite output files that already exist
    #[arg(short, long)]
    pub force: bool,

    /// Colour behind transparent areas when writing jpg: white, black or a hex colour like #1a2b3c
    #[arg(long, value_name = "COLOUR", default_value = "white", value_parser = parse_colour)]
    pub background: [u8; 3],

    /// Print nothing but errors
    #[arg(long, global = true)]
    pub quiet: bool,

    /// Disable colored output
    #[arg(long, global = true)]
    pub no_color: bool,

    #[command(subcommand)]
    pub command: Option<Commands>,
}

#[derive(clap::Subcommand)]
pub enum Commands {
    /// Generate shell completions
    Completion {
        /// Shell to generate completions for
        #[arg(value_enum)]
        shell: Shell,
    },

    /// Show version information
    Version,
}

/// Shells supported by `krymp completion`.
#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Shell {
    Bash,
    Zsh,
    Fish,
    Powershell,
}

fn parse_format(s: &str) -> Result<Format, String> {
    Format::from_extension(s.trim_start_matches('.'))
        .ok_or_else(|| format!("'{s}' is not a format krymp writes (png, jpg or heic)"))
}

fn parse_colour(s: &str) -> Result<[u8; 3], String> {
    let bad = || format!("'{s}' is not a colour (try white, black or #1a2b3c)");
    let hex = match s.to_ascii_lowercase().as_str() {
        "white" => return Ok([255; 3]),
        "black" => return Ok([0; 3]),
        other => other.trim_start_matches('#').to_owned(),
    };
    if !hex.is_ascii() {
        return Err(bad());
    }
    let digits = |i: usize, len: usize| u8::from_str_radix(&hex[i..i + len], 16).map_err(|_| bad());
    match hex.len() {
        6 => Ok([digits(0, 2)?, digits(2, 2)?, digits(4, 2)?]),
        // Short form: #abc means #aabbcc.
        3 => Ok([digits(0, 1)? * 17, digits(1, 1)? * 17, digits(2, 1)? * 17]),
        _ => Err(bad()),
    }
}

impl Cli {
    /// Dispatch to the selected subcommand, or process the given files.
    pub fn run(self) -> ExitCode {
        match self.command {
            Some(Commands::Completion { shell }) => {
                crate::commands::completion::generate_completions(shell);
                ExitCode::SUCCESS
            }
            Some(Commands::Version) => {
                crate::banner::print_banner_with_version();
                ExitCode::SUCCESS
            }
            None if self.files.is_empty() => {
                // Nothing to do: show how krymp is used.
                let _ = Cli::command().print_help();
                ExitCode::SUCCESS
            }
            None => crate::commands::convert::run(&self),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_parse_from_names_and_hex() {
        assert_eq!(parse_colour("white"), Ok([255, 255, 255]));
        assert_eq!(parse_colour("Black"), Ok([0, 0, 0]));
        assert_eq!(parse_colour("#1a2b3c"), Ok([0x1a, 0x2b, 0x3c]));
        assert_eq!(parse_colour("00FF00"), Ok([0, 255, 0]));
        assert_eq!(parse_colour("#f80"), Ok([255, 136, 0]));
    }

    #[test]
    fn bad_colours_are_rejected() {
        for bad in ["", "red", "#12", "#12345", "#gggggg", "#12345\u{e9}"] {
            assert!(parse_colour(bad).is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn formats_parse_with_or_without_a_dot() {
        assert_eq!(parse_format("jpg"), Ok(Format::Jpg));
        assert_eq!(parse_format(".HEIC"), Ok(Format::Heic));
        assert!(parse_format("gif").is_err());
    }

    #[test]
    fn the_cli_definition_is_consistent() {
        Cli::command().debug_assert();
    }
}
