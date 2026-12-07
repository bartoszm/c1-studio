//! An in-memory source: the reference implementation of the contract, used by tests
//! and by anything that needs a source without a real catalog behind it.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::change::{
    ApplyPlan, ApplyReport, Change, CollectionChange, KeywordRemap, Orders, album_order, apply_ordered_with,
    collection_problem, plan_after_with, plan_with,
};
use crate::photo::{Collection, CollectionId, KeywordNode, Photo, PhotoId, SourceId};
use crate::source::{
    AlbumOrder, Capabilities, Compatibility, Cursor, Field, ImageRef, ImageTier, PhotoSource, Removal, RemoveReport,
    Result, SourceError, SourceEvent, SourceInfo, WriteStatus,
};

#[derive(Default)]
struct State {
    photos: BTreeMap<PhotoId, Photo>,
    collections: Vec<Collection>,
    /// Bumped on every write; the cursor is this number.
    version: u64,
    locked_by: Option<String>,
    /// Collections made so far, for their ids (`m1`, `m2`, ...).
    made: u64,
    removal: Removal,
    /// Albums put in order by hand: their photos as last ordered.
    orders: Orders,
    /// Simulates a source that keeps no album order (`ordered_albums` off).
    unordered: bool,
}

pub struct MemorySource {
    id: SourceId,
    state: Mutex<State>,
}

impl MemorySource {
    pub fn new(id: &str, photos: Vec<Photo>, collections: Vec<Collection>) -> Self {
        let photos = photos.into_iter().map(|p| (p.id.clone(), p)).collect();
        let state = State { photos, collections, removal: Removal::Files, ..State::default() };
        Self { id: SourceId(id.to_owned()), state: Mutex::new(state) }
    }

    /// Deletes for good as `removal` says (dropping photos, by default).
    pub fn set_removal(&self, removal: Removal) {
        self.state.lock().unwrap().removal = removal;
    }

    /// Simulates a source that keeps no order of an album's photos: `SetOrder` is refused.
    pub fn set_ordered_albums(&self, on: bool) {
        self.state.lock().unwrap().unordered = !on;
    }

    /// Simulates another program holding the source open.
    pub fn set_locked(&self, by: Option<&str>) {
        self.state.lock().unwrap().locked_by = by.map(str::to_owned);
    }

    /// Simulates an edit made outside the app, as Capture One itself would.
    pub fn edit_externally(&self, id: &PhotoId, edit: impl FnOnce(&mut Photo)) {
        let mut state = self.state.lock().unwrap();
        if let Some(photo) = state.photos.get_mut(id) {
            edit(photo);
            state.version += 1;
        }
    }

    /// Simulates a photo imported outside the app.
    pub fn add_externally(&self, photo: Photo) {
        let mut state = self.state.lock().unwrap();
        state.photos.insert(photo.id.clone(), photo);
        state.version += 1;
    }

    /// Simulates a photo deleted outside the app.
    pub fn remove_externally(&self, id: &PhotoId) {
        let mut state = self.state.lock().unwrap();
        state.photos.remove(id);
        state.version += 1;
    }

    /// Simulates albums changed outside the app.
    pub fn edit_collections_externally(&self, edit: impl FnOnce(&mut Vec<Collection>)) {
        let mut state = self.state.lock().unwrap();
        edit(&mut state.collections);
        state.version += 1;
    }

    pub fn photo(&self, id: &PhotoId) -> Option<Photo> {
        self.state.lock().unwrap().photos.get(id).cloned()
    }

    pub fn collections(&self) -> Vec<Collection> {
        self.state.lock().unwrap().collections.clone()
    }
}

impl PhotoSource for MemorySource {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: self.id.clone(),
            name: format!("memory · {}", self.id.0),
            version: "1".into(),
            compatibility: Compatibility::tested("in memory"),
        }
    }

    fn capabilities(&self) -> Capabilities {
        // Read once: two guards in one expression would wait on each other.
        let (removes, unordered) = {
            let state = self.state.lock().unwrap();
            (state.removal, state.unordered)
        };
        Capabilities {
            writable: vec![
                Field::Rating,
                Field::Color,
                Field::Keywords,
                Field::Iptc,
                Field::Place,
                Field::Geo,
                Field::Collections,
            ],
            tiers: vec![],
            geo_per_asset: false,
            collections: true,
            rescan: false,
            makes_images: false,
            removes,
            progress: false,
            lists_missing_previews: false,
            ordered_albums: !unordered,
        }
    }

    fn snapshot(&self, since: Option<&Cursor>, sink: &mut dyn FnMut(SourceEvent) -> Result<()>) -> Result<()> {
        let state = self.state.lock().unwrap();
        let cursor = Cursor(state.version.to_string());
        if since == Some(&cursor) {
            sink(SourceEvent::BeginIncremental)?;
            return sink(SourceEvent::End(cursor));
        }
        sink(SourceEvent::BeginFull)?;
        sink(SourceEvent::Collections(state.collections.clone()))?;
        let tree = KeywordNode::tree(state.photos.values().flat_map(|p| &p.keywords));
        sink(SourceEvent::Keywords(tree))?;
        for photo in state.photos.values() {
            sink(SourceEvent::Upsert(Box::new(photo.clone())))?;
        }
        sink(SourceEvent::End(cursor))
    }

    fn image(&self, _id: &PhotoId, _tier: ImageTier) -> Result<Option<ImageRef>> {
        Ok(None)
    }

    fn write_status(&self) -> WriteStatus {
        match &self.state.lock().unwrap().locked_by {
            Some(by) => WriteStatus::Locked { by: by.clone() },
            None => WriteStatus::Ready,
        }
    }

    fn plan(&self, changes: &[Change]) -> Result<ApplyPlan> {
        let state = self.state.lock().unwrap();
        Ok(plan_with(changes, |id| state.photos.get(id)))
    }

    fn plan_after(
        &self,
        remaps: &[KeywordRemap],
        collections: &[CollectionChange],
        changes: &[Change],
    ) -> Result<ApplyPlan> {
        let state = self.state.lock().unwrap();
        Ok(plan_after_with(&state.photos, &state.collections, remaps, collections, changes))
    }

    fn check_collection(&self, earlier: &[CollectionChange], change: &CollectionChange) -> Result<Option<String>> {
        let state = self.state.lock().unwrap();
        if state.unordered && matches!(change, CollectionChange::SetOrder { .. }) {
            return Ok(Some("this source keeps no order of an album's photos".into()));
        }
        let mut albums = state.collections.clone();
        drop(state);
        for c in earlier {
            c.apply_to(&mut albums);
        }
        Ok(collection_problem(&albums, change))
    }

    fn album_order(&self, id: &CollectionId) -> Result<AlbumOrder> {
        let state = self.state.lock().unwrap();
        if !state.collections.iter().any(|c| c.id == *id) {
            return Err(SourceError::NotFound(format!("album {}", id.0)));
        }
        let manual = state.orders.contains_key(id);
        let sort = if manual { "manual" } else { "id" }.to_owned();
        Ok(AlbumOrder { manual, sort, photos: album_order(&state.photos, &state.orders, id) })
    }

    fn apply(&self, plan: &ApplyPlan) -> Result<ApplyReport> {
        let mut guard = self.state.lock().unwrap();
        let state = &mut *guard;
        if let Some(by) = &state.locked_by {
            return Err(SourceError::Locked { by: by.clone() });
        }
        if state.unordered && plan.collections.iter().any(|c| matches!(c, CollectionChange::SetOrder { .. })) {
            return Err(SourceError::Unsupported("album order"));
        }
        // Collections made here get the source's own ids, as a real source's would.
        let made = &mut state.made;
        let applied = apply_ordered_with(&mut state.photos, &mut state.collections, &mut state.orders, plan, || {
            *made += 1;
            CollectionId(format!("m{made}"))
        })?;
        state.version += 1;
        Ok(ApplyReport { applied, backup: None, warnings: Vec::new() })
    }

    fn remove(&self, photos: &[PhotoId]) -> Result<RemoveReport> {
        let mut state = self.state.lock().unwrap();
        if let Some(by) = &state.locked_by {
            return Err(SourceError::Locked { by: by.clone() });
        }
        if state.removal == Removal::None {
            return Err(SourceError::Unsupported("deleting photos"));
        }
        let mut report = RemoveReport::default();
        for id in photos {
            let Some(asset) = state.photos.get(id).map(|p| p.asset.clone()) else {
                report.failed.push((id.clone(), "not in the source".into()));
                continue;
            };
            match state.removal {
                Removal::None | Removal::Files => {
                    state.photos.remove(id);
                }
                Removal::MarksTrashed => {
                    for photo in state.photos.values_mut().filter(|p| p.asset == asset) {
                        photo.trashed = true;
                    }
                }
            }
            report.removed.push(id.clone());
        }
        if !report.removed.is_empty() {
            state.version += 1;
        }
        Ok(report)
    }
}
