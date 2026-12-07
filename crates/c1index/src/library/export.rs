//! A project's version exported as an album of its source: the photos the version shows,
//! in its order. What would change is planned first ([`Library::project_album_plan`]);
//! then the album is made or picked, photos put in and (if the user agrees) taken out, the
//! order set and, if asked, the slots' notes written as captions, all queued as other
//! edits are ([`Library::project_album_queue`]): they reach the source with the next
//! write, which waits while Capture One has the catalog open.

use std::collections::{HashMap, HashSet};

use anyhow::bail;
use c1model::change::{collection_problem, membership_problem};
use c1model::{CollectionChange, CollectionId, CollectionKind, Op, PhotoId, PhotoSource, SourceId};
use c1projects::{AlbumExport, SlotKind, VersionId};
use serde::{Deserialize, Serialize};

use super::{Library, QueryOptions, Sort};
use crate::filter::{Bin, Filter, Hidden, Trashed};
use crate::projects::{PhotoState, VersionUpdate};

/// Where a version goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlbumTarget {
    /// A new album, at the top level (no parent) or in a group or project.
    New { name: String, parent: Option<String> },
    /// An album there already: the one the version was exported to, or another.
    Album { id: String },
}

/// A photo the plan names.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlanPhoto {
    pub key: String,
    /// Its row, for its thumbnail; none when the library no longer has it.
    pub row: Option<u64>,
    pub name: String,
}

/// A photo of the version left out of the album, and why.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Skipped {
    pub photo: PlanPhoto,
    pub why: PhotoState,
}

/// The album a version was exported to, as it is found now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Remembered {
    /// Its id now, when it is still the album exported to: the same id at the same path. One
    /// the app made comes back under the source's own id once written, found by its path
    /// (the one album there). None when it is not found so: deleted, renamed or moved since
    /// (or its number given to another album); the user chooses again.
    pub id: Option<String>,
    /// Its path when exported.
    pub path: String,
    pub at: i64,
}

/// What exporting a version to an album would do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlbumPlan {
    /// The album the version would go to: none for a new one, or when nothing is picked
    /// (no target given, and none remembered).
    pub album: Option<String>,
    /// Its path ("Trips / Japan"); a new one's as it would be. Empty when nothing is picked.
    pub path: String,
    pub new: bool,
    /// The album the version was exported to last, in this source.
    pub remembered: Option<Remembered>,
    /// The photos the album holds afterwards, in the version's order: each photo slot's
    /// chosen photo. Placeholders and texts have none.
    pub order: Vec<PlanPhoto>,
    /// Put into the album.
    pub add: Vec<PlanPhoto>,
    /// In the album and nowhere in the version: taken out only if the user says so (and
    /// these, by key, are what [`Library::project_album_queue`] is given). Left in, they go
    /// after the version's photos. A photo of the version left out of the export (`skipped`)
    /// is never among them: it stays where it is.
    pub remove: Vec<PlanPhoto>,
    /// In the album and in the version.
    pub kept: usize,
    /// The version's photos left out: missing, in the source's trash or the app's, or
    /// offline.
    pub skipped: Vec<Skipped>,
    /// Pairs of photos of the version that are variants of one image (asset): the source
    /// keeps one place for both, where the first goes.
    pub shared: Vec<(String, String)>,
    /// Photos whose slot's note would be written as their caption: the note differs from the
    /// caption they have.
    pub notes: usize,
    /// Of `notes`, the photos that have a caption of their own, which it would replace.
    pub notes_replace: usize,
    /// Photos whose slot's note is their caption already: nothing written.
    pub notes_same: usize,
}

/// What [`Library::project_album_queue`] queued.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AlbumQueued {
    /// The album, by the id the queue knows it by (`new:…` for one made here).
    pub album: String,
    pub path: String,
    pub added: usize,
    pub removed: usize,
    /// Photos in the order set.
    pub ordered: usize,
    pub captions: usize,
}

/// The photo slots of a version in order: each one's chosen photo with the slot's note,
/// a photo once (where it first comes).
fn chosen(doc: &c1projects::Doc) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    doc.sequence
        .slots()
        .filter_map(|slot| match &slot.kind {
            SlotKind::Photo { chosen, .. } if !chosen.is_empty() => Some((chosen.clone(), slot.note.trim().to_owned())),
            _ => None,
        })
        .filter(|(key, _)| seen.insert(key.clone()))
        .collect()
}

/// The planned export, with what queuing it needs besides.
struct Planned {
    plan: AlbumPlan,
    /// The photos of `order`: (row, id, the caption to write: the slot's note where it
    /// differs from the photo's caption, else empty).
    order: Vec<(u64, PhotoId, String)>,
    /// Rows of `remove`.
    remove: Vec<u64>,
    project: c1projects::ProjectId,
}

impl Library {
    /// What exporting `version` to `target` would do, in the source `source`. With no
    /// target, to the album the version was exported to last, if it is still there.
    pub fn project_album_plan(
        &self,
        version: VersionId,
        target: Option<&AlbumTarget>,
        source: &SourceId,
    ) -> anyhow::Result<AlbumPlan> {
        Ok(self.plan_album(version, target, source)?.plan)
    }

    fn plan_album(
        &self,
        version: VersionId,
        target: Option<&AlbumTarget>,
        source: &SourceId,
    ) -> anyhow::Result<Planned> {
        let view = self.projects().doc(version)?;
        let project = self.projects().project(view.project)?;
        let meta = project
            .versions
            .iter()
            .find(|v| v.id == version)
            .map(|v| v.meta.clone())
            .ok_or_else(|| anyhow::anyhow!("the project has no version {version}"))?;
        let albums = self.collections()?;
        let usable = |c: &&c1model::Collection| c.kind == CollectionKind::Album && !c.system;
        let remembered = meta.export_to(&source.0).map(|e| {
            // The same album: its id at its path. An id alone could be another album's now
            // (the source can give a deleted album's number to the next one made).
            let found = albums.iter().filter(usable).find(|c| c.id.0 == e.album && c.path == e.path).or_else(|| {
                // Made here and written since: back under the source's own id, at its path.
                let made = CollectionId(e.album.clone()).local_uuid().is_some();
                let at: Vec<_> = albums.iter().filter(usable).filter(|c| c.path == e.path).collect();
                if made && at.len() == 1 { Some(at[0]) } else { None }
            });
            Remembered { id: found.map(|c| c.id.0.clone()), path: e.path.clone(), at: e.at }
        });

        let (album, path, new) = match target {
            Some(AlbumTarget::New { name, parent }) => {
                let name = name.trim();
                if name.is_empty() {
                    bail!("the new album has no name");
                }
                let parent = match parent {
                    Some(id) => Some(
                        albums
                            .iter()
                            .find(|c| c.id.0 == *id)
                            .ok_or_else(|| anyhow::anyhow!("the group the album goes in is gone"))?,
                    ),
                    None => None,
                };
                if let Some(p) = parent
                    && (!matches!(p.kind, CollectionKind::Group | CollectionKind::Project) || p.system)
                {
                    bail!("“{}” cannot hold albums", p.path);
                }
                let path = match parent {
                    Some(p) => format!("{} / {name}", p.path),
                    None => name.to_owned(),
                };
                (None, path, true)
            }
            Some(AlbumTarget::Album { id }) => {
                let Some(c) = albums.iter().find(|c| c.id.0 == *id) else { bail!("the album is gone") };
                if c.system {
                    bail!("“{}” is the source's own album: nothing is exported to it", c.path);
                }
                if let Some(why) = membership_problem(&albums, &c.id) {
                    bail!("{why}");
                }
                (Some(id.clone()), c.path.clone(), false)
            }
            None => match remembered.as_ref().and_then(|r| r.id.clone()) {
                Some(id) => {
                    let path = albums.iter().find(|c| c.id.0 == id).map(|c| c.path.clone()).unwrap_or_default();
                    (Some(id), path, false)
                }
                None => (None, String::new(), false),
            },
        };

        let wanted = chosen(&view.doc);
        let keys: Vec<String> = wanted.iter().map(|(k, _)| k.clone()).collect();
        let states = self.project_photos(&keys)?;
        let rows: Vec<u64> = states.iter().filter_map(|p| p.row).collect();
        let mut photos = HashMap::new();
        self.store.photos(&rows, |row, photo| {
            photos.insert(row, photo);
        })?;
        let mut order = Vec::new();
        let mut plan_order = Vec::new();
        let mut skipped = Vec::new();
        let mut assets: HashMap<String, String> = HashMap::new();
        let mut shared = Vec::new();
        let (mut notes, mut notes_replace, mut notes_same) = (0, 0, 0);
        for ((key, note), state) in wanted.iter().zip(&states) {
            let found = state.row.and_then(|row| Some((row, photos.get(&row)?)));
            let name = state.name.clone().or_else(|| view.doc.pooled(key).map(|e| e.photo.name.clone()));
            let item = PlanPhoto { key: key.clone(), row: state.row, name: name.unwrap_or_else(|| key.clone()) };
            let Some((row, photo)) = found.filter(|_| matches!(state.state, PhotoState::Ok | PhotoState::Hidden))
            else {
                let why = if found.is_none() { PhotoState::Missing } else { state.state };
                skipped.push(Skipped { photo: item, why });
                continue;
            };
            if photo.id.source != *source {
                skipped.push(Skipped { photo: item, why: PhotoState::Missing });
                continue;
            }
            match assets.get(&photo.asset.0) {
                Some(first) => shared.push((first.clone(), item.name.clone())),
                None => {
                    assets.insert(photo.asset.0.clone(), item.name.clone());
                }
            }
            let caption = photo.iptc.description.as_deref().map(str::trim).unwrap_or("");
            let write = if note.is_empty() {
                String::new()
            } else if note == caption {
                notes_same += 1;
                String::new()
            } else {
                notes += 1;
                if !caption.is_empty() {
                    notes_replace += 1;
                }
                note.clone()
            };
            order.push((row, photo.id.clone(), write));
            plan_order.push(item);
        }

        // Who is in the album now, the edits queued for it included.
        let members: Vec<u64> = match &album {
            Some(id) => {
                let filter = Filter {
                    collections_any: vec![id.clone()],
                    trashed: Trashed::Include,
                    hidden: Hidden::Include,
                    bin: Bin::Include,
                    ..Filter::default()
                };
                self.query(&filter, &QueryOptions { sort: Sort::Row, ..QueryOptions::default() })?.rows
            }
            None => Vec::new(),
        };
        let member: HashSet<u64> = members.iter().copied().collect();
        // Every photo the version names, exported or not: none of them is taken out.
        let named: HashSet<u64> = rows.iter().copied().collect();
        let add: Vec<PlanPhoto> = plan_order
            .iter()
            .zip(&order)
            .filter(|(_, (row, ..))| !member.contains(row))
            .map(|(p, _)| p.clone())
            .collect();
        let kept = order.len() - add.len();
        let remove_rows: Vec<u64> = members.iter().copied().filter(|row| !named.contains(row)).collect();
        let mut names = HashMap::new();
        self.store.photos(&remove_rows, |row, photo| {
            names.insert(row, (photo.id.key(), photo.file.name));
        })?;
        let remove = remove_rows
            .iter()
            .filter_map(|row| {
                let (key, name) = names.get(row)?.clone();
                Some(PlanPhoto { key, row: Some(*row), name })
            })
            .collect();
        let plan = AlbumPlan {
            album,
            path,
            new,
            remembered,
            order: plan_order,
            add,
            remove,
            kept,
            skipped,
            shared,
            notes,
            notes_replace,
            notes_same,
        };
        Ok(Planned { plan, order, remove: remove_rows, project: view.project })
    }

    /// Queues the export [`Library::project_album_plan`] plans: the album made (for a new
    /// one), the version's photos put into it, the photos `remove` names taken out (the
    /// plan's `remove`, as the user confirmed it: refused if the album no longer has just
    /// those), then its order set; and with `captions`, each photo's slot note written as
    /// its caption (description) where it differs. The album is remembered as the
    /// version's for the source. Nothing reaches the source until the queue is written.
    ///
    /// All or nothing: everything is checked first (the target, that `source` keeps an
    /// album's order and takes this one), and should queuing still fail half way, what was
    /// queued is taken back, so trying again makes no second album. An order queued
    /// earlier for the album is dropped only once the new one is queued.
    pub fn project_album_queue(
        &self,
        version: VersionId,
        target: &AlbumTarget,
        source: &dyn PhotoSource,
        remove: Option<&[String]>,
        captions: bool,
        at: i64,
    ) -> anyhow::Result<AlbumQueued> {
        let sid = source.info().id;
        let Planned { plan, order, remove: remove_rows, project } = self.plan_album(version, Some(target), &sid)?;
        if order.is_empty() {
            bail!("the version has no photos to put in an album");
        }
        if !source.capabilities().ordered_albums {
            bail!("{} keeps no order of an album's photos that can be written", source.info().name);
        }
        let out: Vec<u64> = match remove {
            None => Vec::new(),
            Some(keys) => {
                let asked: HashSet<&str> = keys.iter().map(String::as_str).collect();
                let planned: HashSet<&str> = plan.remove.iter().map(|p| p.key.as_str()).collect();
                if asked != planned {
                    bail!("the album changed since the plan was made: look at what would be taken out again");
                }
                remove_rows
            }
        };

        // Every album change, checked before any is queued: by the library, and by the
        // source after what is queued already.
        let (album, mut create) = match (target, &plan.album) {
            (AlbumTarget::New { name, parent }, _) => {
                let id = super::new_collection_id();
                let create = CollectionChange::Create {
                    id: id.clone(),
                    name: name.trim().to_owned(),
                    kind: CollectionKind::Album,
                    parent: parent.clone().map(CollectionId),
                    rule: None,
                };
                (id, Some(create))
            }
            (_, Some(id)) => (CollectionId(id.clone()), None),
            (_, None) => bail!("no album to export to"),
        };
        let photos: Vec<PhotoId> = order.iter().map(|(_, id, _)| id.clone()).collect();
        let ordered = photos.len();
        let set = CollectionChange::SetOrder { id: album.clone(), photos };
        let queued = self.collection_changes()?;
        let mut earlier: Vec<CollectionChange> = queued.iter().map(|(_, q)| q.change.clone()).collect();
        let mut albums = self.collections()?;
        for change in create.iter().chain([&set]) {
            let label = change.label(&albums);
            if let Some(why) = collection_problem(&albums, change) {
                bail!("{label}: {why}");
            }
            if let Some(why) = source.check_collection(&earlier, change)? {
                bail!("{label}: {why}");
            }
            change.apply_to(&mut albums);
            earlier.push(change.clone());
        }
        let old: Vec<u64> = queued
            .iter()
            .filter(|(_, q)| matches!(&q.change, CollectionChange::SetOrder { id, .. } if *id == album))
            .map(|(seq, _)| *seq)
            .collect();

        let adding: HashSet<&str> = plan.add.iter().map(|p| p.key.as_str()).collect();
        let into: HashSet<u64> =
            order.iter().filter(|(_, id, _)| adding.contains(id.key().as_str())).map(|(r, ..)| *r).collect();
        let out: HashSet<u64> = out.into_iter().collect();
        let notes: HashMap<u64, String> = order
            .iter()
            .filter(|(_, _, note)| captions && !note.is_empty())
            .map(|(row, _, note)| (*row, note.clone()))
            .collect();
        let rows: Vec<u64> = order.iter().map(|(row, ..)| *row).chain(out.iter().copied()).collect();

        let mut made: Vec<u64> = Vec::new();
        let mut undo: Vec<(u64, Op)> = Vec::new();
        let mut step = || -> anyhow::Result<()> {
            if let Some(create) = create.take() {
                made.push(self.change_collection(create)?);
            }
            if !into.is_empty() || !out.is_empty() || !notes.is_empty() {
                undo = self.edit_photos(&rows, |row, photo| {
                    let mut ops = Vec::new();
                    if into.contains(&row) {
                        ops.push(Op::AddToCollection { collection: album.clone() });
                    }
                    if out.contains(&row) {
                        ops.push(Op::RemoveFromCollection { collection: album.clone() });
                    }
                    if let Some(note) = notes.get(&row) {
                        let mut value = photo.iptc.clone();
                        value.description = Some(note.clone());
                        ops.push(Op::SetIptc { base: photo.iptc.clone(), value });
                    }
                    Ok(ops)
                })?;
            }
            made.push(self.change_collection(set.clone())?);
            Ok(())
        };
        if let Err(e) = step() {
            self.take_back(&made, &undo);
            return Err(e);
        }
        let captioned = undo.iter().filter(|(_, op)| matches!(op, Op::SetIptc { .. })).count();
        // One order per album in the queue: the new one, now that it is there.
        for seq in old {
            self.undo_collection(seq)?;
        }
        let export = AlbumExport { source: sid.0.clone(), album: album.0.clone(), path: plan.path.clone(), at };
        let remember = VersionUpdate { id: version, export: Some(export), ..VersionUpdate::default() };
        self.projects().update(
            project,
            crate::projects::ProjectUpdate { version: Some(remember), ..Default::default() },
            at,
        )?;
        Ok(AlbumQueued {
            album: album.0,
            path: plan.path,
            added: into.len(),
            removed: out.len(),
            ordered,
            captions: captioned,
        })
    }

    /// Takes back what a failed export queued: its photo edits, then its album changes.
    fn take_back(&self, made: &[u64], undo: &[(u64, Op)]) {
        if !undo.is_empty() {
            let rows: Vec<u64> = undo.iter().map(|(row, _)| *row).collect::<HashSet<_>>().into_iter().collect();
            let _ = self.edit_photos(&rows, |row, _| {
                Ok(undo.iter().filter(|(r, _)| *r == row).map(|(_, op)| op.clone()).collect())
            });
        }
        for &seq in made.iter().rev() {
            let _ = self.undo_collection(seq);
        }
    }
}
