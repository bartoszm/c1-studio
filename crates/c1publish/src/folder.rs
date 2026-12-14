//! The folder an export goes to. An export is built beside it and put in place only when it
//! is whole, so one that fails leaves what was there as it was. A folder is taken only when
//! it is empty, missing, or holds an earlier export: a marker says which, and lists the files
//! that export wrote, so a re-export replaces those and nothing else.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use c1image::RgbImage;
use c1projects::publish::Publication;
use serde::{Deserialize, Serialize};

use crate::{Options, Report, pictures, write_html};

/// The file that says a folder holds an export, and which.
pub const MARKER: &str = "c1-export.json";

/// What the marker says: whose export the folder holds, and the files it wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    /// The book (its edition) the export is of.
    pub edition: String,
    /// The book's title when it was exported.
    pub title: String,
    pub report: Report,
}

/// The marker of the export `dir` holds; none when it holds none, or the marker is not one
/// (a marker is only as good as what it says).
pub fn holder(dir: &Path) -> Option<Marker> {
    let path = dir.join(MARKER);
    if !std::fs::symlink_metadata(&path).ok()?.is_file() {
        return None;
    }
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// The title of the book whose export `dir` holds, when it is not the book `edition`.
pub fn held_by_another(dir: &Path, edition: &str) -> Option<String> {
    holder(dir).filter(|m| m.edition != edition).map(|m| m.title)
}

/// What a folder is: none for one with no export in it (missing or empty), else its marker.
fn inspect(dir: &Path) -> anyhow::Result<Option<Marker>> {
    if !dir.exists() {
        return Ok(None);
    }
    if !dir.is_dir() {
        bail!("{} is not a folder", dir.display());
    }
    if let Some(marker) = holder(dir) {
        return Ok(Some(marker));
    }
    let empty = std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?.next().is_none();
    if !empty {
        bail!("{} is not empty, and was not made by an export: pick an empty folder", dir.display());
    }
    Ok(None)
}

/// A folder made for the export being built, removed when this goes.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes `publication` as the export of the book `edition` (called `title`) into `dir`,
/// which is made if it is not there. The files are built in a folder next to it first; if
/// that fails, `dir` is as it was. A folder that holds another book's export is refused
/// unless `replace` says it may be replaced. Files of the folder's own that the earlier
/// export did not write are kept.
pub fn export(
    publication: &Publication,
    dir: &Path,
    edition: &str,
    replace: bool,
    picture: &mut dyn FnMut(&str) -> anyhow::Result<Option<RgbImage>>,
    options: Options,
) -> anyhow::Result<Report> {
    let old = inspect(dir)?;
    if let Some(other) = old.as_ref().filter(|m| m.edition != edition && !replace) {
        bail!("This folder holds the export of “{}”. Replace it?", other.title);
    }
    let name = dir.file_name().ok_or_else(|| anyhow!("{} is not a folder name", dir.display()))?;
    let parent = dir.parent().ok_or_else(|| anyhow!("{} has no folder around it", dir.display()))?;
    std::fs::create_dir_all(parent).with_context(|| format!("making {}", parent.display()))?;
    let scratch = scratch_in(parent, dir, &name.to_string_lossy())?;
    let report = write_html(publication, &scratch.0, picture, options)?;
    let marker = Marker { edition: edition.to_owned(), title: publication.title.clone(), report };
    let text = serde_json::to_string_pretty(&marker).context("writing the marker")?;
    std::fs::write(scratch.0.join(MARKER), text).with_context(|| format!("writing {MARKER}"))?;
    install(&scratch.0, dir, old.as_ref(), &marker.report)?;
    Ok(marker.report)
}

/// An empty folder to build in: beside `dir`, or inside it when there is no room beside.
fn scratch_in(parent: &Path, dir: &Path, name: &str) -> anyhow::Result<Scratch> {
    let tag = format!(".{name}.export-{}", std::process::id());
    let mut places = vec![parent.join(&tag)];
    if dir.is_dir() {
        places.push(dir.join(&tag));
    }
    let mut failed = None;
    for path in places {
        let _ = std::fs::remove_dir_all(&path);
        match std::fs::create_dir(&path) {
            Ok(()) => return Ok(Scratch(path)),
            Err(e) => failed = Some((path, e)),
        }
    }
    let (path, e) = failed.ok_or_else(|| anyhow!("no room to build the export"))?;
    Err(e).with_context(|| format!("making {}", path.display()))
}

/// Puts the finished export in `built` where `dir` is: renamed to it when `dir` is not
/// there, else its files moved in once the old export's files are gone.
fn install(built: &Path, dir: &Path, old: Option<&Marker>, report: &Report) -> anyhow::Result<()> {
    if !dir.exists() {
        return std::fs::rename(built, dir).with_context(|| format!("making {}", dir.display()));
    }
    let listed: Vec<PathBuf> =
        old.map_or_else(Vec::new, |m| m.report.files.iter().filter_map(|f| plain(dir, f)).collect());
    let files = report.files.iter().map(String::as_str).chain([MARKER]);
    for file in files.clone() {
        let target = dir.join(file);
        if std::fs::symlink_metadata(&target).is_ok() && !listed.contains(&target) && file != MARKER {
            bail!("{} is already in the folder and is not from an export", target.display());
        }
    }
    for path in &listed {
        std::fs::remove_file(path).with_context(|| format!("replacing {}", path.display()))?;
    }
    let img = dir.join(pictures::DIR);
    if std::fs::symlink_metadata(&img).is_ok_and(|m| m.is_dir()) {
        let _ = std::fs::remove_dir(&img);
    }
    std::fs::create_dir_all(&img).with_context(|| format!("making {}", img.display()))?;
    // The marker goes last: until it is there the folder still says what it held.
    for file in files.filter(|f| *f != MARKER).chain([MARKER]) {
        std::fs::rename(built.join(file), dir.join(file)).with_context(|| format!("writing {file}"))?;
    }
    Ok(())
}

/// The path `file` names inside `dir`, when it is a plain relative path to a regular file
/// that is really in `dir`: no `..`, not absolute, and no symbolic link on the way.
fn plain(dir: &Path, file: &str) -> Option<PathBuf> {
    let relative = Path::new(file);
    let mut path = dir.to_path_buf();
    let mut parts = relative.components().peekable();
    parts.peek()?;
    while let Some(part) = parts.next() {
        let Component::Normal(part) = part else { return None };
        path.push(part);
        let kind = std::fs::symlink_metadata(&path).ok()?.file_type();
        if parts.peek().is_some() {
            if !kind.is_dir() {
                return None;
            }
        } else if !kind.is_file() {
            return None;
        }
    }
    Some(path)
}
