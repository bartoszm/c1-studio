//! Writes a [`Publication`] as a folder of HTML: `index.html`, the online zine (a spread at
//! a time, for any screen); `print.html`, one page to a sheet at the trim size, and
//! `booklet.html`, the pages imposed for a stapled booklet; both turned into PDF by a
//! browser's *Save as PDF*, which sets the words as the editor did. The pictures, cut to
//! what each page shows, are in `img/`.
//!
//! The folder is all there is to it: no frameworks, no requests to anywhere, nothing but the
//! pages' markup, written once and used by all three files.

use anyhow::Context;
use c1image::RgbImage;
use c1projects::publish::{Imposition, Publication, impose};
use serde::{Deserialize, Serialize};

mod folder;
mod markup;
mod pictures;

pub use folder::{MARKER, Marker, export, held_by_another, holder};

/// How the pictures are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// The longest edge of a picture, in pixels: larger ones are scaled down, none up.
    pub max_px: u32,
    /// JPEG quality, 1..100.
    pub quality: u8,
}

impl Default for Options {
    fn default() -> Self {
        Self { max_px: 2000, quality: 85 }
    }
}

/// What was written.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Report {
    /// Every file, by its path in the folder.
    pub files: Vec<String>,
    /// How many pictures: one a photo shows several parts of has one for each.
    pub pictures: usize,
    /// What could not be done, in plain sentences.
    pub warnings: Vec<String>,
}

/// Writes `publication` into the folder `dir` (made if it is not there), which must be empty. `picture` gives the
/// picture of a photo by key (none: it has none), once for each photo whatever number of
/// times the pages show it. A photo with no picture is left out of the pages, with a
/// warning.
pub(crate) fn write_html(
    publication: &Publication,
    dir: &std::path::Path,
    picture: &mut dyn FnMut(&str) -> anyhow::Result<Option<RgbImage>>,
    options: Options,
) -> anyhow::Result<Report> {
    std::fs::create_dir_all(dir.join(pictures::DIR)).with_context(|| format!("making {}", dir.display()))?;
    let mut warnings = Vec::new();
    let made = pictures::write(publication, dir, picture, options, &mut warnings)?;
    let page = |lazy: bool| -> Vec<String> {
        publication
            .pages
            .iter()
            .enumerate()
            .map(|(i, page)| markup::page(i, page, &publication.page, &made, lazy))
            .collect()
    };
    let spreads = impose(publication, Imposition::Spreads);
    let sheets = impose(publication, Imposition::Booklet);
    let documents = [
        ("index.html", markup::zine(publication, &page(true), &spreads)),
        ("print.html", markup::print(publication, &page(false))),
        ("booklet.html", markup::booklet(publication, &page(false), &sheets)),
    ];
    let mut files = Vec::new();
    for (name, html) in documents {
        std::fs::write(dir.join(name), html).with_context(|| format!("writing {name}"))?;
        files.push(name.to_owned());
    }
    files.extend(made.files());
    Ok(Report { files, pictures: made.len(), warnings })
}

#[cfg(test)]
mod tests;
