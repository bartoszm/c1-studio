//! The folder an export goes to: one the export made, or an empty one, so what is already
//! there is never overwritten.

use std::path::Path;

use anyhow::{Context, bail};

use crate::Report;

/// The file that says a folder was made by an export, and holds what it wrote.
pub const MARKER: &str = "c1-export.json";

/// The files an export writes besides its pictures' folder.
const PAGES: [&str; 3] = ["index.html", "print.html", "booklet.html"];

/// Makes `dir` ready for an export: made if it is not there, left alone if it is empty,
/// cleared of the last export's files if it holds one's marker, and refused otherwise.
pub fn claim(dir: &Path) -> anyhow::Result<()> {
    if !dir.exists() {
        return std::fs::create_dir_all(dir).with_context(|| format!("making {}", dir.display()));
    }
    if !dir.is_dir() {
        bail!("{} is not a folder", dir.display());
    }
    let empty = std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))?.next().is_none();
    if empty {
        return Ok(());
    }
    if !dir.join(MARKER).is_file() {
        bail!("{} is not empty, and was not made by an export: pick an empty folder", dir.display());
    }
    let old = dir.join(crate::pictures::DIR);
    if old.is_dir() {
        std::fs::remove_dir_all(&old).with_context(|| format!("clearing {}", old.display()))?;
    }
    for name in PAGES.iter().copied().chain([MARKER]) {
        match std::fs::remove_file(dir.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(e).with_context(|| format!("clearing {name}"));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Marks `dir` as made by an export, with what it wrote.
pub fn mark(dir: &Path, report: &Report) -> anyhow::Result<()> {
    let text = serde_json::to_string_pretty(report).context("writing the marker")?;
    std::fs::write(dir.join(MARKER), text).with_context(|| format!("writing {MARKER}"))
}
