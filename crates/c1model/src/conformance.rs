//! Checks every [`PhotoSource`] implementation must pass.
//!
//! Each check returns the list of violations it found; empty means conformant. A source
//! crate calls these from its own tests against a real (or fixture) instance.

use std::collections::HashSet;

use crate::change::{Change, CollectionChange, Op};
use crate::photo::{CollectionId, Photo, PhotoId};
use crate::source::{Cursor, Field, ImageTier, PhotoSource, Removal, SourceError, SourceEvent, WriteStatus};

/// Collects a full snapshot, checking event order along the way.
pub fn collect(source: &dyn PhotoSource) -> Result<(Vec<Photo>, Vec<String>), SourceError> {
    let mut photos = Vec::new();
    let mut problems = Vec::new();
    let mut began = false;
    let mut ended = false;
    source.snapshot(None, &mut |event| {
        if ended {
            problems.push("event after End".to_owned());
        }
        match event {
            SourceEvent::BeginFull | SourceEvent::BeginIncremental => {
                if began {
                    problems.push("Begin sent twice".to_owned());
                }
                began = true;
            }
            _ if !began => problems.push("event before Begin".to_owned()),
            SourceEvent::Upsert(photo) => photos.push(*photo),
            SourceEvent::End(_) => ended = true,
            _ => {}
        }
        Ok(())
    })?;
    if !ended {
        problems.push("snapshot did not send End".to_owned());
    }
    Ok((photos, problems))
}

/// Snapshot shape, id hygiene and image lookups.
pub fn check_read(source: &dyn PhotoSource) -> Vec<String> {
    let (photos, mut problems) = match collect(source) {
        Ok(result) => result,
        Err(e) => return vec![format!("snapshot failed: {e}")],
    };
    let me = source.info().id;
    let mut seen = HashSet::new();
    for photo in &photos {
        if photo.id.source != me {
            problems.push(format!("{} carries another source's id", photo.id));
        }
        if !seen.insert(photo.id.clone()) {
            problems.push(format!("{} sent twice", photo.id));
        }
        if let Some(rating) = photo.rating
            && !(1..=5).contains(&rating)
        {
            problems.push(format!("{} has rating {rating}; use None for unrated", photo.id));
        }
    }
    for tier in source.capabilities().tiers {
        for photo in photos.iter().take(5) {
            if let Err(e) = source.image(&photo.id, tier) {
                problems.push(format!("image({}, {tier:?}) failed: {e}", photo.id));
            }
        }
    }
    problems
}

/// Round-trips a rating change on `probe`, then checks conflict detection. Leaves the
/// photo as it found it. Skipped (no problems) when the source cannot write ratings.
pub fn check_write(source: &dyn PhotoSource, probe: &PhotoId) -> Vec<String> {
    if !source.capabilities().can_write(Field::Rating) || source.write_status() != WriteStatus::Ready {
        return Vec::new();
    }
    let mut problems = Vec::new();
    let current =
        |source: &dyn PhotoSource| -> Option<Photo> { collect(source).ok()?.0.into_iter().find(|p| &p.id == probe) };
    let Some(before) = current(source) else {
        return vec![format!("probe {probe} not in snapshot")];
    };
    let target = if before.rating == Some(5) { Some(4) } else { Some(5) };
    let set = |base, value| Change { photo: probe.clone(), op: Op::SetRating { base, value } };

    // 1. A plain write lands.
    match source.plan(&[set(before.rating, target)]) {
        Ok(plan) if plan.apply.len() == 1 => {
            if let Err(e) = source.apply(&plan) {
                problems.push(format!("apply failed: {e}"));
            }
        }
        Ok(plan) => problems.push(format!("expected 1 change to apply, plan was {plan:?}")),
        Err(e) => problems.push(format!("plan failed: {e}")),
    }
    if current(source).map(|p| p.rating) != Some(target) {
        problems.push("rating did not change after apply".to_owned());
    }

    // 2. Writing the same value again is a no-op, not a conflict.
    match source.plan(&[set(before.rating, target)]) {
        Ok(plan) if plan.no_ops.len() == 1 => {}
        other => problems.push(format!("re-plan of an applied change should be a no-op: {other:?}")),
    }

    // 3. A change based on a value the source no longer holds is a conflict.
    // The source now holds `target` (4 or 5); claim it held 1 and ask for 2.
    match source.plan(&[set(Some(1), Some(2))]) {
        Ok(plan) if plan.conflicts.len() == 1 => {}
        other => problems.push(format!("stale base should conflict: {other:?}")),
    }

    // Restore.
    if let Ok(plan) = source.plan(&[set(target, before.rating)]) {
        let _ = source.apply(&plan);
    }
    problems
}

/// Incremental snapshots: asked again with the cursor it just gave, an unchanged source
/// sends `BeginIncremental` then `End`; after a rating write to `probe`, a snapshot from the
/// earlier cursor either starts over (`BeginFull`) or carries the probe and no other photo.
/// Leaves the probe as it found it. The write half is skipped when ratings cannot be written.
pub fn check_incremental(source: &dyn PhotoSource, probe: &PhotoId) -> Vec<String> {
    let mut problems = Vec::new();
    let run = |since: Option<&Cursor>| -> Result<Vec<SourceEvent>, SourceError> {
        let mut events = Vec::new();
        source.snapshot(since, &mut |e| {
            events.push(e);
            Ok(())
        })?;
        Ok(events)
    };
    let end = |events: &[SourceEvent]| match events.last() {
        Some(SourceEvent::End(c)) => Some(c.clone()),
        _ => None,
    };
    let first = match run(None) {
        Ok(events) => events,
        Err(e) => return vec![format!("snapshot failed: {e}")],
    };
    let Some(cursor) = end(&first) else {
        return vec!["snapshot did not end with End".to_owned()];
    };
    match run(Some(&cursor)) {
        Ok(events) if matches!(events.as_slice(), [SourceEvent::BeginIncremental, SourceEvent::End(_)]) => {}
        Ok(events) => problems.push(format!("unchanged source should send BeginIncremental, End; sent {events:?}")),
        Err(e) => problems.push(format!("incremental snapshot failed: {e}")),
    }
    if !source.capabilities().can_write(Field::Rating) || source.write_status() != WriteStatus::Ready {
        return problems;
    }
    let Some(before) = first.iter().find_map(|e| match e {
        SourceEvent::Upsert(p) if &p.id == probe => Some(p.rating),
        _ => None,
    }) else {
        problems.push(format!("probe {probe} not in snapshot"));
        return problems;
    };
    let target = if before == Some(5) { Some(4) } else { Some(5) };
    let set = |base, value| Change { photo: probe.clone(), op: Op::SetRating { base, value } };
    if let Err(e) = source.plan(&[set(before, target)]).and_then(|plan| source.apply(&plan)) {
        problems.push(format!("write failed: {e}"));
        return problems;
    }
    match run(Some(&cursor)) {
        Ok(events) => {
            let full = matches!(events.first(), Some(SourceEvent::BeginFull));
            let upserts: Vec<&Photo> = events
                .iter()
                .filter_map(|e| match e {
                    SourceEvent::Upsert(p) => Some(&**p),
                    _ => None,
                })
                .collect();
            match upserts.iter().find(|p| &p.id == probe) {
                Some(p) if p.rating != target => problems.push("changed probe sent with the old rating".to_owned()),
                Some(_) => {}
                None => problems.push("changed probe missing from the snapshot after a write".to_owned()),
            }
            if !full && upserts.iter().any(|p| &p.id != probe) {
                problems.push("incremental snapshot sent photos that did not change".to_owned());
            }
            if !full && events.iter().any(|e| matches!(e, SourceEvent::Delete(_))) {
                problems.push("incremental snapshot deleted photos after a rating write".to_owned());
            }
        }
        Err(e) => problems.push(format!("snapshot after a write failed: {e}")),
    }
    if let Ok(plan) = source.plan(&[set(target, before)]) {
        let _ = source.apply(&plan);
    }
    problems
}

/// Backups: after a rating write to `probe`, restoring the newest backup made before it
/// brings the old rating back, and the restore itself returns a backup of the state it
/// replaced. Skipped (no problems) when the source keeps no backups or cannot write ratings.
/// Leaves the probe as it found it.
pub fn check_backup(source: &dyn PhotoSource, probe: &PhotoId) -> Vec<String> {
    if !source.capabilities().can_write(Field::Rating) || source.write_status() != WriteStatus::Ready {
        return Vec::new();
    }
    let rating = |source: &dyn PhotoSource| -> Option<Option<u8>> {
        collect(source).ok()?.0.into_iter().find(|p| &p.id == probe).map(|p| p.rating)
    };
    let Some(before) = rating(source) else {
        return vec![format!("probe {probe} not in snapshot")];
    };
    let target = if before == Some(5) { Some(4) } else { Some(5) };
    let set = |base, value| Change { photo: probe.clone(), op: Op::SetRating { base, value } };
    let report = match source.plan(&[set(before, target)]).and_then(|plan| source.apply(&plan)) {
        Ok(report) => report,
        Err(e) => return vec![format!("write failed: {e}")],
    };
    let backups = match source.backups() {
        Ok(b) => b,
        Err(e) => return vec![format!("backups() failed: {e}")],
    };
    let mut problems = Vec::new();
    if backups.is_empty() {
        if report.backup.is_some() {
            problems.push("apply reported a backup that backups() does not list".to_owned());
        }
        if let Ok(plan) = source.plan(&[set(target, before)]) {
            let _ = source.apply(&plan);
        }
        return problems;
    }
    if backups.windows(2).any(|w| w[0].created_ms < w[1].created_ms) {
        problems.push("backups() is not newest first".to_owned());
    }
    match source.restore(&backups[0].id) {
        Ok(undo) => {
            if rating(source) != Some(before) {
                problems.push("restoring the newest backup did not bring the old rating back".to_owned());
            }
            match source.backups() {
                Ok(list) if list.iter().any(|b| b.id == undo.id) => {}
                Ok(_) => problems.push("the backup made before restoring is not listed".to_owned()),
                Err(e) => problems.push(format!("backups() failed after restore: {e}")),
            }
        }
        Err(e) => {
            problems.push(format!("restore failed: {e}"));
            if let Ok(plan) = source.plan(&[set(target, before)]) {
                let _ = source.apply(&plan);
            }
        }
    }
    problems
}

/// Capabilities match what the source does: [`PhotoSource::rescan`] succeeds exactly when
/// `capabilities().rescan` says it can, [`PhotoSource::missing_previews`] exactly when
/// `capabilities().lists_missing_previews` does (and agrees with
/// [`PhotoSource::has_image`]: [`check_missing_previews`]), and [`PhotoSource::progress`]
/// is `None` once a snapshot has finished, and all along for a source whose
/// `capabilities().progress` is false (it is not asked). A source that can rescan is asked
/// to, so its next snapshot reads its files again (and is then taken).
pub fn check_capabilities(source: &dyn PhotoSource) -> Vec<String> {
    let mut problems = Vec::new();
    let can = source.capabilities().rescan;
    match (can, source.rescan()) {
        (true, Err(e)) => problems.push(format!("capabilities().rescan is true, but rescan() failed: {e}")),
        (false, Ok(())) => problems.push("rescan() succeeded, but capabilities().rescan is false".to_owned()),
        (false, Err(SourceError::Unsupported(_))) | (true, Ok(())) => {}
        (false, Err(e)) => problems.push(format!("rescan() without the capability is not Unsupported: {e}")),
    }
    let listed = match (source.capabilities().lists_missing_previews, source.missing_previews()) {
        (true, Ok(listed)) => Some(listed),
        (true, Err(e)) => {
            problems.push(format!("capabilities().lists_missing_previews is true, but missing_previews() failed: {e}"));
            None
        }
        (false, Ok(_)) => {
            problems
                .push("missing_previews() succeeded, but capabilities().lists_missing_previews is false".to_owned());
            None
        }
        (false, Err(SourceError::Unsupported(_))) => None,
        (false, Err(e)) => {
            problems.push(format!("missing_previews() without the capability is not Unsupported: {e}"));
            None
        }
    };
    let quiet = !source.capabilities().progress;
    let mut told = None;
    let mut sent = Vec::new();
    let snapshot = source.snapshot(None, &mut |event| {
        if quiet && told.is_none() {
            told = source.progress();
        }
        if let SourceEvent::Upsert(photo) = event {
            sent.push(photo.id);
        }
        Ok(())
    });
    if let Err(e) = snapshot {
        problems.push(format!("snapshot failed: {e}"));
    }
    if let Some(p) = told {
        problems.push(format!("progress() during a snapshot, but capabilities().progress is false: {p:?}"));
    }
    if let Some(p) = source.progress() {
        problems.push(format!("progress() after the snapshot ended: {p:?}"));
    }
    if let Some(listed) = listed {
        problems.extend(check_missing_previews(source, &listed, &sent));
    }
    problems
}

/// How many photos [`check_missing_previews`] asks about one by one, of those listed and
/// of the rest: enough to catch a source whose list and `has_image` disagree, and cheap
/// on a catalog of 100,000.
const PREVIEW_SAMPLE: usize = 25;

/// [`PhotoSource::missing_previews`] (`listed`) agrees with [`PhotoSource::has_image`]:
/// every photo listed is the source's own, and a sample of them, spread over the list,
/// has no [`ImageTier::Preview`]; a sample of the photos the snapshot `sent` that are not
/// listed has one.
pub fn check_missing_previews(source: &dyn PhotoSource, listed: &[PhotoId], sent: &[PhotoId]) -> Vec<String> {
    let mut problems = Vec::new();
    let own = source.info().id;
    if let Some(stranger) = listed.iter().find(|id| id.source != own) {
        problems.push(format!("missing_previews() lists {stranger}, which is not the source's"));
    }
    let sample = |ids: &[&PhotoId]| -> Vec<PhotoId> {
        ids.iter().step_by(ids.len().div_ceil(PREVIEW_SAMPLE).max(1)).map(|&id| id.clone()).collect()
    };
    for id in sample(&listed.iter().collect::<Vec<_>>()) {
        match source.has_image(&id, ImageTier::Preview) {
            Ok(false) => {}
            Ok(true) => problems.push(format!("missing_previews() lists {id}, but has_image() finds its preview")),
            Err(e) => problems.push(format!("has_image() of {id}, listed without a preview, failed: {e}")),
        }
    }
    let listed: HashSet<&PhotoId> = listed.iter().collect();
    for id in sample(&sent.iter().filter(|id| !listed.contains(id)).collect::<Vec<_>>()) {
        match source.has_image(&id, ImageTier::Preview) {
            Ok(true) => {}
            Ok(false) => problems.push(format!("{id} has no preview, but missing_previews() leaves it out")),
            Err(e) => problems.push(format!("has_image() of {id} failed: {e}")),
        }
    }
    problems
}

/// Deleting for good, which takes `probe` for good (use a copy): [`PhotoSource::remove`]
/// is `Unsupported` exactly when `capabilities().removes` is [`Removal::None`]; an id the
/// source does not have lands in `failed`, not in an error; and the next snapshot drops
/// `probe` ([`Removal::Files`]) or sends it trashed, with every variant of its asset
/// ([`Removal::MarksTrashed`]).
pub fn check_remove(source: &dyn PhotoSource, probe: &PhotoId) -> Vec<String> {
    let mut problems = Vec::new();
    let removes = source.capabilities().removes;
    let stranger = PhotoId::new(&source.info().id, "no-such-photo");
    let report = match (removes, source.remove(std::slice::from_ref(&stranger))) {
        (Removal::None, Err(SourceError::Unsupported(_))) => return problems,
        (Removal::None, other) => {
            return vec![format!("remove() without capabilities().removes is not Unsupported: {other:?}")];
        }
        (_, Err(e)) => return vec![format!("remove() of an unknown photo failed: {e}")],
        (_, Ok(report)) => report,
    };
    if !report.removed.is_empty() || report.failed.iter().map(|(id, _)| id).ne([&stranger]) {
        problems.push(format!("an unknown photo should be the only one failed: {report:?}"));
    }
    let (before, _) = match collect(source) {
        Ok(result) => result,
        Err(e) => return vec![format!("snapshot failed: {e}")],
    };
    let Some(asset) = before.iter().find(|p| &p.id == probe).map(|p| p.asset.clone()) else {
        return vec![format!("{probe} is not in the source")];
    };
    match source.remove(std::slice::from_ref(probe)) {
        Ok(report) if report.removed != [probe.clone()] => {
            problems.push(format!("remove() did not report {probe} removed: {report:?}"));
        }
        Ok(_) => {}
        Err(e) => return vec![format!("remove() failed: {e}")],
    }
    let (after, _) = match collect(source) {
        Ok(result) => result,
        Err(e) => return vec![format!("snapshot after remove failed: {e}")],
    };
    match removes {
        Removal::Files if after.iter().any(|p| &p.id == probe) => {
            problems.push(format!("{probe} is still there after remove()"));
        }
        Removal::MarksTrashed => {
            for photo in after.iter().filter(|p| p.asset == asset && !p.trashed) {
                problems.push(format!("{} is not trashed after remove() of {probe}", photo.id));
            }
        }
        _ => {}
    }
    problems
}

/// Album order, on `album`, an album of the source with two members or more, each of its
/// own asset (a source may keep the order per asset). A source without
/// `capabilities().ordered_albums` refuses [`CollectionChange::SetOrder`] when it is checked
/// and answers [`PhotoSource::album_order`] with `Unsupported`. One with it, ready to write,
/// takes the album's order reversed, and reads it back so, shown by hand; then one member
/// listed alone, which goes first while the others keep their order. Puts the order back as
/// it found it (the album stays sorted by hand).
pub fn check_album_order(source: &dyn PhotoSource, album: &CollectionId) -> Vec<String> {
    let order = |photos: Vec<PhotoId>| CollectionChange::SetOrder { id: album.clone(), photos };
    if !source.capabilities().ordered_albums {
        let mut problems = Vec::new();
        match source.check_collection(&[], &order(Vec::new())) {
            Ok(Some(_)) => {}
            other => problems.push(format!("SetOrder without capabilities().ordered_albums is not refused: {other:?}")),
        }
        match source.album_order(album) {
            Err(SourceError::Unsupported(_)) => {}
            other => problems.push(format!("album_order() without the capability is not Unsupported: {other:?}")),
        }
        return problems;
    }
    let before = match source.album_order(album) {
        Ok(order) => order.photos,
        Err(e) => return vec![format!("album_order() failed: {e}")],
    };
    if before.len() < 2 {
        return vec![format!("the album needs two members or more, it has {}", before.len())];
    }
    if source.write_status() != WriteStatus::Ready {
        return Vec::new();
    }
    // Writes the order `listed` and reads it back: it should be `expected`.
    let step = |what: &str, listed: Vec<PhotoId>, expected: &[PhotoId]| -> Option<String> {
        let change = order(listed);
        match source.check_collection(&[], &change) {
            Ok(None) => {}
            Ok(Some(why)) => return Some(format!("{what}: refused: {why}")),
            Err(e) => return Some(format!("{what}: checking failed: {e}")),
        }
        let written = source.plan_after(&[], std::slice::from_ref(&change), &[]).and_then(|plan| source.apply(&plan));
        if let Err(e) = written {
            return Some(format!("{what}: writing failed: {e}"));
        }
        match source.album_order(album) {
            Ok(after) if after.manual && after.photos == expected => None,
            other => Some(format!("{what}: album_order() reads {other:?}, expected {expected:?} by hand")),
        }
    };
    let reversed: Vec<PhotoId> = before.iter().rev().cloned().collect();
    let last = reversed[reversed.len() - 1].clone();
    let first_then_rest: Vec<PhotoId> =
        std::iter::once(last.clone()).chain(reversed[..reversed.len() - 1].iter().cloned()).collect();
    [
        step("reversed", reversed.clone(), &reversed),
        step("one listed", vec![last], &first_then_rest),
        step("put back", before.clone(), &before),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Images of `probe`: `has_image` agrees with `image` for every tier; a source that
/// does not make images returns `Ok(None)` from `make_image`; one that does makes a
/// thumbnail and a preview when the original is there, and finds that very image with
/// `image` and `image_or_make`.
pub fn check_images(source: &dyn PhotoSource, probe: &PhotoId) -> Vec<String> {
    let mut problems = Vec::new();
    let makes = source.capabilities().makes_images;
    // A source that makes images makes them of any photo it has the original of.
    let original = matches!(source.image(probe, ImageTier::Original), Ok(Some(_)));
    for tier in [ImageTier::Thumb, ImageTier::Preview, ImageTier::Original] {
        match (source.image(probe, tier), source.has_image(probe, tier)) {
            (Ok(image), Ok(has)) if image.is_some() != has => {
                problems.push(format!("{tier:?}: has_image is {has}, image is {image:?}"));
            }
            (Err(e), _) | (_, Err(e)) => problems.push(format!("{tier:?}: lookup failed: {e}")),
            _ => {}
        }
        if tier == ImageTier::Original {
            continue;
        }
        match source.make_image(probe, tier) {
            Ok(Some(made)) if !makes => {
                problems.push(format!("{tier:?}: made {} without capabilities().makes_images", made.path.display()));
            }
            Ok(Some(made)) => {
                let found = source.image(probe, tier).ok().flatten().map(|r| r.path);
                if found.as_ref() != Some(&made.path) {
                    problems.push(format!("{tier:?}: made {}, but image() finds {found:?}", made.path.display()));
                }
                let shown = source.image_or_make(probe, tier).ok().flatten().map(|r| r.path);
                if shown.as_ref() != Some(&made.path) {
                    problems
                        .push(format!("{tier:?}: made {}, but image_or_make() gives {shown:?}", made.path.display()));
                }
            }
            Ok(None) if makes && original => {
                problems.push(format!("{tier:?}: makes_images, the original is there, but make_image made none"));
            }
            Ok(None) => {}
            Err(e) if !makes => problems.push(format!("{tier:?}: make_image without the capability failed: {e}")),
            Err(e) => problems.push(format!("{tier:?}: make_image failed: {e}")),
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemorySource;
    use crate::photo::*;

    fn photo(source: &SourceId, n: u32) -> Photo {
        Photo {
            id: PhotoId::new(source, n.to_string()),
            asset: AssetId(n.to_string()),
            variant_index: 0,
            file: FileInfo { name: format!("DSCF{n:04}.RAF"), ext: "raf".into(), ..Default::default() },
            captured_at: Some(1_700_000_000_000 + i64::from(n) * 86_400_000),
            imported_at: None,
            exif: Exif::default(),
            rating: if n.is_multiple_of(2) { Some(3) } else { None },
            color: None,
            keywords: vec![KeywordPath::from_pipe("street")],
            iptc: Iptc::default(),
            place: Place::default(),
            geo: None,
            collections: vec![],
            edit: EditInfo::default(),
            trashed: false,
        }
    }

    fn source() -> MemorySource {
        let id = SourceId("mem".into());
        MemorySource::new("mem", (1..=10).map(|n| photo(&id, n)).collect(), vec![])
    }

    #[test]
    fn memory_source_passes_read_checks() {
        assert_eq!(check_read(&source()), Vec::<String>::new());
    }

    #[test]
    fn memory_source_passes_write_checks() {
        let s = source();
        let probe = PhotoId::new(&SourceId("mem".into()), "2");
        assert_eq!(check_write(&s, &probe), Vec::<String>::new());
        assert_eq!(s.photo(&probe).unwrap().rating, Some(3), "probe restored");
    }

    #[test]
    fn memory_source_passes_incremental_and_backup_checks() {
        let s = source();
        let probe = PhotoId::new(&SourceId("mem".into()), "2");
        // MemorySource starts over after a write, which the check accepts.
        assert_eq!(check_incremental(&s, &probe), Vec::<String>::new());
        assert_eq!(check_backup(&s, &probe), Vec::<String>::new(), "keeps no backups: skipped");
        assert_eq!(s.photo(&probe).unwrap().rating, Some(3), "probe restored");
    }

    #[test]
    fn memory_source_keeps_album_order() {
        let s = source();
        let sid = SourceId("mem".into());
        let album = CollectionId("a".into());
        s.edit_collections_externally(|c| {
            c.push(Collection {
                id: album.clone(),
                name: "a".into(),
                kind: CollectionKind::Album,
                parent: None,
                path: "a".into(),
                rule: None,
                system: false,
            })
        });
        for n in [3, 5, 7, 9] {
            s.edit_externally(&PhotoId::new(&sid, n.to_string()), |p| p.collections.push(album.clone()));
        }
        assert_eq!(check_album_order(&s, &album), Vec::<String>::new());

        // Made, filled and put in order in one write: the order comes after the photos.
        let id = |n: u32| PhotoId::new(&sid, n.to_string());
        let new = CollectionId::new_local("n");
        let made = [
            CollectionChange::Create {
                id: new.clone(),
                name: "n".into(),
                kind: CollectionKind::Album,
                parent: None,
                rule: None,
            },
            CollectionChange::SetOrder { id: new.clone(), photos: vec![id(4), id(99), id(2), id(4)] },
        ];
        let into = |n: u32| Change { photo: id(n), op: Op::AddToCollection { collection: new.clone() } };
        let plan = s.plan_after(&[], &made, &[into(1), into(2), into(4)]).unwrap();
        s.apply(&plan).unwrap();
        let real = s.collections().into_iter().find(|c| c.name == "n").unwrap().id;
        let order = s.album_order(&real).unwrap();
        assert!(order.manual);
        assert_eq!(order.photos, [id(4), id(2), id(1)], "listed first, once each; strangers left out; the rest after");
        // A photo taken out leaves the order; one put in goes last.
        let out = Change { photo: id(2), op: Op::RemoveFromCollection { collection: real.clone() } };
        let into = Change { photo: id(6), op: Op::AddToCollection { collection: real.clone() } };
        s.apply(&s.plan(&[out, into]).unwrap()).unwrap();
        assert_eq!(s.album_order(&real).unwrap().photos, [id(4), id(1), id(6)]);
    }

    #[test]
    fn a_source_without_album_order_refuses_it() {
        struct Plain(MemorySource);
        impl PhotoSource for Plain {
            fn info(&self) -> crate::source::SourceInfo {
                self.0.info()
            }
            fn capabilities(&self) -> crate::source::Capabilities {
                crate::source::Capabilities { ordered_albums: false, ..self.0.capabilities() }
            }
            fn snapshot(
                &self,
                since: Option<&Cursor>,
                sink: &mut dyn FnMut(SourceEvent) -> crate::source::Result<()>,
            ) -> crate::source::Result<()> {
                self.0.snapshot(since, sink)
            }
            fn image(&self, id: &PhotoId, tier: ImageTier) -> crate::source::Result<Option<crate::source::ImageRef>> {
                self.0.image(id, tier)
            }
            fn write_status(&self) -> WriteStatus {
                self.0.write_status()
            }
            fn plan(&self, changes: &[Change]) -> crate::source::Result<crate::change::ApplyPlan> {
                self.0.plan(changes)
            }
            fn check_collection(
                &self,
                earlier: &[CollectionChange],
                change: &CollectionChange,
            ) -> crate::source::Result<Option<String>> {
                if matches!(change, CollectionChange::SetOrder { .. }) {
                    return Ok(Some("keeps no album order".into()));
                }
                self.0.check_collection(earlier, change)
            }
            fn apply(&self, plan: &crate::change::ApplyPlan) -> crate::source::Result<crate::change::ApplyReport> {
                self.0.apply(plan)
            }
        }
        let plain = Plain(source());
        assert_eq!(check_album_order(&plain, &CollectionId("a".into())), Vec::<String>::new());
        // The shared helper of a source that keeps none refuses it too.
        let mut photos = std::collections::BTreeMap::new();
        let mut albums = vec![Collection {
            id: CollectionId("a".into()),
            name: "a".into(),
            kind: CollectionKind::Album,
            parent: None,
            path: "a".into(),
            rule: None,
            system: false,
        }];
        let plan = crate::change::ApplyPlan {
            collections: vec![CollectionChange::SetOrder { id: CollectionId("a".into()), photos: vec![] }],
            ..Default::default()
        };
        let made = crate::change::apply_with(&mut photos, &mut albums, &plan, || CollectionId("x".into()));
        assert!(matches!(made, Err(SourceError::Unsupported(_))), "{made:?}");
    }

    #[test]
    fn memory_source_passes_capability_and_image_checks() {
        let s = source();
        assert_eq!(check_capabilities(&s), Vec::<String>::new());
        assert_eq!(check_images(&s, &PhotoId::new(&SourceId("mem".into()), "2")), Vec::<String>::new());
    }

    /// The memory source, with previews for the photos in `previews` and a list of those
    /// without one that may tell the truth or not.
    struct Previews {
        inner: MemorySource,
        previews: HashSet<String>,
        listed: Vec<PhotoId>,
    }

    impl PhotoSource for Previews {
        fn info(&self) -> crate::source::SourceInfo {
            self.inner.info()
        }
        fn capabilities(&self) -> crate::source::Capabilities {
            crate::source::Capabilities { lists_missing_previews: true, ..self.inner.capabilities() }
        }
        fn snapshot(
            &self,
            since: Option<&Cursor>,
            sink: &mut dyn FnMut(SourceEvent) -> crate::source::Result<()>,
        ) -> crate::source::Result<()> {
            self.inner.snapshot(since, sink)
        }
        fn image(&self, id: &PhotoId, tier: ImageTier) -> crate::source::Result<Option<crate::source::ImageRef>> {
            Ok((tier == ImageTier::Preview && self.previews.contains(&id.ext)).then(|| crate::source::ImageRef {
                path: format!("{}.cop", id.ext).into(),
                format: crate::source::ImageFormat::JpegXl,
                white_balance: None,
                rotation: 0,
                as_stored: false,
                monochrome: false,
                look: None,
                straighten: 0.0,
                crop: None,
                local_contrast: Default::default(),
            }))
        }
        fn missing_previews(&self) -> crate::source::Result<Vec<PhotoId>> {
            Ok(self.listed.clone())
        }
        fn write_status(&self) -> WriteStatus {
            self.inner.write_status()
        }
        fn plan(&self, changes: &[Change]) -> crate::source::Result<crate::change::ApplyPlan> {
            self.inner.plan(changes)
        }
        fn apply(&self, plan: &crate::change::ApplyPlan) -> crate::source::Result<crate::change::ApplyReport> {
            self.inner.apply(plan)
        }
    }

    #[test]
    fn missing_previews_must_agree_with_has_image() {
        let mem = SourceId("mem".into());
        let with = |previews: &[u32], listed: Vec<PhotoId>| Previews {
            inner: source(),
            previews: previews.iter().map(u32::to_string).collect(),
            listed,
        };
        let ids = |ns: &[u32]| ns.iter().map(|n| PhotoId::new(&mem, n.to_string())).collect::<Vec<_>>();
        // Photos 1 to 8 have previews; 9 and 10 do not, and are listed.
        let honest = with(&[1, 2, 3, 4, 5, 6, 7, 8], ids(&[9, 10]));
        assert_eq!(check_capabilities(&honest), Vec::<String>::new());
        // Listing one that has a preview, leaving out one that has none, or listing
        // another source's photo is each caught.
        let problems = check_capabilities(&with(&[1, 2, 3, 4, 5, 6, 7, 8], ids(&[8, 9])));
        assert!(problems.iter().any(|p| p.contains("mem:8") && p.contains("finds its preview")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("mem:10") && p.contains("leaves it out")), "{problems:?}");
        let mut stranger = ids(&[9, 10]);
        stranger.push(PhotoId::new(&SourceId("other".into()), "9"));
        let problems = check_capabilities(&with(&[1, 2, 3, 4, 5, 6, 7, 8], stranger));
        assert!(problems.iter().any(|p| p.contains("not the source's")), "{problems:?}");
    }

    #[test]
    fn memory_source_passes_remove_checks() {
        let probe = PhotoId::new(&SourceId("mem".into()), "2");
        for removal in [Removal::None, Removal::Files, Removal::MarksTrashed] {
            let s = source();
            s.set_removal(removal);
            assert_eq!(check_remove(&s, &probe), Vec::<String>::new(), "{removal:?}");
        }
    }

    #[test]
    fn unchanged_source_answers_incrementally() {
        let s = source();
        let mut cursor = None;
        s.snapshot(None, &mut |e| {
            if let SourceEvent::End(c) = e {
                cursor = Some(c);
            }
            Ok(())
        })
        .unwrap();
        let mut events = Vec::new();
        s.snapshot(cursor.as_ref(), &mut |e| {
            events.push(e);
            Ok(())
        })
        .unwrap();
        assert!(matches!(events.as_slice(), [SourceEvent::BeginIncremental, SourceEvent::End(_)]));
    }

    #[test]
    fn locked_source_refuses_to_apply() {
        let s = source();
        let probe = PhotoId::new(&SourceId("mem".into()), "2");
        let plan = s.plan(&[Change { photo: probe, op: Op::SetRating { base: Some(3), value: Some(5) } }]).unwrap();
        s.set_locked(Some("CaptureOne.exe"));
        assert!(matches!(s.apply(&plan), Err(SourceError::Locked { .. })));
    }

    #[test]
    fn external_edit_makes_plan_stale() {
        let s = source();
        let probe = PhotoId::new(&SourceId("mem".into()), "2");
        let plan =
            s.plan(&[Change { photo: probe.clone(), op: Op::SetRating { base: Some(3), value: Some(5) } }]).unwrap();
        s.edit_externally(&probe, |p| p.rating = Some(1));
        assert!(matches!(s.apply(&plan), Err(SourceError::StalePlan)));
    }

    #[test]
    fn color_index_round_trips() {
        for c in ColorLabel::ALL {
            assert_eq!(ColorLabel::from_index(c.index()), Some(c));
        }
        assert_eq!(ColorLabel::from_index(0), None);
    }
}
