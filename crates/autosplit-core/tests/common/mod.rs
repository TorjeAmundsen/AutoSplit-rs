//! Helpers for the comparison tests.

// Each test binary compiles this on its own and uses only some of it
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use autosplit_core::image::BgraImage;
use autosplit_core::split_image::SplitImage;

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Saves `pixels` as a split image and loads it.
pub fn split_image(directory: &Path, name: &str, width: usize, height: usize, pixels: Vec<u8>) -> SplitImage {
    let path = directory.join(name);
    std::fs::write(&path, BgraImage::from_raw(width, height, pixels).encode_png().unwrap()).unwrap();
    SplitImage::load(&path)
}
