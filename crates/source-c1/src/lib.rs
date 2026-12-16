//! Capture One's catalog as a [`PhotoSource`].
//!
//! A catalog is a SQLite database with Core Data–style `Z*` tables; Capture One for
//! Windows has no scripting API, so this database is the only programmable surface.
//! `legacy/c1cat-py/skills/capture-one-catalog/references/schema.md` documents every
//! schema fact relied on here; each one was verified against a real catalog.

mod adapter;
mod albums;
mod catalog;
mod compat;
mod config;
mod extract;
mod keywords;
mod process;
mod provider;
mod smart;
mod write;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use c1model::source::Result;
use c1model::{
    AlbumOrder, ApplyPlan, ApplyReport, BackupInfo, Capabilities, Change, CollectionChange, CollectionId, Crop, Cursor,
    Field, ImageFormat, ImageRef, ImageTier, KeywordRemap, PhotoId, PhotoSource, Removal, RemoveReport, SourceError,
    SourceEvent, SourceId, SourceInfo, Wording, WriteStatus,
};

pub use config::{catalog_id, data_dir, find_catalog};
pub use extract::Extract;
use extract::extract;
pub use provider::CaptureOneProvider;
pub use write::Backup;

type CropsByVariant = HashMap<i64, Crop>;

pub struct CaptureOne {
    catalog: PathBuf,
    id: SourceId,
    work_dir: PathBuf,
    /// Which Capture One made the catalog, read at open and again with each full read
    /// (opening it in a newer Capture One upgrades it).
    version: Mutex<compat::CatalogVersion>,
    /// Serialises snapshots: each one copies the catalog into `work_dir`.
    snapshot_lock: Mutex<()>,
    /// Thumbnail crops by variant, read in one go and again when the catalog changes.
    thumbnail_crops: Mutex<Option<(Cursor, CropsByVariant)>>,
}

impl CaptureOne {
    /// Opens a catalog. `work_dir` holds the temporary copy made for each snapshot.
    pub fn open(catalog: impl AsRef<Path>, work_dir: impl Into<PathBuf>) -> Result<Self> {
        let catalog = catalog.as_ref();
        if !catalog.is_file() {
            return Err(SourceError::NotFound(catalog.display().to_string()));
        }
        let catalog = std::path::absolute(catalog)?;
        // Capture One may be saving it just then: waited for, a few seconds at most.
        let version = catalog::when_saved(std::time::Duration::from_millis(500), || {
            catalog::open_live(&catalog).and_then(|con| compat::read_version(&con))
        })?;
        let work_dir = work_dir.into();
        // Each is as big as the catalog: opening does not wait for them to go.
        let stale = work_dir.clone();
        std::thread::spawn(move || catalog::remove_stale_copies(&stale, catalog::STALE_COPY));
        Ok(Self {
            id: SourceId(format!("c1:{}", catalog_id(&catalog))),
            catalog,
            work_dir,
            version: Mutex::new(version),
            snapshot_lock: Mutex::new(()),
            thumbnail_crops: Mutex::new(None),
        })
    }

    pub fn catalog_path(&self) -> &Path {
        &self.catalog
    }

    fn catalog_dir(&self) -> &Path {
        self.catalog.parent().expect("a catalog file has a parent directory")
    }

    /// Where backups made before each write go.
    pub fn backup_dir(&self) -> PathBuf {
        self.work_dir.join("backups")
    }

    /// Backups of this catalog, newest first.
    pub fn backups(&self) -> Vec<Backup> {
        write::backups(&self.catalog, &self.backup_dir())
    }

    /// The crop to show `variant_pk`'s thumbnail with.
    fn thumbnail_crop(&self, variant_pk: i64) -> Result<Option<Crop>> {
        let cursor = catalog::file_cursor(&self.catalog)?;
        let mut cached = self.thumbnail_crops.lock().unwrap();
        if cached.as_ref().is_none_or(|(at, _)| *at != cursor) {
            let crops = catalog::thumbnail_crops(&catalog::open_live(&self.catalog)?)?;
            *cached = Some((cursor, crops));
        }
        Ok(cached.as_ref().and_then(|(_, crops)| crops.get(&variant_pk).copied()))
    }

    /// Whether albums can be put in order by hand in this catalog: by its schema (see
    /// [`adapter::Adapter::ordered_albums`]).
    fn ordered_albums(&self) -> bool {
        adapter::choose(self.version.lock().unwrap().schema).ordered_albums()
    }

    fn variant_pk(&self, id: &PhotoId) -> Result<i64> {
        if id.source != self.id {
            return Err(SourceError::NotFound(format!("{id} belongs to another source")));
        }
        id.ext.parse().map_err(|_| SourceError::NotFound(id.to_string()))
    }
}

impl PhotoSource for CaptureOne {
    fn info(&self) -> SourceInfo {
        let stem = self.catalog.file_stem().unwrap_or_default().to_string_lossy();
        let version = self.version.lock().unwrap();
        SourceInfo {
            id: self.id.clone(),
            name: format!("Capture One · {stem}"),
            version: version.schema.to_string(),
            compatibility: compat::assess(&version),
        }
    }

    fn capabilities(&self) -> Capabilities {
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
            tiers: vec![ImageTier::Thumb, ImageTier::Preview, ImageTier::Original],
            geo_per_asset: true,
            collections: true,
            rescan: false,
            makes_images: false,
            removes: Removal::MarksTrashed,
            progress: false,
            lists_missing_previews: true,
            ordered_albums: self.ordered_albums(),
        }
    }

    fn wording(&self) -> Wording {
        Wording {
            name: "Capture One".into(),
            word: "Capture One".into(),
            noun: "catalog".into(),
            backup: "catalog".into(),
            owner: Some("Capture One".into()),
        }
    }

    fn snapshot(&self, since: Option<&Cursor>, sink: &mut dyn FnMut(SourceEvent) -> Result<()>) -> Result<()> {
        let _guard = self.snapshot_lock.lock().unwrap();
        // Capture One records no per-row modification dates (the columns hold a .NET
        // MinValue sentinel), so the only cheap change signal is the file itself.
        // When it changed we send everything; the consumer diffs by fingerprint.
        let cursor = catalog::file_cursor(&self.catalog)?;
        if since == Some(&cursor) {
            sink(SourceEvent::BeginIncremental)?;
            return sink(SourceEvent::End(cursor));
        }

        let copy = catalog::copy_for_reading(&self.catalog, &self.work_dir)?;
        let extracted = {
            let con = catalog::open_copy(copy.path())?;
            let version = compat::read_version(&con)?;
            *self.version.lock().unwrap() = version.clone();
            let chosen = adapter::choose(version.schema);
            extract(&con, &chosen, self.catalog_dir(), &self.id).map_err(|e| compat::read_failed(&version, &e))?
        };
        drop(copy);

        sink(SourceEvent::BeginFull)?;
        sink(SourceEvent::Collections(extracted.collections))?;
        sink(SourceEvent::Keywords(extracted.keywords))?;
        for photo in extracted.photos {
            sink(SourceEvent::Upsert(Box::new(photo)))?;
        }
        sink(SourceEvent::End(cursor))
    }

    fn image(&self, id: &PhotoId, tier: ImageTier) -> Result<Option<ImageRef>> {
        let vpk = self.variant_pk(id)?;
        match tier {
            ImageTier::Thumb => {
                let path = config::thumbnail_path(self.catalog_dir(), vpk);
                if !path.is_file() {
                    return Ok(None);
                }
                Ok(Some(ImageRef {
                    path,
                    format: ImageFormat::Jpeg,
                    white_balance: None,
                    rotation: 0,
                    as_stored: false,
                    monochrome: false,
                    look: None,
                    straighten: 0.0,
                    crop: self.thumbnail_crop(vpk)?,
                    local_contrast: Default::default(),
                }))
            }
            ImageTier::Preview => {
                let con = catalog::open_live(&self.catalog)?;
                let Some(preview) = catalog::preview_source(&con, vpk)? else { return Ok(None) };
                let path = config::preview_path(self.catalog_dir(), &preview.sidecar);
                // Capture One's own render of the edits, for the look the preview lacks.
                let thumb = config::thumbnail_path(self.catalog_dir(), vpk);
                Ok(path.map(|path| ImageRef {
                    path,
                    format: ImageFormat::JpegXl,
                    white_balance: preview.white_balance,
                    rotation: preview.rotation,
                    as_stored: false,
                    monochrome: preview.monochrome,
                    look: thumb.is_file().then_some(thumb),
                    straighten: preview.straighten,
                    crop: preview.crop,
                    local_contrast: preview.local_contrast,
                }))
            }
            ImageTier::Original => {
                let con = catalog::open_live(&self.catalog)?;
                // The catalog keeps Windows paths; under WSL or Linux they go through the
                // drive mounts or the user's volume map.
                let Some(path) = catalog::original_path(&con, self.catalog_dir(), vpk)?
                    .and_then(|p| c1model::platform::local_path(&p))
                else {
                    return Ok(None);
                };
                if !path.is_file() {
                    return Ok(None);
                }
                let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase());
                // Framed as the preview is. Capture One turns the pixels as stored (a portrait
                // JPEG lies on its side with ZROTATION 270), so EXIF orientation is left out.
                // The crop is in fractions of the picture, which the camera's embedded JPEG
                // shows whole, as the sensor image does.
                let framing = catalog::preview_source(&con, vpk)?;
                Ok(Some(ImageRef {
                    path,
                    format: match ext.as_deref() {
                        Some("jpg" | "jpeg") => ImageFormat::Jpeg,
                        Some("jxl") => ImageFormat::JpegXl,
                        _ => ImageFormat::Raw,
                    },
                    white_balance: None,
                    rotation: framing.as_ref().map_or(0, |f| f.rotation),
                    as_stored: true,
                    monochrome: false,
                    look: None,
                    straighten: framing.as_ref().map_or(0.0, |f| f.straighten),
                    crop: framing.and_then(|f| f.crop),
                    local_contrast: Default::default(),
                }))
            }
        }
    }

    /// Variants whose `.cop` Capture One never built (an import it did not finish
    /// rendering): one catalog query and one walk of `Cache\Previews`, matched as
    /// [`config::preview_path`] finds a single one, case aside.
    fn missing_previews(&self) -> Result<Vec<PhotoId>> {
        let sidecars = catalog::preview_sidecars(&catalog::open_live(&self.catalog)?)?;
        let previews = config::preview_names(self.catalog_dir())?;
        Ok(sidecars
            .into_iter()
            .filter(|(_, sidecar)| config::preview_key(sidecar).is_none_or(|key| !previews.contains(&key)))
            .map(|(vpk, _)| PhotoId::new(&self.id, vpk.to_string()))
            .collect())
    }

    fn write_status(&self) -> WriteStatus {
        write::status(&self.catalog)
    }

    /// Reads the live catalog, so it works while Capture One is open.
    fn plan(&self, changes: &[Change]) -> Result<ApplyPlan> {
        self.plan_after(&[], &[], changes)
    }

    fn plan_after(
        &self,
        remaps: &[KeywordRemap],
        collections: &[CollectionChange],
        changes: &[Change],
    ) -> Result<ApplyPlan> {
        let con = catalog::open_live(&self.catalog)?;
        let mut plan = write::plan(&con, remaps, collections, changes, |p| self.variant_pk(p))?;
        plan.remaps = remaps.to_vec();
        plan.collections = collections.to_vec();
        Ok(plan)
    }

    fn check_remap(&self, earlier: &[KeywordRemap], remap: &KeywordRemap) -> Result<Option<String>> {
        let con = catalog::open_live(&self.catalog)?;
        keywords::check_remap(&con, earlier, remap)
    }

    fn check_collection(&self, earlier: &[CollectionChange], change: &CollectionChange) -> Result<Option<String>> {
        let con = catalog::open_live(&self.catalog)?;
        if matches!(change, CollectionChange::SetOrder { .. }) && !(self.ordered_albums() && albums::can_order(&con)?) {
            let version = self.version.lock().unwrap().clone();
            return Ok(Some(format!(
                "an album's order is not written to this catalog ({})",
                compat::assess(&version).format
            )));
        }
        albums::check(&con, earlier, change)
    }

    /// From the live catalog, so it works while Capture One is open.
    fn album_order(&self, id: &CollectionId) -> Result<AlbumOrder> {
        if !self.ordered_albums() {
            return Err(SourceError::Unsupported("album order in this catalog"));
        }
        let con = catalog::open_live(&self.catalog)?;
        let pk = albums::resolve(&con, id)?.ok_or_else(|| SourceError::NotFound(format!("album {}", id.0)))?;
        let (sort, variants) = albums::order(&con, pk)?;
        Ok(AlbumOrder {
            manual: sort == "-",
            sort,
            photos: variants.into_iter().map(|v| PhotoId::new(&self.id, v.to_string())).collect(),
        })
    }

    /// Refuses while Capture One or anything else has the catalog open, backs it up,
    /// then writes the plan in one transaction after checking it still holds.
    fn apply(&self, plan: &ApplyPlan) -> Result<ApplyReport> {
        if plan.apply.is_empty() && plan.remaps.is_empty() && plan.collections.is_empty() {
            return Ok(ApplyReport::default());
        }
        let _guard = self.snapshot_lock.lock().unwrap();
        write::preflight(&self.catalog)?;
        let backup = write::backup(&self.catalog, &self.backup_dir(), write::KEEP_BACKUPS)?;
        let mut con = write::open_write(&self.catalog)?;
        let applied = write::write(&mut con, plan, |p| self.variant_pk(p))?;
        drop(con);
        write::wrote(&self.catalog, &backup)?;
        Ok(ApplyReport { applied, backup: Some(backup.backup.display().to_string()), warnings: Vec::new() })
    }

    fn backups(&self) -> Result<Vec<BackupInfo>> {
        Ok(CaptureOne::backups(self).iter().map(backup_info).collect())
    }

    /// Refuses while Capture One or anything else has the catalog open, as a write does.
    fn restore(&self, id: &str) -> Result<BackupInfo> {
        let _guard = self.snapshot_lock.lock().unwrap();
        write::preflight(&self.catalog)?;
        let before = write::restore(&self.catalog, &self.backup_dir(), write::KEEP_BACKUPS, id)?;
        Ok(backup_info(&before))
    }

    /// Waits for a write or restore in progress, which may reuse or prune backups.
    fn delete_backup(&self, id: &str) -> Result<()> {
        let _guard = self.snapshot_lock.lock().unwrap();
        write::delete_backup(&self.catalog, &self.backup_dir(), id)
    }

    fn backup_folder(&self) -> Option<PathBuf> {
        Some(self.backup_dir())
    }

    /// Marks the photos' images deleted, the way a write goes: refused while Capture One
    /// or anything else has the catalog open, after a backup, in one transaction.
    fn remove(&self, photos: &[PhotoId]) -> Result<RemoveReport> {
        let mut report = RemoveReport::default();
        let mut variants = Vec::new();
        for id in photos {
            match self.variant_pk(id) {
                Ok(pk) => variants.push((pk, id)),
                Err(e) => report.failed.push((id.clone(), e.to_string())),
            }
        }
        if variants.is_empty() {
            return Ok(report);
        }
        let _guard = self.snapshot_lock.lock().unwrap();
        write::preflight(&self.catalog)?;
        let con = catalog::open_live(&self.catalog)?;
        let mut known = Vec::new();
        for (pk, id) in variants {
            if write::variant_exists(&con, pk)? {
                known.push((pk, id));
            } else {
                report.failed.push((id.clone(), "not in the catalog".into()));
            }
        }
        drop(con);
        if known.is_empty() {
            return Ok(report);
        }
        let backup = write::backup(&self.catalog, &self.backup_dir(), write::KEEP_BACKUPS)?;
        let mut con = write::open_write(&self.catalog)?;
        let pks: Vec<i64> = known.iter().map(|(pk, _)| *pk).collect();
        let marked = write::trash(&mut con, &pks)?;
        drop(con);
        write::wrote(&self.catalog, &backup)?;
        for (pk, id) in known {
            if marked.contains(&pk) {
                report.removed.push(id.clone());
            } else {
                report.failed.push((id.clone(), "not in the catalog".into()));
            }
        }
        report.backup = Some(backup.backup.display().to_string());
        Ok(report)
    }
}

fn backup_info(b: &Backup) -> BackupInfo {
    // Manifests from before `created_ms` carry only the local time.
    let created_ms = if b.created_ms > 0 {
        b.created_ms
    } else {
        chrono::NaiveDateTime::parse_from_str(&b.created, "%Y-%m-%dT%H:%M:%S%.f")
            .ok()
            .and_then(|t| t.and_local_timezone(chrono::Local).earliest())
            .map_or(0, |t| t.timestamp_millis().max(0) as u64)
    };
    BackupInfo {
        id: b.backup.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        path: b.backup.display().to_string(),
        created_ms,
        size: b.size,
        note: b.note.clone(),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use c1model::{Collection, CollectionId, CollectionKind, Condition, Op, SmartRule, conformance};

    use super::*;

    fn source() -> Option<(tempfile::TempDir, CaptureOne)> {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("fixture.cocatalogdb");
        drop(write::tests::fixture(&catalog)?);
        let source = CaptureOne::open(&catalog, dir.path().join("work")).unwrap();
        Some((dir, source))
    }

    fn ready(source: &CaptureOne) -> bool {
        let status = source.write_status();
        if status != WriteStatus::Ready {
            eprintln!("write checks skipped: {status:?}");
        }
        status == WriteStatus::Ready
    }

    #[test]
    fn a_catalog_from_before_retouching_layers_reads() {
        // Schema 1650 (Capture One before 16.x) has no ZRETOUCHINGLAYER table.
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("old.cocatalogdb");
        let Some(con) = write::tests::fixture(&catalog) else { return };
        con.execute_batch("DROP TABLE ZRETOUCHINGLAYER; UPDATE ZVERSIONINFO SET ZVERSION = 1650").unwrap();
        drop(con);
        let source = CaptureOne::open(&catalog, dir.path().join("work")).unwrap();
        let mut photos = 0;
        source
            .snapshot(None, &mut |e| {
                photos += matches!(e, SourceEvent::Upsert(_)) as usize;
                Ok(())
            })
            .unwrap();
        assert_eq!(photos, 5);
        // Read, but never written: the app was not checked against this format. (Locked
        // instead while Capture One runs.)
        assert_ne!(source.write_status(), WriteStatus::Ready);
        let compat = source.info().compatibility;
        assert_eq!((compat.read, compat.write), (c1model::Support::Tested, c1model::Support::Off));
        assert!(compat.format.contains("schema 1650"), "{}", compat.format);
    }

    /// The retouching layers each photo is read with, from a fixture changed by `sql`.
    fn retouch_layers_after(sql: &str) -> Option<(Vec<u32>, c1model::Compatibility)> {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("c.cocatalogdb");
        let con = write::tests::fixture(&catalog)?;
        con.execute_batch(sql).unwrap();
        drop(con);
        let source = CaptureOne::open(&catalog, dir.path().join("work")).unwrap();
        let mut layers = Vec::new();
        source
            .snapshot(None, &mut |e| {
                if let SourceEvent::Upsert(photo) = e {
                    layers.push(photo.edit.retouch_layers);
                }
                Ok(())
            })
            .unwrap();
        layers.sort_unstable();
        Some((layers, source.info().compatibility))
    }

    const RETOUCH: &str =
        "INSERT INTO ZRETOUCHINGLAYER (Z_ENT, ZVARIANT) SELECT 1, Z_PK FROM ZVARIANT ORDER BY Z_PK LIMIT 2;
         INSERT INTO ZRETOUCHINGLAYER (Z_ENT, ZVARIANT) SELECT 1, MIN(Z_PK) FROM ZVARIANT;";

    #[test]
    fn a_catalog_of_an_unlisted_schema_reads_the_retouching_layers_it_has() {
        // Between 16.5 and 16.8, with the table: counted, though the adapter of 16.5 reads none.
        let sql = format!("{RETOUCH} UPDATE ZVERSIONINFO SET ZVERSION = 160700");
        let Some((layers, compat)) = retouch_layers_after(&sql) else { return };
        assert_eq!(layers, [0, 0, 0, 1, 2]);
        assert_eq!((compat.read, compat.write), (c1model::Support::Untested, c1model::Support::Off));
        // Newer than all, without the table: read, with none.
        let (layers, compat) =
            retouch_layers_after("DROP TABLE ZRETOUCHINGLAYER; UPDATE ZVERSIONINFO SET ZVERSION = 170000").unwrap();
        assert_eq!(layers, [0, 0, 0, 0, 0]);
        assert_eq!((compat.read, compat.write), (c1model::Support::Untested, c1model::Support::Off));
    }

    #[test]
    fn a_catalog_of_a_listed_schema_reads_retouching_layers_the_adapters_way() {
        let Some((layers, _)) = retouch_layers_after(RETOUCH) else { return };
        assert_eq!(layers, [0, 0, 0, 1, 2]);
        // 16.5 has no such table: one that is there is not read.
        let sql = format!("{RETOUCH} UPDATE ZVERSIONINFO SET ZVERSION = 1650");
        assert_eq!(retouch_layers_after(&sql).unwrap().0, [0, 0, 0, 0, 0]);
    }

    #[test]
    fn a_catalog_that_cannot_be_read_says_which_version_it_is() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("old.cocatalogdb");
        let Some(con) = write::tests::fixture(&catalog) else { return };
        con.execute_batch(
            "DROP TABLE ZPATHLOCATION; UPDATE ZVERSIONINFO SET ZVERSION = 1531, ZAUTHOR = '15.3.1.17 Pro Win'",
        )
        .unwrap();
        drop(con);
        let source = CaptureOne::open(&catalog, dir.path().join("work")).unwrap();
        let error = source.snapshot(None, &mut |_| Ok(())).unwrap_err().to_string();
        assert!(error.contains("Capture One 15.3.1 Pro (Windows), catalog schema 1531"), "{error}");
        assert!(error.contains("not checked against") && error.contains("ZPATHLOCATION"), "{error}");
        assert_eq!(source.info().compatibility.read, c1model::Support::Untested);
    }

    #[test]
    fn fixture_conforms_for_reads_and_writes() {
        let Some((_dir, source)) = source() else { return };
        assert_eq!(conformance::check_read(&source), Vec::<String>::new());
        assert_eq!(conformance::check_capabilities(&source), Vec::<String>::new());
        let probe = PhotoId::new(&source.info().id, "3");
        assert_eq!(conformance::check_images(&source, &probe), Vec::<String>::new());
        if ready(&source) {
            assert_eq!(conformance::check_write(&source, &probe), Vec::<String>::new());
            assert_eq!(conformance::check_incremental(&source, &probe), Vec::<String>::new());
            assert_eq!(conformance::check_backup(&source, &probe), Vec::<String>::new());
            assert_eq!(conformance::check_remove(&source, &probe), Vec::<String>::new());
        }
    }

    #[test]
    fn fixture_conforms_for_album_order() {
        let Some((_dir, source)) = source() else { return };
        assert!(source.capabilities().ordered_albums);
        if !ready(&source) {
            return;
        }
        let sid = source.info().id;
        let album = CollectionId::new_local("o-1");
        let made = [CollectionChange::Create {
            id: album.clone(),
            name: "story".into(),
            kind: CollectionKind::Album,
            parent: None,
            rule: None,
        }];
        let into =
            |pk: &str| Change { photo: PhotoId::new(&sid, pk), op: Op::AddToCollection { collection: album.clone() } };
        source.apply(&source.plan_after(&[], &made, &[into("1"), into("2"), into("4")]).unwrap()).unwrap();
        let (collections, _) = read(&source);
        let story = collections.iter().find(|c| c.name == "story").unwrap().id.clone();
        assert_eq!(conformance::check_album_order(&source, &story), Vec::<String>::new());
    }

    #[test]
    fn a_catalog_not_written_keeps_no_album_order() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("old.cocatalogdb");
        let Some(con) = write::tests::fixture(&catalog) else { return };
        con.execute_batch(
            "UPDATE ZVERSIONINFO SET ZVERSION = 1650;
             INSERT INTO ZCOLLECTION (Z_ENT, Z_PK, ZNAME, ZPARENT, ZPROJECT, ZDOCUMENT, ZCOLLECTIONINDEX)
               VALUES (2, 30, 'kept', 1, 1, 1, 1);",
        )
        .unwrap();
        drop(con);
        let source = CaptureOne::open(&catalog, dir.path().join("work")).unwrap();
        assert!(!source.capabilities().ordered_albums);
        assert_eq!(conformance::check_album_order(&source, &CollectionId("30".into())), Vec::<String>::new());
    }

    #[test]
    fn remove_marks_the_image_trashed_after_a_backup() {
        let Some((_dir, source)) = source() else { return };
        if !ready(&source) {
            return;
        }
        let id = |pk: &str| PhotoId::new(&source.info().id, pk);
        let report = source.remove(&[id("2"), id("99"), id("x")]).unwrap();
        assert_eq!(report.removed, vec![id("2")]);
        let failed: Vec<&str> = report.failed.iter().map(|(p, _)| p.ext.as_str()).collect();
        assert_eq!(failed, ["x", "99"]);
        let backups = source.backups();
        assert_eq!(report.backup.as_deref(), Some(backups[0].backup.display().to_string().as_str()));

        let mut trashed = Vec::new();
        source
            .snapshot(None, &mut |e| {
                if let SourceEvent::Upsert(p) = e
                    && p.trashed
                {
                    trashed.push(p.id.ext.clone());
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(trashed, ["2"]);
        let old = rusqlite::Connection::open(&backups[0].backup).unwrap();
        let before: i64 = old.query_row("SELECT ZISTRASHED FROM ZIMAGE WHERE Z_PK = 2", [], |r| r.get(0)).unwrap();
        assert_eq!(before, 0, "the backup holds the catalog as it was");
    }

    #[test]
    fn remove_is_refused_while_the_catalog_is_held() {
        let Some((dir, source)) = source() else { return };
        if !ready(&source) {
            return;
        }
        fs_journal(&dir.path().join("fixture.cocatalogdb"));
        let id = PhotoId::new(&source.info().id, "2");
        assert!(matches!(source.remove(&[id]), Err(SourceError::Locked { .. })));
        assert!(source.backups().is_empty(), "no backup for a write that did not happen");
    }

    #[test]
    fn a_spent_journal_does_not_hold_up_writes() {
        let Some((dir, source)) = source() else { return };
        let mut journal = dir.path().join("fixture.cocatalogdb").into_os_string();
        journal.push("-journal");
        // Left with its header zeroed, as SQLite ends a transaction without deleting it.
        std::fs::write(journal, [0u8; 4096]).unwrap();
        let status = source.write_status();
        assert!(
            !matches!(&status, WriteStatus::Locked { by } if by.contains("journal")),
            "a spent journal is not a write in progress: {status:?}"
        );
    }

    /// A rollback journal holding a transaction next to the catalog, as a write in
    /// progress leaves.
    fn fs_journal(catalog: &Path) {
        let mut journal = catalog.as_os_str().to_owned();
        journal.push("-journal");
        let mut bytes = vec![0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];
        bytes.resize(512, 0);
        std::fs::write(journal, bytes).unwrap();
    }

    #[test]
    fn apply_backs_up_first_and_the_next_snapshot_sees_the_change() {
        let Some((_dir, source)) = source() else { return };
        if !ready(&source) {
            return;
        }
        let id = PhotoId::new(&source.info().id, "2");
        let plan = source
            .plan(&[Change {
                photo: id.clone(),
                op: Op::SetColor { base: None, value: Some(c1model::ColorLabel::Red) },
            }])
            .unwrap();
        let report = source.apply(&plan).unwrap();
        assert_eq!(report.applied, 1);
        let backup = source.backups();
        assert_eq!(backup.len(), 1);
        assert_eq!(report.backup.as_deref(), Some(backup[0].backup.display().to_string().as_str()));

        let mut color = None;
        source
            .snapshot(None, &mut |e| {
                if let SourceEvent::Upsert(p) = e
                    && p.id == id
                {
                    color = p.color;
                }
                Ok(())
            })
            .unwrap();
        assert_eq!(color, Some(c1model::ColorLabel::Red));

        // The backup still holds the catalog as it was.
        let old = rusqlite::Connection::open(&backup[0].backup).unwrap();
        let tag: Option<i64> = old
            .query_row("SELECT m.ZCOLOR_TAG_INDEX FROM ZVARIANT v JOIN ZVARIANTMETADATA m ON m.ZLAYER = v.ZADJUSTMENTLAYER WHERE v.Z_PK = 2", [], |r| r.get(0))
            .unwrap();
        assert_eq!(tag, None);
    }

    /// The source's collections, and each photo's (by variant pk).
    fn read(source: &CaptureOne) -> (Vec<Collection>, HashMap<String, Vec<CollectionId>>) {
        let mut collections = Vec::new();
        let mut members = HashMap::new();
        source
            .snapshot(None, &mut |e| {
                match e {
                    SourceEvent::Collections(c) => collections = c,
                    SourceEvent::Upsert(p) => {
                        members.insert(p.id.ext.clone(), p.collections.clone());
                    }
                    _ => {}
                }
                Ok(())
            })
            .unwrap();
        (collections, members)
    }

    #[test]
    fn an_original_is_framed_as_capture_one_shows_it() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("fixture.cocatalogdb");
        let Some(con) = write::tests::fixture(&catalog) else { return };
        // Imported into the catalog folder, turned to portrait and cropped (variant 1's
        // combined layer is layer 3).
        con.execute_batch(
            "UPDATE ZPATHLOCATION SET ZISRELATIVE = 1, ZRELATIVEPATH = 'Originals';
             UPDATE ZVARIANTLAYER SET ZROTATION = 270, ZCROP = '3000;2000;2000;3000' WHERE Z_PK = 3;",
        )
        .unwrap();
        drop(con);
        std::fs::create_dir_all(dir.path().join("Originals")).unwrap();
        std::fs::write(dir.path().join("Originals").join("DSCF0001.RAF"), b"raw").unwrap();
        let source = CaptureOne::open(&catalog, dir.path().join("work")).unwrap();
        let original = |pk: &str| source.image(&PhotoId::new(&source.info().id, pk), ImageTier::Original).unwrap();
        let framed = original("1").expect("the original is there");
        assert_eq!((framed.format, framed.rotation, framed.as_stored), (ImageFormat::Raw, 270, true));
        let crop = framed.crop.expect("cropped");
        assert!((crop.width - 0.5).abs() < 1e-3 && (crop.height - 0.5).abs() < 1e-3, "{crop:?}");
        // Variant 2's original is not on disk.
        assert_eq!(original("2"), None);
    }

    #[test]
    fn missing_previews_are_the_variants_without_a_cop() {
        let Some((dir, source)) = source() else { return };
        let con = catalog::open_live(source.catalog_path()).unwrap();
        let sidecars = catalog::preview_sidecars(&con).unwrap();
        let ids = |list: Vec<PhotoId>| {
            let mut pks: Vec<i64> = list.iter().map(|p| p.ext.parse().unwrap()).collect();
            pks.sort();
            pks
        };
        let mut all: Vec<i64> = sidecars.iter().map(|(vpk, _)| *vpk).collect();
        all.sort();
        assert!(!all.is_empty());
        // No Cache\Previews at all: every variant is missing its preview.
        assert_eq!(ids(source.missing_previews().unwrap()), all);
        // Render the first variant's, in another case than the catalog records.
        let (first, sidecar) = sidecars.iter().find(|(_, s)| !s.is_empty()).expect("a variant with a sidecar path");
        let mut path = dir.path().join("Cache").join("Previews");
        path.extend(sidecar.split(['\\', '/']).filter(|s| !s.is_empty()));
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let name = format!("{}.COP", path.file_name().unwrap().to_string_lossy().to_uppercase());
        std::fs::write(path.with_file_name(name), b"").unwrap();
        let missing = ids(source.missing_previews().unwrap());
        let same_sidecar: Vec<i64> =
            sidecars.iter().filter(|(_, s)| s.eq_ignore_ascii_case(sidecar)).map(|(v, _)| *v).collect();
        assert!(same_sidecar.contains(first));
        assert_eq!(missing, all.into_iter().filter(|v| !same_sidecar.contains(v)).collect::<Vec<_>>());
    }

    #[test]
    fn albums_are_made_filled_renamed_and_deleted() {
        let Some((_dir, source)) = source() else { return };
        if !ready(&source) {
            return;
        }
        let sid = source.info().id;
        let (group, album, smart) =
            (CollectionId::new_local("g-1"), CollectionId::new_local("a-1"), CollectionId::new_local("s-1"));
        let rule = SmartRule { match_all: true, conditions: vec![Condition::Rating { min: 4, max: 5 }] };
        let create = |id: &CollectionId, name: &str, kind, parent: Option<&CollectionId>, rule| {
            CollectionChange::Create { id: id.clone(), name: name.into(), kind, parent: parent.cloned(), rule }
        };
        let creates = [
            create(&group, "trips", CollectionKind::Group, None, None),
            create(&album, "japan", CollectionKind::Album, Some(&group), None),
            create(&smart, "best", CollectionKind::Smart, None, Some(rule.clone())),
        ];
        let member = |pk: &str, c: &CollectionId, add: bool| Change {
            photo: PhotoId::new(&sid, pk),
            op: if add {
                Op::AddToCollection { collection: c.clone() }
            } else {
                Op::RemoveFromCollection { collection: c.clone() }
            },
        };
        // Photos go into an album made in the same write; never into a smart album.
        let plan = source
            .plan_after(
                &[],
                &creates,
                &[member("1", &album, true), member("2", &album, true), member("3", &smart, true)],
            )
            .unwrap();
        assert_eq!(plan.apply.len(), 2);
        assert!(plan.conflicts[0].current.contains("smart album"), "{:?}", plan.conflicts);
        assert_eq!(source.apply(&plan).unwrap().applied, 5);

        let (collections, members) = read(&source);
        let japan = collections.iter().find(|c| c.name == "japan").unwrap().clone();
        assert_eq!((japan.path.as_str(), japan.kind), ("trips / japan", CollectionKind::Album));
        let best = collections.iter().find(|c| c.name == "best").unwrap().clone();
        assert_eq!((best.kind, best.rule.as_ref()), (CollectionKind::Smart, Some(&rule)));
        assert_eq!(members["1"], std::slice::from_ref(&japan.id));
        assert_eq!(members["2"], std::slice::from_ref(&japan.id));
        assert!(members["3"].is_empty());

        // By the catalog's own ids from here on.
        let changes = [
            CollectionChange::Rename { id: japan.id.clone(), name: "nippon".into() },
            CollectionChange::SetRule { id: best.id.clone(), rule: SmartRule { match_all: false, ..rule.clone() } },
        ];
        let plan =
            source.plan_after(&[], &changes, &[member("2", &japan.id, false), member("3", &japan.id, false)]).unwrap();
        assert_eq!((plan.apply.len(), plan.no_ops.len()), (1, 1));
        source.apply(&plan).unwrap();
        let (collections, members) = read(&source);
        assert!(collections.iter().any(|c| c.path == "trips / nippon"));
        assert!(!collections.iter().find(|c| c.id == best.id).unwrap().rule.as_ref().unwrap().match_all);
        assert_eq!(members["1"], std::slice::from_ref(&japan.id));
        assert!(members["2"].is_empty());

        // A group goes with what is in it, links and all; the photos stay.
        let trips = collections.iter().find(|c| c.name == "trips").unwrap().id.clone();
        let delete = [CollectionChange::Delete { id: trips }, CollectionChange::Delete { id: best.id.clone() }];
        source.apply(&source.plan_after(&[], &delete, &[]).unwrap()).unwrap();
        let (collections, members) = read(&source);
        assert!(collections.is_empty(), "{collections:?}");
        assert_eq!(members.len(), 5);
        assert!(members["1"].is_empty());
        let con = rusqlite::Connection::open(source.catalog_path()).unwrap();
        let links: i64 = con
            .query_row(
                "SELECT (SELECT COUNT(*) FROM ZIMAGEINCOLLECTION) + (SELECT COUNT(*) FROM ZVARIANTINCOLLECTION)",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(links, 0);
    }
}
