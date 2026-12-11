//! Edges, a comparison method AutoSplit doesn't have: it compares where the edges are and which
//! way they face, not how bright or what color they are.
//!
//! Both images go to gray and get a Gaussian blur (sigma 1.5, 9 taps), so an edge one pixel off
//! still overlaps. Then Sobel gives each pixel a gradient, and the similarity is the cosine of the
//! two gradient fields: `sum(g1 . g2) / sqrt(sum(|g1|^2) * sum(|g2|^2))`. Adding to a capture's
//! brightness or scaling its contrast leaves that unchanged, and a gamma curve only changes how
//! long the gradients are, not where they point. An edge missing from the capture still costs.
//!
//! The blur treats pixels outside the image, and pixels the mask hides, as missing: each blurred
//! pixel is the weighted average of the visible pixels under the kernel. A pixel is scored when it
//! isn't on the image's edge and its whole 3x3 neighborhood is visible. A split image without a
//! scored pixel or without any edge compares as 0, and so does a capture without any edge where
//! the split image's pixels are scored.

use std::ops::Range;
use std::sync::LazyLock;

use multiversion::multiversion;

use crate::compare::Mask;
use crate::image::BgraImage;
use crate::imgproc;

const SIGMA: f64 = 1.5;
const RADIUS: usize = 4;
const TAPS: usize = 2 * RADIUS + 1;
/// An image whose `sum(|g|^2)` is below this has no edges. A flat image's gradients are rounding
/// errors, and their direction is random, while a single pixel one gray level off already sums to
/// about 0.74.
const FLAT: f64 = 1e-3;

/// The blur's weights, which add up to 1.
static KERNEL: LazyLock<[f32; TAPS]> = LazyLock::new(|| {
    let weights: [f64; TAPS] = std::array::from_fn(|i| {
        let offset = i as f64 - RADIUS as f64;
        (-offset * offset / (2.0 * SIGMA * SIGMA)).exp()
    });
    let total: f64 = weights.iter().sum();
    weights.map(|weight| (weight / total) as f32)
});

/// The split image's part, made on its first Edges comparison.
#[derive(Clone, Debug)]
pub(crate) struct EdgesSource {
    /// `None` when no pixel is scored or the split image has no edges.
    scored: Option<Scored>,
}

#[derive(Clone, Debug)]
struct Scored {
    /// The smallest box that holds every scored pixel.
    rows: Range<usize>,
    columns: Range<usize>,
    /// For each pixel of the box grown by one on every side, which Sobel reads: 1 over how much of
    /// its blur's weight falls on visible pixels inside the image. It only depends on the mask, so
    /// the capture's blur uses it too.
    inverse_weight: Box<[f32]>,
    /// The split image's gradient across and down at each pixel of the box, 0 where it isn't scored.
    across: Box<[f32]>,
    down: Box<[f32]>,
    /// 1 where a pixel of the box is scored and 0 where it isn't. `None` when all of them are.
    flags: Option<Box<[f32]>>,
    /// The split image's `sum(|g|^2)`.
    energy: f64,
}

impl EdgesSource {
    pub(crate) fn new(source: &BgraImage, mask: Option<&Mask>) -> Self {
        let (width, height) = (source.width(), source.height());
        let mask = mask.map(Mask::bytes);
        let Some((rows, columns, flags)) = scored_box(width, height, mask) else {
            return Self { scored: None };
        };
        let mut scratch = EdgesScratch::default();
        let (area_rows, area_columns) = (rows.start - 1..rows.end + 1, columns.start - 1..columns.end + 1);
        let EdgesScratch { row, blurred_across, blurred, .. } = &mut scratch;
        blur(
            (width, height),
            (area_rows, area_columns),
            |y, span, out| match mask {
                Some(mask) => {
                    let visible = &mask[y * width + span.start..y * width + span.end];
                    out.iter_mut().zip(visible).for_each(|(out, &visible)| *out = (visible != 0) as u8 as f32);
                }
                None => out.fill(1.0),
            },
            None,
            (row, blurred_across, blurred),
        );
        let inverse_weight: Box<[f32]> =
            blurred.iter().map(|&weight| if weight > 0.0 { 1.0 / weight } else { 0.0 }).collect();

        blur_capture(source, mask, (&rows, &columns), &inverse_weight, &mut scratch);
        let len = columns.len();
        let (mut across, mut down) = (vec![0.0; rows.len() * len], vec![0.0; rows.len() * len]);
        for i in 0..rows.len() {
            let span = i * len..(i + 1) * len;
            gradient_row(&scratch.blurred, len + 2, i, &mut across[span.clone()], &mut down[span]);
        }
        if let Some(flags) = &flags {
            for ((across, down), &flag) in across.iter_mut().zip(&mut down).zip(flags.iter()) {
                *across *= flag;
                *down *= flag;
            }
        }
        let energy: f64 = across.iter().zip(&down).map(|(&x, &y)| x as f64 * x as f64 + y as f64 * y as f64).sum();
        // Without edges it compares as 0 with any capture, so frames skip the capture's blur
        if energy < FLAT {
            return Self { scored: None };
        }
        Self {
            scored: Some(Scored {
                rows,
                columns,
                inverse_weight,
                across: across.into(),
                down: down.into(),
                flags,
                energy,
            }),
        }
    }
}

/// The rows and columns of the box of scored pixels, and which of its pixels are scored when not
/// all of them are, see [`Scored`].
type ScoredBox = (Range<usize>, Range<usize>, Option<Box<[f32]>>);

/// The [`ScoredBox`], or `None` without a scored pixel.
fn scored_box(width: usize, height: usize, mask: Option<&[u8]>) -> Option<ScoredBox> {
    if width < 3 || height < 3 {
        return None;
    }
    let Some(mask) = mask else {
        return Some((1..height - 1, 1..width - 1, None));
    };
    // Where a pixel and its left and right neighbors are visible, then the same down a column
    let across: Vec<bool> = (0..width * height)
        .map(|i| {
            let x = i % width;
            x > 0 && x < width - 1 && mask[i - 1] != 0 && mask[i] != 0 && mask[i + 1] != 0
        })
        .collect();
    let scored = |x: usize, y: usize| {
        let i = y * width + x;
        across[i - width] && across[i] && across[i + width]
    };
    let (mut top, mut bottom, mut left, mut right) = (usize::MAX, 0, usize::MAX, 0);
    for y in 1..height - 1 {
        for x in 1..width - 1 {
            if scored(x, y) {
                (top, bottom) = (top.min(y), y + 1);
                (left, right) = (left.min(x), right.max(x + 1));
            }
        }
    }
    if top == usize::MAX {
        return None;
    }
    let flags: Box<[f32]> = (top..bottom)
        .flat_map(|y| (left..right).map(move |x| (x, y)))
        .map(|(x, y)| scored(x, y) as u8 as f32)
        .collect();
    let flags = flags.contains(&0.0).then_some(flags);
    Some((top..bottom, left..right, flags))
}

/// Working memory, kept between frames so Edges doesn't allocate.
#[derive(Default)]
pub(crate) struct EdgesScratch {
    /// One row of the capture in gray.
    gray: Vec<u8>,
    /// One row to blur across, with the kernel's radius more on each side.
    row: Vec<f32>,
    /// The rows blurred across, with the kernel's radius more above and below.
    blurred_across: Vec<f32>,
    /// The blur, for the box of scored pixels grown by one on every side.
    blurred: Vec<f32>,
    /// One row of the capture's gradient across and down.
    across: Vec<f32>,
    down: Vec<f32>,
}

/// Edges similarity of the split image and `capture`, which has its size. Between -1 and 1.
pub(crate) fn similarity(
    source: &EdgesSource,
    capture: &BgraImage,
    mask: Option<&Mask>,
    scratch: &mut EdgesScratch,
) -> f64 {
    let Some(scored) = &source.scored else {
        return 0.0;
    };
    let Scored { rows, columns, inverse_weight, across, down, flags, energy } = scored;
    blur_capture(capture, mask.map(Mask::bytes), (rows, columns), inverse_weight, scratch);
    let len = columns.len();
    let EdgesScratch { blurred, across: capture_across, down: capture_down, .. } = scratch;
    capture_across.resize(len, 0.0);
    capture_down.resize(len, 0.0);
    let (mut product, mut capture_energy) = (0.0, 0.0);
    for i in 0..rows.len() {
        gradient_row(blurred, len + 2, i, capture_across, capture_down);
        let span = i * len..(i + 1) * len;
        let (row_product, row_energy) = sums_row(
            [&across[span.clone()], &down[span.clone()]],
            [capture_across, capture_down],
            flags.as_ref().map(|flags| &flags[span]),
        );
        product += row_product as f64;
        capture_energy += row_energy as f64;
    }
    if capture_energy < FLAT {
        return 0.0;
    }
    product / (energy * capture_energy).sqrt()
}

/// Blurs `image` in gray, with hidden pixels missing, over the box `rows` x `columns` grown by
/// one on every side, into `scratch.blurred`.
fn blur_capture(
    image: &BgraImage,
    mask: Option<&[u8]>,
    (rows, columns): (&Range<usize>, &Range<usize>),
    inverse_weight: &[f32],
    scratch: &mut EdgesScratch,
) {
    let (width, height) = (image.width(), image.height());
    let EdgesScratch { gray, row, blurred_across, blurred, .. } = scratch;
    gray.resize(columns.len() + 2 + 2 * RADIUS, 0);
    let data = image.data();
    blur(
        (width, height),
        (rows.start - 1..rows.end + 1, columns.start - 1..columns.end + 1),
        |y, span, out| {
            let pixels = y * width + span.start..y * width + span.end;
            let gray = &mut gray[..span.len()];
            imgproc::bgra_to_gray(&data[pixels.start * 4..pixels.end * 4], gray);
            match mask {
                Some(mask) => {
                    for ((out, &value), &visible) in out.iter_mut().zip(&*gray).zip(&mask[pixels]) {
                        *out = if visible != 0 { value as f32 } else { 0.0 };
                    }
                }
                None => out.iter_mut().zip(&*gray).for_each(|(out, &value)| *out = value as f32),
            }
        },
        Some(inverse_weight),
        (row, blurred_across, blurred),
    );
}

/// Blurs the box `rows` x `columns` of an image of `width` x `height` into `out`, row by row,
/// times `inverse_weight` when given. `fill(y, span, out)` writes row `y`'s values for the columns
/// in `span`. Everything outside the image is 0.
fn blur(
    (width, height): (usize, usize),
    (rows, columns): (Range<usize>, Range<usize>),
    mut fill: impl FnMut(usize, Range<usize>, &mut [f32]),
    inverse_weight: Option<&[f32]>,
    (row, blurred_across, out): (&mut Vec<f32>, &mut Vec<f32>, &mut Vec<f32>),
) {
    let len = columns.len();
    let first = columns.start as isize - RADIUS as isize;
    let inside = first.max(0) as usize..(columns.end + RADIUS).min(width);
    let offset = (inside.start as isize - first) as usize;
    row.clear();
    row.resize(len + 2 * RADIUS, 0.0);
    blurred_across.clear();
    blurred_across.resize((rows.len() + 2 * RADIUS) * len, 0.0);
    let kernel = &*KERNEL;
    for (i, y) in (rows.start as isize - RADIUS as isize..rows.end as isize + RADIUS as isize).enumerate() {
        // Rows outside the image stay 0
        if y < 0 || y as usize >= height {
            continue;
        }
        fill(y as usize, inside.clone(), &mut row[offset..offset + inside.len()]);
        blur_across(kernel, row, &mut blurred_across[i * len..(i + 1) * len]);
    }
    out.clear();
    out.resize(rows.len() * len, 0.0);
    for i in 0..rows.len() {
        let weights = inverse_weight.map(|weights| &weights[i * len..(i + 1) * len]);
        blur_down(kernel, &blurred_across[i * len..(i + TAPS) * len], weights, &mut out[i * len..(i + 1) * len]);
    }
}

/// Compiled for AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn blur_across(kernel: &[f32; TAPS], row: &[f32], out: &mut [f32]) {
    let len = out.len();
    let row = &row[..len + TAPS - 1];
    for (x, out) in out.iter_mut().enumerate() {
        let mut sum = 0.0;
        for (k, &weight) in kernel.iter().enumerate() {
            sum += weight * row[x + k];
        }
        *out = sum;
    }
}

/// Blurs `TAPS` rows of `rows` down into `out`, times `inverse_weight` when given. Compiled for
/// AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn blur_down(kernel: &[f32; TAPS], rows: &[f32], inverse_weight: Option<&[f32]>, out: &mut [f32]) {
    let len = out.len();
    let rows: [&[f32]; TAPS] = std::array::from_fn(|k| &rows[k * len..(k + 1) * len]);
    for x in 0..len {
        let mut sum = 0.0;
        for k in 0..TAPS {
            sum += kernel[k] * rows[k][x];
        }
        out[x] = sum;
    }
    if let Some(weights) = inverse_weight {
        out.iter_mut().zip(&weights[..len]).for_each(|(out, &weight)| *out *= weight);
    }
}

/// Sobel's gradient across and down for row `i` of the scored box, from `blurred`, whose rows are
/// `stride` long and start one row and one column before the box. Compiled for AVX2 and SSE4.1
/// as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn gradient_row(blurred: &[f32], stride: usize, i: usize, across: &mut [f32], down: &mut [f32]) {
    let len = across.len();
    let [top, middle, bottom] = [i, i + 1, i + 2].map(|row| &blurred[row * stride..row * stride + len + 2]);
    let down = &mut down[..len];
    for x in 0..len {
        across[x] = (top[x + 2] + 2.0 * middle[x + 2] + bottom[x + 2]) - (top[x] + 2.0 * middle[x] + bottom[x]);
        down[x] = (bottom[x] + 2.0 * bottom[x + 1] + bottom[x + 2]) - (top[x] + 2.0 * top[x + 1] + top[x + 2]);
    }
}

/// A row's `sum(g1 . g2)` and the capture's `sum(|g2|^2)`, counting only scored pixels. The split
/// image's gradient is already 0 where a pixel isn't scored, so only the capture's sum needs
/// `flags`. Compiled for AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn sums_row(source: [&[f32]; 2], capture: [&[f32]; 2], flags: Option<&[f32]>) -> (f32, f32) {
    match flags {
        Some(flags) => sums_of::<true>(source, capture, flags),
        None => sums_of::<false>(source, capture, &[]),
    }
}

/// [`sums_row`], with `flags` used only when `FLAGGED`. Eight independent totals so LLVM
/// vectorizes the sums, added up in a fixed order so every instruction set rounds the same way.
#[inline(always)]
fn sums_of<const FLAGGED: bool>(
    [across, down]: [&[f32]; 2],
    [capture_across, capture_down]: [&[f32]; 2],
    flags: &[f32],
) -> (f32, f32) {
    const LANES: usize = 8;
    let len = across.len();
    let (down, capture_across, capture_down) = (&down[..len], &capture_across[..len], &capture_down[..len]);
    let flags = if FLAGGED { &flags[..len] } else { flags };
    let flag = |x: usize| if FLAGGED { flags[x] } else { 1.0 };
    let (mut products, mut energies) = ([0.0_f32; LANES], [0.0_f32; LANES]);
    let blocks = len / LANES * LANES;
    for start in (0..blocks).step_by(LANES) {
        for k in 0..LANES {
            let x = start + k;
            let (a, b) = (capture_across[x], capture_down[x]);
            products[k] += across[x] * a + down[x] * b;
            energies[k] += (a * a + b * b) * flag(x);
        }
    }
    let total = |lanes: [f32; LANES]| -> f32 {
        ((lanes[0] + lanes[1]) + (lanes[2] + lanes[3])) + ((lanes[4] + lanes[5]) + (lanes[6] + lanes[7]))
    };
    let (mut product, mut energy) = (total(products), total(energies));
    for x in blocks..len {
        let (a, b) = (capture_across[x], capture_down[x]);
        product += across[x] * a + down[x] * b;
        energy += (a * a + b * b) * flag(x);
    }
    (product, energy)
}
