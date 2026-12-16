//! A book exported: its pages as the book window shows them, for a screen, a printer at
//! home or a print shop. A PDF is the one format so far.
//!
//! The book is laid out as the window lays it out, turned into pages (`c1export::book`),
//! put on sheets (`c1export::impose`) and written (`c1export_pdf`). What is wrong with it is
//! planned first ([`Library::edition_export_plan`]: a photo the library lost, one that prints
//! soft, a text that does not fit); [`Library::edition_export`] then writes it, and gets each
//! photo's picture from its caller, by row, since the previews are kept outside the library.
//!
//! With [`Finals`], the photos go in from their final files instead (`final_photos`): the
//! plan says which photo has which, and an export waits until every photo has one.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::{Context, bail};
use c1export::book::{self, Built, PhotoInfo};
use c1export::impose::{self, Imposition, Paper, PrintRun, Setup, Sheet};
use c1export::{ExportDoc, Item, Level, MmRect, Problem, SizeMm, checks};
use c1export_pdf::Written;
use c1projects::edition::{EditionId, Format};
use serde::{Deserialize, Serialize};

use super::Library;
use super::final_photos::{FinalMatch, FinalState, Finals, Wanted, match_finals};
use crate::previews::PREVIEW_EDGE;

/// What an export is written as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    #[default]
    Pdf,
}

/// How a book is exported.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportPreset {
    pub format: ExportFormat,
    /// How pages go on the file's pages: one each, facing pages side by side, or on paper.
    pub layout: Imposition,
    /// The paper, for a layout that is for paper.
    pub paper: Paper,
    /// Whether the paper's edge stays empty, as a printer at home needs it.
    pub clear_edge: bool,
    /// Pages with their bleed around them, and where to cut: for a print shop. Only for
    /// layouts at the book's own size.
    pub bleed: bool,
    /// Page numbers, as the book window shows them.
    pub folios: bool,
}

impl Default for ExportPreset {
    fn default() -> Self {
        Self {
            format: ExportFormat::Pdf,
            layout: Imposition::Spreads,
            paper: Paper::A4,
            clear_edge: true,
            bleed: false,
            folios: true,
        }
    }
}

impl ExportPreset {
    /// Whether photos are laid past the page's edge: for a shop to cut, or to reach the
    /// paper's edge where a page all but fills it.
    fn bleeds(&self) -> bool {
        if self.layout.on_paper() { !self.clear_edge } else { self.bleed }
    }

    fn setup(&self) -> Setup {
        Setup { layout: self.layout, paper: self.paper, clear_edge: self.clear_edge }
    }
}

/// What exporting a book would give.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ExportPlan {
    /// The book's name: what the file could be called.
    pub name: String,
    pub format: Format,
    /// The book's pages.
    pub pages: usize,
    /// The pages of the file, and their size in mm, with the bleed around them.
    pub sheets: usize,
    pub size: SizeMm,
    /// What it comes to on paper, for a layout that is for paper.
    pub run: Option<PrintRun>,
    /// The sides of the paper to look at before printing, for the same.
    pub preview: Option<Preview>,
    /// The photos it shows, each counted once.
    pub photos: usize,
    /// What is wrong, the worst first, then by page.
    pub problems: Vec<Problem>,
    /// The photos' final files, when they are to come from a folder.
    pub finals: Option<FinalMatch>,
}

/// The sides of the paper, and what is on the book's pages, for the window to draw.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Preview {
    /// A front and its back in turn.
    pub sides: Vec<Sheet>,
    /// The book's pages, as `sides` names them.
    pub pages: Vec<PreviewPage>,
}

/// A page of the book: its size, its number and its photos.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PreviewPage {
    pub trim: SizeMm,
    pub number: Option<u32>,
    pub photos: Vec<PreviewPhoto>,
}

/// A photo on a page, by its row, as [`Item::Image`] places it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PreviewPhoto {
    pub row: u64,
    pub clip: MmRect,
    pub photo: MmRect,
}

fn preview(doc: &ExportDoc, sides: Vec<Sheet>, rows: &HashMap<String, u64>) -> Preview {
    let photo = |item: &Item| match item {
        Item::Image { key, clip, photo } => {
            rows.get(key).map(|row| PreviewPhoto { row: *row, clip: *clip, photo: *photo })
        }
        Item::Text { .. } => None,
    };
    let pages = doc
        .pages
        .iter()
        .map(|p| PreviewPage { trim: p.trim, number: p.number, photos: p.items.iter().filter_map(photo).collect() })
        .collect();
    Preview { sides, pages }
}

/// A book as pages, and the row of each photo it shows.
struct Pages {
    name: String,
    format: Format,
    built: Built,
    rows: HashMap<String, u64>,
    /// The width and height in pixels of the picture each photo is written with.
    pixels: HashMap<String, (u32, u32)>,
    /// What a final file is looked for by.
    wanted: Vec<Wanted>,
}

/// The pixels a print at 300 ppi needs of each photo on its long edge, at the largest size
/// it has on `sheets`.
fn needed(doc: &ExportDoc, sheets: &[Sheet]) -> HashMap<String, u32> {
    let mut out: HashMap<String, u32> = HashMap::new();
    for placed in sheets.iter().flat_map(|s| &s.placed) {
        let Some(page) = doc.pages.get(placed.page) else { continue };
        for item in &page.items {
            if let Item::Image { key, photo, .. } = item {
                let px = (photo.w.max(photo.h) * placed.scale / 25.4 * PRINT_PPI).ceil() as u32;
                let at = out.entry(key.clone()).or_default();
                *at = (*at).max(px);
            }
        }
    }
    out
}

/// The resolution final files are kept at, at most: more only makes the file heavier.
const PRINT_PPI: f64 = 300.0;

impl Library {
    /// The book `edition` as pages for `preset`.
    fn edition_pages(&self, edition: EditionId, preset: &ExportPreset) -> anyhow::Result<Pages> {
        let laid = self.projects().book_layout(edition)?;
        if laid.view.doc.as_book().is_none() {
            bail!("only a book can be exported as a PDF for now");
        }
        let doc = self.projects().doc(laid.version)?.doc;
        let keys = c1projects::book::keys(&laid.book);
        let mut rows = HashMap::new();
        let mut pixels = HashMap::new();
        let mut wanted = Vec::new();
        let looks = self.looks.get(&keys)?;
        let settings = self.class_settings();
        let photos: HashMap<String, PhotoInfo> = self
            .book_photos(&keys)?
            .into_iter()
            .map(|p| {
                if let Some(name) = &p.name {
                    let look = looks.get(&p.key).map(|r| (r.analysis.hash, r.analysis.is_black_and_white(&settings)));
                    let w = Wanted {
                        key: p.key.clone(),
                        row: p.row,
                        name: name.clone(),
                        pages: Vec::new(),
                        shown: p.shown,
                        look,
                    };
                    wanted.push(w);
                }
                if let Some(row) = p.row {
                    rows.insert(p.key.clone(), row);
                }
                if let Some(shown) = p.shown {
                    pixels.insert(p.key.clone(), as_preview(shown));
                }
                let info =
                    PhotoInfo { shown: p.shown, caption: p.caption, subject: p.subject, available: p.row.is_some() };
                (p.key, info)
            })
            .collect();
        let options = book::Options { folios: preset.folios, bleed: preset.bleeds() };
        let name = laid.view.meta.name.trim();
        let name = if name.is_empty() { "Book".to_owned() } else { name.to_owned() };
        let built = book::build(&laid.book, &laid.view.doc, &doc, &photos, &name, options);
        for w in &mut wanted {
            w.pages = built
                .doc
                .pages
                .iter()
                .filter(|p| p.items.iter().any(|i| matches!(i, Item::Image { key, .. } if *key == w.key)))
                .filter_map(|p| p.number)
                .collect();
        }
        // Only the photos the book shows.
        wanted.retain(|w| !w.pages.is_empty());
        Ok(Pages { name, format: laid.book.format, built, rows, pixels, wanted })
    }

    /// The final files of `finals` for the photos of `pages`, and what is wrong: a photo with
    /// none, or with several to choose from. Each photo's pixels are then its file's.
    fn finals(&self, pages: &mut Pages, finals: &Finals) -> anyhow::Result<(FinalMatch, Vec<Problem>)> {
        let found = match_finals(&finals.folder, &pages.wanted, &finals.picked, &self.class_settings())
            .with_context(|| format!("looking in {}", finals.folder.display()))?;
        let mut problems = Vec::new();
        for photo in &found.photos {
            let page = photo.pages.first().copied();
            match photo.state {
                FinalState::Found => {}
                FinalState::Choose => problems.push(Problem::warning(
                    page,
                    format!("Choose the final file of {}: {}", photo.name, photo.why.as_deref().unwrap_or("")),
                )),
                FinalState::Missing => problems.push(Problem::warning(
                    page,
                    format!("{} has no final file: {}", photo.name, photo.why.as_deref().unwrap_or("")),
                )),
            }
        }
        for (key, (_, size)) in found.found() {
            pages.pixels.insert(key, size);
        }
        Ok((found, problems))
    }

    /// What exporting the book `edition` as a PDF with `preset` would give, and what is
    /// wrong with it. Nothing is written and no photo is read.
    ///
    /// With `finals`, the photos' final files are looked for, and their pixels are what
    /// prints soft or not.
    pub fn edition_export_plan(
        &self,
        edition: EditionId,
        preset: &ExportPreset,
        finals: Option<&Finals>,
    ) -> anyhow::Result<ExportPlan> {
        let mut pages = self.edition_pages(edition, preset)?;
        let (finals, lacking) = match finals {
            Some(f) => {
                let (found, problems) = self.finals(&mut pages, f)?;
                (Some(found), problems)
            }
            None => (None, Vec::new()),
        };
        let Pages { name, format, built, rows, pixels, .. } = pages;
        let (sheets, run) = (impose::sheets(&built.doc, preset.setup()), impose::print_run(&built.doc, preset.setup()));
        let mut problems = built.problems;
        problems.extend(lacking);
        problems.extend(checks::printed(&built.doc, &sheets, &pixels, run.as_ref()));
        problems.extend(c1export_pdf::check(&built.doc));
        let size = sheets.first().map_or(SizeMm::default(), |s| {
            let around = if preset.bleed { 2.0 * s.bleed } else { 0.0 };
            SizeMm { w: s.size.w + around, h: s.size.h + around }
        });
        Ok(ExportPlan {
            name,
            format,
            pages: built.doc.pages.len(),
            sheets: sheets.len(),
            size,
            photos: rows.len(),
            problems: sorted(problems),
            run,
            preview: run.map(|_| preview(&built.doc, sheets, &rows)),
            finals,
        })
    }

    /// The book `edition` as a PDF written with `preset`.
    ///
    /// With `finals`, each photo goes in from its final file, made ready for print
    /// (`c1image::printable`): none is written until every photo has one.
    ///
    /// `picture` gives the picture of the photo at a row, as a JPEG (none: it cannot be
    /// had, and the photo is left out and reported, as is one that fails). `progress` hears how many PDF pages of
    /// how many are done, and stops the export by answering false: nothing is returned then.
    pub fn edition_export(
        &self,
        edition: EditionId,
        preset: &ExportPreset,
        finals: Option<&Finals>,
        picture: &mut dyn FnMut(u64) -> anyhow::Result<Option<Vec<u8>>>,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> anyhow::Result<Option<Written>> {
        let mut pages = self.edition_pages(edition, preset)?;
        let files: HashMap<String, PathBuf> = match finals {
            Some(f) => {
                let (found, _) = self.finals(&mut pages, f)?;
                let (_, choose, missing) = found.counts();
                if choose + missing > 0 {
                    let names: Vec<&str> =
                        found.photos.iter().filter(|p| p.state != FinalState::Found).map(|p| p.name.as_str()).collect();
                    bail!("{} photos have no final file yet: {}", names.len(), names.join(", "));
                }
                found.found().into_iter().map(|(key, (path, _))| (key, path)).collect()
            }
            None => HashMap::new(),
        };
        let Pages { built, rows, pixels, wanted, .. } = pages;
        let (sheets, run) = (impose::sheets(&built.doc, preset.setup()), impose::print_run(&built.doc, preset.setup()));
        let needed = needed(&built.doc, &sheets);
        let mut changed = Vec::new();
        let mut broken = Vec::new();
        let mut photo = |key: &str| {
            if let Some(path) = files.get(key) {
                // A final file that cannot be made ready stops the export, as a missing one does.
                let ready = match c1image::printable(path, needed.get(key).copied()) {
                    Ok(ready) => ready,
                    Err(e) => {
                        broken.push(format!("{e}"));
                        return Err(e.into());
                    }
                };
                let named = wanted.iter().find(|w| w.key == key);
                for note in ready.notes {
                    let name = named.map_or(key, |w| w.name.as_str());
                    changed.push(Problem::note(
                        named.and_then(|w| w.pages.first().copied()),
                        format!("The final file of {name} was {note}"),
                    ));
                }
                return Ok(Some(ready.jpeg));
            }
            match rows.get(key) {
                Some(row) => picture(*row),
                None => Ok(None),
            }
        };
        let options = c1export_pdf::Options { bleed: preset.bleed };
        let written = c1export_pdf::write(&built.doc, &sheets, options, &mut photo, progress)?;
        if !broken.is_empty() {
            bail!("a final file cannot be read, so nothing is written: {}", broken.join("; "));
        }
        let Some(mut written) = written else {
            return Ok(None);
        };
        let mut problems = built.problems;
        problems.extend(checks::printed(&built.doc, &sheets, &pixels, run.as_ref()));
        problems.append(&mut written.problems);
        problems.append(&mut changed);
        written.problems = sorted(problems);
        Ok(Some(written))
    }
}

/// The size of the large preview of a photo `w` by `h` pixels.
fn as_preview((w, h): (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(PREVIEW_EDGE) / f64::from(w.max(h).max(1))).min(1.0);
    let edge = |n: u32| (f64::from(n) * scale).round() as u32;
    (edge(w), edge(h))
}

/// Problems with the worst first, then by page, none said twice.
fn sorted(mut problems: Vec<Problem>) -> Vec<Problem> {
    problems.sort_by_key(|p| (p.level != Level::Warning, p.page));
    problems.dedup();
    problems
}
