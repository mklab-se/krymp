//! Reduce an RGBA image to a small palette, keeping it looking the same.
//!
//! This is what lets a PNG get much smaller without changing its resolution.
//! Alpha is part of every palette entry, so transparent backgrounds and soft
//! edges survive. The steps: count the colours, split them into boxes along
//! the direction of greatest spread (median cut), polish the box centres with
//! a few rounds of k-means, then map every pixel to its nearest entry while
//! spreading the rounding error to its neighbours (Floyd-Steinberg dithering).
//!
//! Colours are compared premultiplied by alpha, so the hidden colour of a
//! nearly see-through pixel counts for little, just as it does on screen.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// Rounds of k-means after the median cut.
const KMEANS_ROUNDS: usize = 3;
/// Share of the rounding error passed on to neighbouring pixels. A little
/// under 1 keeps dithering from turning into visible noise.
const DITHER_STRENGTH: f32 = 0.85;

/// A colour premultiplied by alpha: `[r*a, g*a, b*a, a]`, each 0 to 255.
type Point = [f32; 4];

/// Reduce `rgba` (straight alpha, `width * height * 4` bytes) to at most
/// `max_colors` colours. Returns the palette and one palette index per pixel.
///
/// An image that already has few enough colours comes back exact. Fully
/// transparent pixels always stay fully transparent, and fully opaque pixels
/// stay fully opaque.
pub fn quantize(
    rgba: &[u8],
    width: usize,
    height: usize,
    max_colors: usize,
) -> (Vec<[u8; 4]>, Vec<u8>) {
    let max_colors = max_colors.clamp(2, 256);
    debug_assert_eq!(rgba.len(), width * height * 4);
    if let Some(exact) = exact_palette(rgba, max_colors) {
        return exact;
    }

    let (points, weights, any_transparent) = histogram(rgba);
    let slots = max_colors - usize::from(any_transparent);
    let mut centres = median_cut(&points, &weights, slots);
    for _ in 0..KMEANS_ROUNDS {
        kmeans_round(&points, &weights, &mut centres);
    }

    let mut palette: Vec<[u8; 4]> = Vec::with_capacity(centres.len() + 1);
    if any_transparent {
        palette.push([0, 0, 0, 0]);
    }
    for c in &centres {
        let entry = unpremultiply(*c);
        if entry[3] != 0 && !palette.contains(&entry) {
            palette.push(entry);
        }
    }
    let indices = remap(rgba, width, height, &palette);
    (palette, indices)
}

/// The palette of an image that needs no reduction, or `None` if it has more
/// than `max_colors` distinct colours.
pub(crate) fn exact_palette(rgba: &[u8], max_colors: usize) -> Option<(Vec<[u8; 4]>, Vec<u8>)> {
    let mut seen: FastMap<u32, u8> = FastMap::default();
    let mut palette = Vec::new();
    let mut indices = Vec::with_capacity(rgba.len() / 4);
    for p in rgba.as_chunks::<4>().0.iter() {
        // All fully transparent pixels look the same, whatever colour hides in them.
        let colour = if p[3] == 0 {
            [0; 4]
        } else {
            [p[0], p[1], p[2], p[3]]
        };
        let key = u32::from_le_bytes(colour);
        let index = match seen.get(&key) {
            Some(&i) => i,
            None => {
                if palette.len() == max_colors {
                    return None;
                }
                let i = palette.len() as u8;
                palette.push(colour);
                seen.insert(key, i);
                i
            }
        };
        indices.push(index);
    }
    Some((palette, indices))
}

/// Group similar colours and return one weighted point per group, plus
/// whether the image has any fully transparent pixel.
fn histogram(rgba: &[u8]) -> (Vec<Point>, Vec<f32>, bool) {
    // Sums of straight RGBA and a pixel count, per group of near-identical colours.
    let mut groups: FastMap<u32, ([u64; 4], u64)> = FastMap::default();
    let mut any_transparent = false;
    for p in rgba.as_chunks::<4>().0.iter() {
        if p[3] == 0 {
            any_transparent = true;
            continue;
        }
        let key = u32::from_le_bytes([p[0] >> 2, p[1] >> 2, p[2] >> 2, p[3] >> 2]);
        let (sum, count) = groups.entry(key).or_default();
        for c in 0..4 {
            sum[c] += p[c] as u64;
        }
        *count += 1;
    }
    let mut points = Vec::with_capacity(groups.len());
    let mut weights = Vec::with_capacity(groups.len());
    for (sum, count) in groups.into_values() {
        let n = count as f32;
        points.push(premultiply([
            sum[0] as f32 / n,
            sum[1] as f32 / n,
            sum[2] as f32 / n,
            sum[3] as f32 / n,
        ]));
        weights.push(n);
    }
    (points, weights, any_transparent)
}

fn premultiply(c: [f32; 4]) -> Point {
    let a = c[3] / 255.0;
    [c[0] * a, c[1] * a, c[2] * a, c[3]]
}

fn unpremultiply(p: Point) -> [u8; 4] {
    // Rounding must not make a solid colour faintly see-through.
    let alpha = if p[3] >= 250.0 { 255.0 } else { p[3].round() };
    if alpha < 1.0 {
        return [0; 4];
    }
    let channel = |v: f32| (v * 255.0 / p[3].max(1.0)).round().clamp(0.0, 255.0) as u8;
    [channel(p[0]), channel(p[1]), channel(p[2]), alpha as u8]
}

/// Weighted mean and per-channel spread (sum of squared distances) of a box.
fn stats(points: &[Point], weights: &[f32], members: &[u32]) -> (Point, [f32; 4]) {
    let mut total = 0f64;
    let mut sum = [0f64; 4];
    for &m in members {
        let w = weights[m as usize] as f64;
        total += w;
        for c in 0..4 {
            sum[c] += points[m as usize][c] as f64 * w;
        }
    }
    let mean = sum.map(|s| (s / total.max(1.0)) as f32);
    let mut spread = [0f32; 4];
    for &m in members {
        let w = weights[m as usize];
        for c in 0..4 {
            let d = points[m as usize][c] - mean[c];
            spread[c] += d * d * w;
        }
    }
    (mean, spread)
}

/// Split the colours into at most `slots` boxes and return their centres.
fn median_cut(points: &[Point], weights: &[f32], slots: usize) -> Vec<Point> {
    struct Box {
        members: Vec<u32>,
        mean: Point,
        axis: usize,
        spread: f32,
    }
    let make = |members: Vec<u32>| {
        let (mean, spread) = stats(points, weights, &members);
        let axis = (0..4)
            .max_by(|&a, &b| spread[a].total_cmp(&spread[b]))
            .unwrap_or(0);
        Box {
            spread: if members.len() > 1 { spread[axis] } else { 0.0 },
            members,
            mean,
            axis,
        }
    };

    let mut boxes = vec![make((0..points.len() as u32).collect())];
    while boxes.len() < slots.max(1) {
        // Always split the box whose colours are spread the widest.
        let Some(widest) = (0..boxes.len())
            .filter(|&i| boxes[i].spread > 0.0)
            .max_by(|&a, &b| boxes[a].spread.total_cmp(&boxes[b].spread))
        else {
            break;
        };
        let Box {
            mut members, axis, ..
        } = boxes.swap_remove(widest);
        members.sort_unstable_by(|&a, &b| {
            points[a as usize][axis].total_cmp(&points[b as usize][axis])
        });
        // Cut where half of the pixels (not half of the colours) lie on each side.
        let half: f32 = members.iter().map(|&m| weights[m as usize]).sum::<f32>() / 2.0;
        let mut running = 0.0;
        let mut cut = 1;
        for (i, &m) in members.iter().enumerate() {
            running += weights[m as usize];
            if running >= half {
                cut = (i + 1).clamp(1, members.len() - 1);
                break;
            }
        }
        let upper = members.split_off(cut);
        boxes.push(make(members));
        boxes.push(make(upper));
    }
    boxes.into_iter().map(|b| b.mean).collect()
}

fn distance(a: &Point, b: &Point) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    d[0] * d[0] + d[1] * d[1] + d[2] * d[2] + d[3] * d[3]
}

fn nearest(p: &Point, candidates: &[Point]) -> usize {
    let mut best = (0, f32::INFINITY);
    for (i, c) in candidates.iter().enumerate() {
        let d = distance(p, c);
        if d < best.1 {
            best = (i, d);
        }
    }
    best.0
}

/// Move every centre to the weighted mean of the colours closest to it.
fn kmeans_round(points: &[Point], weights: &[f32], centres: &mut [Point]) {
    let mut sums = vec![[0f64; 4]; centres.len()];
    let mut totals = vec![0f64; centres.len()];
    for (p, &w) in points.iter().zip(weights) {
        let i = nearest(p, centres);
        totals[i] += w as f64;
        for c in 0..4 {
            sums[i][c] += p[c] as f64 * w as f64;
        }
    }
    for (i, centre) in centres.iter_mut().enumerate() {
        if totals[i] > 0.0 {
            *centre = sums[i].map(|s| (s / totals[i]) as f32);
        }
    }
}

/// Map every pixel to a palette entry, with Floyd-Steinberg dithering.
fn remap(rgba: &[u8], width: usize, height: usize, palette: &[[u8; 4]]) -> Vec<u8> {
    let entries: Vec<Point> = palette
        .iter()
        .map(|c| premultiply(c.map(|v| v as f32)))
        .collect();
    let transparent = palette.iter().position(|c| c[3] == 0);
    // Solid pixels may only become solid entries, so nothing turns see-through.
    let solid: Vec<usize> = (0..palette.len())
        .filter(|&i| palette[i][3] == 255)
        .collect();
    let solid_entries: Vec<Point> = solid.iter().map(|&i| entries[i]).collect();
    let visible: Vec<usize> = (0..palette.len()).filter(|&i| palette[i][3] != 0).collect();
    let visible_entries: Vec<Point> = visible.iter().map(|&i| entries[i]).collect();

    // Nearest-entry lookups repeat a lot: remember them per coarse colour.
    let mut cache: FastMap<u32, u8> = FastMap::default();
    let mut lookup = |p: &Point, opaque: bool| -> u8 {
        let q = |v: f32| (v.clamp(0.0, 255.0) as u32) >> 2;
        let key = q(p[0]) | q(p[1]) << 6 | q(p[2]) << 12 | q(p[3]) << 18 | (opaque as u32) << 24;
        *cache.entry(key).or_insert_with(|| {
            if opaque && !solid.is_empty() {
                solid[nearest(p, &solid_entries)] as u8
            } else if !visible.is_empty() {
                visible[nearest(p, &visible_entries)] as u8
            } else {
                0
            }
        })
    };

    let mut indices = Vec::with_capacity(width * height);
    // Error carried into the current row and the next, padded by one pixel on each side.
    let mut current = vec![[0f32; 4]; width + 2];
    let mut next = vec![[0f32; 4]; width + 2];
    for y in 0..height {
        for x in 0..width {
            let p = &rgba[(y * width + x) * 4..][..4];
            if p[3] == 0 {
                indices.push(transparent.unwrap_or(0) as u8);
                continue;
            }
            let opaque = p[3] == 255;
            let mut wanted = premultiply([p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32]);
            for c in 0..4 {
                wanted[c] += current[x + 1][c];
            }
            if opaque {
                wanted[3] = 255.0;
            }
            let index = lookup(&wanted, opaque);
            indices.push(index);
            let chosen = entries[index as usize];
            for c in 0..4 {
                let error = (wanted[c] - chosen[c]).clamp(-64.0, 64.0) * DITHER_STRENGTH;
                current[x + 2][c] += error * (7.0 / 16.0);
                next[x][c] += error * (3.0 / 16.0);
                next[x + 1][c] += error * (5.0 / 16.0);
                next[x + 2][c] += error * (1.0 / 16.0);
            }
        }
        std::mem::swap(&mut current, &mut next);
        next.iter_mut().for_each(|e| *e = [0.0; 4]);
    }
    indices
}

/// A hash map with a cheap multiplicative hash. The keys are packed colours,
/// which need mixing but no protection against hostile input.
type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<ColourHasher>>;

#[derive(Default)]
struct ColourHasher(u64);

impl Hasher for ColourHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 = (self.0 ^ b as u64).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn write_u32(&mut self, n: u32) {
        self.0 = (n as u64 ^ self.0).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 ^= self.0 >> 29;
    }
}
