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
    inverse_weight: InverseWeight,
    /// The split image's gradient across and down at each pixel of the box, 0 where it isn't scored.
    across: Box<[f32]>,
    down: Box<[f32]>,
    /// 1 where a pixel of the box is scored and 0 where it isn't. `None` when all of them are.
    flags: Option<Box<[u8]>>,
    /// The split image's `sum(|g|^2)`.
    energy: f64,
}

impl EdgesSource {
    pub(crate) fn new(source: &BgraImage, mask: Option<&Mask>) -> Self {
        let mask = mask.map(Mask::bytes);
        let Some((rows, columns, flags)) = scored_box(source.width(), source.height(), mask) else {
            return Self { scored: None };
        };
        let mut scratch = EdgesScratch::default();
        let inverse_weight = inverse_weights(source.width(), source.height(), mask, &rows, &columns, &mut scratch);
        let (across, down, energy) =
            source_gradients(source, mask, &rows, &columns, &inverse_weight, flags.as_deref(), &mut scratch);
        // Without edges it compares as 0 with any capture, so frames skip the capture's blur
        if energy < FLAT {
            return Self { scored: None };
        }
        Self { scored: Some(Scored { rows, columns, inverse_weight, across, down, flags, energy }) }
    }
}

/// For each pixel of the scored box grown by one on every side, which Sobel reads: 1 over how much
/// of its blur's weight falls on visible pixels inside the image. It only depends on the mask, so
/// the capture's blur uses it too. Away from the image's edge and the mask it's exactly 1, so each
/// row keeps a long run of ones apart and stores only its other values, and the blur skips
/// multiplying by the ones.
#[derive(Clone, Debug)]
struct InverseWeight {
    /// Row by row, the values outside the row's run of ones.
    values: Box<[f32]>,
    /// For each row, its run of ones and where its values start in `values`.
    rows: Box<[(Range<usize>, usize)]>,
}

impl InverseWeight {
    /// Row `j`'s run of ones and its values outside it, those before it first.
    fn row(&self, j: usize) -> (Range<usize>, &[f32]) {
        let (ones, start) = self.rows[j].clone();
        let end = self.rows.get(j + 1).map_or(self.values.len(), |&(_, next)| next);
        (ones, &self.values[start..end])
    }
}

/// A long run of exact ones in `values`: the longest run of whole blocks of them, which
/// vectorizes, grown by the ones on each side.
fn run_of_ones(values: &[f32]) -> Range<usize> {
    const BLOCK: usize = 8;
    let (mut longest, mut start) = (0..0, 0);
    for (i, block) in values.as_chunks::<BLOCK>().0.iter().enumerate() {
        if block.iter().any(|&value| value != 1.0) {
            start = i + 1;
        } else if i + 1 - start > longest.len() {
            longest = start..i + 1;
        }
    }
    if longest.is_empty() {
        return 0..0;
    }
    let (mut first, mut end) = (longest.start * BLOCK, longest.end * BLOCK);
    while first > 0 && values[first - 1] == 1.0 {
        first -= 1;
    }
    while end < values.len() && values[end] == 1.0 {
        end += 1;
    }
    first..end
}

/// The rows and columns of the box of scored pixels, and which of its pixels are scored when not
/// all of them are, see [`Scored`].
type ScoredBox = (Range<usize>, Range<usize>, Option<Box<[u8]>>);

/// The [`ScoredBox`], or `None` without a scored pixel. Compiled for AVX2 and SSE4.1 as well,
/// picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn scored_box(width: usize, height: usize, mask: Option<&[u8]>) -> Option<ScoredBox> {
    if width < 3 || height < 3 {
        return None;
    }
    let Some(mask) = mask else {
        return Some((1..height - 1, 1..width - 1, None));
    };
    let (mut columns, mut scored) = (vec![0_u8; width], vec![0_u8; width - 2]);
    let (mut top, mut bottom, mut left, mut right) = (usize::MAX, 0, usize::MAX, 0);
    for y in 1..height - 1 {
        scored_row(mask, width, y, &mut columns, &mut scored);
        // Whether there's one, which vectorizes, before looking for the first and the last
        if scored.iter().fold(0, |any, &scored| any | scored) != 0 {
            let first = scored.iter().position(|&scored| scored != 0).unwrap();
            let last = scored.iter().rposition(|&scored| scored != 0).unwrap();
            (top, bottom) = (top.min(y), y + 1);
            (left, right) = (left.min(first + 1), right.max(last + 2));
        }
    }
    if top == usize::MAX {
        return None;
    }
    let mut flags = Vec::with_capacity((bottom - top) * (right - left));
    for y in top..bottom {
        scored_row(mask, width, y, &mut columns, &mut scored);
        flags.extend_from_slice(&scored[left - 1..right - 1]);
    }
    let flags = flags.contains(&0).then(|| flags.into());
    Some((top..bottom, left..right, flags))
}

/// Writes row `y` of the image from column 1 to `width - 1` to `scored`: 1 where a pixel and its 8
/// neighbors are visible and 0 where they aren't. Checks down each column into `columns` first,
/// then across.
#[inline(always)]
fn scored_row(mask: &[u8], width: usize, y: usize, columns: &mut [u8], scored: &mut [u8]) {
    let [top, middle, bottom] = [y - 1, y, y + 1].map(|y| &mask[y * width..(y + 1) * width]);
    let columns = &mut columns[..width];
    for (x, column) in columns.iter_mut().enumerate() {
        *column = (top[x] != 0) as u8 & (middle[x] != 0) as u8 & (bottom[x] != 0) as u8;
    }
    for (x, scored) in scored[..width - 2].iter_mut().enumerate() {
        *scored = columns[x] & columns[x + 1] & columns[x + 2];
    }
}

/// The scored box's [`Scored::inverse_weight`]. Compiled for AVX2 and SSE4.1 as well, picked at
/// runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn inverse_weights(
    width: usize,
    height: usize,
    mask: Option<&[u8]>,
    rows: &Range<usize>,
    columns: &Range<usize>,
    scratch: &mut EdgesScratch,
) -> InverseWeight {
    let visibility = |y: usize, span: Range<usize>, out: &mut [f32]| match mask {
        Some(mask) => {
            let visible = &mask[y * width + span.start..y * width + span.end];
            out.iter_mut().zip(visible).for_each(|(out, &visible)| *out = (visible != 0) as u8 as f32);
        }
        None => out.fill(1.0),
    };
    let len = columns.len() + 2;
    let (mut row, mut values, mut runs) = (vec![0.0; len], Vec::new(), Vec::with_capacity(rows.len() + 2));
    blur(width, height, rows, columns, visibility, None, &mut scratch.blur, |_, [.., weights]| {
        for (inverse, &weight) in row.iter_mut().zip(weights) {
            *inverse = if weight > 0.0 { 1.0 / weight } else { 0.0 };
        }
        let ones = run_of_ones(&row);
        runs.push((ones.clone(), values.len()));
        values.extend_from_slice(&row[..ones.start]);
        values.extend_from_slice(&row[ones.end..]);
    });
    InverseWeight { values: values.into(), rows: runs.into() }
}

/// The split image's gradient across and down at each pixel of the scored box, 0 where `flags`
/// says it isn't scored, and its `sum(|g|^2)`, which adds in f64 in four lanes so every
/// instruction set rounds the same way. Compiled for AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn source_gradients(
    source: &BgraImage,
    mask: Option<&[u8]>,
    rows: &Range<usize>,
    columns: &Range<usize>,
    inverse_weight: &InverseWeight,
    flags: Option<&[u8]>,
    scratch: &mut EdgesScratch,
) -> (Box<[f32]>, Box<[f32]>, f64) {
    const LANES: usize = 4;
    let len = columns.len();
    let (mut across, mut down) = (Vec::with_capacity(rows.len() * len), Vec::with_capacity(rows.len() * len));
    let mut lanes = [0.0_f64; LANES];
    blur_image(source, mask, rows, columns, inverse_weight, scratch, |i, blurred| {
        let span = i * len..(i + 1) * len;
        across.resize(span.end, 0.0);
        down.resize(span.end, 0.0);
        let (across, down) = (&mut across[span.clone()], &mut down[span.clone()]);
        gradient_row(blurred, across, down);
        if let Some(flags) = flags {
            for ((across, down), &flag) in across.iter_mut().zip(&mut *down).zip(&flags[span]) {
                *across *= flag as f32;
                *down *= flag as f32;
            }
        }
        let square = |x: f32, y: f32| x as f64 * x as f64 + y as f64 * y as f64;
        let ((across_blocks, across_rest), (down_blocks, down_rest)) =
            (across.as_chunks::<LANES>(), down.as_chunks::<LANES>());
        for (x, y) in across_blocks.iter().zip(down_blocks) {
            lanes = std::array::from_fn(|k| lanes[k] + square(x[k], y[k]));
        }
        for ((lane, &x), &y) in lanes.iter_mut().zip(across_rest).zip(down_rest) {
            *lane += square(x, y);
        }
    });
    let energy = (lanes[0] + lanes[1]) + (lanes[2] + lanes[3]);
    (across.into(), down.into(), energy)
}

/// Working memory, kept between frames so Edges doesn't allocate.
#[derive(Default)]
pub(crate) struct EdgesScratch {
    blur: BlurBuffers,
    /// Each column's share of `sum(g1 . g2)` and of the capture's `sum(|g2|^2)`, see
    /// [`capture_sums`].
    products: Vec<f32>,
    energies: Vec<f32>,
}

/// Working memory for [`blur`].
#[derive(Default)]
struct BlurBuffers {
    /// One row to blur across, with the kernel's radius more on each side.
    row: Vec<f32>,
    /// The last `TAPS` rows blurred across, each in the slot of its row number modulo `TAPS`.
    across: Vec<f32>,
    /// The last three rows blurred both ways, each in the slot of its row number modulo 3.
    out: Vec<f32>,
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
    let (product, capture_energy) = capture_sums(scored, capture, mask.map(Mask::bytes), scratch);
    if capture_energy < FLAT {
        return 0.0;
    }
    product / (scored.energy * capture_energy).sqrt()
}

/// `sum(g1 . g2)` and the capture's `sum(|g2|^2)` over the scored pixels. Each column adds up in
/// f32 for 16 rows, which vectorizes across the row, and then goes into f64 totals in a fixed
/// order, so every instruction set rounds the same way. The blur, Sobel and the sums go row by
/// row, so nothing larger than a few rows is stored. Compiled for AVX2 and SSE4.1 as well, picked
/// at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn capture_sums(scored: &Scored, capture: &BgraImage, mask: Option<&[u8]>, scratch: &mut EdgesScratch) -> (f64, f64) {
    let Scored { rows, columns, inverse_weight, across, down, flags, .. } = scored;
    let len = columns.len();
    let (mut products, mut energies) = (std::mem::take(&mut scratch.products), std::mem::take(&mut scratch.energies));
    products.clear();
    products.resize(len, 0.0);
    energies.clear();
    energies.resize(len, 0.0);
    let (mut product, mut energy) = (0.0, 0.0);
    blur_image(capture, mask, rows, columns, inverse_weight, scratch, |i, blurred| {
        let span = i * len..(i + 1) * len;
        let source = [&across[span.clone()], &down[span.clone()]];
        match flags {
            Some(flags) => add_sums::<true>(blurred, source, &flags[span], &mut products, &mut energies),
            None => add_sums::<false>(blurred, source, &[], &mut products, &mut energies),
        }
        if i % 16 == 15 || i == rows.len() - 1 {
            product += flush(&mut products);
            energy += flush(&mut energies);
        }
    });
    let totals = (product, energy);
    (scratch.products, scratch.energies) = (products, energies);
    totals
}

/// The sum of `columns`, in f64 in eight lanes added up in a fixed order, which sets them to 0.
#[inline(always)]
fn flush(columns: &mut [f32]) -> f64 {
    const LANES: usize = 8;
    let (blocks, rest) = columns.as_chunks::<LANES>();
    let mut lanes =
        blocks.iter().fold([0.0_f64; LANES], |lanes, block| std::array::from_fn(|k| lanes[k] + block[k] as f64));
    for (lane, &value) in lanes.iter_mut().zip(rest) {
        *lane += value as f64;
    }
    columns.fill(0.0);
    ((lanes[0] + lanes[1]) + (lanes[2] + lanes[3])) + ((lanes[4] + lanes[5]) + (lanes[6] + lanes[7]))
}

/// Adds each column's `g1 . g2` and, where scored, `|g2|^2` for a row of the scored box to
/// `products` and `energies`, with the capture's gradient from the three `blurred` rows around it
/// and the split image's, `across` and `down`, which is already 0 where a pixel isn't scored.
#[inline(always)]
fn add_sums<const FLAGGED: bool>(
    blurred: [&[f32]; 3],
    [across, down]: [&[f32]; 2],
    flags: &[u8],
    products: &mut [f32],
    energies: &mut [f32],
) {
    let len = across.len();
    let blurred = blurred.map(|row| &row[..len + 2]);
    let (down, products, energies) = (&down[..len], &mut products[..len], &mut energies[..len]);
    let flags = if FLAGGED { &flags[..len] } else { &[] };
    for x in 0..len {
        let (a, b) = gradient(blurred, x);
        products[x] += across[x] * a + down[x] * b;
        energies[x] += (a * a + b * b) * if FLAGGED { flags[x] as f32 } else { 1.0 };
    }
}

/// Blurs `image` in gray, with hidden pixels missing, over the box `rows` x `columns` grown by
/// one on every side, and calls `sobel(i, rows)` with the three blurred rows around row `i` of
/// the box, top to bottom.
#[inline(always)]
fn blur_image(
    image: &BgraImage,
    mask: Option<&[u8]>,
    rows: &Range<usize>,
    columns: &Range<usize>,
    inverse_weight: &InverseWeight,
    scratch: &mut EdgesScratch,
    mut sobel: impl FnMut(usize, [&[f32]; 3]),
) {
    let (width, height) = (image.width(), image.height());
    let EdgesScratch { blur: buffers, .. } = scratch;
    let data = image.data();
    let fill = |y: usize, span: Range<usize>, out: &mut [f32]| {
        let pixels = y * width + span.start..y * width + span.end;
        let bgra = data[pixels.start * 4..pixels.end * 4].as_chunks::<4>().0;
        let out = &mut out[..bgra.len()];
        match mask {
            Some(mask) => {
                for ((out, pixel), &visible) in out.iter_mut().zip(bgra).zip(&mask[pixels]) {
                    let value = imgproc::gray_of(pixel) as f32;
                    *out = if visible != 0 { value } else { 0.0 };
                }
            }
            None => out.iter_mut().zip(bgra).for_each(|(out, pixel)| *out = imgproc::gray_of(pixel) as f32),
        }
    };
    blur(width, height, rows, columns, fill, Some(inverse_weight), buffers, |j, blurred| {
        if j >= 2 {
            sobel(j - 2, blurred);
        }
    });
}

/// Blurs an image of `width` x `height` over the box `rows` x `columns` grown by one on every
/// side, which Sobel reads, times `inverse_weight` when given, a row at a time so the rows stay
/// in cache. `fill(y, span, out)` writes row `y`'s values for the columns in `span`, and
/// everything outside the image is 0. After row `j` of the grown box, `blurred(j, rows)` gets
/// rows `j - 2`, `j - 1` and `j`, of which only those from row 0 on are filled.
#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn blur(
    width: usize,
    height: usize,
    rows: &Range<usize>,
    columns: &Range<usize>,
    mut fill: impl FnMut(usize, Range<usize>, &mut [f32]),
    inverse_weight: Option<&InverseWeight>,
    buffers: &mut BlurBuffers,
    mut blurred: impl FnMut(usize, [&[f32]; 3]),
) {
    let (rows, columns) = (rows.start - 1..rows.end + 1, columns.start - 1..columns.end + 1);
    let BlurBuffers { row, across, out } = buffers;
    let len = columns.len();
    let first = columns.start as isize - RADIUS as isize;
    let inside = first.max(0) as usize..(columns.end + RADIUS).min(width);
    let offset = (inside.start as isize - first) as usize;
    row.clear();
    row.resize(len + 2 * RADIUS, 0.0);
    across.clear();
    across.resize(TAPS * len, 0.0);
    out.clear();
    out.resize(3 * len, 0.0);
    let kernel = &*KERNEL;
    // Row `t` of the box grown by the kernel's radius more above and below goes across into slot
    // `t % TAPS`, and once `TAPS` rows are, they go down into row `t - 2 * RADIUS` of the grown
    // box. Each closure has one call site, so it's inlined and compiled for the caller's
    // instruction set, which a closure called from two places might not be.
    for t in 0..rows.len() + 2 * RADIUS {
        let slot = &mut across[t % TAPS * len..][..len];
        let y = rows.start as isize - RADIUS as isize + t as isize;
        if y < 0 || y as usize >= height {
            // Rows outside the image are 0
            slot.fill(0.0);
        } else {
            fill(y as usize, inside.clone(), &mut row[offset..offset + inside.len()]);
            blur_across(kernel, row, slot);
        }
        let Some(j) = t.checked_sub(2 * RADIUS) else {
            continue;
        };
        let taps: [&[f32]; TAPS] = std::array::from_fn(|k| &across[(j + k) % TAPS * len..][..len]);
        let weights = inverse_weight.map(|weights| weights.row(j));
        blur_down(kernel, taps, weights, &mut out[j % 3 * len..][..len]);
        let ring: [&[f32]; 3] = std::array::from_fn(|k| &out[(j + 1 + k) % 3 * len..][..len]);
        blurred(j, ring);
    }
}

/// The kernel applied to the `TAPS` values `value(0)` to `value(TAPS - 1)`. It's symmetric, so
/// each pair of values the same distance from the center is added before it's weighted, the
/// smallest weights first.
#[inline(always)]
fn weigh(kernel: &[f32; TAPS], value: impl Fn(usize) -> f32) -> f32 {
    let pair = |k: usize| kernel[k] * (value(k) + value(TAPS - 1 - k));
    (1..RADIUS).fold(pair(0), |sum, k| sum + pair(k)) + kernel[RADIUS] * value(RADIUS)
}

/// Blurs `row`, which has the kernel's radius more on each side, across into `out`.
#[inline(always)]
fn blur_across(kernel: &[f32; TAPS], row: &[f32], out: &mut [f32]) {
    let len = out.len();
    let row = &row[..len + TAPS - 1];
    for (x, out) in out.iter_mut().enumerate() {
        *out = weigh(kernel, |k| row[x + k]);
    }
}

/// Blurs the `TAPS` rows `rows` down into `out`, times `inverse_weight` when given, except where
/// that is 1.
#[inline(always)]
fn blur_down(
    kernel: &[f32; TAPS],
    rows: [&[f32]; TAPS],
    inverse_weight: Option<(Range<usize>, &[f32])>,
    out: &mut [f32],
) {
    let len = out.len();
    let rows = rows.map(|row| &row[..len]);
    for x in 0..len {
        out[x] = weigh(kernel, |k| rows[k][x]);
    }
    if let Some((ones, weights)) = inverse_weight {
        let (out, after) = out.split_at_mut(ones.end);
        let (weights, after_weights) = weights.split_at(ones.start);
        for (out, weights) in [(&mut out[..ones.start], weights), (after, after_weights)] {
            out.iter_mut().zip(weights).for_each(|(out, &weight)| *out *= weight);
        }
    }
}

/// Sobel's gradient across and down at column `x + 1` of `rows`, three blurred rows top to bottom.
#[inline(always)]
fn gradient([top, middle, bottom]: [&[f32]; 3], x: usize) -> (f32, f32) {
    let across = (top[x + 2] + 2.0 * middle[x + 2] + bottom[x + 2]) - (top[x] + 2.0 * middle[x] + bottom[x]);
    let down = (bottom[x] + 2.0 * bottom[x + 1] + bottom[x + 2]) - (top[x] + 2.0 * top[x + 1] + top[x + 2]);
    (across, down)
}

/// Sobel's gradient across and down for a row of the scored box, from the three blurred rows
/// around it, which are two longer than `across`.
#[inline(always)]
fn gradient_row(blurred: [&[f32]; 3], across: &mut [f32], down: &mut [f32]) {
    let len = across.len();
    let blurred = blurred.map(|row| &row[..len + 2]);
    let down = &mut down[..len];
    for x in 0..len {
        (across[x], down[x]) = gradient(blurred, x);
    }
}
