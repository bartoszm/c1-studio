//! Exports: what leaves the app as a file to print or to show.
//!
//! An export has three steps, and this crate holds the first two as plain data and pure
//! functions (no pixels, no files, as `c1projects`):
//!
//! 1. A source turns an edition as laid out into an [`ExportDoc`]: its pages in reading
//!    order, each with what is on it, placed in millimetres from the page's top left
//!    corner ([`book::build`]). Nothing in it knows of spreads, templates or page
//!    fractions any more.
//! 2. An imposition puts those pages on sheets ([`impose`]): one page a sheet, facing pages
//!    side by side, or on a printer's paper, also as a booklet to fold.
//! 3. A writer draws the sheets: `c1export-pdf` as a PDF. It asks for each photo by its
//!    key and lays the texts out itself, so only a writer can say that a text does not fit.
//!
//! A source also says what is wrong with what it was given ([`Problem`]): a photo the
//! library no longer has. What depends on the size pages have on their sheets (a photo that
//! prints soft, words too small to read) is said by [`checks`].

use serde::{Deserialize, Serialize};

pub mod book;
pub mod checks;
pub mod impose;

/// The version of [`ExportDoc`]'s shape.
pub const SCHEMA: u32 = 1;

/// Millimetres in a PostScript point: what writers that count in points multiply by.
pub const PT_PER_MM: f64 = 72.0 / 25.4;

/// A size in millimetres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SizeMm {
    pub w: f64,
    pub h: f64,
}

/// A place in millimetres: on a page from its trimmed top left corner (so the bleed is at
/// negative places and past the size), on a sheet from the sheet's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MmRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl MmRect {
    pub fn right(&self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.h
    }

    /// The part of it inside `other`; none when they do not overlap.
    pub fn within(&self, other: &MmRect) -> Option<MmRect> {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (r, b) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        (r - x > 1e-6 && b - y > 1e-6).then_some(MmRect { x, y, w: r - x, h: b - y })
    }

    /// It, moved by (`dx`, `dy`).
    pub fn moved(&self, dx: f64, dy: f64) -> MmRect {
        MmRect { x: self.x + dx, y: self.y + dy, ..*self }
    }
}

/// The side a book is bound at. A book bound at the right reads right to left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Binding {
    #[default]
    Left,
    Right,
}

/// Which page of an open book a page is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    Left,
    #[default]
    Right,
}

/// Everything an export shows, page by page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExportDoc {
    pub schema: u32,
    pub title: String,
    pub binding: Binding,
    pub styles: Styles,
    /// In reading order.
    pub pages: Vec<Page>,
}

/// A page: its size as cut, and what is on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub trim: SizeMm,
    /// How far past the trim, on every edge, its items may be drawn.
    pub bleed: f64,
    pub side: Side,
    /// Its number in the book.
    pub number: Option<u32>,
    /// Drawn in this order, the later over the earlier.
    pub items: Vec<Item>,
}

impl Page {
    /// The page with its bleed, from its trimmed corner.
    pub fn with_bleed(&self) -> MmRect {
        MmRect { x: -self.bleed, y: -self.bleed, w: self.trim.w + 2.0 * self.bleed, h: self.trim.h + 2.0 * self.bleed }
    }
}

/// Something on a page.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Item {
    /// A photo: the whole of it placed at `photo`, of which only what is inside `clip`
    /// shows. A photo across two pages is one of these on each, with the same `photo` as
    /// each page sees it.
    Image { key: String, clip: MmRect, photo: MmRect },
    /// Words, set in the style of their `role` and wrapped to the width of `at`. They are
    /// not cut where they run past it: a writer says so instead ([`Problem`]).
    Text { text: String, role: TextRole, at: MmRect, align: Align, valign: VAlign },
}

/// What a text is, which names its style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextRole {
    /// A chapter's title.
    Title,
    /// Words on a page of their own.
    Text,
    Caption,
    /// A page's number.
    Folio,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Centre,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// How a text is set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextStyle {
    /// The fonts to set it in, by family name, the first the machine has; a writer goes on
    /// to any serif it can find. The later ones also lend the letters the earlier lack
    /// (Japanese in a Latin font).
    pub families: Vec<String>,
    pub size_pt: f64,
    /// The line's height, in font sizes.
    pub leading: f64,
    /// Red, green, blue.
    pub colour: [u8; 3],
}

/// The styles of an export, one for each [`TextRole`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Styles {
    pub title: TextStyle,
    pub text: TextStyle,
    pub caption: TextStyle,
    pub folio: TextStyle,
}

/// The fonts texts are set in until a book has styles of its own (#175): the book
/// window's (Georgia), what stands in for it elsewhere, then fonts with Japanese.
pub const DEFAULT_FAMILIES: [&str; 10] = [
    "Georgia",
    "Times New Roman",
    "Liberation Serif",
    "DejaVu Serif",
    "Noto Serif",
    "Yu Mincho",
    "MS Mincho",
    "Hiragino Mincho ProN",
    "Noto Serif CJK JP",
    "Noto Sans CJK JP",
];

/// The size of a caption in the book window, in hundredths of the spread's width: 1.2 at
/// most, less on pages so low that two lines would not fit the caption's frame
/// (`CAPTION_H` of the page's height). As `captionFont` in `BookEditor.svelte`, rounded the
/// same way; never below 0.1, which only a page over three times as wide as high reaches.
pub fn caption_cqw(page_width_mm: f64, page_height_mm: f64) -> f64 {
    let fit = (c1projects::book::CAPTION_H * 50.0 * page_height_mm / page_width_mm - 0.6) / 2.6;
    ((fit * 1000.0).round() / 1000.0).clamp(0.1, 1.2)
}

impl Styles {
    /// The styles the book window shows a page `page_width_mm` by `page_height_mm` in: its
    /// sizes follow the page's width (`.words-frame`, `.capf` and `.folio` in
    /// `BookEditor.svelte`, whose `cqw` is a hundredth of the spread's width), captions made
    /// small enough for two lines to fit their frame ([`caption_cqw`]).
    pub fn of_book(page_width_mm: f64, page_height_mm: f64) -> Self {
        let families: Vec<String> = DEFAULT_FAMILIES.iter().map(|f| (*f).to_owned()).collect();
        let style = |cqw: f64, leading: f64, colour: [u8; 3]| TextStyle {
            families: families.clone(),
            size_pt: cqw / 100.0 * 2.0 * page_width_mm * PT_PER_MM,
            leading,
            colour,
        };
        Self {
            title: style(3.1, 1.15, [0x2a, 0x26, 0x22]),
            text: style(3.1, 1.15, [0x2a, 0x26, 0x22]),
            caption: style(caption_cqw(page_width_mm, page_height_mm), 1.3, [0x3a, 0x35, 0x2f]),
            folio: style(1.05, 1.2, [0x6b, 0x65, 0x5c]),
        }
    }

    pub fn of(&self, role: TextRole) -> &TextStyle {
        match role {
            TextRole::Title => &self.title,
            TextRole::Text => &self.text,
            TextRole::Caption => &self.caption,
            TextRole::Folio => &self.folio,
        }
    }
}

/// How much a problem matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// Worth a look; the export is as the book shows it.
    Note,
    /// The export will lack something or print badly.
    Warning,
}

/// Something wrong with what is exported, in words for the user.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    pub level: Level,
    /// The page it is on, by its number in the book.
    pub page: Option<u32>,
    pub what: String,
}

impl Problem {
    pub fn warning(page: Option<u32>, what: impl Into<String>) -> Self {
        Self { level: Level::Warning, page, what: what.into() }
    }

    pub fn note(page: Option<u32>, what: impl Into<String>) -> Self {
        Self { level: Level::Note, page, what: what.into() }
    }
}
