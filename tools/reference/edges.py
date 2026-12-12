# /// script
# requires-python = ">=3.12"
# dependencies = [
#     "numpy>=2.3.3,<2.6",
#     "opencv-python-headless==4.11.0.86",
# ]
# ///
"""
Writes the Edges values the Rust tests check against, to tests/reference/edges.json. Values below 0
are written as 0, like the comparison returns them.

AutoSplit has no Edges method, so these come from a plain numpy implementation over the whole
image, checked against OpenCV's GaussianBlur and Sobel for images without a mask. It compares the
same split image and capture pairs as tests/golden/comparisons.json, and stops if its split images,
masks or resized captures differ from the golden ones.

Usage (from the repository root):
    uv run tools/reference/edges.py
"""

from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path

import cv2
import numpy as np

REPO_ROOT = Path(__file__).resolve().parents[2]
GOLDEN = REPO_ROOT / "tests" / "golden"
OUTPUT = REPO_ROOT / "tests" / "reference" / "edges.json"

SIGMA = 1.5
RADIUS = 4
# Below this sum of squared gradients an image has no edges, only rounding errors
FLAT = 1e-3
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


KERNEL = np.exp(-((np.arange(2 * RADIUS + 1) - RADIUS) ** 2) / (2 * SIGMA**2))
KERNEL /= KERNEL.sum()


def blur(values: np.ndarray):
    """Separable Gaussian with everything outside the image 0."""
    height, width = values.shape
    padded = np.pad(values, RADIUS)
    across = sum(KERNEL[k] * padded[:, k : k + width] for k in range(2 * RADIUS + 1))
    return sum(KERNEL[k] * across[k : k + height, :] for k in range(2 * RADIUS + 1))


def gradients(blurred: np.ndarray):
    """Sobel across and down for every pixel that isn't on the image's edge."""
    b = blurred
    across = (b[:-2, 2:] + 2 * b[1:-1, 2:] + b[2:, 2:]) - (b[:-2, :-2] + 2 * b[1:-1, :-2] + b[2:, :-2])
    down = (b[2:, :-2] + 2 * b[2:, 1:-1] + b[2:, 2:]) - (b[:-2, :-2] + 2 * b[:-2, 1:-1] + b[:-2, 2:])
    return across, down


def scored(visible: np.ndarray):
    """Pixels off the image's edge whose 3x3 neighborhood is all visible."""
    v = visible != 0
    height, width = v.shape
    out = np.ones((height - 2, width - 2), bool)
    for dy in range(3):
        for dx in range(3):
            out &= v[dy : dy + height - 2, dx : dx + width - 2]
    return out


def edges(x: np.ndarray, y: np.ndarray, visible: np.ndarray):
    height, width = x.shape
    if height < 3 or width < 3:
        return 0.0
    weight = blur(visible.astype(np.float64))
    inverse = np.divide(1.0, weight, out=np.zeros_like(weight), where=weight > 0)
    scores = scored(visible)
    sums = []
    for image in (x, y):
        values = image.astype(np.float64) * (visible != 0)
        across, down = gradients(blur(values) * inverse)
        sums.append((across * scores, down * scores))
    (xa, xd), (ya, yd) = sums
    x_energy, y_energy = float((xa**2 + xd**2).sum()), float((ya**2 + yd**2).sum())
    if x_energy < FLAT or y_energy < FLAT:
        return 0.0
    return float((xa * ya + xd * yd).sum()) / math.sqrt(x_energy * y_energy)


def check_with_opencv(x: np.ndarray):
    """For an image without a mask, the same gradients from OpenCV's own blur and Sobel."""
    ones = np.ones_like(x, np.float64)
    blurred = cv2.GaussianBlur(x.astype(np.float64), (9, 9), SIGMA, borderType=cv2.BORDER_CONSTANT)
    blurred /= cv2.GaussianBlur(ones, (9, 9), SIGMA, borderType=cv2.BORDER_CONSTANT)
    expected_across = cv2.Sobel(blurred, cv2.CV_64F, 1, 0, ksize=3)[1:-1, 1:-1]
    expected_down = cv2.Sobel(blurred, cv2.CV_64F, 0, 1, ksize=3)[1:-1, 1:-1]
    across, down = gradients(blur(x.astype(np.float64)) / blur(ones))
    assert np.abs(across - expected_across).max() < 1e-9
    assert np.abs(down - expected_down).max() < 1e-9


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
        if mask is None and min(width, height) >= 3:
            check_with_opencv(x)
        # Comparisons never go below 0
        cases.append({"split": case["split"], "capture": case["capture"], "edges": max(0.0, edges(x, y, visible))})

    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(json.dumps(cases, indent=1) + "\n", encoding="utf-8")
    print(f"wrote {len(cases)} cases to {OUTPUT.relative_to(REPO_ROOT).as_posix()}")


if __name__ == "__main__":
    main()
