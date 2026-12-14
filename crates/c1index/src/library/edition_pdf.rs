//! A book exported as a PDF: its pages as the book window shows them, for a screen or a
//! printer.
//!
//! The book is laid out as the window lays it out, turned into pages (`c1export::book`),
//! put on sheets (`c1export::impose`) and written (`c1export_pdf`). What is wrong with it is
//! planned first ([`Library::edition_pdf_plan`]: a photo the library lost, one that prints
//! soft, a text that does not fit); [`Library::edition_pdf`] then writes it, and gets each
//! photo's picture from its caller, by row, since the previews are kept outside the library.

use std::collections::HashMap;

use anyhow::bail;
use c1export::book::{self, Built, PhotoInfo};
use c1export::impose::{self, Imposition};
use c1export::{Level, Problem};
use c1export_pdf::Written;
use c1projects::edition::{EditionId, Format};
use serde::{Deserialize, Serialize};

use super::Library;
use crate::previews::PREVIEW_EDGE;

/// How a book is written as a PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfPreset {
    /// One page a PDF page, or facing pages side by side.
    pub imposition: Imposition,
    /// Pages with their bleed around them, and where to cut: for a print shop.
    pub bleed: bool,
    /// Page numbers, as the book window shows them.
    pub folios: bool,
}

impl Default for PdfPreset {
    fn default() -> Self {
        Self { imposition: Imposition::Spreads, bleed: false, folios: true }
    }
}

/// What exporting a book as a PDF would give.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PdfPlan {
    /// The book's name: what the file could be called.
    pub name: String,
    pub format: Format,
    /// The book's pages.
    pub pages: usize,
    /// The pages of the PDF.
    pub sheets: usize,
    /// The photos it shows, each counted once.
    pub photos: usize,
    /// What is wrong, the worst first, then by page.
    pub problems: Vec<Problem>,
}

/// A book as pages, and the row of each photo it shows.
struct Pages {
    name: String,
    format: Format,
    built: Built,
    rows: HashMap<String, u64>,
}

impl Library {
    /// The book `edition` as pages for `preset`.
    fn edition_pages(&self, edition: EditionId, preset: &PdfPreset) -> anyhow::Result<Pages> {
        let laid = self.projects().book_layout(edition)?;
        if laid.view.doc.as_book().is_none() {
            bail!("only a book can be exported as a PDF for now");
        }
        let doc = self.projects().doc(laid.version)?.doc;
        let keys = c1projects::book::keys(&laid.book);
        let mut rows = HashMap::new();
        let photos: HashMap<String, PhotoInfo> = self
            .book_photos(&keys)?
            .into_iter()
            .map(|p| {
                if let Some(row) = p.row {
                    rows.insert(p.key.clone(), row);
                }
                let info =
                    PhotoInfo { shown: p.shown, caption: p.caption, subject: p.subject, available: p.row.is_some() };
                (p.key, info)
            })
            .collect();
        let options = book::Options { image_edge: Some(PREVIEW_EDGE), folios: preset.folios };
        let name = laid.view.meta.name.trim();
        let name = if name.is_empty() { "Book".to_owned() } else { name.to_owned() };
        let built = book::build(&laid.book, &laid.view.doc, &doc, &photos, &name, options);
        Ok(Pages { name, format: laid.book.format, built, rows })
    }

    /// What exporting the book `edition` as a PDF with `preset` would give, and what is
    /// wrong with it. Nothing is written and no photo is read.
    pub fn edition_pdf_plan(&self, edition: EditionId, preset: &PdfPreset) -> anyhow::Result<PdfPlan> {
        let Pages { name, format, built, rows } = self.edition_pages(edition, preset)?;
        let mut problems = built.problems;
        problems.extend(c1export_pdf::check(&built.doc));
        Ok(PdfPlan {
            name,
            format,
            pages: built.doc.pages.len(),
            sheets: impose::sheets(&built.doc, preset.imposition).len(),
            photos: rows.len(),
            problems: sorted(problems),
        })
    }

    /// The book `edition` as a PDF written with `preset`.
    ///
    /// `picture` gives the picture of the photo at a row, as a JPEG (none: it cannot be
    /// had, and the photo is left out and reported). `progress` hears how many PDF pages of
    /// how many are done, and stops the export by answering false: nothing is returned then.
    pub fn edition_pdf(
        &self,
        edition: EditionId,
        preset: &PdfPreset,
        picture: &mut dyn FnMut(u64) -> anyhow::Result<Option<Vec<u8>>>,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> anyhow::Result<Option<Written>> {
        let Pages { built, rows, .. } = self.edition_pages(edition, preset)?;
        let sheets = impose::sheets(&built.doc, preset.imposition);
        let mut photo = |key: &str| match rows.get(key) {
            Some(row) => picture(*row),
            None => Ok(None),
        };
        let options = c1export_pdf::Options { bleed: preset.bleed };
        let Some(mut written) = c1export_pdf::write(&built.doc, &sheets, options, &mut photo, progress)? else {
            return Ok(None);
        };
        let mut problems = built.problems;
        problems.append(&mut written.problems);
        written.problems = sorted(problems);
        Ok(Some(written))
    }
}

/// Problems with the worst first, then by page, none said twice.
fn sorted(mut problems: Vec<Problem>) -> Vec<Problem> {
    problems.sort_by_key(|p| (p.level != Level::Warning, p.page));
    problems.dedup();
    problems
}
