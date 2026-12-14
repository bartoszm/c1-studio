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

/// A window and the shape it was worked out for, as whole millionths (shape 0 when none),
/// to tell parts apart and to name files by.
type Part = [i64; 5];

fn part(w: &Window, aspect: Option<f64>) -> Part {
    let [x, y, w, h] = [w.x, w.y, w.w, w.h].map(|v| (v * 1e6).round() as i64);
    [x, y, w, h, aspect.map_or(0, |a| (a * 1e6).round() as i64)]
}

/// How far a picture's shape may differ from the one a window was worked out for before
/// the picture is cut to that shape first: the library's size is rounded.
const SHAPE_TOLERANCE: f64 = 0.01;

/// The pictures written: by photo and part, the path of the file in the folder.
#[derive(Default)]
pub(crate) struct Made {
    files: BTreeMap<(String, Part), String>,
}

impl Made {
    /// The file of the part `window` of the photo `key`, if one was made.
    pub(crate) fn of(&self, key: &str, window: &Window, aspect: Option<f64>) -> Option<&str> {
        self.files.get(&(key.to_owned(), part(window, aspect))).map(String::as_str)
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

/// The part of `image` that `window` shows. When `aspect` is given and the picture is of
/// another shape, the picture is first cut centrally to that shape, as a frame that covers
/// it would, so the part is never stretched. Edges are rounded to pixels in one way, so two
/// windows that meet (the halves of a photo across the gutter) meet exactly.
fn cut(image: &RgbImage, window: &Window, aspect: Option<f64>) -> RgbImage {
    let (width, height) = image.dimensions();
    let (mut bx, mut by, mut bw, mut bh) = (0, 0, width, height);
    if let Some(a) = aspect.filter(|a| a.is_finite() && *a > 0.0) {
        let shape = f64::from(width) / f64::from(height);
        if (shape / a - 1.0).abs() > SHAPE_TOLERANCE {
            if shape > a {
                bw = ((f64::from(height) * a).round() as u32).clamp(1, width);
                bx = (width - bw) / 2;
            } else {
                bh = ((f64::from(width) / a).round() as u32).clamp(1, height);
                by = (height - bh) / 2;
            }
        }
    }
    let edge = |fraction: f64, of: u32| (fraction.clamp(0.0, 1.0) * f64::from(of)).round() as u32;
    let span = |from: f64, size: f64, of: u32| {
        let start = edge(from, of).min(of - 1);
        let end = edge(from + size, of).clamp(start + 1, of);
        (start, end - start)
    };
    let (x, w) = span(window.x, window.w, bw);
    let (y, h) = span(window.y, window.h, bh);
    image::imageops::crop_imm(image, bx + x, by + y, w, h).to_image()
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
    let mut wanted: BTreeMap<&str, BTreeMap<Part, (Window, Option<f64>)>> = BTreeMap::new();
    for item in publication.pages.iter().flat_map(|page| &page.items) {
        if let Item::Photo { key, window, aspect, .. } = item {
            wanted.entry(key).or_default().insert(part(window, *aspect), (*window, *aspect));
        }
    }
    let mut made = Made::default();
    for (key, windows) in wanted {
        let called = publication.names.get(key).map_or(key, String::as_str);
        let image = match picture(key) {
            Ok(Some(image)) if image.width() > 0 && image.height() > 0 => image,
            Ok(_) => {
                warnings.push(format!("photo {called}: no picture to export"));
                continue;
            }
            Err(e) => {
                warnings.push(format!("photo {called}: its picture could not be read: {e:#}"));
                continue;
            }
        };
        for (at, (window, aspect)) in windows {
            let piece = c1image::fit(cut(&image, &window, aspect), options.max_px);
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
