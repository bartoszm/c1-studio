//! A book exported as a PDF file: what the Export window asks for.
//!
//! The window first asks what the export would give ([`project_edition_pdf_plan`]), then
//! where to save it ([`project_edition_pdf_pick`]), then for the file
//! ([`project_edition_pdf`]). Writing reads each photo's large preview, made now if it was
//! never shown, so a first export of a long book takes a while: `edition-pdf` events say
//! how far it is, and [`project_edition_pdf_stop`] ends it, leaving no file.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, anyhow, bail};
use c1export::Problem;
use c1index::library::{PdfPlan, PdfPreset};
use c1index::previews::Large;
use c1projects::edition::EditionId;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

use crate::{App, events, text, text_of};

/// One export at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
/// The file written last: the only one [`project_edition_pdf_show`] opens.
static WRITTEN: Mutex<Option<PathBuf>> = Mutex::new(None);

/// How far an export is: PDF pages done, of how many.
#[derive(Clone, Copy, Serialize)]
struct PdfProgress {
    done: usize,
    of: usize,
}

/// An export that ended.
#[derive(Serialize)]
pub(crate) struct PdfDone {
    /// The file written; none for an export that was stopped.
    path: Option<String>,
    bytes: u64,
    /// What was wrong, the worst first.
    problems: Vec<Problem>,
}

/// What exporting the book `edition` as a PDF would give, and what is wrong with it:
/// nothing is written.
#[tauri::command]
pub(crate) async fn project_edition_pdf_plan(
    app: State<'_, App>,
    edition: EditionId,
    preset: PdfPreset,
) -> Result<PdfPlan, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.edition_pdf_plan(edition, &preset).map_err(text_of))
        .await
        .map_err(text)?
}

/// Asks where to save a PDF, offered as `name`.pdf; none when the user backs out.
#[tauri::command]
pub(crate) async fn project_edition_pdf_pick(app: AppHandle, name: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Export as PDF")
            .set_file_name(format!("{}.pdf", file_name(&name)))
            .add_filter("PDF", &["pdf"])
            .blocking_save_file();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// Writes the book `edition` as a PDF to `path` (an existing file is replaced), telling
/// `edition-pdf` how far it is. A stopped export writes nothing.
#[tauri::command]
pub(crate) async fn project_edition_pdf(
    handle: AppHandle,
    app: State<'_, App>,
    edition: EditionId,
    preset: PdfPreset,
    path: String,
) -> Result<PdfDone, String> {
    let s = app.session()?;
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("an export is already running".into());
    }
    STOP.store(false, Ordering::SeqCst);
    let done = tauri::async_runtime::spawn_blocking(move || {
        let mut picture = |row: u64| {
            let Some(id) = s.library.photo_id(row) else { return Ok(None) };
            Ok(s.previews.get(s.source.as_ref(), &id, true)?.map(|Large { jpeg, .. }| jpeg))
        };
        let mut progress = |done: usize, of: usize| {
            let _ = handle.emit("edition-pdf", PdfProgress { done, of });
            !STOP.load(Ordering::SeqCst)
        };
        let Some(written) = s.library.edition_pdf(edition, &preset, &mut picture, &mut progress)? else {
            return Ok(PdfDone { path: None, bytes: 0, problems: Vec::new() });
        };
        let path = with_pdf(PathBuf::from(path));
        save(&path, &written.pdf)?;
        s.log.event(&format!("Exported a book as PDF: {}", path.display()), &[]);
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
        Ok(PdfDone {
            path: Some(path.display().to_string()),
            bytes: written.pdf.len() as u64,
            problems: written.problems,
        })
    })
    .await;
    RUNNING.store(false, Ordering::SeqCst);
    done.map_err(text)?.map_err(text_of)
}

/// Stops the export that is running, if one is.
#[tauri::command]
pub(crate) fn project_edition_pdf_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Opens the PDF written last in the system's viewer, or with `folder` the folder it is in.
#[tauri::command]
pub(crate) fn project_edition_pdf_show(folder: bool) -> Result<(), String> {
    let written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let path = written.ok_or("nothing was exported yet")?;
    let target = if folder { path.parent().map(PathBuf::from).unwrap_or(path) } else { path };
    events::open_in_system(&target).map_err(text)
}

/// `name` as a file's name: without what a file system refuses.
fn file_name(name: &str) -> String {
    let clean: String =
        name.chars().map(|c| if c.is_control() || r#"\/:*?"<>|"#.contains(c) { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = clean.trim_matches('.').trim();
    if clean.is_empty() { "Book".to_owned() } else { clean.to_owned() }
}

/// `path`, ending in `.pdf`.
fn with_pdf(path: PathBuf) -> PathBuf {
    let is_pdf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if is_pdf {
        return path;
    }
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".pdf");
    path.with_file_name(name)
}

/// Writes `bytes` to `path` whole or not at all: to a new file beside it first (never one
/// that is there already), then moved over it. Whatever fails, nothing is left beside it.
fn save(path: &std::path::Path, bytes: &[u8]) -> anyhow::Result<()> {
    use std::io::Write;
    let Some(name) = path.file_name() else { bail!("{} is no file", path.display()) };
    let mut beside = name.to_os_string();
    beside.push(format!(".{}.part", std::process::id()));
    let part = path.with_file_name(beside);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part)
        .with_context(|| format!("writing {}", part.display()))?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&part);
        return Err(anyhow!("{} could not be written: {e}", path.display()));
    }
    std::fs::rename(&part, path).map_err(|e| {
        let _ = std::fs::remove_file(&part);
        anyhow!("{} could not be written (is it open in another program?): {e}", path.display())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_books_name_becomes_a_file_name() {
        assert_eq!(file_name("  Tokyo: night / day?  "), "Tokyo night day");
        assert_eq!(file_name("..."), "Book");
        assert_eq!(file_name("港 2026"), "港 2026");
    }

    #[test]
    fn a_path_ends_in_pdf_once() {
        assert_eq!(with_pdf("a/Zine".into()), PathBuf::from("a/Zine.pdf"));
        assert_eq!(with_pdf("a/Zine.PDF".into()), PathBuf::from("a/Zine.PDF"));
        assert_eq!(with_pdf("a/Zine v1.2".into()), PathBuf::from("a/Zine v1.2.pdf"));
    }

    #[test]
    fn a_file_is_replaced_whole_and_nothing_is_left_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("z.pdf");
        save(&path, b"one").unwrap();
        save(&path, b"two").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"two");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_file_that_cannot_be_put_in_place_leaves_nothing_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        // A folder stands where the file should go: nothing can be moved over it.
        let path = dir.path().join("z.pdf");
        std::fs::create_dir(&path).unwrap();
        std::fs::write(path.join("kept"), b"kept").unwrap();
        assert!(save(&path, b"one").is_err());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read(path.join("kept")).unwrap(), b"kept");
    }
}
