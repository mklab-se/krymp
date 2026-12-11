//! The main job: read each file, run it through the pipeline, write the result.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Context, Result, bail};
use colored::Colorize;
use krymp_core::{Format, Job, Outcome, format_size};

use crate::cli::Cli;

/// Process every file given on the command line. Files are independent: one
/// that fails is reported and the rest still run.
pub fn run(cli: &Cli) -> ExitCode {
    // With several inputs, or a path that is or looks like a folder, --output
    // names a folder. Otherwise it names the output file.
    let output_is_dir = cli.output.as_deref().is_some_and(|o| {
        cli.files.len() > 1 || o.is_dir() || o.as_os_str().to_string_lossy().ends_with(['/', '\\'])
    });
    // `-o result.png` says which format is wanted, unless --to says otherwise.
    let format_from_output = match &cli.output {
        Some(o) if !output_is_dir => o
            .extension()
            .and_then(|e| Format::from_extension(&e.to_string_lossy())),
        _ => None,
    };
    let job = Job {
        to: cli.to.or(format_from_output),
        scale: cli.scale,
        quality: cli.quality,
        max_size: cli.max_size,
        background: cli.background,
    };

    let failed = AtomicBool::new(false);
    let next = AtomicUsize::new(0);
    // Output paths already promised to a file in this run, so that two inputs
    // (say a.png and a.jpg) never write to the same place.
    let claimed: Mutex<HashSet<PathBuf>> = Mutex::new(HashSet::new());
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(cli.files.len());

    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                while let Some(file) = cli.files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    match one(cli, &job, file, output_is_dir, &claimed) {
                        Ok(line) if cli.quiet => drop(line),
                        Ok(line) => println!("{line}"),
                        Err(error) => {
                            failed.store(true, Ordering::Relaxed);
                            eprintln!("{} {}: {error:#}", "krymp:".red().bold(), file.display());
                        }
                    }
                }
            });
        }
    });

    if failed.load(Ordering::Relaxed) {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Process one file and return the line to print about it.
fn one(
    cli: &Cli,
    job: &Job,
    input: &Path,
    output_is_dir: bool,
    claimed: &Mutex<HashSet<PathBuf>>,
) -> Result<String> {
    let data = std::fs::read(input).context("cannot read the file")?;
    let outcome = krymp_core::process(&data, job)?;
    let target = output_path(cli, input, &outcome, output_is_dir);

    // Nothing gained: leave the disk alone, unless the user named an output,
    // in which case they expect that file to exist afterwards.
    if outcome.unchanged && cli.output.is_none() {
        return Ok(format!(
            "{}  {}",
            input.display(),
            "already as small as it gets, left as it is".dimmed()
        ));
    }

    let replaces_input = same_file(&target, input);
    if !claimed.lock().unwrap().insert(target.clone()) {
        bail!(
            "{} is also the output of another file in this run",
            target.display()
        );
    }
    if target.exists() && !cli.force && !(cli.in_place && replaces_input) {
        bail!(
            "{} already exists (use --force to overwrite it)",
            target.display()
        );
    }
    if replaces_input && !cli.in_place {
        bail!("the output would overwrite the original (use --in-place if that is what you want)");
    }
    if let Some(parent) = target.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    write_atomically(&target, &outcome.bytes)
        .with_context(|| format!("cannot write {}", target.display()))?;
    if cli.in_place && !replaces_input {
        // The picture now lives under its new extension.
        std::fs::remove_file(input).context("cannot remove the original")?;
    }
    Ok(report(input, &target, data.len() as u64, &outcome))
}

/// Where the result of `input` goes.
fn output_path(cli: &Cli, input: &Path, outcome: &Outcome, output_is_dir: bool) -> PathBuf {
    let converted = outcome.format != outcome.src_format;
    // Keep the original extension (and its spelling, like .JPEG) unless the format changes.
    let extension: OsString = match input.extension() {
        Some(ext) if !converted => ext.to_owned(),
        _ => outcome.format.extension().into(),
    };
    let stem = input.file_stem().unwrap_or(input.as_os_str());
    let named = |suffix: &str| {
        let mut name = stem.to_owned();
        name.push(suffix);
        name.push(".");
        name.push(&extension);
        name
    };

    if let Some(output) = &cli.output {
        return if output_is_dir {
            output.join(named(""))
        } else {
            output.clone()
        };
    }
    if cli.in_place || converted {
        return input.with_file_name(named(""));
    }
    // Same format, next to the original: the name has to differ.
    input.with_file_name(named("-krymp"))
}

/// Whether two paths point at the same existing file.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Write through a temporary file and a rename, so that a crash or a full
/// disk never leaves a half-written image under the final name.
fn write_atomically(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut name = OsString::from(".");
    name.push(target.file_name().unwrap_or_default());
    name.push(format!(".krymp-{}", std::process::id()));
    let temporary = target.with_file_name(name);
    let result =
        std::fs::write(&temporary, bytes).and_then(|()| std::fs::rename(&temporary, target));
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// One line about what happened to a file.
fn report(input: &Path, target: &Path, before: u64, outcome: &Outcome) -> String {
    let after = outcome.bytes.len() as u64;
    let name = |p: &Path| {
        p.file_name()
            .unwrap_or(p.as_os_str())
            .to_string_lossy()
            .into_owned()
    };
    let dims = |d: (u32, u32)| format!("{}x{}", d.0, d.1);

    let mut line = if same_file(input, target) || outcome.unchanged && input == target {
        format!("{}", name(target).bold())
    } else {
        format!("{} -> {}", name(input), target.display().to_string().bold())
    };
    line.push_str("  ");
    if outcome.dims == outcome.src_dims {
        line.push_str(&dims(outcome.dims));
    } else {
        line.push_str(&format!(
            "{} -> {}",
            dims(outcome.src_dims),
            dims(outcome.dims)
        ));
    }
    line.push_str(&format!(
        "  {} -> {}",
        format_size(before),
        format_size(after)
    ));
    if before > 0 && after != before {
        let change = (after as f64 - before as f64) / before as f64 * 100.0;
        let text = format!(" ({change:+.0}%)");
        line.push_str(&if after < before {
            text.green().to_string()
        } else {
            text.yellow().to_string()
        });
    }
    line.push_str(&format!("  {}", outcome.detail.dimmed()));
    line
}
