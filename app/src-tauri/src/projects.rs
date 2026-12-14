//! Projects (books, exhibitions, photo stories): the calls the Projects tab makes. Each
//! version of a project is a document changed by batches of ops, one revision each,
//! kept with the library (`c1index::projects`). Nothing here reaches the catalog.

use std::sync::Arc;

use anyhow::{Context, bail};
use c1index::edits::now_ms;
use c1index::library::{AlbumPlan, AlbumQueued, AlbumTarget, BookPhoto};
use c1index::projects::{
    At, ComparedAt, Comparison, DocView, EditionInfo, EditionLayout, EditionView, Glance, HistoryPage, HistoryView,
    PhotoUsage, PoolEdit, PoolEdited, ProjectPhoto, ProjectUpdate, SESSION_REVISIONS_PAGE, Scope, SessionRange,
    SessionRevisions, Timeline, TimelineQuery, VersionCard,
};
use c1projects::book::Action;
use c1projects::edition::{EditionId, EditionKind, PageDefault, Template};
use c1projects::history::{Batch, Rev};
use c1projects::overlay::Change;
use c1projects::walls::{self, NewWall};
use c1projects::{Op, Project, ProjectId, SectionId, Slot, SlotId, SlotKind, Status, VersionId};
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

use crate::{App, Session, text, text_of};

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
pub(crate) fn unknown_field(sent: &Value, read: &Value) -> Option<String> {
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

/// A new version of a project, with the same slot ids as the one it came from, and the
/// project now opening on it.
#[derive(serde::Serialize)]
pub(crate) struct Forked {
    project: Project,
    version: VersionId,
}

/// A new version: a copy of `version` as it is now, or as it was at the revision `rev`
/// ("Branch from here" in its history). The project opens on it.
#[tauri::command]
pub(crate) async fn project_fork(
    app: State<'_, App>,
    version: VersionId,
    name: String,
    rev: Option<Rev>,
) -> Result<Forked, String> {
    blocking(app, move |s| forked(s, version, rev, &name, None)).await
}

/// A photo slot and the photo of its stack to show.
#[derive(serde::Deserialize)]
pub(crate) struct Pick {
    slot: SlotId,
    key: String,
}

/// A new version with alternates promoted: a copy of `version` as it is now in which each
/// slot of `picks` shows the photo picked, as its first revision (one undo there shows the
/// version it came from). The project opens on it.
#[tauri::command]
pub(crate) async fn project_promote(
    app: State<'_, App>,
    version: VersionId,
    name: String,
    picks: Vec<Pick>,
) -> Result<Forked, String> {
    blocking(app, move |s| {
        let ops: Vec<Op> = picks.into_iter().map(|p| Op::Choose { id: p.slot, key: p.key }).collect();
        let n = ops.len();
        let label = format!("Promote {n} alternate{}", if n == 1 { "" } else { "s" });
        let then = (!ops.is_empty()).then(|| Batch { ops, label, coalesce: None, at: now_ms() });
        forked(s, version, None, &name, then)
    })
    .await
}

fn forked(
    s: &Session,
    version: VersionId,
    rev: Option<Rev>,
    name: &str,
    then: Option<Batch>,
) -> anyhow::Result<Forked> {
    let book = s.library.projects();
    let (project, id) = book.fork_with(version, rev, name, then, now_ms())?;
    let project = book.update(project.id, ProjectUpdate { current: Some(id), ..ProjectUpdate::default() }, now_ms())?;
    Ok(Forked { project, version: id })
}

/// Deletes a version and all its history; the project is left with one at least.
#[tauri::command]
pub(crate) async fn project_delete_version(app: State<'_, App>, version: VersionId) -> Result<Project, String> {
    blocking(app, move |s| s.library.projects().delete_version(version, now_ms())).await
}

/// A version's history: its revisions (label, time, name) that `page` asks for (every one
/// for none), oldest first, and its head.
#[tauri::command]
pub(crate) async fn project_history(
    app: State<'_, App>,
    version: VersionId,
    page: Option<HistoryPage>,
) -> Result<HistoryView, String> {
    blocking(app, move |s| s.library.projects().history_page(version, &page.unwrap_or_default())).await
}

/// Makes a version as it was at the revision `rev` the one shown, as a new revision called
/// `label` on its head: nothing is deleted, and one undo goes back. Nothing is made when the
/// version is like that already (the view's revision stays).
#[tauri::command]
pub(crate) async fn project_restore(
    app: State<'_, App>,
    version: VersionId,
    rev: Rev,
    label: String,
) -> Result<DocView, String> {
    blocking(app, move |s| s.library.projects().restore_to(version, rev, &label, now_ms())).await
}

/// A page of a version's History: its sessions of work, newest first, each with what it
/// changed (see `c1index::projects::timeline`).
#[tauri::command]
pub(crate) async fn project_timeline(
    app: State<'_, App>,
    version: VersionId,
    query: Option<TimelineQuery>,
) -> Result<Timeline, String> {
    blocking(app, move |s| s.library.projects().timeline(version, &query.unwrap_or_default())).await
}

/// The edits of sessions of a version's History, oldest first, at most `limit` of each (the
/// newest below each range's `before`): what a session opened lists.
#[tauri::command]
pub(crate) async fn project_session_revisions(
    app: State<'_, App>,
    version: VersionId,
    ranges: Vec<SessionRange>,
    limit: Option<usize>,
) -> Result<Vec<SessionRevisions>, String> {
    let limit = limit.unwrap_or(SESSION_REVISIONS_PAGE);
    blocking(app, move |s| s.library.projects().session_revisions(version, &ranges, limit)).await
}

/// The sequence at a revision at a glance, with its photos as the library has them.
#[derive(serde::Serialize)]
pub(crate) struct Glanced {
    #[serde(flatten)]
    glance: Glance,
    shown: Vec<ProjectPhoto>,
}

/// A version's sequence at up to 8 revisions, at a glance: its first `tiles` photos (with
/// their rows, for the thumbnails) and how many there are.
#[tauri::command]
pub(crate) async fn project_glances(
    app: State<'_, App>,
    version: VersionId,
    revs: Vec<Rev>,
    tiles: usize,
) -> Result<Vec<Glanced>, String> {
    blocking(app, move |s| {
        let glances = s.library.projects().glances(version, &revs, tiles)?;
        glances
            .into_iter()
            .map(|glance| Ok(Glanced { shown: s.library.project_photos(&glance.keys)?, glance }))
            .collect()
    })
    .await
}

/// Two versions, each at a revision (its head for none), and what `b` has that `a` has not.
#[tauri::command]
pub(crate) async fn project_compare_at(app: State<'_, App>, a: At, b: At) -> Result<Comparison, String> {
    blocking(app, move |s| s.library.projects().compare_at(a, b)).await
}

/// A version as a card, with its first photos as the library has them.
#[derive(serde::Serialize)]
pub(crate) struct Card {
    #[serde(flatten)]
    card: VersionCard,
    shown: Vec<ProjectPhoto>,
}

/// Every version of a project as a card: name, status, origin, when made and last changed,
/// and its first `tiles` photos.
#[tauri::command]
pub(crate) async fn project_version_cards(
    app: State<'_, App>,
    id: ProjectId,
    tiles: usize,
) -> Result<Vec<Card>, String> {
    blocking(app, move |s| {
        let cards = s.library.projects().version_cards(id, tiles)?;
        cards.into_iter().map(|card| Ok(Card { shown: s.library.project_photos(&card.glance.keys)?, card })).collect()
    })
    .await
}

/// A version as it was at the revision `rev`, to look at; its head stays.
#[tauri::command]
pub(crate) async fn project_doc_at(app: State<'_, App>, version: VersionId, rev: Rev) -> Result<DocView, String> {
    blocking(app, move |s| s.library.projects().doc_at(version, rev)).await
}

/// Names a revision, to find it again (a blank name takes it off). Not undone. Answers
/// with that revision as the history lists it now, and the head.
#[tauri::command]
pub(crate) async fn project_name_revision(
    app: State<'_, App>,
    version: VersionId,
    rev: Rev,
    name: Option<String>,
) -> Result<HistoryView, String> {
    blocking(app, move |s| {
        let book = s.library.projects();
        book.name_revision(version, rev, name)?;
        let page = HistoryPage { after: rev.checked_sub(1), before: Some(rev + 1), ..HistoryPage::default() };
        book.history_page(version, &page)
    })
    .await
}

/// Two versions at their heads, and what `b` has that `a` has not, change by change.
#[tauri::command]
pub(crate) async fn project_compare(app: State<'_, App>, a: VersionId, b: VersionId) -> Result<Comparison, String> {
    blocking(app, move |s| s.library.projects().compare(a, b)).await
}

/// Makes in `target` the changes `keys` (from `project_compare`, or `project_compare_at`
/// with `target` at its head as `a`) that `source` has, as one revision: one undo takes them
/// back. `source` is a version at its head, or as it was at a past revision (of `target`
/// itself, too). `seen`: the comparison's `heads`. An error (`CHANGED_SINCE`) when a version
/// at its head changed since: the window compares again. `label` names the revision; for
/// none, "Bring N changes from “<version>”".
#[tauri::command]
pub(crate) async fn project_cherry_pick(
    app: State<'_, App>,
    target: VersionId,
    source: At,
    seen: (ComparedAt, ComparedAt),
    keys: Vec<String>,
    label: Option<String>,
) -> Result<DocView, String> {
    blocking(app, move |s| {
        let book = s.library.projects();
        let label = match label.filter(|l| !l.trim().is_empty()) {
            Some(label) => label,
            None => {
                let project = book.project(book.doc(source.version)?.project)?;
                let name = project
                    .versions
                    .iter()
                    .find(|v| v.id == source.version)
                    .map(|v| v.meta.name.clone())
                    .unwrap_or_default();
                let n = keys.len();
                format!("Bring {n} change{} from “{name}”", if n == 1 { "" } else { "s" })
            }
        };
        book.cherry_pick_at(target, source, &seen, &keys, label, now_ms())
    })
    .await
}

/// How each photo pooled in any version of a project is used across its versions.
#[tauri::command]
pub(crate) async fn project_usage(app: State<'_, App>, id: ProjectId) -> Result<Vec<PhotoUsage>, String> {
    blocking(app, move |s| s.library.projects().usage(id)).await
}

/// The source can be written an album's order: else nothing is exported.
fn ordered(s: &Session) -> anyhow::Result<()> {
    if !s.source.capabilities().ordered_albums {
        let format = s.source.info().compatibility.format;
        bail!("{} keeps no order of an album's photos that this build can write ({format})", s.source.wording().name);
    }
    Ok(())
}

/// What exporting `version` as an album to `target` would do (to the album it was
/// exported to last, for none): the photos added, taken out (if the user agrees), left out
/// and why, and the variants of one image that share a place.
#[tauri::command]
pub(crate) async fn project_album_plan(
    app: State<'_, App>,
    version: VersionId,
    target: Option<AlbumTarget>,
) -> Result<AlbumPlan, String> {
    blocking(app, move |s| s.library.project_album_plan(version, target.as_ref(), &s.source.info().id)).await
}

/// Queues the export `project_album_plan` showed: the album made (or picked), the photos
/// put in, those `remove` names taken out (the plan's, as confirmed; refused when the album
/// changed since), the order, and with `captions` the slots' notes as captions. All or
/// nothing. Written with the other queued edits (the Write window, or autosave).
#[tauri::command]
pub(crate) async fn project_album_queue(
    app: State<'_, App>,
    version: VersionId,
    target: AlbumTarget,
    remove: Option<Vec<String>>,
    captions: bool,
) -> Result<AlbumQueued, String> {
    blocking(app, move |s| {
        ordered(s)?;
        s.touched();
        s.library.project_album_queue(version, &target, s.source.as_ref(), remove.as_deref(), captions, now_ms())
    })
    .await
}

/// An album's photos in the order the source shows them by hand, by row (those the
/// library does not have left out), and whether it is sorted by hand.
#[derive(serde::Serialize)]
pub(crate) struct AlbumOrderView {
    manual: bool,
    sort: String,
    rows: Vec<u64>,
}

/// Read from the source itself, as it is now: what an export wrote, once written.
#[tauri::command]
pub(crate) async fn album_order(app: State<'_, App>, album: String) -> Result<AlbumOrderView, String> {
    blocking(app, move |s| {
        ordered(s)?;
        let order = s.source.album_order(&c1model::CollectionId(album))?;
        let keys: Vec<String> = order.photos.iter().map(|p| p.key()).collect();
        let rows = s.library.project_photos(&keys)?.into_iter().filter_map(|p| p.row).collect();
        Ok(AlbumOrderView { manual: order.manual, sort: order.sort, rows })
    })
    .await
}

/// A project's editions (its books), oldest first; their changes against the story counted
/// for those laying out `count` (every one for none).
#[tauri::command]
pub(crate) async fn project_editions(
    app: State<'_, App>,
    id: ProjectId,
    count: Option<VersionId>,
) -> Result<Vec<EditionInfo>, String> {
    blocking(app, move |s| s.library.projects().editions(id, count)).await
}

/// A new book of a project (or walls, as `kind` says), laying out `version` (the current
/// one for none); walls start `like` that one.
#[tauri::command]
pub(crate) async fn project_edition_create(
    app: State<'_, App>,
    id: ProjectId,
    name: String,
    version: Option<VersionId>,
    kind: Option<EditionKind>,
    like: Option<NewWall>,
) -> Result<EditionView, String> {
    let (kind, like) = (kind.unwrap_or_default(), like.unwrap_or_default());
    blocking(app, move |s| s.library.projects().create_edition_of(id, &name, version, kind, &like, now_ms())).await
}

/// A copy of an edition as it is now, called `name`, with a history of its own from there.
#[tauri::command]
pub(crate) async fn project_edition_duplicate(
    app: State<'_, App>,
    edition: EditionId,
    name: String,
) -> Result<EditionView, String> {
    blocking(app, move |s| s.library.projects().duplicate_edition(edition, &name, now_ms())).await
}

/// Renames an edition: not part of its history.
#[tauri::command]
pub(crate) async fn project_edition_rename(
    app: State<'_, App>,
    edition: EditionId,
    name: String,
) -> Result<EditionView, String> {
    blocking(app, move |s| s.library.projects().rename_edition(edition, &name)).await
}

/// Deletes an edition and all its history.
#[tauri::command]
pub(crate) async fn project_edition_delete(app: State<'_, App>, edition: EditionId) -> Result<(), String> {
    blocking(app, move |s| s.library.projects().delete_edition(edition, now_ms())).await
}

/// An edition laid out from its version's sequence and what it pins: a book's spreads, or
/// an exhibition's walls with the photos' shapes as the library has them.
#[tauri::command]
pub(crate) async fn project_edition_layout(app: State<'_, App>, edition: EditionId) -> Result<EditionLayout, String> {
    blocking(app, move |s| s.library.projects().edition_layout(edition, &|keys| s.library.shapes(keys))).await
}

/// Makes the window's `actions` in an edition as one revision called `label` (a run of
/// frame drags or crop changes joins into one). All or nothing. The actions are read
/// strictly, as ops are (see [`strict_ops`]). A caption set to the source's own follows
/// the source again.
#[tauri::command]
pub(crate) async fn project_edition_act(
    app: State<'_, App>,
    edition: EditionId,
    actions: Vec<Value>,
    label: String,
) -> Result<EditionView, String> {
    blocking(app, move |s| {
        let projects = s.library.projects();
        if projects.edition_kind(edition)? == EditionKind::Walls {
            let actions: Vec<walls::Action> = strict(actions)?;
            return projects.act_walls(edition, &actions, label, now_ms(), &|keys| s.library.shapes(keys));
        }
        let actions = strict_actions(actions)?;
        if let [Action::SetCaption { slot, text }] = actions.as_slice() {
            return s.library.edition_caption(edition, *slot, text.clone(), now_ms());
        }
        projects.act(edition, &actions, label, now_ms())
    })
    .await
}

/// The actions the window sent, read strictly: an unknown action, or a field one does not
/// have, is an error that names it.
fn strict<A: serde::de::DeserializeOwned + serde::Serialize>(sent: Vec<Value>) -> anyhow::Result<Vec<A>> {
    sent.into_iter()
        .enumerate()
        .map(|(i, value)| {
            let action: A =
                serde_json::from_value(value.clone()).with_context(|| format!("action {i} does not read"))?;
            if let Some(field) = unknown_field(&value, &serde_json::to_value(&action)?) {
                bail!("action {i} has no field {field}: {value}");
            }
            Ok(action)
        })
        .collect()
}

/// A book's actions, read strictly ([`strict`]); a template or layout this build does not
/// know is an error too.
fn strict_actions(sent: Vec<Value>) -> anyhow::Result<Vec<Action>> {
    let actions: Vec<Action> = strict(sent)?;
    for (i, action) in actions.iter().enumerate() {
        match action {
            Action::SetTemplate { template: Template::Unknown, .. }
            | Action::SetLayout { template: Some(Template::Unknown), .. } => {
                bail!("action {i}: not a template this build knows");
            }
            Action::SetDefaultLayout { layout: PageDefault::Unknown } => {
                bail!("action {i}: not a default layout this build knows");
            }
            _ => {}
        }
    }
    Ok(actions)
}

/// Makes an edition's `change` (an order of its own, or a slot it leaves out) in the story
/// of the version it lays out instead, and drops it from the edition: one revision in the
/// version and one in the edition (and one in each other book whose pages anchored to a slot
/// that leaves the story move to its neighbour), all called `label`. Read strictly.
#[tauri::command]
pub(crate) async fn project_edition_apply_to_story(
    app: State<'_, App>,
    edition: EditionId,
    change: Value,
    label: String,
) -> Result<EditionView, String> {
    let change = strict_change(change).map_err(text_of)?;
    blocking(app, move |s| s.library.projects().apply_to_story(edition, &change, label, now_ms())).await
}

/// A change the window sent back, read strictly.
fn strict_change(sent: Value) -> anyhow::Result<Change> {
    let change: Change = serde_json::from_value(sent.clone()).context("the change does not read")?;
    if let Some(field) = unknown_field(&sent, &serde_json::to_value(&change)?) {
        bail!("the change has no field {field}: {sent}");
    }
    Ok(change)
}

#[tauri::command]
pub(crate) async fn project_edition_undo(app: State<'_, App>, edition: EditionId) -> Result<EditionView, String> {
    blocking(app, move |s| s.library.projects().undo_edition(edition)).await
}

#[tauri::command]
pub(crate) async fn project_edition_redo(app: State<'_, App>, edition: EditionId) -> Result<EditionView, String> {
    blocking(app, move |s| s.library.projects().redo_edition(edition)).await
}

/// The photos `keys` as a book needs them: shape, size, caption and subject.
#[tauri::command]
pub(crate) async fn project_book_photos(app: State<'_, App>, keys: Vec<String>) -> Result<Vec<BookPhoto>, String> {
    blocking(app, move |s| s.library.book_photos(&keys)).await
}

/// Writes a slot's caption in an edition to its photo as the caption in the source,
/// queued with the other edits, and lets the edition follow the source again.
#[tauri::command]
pub(crate) async fn project_edition_caption_to_source(
    app: State<'_, App>,
    edition: EditionId,
    slot: SlotId,
) -> Result<EditionView, String> {
    blocking(app, move |s| {
        s.touched();
        s.library.caption_to_source(edition, slot, now_ms())
    })
    .await
}

/// Asks for the folder a book is exported to, with the system's dialog.
#[tauri::command]
pub(crate) async fn project_export_pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_title("Export to a folder").blocking_pick_folder();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// Writes the book `edition` into the folder `dir` as an online zine, a print file and a
/// booklet file (`c1publish`), with its pictures cut from the large previews the window
/// shows. The export is built beside the folder and put in it when whole. A folder that
/// holds anything an export did not make is refused, and one that holds another book's
/// export is, unless `replace`.
#[tauri::command]
pub(crate) async fn project_edition_export(
    app: State<'_, App>,
    edition: EditionId,
    dir: String,
    replace: bool,
    options: c1publish::Options,
) -> Result<c1publish::Report, String> {
    blocking(app, move |s| {
        let dir = std::path::Path::new(&dir);
        if !dir.is_absolute() {
            bail!("Pick a folder to export to.");
        }
        let made = s.library.book_publication(edition)?;
        let mut picture = |key: &str| -> anyhow::Result<Option<c1image::RgbImage>> {
            let Some(row) = s.library.project_photos(&[key.to_owned()])?.first().and_then(|p| p.row) else {
                return Ok(None);
            };
            let Some(id) = s.library.photo_id(row) else { return Ok(None) };
            let Some(large) = s.previews.get(s.source.as_ref(), &id, true)? else { return Ok(None) };
            Ok(Some(c1image::decode(&large.jpeg)?))
        };
        let mut report =
            c1publish::export(&made.publication, dir, &edition.to_string(), replace, &mut picture, options)?;
        report.warnings.splice(0..0, made.warnings);
        Ok(report)
    })
    .await
}

/// The title of the book whose export is in `dir`, when it is not the book `edition`: what
/// the window asks about before replacing it.
#[tauri::command]
pub(crate) fn project_export_holds(dir: String, edition: EditionId) -> Option<String> {
    c1publish::held_by_another(std::path::Path::new(&dir), &edition.to_string())
}

/// Opens a file of an export, or its folder, in the system's viewer. Only a folder an
/// export made, and only the pages it writes.
#[tauri::command]
pub(crate) async fn project_export_open(dir: String, file: Option<String>) -> Result<(), String> {
    let dir = std::path::PathBuf::from(dir);
    if c1publish::holder(&dir).is_none() {
        return Err(format!("{} holds no export.", dir.display()));
    }
    let target = match file {
        None => dir,
        Some(name) if ["index.html", "print.html", "booklet.html"].contains(&name.as_str()) => dir.join(name),
        Some(name) => return Err(format!("{name} is not a page of an export.")),
    };
    crate::events::open_in_system(&target).map_err(|e| format!("Could not open {}: {e}", target.display()))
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

    #[test]
    fn actions_from_the_window_are_read_strictly() {
        let rect = json!({"x": 0.1, "y": 0.1, "w": 0.5, "h": 0.5});
        let good = json!({"action": "move_frame", "spread": SLOT, "frame": SECTION, "rect": rect});
        assert_eq!(strict_actions(vec![good.clone()]).unwrap().len(), 1);
        let error = |a: Vec<Value>| strict_actions(a).unwrap_err().to_string();
        assert!(error(vec![good, json!({"action": "draw_frame"})]).contains("action 1 does not read"));
        let typo = json!({"action": "reset_spread", "spread": SLOT, "sprad": SLOT});
        assert!(error(vec![typo]).contains("no field sprad"));
        let deep = json!({"action": "move_frame", "spread": SLOT, "frame": SECTION,
            "rect": {"x": 0.1, "y": 0.1, "w": 0.5, "h": 0.5, "z": 1}});
        assert!(error(vec![deep]).contains("no field rect.z"));
        let wall = json!({"action": "set_template", "spread": SLOT, "side": "left", "template": "salon"});
        assert!(error(vec![wall]).contains("not a template"));
        let page = json!({"action": "set_layout", "pages": [3], "template": "salon"});
        assert!(error(vec![page]).contains("not a template"));
        let default = json!({"action": "set_default_layout", "layout": "collage"});
        assert!(error(vec![default]).contains("not a default layout"));
        let page = json!({"action": "insert_page", "near": {"type": "slot", "slot": SLOT}, "place": "after",
            "kind": "blank"});
        let out = json!({"action": "follow_story", "change": {"type": "left_out", "slot": SLOT}});
        assert_eq!(strict_actions(vec![page, out]).unwrap().len(), 2);
        let typo = json!({"action": "move_local", "slots": [SLOT], "anchor": SLOT, "place": "after", "side": "x"});
        assert!(error(vec![typo]).contains("no field side"));
        let pairs = json!({"action": "set_pairing", "pairing": "one_per_spread"});
        assert!(matches!(strict_actions(vec![pairs]).unwrap()[..], [Action::SetPairing { .. }]));
        assert!(error(vec![json!({"action": "set_pairing", "pairs": "facing"})]).contains("does not read"));
    }

    #[test]
    fn a_change_sent_back_is_read_strictly() {
        let moved = json!({"type": "moved", "slot": SLOT, "anchor": SLOT, "place": "before"});
        assert!(matches!(strict_change(moved).unwrap(), Change::Moved { .. }));
        assert!(strict_change(json!({"type": "left_out", "slot": SLOT, "slott": SLOT})).is_err());
        assert!(strict_change(json!({"type": "repainted"})).is_err());
    }
}
