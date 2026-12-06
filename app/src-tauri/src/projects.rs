//! Projects (books, exhibitions, photo stories): the calls the Projects tab makes. Each
//! version of a project is a document changed by batches of ops, one revision each,
//! kept with the library (`c1index::projects`). Nothing here reaches the catalog.

use std::sync::Arc;

use c1index::edits::now_ms;
use c1index::projects::{DocView, ProjectPhoto, ProjectUpdate};
use c1projects::history::Batch;
use c1projects::{Op, Project, ProjectId, SectionId, Slot, SlotId, SlotKind, VersionId};
use tauri::State;

use crate::{App, Session, text_of};

/// Runs `work` on the open session off the async runtime: a change waits for the disk.
async fn blocking<T: Send + 'static>(
    app: State<'_, App>,
    work: impl FnOnce(&Session) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let s: Arc<Session> = app.session()?;
    tauri::async_runtime::spawn_blocking(move || work(&s).map_err(text_of)).await.map_err(|e| e.to_string())?
}

/// Every project, the one changed last first.
#[tauri::command]
pub(crate) async fn project_list(app: State<'_, App>) -> Result<Vec<Project>, String> {
    blocking(app, |s| s.library.projects().list()).await
}

/// A new project with one version, empty but for one section.
#[tauri::command]
pub(crate) async fn project_create(app: State<'_, App>, name: String) -> Result<Project, String> {
    blocking(app, move |s| s.library.projects().create(&name, now_ms())).await
}

/// Renames a project, changes its note or the version it opens on, or a version's name,
/// status or note. None of it is part of a version's history.
#[tauri::command]
pub(crate) async fn project_update(
    app: State<'_, App>,
    id: ProjectId,
    update: ProjectUpdate,
) -> Result<Project, String> {
    blocking(app, move |s| s.library.projects().update(id, update, now_ms())).await
}

/// Deletes a project with every version and all their history.
#[tauri::command]
pub(crate) async fn project_delete(app: State<'_, App>, id: ProjectId) -> Result<(), String> {
    blocking(app, move |s| s.library.projects().delete(id)).await
}

#[tauri::command]
pub(crate) async fn project_get(app: State<'_, App>, id: ProjectId) -> Result<Project, String> {
    blocking(app, move |s| s.library.projects().project(id)).await
}

/// A version's document at its head.
#[tauri::command]
pub(crate) async fn project_doc(app: State<'_, App>, version: VersionId) -> Result<DocView, String> {
    blocking(app, move |s| s.library.projects().doc(version)).await
}

/// Applies `ops` to a version as one revision, called `label`. Batches with the same
/// `coalesce` key that follow one another closely (a drag, typing) join into one. A
/// batch that fails changes nothing.
#[tauri::command]
pub(crate) async fn project_edit(
    app: State<'_, App>,
    version: VersionId,
    ops: Vec<Op>,
    label: String,
    coalesce: Option<String>,
) -> Result<DocView, String> {
    blocking(app, move |s| s.library.projects().edit(version, Batch { ops, label, coalesce, at: now_ms() })).await
}

#[tauri::command]
pub(crate) async fn project_undo(app: State<'_, App>, version: VersionId) -> Result<DocView, String> {
    blocking(app, move |s| s.library.projects().undo(version)).await
}

#[tauri::command]
pub(crate) async fn project_redo(app: State<'_, App>, version: VersionId) -> Result<DocView, String> {
    blocking(app, move |s| s.library.projects().redo(version)).await
}

/// What became of the photos `keys` (missing, trashed, hidden, …), with their rows.
#[tauri::command]
pub(crate) async fn project_photos(app: State<'_, App>, keys: Vec<String>) -> Result<Vec<ProjectPhoto>, String> {
    blocking(app, move |s| s.library.project_photos(&keys)).await
}

/// Where photos added to a version also go in its sequence: a section, after a slot of it
/// (at its start for none).
#[derive(serde::Deserialize)]
pub(crate) struct Place {
    section: SectionId,
    after: Option<SlotId>,
}

/// Adds the photos at `rows` (from the grid) to a version's pool, and with `to`, each
/// in a slot of its own to the sequence, in the order given: one revision.
#[tauri::command]
pub(crate) async fn project_add_rows(
    app: State<'_, App>,
    version: VersionId,
    rows: Vec<u64>,
    to: Option<Place>,
) -> Result<DocView, String> {
    blocking(app, move |s| {
        let photos = s.library.photo_refs(&rows)?;
        let count = photos.len();
        let mut ops = Vec::new();
        if let Some(Place { section, after }) = to {
            let slots =
                photos.iter().map(|p| Slot { id: SlotId::new(), kind: SlotKind::photo(&p.key), note: String::new() });
            ops.push(Op::InsertSlots { section, after, slots: slots.collect() });
        }
        ops.insert(0, Op::AddPhotos { photos });
        let label = format!("Add {count} photo{}", if count == 1 { "" } else { "s" });
        s.library.projects().edit(version, Batch { ops, label, coalesce: None, at: now_ms() })
    })
    .await
}
