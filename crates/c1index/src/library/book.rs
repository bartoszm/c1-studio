//! What a book needs of the library: each photo's shape, size, caption and subject (to
//! crop around), and a caption written back to the source ("Zapisz do C1"), queued as
//! other edits are.

use std::collections::HashMap;

use anyhow::{anyhow, bail};
use c1model::{Op, Photo};
use c1projects::SlotId;
use c1projects::book::Action;
use c1projects::edition::{Content, EditionId, EditionKind};
use c1projects::publish::{self, Made, Shown};
use serde::Serialize;

use super::Library;
use crate::projects::{EditionView, PhotoState};

/// A photo a book shows, as the library has it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BookPhoto {
    pub key: String,
    /// Its row, for its picture; none when it is missing.
    pub row: Option<u64>,
    pub state: PhotoState,
    /// Width × height in pixels as shown (turned and cropped in the source), when known:
    /// its shape, and how sharp it prints.
    pub shown: Option<(u32, u32)>,
    /// Its caption in the source.
    pub caption: Option<String>,
    /// Where its subject is, in fractions of the picture: a crop starts centred there.
    pub subject: Option<[f32; 2]>,
}

impl Library {
    /// The photos `keys` as a book lays them out, in the same order.
    pub fn book_photos(&self, keys: &[String]) -> anyhow::Result<Vec<BookPhoto>> {
        let found = self.project_photos(keys)?;
        let rows: Vec<u64> = found.iter().filter_map(|p| p.row).collect();
        let mut photos: HashMap<u64, Photo> = HashMap::new();
        self.store.photos(&rows, |row, photo| {
            photos.insert(row, photo);
        })?;
        let framings = self.framings(&rows)?;
        Ok(found
            .into_iter()
            .map(|p| {
                let photo = p.row.and_then(|row| photos.get(&row));
                BookPhoto {
                    shown: photo.and_then(|ph| ph.edit.shown),
                    caption: photo.and_then(|ph| ph.iptc.description.clone()).filter(|c| !c.is_empty()),
                    subject: p.row.and_then(|row| framings.get(&row)).and_then(|f| f.subject),
                    key: p.key,
                    row: p.row,
                    state: p.state,
                }
            })
            .collect())
    }

    /// The book `edition` as a publication: its pages in millimetres, what the library knows
    /// of each photo used to crop it as the editor does, and what had to be left out. Only
    /// books are made into one.
    pub fn book_publication(&self, edition: EditionId) -> anyhow::Result<Made> {
        let (laid, story) = self.projects().edition_laid(edition, &|keys| self.shapes(keys))?;
        match laid.view.doc.kind() {
            EditionKind::Book => {}
            EditionKind::Walls => bail!("Walls cannot be exported yet: only books can."),
            EditionKind::Unknown => bail!("This edition is of a kind only a newer C1 Studio knows."),
        }
        let mut keys: Vec<String> =
            laid.book.spreads.iter().flat_map(|s| &s.frames).filter_map(|f| f.key.clone()).collect();
        keys.sort();
        keys.dedup();
        let photos: HashMap<String, BookPhoto> =
            self.book_photos(&keys)?.into_iter().map(|p| (p.key.clone(), p)).collect();
        let shown = |key: &str| {
            let p = photos.get(key).filter(|p| p.row.is_some())?;
            Some(Shown { size: p.shown, subject: p.subject, caption: p.caption.clone() })
        };
        let name = &laid.view.meta.name;
        let title = if name.is_empty() { self.projects().project(laid.view.project)?.meta.name } else { name.clone() };
        let mut made = publish::from_book(&laid.book, &story, &laid.view.doc, &title, &shown);
        if laid.version_gone {
            let project = self.projects().project(laid.view.project)?;
            let now = project.versions.iter().find(|v| v.id == laid.version).map_or("?", |v| v.meta.name.as_str());
            let note = format!("The version this book laid out was deleted: it lays out “{now}” now.");
            made.warnings.insert(0, note);
        }
        Ok(made)
    }

    /// The shapes of the photos `keys` as shown (turned and cropped in the source), width by
    /// height, by key; one the library does not have, or whose shape it does not know, is
    /// left out. Read once for each generation of the index.
    pub fn shapes(&self, keys: &[String]) -> anyhow::Result<HashMap<String, (u32, u32)>> {
        let generation = self.reader.searcher().generation().generation_id();
        let mut cache = self.shape_cache.lock().unwrap();
        if cache.0 != generation {
            *cache = (generation, HashMap::new());
        }
        let missing: Vec<&str> = keys.iter().map(String::as_str).filter(|k| !cache.1.contains_key(*k)).collect();
        if !missing.is_empty() {
            let rows = self.store.rows_of(missing.iter().copied())?;
            let keyed: HashMap<u64, &str> = rows.iter().copied().collect();
            let found: Vec<u64> = rows.iter().map(|(row, _)| *row).collect();
            let mut shown: HashMap<&str, Option<(u32, u32)>> = missing.iter().map(|k| (*k, None)).collect();
            self.store.photos(&found, |row, photo| {
                if let Some(key) = keyed.get(&row) {
                    shown.insert(key, photo.edit.shown);
                }
            })?;
            cache.1.extend(shown.into_iter().map(|(k, s)| (k.to_owned(), s)));
        }
        Ok(keys.iter().filter_map(|k| Some((k.clone(), cache.1.get(k).copied().flatten()?))).collect())
    }

    /// The photo the slot `slot` shows in the edition `edition`, and its row.
    fn shown_in(&self, edition: EditionId, slot: SlotId) -> anyhow::Result<(String, u64)> {
        let laid = self.projects().book_layout(edition)?;
        let key = laid
            .book
            .spreads
            .iter()
            .flat_map(|s| s.frames.iter())
            .find(|f| f.content == Content::Slot { slot })
            .and_then(|f| f.key.clone())
            .ok_or_else(|| anyhow!("the book shows no photo for that slot"))?;
        let row = self
            .project_photos(std::slice::from_ref(&key))?
            .into_iter()
            .find_map(|p| p.row)
            .ok_or_else(|| anyhow!("the library no longer has the photo {key}"))?;
        Ok((key, row))
    }

    /// Sets a slot's caption in an edition: none, or the source's own caption, follows the
    /// source again; any other text is the edition's own.
    pub fn edition_caption(
        &self,
        edition: EditionId,
        slot: SlotId,
        text: Option<String>,
        at: i64,
    ) -> anyhow::Result<EditionView> {
        let text = match text {
            Some(text) => {
                let (key, _) = self.shown_in(edition, slot)?;
                let source = self.book_photos(&[key])?.pop().and_then(|p| p.caption);
                (source.as_deref() != Some(text.as_str())).then_some(text)
            }
            None => None,
        };
        self.projects().act(edition, &[Action::SetCaption { slot, text }], "Caption".into(), at)
    }

    /// Queues a slot's caption in an edition as the caption of the photo it shows, in the
    /// source, as other edits are. The edition keeps its own text until the source has it
    /// ([`Library::settle`] then lets it follow the source again), so an edit discarded
    /// before it is written loses nothing.
    pub fn caption_to_source(&self, edition: EditionId, slot: SlotId, at: i64) -> anyhow::Result<EditionView> {
        let view = self.projects().edition(edition)?;
        let Some(text) = view.doc.captions.get(&slot).cloned() else {
            bail!("the edition has no caption of its own for that slot");
        };
        let (key, row) = self.shown_in(edition, slot)?;
        let queued = self.edit_photos(&[row], |_, photo| {
            let mut value = photo.iptc.clone();
            value.description = Some(text.clone());
            Ok(if value == photo.iptc { Vec::new() } else { vec![Op::SetIptc { base: photo.iptc.clone(), value }] })
        })?;
        // The source has that caption already, nothing on its way: follow it now.
        let on_its_way = self
            .pending()?
            .iter()
            .any(|p| p.pending.change.photo.key() == key && matches!(p.pending.change.op, Op::SetIptc { .. }));
        if queued.is_empty() && !on_its_way {
            self.projects().follow_captions(&HashMap::from([(key, text)]), at)?;
            return self.projects().edition(edition);
        }
        Ok(view)
    }
}
