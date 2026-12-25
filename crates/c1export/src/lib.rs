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

use c1projects::edition::Format;
use c1projects::text::{Look, Looks};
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
    /// A page of the book's cover: the first two pages of a book, and its last two.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cover: bool,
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
    /// `style`: its own, where it is not its role's.
    Text {
        text: String,
        role: TextRole,
        at: MmRect,
        align: Align,
        valign: VAlign,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        style: Option<Box<TextStyle>>,
    },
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
    /// Words added on a page by hand.
    Added,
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
    /// To both edges, the last line of a paragraph at the start.
    Justify,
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
    /// Across its frame: for page numbers `Start` is the outer edge, `End` the inner.
    #[serde(default)]
    pub align: Align,
    /// Up and down its frame.
    #[serde(default)]
    pub valign: VAlign,
    /// As large as fits its frame: `size_pt` is a start, and the size is found before the
    /// export is written ([`ExportDoc`]s a writer gets have none left).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fit: bool,
    /// 100 (thin) to 900 (black); 400 regular.
    #[serde(default = "regular", skip_serializing_if = "is_regular")]
    pub weight: u16,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
    /// Room added between letters, in thousandths of the size.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub tracking: f64,
    /// In capitals, whatever the case typed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub upper: bool,
    /// A box behind the words: red, green, blue, opacity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<[u8; 4]>,
}

pub use c1projects::book::SAFE_MM;

/// A font file an online zine carries, for readers whose computer lacks the font: one face
/// of `family`, for the weights `weight` (one, or a variable face's span) and slant.
#[derive(Clone, Debug, PartialEq)]
pub struct FontFile {
    pub family: String,
    pub weight: (u16, u16),
    pub italic: bool,
    /// The font file as it is (TrueType or OpenType).
    pub data: Vec<u8>,
}

/// The box behind a caption set on a photo, when its style sets none: white, a fifth see-through
/// (as the book window draws it).
pub const ON_PHOTO: [u8; 4] = [255, 255, 255, 204];

fn regular() -> u16 {
    400
}

fn is_regular(w: &u16) -> bool {
    *w == 400
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl TextStyle {
    /// How a text of the look `look` is set: its font (then the book window's serif and
    /// fonts with Japanese), size, colour, alignment and line height.
    pub fn of_look(look: &Look) -> Self {
        TextStyle {
            families: look.font.iter().cloned().chain(DEFAULT_FAMILIES.iter().map(|f| (*f).to_owned())).collect(),
            size_pt: look.pt,
            leading: look.leading,
            colour: c1projects::text::rgb(&look.colour).unwrap_or([0x2a, 0x26, 0x22]),
            align: match look.align {
                c1projects::text::Align::Centre => Align::Centre,
                c1projects::text::Align::End => Align::End,
                c1projects::text::Align::Justify => Align::Justify,
                c1projects::text::Align::Start | c1projects::text::Align::Unknown => Align::Start,
            },
            valign: match look.valign {
                c1projects::text::VAlign::Middle => VAlign::Middle,
                c1projects::text::VAlign::Bottom => VAlign::Bottom,
                c1projects::text::VAlign::Top | c1projects::text::VAlign::Unknown => VAlign::Top,
            },
            fit: look.size == c1projects::text::TextSize::Auto,
            weight: look.weight,
            italic: look.italic,
            tracking: look.tracking,
            upper: look.case == c1projects::text::Case::Upper,
            back: look.back.as_deref().and_then(c1projects::text::rgba).filter(|c| c[3] > 0),
        }
    }

    /// `text` as it is set: in capitals when the style says so.
    pub fn cased<'a>(&self, text: &'a str) -> std::borrow::Cow<'a, str> {
        if self.upper { std::borrow::Cow::Owned(text.to_uppercase()) } else { std::borrow::Cow::Borrowed(text) }
    }
}

/// The styles of an export, one for each [`TextRole`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Styles {
    pub title: TextStyle,
    pub text: TextStyle,
    pub caption: TextStyle,
    /// Texts added on a page by hand. An export written before them reads with the book
    /// window's.
    #[serde(default = "Styles::default_added")]
    pub added: TextStyle,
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

pub use c1projects::text::caption_cqw;

impl Styles {
    /// The styles of a book of the looks `looks`: each kind's font (then the book window's
    /// serif and fonts with Japanese), size, colour, alignment and line height.
    pub fn of_looks(looks: &Looks) -> Self {
        let style = TextStyle::of_look;
        Self {
            title: style(&looks.title),
            text: style(&looks.text),
            caption: style(&looks.caption),
            added: style(&looks.added),
            // A page number keeps its size: it has no frame of its own to fit.
            folio: TextStyle { fit: false, ..style(&looks.folio) },
        }
    }

    fn default_added() -> TextStyle {
        Self::of_book(240.0, 300.0).added
    }

    /// The styles the book window shows a page `page_width_mm` by `page_height_mm` in when
    /// the book sets none: sizes that follow the page's width (hundredths of the spread's),
    /// captions small enough for two lines to fit their frame ([`caption_cqw`]).
    pub fn of_book(page_width_mm: f64, page_height_mm: f64) -> Self {
        let format = Format { width: page_width_mm, height: page_height_mm, ..Format::default() };
        Self::of_looks(&Looks::of_format(&format))
    }

    /// The style a text of `role` is set in: its own, else its role's.
    pub fn of_text<'a>(&'a self, role: TextRole, own: &'a Option<Box<TextStyle>>) -> &'a TextStyle {
        own.as_deref().unwrap_or_else(|| self.of(role))
    }

    pub fn of(&self, role: TextRole) -> &TextStyle {
        match role {
            TextRole::Title => &self.title,
            TextRole::Text => &self.text,
            TextRole::Caption => &self.caption,
            TextRole::Added => &self.added,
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

#[cfg(test)]
mod compat_tests {
    use super::*;

    #[test]
    fn page_numbers_and_captions_set_to_auto_keep_one_size() {
        let mut styles = c1projects::text::TextStyles::default();
        styles.folio.size = Some(c1projects::text::TextSize::Auto);
        styles.caption.style.size = Some(c1projects::text::TextSize::Auto);
        styles.text.style.size = Some(c1projects::text::TextSize::Auto);
        let s = Styles::of_looks(&Looks::of(&styles, &Format::default()));
        assert!(!s.folio.fit, "no frame of its own to fit");
        assert!(!s.caption.fit, "captions share one size; their boxes grow");
        assert!(s.text.fit);
    }

    #[test]
    fn styles_written_before_added_texts_still_read() {
        let mut json = serde_json::to_value(Styles::of_book(148.0, 210.0)).unwrap();
        json.as_object_mut().unwrap().remove("added");
        let back: Styles = serde_json::from_value(json).unwrap();
        assert_eq!(back.added, Styles::of_book(240.0, 300.0).added);
    }
}
