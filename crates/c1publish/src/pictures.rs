//! The pictures of a publication: each the part of a photo a page shows, scaled down to
//! the size asked for and named by what it is, so equal ones are one file and an export
//! made twice gives the same files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::Context;
use c1image::RgbImage;
use c1projects::publish::{Item, Publication, Window};
use xxhash_rust::xxh3::xxh3_64;

use crate::Options;

/// The folder of the pictures, in the export's folder.
pub(crate) const DIR: &str = "img";

/// A window as whole millionths, to tell windows apart and to name files by.
type Part = [i64; 4];

fn part(w: &Window) -> Part {
    [w.x, w.y, w.w, w.h].map(|v| (v * 1e6).round() as i64)
}

/// The pictures written: by photo and part, the path of the file in the folder.
#[derive(Default)]
pub(crate) struct Made {
    files: BTreeMap<(String, Part), String>,
}

impl Made {
    /// The file of the part `window` of the photo `key`, if one was made.
    pub(crate) fn of(&self, key: &str, window: &Window) -> Option<&str> {
        self.files.get(&(key.to_owned(), part(window))).map(String::as_str)
    }

    /// How many files there are.
    pub(crate) fn len(&self) -> usize {
        self.files().len()
    }

    /// Their paths, each once, in order.
    pub(crate) fn files(&self) -> Vec<String> {
        self.files.values().cloned().collect::<BTreeSet<_>>().into_iter().collect()
    }
}

/// The part of `image` that `window` shows. Its edges are rounded to pixels in one way, so
/// two windows that meet (the halves of a photo across the gutter) meet exactly.
fn cut(image: &RgbImage, window: &Window) -> RgbImage {
    let (width, height) = image.dimensions();
    let edge = |fraction: f64, of: u32| (fraction.clamp(0.0, 1.0) * f64::from(of)).round() as u32;
    let span = |from: f64, size: f64, of: u32| {
        let start = edge(from, of).min(of - 1);
        let end = edge(from + size, of).clamp(start + 1, of);
        (start, end - start)
    };
    let (x, w) = span(window.x, window.w, width);
    let (y, h) = span(window.y, window.h, height);
    image::imageops::crop_imm(image, x, y, w, h).to_image()
}

/// Writes the pictures `publication` shows into `dir`/[`DIR`], asking `picture` for each
/// photo once and holding no more than one at a time. A photo that has no picture, or
/// whose picture cannot be read, is left out, with a warning.
pub(crate) fn write(
    publication: &Publication,
    dir: &Path,
    picture: &mut dyn FnMut(&str) -> anyhow::Result<Option<RgbImage>>,
    options: Options,
    warnings: &mut Vec<String>,
) -> anyhow::Result<Made> {
    let mut wanted: BTreeMap<&str, BTreeMap<Part, Window>> = BTreeMap::new();
    for item in publication.pages.iter().flat_map(|page| &page.items) {
        if let Item::Photo { key, window, .. } = item {
            wanted.entry(key).or_default().insert(part(window), *window);
        }
    }
    let mut made = Made::default();
    for (key, windows) in wanted {
        let image = match picture(key) {
            Ok(Some(image)) if image.width() > 0 && image.height() > 0 => image,
            Ok(_) => {
                warnings.push(format!("photo {key}: no picture to export"));
                continue;
            }
            Err(e) => {
                warnings.push(format!("photo {key}: its picture could not be read: {e:#}"));
                continue;
            }
        };
        for (at, window) in windows {
            let piece = c1image::fit(cut(&image, &window), options.max_px);
            let name =
                format!("{:016x}", xxh3_64(format!("{key}|{at:?}|{}x{}", piece.width(), piece.height()).as_bytes()));
            let path = format!("{DIR}/{name}.jpg");
            std::fs::write(dir.join(&path), c1image::encode_jpeg(&piece, options.quality))
                .with_context(|| format!("writing {path}"))?;
            made.files.insert((key.to_owned(), at), path);
        }
    }
    Ok(made)
}
