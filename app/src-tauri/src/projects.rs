//! Projects (books, exhibitions, photo stories): the calls the Projects tab makes. Each
//! version of a project is a document changed by batches of ops, one revision each,
//! kept with the library (`c1index::projects`). Nothing here reaches the catalog.

use std::sync::Arc;

use anyhow::{Context, bail};
use c1index::edits::now_ms;
use c1index::projects::{DocView, PhotoUsage, PoolEdit, PoolEdited, ProjectPhoto, ProjectUpdate, Scope};
use c1projects::history::Batch;
use c1projects::{Op, Project, ProjectId, SectionId, Slot, SlotId, SlotKind, Status, VersionId};
use serde_json::Value;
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
    blocking(app, move |s| {
        if update.version.as_ref().is_some_and(|v| v.status == Some(Status::Unknown)) {
            bail!("not a status this build knows");
        }
        s.library.projects().update(id, update, now_ms())
    })
    .await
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

/// Applies `ops` to a version as one revision, called `label`. Batches of the same kind
/// (`coalesce`: `note`, `drag`) on the same slots that follow one another closely join
/// into one. A batch that fails changes nothing. The ops are read strictly (see
/// [`strict_ops`]): only a stored history reads an unknown op as one a newer build wrote.
#[tauri::command]
pub(crate) async fn project_edit(
    app: State<'_, App>,
    version: VersionId,
    ops: Vec<Value>,
    label: String,
    coalesce: Option<String>,
) -> Result<DocView, String> {
    let ops = strict_ops(ops).map_err(text_of)?;
    blocking(app, move |s| s.library.projects().edit(version, Batch { ops, label, coalesce, at: now_ms() })).await
}

/// The ops the window sent, read strictly: an op or slot kind this build does not know,
/// or a field an op does not have (a misspelt `afer` would otherwise read as no `after`),
/// is an error that names it.
fn strict_ops(sent: Vec<Value>) -> anyhow::Result<Vec<Op>> {
    sent.into_iter()
        .enumerate()
        .map(|(i, value)| {
            let op: Op = serde_json::from_value(value.clone()).with_context(|| format!("op {i} does not read"))?;
            if !op.is_known() {
                bail!("op {i} is not one this build knows: {value}");
            }
            if let Some(field) = unknown_field(&value, &serde_json::to_value(&op)?) {
                bail!("op {i} has no field {field}: {value}");
            }
            Ok(op)
        })
        .collect()
}

/// The first field `sent` has that `read` (the same value read, then written back) has
/// not, as a path.
fn unknown_field(sent: &Value, read: &Value) -> Option<String> {
    match (sent, read) {
        (Value::Object(sent), Value::Object(read)) => sent.iter().find_map(|(name, value)| match read.get(name) {
            None => Some(name.clone()),
            Some(back) => unknown_field(value, back).map(|inner| format!("{name}.{inner}")),
        }),
        (Value::Array(sent), Value::Array(read)) => sent.iter().zip(read).find_map(|(s, r)| unknown_field(s, r)),
        _ => None,
    }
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
/// (at its start for none), or onto a photo slot, as its alternates.
#[derive(serde::Deserialize)]
pub(crate) struct Place {
    section: SectionId,
    after: Option<SlotId>,
    #[serde(default)]
    onto: Option<SlotId>,
}

/// Adds the photos at `rows` (from the grid) to a version's pool, and with `to`, each in a
/// slot of its own to the sequence, in the order given, or as alternates of one slot: one
/// revision. The pools of the other versions `scope` reaches (the project's default
/// scope for none) take the photos too, one revision each; their sequences do not.
#[tauri::command]
pub(crate) async fn project_add_rows(
    app: State<'_, App>,
    version: VersionId,
    rows: Vec<u64>,
    to: Option<Place>,
    scope: Option<Scope>,
) -> Result<PoolEdited, String> {
    blocking(app, move |s| {
        let book = s.library.projects();
        let photos = s.library.photo_refs(&rows)?;
        let count = photos.len();
        let mut then = Vec::new();
        match to {
            Some(Place { onto: Some(id), .. }) => {
                // Those already in its stack stay where they are.
                let doc = book.doc(version)?.doc;
                let stack: Vec<&str> = doc.sequence.slot(id).map(|s| s.kind.keys().collect()).unwrap_or_default();
                let new = photos.iter().filter(|p| !stack.contains(&p.key.as_str()));
                then.extend(new.map(|p| Op::AddAlternate { id, key: p.key.clone() }));
            }
            Some(Place { section, after, .. }) => {
                let slots = photos.iter().map(|p| Slot {
                    id: SlotId::new(),
                    kind: SlotKind::photo(&p.key),
                    note: String::new(),
                });
                then.push(Op::InsertSlots { section, after, slots: slots.collect() });
            }
            None => {}
        }
        let scope = match scope {
            Some(scope) => scope,
            None => book.project(book.doc(version)?.project)?.meta.pool_scope.into(),
        };
        let label = format!("Add {count} photo{}", if count == 1 { "" } else { "s" });
        let ops = vec![Op::AddPhotos { photos }];
        book.edit_many(PoolEdit { source: version, scope, ops, then, overwrite: false, label, at: now_ms() })
    })
    .await
}

/// Changes the pool of a version (adds, takes out or notes photos) and of the other
/// versions `scope` reaches, one revision in each version that changes. A photo a
/// version's sequence uses stays in its pool, and a note that differs from this version's
/// before is left as it is, unless `overwrite`: each version's outcome says which.
#[tauri::command]
pub(crate) async fn project_pool_edit(
    app: State<'_, App>,
    version: VersionId,
    scope: Scope,
    ops: Vec<Value>,
    label: String,
    overwrite: Option<bool>,
) -> Result<PoolEdited, String> {
    let ops = strict_ops(ops).map_err(text_of)?;
    blocking(app, move |s| {
        let edit = PoolEdit {
            source: version,
            scope,
            ops,
            then: Vec::new(),
            overwrite: overwrite.unwrap_or(false),
            label,
            at: now_ms(),
        };
        s.library.projects().edit_many(edit)
    })
    .await
}

/// A new version of a project: a copy of `version` as it is now, called `name`, with the
/// same slot ids. The project opens on it from now on.
#[derive(serde::Serialize)]
pub(crate) struct Forked {
    project: Project,
    version: VersionId,
}

#[tauri::command]
pub(crate) async fn project_fork(app: State<'_, App>, version: VersionId, name: String) -> Result<Forked, String> {
    blocking(app, move |s| {
        let book = s.library.projects();
        let (project, id) = book.fork(version, None, &name, now_ms())?;
        let project =
            book.update(project.id, ProjectUpdate { current: Some(id), ..ProjectUpdate::default() }, now_ms())?;
        Ok(Forked { project, version: id })
    })
    .await
}

/// How each photo pooled in any version of a project is used across its versions.
#[tauri::command]
pub(crate) async fn project_usage(app: State<'_, App>, id: ProjectId) -> Result<Vec<PhotoUsage>, String> {
    blocking(app, move |s| s.library.projects().usage(id)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const SLOT: &str = "5b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e";
    const SECTION: &str = "0c9e2b1a-1111-4a43-9a0c-7d1b2a3c4d5e";

    #[test]
    fn ops_from_the_window_are_read_strictly() {
        let good = json!({"op": "move_slots", "ids": [SLOT], "section": SECTION, "after": null});
        let insert = json!({"op": "insert_slots", "section": SECTION,
            "slots": [{"id": SLOT, "kind": {"type": "text", "text": "Title"}, "note": ""}]});
        assert_eq!(strict_ops(vec![good.clone(), insert]).unwrap().len(), 2);
        let error = |ops: Vec<Value>| strict_ops(ops).unwrap_err().to_string();
        assert!(error(vec![good.clone(), json!({"op": "move_slot", "ids": []})]).contains("op 1 is not one"));
        let video = json!({"op": "set_kind", "id": SLOT, "kind": {"type": "video"}});
        assert!(error(vec![video]).contains("not one this build knows"));
        let typo = json!({"op": "move_slots", "ids": [SLOT], "section": SECTION, "afer": SLOT});
        assert!(error(vec![typo]).contains("no field afer"));
        let deep = json!({"op": "insert_slots", "section": SECTION,
            "slots": [{"id": SLOT, "kind": {"type": "text", "txt": "Title"}}]});
        assert!(error(vec![deep]).contains("no field slots.kind.txt"));
    }
}
