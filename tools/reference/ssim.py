# /// script
# requires-python = ">=3.12"
# dependencies = [
#     "numpy>=2.3.3,<2.6",
#     "opencv-python-headless==4.11.0.86",
#     "scikit-image>=0.25,<0.27",
# ]
# ///
"""
Writes the SSIM values the Rust tests check against, to tests/reference/ssim.json. Values below 0
are written as 0, like the comparison returns them.

AutoSplit has no SSIM, so these come from a plain numpy implementation instead, checked against
scikit-image's structural_similarity for images without a mask. It compares the same split image
and capture pairs as tests/golden/comparisons.json, and stops if its split images, masks or
resized captures differ from the golden ones.

Usage (from the repository root):
    uv run tools/reference/ssim.py
"""

from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path

import cv2
import numpy as np
from numpy.lib.stride_tricks import sliding_window_view
from skimage.metrics import structural_similarity

REPO_ROOT = Path(__file__).resolve().parents[2]
GOLDEN = REPO_ROOT / "tests" / "golden"
OUTPUT = REPO_ROOT / "tests" / "reference" / "ssim.json"

WINDOW = 7
C1 = (0.01 * 255) ** 2
C2 = (0.03 * 255) ** 2
COMPARISON_SIZE = (320, 240)


def sha256(array: np.ndarray):
    return hashlib.sha256(np.ascontiguousarray(array).tobytes()).hexdigest()


def load_bgra(path: str):
    image = cv2.imdecode(np.fromfile(REPO_ROOT / path, np.uint8), cv2.IMREAD_UNCHANGED)
    if image.ndim == 2:
        image = cv2.cvtColor(image, cv2.COLOR_GRAY2BGRA)
    elif image.shape[2] == 3:
        image = cv2.cvtColor(image, cv2.COLOR_BGR2BGRA)
    return image


def prepare(image: np.ndarray):
    """The split image at its comparison size, and its mask (None when opaque), like AutoSplit."""
    alpha = image[:, :, 3]
    if (alpha == 255).all():
        return cv2.resize(image, COMPARISON_SIZE, interpolation=cv2.INTER_NEAREST), None
    scale = min(1.0, math.sqrt(COMPARISON_SIZE[0] * COMPARISON_SIZE[1] / np.count_nonzero(alpha)))
    resized = cv2.resize(image, None, fx=scale, fy=scale, interpolation=cv2.INTER_NEAREST)
    return resized, np.where(resized[:, :, 3] >= 1, 255, 0).astype(np.uint8)


def window_sums(values: np.ndarray):
    return sliding_window_view(values, (WINDOW, WINDOW)).sum(axis=(-1, -2))


def ssim_of_sums(sx, sy, sxx, syy, sxy, n):
    mean_x, mean_y = sx / n, sy / n
    variance_x, variance_y = sxx / n - mean_x**2, syy / n - mean_y**2
    covariance = sxy / n - mean_x * mean_y
    return ((2 * mean_x * mean_y + C1) * (2 * covariance + C2)) / (
        (mean_x**2 + mean_y**2 + C1) * (variance_x + variance_y + C2)
    )


def ssim(x: np.ndarray, y: np.ndarray, visible: np.ndarray):
    """
    Mean SSIM over 7x7 windows with a visible center, each from its visible pixels only. The
    whole image is one window when it's smaller than a window or no window center is visible.
    """
    x, y, visible = x.astype(np.float64), y.astype(np.float64), visible.astype(np.float64)
    x, y = x * visible, y * visible
    height, width = x.shape
    radius = WINDOW // 2
    if height >= WINDOW and width >= WINDOW:
        centers = visible[radius : height - radius, radius : width - radius] != 0
        if centers.any():
            sums = [window_sums(v)[centers] for v in (x, y, x * x, y * y, x * y, visible)]
            return float(ssim_of_sums(*sums).mean())
    n = visible.sum()
    if n == 0:
        return 0.0
    return float(ssim_of_sums(x.sum(), y.sum(), (x * x).sum(), (y * y).sum(), (x * y).sum(), n))


def main():
    images = {case["path"]: case for case in json.loads((GOLDEN / "images.json").read_text("utf-8"))}
    cases = []
    for case in json.loads((GOLDEN / "comparisons.json").read_text("utf-8")):
        split, mask = prepare(load_bgra(case["split"]))
        golden = images[case["split"]]
        assert sha256(split) == golden["pixels_sha256"], case["split"]
        assert (mask is None and golden["mask_sha256"] is None) or sha256(mask) == golden["mask_sha256"], case["split"]
        height, width = split.shape[:2]
        capture = cv2.resize(load_bgra(case["capture"]), (width, height), interpolation=cv2.INTER_NEAREST)
        assert sha256(capture) == case["resized_capture_sha256"], case["capture"]

        x = cv2.cvtColor(split, cv2.COLOR_BGRA2GRAY)
        y = cv2.cvtColor(capture, cv2.COLOR_BGRA2GRAY)
        visible = np.ones_like(x) if mask is None else (mask != 0).astype(np.uint8)
        value = ssim(x, y, visible)
        if mask is None and min(width, height) >= WINDOW:
            expected = structural_similarity(
                x, y, win_size=WINDOW, data_range=255, gaussian_weights=False, use_sample_covariance=False
            )
            assert abs(value - expected) < 1e-9, (case["split"], case["capture"], value, expected)
        # Comparisons never go below 0
        cases.append({"split": case["split"], "capture": case["capture"], "ssim": max(0.0, value)})

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(json.dumps(cases, indent=1) + "\n", encoding="utf-8")
    print(f"wrote {len(cases)} cases to {OUTPUT.relative_to(REPO_ROOT).as_posix()}")


if __name__ == "__main__":
    main()
