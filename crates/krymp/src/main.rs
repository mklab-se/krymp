//! krymp: convert, scale down and shrink images (PNG, JPG, HEIC).

use std::process::ExitCode;

use clap::{CommandFactory, Parser};

mod banner;
mod cli;
mod commands;

use cli::Cli;

fn main() -> ExitCode {
    // Handle dynamic shell completions (when invoked via COMPLETE=<shell> krymp)
    clap_complete::CompleteEnv::with_factory(Cli::command).complete();

    let cli = Cli::parse();
    if cli.no_color {
        colored::control::set_override(false);
    }
    cli.run()
}
