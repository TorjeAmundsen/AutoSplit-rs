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
        let windows_of = |values: Vec<i32>| box_sums(&values, width, &rows, &columns);
        let sum = windows_of(gray.iter().map(|&pixel| pixel as i32).collect());
        let squares = windows_of(gray.iter().map(|&pixel| (pixel as i32).pow(2)).collect());
        let visible = windows_of((0..gray.len()).map(|i| is_visible(i) as i32).collect());
        let spread =
            (sum.iter().zip(&squares).zip(&visible)).map(|((&sum, &squares), &n)| n * squares - sum * sum).collect();
        let sum = sum.iter().map(|&sum| sum as u16).collect();
        let visible = visible.iter().map(|&n| n as u8).collect();
        let scored = rows
            .clone()
            .flat_map(|y| columns.clone().map(move |x| (y + RADIUS) * width + x + RADIUS))
            .filter(|&center| is_visible(center))
            .count();
        Self { sum, spread, visible, scored, rows, columns }
    }
}

/// Every window's sum of `values`, one per pixel, for the windows with corners in `rows` x
/// `columns`, row by row. Sums across each row first, then down.
fn box_sums(values: &[i32], width: usize, rows: &Range<usize>, columns: &Range<usize>) -> Box<[i32]> {
    let row_len = columns.len();
    let across: Vec<i32> = (rows.start..rows.end + WINDOW - 1)
        .flat_map(|y| columns.clone().map(move |x| values[y * width + x..][..WINDOW].iter().sum::<i32>()))
        .collect();
    let across = &across;
    (0..rows.len())
        .flat_map(|row| (0..row_len).map(move |x| (0..WINDOW).map(|dy| across[(row + dy) * row_len + x]).sum::<i32>()))
        .collect()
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

/// Working memory, kept between frames so SSIM doesn't allocate.
#[derive(Default)]
pub(crate) struct SsimScratch {
    /// The capture in gray, filled in only inside the window box.
    gray: Vec<u8>,
    /// Sums over the window's height, for each column of the box.
    column_sums: Sums,
    /// Sums over whole windows, for one row of them.
    window_sums: Sums,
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
    let SsimScratch { gray, column_sums, window_sums, scores } = scratch;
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
    let add = |sums: &mut Sums, y: usize, sign: i32| {
        let span = y * width + left..y * width + right;
        add_row(sums, &source.gray[span.clone()], &gray[span], sign);
    };
    column_sums.reset(right - left);
    window_sums.reset(columns.len());
    for y in rows.start..rows.start + WINDOW - 1 {
        add(column_sums, y, 1);
    }
    let mut total = 0.0;
    for (row, y) in rows.clone().enumerate() {
        add(column_sums, y + WINDOW - 1, 1);
        sum_windows(column_sums, window_sums);
        let centers = mask.map(|mask| &mask[(y + RADIUS) * width + left + RADIUS..][..columns.len()]);
        total += row_similarity(source_windows, row, window_sums, centers, scores);
        add(column_sums, y, -1);
    }
    total / source_windows.scored as f64
}

/// Adds a row of pixels to the column sums, or takes it away with a `sign` of -1. Compiled for AVX2
/// and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn add_row(sums: &mut Sums, x: &[u8], y: &[u8], sign: i32) {
    let len = sums.y.len();
    let (x, y) = (&x[..len], &y[..len]);
    for i in 0..len {
        let (a, b) = (x[i] as i32, y[i] as i32);
        sums.y[i] += sign * b;
        sums.yy[i] += sign * b * b;
        sums.xy[i] += sign * a * b;
    }
}

/// Each window's sums from the column sums under it. Compiled for AVX2 and SSE4.1 as well, picked
/// at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn sum_windows(columns: &Sums, windows: &mut Sums) {
    let pairs = [(&columns.y, &mut windows.y), (&columns.yy, &mut windows.yy), (&columns.xy, &mut windows.xy)];
    for (columns, windows) in pairs {
        for (i, window) in windows.iter_mut().enumerate() {
            *window = columns[i..i + WINDOW].iter().sum();
        }
    }
}

/// The sum of the scores of a row of windows, leaving out windows whose center is hidden.
/// `scores` is working memory. Compiled for AVX2 and SSE4.1 as well, picked at runtime.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn row_similarity(
    source: &SourceWindows,
    row: usize,
    windows: &Sums,
    centers: Option<&[u8]>,
    scores: &mut Vec<f64>,
) -> f64 {
    let len = source.columns.len();
    scores.resize(len, 0.0);
    let span = row * len..(row + 1) * len;
    let (sx, spread, n) = (&source.sum[span.clone()], &source.spread[span.clone()], &source.visible[span]);
    let (sy, syy, sxy) = (&windows.y[..len], &windows.yy[..len], &windows.xy[..len]);
    for i in 0..len {
        scores[i] =
            window_ssim(sx[i] as f64, spread[i] as f64, n[i] as f64, sy[i] as f64, syy[i] as f64, sxy[i] as f64);
    }
    // Scores every window and then drops those with a hidden center, so no branch stops the
    // scoring from vectorizing. A hidden center's window can have no visible pixels, and its NaN
    // is dropped here.
    if let Some(centers) = centers {
        for (score, &visible) in scores.iter_mut().zip(&centers[..len]) {
            *score = if visible != 0 { *score } else { 0.0 };
        }
    }
    // Four independent totals so LLVM vectorizes the sum, added up in a fixed order so every
    // instruction set still rounds the same way
    let (blocks, rest) = scores.as_chunks::<4>();
    let mut lanes = blocks.iter().fold([0.0; 4], |lanes, block| std::array::from_fn(|k| lanes[k] + block[k]));
    for (lane, score) in lanes.iter_mut().zip(rest) {
        *lane += score;
    }
    (lanes[0] + lanes[1]) + (lanes[2] + lanes[3])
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
