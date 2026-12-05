//! Structural similarity (SSIM), a comparison method AutoSplit doesn't have.
//!
//! Grayscale, with a 7x7 window that slides one pixel at a time over the whole image. Each
//! window gets its own score from the mean, variance and covariance of its pixels, all weighted
//! equally, and the similarity is the mean of those scores. Only windows that fit inside the
//! image count, and variances divide by the pixel count, not one less. That's what
//! `skimage.metrics.structural_similarity(win_size=7, data_range=255, gaussian_weights=False,
//! use_sample_covariance=False)` computes.
//!
//! With a mask, a window only uses its visible pixels, and only windows whose center is visible
//! count. An image smaller than a window, or with no visible window center, is one window.

use std::ops::Range;

use multiversion::multiversion;

use crate::compare::Mask;
use crate::image::BgraImage;
use crate::imgproc;

const WINDOW: usize = 7;
const RADIUS: usize = WINDOW / 2;
/// `(0.01 * 255)^2` and `(0.03 * 255)^2`, the usual constants that keep flat windows stable.
const C1: f64 = 6.5025;
const C2: f64 = 58.5225;

/// The split image's part, made on its first SSIM comparison.
#[derive(Clone, Debug)]
pub(crate) struct SsimSource {
    /// The split image in gray, 0 where the mask hides it.
    gray: Box<[u8]>,
    /// `None` when the image is one window.
    windows: Option<SourceWindows>,
}

/// The split image's side of each window in the window box, row by row. It never changes, so
/// a frame only sums the capture's side.
#[derive(Clone, Debug)]
struct SourceWindows {
    /// Rows and columns of the top-left corners of the windows with a visible center.
    rows: Range<usize>,
    columns: Range<usize>,
    /// The sum of the visible pixels, at most 49 * 255.
    sum: Box<[u16]>,
    /// `n * Sxx - Sx^2`, `n^2` times the variance, at most 49^2 * 127.5^2.
    spread: Box<[i32]>,
    /// How many of its pixels are visible, at most 49.
    visible: Box<[u8]>,
    /// How many windows have a visible center and so count toward the mean.
    scored: usize,
    /// For each row, whether all its windows' pixels are visible, which every window of an
    /// image without a mask is.
    full: Box<[bool]>,
}

impl SsimSource {
    pub(crate) fn new(source: &BgraImage, mask: Option<&Mask>) -> Self {
        let mut gray = vec![0; source.width() * source.height()].into_boxed_slice();
        imgproc::bgra_to_gray(source.data(), &mut gray);
        if let Some(mask) = mask {
            gray.iter_mut().zip(mask.bytes()).for_each(|(pixel, visible)| *pixel &= visible);
        }
        let windows = window_box(source.width(), source.height(), mask)
            .map(|(rows, columns)| SourceWindows::new(&gray, source.width(), mask, rows, columns));
        Self { gray, windows }
    }
}

impl SourceWindows {
    fn new(gray: &[u8], width: usize, mask: Option<&Mask>, rows: Range<usize>, columns: Range<usize>) -> Self {
        let is_visible = |i: usize| mask.is_none_or(|mask| mask.bytes()[i] != 0);
        let (sum, spread, visible) = source_sums(gray, width, mask.map(Mask::bytes), &rows, &columns);
        let scored = rows
            .clone()
            .flat_map(|y| columns.clone().map(move |x| (y + RADIUS) * width + x + RADIUS))
            .filter(|&center| is_visible(center))
            .count();
        let full =
            visible.chunks(columns.len()).map(|row| row.iter().all(|&n| n as usize == WINDOW * WINDOW)).collect();
        Self { sum, spread, visible, full, scored, rows, columns }
    }
}

/// Each window's sum of the split image's pixels, its spread and its visible pixel count, see
/// [`SourceWindows`].
type WindowSums = (Box<[u16]>, Box<[i32]>, Box<[u8]>);

/// The [`WindowSums`] of the windows with corners in `rows` x `columns`, row by row. Keeps sums
/// down each column like a frame does, then sums across. Compiled for AVX2 and SSE4.1 as well,
/// picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn source_sums(
    gray: &[u8],
    width: usize,
    mask: Option<&[u8]>,
    rows: &Range<usize>,
    columns: &Range<usize>,
) -> WindowSums {
    let (left, right) = (columns.start, columns.end + WINDOW - 1);
    let len = right - left;
    let mut sums = [vec![0_i32; len], vec![0_i32; len], vec![0_i32; len]];
    let add = |[cx, cxx, cn]: &mut [Vec<i32>; 3], y: usize, sign: i32| {
        let span = y * width + left..y * width + right;
        let pixels = &gray[span.clone()];
        match mask {
            Some(mask) => {
                let mask = &mask[span];
                for i in 0..len {
                    let pixel = pixels[i] as i32;
                    cx[i] += sign * pixel;
                    cxx[i] += sign * pixel * pixel;
                    cn[i] += sign * (mask[i] != 0) as i32;
                }
            }
            None => {
                for i in 0..len {
                    let pixel = pixels[i] as i32;
                    cx[i] += sign * pixel;
                    cxx[i] += sign * pixel * pixel;
                    cn[i] += sign;
                }
            }
        }
    };
    for y in rows.start..rows.start + WINDOW - 1 {
        add(&mut sums, y, 1);
    }
    let (row_len, windows) = (columns.len(), rows.len() * columns.len());
    let (mut sum, mut spread, mut visible) = (vec![0; windows], vec![0; windows], vec![0; windows]);
    for (row, y) in rows.clone().enumerate() {
        add(&mut sums, y + WINDOW - 1, 1);
        let span = row * row_len..(row + 1) * row_len;
        let (sum, spread, visible) = (&mut sum[span.clone()], &mut spread[span.clone()], &mut visible[span]);
        let [cx, cxx, cn] = &sums;
        let window_sum = |sums: &[i32], i: usize| -> i32 { sums[i..i + WINDOW].iter().sum() };
        for i in 0..row_len {
            let (sx, sxx, n) = (window_sum(cx, i), window_sum(cxx, i), window_sum(cn, i));
            sum[i] = sx as u16;
            spread[i] = n * sxx - sx * sx;
            visible[i] = n as u8;
        }
        add(&mut sums, y, -1);
    }
    (sum.into(), spread.into(), visible.into())
}

/// The smallest box of window corners that holds every window with a visible center, so small
/// masks only compare around their visible part. `None` without such a window.
fn window_box(width: usize, height: usize, mask: Option<&Mask>) -> Option<(Range<usize>, Range<usize>)> {
    if width < WINDOW || height < WINDOW {
        return None;
    }
    let (rows, columns) = (height - WINDOW + 1, width - WINDOW + 1);
    let Some(mask) = mask else {
        return Some((0..rows, 0..columns));
    };
    let (mut top, mut bottom, mut left, mut right) = (usize::MAX, 0, usize::MAX, 0);
    for row in 0..rows {
        let centers = &mask.bytes()[(row + RADIUS) * width + RADIUS..][..columns];
        if let Some(first) = centers.iter().position(|&visible| visible != 0) {
            // There's one, at `first`
            let last = centers.iter().rposition(|&visible| visible != 0).unwrap();
            (top, bottom) = (top.min(row), row + 1);
            (left, right) = (left.min(first), right.max(last + 1));
        }
    }
    (top != usize::MAX).then_some((top..bottom, left..right))
}

/// The capture's sums, and the products with the split image's pixels, one entry per column.
#[derive(Default)]
struct Sums {
    y: Vec<i32>,
    yy: Vec<i32>,
    xy: Vec<i32>,
}

impl Sums {
    fn reset(&mut self, len: usize) {
        for sums in [&mut self.y, &mut self.yy, &mut self.xy] {
            sums.clear();
            sums.resize(len, 0);
        }
    }
}

/// The whole-number parts of one row of window scores, see [`window_parts`].
#[derive(Default)]
struct Parts {
    mean: Vec<i32>,
    covariance: Vec<i32>,
    squares: Vec<i32>,
    variance: Vec<i32>,
}

/// Working memory, kept between frames so SSIM doesn't allocate.
#[derive(Default)]
pub(crate) struct SsimScratch {
    /// The capture in gray, filled in only inside the window box.
    gray: Vec<u8>,
    /// Sums over the window's height, for each column of the box.
    column_sums: Sums,
    /// The whole-number parts of one row of windows.
    parts: Parts,
    /// The scores of one row of windows.
    scores: Vec<f64>,
}

/// SSIM of the split image and `capture`, which has its size. Between -1 and 1.
pub(crate) fn similarity(
    source: &SsimSource,
    capture: &BgraImage,
    mask: Option<&Mask>,
    scratch: &mut SsimScratch,
) -> f64 {
    let (width, height) = (capture.width(), capture.height());
    debug_assert_eq!(source.gray.len(), width * height);
    let mask = mask.map(Mask::bytes);
    let SsimScratch { gray, column_sums, parts, scores } = scratch;
    gray.resize(width * height, 0);
    let Some(source_windows) = &source.windows else {
        imgproc::bgra_to_gray(capture.data(), gray);
        return one_window(&source.gray, gray, mask);
    };
    let SourceWindows { rows, columns, .. } = source_windows;

    // The pixels the windows cover
    let (left, right) = (columns.start, columns.end + WINDOW - 1);
    for y in rows.start..rows.end + WINDOW - 1 {
        let span = y * width + left..y * width + right;
        imgproc::bgra_to_gray(&capture.data()[span.start * 4..span.end * 4], &mut gray[span.clone()]);
        if let Some(mask) = mask {
            gray[span.clone()].iter_mut().zip(&mask[span]).for_each(|(pixel, visible)| *pixel &= visible);
        }
    }

    let gray: &[u8] = gray;
    let span = |y: usize| y * width + left..y * width + right;
    column_sums.reset(right - left);
    for y in rows.start..rows.start + WINDOW - 1 {
        add_row(column_sums, &source.gray[span(y)], &gray[span(y)]);
    }
    let mut total = 0.0;
    for (row, y) in rows.clone().enumerate() {
        let new = span(y + WINDOW - 1);
        if row == 0 {
            add_row(column_sums, &source.gray[new.clone()], &gray[new]);
        } else {
            let old = span(y - 1);
            slide_row(column_sums, [&source.gray[new.clone()], &gray[new], &source.gray[old.clone()], &gray[old]]);
        }
        let centers = mask.map(|mask| &mask[(y + RADIUS) * width + left + RADIUS..][..columns.len()]);
        window_parts(source_windows, row, column_sums, parts);
        total += row_similarity(source_windows, row, parts, centers, scores);
    }
    total / source_windows.scored as f64
}

/// Adds a row of pixels to the column sums. Compiled for AVX2 and SSE4.1 as well, picked at
/// runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn add_row(sums: &mut Sums, x: &[u8], y: &[u8]) {
    let len = sums.y.len();
    let (x, y) = (&x[..len], &y[..len]);
    for i in 0..len {
        let (a, b) = (x[i] as i32, y[i] as i32);
        sums.y[i] += b;
        sums.yy[i] += b * b;
        sums.xy[i] += a * b;
    }
}

/// Adds a row of pixels to the column sums and takes away the row a window's height above it, in
/// one pass. `rows` is the split image's and the capture's new row, then their old row. Compiled
/// for AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn slide_row(sums: &mut Sums, rows: [&[u8]; 4]) {
    let len = sums.y.len();
    let [x_new, y_new, x_old, y_old] = rows.map(|row| &row[..len]);
    let (sy, syy, sxy) = (&mut sums.y[..len], &mut sums.yy[..len], &mut sums.xy[..len]);
    for i in 0..len {
        let (a, b, c, d) = (x_new[i] as i32, y_new[i] as i32, x_old[i] as i32, y_old[i] as i32);
        sy[i] += b - d;
        syy[i] += b * b - d * d;
        sxy[i] += a * b - c * d;
    }
}

/// The whole-number parts of the scores of a row of windows, from the column sums under them.
/// With `n` pixels and sums `S`: `2 * Sx * Sy`, `2 * (n * Sxy - Sx * Sy)`, `Sx^2 + Sy^2`, and the
/// split image's spread plus `n * Syy - Sy^2`. None is above `2 * (49 * 255)^2`, so i32 holds them
/// exactly, and working them out apart from the f64 part lets LLVM use eight lanes. Compiled for
/// AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn window_parts(source: &SourceWindows, row: usize, columns: &Sums, parts: &mut Parts) {
    let len = source.columns.len();
    let span = row * len..(row + 1) * len;
    let (sx, spread, n) = (&source.sum[span.clone()], &source.spread[span.clone()], &source.visible[span]);
    let [cy, cyy, cxy] = [&columns.y, &columns.yy, &columns.xy].map(|sums| &sums[..len + WINDOW - 1]);
    let Parts { mean, covariance, squares, variance } = parts;
    for part in [&mut *mean, &mut *covariance, &mut *squares, &mut *variance] {
        part.resize(len, 0);
    }
    let parts = [mean, covariance, squares, variance].map(|part| &mut part[..len]);
    if source.full[row] {
        parts_of::<true>(sx, spread, n, [cy, cyy, cxy], parts);
    } else {
        parts_of::<false>(sx, spread, n, [cy, cyy, cxy], parts);
    }
}

/// [`window_parts`], with every window's pixel count a constant 49 when `FULL`, which saves
/// loading it and lets LLVM multiply by a constant.
#[inline(always)]
fn parts_of<const FULL: bool>(
    sx: &[u16],
    spread: &[i32],
    n: &[u8],
    [cy, cyy, cxy]: [&[i32]; 3],
    [mean, covariance, squares, variance]: [&mut [i32]; 4],
) {
    let len = mean.len();
    let window_sum = |sums: &[i32], i: usize| -> i32 { sums[i..i + WINDOW].iter().sum() };
    for i in 0..len {
        let (sy, syy, sxy) = (window_sum(cy, i), window_sum(cyy, i), window_sum(cxy, i));
        let (sx, n) = (sx[i] as i32, if FULL { (WINDOW * WINDOW) as i32 } else { n[i] as i32 });
        let product = sx * sy;
        mean[i] = 2 * product;
        covariance[i] = 2 * (n * sxy - product);
        squares[i] = sx * sx + sy * sy;
        variance[i] = spread[i] + n * syy - sy * sy;
    }
}

/// The sum of the scores of a row of windows from their [`window_parts`], leaving out windows
/// whose center is hidden. `scores` is working memory. Compiled for AVX2 and SSE4.1 as well,
/// picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn row_similarity(
    source: &SourceWindows,
    row: usize,
    parts: &Parts,
    centers: Option<&[u8]>,
    scores: &mut Vec<f64>,
) -> f64 {
    let len = source.columns.len();
    scores.resize(len, 0.0);
    let n = &source.visible[row * len..(row + 1) * len];
    let Parts { mean, covariance, squares, variance } = parts;
    let parts = [mean, covariance, squares, variance].map(|part| &part[..len]);
    if source.full[row] {
        scores_of::<true>(n, parts, &mut scores[..len]);
    } else {
        scores_of::<false>(n, parts, &mut scores[..len]);
    }
    // Four independent totals so LLVM vectorizes the sum, added up in a fixed order so every
    // instruction set still rounds the same way
    let (blocks, rest) = scores[..len].as_chunks::<4>();
    let lanes = match centers {
        // Scores every window and then counts a hidden center's score as 0, so no branch stops the
        // scoring from vectorizing. A hidden center's window can have no visible pixels, and its
        // NaN is dropped here. Selecting while adding rather than zeroing the scores first keeps
        // LLVM from making it a masked store, which is slow on AMD processors.
        Some(centers) => {
            let (center_blocks, center_rest) = centers[..len].as_chunks::<4>();
            let mut lanes = blocks.iter().zip(center_blocks).fold([0.0; 4], |lanes, (block, centers)| {
                std::array::from_fn(|k| lanes[k] + if centers[k] != 0 { block[k] } else { 0.0 })
            });
            for ((lane, score), &visible) in lanes.iter_mut().zip(rest).zip(center_rest) {
                *lane += if visible != 0 { *score } else { 0.0 };
            }
            lanes
        }
        None => {
            let mut lanes = blocks.iter().fold([0.0; 4], |lanes, block| std::array::from_fn(|k| lanes[k] + block[k]));
            for (lane, score) in lanes.iter_mut().zip(rest) {
                *lane += score;
            }
            lanes
        }
    };
    (lanes[0] + lanes[1]) + (lanes[2] + lanes[3])
}

/// The scores from [`window_parts`], with every window's pixel count a constant 49 when `FULL`.
/// The same operations in the same order as [`window_ssim`], on the same whole numbers.
#[inline(always)]
fn scores_of<const FULL: bool>(n: &[u8], parts: [&[i32]; 4], scores: &mut [f64]) {
    let len = scores.len();
    let n = &n[..len];
    let [mean, covariance, squares, variance] = parts.map(|part| &part[..len]);
    for i in 0..len {
        let n2 = if FULL { (WINDOW * WINDOW * WINDOW * WINDOW) as f64 } else { (n[i] as i32 * n[i] as i32) as f64 };
        let (c1, c2) = (C1 * n2, C2 * n2);
        let numerator = (mean[i] as f64 + c1) * (covariance[i] as f64 + c2);
        let denominator = (squares[i] as f64 + c1) * (variance[i] as f64 + c2);
        scores[i] = numerator / denominator;
    }
}

/// The whole image as one window, for images smaller than a window or masks with no visible
/// window center. 0 without visible pixels.
fn one_window(x: &[u8], y: &[u8], mask: Option<&[u8]>) -> f64 {
    let (mut sx, mut sy, mut sxx, mut syy, mut sxy, mut n) = (0, 0, 0, 0, 0, 0_i64);
    for (i, (&a, &b)) in x.iter().zip(y).enumerate() {
        if mask.is_some_and(|mask| mask[i] == 0) {
            continue;
        }
        let (a, b) = (a as i64, b as i64);
        (sx, sy, sxx, syy, sxy, n) = (sx + a, sy + b, sxx + a * a, syy + b * b, sxy + a * b, n + 1);
    }
    if n == 0 {
        return 0.0;
    }
    window_ssim(sx as f64, (n * sxx - sx * sx) as f64, n as f64, sy as f64, syy as f64, sxy as f64)
}

/// SSIM of one window from its sums over `n` pixels, which are whole numbers, with the split
/// image's `spread` already worked out as `n * Sxx - Sx^2`. With means `S/n`, variances and
/// covariance `(n * Sab - Sa * Sb) / n^2`, and both sides of the fraction multiplied by `n^2`,
/// everything up to the constants is a product or sum of whole numbers. Those are exact in f64
/// while `n` stays under about 260000, and split images compare at about 76800 visible pixels.
/// f64 rather than i64, since AVX2 can't multiply i64 lanes.
#[inline(always)]
fn window_ssim(sx: f64, spread: f64, n: f64, sy: f64, syy: f64, sxy: f64) -> f64 {
    let n2 = n * n;
    let (c1, c2) = (C1 * n2, C2 * n2);
    let numerator = (2.0 * (sx * sy) + c1) * (2.0 * (n * sxy - sx * sy) + c2);
    let denominator = (sx * sx + sy * sy + c1) * (spread + n * syy - sy * sy + c2);
    numerator / denominator
}
