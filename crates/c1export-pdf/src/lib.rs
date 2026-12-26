//! An export written as a PDF.
//!
//! [`write`] draws the sheets an imposition made (`c1export::impose`), a sheet a PDF page:
//! each photo once in the file, as the JPEG it is given (never decoded and packed again),
//! placed whole and cut by its frame; each text laid out here ([`text`]) in the machine's
//! fonts, of which only the letters used go into the file.
//!
//! With `bleed`, a PDF page is its sheet and the bleed around it, and says where the sheet
//! is to be cut (its trim box), as a print shop wants it. Without, it is the sheet alone:
//! for a screen, or a printer at home.
//!
//! What only a writer can know is reported as [`Problem`]s, by [`write`] and, without
//! drawing anything, by [`check`]: a text that does not fit its frame, a letter no font
//! has, a photo that could not be had.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, anyhow, bail};
use c1export::impose::{Mark, MarkKind, Sheet};
use c1export::{ExportDoc, Item, MmRect, PT_PER_MM, Page, Problem, TextRole, VAlign};
use krilla::Document;
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Rect, Size, Transform};
use krilla::image::Image;
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule};
use krilla::surface::Surface;

pub mod text;

use text::{Set, Setter};

/// How a PDF is written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    /// Whether pages come with their bleed around them.
    pub bleed: bool,
}

/// A PDF, and what was wrong while writing it.
pub struct Written {
    pub pdf: Vec<u8>,
    /// The cover as a PDF of its own, for other paper, when it is apart.
    pub cover: Option<Vec<u8>>,
    pub problems: Vec<Problem>,
}

impl Written {
    /// Saves the PDF as `path`, and the cover beside it ([`cover_path`]): both first as
    /// `.part` files, then moved into place, so files already there stay as they were when
    /// the writing fails.
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let mut files = vec![(path.to_owned(), &self.pdf)];
        if let Some(cover) = &self.cover {
            check_cover(path)?;
            files.push((cover_path(path), cover));
        }
        let mut parts = Vec::new();
        for (path, _) in &files {
            let Some(name) = path.file_name() else { bail!("{} is no file", path.display()) };
            let mut beside = name.to_os_string();
            beside.push(".part");
            parts.push(path.with_file_name(beside));
        }
        let save = || -> anyhow::Result<()> {
            for ((_, pdf), part) in files.iter().zip(&parts) {
                std::fs::write(part, pdf).with_context(|| format!("writing {}", part.display()))?;
            }
            for ((path, _), part) in files.iter().zip(&parts) {
                std::fs::rename(part, path).map_err(|e| {
                    anyhow!("{} could not be written (is it open in another program?): {e}", path.display())
                })?;
            }
            Ok(())
        };
        let saved = save();
        if saved.is_err() {
            for part in &parts {
                let _ = std::fs::remove_file(part);
            }
        }
        saved
    }
}

/// Where the cover of the book saved as `path` goes: `Zine cover.pdf` beside `Zine.pdf`.
pub fn cover_path(path: &Path) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_os_string();
    name.push(" cover.pdf");
    path.with_file_name(name)
}

/// Refuses `path` for a book with its cover apart when only the cover's file is there: it
/// is not from an export replaced now, and nobody was asked about it.
pub fn check_cover(path: &Path) -> anyhow::Result<()> {
    let cover = cover_path(path);
    if cover.exists() && !path.exists() {
        bail!("{} is already there and would be replaced: choose another name", cover.display());
    }
    Ok(())
}

/// How far (mm) a text may run past its frame before it is said not to fit.
const FITS_MM: f64 = 0.5;

/// Writes the `sheets` of `doc` as a PDF.
///
/// `photo` gives a photo's picture by its key, as a JPEG or a PNG (none: it cannot be had,
/// and its frames stay empty). One whose picture fails is left out and reported, as is one
/// that cannot be had: the rest of the book is still written. `progress` is told how many sheets of how many are done
/// before each, and stops the writing by answering false: then nothing is returned.
pub fn write(
    doc: &ExportDoc,
    sheets: &[Sheet],
    options: Options,
    photo: &mut dyn FnMut(&str) -> anyhow::Result<Option<Vec<u8>>>,
    progress: &mut dyn FnMut(usize, usize) -> bool,
) -> anyhow::Result<Option<Written>> {
    let mut document = Document::new();
    document.set_metadata(Metadata::new().title(doc.title.clone()).creator("C1 Studio".to_owned()));
    let mut setter = Setter::new();
    let mut photos: HashMap<String, Option<Image>> = HashMap::new();
    let mut problems = Vec::new();
    let mm = |v: f64| (v * PT_PER_MM) as f32;
    for (at, sheet) in sheets.iter().enumerate() {
        if !progress(at, sheets.len()) {
            return Ok(None);
        }
        let around = if options.bleed { sheet.bleed } else { 0.0 };
        let (w, h) = (sheet.size.w + 2.0 * around, sheet.size.h + 2.0 * around);
        let mut settings =
            PageSettings::from_wh(mm(w), mm(h)).ok_or_else(|| anyhow!("a sheet of {w} × {h} mm cannot be a page"))?;
        if around > 0.0 {
            settings = settings
                .with_trim_box(Rect::from_xywh(mm(around), mm(around), mm(sheet.size.w), mm(sheet.size.h)))
                .with_bleed_box(Rect::from_xywh(0.0, 0.0, mm(w), mm(h)));
        }
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        // From here on, places are from the sheet's own corner.
        surface.push_transform(&Transform::from_translate(mm(around), mm(around)));
        let whole = MmRect { x: -around, y: -around, w, h };
        for placed in &sheet.placed {
            let (Some(clip), Some(page)) = (placed.clip.within(&whole), doc.pages.get(placed.page)) else { continue };
            let Some(clip) = rect_path(&clip) else { continue };
            surface.push_clip_path(&clip, &FillRule::default());
            let scale = placed.scale as f32;
            surface.push_transform(&Transform::from_row(scale, 0.0, 0.0, scale, mm(placed.x), mm(placed.y)));
            for item in &page.items {
                match item {
                    Item::Image { key, clip, photo: whole } => {
                        if !photos.contains_key(key) {
                            let found = match photo(key) {
                                Ok(Some(bytes)) => picture(bytes),
                                Ok(None) => Err("its picture cannot be had".to_owned()),
                                Err(e) => Err(format!("{e:#}")),
                            };
                            if let Err(why) = &found {
                                problems
                                    .push(Problem::warning(page.number, format!("The photo {key} is left out: {why}")));
                            }
                            photos.insert(key.clone(), found.ok());
                        }
                        let Some(Some(image)) = photos.get(key) else { continue };
                        let at = covering(image.size(), whole);
                        let (Some(clip), Some(size)) =
                            (clip.within(whole).and_then(|c| rect_path(&c)), Size::from_wh(mm(at.w), mm(at.h)))
                        else {
                            continue;
                        };
                        surface.push_clip_path(&clip, &FillRule::default());
                        surface.push_transform(&Transform::from_translate(mm(at.x), mm(at.y)));
                        surface.draw_image(image.clone(), size);
                        surface.pop();
                        surface.pop();
                    }
                    Item::Text { text, role, at, align, valign, style } => {
                        let style = doc.styles.of_text(*role, style);
                        let text = style.cased(text);
                        let set = setter.set(&text, style, at.w);
                        problems.extend(text_problems(&set, &text, *role, at, *valign, page));
                        if let Some(back) = style.back {
                            draw_back(&mut surface, &words_box(&set, *role, at), back);
                        }
                        setter.draw(&mut surface, &set, &text, at, (*align, *valign), style.colour);
                    }
                }
            }
            surface.pop();
            surface.pop();
        }
        for mark in &sheet.marks {
            draw_mark(&mut surface, mark);
        }
        surface.pop();
        surface.finish();
        page.finish();
    }
    if !progress(sheets.len(), sheets.len()) {
        return Ok(None);
    }
    let pdf = document.finish().map_err(|e| anyhow!("the PDF could not be written: {e:?}"))?;
    Ok(Some(Written { pdf, cover: None, problems }))
}

/// What is wrong with the texts of `doc` as a PDF would set them, without writing one.
pub fn check(doc: &ExportDoc) -> Vec<Problem> {
    let mut setter = Setter::new();
    let mut problems = Vec::new();
    for page in &doc.pages {
        for item in &page.items {
            if let Item::Text { text, role, at, valign, style, .. } = item {
                let style = doc.styles.of_text(*role, style);
                let text = style.cased(text);
                let set = setter.set(&text, style, at.w);
                problems.extend(text_problems(&set, &text, *role, at, *valign, page));
            }
        }
    }
    problems
}

/// Where a text's words are: its frame, and for a caption, which grows down, as far as they run.
fn words_box(set: &Set, role: TextRole, at: &MmRect) -> MmRect {
    let height = f64::from(set.height) / PT_PER_MM;
    if role == TextRole::Caption { MmRect { h: at.h.max(height), ..*at } } else { *at }
}

/// Fills `at` with `rgba` (the last: how opaque), behind a text.
fn draw_back(surface: &mut Surface<'_>, at: &MmRect, [r, g, b, a]: [u8; 4]) {
    let Some(path) = rect_path(at) else { return };
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(r, g, b).into(),
        opacity: krilla::num::NormalizedF32::new(f32::from(a) / 255.0).unwrap_or(krilla::num::NormalizedF32::ONE),
        ..Fill::default()
    }));
    surface.draw_path(&path);
}

/// What is wrong with `text` as laid out for its frame `at` on `page`.
fn text_problems(set: &Set, text: &str, role: TextRole, at: &MmRect, valign: VAlign, page: &Page) -> Vec<Problem> {
    let mut out = Vec::new();
    let height = f64::from(set.height) / PT_PER_MM;
    let start: String = text.chars().take(30).collect();
    let quoted =
        if start.len() < text.len() { format!("“{}…”", start.trim_end()) } else { format!("“{start}”") };
    match role {
        // A caption has no frame to fit: it runs down from where it starts.
        TextRole::Caption => {
            if at.y + height > page.trim.h + FITS_MM {
                out.push(Problem::warning(page.number, format!("The caption {quoted} runs off the page")));
            }
        }
        TextRole::Title | TextRole::Text | TextRole::Added => {
            if height > at.h + FITS_MM {
                let over = if valign == VAlign::Middle { "above and below" } else { "past" };
                out.push(Problem::warning(
                    page.number,
                    format!(
                        "The text {quoted} is {} mm high and runs {over} its frame of {} mm",
                        height.round(),
                        at.h.round()
                    ),
                ));
            }
        }
        TextRole::Folio => {}
    }
    // Near the cut: in the bleed it is cut off, within the safe band the cut may touch it.
    // (A caption that runs off the page is told above.)
    let words = words_box(set, role, at);
    let (right, bottom) = (page.trim.w - words.x - words.w, page.trim.h - words.y - words.h);
    let least = words.x.min(words.y).min(right).min(bottom);
    let off = role == TextRole::Caption && bottom < -FITS_MM;
    if role != TextRole::Folio && !off {
        let what = if role == TextRole::Caption { "caption" } else { "text" };
        if least < -FITS_MM {
            out.push(Problem::warning(
                page.number,
                format!("The {what} {quoted} reaches past the page's edge, where it is cut off"),
            ));
        } else if least < c1export::SAFE_MM - FITS_MM {
            out.push(Problem::warning(
                page.number,
                format!(
                    "The {what} {quoted} is {} mm from the page's edge: keep texts {} mm in, the cut may wander",
                    least.max(0.0).round(),
                    c1export::SAFE_MM
                ),
            ));
        }
    }
    if set.missing > 0 {
        out.push(Problem::warning(
            page.number,
            format!("No font on this computer has {} of the letters of {quoted}", set.missing),
        ));
    }
    out
}

/// A picture as the file takes it: a JPEG as it is, or a PNG.
fn picture(bytes: Vec<u8>) -> Result<Image, String> {
    if bytes.starts_with(&[0xff, 0xd8]) {
        Image::from_jpeg(bytes.into(), true)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Image::from_png(bytes.into(), true)
    } else {
        Err("it is neither a JPEG nor a PNG".to_owned())
    }
}

/// Where a picture of `w` by `h` pixels goes to cover `place`, in its own shape: `place` was
/// worked out from the shape the library gives, which may be unknown or out of date. The
/// book window does the same (`object-fit: cover`).
fn covering((w, h): (u32, u32), place: &MmRect) -> MmRect {
    let (w, h) = (f64::from(w.max(1)), f64::from(h.max(1)));
    let scale = (place.w / w).max(place.h / h);
    let (w, h) = (w * scale, h * scale);
    MmRect { x: place.x + (place.w - w) / 2.0, y: place.y + (place.h - h) / 2.0, w, h }
}

/// The width (mm) and the grey of the lines that show a cut or a fold.
const MARK_MM: f64 = 0.1;
const MARK_GREY: u8 = 150;
/// How long the dashes of a fold are, and the gaps between them (mm).
const DASH_MM: f64 = 1.5;

/// Draws where the paper is cut, a line across it, or folded, a dashed one down it, or
/// trimmed at a page's corner, a short black one either way.
fn draw_mark(surface: &mut Surface<'_>, mark: &Mark) {
    let grey = if mark.kind == MarkKind::Trim { 0 } else { MARK_GREY };
    let grey = rgb::Color::new(grey, grey, grey);
    surface.set_fill(Some(Fill { paint: grey.into(), ..Fill::default() }));
    let line = &mark.line;
    let pieces = match mark.kind {
        MarkKind::Cut => vec![MmRect { y: line.y - MARK_MM / 2.0, h: MARK_MM, ..*line }],
        MarkKind::Trim if line.h == 0.0 => vec![MmRect { y: line.y - MARK_MM / 2.0, h: MARK_MM, ..*line }],
        MarkKind::Trim => vec![MmRect { x: line.x - MARK_MM / 2.0, w: MARK_MM, ..*line }],
        MarkKind::Fold => {
            let thin = MmRect { x: line.x - MARK_MM / 2.0, w: MARK_MM, ..*line };
            let dashes = (line.h / (2.0 * DASH_MM)).ceil() as usize;
            let dash = |i: usize| MmRect { y: line.y + 2.0 * DASH_MM * i as f64, h: DASH_MM, ..thin };
            (0..dashes).filter_map(|i| dash(i).within(&thin)).collect()
        }
    };
    for piece in pieces.iter().filter_map(rect_path) {
        surface.draw_path(&piece);
    }
}

fn rect_path(r: &MmRect) -> Option<krilla::geom::Path> {
    let mm = |v: f64| (v * PT_PER_MM) as f32;
    let mut path = PathBuilder::new();
    path.push_rect(Rect::from_xywh(mm(r.x), mm(r.y), mm(r.w), mm(r.h))?);
    path.finish()
}

#[cfg(test)]
mod tests;
