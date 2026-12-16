//! Opening the catalog safely.
//!
//! Capture One caches the catalog in memory and rewrites it on save, so we never hold it
//! open for long: a snapshot reads from a private copy, and point lookups open the live
//! file read-only for a moment.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, UNIX_EPOCH};

use c1model::source::Result;
use c1model::{Cursor, SourceError};
use rusqlite::{Connection, OpenFlags, OptionalExtension};

use crate::config;

pub(crate) fn db_err(e: rusqlite::Error) -> SourceError {
    if being_saved(&e) {
        return SourceError::Other(BEING_SAVED.into());
    }
    SourceError::Other(format!("catalog: {e}"))
}

/// What is said when another program is writing the catalog as it is read.
pub(crate) const BEING_SAVED: &str = "the catalog is in the middle of a write (Capture One is saving it?); try again in a moment. If this goes on, \
     a write was cut short: open the catalog in Capture One once, which finishes it";

/// Whether `e` says another program is writing the catalog: its rollback journal holds a
/// transaction that a reader may not roll back, or the write holds it locked. SQLite says
/// the first as "attempt to write a readonly database", which reads as something else.
pub(crate) fn being_saved(e: &rusqlite::Error) -> bool {
    match e {
        rusqlite::Error::SqliteFailure(f, _) => {
            f.extended_code == rusqlite::ffi::SQLITE_READONLY_ROLLBACK
                || matches!(f.code, rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked)
        }
        _ => false,
    }
}

/// Whether `e` is [`BEING_SAVED`].
pub(crate) fn is_being_saved(e: &SourceError) -> bool {
    matches!(e, SourceError::Other(m) if m == BEING_SAVED)
}

/// `read` tried again, after longer and longer pauses, while the catalog is being saved.
pub(crate) fn when_saved<T>(pause: Duration, mut read: impl FnMut() -> Result<T>) -> Result<T> {
    let mut attempt = 0;
    loop {
        match read() {
            Err(e) if is_being_saved(&e) && attempt < 4 => {
                attempt += 1;
                thread::sleep(pause * attempt);
            }
            done => return done,
        }
    }
}

fn uri(path: &Path, extra: &str) -> String {
    // SQLite URIs want forward slashes; a Windows drive path becomes file:/C:/...
    let p = path.to_string_lossy().replace('\\', "/");
    let p = if p.starts_with('/') { p } else { format!("/{p}") };
    format!("file:{p}?mode=ro{extra}")
}

/// The live catalog, read-only, for short lookups. Waits briefly if Capture One is
/// mid-write rather than failing.
pub(crate) fn open_live(catalog: &Path) -> Result<Connection> {
    let con = Connection::open_with_flags(
        uri(catalog, ""),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(db_err)?;
    con.busy_timeout(Duration::from_secs(2)).map_err(db_err)?;
    Ok(con)
}

/// Our private copy. `immutable` tells SQLite nobody else touches it, so it skips locking.
pub(crate) fn open_copy(copy: &Path) -> Result<Connection> {
    Connection::open_with_flags(
        uri(copy, "&immutable=1"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_URI | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(db_err)
}

/// `ZVERSIONINFO` keeps one row per Capture One version that ever opened the catalog;
/// the current schema is the newest row.
pub(crate) fn zversion(con: &Connection) -> Result<i64> {
    con.query_row("SELECT ZVERSION FROM ZVERSIONINFO ORDER BY Z_PK DESC LIMIT 1", [], |r| r.get(0))
        .map_err(|e| SourceError::Schema(format!("no ZVERSIONINFO: {e}")))
}

/// Modification time and size: changes whenever Capture One saves.
pub(crate) fn file_cursor(catalog: &Path) -> Result<Cursor> {
    let meta = fs::metadata(catalog)?;
    let mtime = meta.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    Ok(Cursor(format!("{mtime}:{}", meta.len())))
}

/// A copy deleted when dropped.
pub(crate) struct TempCopy(PathBuf);

impl TempCopy {
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempCopy {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// How old a snapshot copy must be before [`remove_stale_copies`] takes it for one left
/// behind: a read takes seconds, so an hour leaves any under way alone.
pub(crate) const STALE_COPY: Duration = Duration::from_secs(3600);

/// Removes the snapshot copies left in `work_dir` by a run that ended mid-read (the app
/// killed, the computer turned off): each is as big as the catalog. Copies of this
/// process, and those younger than `age` (another process may be reading them), stay.
pub(crate) fn remove_stale_copies(work_dir: &Path, age: Duration) {
    let Ok(entries) = fs::read_dir(work_dir) else { return };
    let own = format!("snapshot-{}-", std::process::id());
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("snapshot-") || !name.ends_with(".cocatalogdb") || name.starts_with(&own) {
            continue;
        }
        // Made when copied. On Windows a copy keeps the catalog's modification time and
        // has its own creation time; elsewhere it may be the other way round, or have no
        // creation time at all. The newer of the two is never before the copy.
        let Ok(meta) = entry.metadata() else { continue };
        let made = meta.created().ok().into_iter().chain(meta.modified().ok()).max();
        if made.is_some_and(|t| t.elapsed().is_ok_and(|elapsed| elapsed >= age)) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The first bytes of a rollback journal that holds a transaction (SQLite's `aJournalMagic`).
const JOURNAL_MAGIC: [u8; 8] = [0xd9, 0xd5, 0x05, 0xf9, 0x20, 0xa1, 0x63, 0xd7];

/// Is a write to the catalog under way, or cut short? Then its rollback journal holds a
/// transaction. A journal can also be left behind with its header zeroed, which is what
/// SQLite does to end a transaction without deleting the file: that one is harmless, and
/// taking it for a write would refuse every read and write until something deletes it.
///
/// A journal that is there but cannot be read (another program holds it without sharing,
/// say) counts as hot: a torn copy, or a write over someone else's, is worse than a wait.
pub(crate) fn hot_journal(catalog: &Path) -> bool {
    let mut journal = catalog.as_os_str().to_owned();
    journal.push("-journal");
    let mut head = [0u8; 8];
    match fs::File::open(journal).and_then(|mut f| f.read_exact(&mut head)) {
        Ok(()) => head == JOURNAL_MAGIC,
        // No journal, or one too short to hold a header.
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::UnexpectedEof) => false,
        Err(_) => true,
    }
}

/// Copies the catalog, retrying if it changed while we copied or if a hot journal
/// shows Capture One is mid-transaction. A torn copy would be silently wrong data.
pub(crate) fn copy_for_reading(catalog: &Path, work_dir: &Path) -> Result<TempCopy> {
    copy_with_pauses(catalog, work_dir, Duration::from_millis(500))
}

/// [`copy_for_reading`], waiting `pause` longer before each try than before the last.
fn copy_with_pauses(catalog: &Path, work_dir: &Path, pause: Duration) -> Result<TempCopy> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    fs::create_dir_all(work_dir)?;
    // Unique per copy: several sources (or tests) in one process may share a work dir.
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let target = TempCopy(work_dir.join(format!("snapshot-{}-{n}.cocatalogdb", std::process::id())));
    let mut saving = false;
    for attempt in 0..5 {
        if attempt > 0 {
            thread::sleep(pause * attempt);
        }
        saving = hot_journal(catalog);
        if saving {
            continue;
        }
        let before = file_cursor(catalog)?;
        fs::copy(catalog, target.path())?;
        if file_cursor(catalog)? == before {
            return Ok(target);
        }
    }
    Err(SourceError::Other(if saving {
        "the catalog is in the middle of a write (its rollback journal holds a transaction); try again".into()
    } else {
        "the catalog kept changing while it was copied; try again".into()
    }))
}

/// Where the original file lives, in Windows form.
pub(crate) struct PreviewSource {
    pub sidecar: String,
    pub white_balance: Option<[f32; 3]>,
    /// Clockwise degrees, a multiple of 90.
    pub rotation: u16,
    /// Black and white is switched on, or the film curve is a monochrome simulation.
    pub monochrome: bool,
    /// Clockwise degrees beyond `rotation`.
    pub straighten: f32,
    pub crop: Option<c1model::Crop>,
    pub local_contrast: c1model::LocalContrast,
}

/// Where the variant's `.cop` preview should be, and how to render it.
///
/// White balance comes from the combined layer when it has one: that is what Capture One
/// renders, styles included, and across 300 sampled variants it matched Capture One's own
/// thumbnails best (48% closest; the default layer, 25%).
///
/// The preview is the whole sensor image as shot: no crop, straightening or perspective
/// fix (600 sampled variants, 400 of them cropped; the thumbnail is straightened and
/// fixed but not cropped either). `ZROTATION` on the combined layer is the clockwise turn
/// Capture One shows it with, the user's own rotation included; what is left beyond the
/// quarter turn is the straightening. `ZCROP` is applied after both; without one, a
/// straightened picture is cut to what the turn fills.
///
/// Black and white is either `ZBWENABLED` or a monochrome film simulation (Fuji ACROS,
/// Monochrome, Sepia) as the film curve. Neither catches a raw shot in ACROS whose curve
/// is "Auto": the simulation is then read from the raw file, which the catalog does not
/// record. Capture One's thumbnail shows it, so callers should check that as well.
pub(crate) fn preview_source(con: &Connection, variant_pk: i64) -> Result<Option<PreviewSource>> {
    con.query_row(
        "SELECT i.ZSIDECARPATH, c.ZROTATION, c.ZBWENABLED, c.ZFILMCURVE,
                c.ZWHITEBALANCE, a.ZWHITEBALANCE, d.ZWHITEBALANCE,
                c.ZCROP, i.ZWIDTH, i.ZHEIGHT, c.ZCLARITY, c.ZCLARITYSTRUCTURE
           FROM ZVARIANT v
           JOIN ZIMAGE i             ON i.Z_PK = v.ZIMAGE
           LEFT JOIN ZVARIANTLAYER c ON c.Z_PK = v.ZCOMBINEDSETTINGS
           LEFT JOIN ZVARIANTLAYER a ON a.Z_PK = v.ZADJUSTMENTLAYER
           LEFT JOIN ZVARIANTLAYER d ON d.Z_PK = v.ZDEFAULTLAYER
          WHERE v.Z_PK = ?",
        [variant_pk],
        |r| {
            let sidecar = r.get::<_, Option<String>>(0)?.unwrap_or_default();
            let degrees = r.get::<_, Option<f64>>(1)?.unwrap_or(0.0);
            let rotation = config::quarter_turn(degrees);
            let curve = r.get::<_, Option<String>>(3)?.unwrap_or_default().to_lowercase();
            let monochrome = r.get::<_, Option<i64>>(2)?.unwrap_or(0) != 0
                || ["acros", "monochrome", "sepia"].iter().any(|k| curve.contains(k));
            let mut white_balance = None;
            for column in 4..=6 {
                if let Some(wb) = r.get::<_, Option<String>>(column)?.as_deref().and_then(config::parse_white_balance) {
                    white_balance = Some(wb);
                    break;
                }
            }
            let (width, height) =
                (r.get::<_, Option<f64>>(8)?.unwrap_or(0.0), r.get::<_, Option<f64>>(9)?.unwrap_or(0.0));
            let crop = r
                .get::<_, Option<String>>(7)?
                .and_then(|c| config::display_crop(&c, width, height, degrees))
                .or_else(|| config::straightened_crop(width, height, degrees));
            let straighten = config::straightening(degrees);
            let local_contrast = c1model::LocalContrast {
                clarity: r.get::<_, Option<f64>>(10)?.unwrap_or(0.0) as f32,
                structure: r.get::<_, Option<f64>>(11)?.unwrap_or(0.0) as f32,
            };
            Ok(PreviewSource { sidecar, white_balance, rotation, monochrome, straighten, crop, local_contrast })
        },
    )
    .optional()
    .map_err(db_err)
}

/// Every variant's image sidecar path, which names its `.cop` preview
/// ([`config::preview_path`]).
pub(crate) fn preview_sidecars(con: &Connection) -> Result<Vec<(i64, String)>> {
    let mut statement = con
        .prepare("SELECT v.Z_PK, i.ZSIDECARPATH FROM ZVARIANT v JOIN ZIMAGE i ON i.Z_PK = v.ZIMAGE")
        .map_err(db_err)?;
    let rows = statement
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?.unwrap_or_default())))
        .map_err(db_err)?;
    rows.collect::<rusqlite::Result<_>>().map_err(db_err)
}

/// The crop of every variant that has one (its own, or the one straightening makes),
/// measured for its `.cot` thumbnail, which is straightened onto a grown canvas already.
pub(crate) fn thumbnail_crops(con: &Connection) -> Result<std::collections::HashMap<i64, c1model::Crop>> {
    let mut statement = con
        .prepare(
            "SELECT v.Z_PK, c.ZCROP, c.ZROTATION, i.ZWIDTH, i.ZHEIGHT
               FROM ZVARIANT v
               JOIN ZIMAGE i             ON i.Z_PK = v.ZIMAGE
               JOIN ZVARIANTLAYER c ON c.Z_PK = v.ZCOMBINEDSETTINGS
              WHERE c.ZCROP IS NOT NULL OR (c.ZROTATION IS NOT NULL AND c.ZROTATION <> 0)",
        )
        .map_err(db_err)?;
    let rows = statement
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
            ))
        })
        .map_err(db_err)?;
    let mut crops = std::collections::HashMap::new();
    for row in rows {
        let (vpk, crop, degrees, width, height) = row.map_err(db_err)?;
        let crop = crop
            .and_then(|c| config::display_crop(&c, width, height, degrees))
            .or_else(|| config::straightened_crop(width, height, degrees));
        if let Some(crop) = crop {
            crops.insert(vpk, config::on_canvas(crop, width, height, degrees));
        }
    }
    Ok(crops)
}

pub(crate) fn original_path(con: &Connection, catalog_dir: &Path, variant_pk: i64) -> Result<Option<String>> {
    con.query_row(
        "SELECT p.ZWINROOT, p.ZRELATIVEPATH, p.ZISRELATIVE, i.ZIMAGEFILENAME
           FROM ZVARIANT v
           JOIN ZIMAGE i        ON i.Z_PK = v.ZIMAGE
           JOIN ZPATHLOCATION p ON p.Z_PK = i.ZIMAGELOCATION
          WHERE v.Z_PK = ?",
        [variant_pk],
        |r| {
            Ok(config::original_path(
                &r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                &r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                &r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                r.get::<_, Option<bool>>(2)?.unwrap_or(false),
                catalog_dir,
            ))
        },
    )
    .optional()
    .map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_left_by_other_runs_go_once_they_are_old() {
        let dir = tempfile::tempdir().unwrap();
        let file = |name: &str| {
            let path = dir.path().join(name);
            fs::write(&path, b"copy").unwrap();
            path
        };
        let own = file(&format!("snapshot-{}-0.cocatalogdb", std::process::id()));
        let copy = file("snapshot-1-0.cocatalogdb");
        let other = file("notes.txt");
        // Not old enough yet: an hour has not gone by.
        remove_stale_copies(dir.path(), STALE_COPY);
        assert!(own.exists() && copy.exists() && other.exists());
        // Old enough: only another run's copy goes.
        thread::sleep(Duration::from_millis(50));
        remove_stale_copies(dir.path(), Duration::from_millis(10));
        assert!(own.exists() && other.exists());
        assert!(!copy.exists(), "a copy left by another run goes");
    }

    /// A journal of `len` bytes beginning with `head`.
    fn journal(catalog: &Path, head: &[u8], len: usize) {
        let mut bytes = head.to_vec();
        bytes.resize(len.max(head.len()), 7);
        fs::write(catalog.with_extension("cocatalogdb-journal"), bytes).unwrap();
    }

    #[test]
    fn only_a_journal_holding_a_transaction_is_hot() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("c.cocatalogdb");
        fs::write(&catalog, b"catalog").unwrap();
        assert!(!hot_journal(&catalog), "no journal");
        journal(&catalog, b"", 0);
        assert!(!hot_journal(&catalog), "an empty journal");
        // What SQLite leaves when it ends a transaction without deleting the journal.
        journal(&catalog, &[0; 28], 53_864);
        assert!(!hot_journal(&catalog), "a journal with its header zeroed");
        journal(&catalog, &JOURNAL_MAGIC[..4], 4);
        assert!(!hot_journal(&catalog), "a journal cut short in its header");
        journal(&catalog, &JOURNAL_MAGIC, 512);
        assert!(hot_journal(&catalog), "a journal holding a transaction");
    }

    /// A catalog with its version record, as Capture One 16.9 leaves it.
    fn versioned(catalog: &Path) {
        let con = Connection::open(catalog).unwrap();
        con.execute_batch(
            "CREATE TABLE ZVERSIONINFO (Z_PK INTEGER PRIMARY KEY, ZVERSION INTEGER, ZAUTHOR TEXT);
             INSERT INTO ZVERSIONINFO VALUES (1, 160906, '16.9.1.3943 Pro Win');",
        )
        .unwrap();
    }

    #[test]
    fn a_catalog_being_saved_is_said_so_and_waited_for() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("c.cocatalogdb");
        versioned(&catalog);
        let read = || open_live(&catalog).and_then(|con| crate::compat::read_version(&con));
        assert_eq!(read().unwrap().schema, 160906);
        // Capture One mid-write: its journal holds the transaction.
        journal(&catalog, &JOURNAL_MAGIC, 4096);
        let Err(e) = read() else { panic!("read in the middle of a write") };
        assert!(is_being_saved(&e), "not taken for another kind of file: {e}");
        // Done saving while the reader waits: it reads.
        let journal = catalog.with_extension("cocatalogdb-journal");
        let done = thread::spawn(move || {
            thread::sleep(Duration::from_millis(30));
            fs::remove_file(journal).unwrap();
        });
        assert_eq!(when_saved(Duration::from_millis(20), read).unwrap().schema, 160906);
        done.join().unwrap();
    }

    #[test]
    fn a_journal_that_cannot_be_read_is_hot() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("c.cocatalogdb");
        fs::write(&catalog, b"catalog").unwrap();
        // Opening or reading a directory fails, on Windows and elsewhere, with neither
        // NotFound nor UnexpectedEof: as a journal held without sharing would.
        fs::create_dir(catalog.with_extension("cocatalogdb-journal")).unwrap();
        assert!(hot_journal(&catalog));
    }

    #[test]
    fn a_spent_journal_does_not_stop_a_copy_and_a_hot_one_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("c.cocatalogdb");
        fs::write(&catalog, b"catalog").unwrap();
        journal(&catalog, &[0; 28], 4096);
        let copy = copy_for_reading(&catalog, &dir.path().join("work")).unwrap();
        assert_eq!(fs::read(copy.path()).unwrap(), b"catalog");

        journal(&catalog, &JOURNAL_MAGIC, 4096);
        // Short pauses: every try finds the journal, so all of them are waited out.
        let Err(SourceError::Other(e)) = copy_with_pauses(&catalog, &dir.path().join("work"), Duration::from_millis(1))
        else {
            panic!("a copy taken mid-write")
        };
        assert!(e.contains("middle of a write"), "{e}");
    }
}
