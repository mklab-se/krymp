//! File sizes as people write and read them.

use crate::{Error, Result};

/// Parse a size such as `500k`, `1.5MB`, `800` or `1KiB` into bytes.
///
/// `k`, `m` and `g` are decimal (1000-based), the way Finder and most file
/// managers show sizes. The `KiB`/`MiB`/`GiB` forms are 1024-based.
pub fn parse_size(input: &str) -> Result<u64> {
    let bad = || Error::Invalid(format!("'{input}' is not a size (try 500k or 1.5MB)"));
    let s = input.trim().to_ascii_lowercase();
    let split = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    let (number, unit) = s.split_at(split);
    let value: f64 = number.parse().map_err(|_| bad())?;
    let factor: f64 = match unit.trim() {
        "" | "b" => 1.0,
        "k" | "kb" => 1e3,
        "m" | "mb" => 1e6,
        "g" | "gb" => 1e9,
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        _ => return Err(bad()),
    };
    let bytes = (value * factor).round();
    if !bytes.is_finite() || bytes < 1.0 {
        return Err(bad());
    }
    Ok(bytes as u64)
}

/// Format a byte count for people: `900 B`, `412 kB`, `3.2 MB`.
pub fn format_size(bytes: u64) -> String {
    const UNITS: [(&str, f64); 3] = [("GB", 1e9), ("MB", 1e6), ("kB", 1e3)];
    for (unit, size) in UNITS {
        let value = bytes as f64 / size;
        if value >= 1.0 {
            return if value < 10.0 && (value * 10.0).round() % 10.0 != 0.0 {
                format!("{value:.1} {unit}")
            } else {
                format!("{value:.0} {unit}")
            };
        }
    }
    format!("{bytes} B")
}
