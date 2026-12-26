//! A book exported to a file: what the Export window asks for. A PDF, or an online zine
//! ([`project_edition_export_zine`]): a folder to put on a site, or one file to send.
//!
//! The window first asks what the export would give ([`project_edition_export_plan`]), then
//! where to save it ([`project_edition_export_pick`]), then for the file
//! ([`project_edition_export`]). Writing reads each photo's large preview, made now if it was
//! never shown, so a first export of a long book takes a while: `edition-export` events say
//! how far it is, and [`project_edition_export_stop`] ends it, leaving no file.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use c1export::Problem;
use c1export_html::{Form, Sharing};
use c1index::library::{ExportPlan, ExportPreset, Finals};
use c1index::previews::Large;
use c1projects::edition::EditionId;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

use crate::{App, events, text, text_of};

/// One export at a time.
static RUNNING: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);
/// The file written last (a zine's page): the only one [`project_edition_export_show`] opens.
static WRITTEN: Mutex<Option<PathBuf>> = Mutex::new(None);
/// The final files plans named, by their tags: the only files whose pictures the window
/// may ask for. Plans made one after another, or at once, only add to it.
static FILES: Mutex<Option<std::collections::HashMap<String, PathBuf>>> = Mutex::new(None);
/// How many are kept: past it, those of older plans are let go.
const FILES_KEPT: usize = 20_000;

/// How far an export is: PDF pages done, of how many.
#[derive(Clone, Copy, Serialize)]
struct ExportProgress {
    done: usize,
    of: usize,
}

/// An export that ended.
#[derive(Serialize)]
pub(crate) struct ExportDone {
    /// The file written; none for an export that was stopped.
    path: Option<String>,
    /// The cover's own file beside it, when it is apart.
    cover: Option<String>,
    bytes: u64,
    /// What was wrong, the worst first.
    problems: Vec<Problem>,
}

/// The font families on this machine, read once a session: what a book's texts can be set in.
#[tauri::command]
pub(crate) async fn fonts() -> Result<Vec<c1export_pdf::text::Family>, String> {
    static FONTS: std::sync::OnceLock<Vec<c1export_pdf::text::Family>> = std::sync::OnceLock::new();
    if let Some(fonts) = FONTS.get() {
        return Ok(fonts.clone());
    }
    let found = tauri::async_runtime::spawn_blocking(c1export_pdf::text::families).await.map_err(text)?;
    Ok(FONTS.get_or_init(|| found).clone())
}

/// What exporting the book `edition` would give, and what is wrong with it:
/// nothing is written.
#[tauri::command]
pub(crate) async fn project_edition_export_plan(
    app: State<'_, App>,
    edition: EditionId,
    preset: ExportPreset,
    finals: Option<Finals>,
) -> Result<ExportPlan, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || {
        let plan = s.library.edition_export_plan(edition, &preset, finals.as_ref()).map_err(text_of)?;
        if let Some(found) = &plan.finals {
            let mut files = FILES.lock().unwrap_or_else(|e| e.into_inner());
            let files = files.get_or_insert_with(Default::default);
            if files.len() + found.files.len() > FILES_KEPT {
                files.clear();
            }
            files.extend(found.files.iter().map(|p| (c1index::library::final_tag(p), p.clone())));
        }
        Ok(plan)
    })
    .await
    .map_err(text)?
}

/// Asks for the folder of a book's final files; none when the user backs out.
#[tauri::command]
pub(crate) async fn project_edition_export_folder(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_title("The book's final files").blocking_pick_folder();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// Asks for the final file of one photo, starting in `folder`; none when the user backs out.
#[tauri::command]
pub(crate) async fn project_edition_export_file(
    app: AppHandle,
    name: String,
    folder: String,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title(format!("The final file of {name}"))
            .set_directory(folder)
            .add_filter("Photos", &["jpg", "jpeg", "tif", "tiff", "png"])
            .blocking_pick_file();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// A small JPEG of the final file a plan named by `tag`.
pub(crate) fn final_thumb(tag: &str) -> Option<Vec<u8>> {
    let path = FILES.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(tag).cloned()?;
    c1index::library::final_thumb(&path)
}

/// Asks where to save a PDF, offered as `name`.pdf; none when the user backs out.
#[tauri::command]
pub(crate) async fn project_edition_export_pick(app: AppHandle, name: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .set_title("Export")
            .set_file_name(format!("{}.pdf", file_name(&name)))
            .add_filter("PDF", &["pdf"])
            .blocking_save_file();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// Writes the book `edition` as a PDF to `path` (an existing file is replaced), with its
/// cover apart also `… cover.pdf` beside it, telling
/// `edition-export` how far it is. A stopped export writes nothing.
#[tauri::command]
pub(crate) async fn project_edition_export(
    handle: AppHandle,
    app: State<'_, App>,
    edition: EditionId,
    preset: ExportPreset,
    finals: Option<Finals>,
    path: String,
) -> Result<ExportDone, String> {
    let s = app.session()?;
    let path = with_extension(PathBuf::from(path), "pdf");
    if preset.cover_apart {
        // Said before the photos are read, not after.
        c1export_pdf::check_cover(&path).map_err(text_of)?;
    }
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
            let _ = handle.emit("edition-export", ExportProgress { done, of });
            !STOP.load(Ordering::SeqCst)
        };
        let Some(written) = s.library.edition_export(edition, &preset, finals.as_ref(), &mut picture, &mut progress)?
        else {
            return Ok(ExportDone { path: None, cover: None, bytes: 0, problems: Vec::new() });
        };
        written.save(&path)?;
        s.log.event(&format!("Exported a book: {}", path.display()), &[]);
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(path.clone());
        Ok(ExportDone {
            path: Some(path.display().to_string()),
            cover: written.cover.is_some().then(|| c1export_pdf::cover_path(&path).display().to_string()),
            bytes: (written.pdf.len() + written.cover.as_ref().map_or(0, Vec::len)) as u64,
            problems: written.problems,
        })
    })
    .await;
    RUNNING.store(false, Ordering::SeqCst);
    done.map_err(text)?.map_err(text_of)
}

/// Asks where to write a zine: a folder for [`Form::Folder`], else a file offered as
/// `name`.html; none when the user backs out.
#[tauri::command]
pub(crate) async fn project_edition_export_pick_zine(
    app: AppHandle,
    name: String,
    form: Form,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = app.dialog().file();
        let picked = match form {
            Form::Folder => {
                dialog.set_title("A folder for the zine: empty, or one it was exported to").blocking_pick_folder()
            }
            Form::OneFile => dialog
                .set_title("Export")
                .set_file_name(format!("{}.html", file_name(&name)))
                .add_filter("Web page", &["html"])
                .blocking_save_file(),
        };
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// Writes the book `edition` as an online zine to `path`: into that folder, or as that
/// file, as `preset.form` says. `edition-export` hears how far it is; a stopped export
/// writes nothing.
#[tauri::command]
pub(crate) async fn project_edition_export_zine(
    handle: AppHandle,
    app: State<'_, App>,
    edition: EditionId,
    preset: ExportPreset,
    finals: Option<Finals>,
    sharing: Sharing,
    path: String,
) -> Result<ExportDone, String> {
    let s = app.session()?;
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("an export is already running".into());
    }
    STOP.store(false, Ordering::SeqCst);
    if preset.form == Form::Folder
        && let Err(e) = c1export_html::check_folder(std::path::Path::new(&path), &edition.to_string())
    {
        RUNNING.store(false, Ordering::SeqCst);
        return Err(text_of(e));
    }
    let done = tauri::async_runtime::spawn_blocking(move || {
        let mut picture = |row: u64| {
            let Some(id) = s.library.photo_id(row) else { return Ok(None) };
            Ok(s.previews.get(s.source.as_ref(), &id, true)?.map(|Large { jpeg, .. }| jpeg))
        };
        let mut progress = |done: usize, of: usize| {
            let _ = handle.emit("edition-export", ExportProgress { done, of });
            !STOP.load(Ordering::SeqCst)
        };
        let Some(zine) =
            s.library.edition_export_zine(edition, &preset, finals.as_ref(), &sharing, &mut picture, &mut progress)?
        else {
            return Ok(ExportDone { path: None, cover: None, bytes: 0, problems: Vec::new() });
        };
        let target = PathBuf::from(path);
        let page = match preset.form {
            Form::Folder => {
                zine.save_folder(&target, &edition.to_string(), sharing.title.trim())?;
                target.join("index.html")
            }
            Form::OneFile => {
                let file = with_extension(target, "html");
                zine.save_file(&file)?;
                file
            }
        };
        s.log.event(&format!("Exported a book as a zine: {}", page.display()), &[]);
        *WRITTEN.lock().unwrap_or_else(|e| e.into_inner()) = Some(page.clone());
        Ok(ExportDone {
            path: Some(page.display().to_string()),
            cover: None,
            bytes: zine.bytes(),
            problems: zine.problems,
        })
    })
    .await;
    RUNNING.store(false, Ordering::SeqCst);
    done.map_err(text)?.map_err(text_of)
}

/// Stops the export that is running, if one is.
#[tauri::command]
pub(crate) fn project_edition_export_stop() {
    STOP.store(true, Ordering::SeqCst);
}

/// Opens the PDF written last in the system's viewer, or with `folder` the folder it is in.
#[tauri::command]
pub(crate) fn project_edition_export_show(folder: bool) -> Result<(), String> {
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

/// `path`, ending in `.extension`.
fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    let has = path.extension().is_some_and(|e| e.eq_ignore_ascii_case(extension));
    if has {
        return path;
    }
    let mut name = path.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(".");
    name.push(extension);
    path.with_file_name(name)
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
    fn a_path_ends_in_its_extension_once() {
        assert_eq!(with_extension("a/Zine".into(), "pdf"), PathBuf::from("a/Zine.pdf"));
        assert_eq!(with_extension("a/Zine.PDF".into(), "pdf"), PathBuf::from("a/Zine.PDF"));
        assert_eq!(with_extension("a/Zine v1.2".into(), "pdf"), PathBuf::from("a/Zine v1.2.pdf"));
        assert_eq!(with_extension("a/Zine".into(), "html"), PathBuf::from("a/Zine.html"));
    }
}
