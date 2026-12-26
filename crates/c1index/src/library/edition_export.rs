//! A book exported: its pages as the book window shows them, for a screen, a printer at
//! home or a print shop as a PDF, or online as a zine to page through in a browser.
//!
//! The book is laid out as the window lays it out, turned into pages (`c1export::book`),
//! put on sheets (`c1export::impose`) and written (`c1export_pdf`, or `c1export_html` for a
//! zine, [`Library::edition_export_zine`]). What is wrong with it is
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
use c1export::impose::{self, Blanks, Imposition, Paper, PrintRun, Setup, Sheet};
use c1export::{ExportDoc, Item, Level, MmRect, Problem, SizeMm, checks};
use c1export_html::{Form, Sharing, Zine};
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
    /// An online zine: HTML to page through in a browser.
    Zine,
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
    /// A booklet's cover as a file of its own, for other paper.
    pub cover_apart: bool,
    /// On paper: marks at the pages' corners to trim to, photos running past them.
    pub marks: bool,
    /// A booklet's pages moved towards the fold for paper of this weight (g/m²).
    pub creep: Option<u16>,
    /// Where the blank pages go that a booklet needs.
    pub blanks: Blanks,
    /// Pages with their bleed around them, and where to cut: for a print shop. Only for
    /// layouts at the book's own size.
    pub bleed: bool,
    /// Page numbers on the pages the book numbers (its *Page numbers* say which); off,
    /// none (`c1cat --no-folios`).
    pub folios: bool,
    /// How a zine is written: a folder to put on a site, or one file to send.
    pub form: Form,
}

impl Default for ExportPreset {
    fn default() -> Self {
        Self {
            format: ExportFormat::Pdf,
            layout: Imposition::Spreads,
            paper: Paper::A4,
            clear_edge: true,
            cover_apart: false,
            marks: false,
            creep: None,
            blanks: Blanks::End,
            bleed: false,
            folios: true,
            form: Form::Folder,
        }
    }
}

impl ExportPreset {
    /// Whether photos are laid past the page's edge: for a shop to cut, to be trimmed
    /// at the marks, or to reach the paper's edge where a page all but fills it.
    fn bleeds(&self) -> bool {
        match self.format {
            ExportFormat::Zine => false,
            ExportFormat::Pdf if self.layout.on_paper() => !self.clear_edge || self.marks,
            ExportFormat::Pdf => self.bleed,
        }
    }

    fn setup(&self) -> Setup {
        // A zine shows the book as it opens.
        let layout = if self.format == ExportFormat::Zine { Imposition::Spreads } else { self.layout };
        Setup {
            layout,
            paper: self.paper,
            clear_edge: self.clear_edge,
            cover_apart: self.cover_apart,
            marks: self.marks,
            creep: self.creep,
            blanks: self.blanks,
        }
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
    /// Whether it has a cover, which a booklet can have apart.
    pub has_cover: bool,
    /// The pages of the file (of both, with the cover apart), and their size in mm, with the bleed around them.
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
    /// About how many bytes a zine comes to; none for a PDF.
    pub bytes: Option<u64>,
    /// For a zine, the photos a link to it can show, in the book's order.
    pub pictures: Vec<PlanPicture>,
}

/// A photo of the book, by its key and its row (for its thumbnail).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PlanPicture {
    pub key: String,
    pub row: u64,
}

/// The sides of the paper, and what is on the book's pages, for the window to draw.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Preview {
    /// A front and its back in turn.
    pub sides: Vec<Sheet>,
    /// The front and the back of the cover's own sheet; empty when it is not apart.
    pub cover: Vec<Sheet>,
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

fn preview(doc: &ExportDoc, sides: Vec<Sheet>, cover: Vec<Sheet>, rows: &HashMap<String, u64>) -> Preview {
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
    Preview { sides, cover, pages }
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
        let laid = self.projects().edition_layout(edition, &|keys| self.shapes(keys))?;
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
        let mut built = book::build(&laid.book, &laid.view.doc, &doc, &photos, &name, options);
        // Texts set to fit their frames get their sizes now, the same for a PDF and a zine.
        c1export_pdf::text::fit(&mut built.doc);
        // Only the photos the book shows, those on its cover too, which has no page numbers.
        let shows = |p: &c1export::Page, w: &Wanted| {
            p.items.iter().any(|i| matches!(i, Item::Image { key, .. } if *key == w.key))
        };
        wanted.retain(|w| built.doc.pages.iter().any(|p| shows(p, w)));
        for w in &mut wanted {
            w.pages = built.doc.pages.iter().filter(|p| shows(p, w)).filter_map(|p| p.number).collect();
        }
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
        let cover = impose::cover_sheets(&built.doc, preset.setup());
        let all = [cover.as_slice(), &sheets].concat();
        let zine = preset.format == ExportFormat::Zine;
        let mut problems = built.problems;
        problems.extend(lacking);
        if !zine {
            problems.extend(checks::printed(&built.doc, &all, &pixels, run.as_ref()));
        }
        problems.extend(c1export_pdf::check(&built.doc));
        let size = sheets.first().map_or(SizeMm::default(), |s| {
            let around = if preset.bleed { 2.0 * s.bleed } else { 0.0 };
            SizeMm { w: s.size.w + around, h: s.size.h + around }
        });
        Ok(ExportPlan {
            name,
            format,
            pages: built.doc.pages.len(),
            has_cover: impose::has_cover(&built.doc),
            sheets: all.len(),
            size,
            photos: rows.len(),
            problems: sorted(problems),
            run,
            preview: run.map(|_| preview(&built.doc, sheets, cover, &rows)),
            finals,
            bytes: zine.then(|| c1export_html::estimate(&built.doc, preset.form)),
            pictures: if zine { pictures(&built.doc, &rows) } else { Vec::new() },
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
        let files = self.final_files(&mut pages, finals)?;
        let Pages { built, rows, pixels, wanted, .. } = pages;
        let (sheets, run) = (impose::sheets(&built.doc, preset.setup()), impose::print_run(&built.doc, preset.setup()));
        let cover = impose::cover_sheets(&built.doc, preset.setup());
        let all = [cover.as_slice(), &sheets].concat();
        let needed = needed(&built.doc, &all);
        let mut changed = Vec::new();
        let mut broken = Vec::new();
        let mut photo = |key: &str| match files.get(key) {
            Some(path) => final_jpeg(path, needed.get(key).copied(), key, &wanted, &mut changed, &mut broken).map(Some),
            None => rows.get(key).map_or(Ok(None), |row| picture(*row)),
        };
        let options = c1export_pdf::Options { bleed: preset.bleed };
        // The cover's file first, its pages counted with the rest.
        let before = cover.len();
        let mut apart = None;
        if before > 0 {
            let mut counted = |done: usize, _: usize| progress(done, all.len());
            let Some(written) = c1export_pdf::write(&built.doc, &cover, options, &mut photo, &mut counted)? else {
                return Ok(None);
            };
            apart = Some(written);
        }
        let mut counted = |done: usize, _: usize| progress(before + done, all.len());
        let Some(mut written) = c1export_pdf::write(&built.doc, &sheets, options, &mut photo, &mut counted)? else {
            return Ok(None);
        };
        if let Some(apart) = apart {
            written.problems.extend(apart.problems);
            written.cover = Some(apart.pdf);
        }
        if !broken.is_empty() {
            bail!("a final file cannot be read, so nothing is written: {}", broken.join("; "));
        }
        let mut problems = built.problems;
        problems.extend(checks::printed(&built.doc, &all, &pixels, run.as_ref()));
        problems.append(&mut written.problems);
        problems.append(&mut changed);
        written.problems = sorted(problems);
        Ok(Some(written))
    }
}

impl Library {
    /// The files of `finals` for the photos of `pages`, by key; none without. Refused while
    /// a photo has none, or several to choose from.
    fn final_files(&self, pages: &mut Pages, finals: Option<&Finals>) -> anyhow::Result<HashMap<String, PathBuf>> {
        let Some(finals) = finals else { return Ok(HashMap::new()) };
        let (found, _) = self.finals(pages, finals)?;
        let (_, choose, missing) = found.counts();
        if choose + missing > 0 {
            let names: Vec<&str> =
                found.photos.iter().filter(|p| p.state != FinalState::Found).map(|p| p.name.as_str()).collect();
            bail!("{} photos have no final file yet: {}", names.len(), names.join(", "));
        }
        Ok(found.found().into_iter().map(|(key, (path, _))| (key, path)).collect())
    }

    /// The book `edition` as an online zine, written as `preset.form` with `sharing`.
    ///
    /// The photos come as for [`Library::edition_export`]: from `picture` by row, or from
    /// their final files with `finals`, made as large as a screen needs. `progress` hears how
    /// many pages of how many are done, and stops the export by answering false.
    pub fn edition_export_zine(
        &self,
        edition: EditionId,
        preset: &ExportPreset,
        finals: Option<&Finals>,
        sharing: &Sharing,
        picture: &mut dyn FnMut(u64) -> anyhow::Result<Option<Vec<u8>>>,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> anyhow::Result<Option<Zine>> {
        let preset = ExportPreset { format: ExportFormat::Zine, ..*preset };
        let mut pages = self.edition_pages(edition, &preset)?;
        let files = self.final_files(&mut pages, finals)?;
        let Pages { built, rows, wanted, .. } = pages;
        let needed = c1export_html::needed(&built.doc);
        let mut changed = Vec::new();
        let mut broken = Vec::new();
        let mut photo = |key: &str| match files.get(key) {
            Some(path) => final_jpeg(path, needed.get(key).copied(), key, &wanted, &mut changed, &mut broken).map(Some),
            None => rows.get(key).map_or(Ok(None), |row| picture(*row)),
        };
        let (fonts, mut font_problems) = c1export_pdf::text::zine_fonts(&built.doc);
        let written = c1export_html::write(&built.doc, sharing, preset.form, &fonts, &mut photo, progress)?;
        let Some(mut zine) = written else {
            return Ok(None);
        };
        if !broken.is_empty() {
            bail!("a final file cannot be read, so nothing is written: {}", broken.join("; "));
        }
        let mut problems = built.problems;
        // What the plan said of the texts, said again with the rest, as for a PDF.
        problems.extend(c1export_pdf::check(&built.doc));
        problems.append(&mut zine.problems);
        problems.append(&mut font_problems);
        // Made smaller, or a JPEG: as every photo of a zine is. Only a change of colour is news.
        changed.retain(|p| p.what.contains("CMYK"));
        problems.append(&mut changed);
        zine.problems = sorted(problems);
        Ok(Some(zine))
    }
}

/// The final file of the photo `key` at `path`, made ready at `needed` pixels. What was
/// changed of it is noted in `changed`; a file that cannot be made ready is named in
/// `broken`, which stops the export as a missing one does.
fn final_jpeg(
    path: &std::path::Path,
    needed: Option<u32>,
    key: &str,
    wanted: &[Wanted],
    changed: &mut Vec<Problem>,
    broken: &mut Vec<String>,
) -> anyhow::Result<Vec<u8>> {
    let ready = c1image::printable(path, needed).inspect_err(|e| broken.push(format!("{e}")))?;
    let named = wanted.iter().find(|w| w.key == key);
    for note in ready.notes {
        let name = named.map_or(key, |w| w.name.as_str());
        changed.push(Problem::note(
            named.and_then(|w| w.pages.first().copied()),
            format!("The final file of {name} was {note}"),
        ));
    }
    Ok(ready.jpeg)
}

/// The photos `doc` shows that the library has, each once, in the order they come.
fn pictures(doc: &ExportDoc, rows: &HashMap<String, u64>) -> Vec<PlanPicture> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for item in doc.pages.iter().flat_map(|p| &p.items) {
        if let Item::Image { key, .. } = item
            && let Some(row) = rows.get(key)
            && seen.insert(key.clone())
        {
            out.push(PlanPicture { key: key.clone(), row: *row });
        }
    }
    out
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
