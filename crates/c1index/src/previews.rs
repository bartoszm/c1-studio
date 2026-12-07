//! Large previews (the viewer, Compare, and soon the book's spreads), kept on disk once
//! made. Making one decodes the source's preview (50 MB and more, ~300 ms) and encodes a
//! JPEG; a book of a hundred spreads asks for hundreds. So each is kept, with a note of
//! what it was made from (the file's size and modification time, how it is rendered, and
//! by which renderer, [`RENDER`]), and made again only when that changes. Only so many
//! are made at once ([`MAKERS`] by default), two asking for the same photo share one
//! making, and the oldest used are let go past a size ([`CAP_BYTES`]).
//!
//! A caller that must not hold a thread while it waits (the app's image protocol) looks
//! for a kept preview first ([`Previews::find`]) and waits for its turn on its own before
//! asking for one to be made.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use c1model::{ImageRef, ImageTier, PhotoId, PhotoSource};
use serde::{Deserialize, Serialize};

use crate::gate::{Gate, lock};

/// Previews made at once by default, by everyone. Each holds a decoded preview in memory.
pub const MAKERS: usize = 2;
/// The most the kept previews take on disk; past it the ones used longest ago go.
pub const CAP_BYTES: u64 = 1 << 30;
/// The longer edge of a preview made from an original: what Capture One's own mostly are.
pub const PREVIEW_EDGE: u32 = 2560;
const QUALITY: u8 = 90;
/// The renderer's version. Bump it with any change to what a preview looks like
/// ([`QUALITY`], [`PREVIEW_EDGE`], `c1image`'s decoding, colours, turning, cropping): the
/// previews kept by an older build are then made again.
pub const RENDER: u32 = 1;

/// A large JPEG of a photo, and the tier it was made from.
#[derive(Clone, Debug, PartialEq)]
pub struct Large {
    pub jpeg: Vec<u8>,
    pub tier: ImageTier,
}

/// What a preview is made from: the tier, how to render it, and the file as it was, so a
/// new render of it is noticed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Recipe {
    tier: ImageTier,
    image: ImageRef,
    size: u64,
    modified: u64,
    /// The modification time of the file its colours are taken from, if any.
    look: Option<u64>,
}

fn modified(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos() as u64;
    Some((meta.len(), at))
}

impl Recipe {
    /// `None` when the file cannot be looked at: as good as not there.
    fn of(tier: ImageTier, image: &ImageRef) -> Option<Self> {
        let (size, at) = modified(&image.path)?;
        let look = image.look.as_deref().and_then(modified).map(|(_, at)| at);
        Some(Self { tier, image: image.clone(), size, modified: at, look })
    }

    /// Whether the files are still as this says.
    fn still(&self) -> bool {
        Recipe::of(self.tier, &self.image).as_ref() == Some(self)
    }
}

/// The note kept beside a preview (`<name>.json`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Record {
    /// The renderer that made it ([`RENDER`]); 0 for one made before it was noted.
    #[serde(default)]
    render: u32,
    from: Recipe,
    /// The source's preview, there but unreadable, so the original was used.
    passed_over: Option<Recipe>,
}

/// How often previews were found kept, and how many were made: for the log and benches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Counts {
    pub kept: u64,
    pub made: u64,
}

pub struct Previews {
    dir: PathBuf,
    cap: u64,
    gate: Gate,
    /// One lock per photo being made, so a second request waits for the first.
    making: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// What the kept previews take on disk, once counted. Held while one is written, so
    /// two written at once are counted once each.
    used: Mutex<Option<u64>>,
    kept: AtomicU64,
    made: AtomicU64,
    /// Called between making a preview and checking its files did not change meanwhile.
    #[cfg(test)]
    pub(crate) rendered: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

/// A preview made: what it was made from, as the files were before it was made.
struct Made {
    large: Large,
    from: Option<Recipe>,
    passed_over: Option<Recipe>,
}

impl Previews {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self::with(dir, CAP_BYTES, MAKERS)
    }

    pub fn with_cap(dir: impl Into<PathBuf>, cap: u64) -> Self {
        Self::with(dir, cap, MAKERS)
    }

    /// Kept in `dir`, up to `cap` bytes, `makers` made at once.
    pub fn with(dir: impl Into<PathBuf>, cap: u64, makers: usize) -> Self {
        Self {
            dir: dir.into(),
            cap,
            gate: Gate::new(makers),
            making: Mutex::default(),
            used: Mutex::default(),
            kept: AtomicU64::new(0),
            made: AtomicU64::new(0),
            #[cfg(test)]
            rendered: Mutex::default(),
        }
    }

    pub fn counts(&self) -> Counts {
        Counts { kept: self.kept.load(Ordering::Relaxed), made: self.made.load(Ordering::Relaxed) }
    }

    fn path(&self, id: &PhotoId) -> PathBuf {
        let name: String =
            id.ext.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
        self.dir.join(format!("{name}.jpg"))
    }

    /// The preview kept for `id` when it is still what [`Previews::get`] would make, without
    /// making anything: a source that makes its previews itself is not asked to.
    pub fn find(&self, source: &dyn PhotoSource, id: &PhotoId, or_original: bool) -> anyhow::Result<Option<Large>> {
        let preview = source.image(id, ImageTier::Preview)?;
        let now = preview.as_ref().and_then(|p| Recipe::of(ImageTier::Preview, p));
        self.kept(source, id, now.as_ref(), or_original)
    }

    /// The large preview of `id`: the source's preview; else, with `or_original`, its
    /// original scaled to [`PREVIEW_EDGE`] when that can be reached (also when the preview
    /// is there but unreadable); else none. Kept from before when what it is made from
    /// has not changed.
    pub fn get(&self, source: &dyn PhotoSource, id: &PhotoId, or_original: bool) -> anyhow::Result<Option<Large>> {
        let preview = source.image_or_make(id, ImageTier::Preview)?;
        let now = preview.as_ref().and_then(|p| Recipe::of(ImageTier::Preview, p));
        if let Some(found) = self.kept(source, id, now.as_ref(), or_original)? {
            return Ok(Some(found));
        }
        let one = lock(&self.making).entry(id.ext.clone()).or_default().clone();
        let result = (|| {
            let _mine = lock(&one);
            // Made by another request while this one waited.
            if let Some(found) = self.kept(source, id, now.as_ref(), or_original)? {
                return Ok(Some(found));
            }
            let _turn = self.gate.enter();
            let Some(made) = render(source, id, preview, or_original)? else { return Ok(None) };
            self.made.fetch_add(1, Ordering::Relaxed);
            #[cfg(test)]
            {
                let hook = lock(&self.rendered).clone();
                if let Some(hook) = hook {
                    hook();
                }
            }
            // Kept only when the files are as they were before it was made: one Capture
            // One rewrote meanwhile is shown, and made again next time.
            match made.from {
                Some(from) if from.still() && made.passed_over.as_ref().is_none_or(Recipe::still) => {
                    let record = Record { render: RENDER, from, passed_over: made.passed_over };
                    if let Err(e) = self.keep(id, &made.large.jpeg, &record) {
                        eprintln!("preview of {} not kept: {e:#}", id.ext);
                    }
                }
                _ => {}
            }
            Ok(Some(made.large))
        })();
        // Every handle to the lock is taken and let go under the map's lock, so the last
        // request out finds only the map's and its own.
        let mut making = lock(&self.making);
        if making.get(&id.ext).is_some_and(|m| Arc::ptr_eq(m, &one)) && Arc::strong_count(&one) == 2 {
            making.remove(&id.ext);
        }
        result
    }

    /// The preview kept for `id`, if it was made by this renderer from what it would be
    /// made from now: the preview `now`; or with `or_original`, the original when the
    /// preview is not there, or is the one passed over as unreadable.
    fn kept(
        &self,
        source: &dyn PhotoSource,
        id: &PhotoId,
        now: Option<&Recipe>,
        or_original: bool,
    ) -> anyhow::Result<Option<Large>> {
        let path = self.path(id);
        // A note that does not read (cut short, or of a newer build) is as none.
        let Some(record) = std::fs::read(path.with_extension("json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Record>(&bytes).ok())
        else {
            return Ok(None);
        };
        let fresh = record.render == RENDER
            && match record.from.tier {
                ImageTier::Preview => now == Some(&record.from),
                ImageTier::Original if or_original && (now.is_none() || now == record.passed_over.as_ref()) => {
                    let original = source.image(id, ImageTier::Original)?;
                    original.and_then(|o| Recipe::of(ImageTier::Original, &o)).as_ref() == Some(&record.from)
                }
                _ => false,
            };
        if !fresh {
            return Ok(None);
        }
        // Let go meanwhile (the cap): made again.
        let Ok(jpeg) = std::fs::read(&path) else { return Ok(None) };
        // Used now: the last to go.
        if let Ok(file) = std::fs::File::options().write(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        self.kept.fetch_add(1, Ordering::Relaxed);
        Ok(Some(Large { jpeg, tier: record.from.tier }))
    }

    /// Keeps a preview made, and lets the oldest used go when they take too much.
    fn keep(&self, id: &PhotoId, jpeg: &[u8], record: &Record) -> anyhow::Result<()> {
        let mut used = lock(&self.used);
        std::fs::create_dir_all(&self.dir)?;
        let path = self.path(id);
        let before = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let part = path.with_extension("part");
        std::fs::write(&part, jpeg)?;
        std::fs::rename(&part, &path)?;
        std::fs::write(path.with_extension("json"), serde_json::to_vec(record)?)?;
        let total = match *used {
            Some(n) => n.saturating_sub(before) + jpeg.len() as u64,
            // Counted from the disk, this one with them.
            None => self.count(),
        };
        *used = Some(if total > self.cap { self.trim() } else { total });
        Ok(())
    }

    /// What the kept previews take.
    fn count(&self) -> u64 {
        self.entries().iter().map(|(_, size, _)| size).sum()
    }

    /// The kept previews, with their size and when they were last used. Notes left without
    /// their preview (one let go while it was being kept) are taken out on the way.
    fn entries(&self) -> Vec<(PathBuf, u64, SystemTime)> {
        let Ok(dir) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        dir.filter_map(|e| {
            let e = e.ok()?;
            let path = e.path();
            let ext = path.extension()?.to_str()?.to_owned();
            if ext == "json" && !path.with_extension("jpg").exists() {
                let _ = std::fs::remove_file(&path);
            }
            if ext != "jpg" {
                return None;
            }
            let meta = e.metadata().ok()?;
            Some((path, meta.len(), meta.modified().ok()?))
        })
        .collect()
    }

    /// Lets the previews used longest ago go, down to nine tenths of the cap; what is left.
    fn trim(&self) -> u64 {
        let mut entries = self.entries();
        entries.sort_by_key(|(_, _, at)| *at);
        let mut total: u64 = entries.iter().map(|(_, size, _)| size).sum();
        let goal = self.cap / 10 * 9;
        for (path, size, _) in entries {
            if total <= goal {
                break;
            }
            if std::fs::remove_file(&path).is_ok() {
                let _ = std::fs::remove_file(path.with_extension("json"));
                total -= size;
            }
        }
        total
    }
}

/// A large JPEG of the photo and the tier it was made from: the source's preview; else,
/// with `or_original`, its original scaled to [`PREVIEW_EDGE`] when that can be reached,
/// also when the preview is there but cannot be read (a `.cop` Capture One left empty or
/// cut short); else none. Not kept: see [`Previews::get`].
pub fn large_image(source: &dyn PhotoSource, id: &PhotoId, or_original: bool) -> anyhow::Result<Option<Large>> {
    let preview = source.image_or_make(id, ImageTier::Preview)?;
    Ok(render(source, id, preview, or_original)?.map(|made| made.large))
}

/// [`large_image`] from the preview `preview` looked up, with what it was made from (and
/// the preview passed over as unreadable), as the files were before it was made.
fn render(
    source: &dyn PhotoSource,
    id: &PhotoId,
    preview: Option<ImageRef>,
    or_original: bool,
) -> anyhow::Result<Option<Made>> {
    let unreadable = match preview {
        Some(preview) => {
            let from = Recipe::of(ImageTier::Preview, &preview);
            match c1image::load(&preview) {
                Ok(pixels) => {
                    let large = Large { jpeg: c1image::encode_jpeg(&pixels, QUALITY), tier: ImageTier::Preview };
                    return Ok(Some(Made { large, from, passed_over: None }));
                }
                Err(e) if or_original => Some((e, from)),
                Err(e) => return Err(e.into()),
            }
        }
        None => None,
    };
    let original = if or_original { source.image(id, ImageTier::Original)? } else { None };
    match (original, unreadable) {
        (Some(original), unreadable) => {
            let from = Recipe::of(ImageTier::Original, &original);
            let pixels = c1image::load_fitted(&original, PREVIEW_EDGE)?;
            let large = Large { jpeg: c1image::encode_jpeg(&pixels, QUALITY), tier: ImageTier::Original };
            // An unreadable preview that could not be looked at is not remembered.
            let passed_over = match unreadable {
                Some((_, Some(p))) => Some(p),
                Some((_, None)) => return Ok(Some(Made { large, from: None, passed_over: None })),
                None => None,
            };
            Ok(Some(Made { large, from, passed_over }))
        }
        (None, Some((e, _))) => Err(e.into()),
        (None, None) => Ok(None),
    }
}

#[cfg(test)]
#[path = "previews_tests.rs"]
mod tests;
