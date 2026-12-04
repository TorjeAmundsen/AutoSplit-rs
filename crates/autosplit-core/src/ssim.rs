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

/// The split image's part, prepared at load.
#[derive(Clone, Debug)]
pub(crate) struct SsimSource {
    /// The split image in gray, 0 where the mask hides it.
    gray: Box<[u8]>,
    /// Rows and columns of the top-left corners of the windows with a visible center. `None` when
    /// the image is one window.
    windows: Option<(Range<usize>, Range<usize>)>,
}

impl SsimSource {
    pub(crate) fn new(source: &BgraImage, mask: Option<&Mask>) -> Self {
        let mut gray = vec![0; source.width() * source.height()].into_boxed_slice();
        imgproc::bgr_to_gray(source.data(), 4, &mut gray);
        if let Some(mask) = mask {
            gray.iter_mut().zip(mask.bytes()).for_each(|(pixel, visible)| *pixel &= visible);
        }
        let windows = window_box(source.width(), source.height(), mask);
        Self { gray, windows }
    }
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
            let last = centers.iter().rposition(|&visible| visible != 0).unwrap_or(first);
            (top, bottom) = (top.min(row), row + 1);
            (left, right) = (left.min(first), right.max(last + 1));
        }
    }
    (top != usize::MAX).then_some((top..bottom, left..right))
}

/// Window sums, one entry per column.
#[derive(Default)]
struct Sums {
    x: Vec<i32>,
    y: Vec<i32>,
    xx: Vec<i32>,
    yy: Vec<i32>,
    xy: Vec<i32>,
    /// Visible pixels.
    n: Vec<i32>,
}

impl Sums {
    fn reset(&mut self, len: usize) {
        for sums in [&mut self.x, &mut self.y, &mut self.xx, &mut self.yy, &mut self.xy, &mut self.n] {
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
    columns: Sums,
    /// Sums over whole windows, for one row of them.
    windows: Sums,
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
    let SsimScratch { gray, columns: column_sums, windows } = scratch;
    gray.resize(width * height, 0);
    let Some((rows, columns)) = source.windows.clone() else {
        imgproc::bgr_to_gray(capture.data(), 4, gray);
        return one_window(&source.gray, gray, mask);
    };

    // The pixels the windows cover
    let (left, right) = (columns.start, columns.end + WINDOW - 1);
    for y in rows.start..rows.end + WINDOW - 1 {
        let span = y * width + left..y * width + right;
        imgproc::bgr_to_gray(&capture.data()[span.start * 4..span.end * 4], 4, &mut gray[span.clone()]);
        if let Some(mask) = mask {
            gray[span.clone()].iter_mut().zip(&mask[span]).for_each(|(pixel, visible)| *pixel &= visible);
        }
    }

    let gray: &[u8] = gray;
    let add = |sums: &mut Sums, y: usize, sign: i32| {
        let span = y * width + left..y * width + right;
        add_row(sums, &source.gray[span.clone()], &gray[span.clone()], mask.map(|mask| &mask[span]), sign);
    };
    column_sums.reset(right - left);
    windows.reset(columns.len());
    for y in rows.start..rows.start + WINDOW - 1 {
        add(column_sums, y, 1);
    }
    let (mut total, mut count) = (0.0, 0_u64);
    for y in rows {
        add(column_sums, y + WINDOW - 1, 1);
        window_sums(column_sums, windows);
        let centers = mask.map(|mask| &mask[(y + RADIUS) * width + left + RADIUS..][..windows.n.len()]);
        let (row_total, row_count) = row_similarity(windows, centers);
        total += row_total;
        count += row_count;
        add(column_sums, y, -1);
    }
    total / count as f64
}

/// Adds a row of pixels to the column sums, or takes it away with a `sign` of -1.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn add_row(sums: &mut Sums, x: &[u8], y: &[u8], mask: Option<&[u8]>, sign: i32) {
    let len = sums.n.len();
    let (x, y) = (&x[..len], &y[..len]);
    for i in 0..len {
        let (a, b) = (x[i] as i32, y[i] as i32);
        sums.x[i] += sign * a;
        sums.y[i] += sign * b;
        sums.xx[i] += sign * a * a;
        sums.yy[i] += sign * b * b;
        sums.xy[i] += sign * a * b;
    }
    match mask {
        None => sums.n.iter_mut().for_each(|n| *n += sign),
        Some(mask) => sums.n.iter_mut().zip(&mask[..len]).for_each(|(n, &visible)| *n += sign * (visible & 1) as i32),
    }
}

/// Each window's sums from the column sums under it.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn window_sums(columns: &Sums, windows: &mut Sums) {
    let pairs = [
        (&columns.x, &mut windows.x),
        (&columns.y, &mut windows.y),
        (&columns.xx, &mut windows.xx),
        (&columns.yy, &mut windows.yy),
        (&columns.xy, &mut windows.xy),
        (&columns.n, &mut windows.n),
    ];
    for (columns, windows) in pairs {
        for (i, window) in windows.iter_mut().enumerate() {
            let columns = &columns[i..i + WINDOW];
            *window = columns.iter().sum();
        }
    }
}

/// The sum of the scores of a row of windows, and how many there were, leaving out windows
/// whose center is hidden.
#[multiversion(targets("x86_64+avx2", "x86_64+sse4.1"))]
fn row_similarity(windows: &Sums, centers: Option<&[u8]>) -> (f64, u64) {
    let score = |i: usize| {
        let wide = |sums: &[i32]| sums[i] as i64;
        window_ssim(
            wide(&windows.x),
            wide(&windows.y),
            wide(&windows.xx),
            wide(&windows.yy),
            wide(&windows.xy),
            wide(&windows.n),
        )
    };
    match centers {
        None => ((0..windows.n.len()).map(score).sum(), windows.n.len() as u64),
        Some(centers) => centers
            .iter()
            .enumerate()
            .filter(|(_, visible)| **visible != 0)
            .fold((0.0, 0), |(total, count), (i, _)| (total + score(i), count + 1)),
    }
}

/// The whole image as one window, for images smaller than a window or masks with no visible
/// window center. 0 without visible pixels.
fn one_window(x: &[u8], y: &[u8], mask: Option<&[u8]>) -> f64 {
    let (mut sx, mut sy, mut sxx, mut syy, mut sxy, mut n) = (0, 0, 0, 0, 0, 0);
    for (i, (&a, &b)) in x.iter().zip(y).enumerate() {
        if mask.is_some_and(|mask| mask[i] == 0) {
            continue;
        }
        let (a, b) = (a as i64, b as i64);
        (sx, sy, sxx, syy, sxy, n) = (sx + a, sy + b, sxx + a * a, syy + b * b, sxy + a * b, n + 1);
    }
    if n == 0 { 0.0 } else { window_ssim(sx, sy, sxx, syy, sxy, n) }
}

/// SSIM of one window from its sums over `n` pixels. With means `S/n`, variances and covariance
/// `(n * Sab - Sa * Sb) / n^2`, and both sides of the fraction multiplied by `n^2`, everything up
/// to the constants is an exact integer. The integers fit in i64 while `n` stays under about 8
/// million, and they're exact as f64 while it stays under about 260000. Split images compare at
/// about 76800 visible pixels.
#[inline(always)]
fn window_ssim(sx: i64, sy: i64, sxx: i64, syy: i64, sxy: i64, n: i64) -> f64 {
    let n2 = (n * n) as f64;
    let (c1, c2) = (C1 * n2, C2 * n2);
    let numerator = (2.0 * (sx * sy) as f64 + c1) * (2.0 * (n * sxy - sx * sy) as f64 + c2);
    let denominator = ((sx * sx + sy * sy) as f64 + c1) * ((n * sxx - sx * sx + n * syy - sy * sy) as f64 + c2);
    numerator / denominator
}
