//! The words of a book as it sets them: how each kind of text looks (its *Text styles*),
//! where a text goes when no one moved it (its default box), and which pages show their
//! numbers.
//!
//! A book from before text styles has none of it set and looks as it always did: the
//! defaults here are what the book window drew then, its sizes following the page's width.

use std::collections::BTreeSet;
use std::fmt;

use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::edition::{Content, Format, FrameId, InsertId, Rect, SpreadId};
use crate::{SectionId, SlotId};

/// Points in a millimetre.
pub const PT_PER_MM: f64 = 72.0 / 25.4;

/// A caption's frame when the book sets none, in fractions of the page's height: two lines
/// or so.
pub const CAPTION_H: f64 = 0.04;

/// Between a photo and its caption when the book sets nothing, in fractions of the page's
/// height.
pub const CAPTION_GAP: f64 = 0.015;

/// How a text's lines stand across its frame. For page numbers, `Start` is the page's
/// outer edge and `End` its inner one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Start,
    Centre,
    End,
    Justify,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// Where a text stands up and down its frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// How large a text is set: in points, or as large as fits its frame. In JSON a number or
/// `"auto"`. This build reads `Auto` but sets such a text in its kind's default size (no
/// window offers it yet): fitting it to its frame comes with the text bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TextSize {
    Pt(f64),
    Auto,
    /// A size a newer build wrote: the edition opens read-only.
    Unknown,
}

impl Serialize for TextSize {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            TextSize::Pt(pt) => s.serialize_f64(*pt),
            TextSize::Auto => s.serialize_str("auto"),
            TextSize::Unknown => s.serialize_str("unknown"),
        }
    }
}

impl<'de> Deserialize<'de> for TextSize {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Size;
        impl Visitor<'_> for Size {
            type Value = TextSize;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a size in points or \"auto\"")
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<TextSize, E> {
                Ok(TextSize::Pt(v))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<TextSize, E> {
                Ok(TextSize::Pt(v as f64))
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<TextSize, E> {
                Ok(TextSize::Pt(v as f64))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<TextSize, E> {
                Ok(if v == "auto" { TextSize::Auto } else { TextSize::Unknown })
            }
        }
        d.deserialize_any(Size)
    }
}

/// Whether a text is set as typed or in capitals.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Case {
    #[default]
    AsTyped,
    Upper,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// What a book sets of a text's look; what it leaves unset is as the level above (for a
/// kind of text, the book window's own look).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyle {
    /// The font family; none: the book window's serif (Georgia, then what stands in for it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<TextSize>,
    /// `#rrggbb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valign: Option<VAlign>,
    /// The line's height, in sizes of the font.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading: Option<f64>,
    /// How heavy: 100 (thin) to 900 (black), 400 regular, 700 bold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<u16>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    /// Room added between letters, in thousandths of the font's size (negative: tighter).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case: Option<Case>,
    /// A box drawn behind the words, `#rrggbbaa` (the last two: how opaque).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub back: Option<String>,
}

impl TextStyle {
    pub fn is_known(&self) -> bool {
        self.size != Some(TextSize::Unknown)
            && self.align != Some(Align::Unknown)
            && self.valign != Some(VAlign::Unknown)
            && self.case != Some(Case::Unknown)
    }

    /// Whether every value it sets is one a book can be set in.
    pub fn is_valid(&self) -> bool {
        let size = match self.size {
            Some(TextSize::Pt(pt)) => good_pt(pt),
            _ => true,
        };
        size && self.leading.is_none_or(good_leading)
            && self.weight.is_none_or(good_weight)
            && self.tracking.is_none_or(good_tracking)
            && self.back.as_deref().is_none_or(|c| rgba(c).is_some())
            && self.colour.as_deref().is_none_or(|c| rgb(c).is_some())
            && self.font.as_deref().is_none_or(good_font)
    }

    /// This style with no Auto size: what a kind whose texts share one size (captions, page
    /// numbers) takes. One of its texts may still be set to fit its own frame.
    pub fn fixed(&self) -> TextStyle {
        let size = self.size.filter(|s| !matches!(s, TextSize::Auto));
        TextStyle { size, ..self.clone() }
    }

    /// This style's values over `base`'s. A value no book can be set in (one written by
    /// hand, say: only changes made here are checked) is left out, as if unset.
    pub fn over(&self, base: &Look) -> Look {
        let size = match self.size {
            Some(TextSize::Pt(pt)) if !good_pt(pt) => base.size,
            Some(size) => size,
            None => base.size,
        };
        Look {
            font: self.font.clone().filter(|f| good_font(f)).or_else(|| base.font.clone()),
            size,
            pt: match size {
                TextSize::Pt(pt) => pt,
                TextSize::Auto | TextSize::Unknown => base.pt,
            },
            colour: self.colour.clone().filter(|c| rgb(c).is_some()).unwrap_or_else(|| base.colour.clone()),
            align: self.align.unwrap_or(base.align),
            valign: self.valign.unwrap_or(base.valign),
            leading: self.leading.filter(|l| good_leading(*l)).unwrap_or(base.leading),
            weight: self.weight.filter(|w| good_weight(*w)).unwrap_or(base.weight),
            italic: self.italic.unwrap_or(base.italic),
            tracking: self.tracking.filter(|t| good_tracking(*t)).unwrap_or(base.tracking),
            case: self.case.filter(|c| *c != Case::Unknown).unwrap_or(base.case),
            back: self.back.clone().filter(|c| rgba(c).is_some()).or_else(|| base.back.clone()),
        }
    }
}

/// The smallest and the largest size a text can be set in, points.
pub const MIN_PT: f64 = 2.0;
pub const MAX_PT: f64 = 400.0;

fn good_pt(pt: f64) -> bool {
    pt.is_finite() && (MIN_PT..=MAX_PT).contains(&pt)
}

/// A weight a font can be set in.
fn good_weight(w: u16) -> bool {
    (100..=900).contains(&w)
}

/// Letter spacing, thousandths of the font's size: from a fifth tighter to a whole size wider.
fn good_tracking(t: f64) -> bool {
    t.is_finite() && (-200.0..=1000.0).contains(&t)
}

fn good_leading(l: f64) -> bool {
    l.is_finite() && (0.5..=4.0).contains(&l)
}

/// A font family's name: not empty, not long, no control characters.
fn good_font(f: &str) -> bool {
    !f.trim().is_empty() && f.len() <= 200 && !f.chars().any(char::is_control)
}

/// `#rrggbb` as its red, green and blue.
pub fn rgb(colour: &str) -> Option<[u8; 3]> {
    let hex = colour.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let at = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?])
}

/// `#rrggbbaa` as its red, green, blue and opacity.
pub fn rgba(colour: &str) -> Option<[u8; 4]> {
    let hex = colour.strip_prefix('#')?;
    if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let at = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([at(0)?, at(2)?, at(4)?, at(6)?])
}

/// A kind of text: its look, and the box it gets when no one moved it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextKind {
    pub style: TextStyle,
    /// The box, in fractions of the page's margin box (x from its left edge, on either
    /// page); none: where the book window put it before.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub frame: Option<Rect>,
}

/// Captions: their look, and how high their frame is and how far below its photo.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CaptionKind {
    pub style: TextStyle,
    /// In fractions of the page's height; none: [`CAPTION_H`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    /// In fractions of the page's height; none: [`CAPTION_GAP`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
}

/// A book's *Text styles*: each kind of text's look and default box.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TextStyles {
    /// Chapter titles.
    pub title: TextKind,
    /// Text pages: the story's texts and the book's own.
    pub text: TextKind,
    pub caption: CaptionKind,
    /// Texts added on a page by hand.
    pub added: TextKind,
    /// Page numbers.
    pub folio: TextStyle,
}

/// How high a caption's frame can be, and how far below its photo, in fractions of the
/// page's height: small enough that four photos with their captions still fit a page.
pub const CAPTION_H_RANGE: (f64, f64) = (0.005, 0.12);
pub const CAPTION_GAP_RANGE: (f64, f64) = (0.0, 0.06);

/// A default box that fits the page: in fractions of the margin box, at most half of it
/// past the margins, and not too small to hold a line.
fn good_box(r: &Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite())
        && r.w > 0.01
        && r.h > 0.005
        && r.x >= -0.5
        && r.y >= -0.5
        && r.x + r.w <= 1.5
        && r.y + r.h <= 1.5
}

/// A caption's frame: how high, and how far below its photo, in fractions of the page's height.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CaptionBox {
    pub h: f64,
    pub gap: f64,
}

impl Default for CaptionBox {
    fn default() -> Self {
        Self { h: CAPTION_H, gap: CAPTION_GAP }
    }
}

impl TextStyles {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_known(&self) -> bool {
        [&self.title.style, &self.text.style, &self.caption.style, &self.added.style, &self.folio]
            .iter()
            .all(|s| s.is_known())
    }

    /// Whether every value is one a book can have: styles that can be set, boxes on the
    /// page, captions neither empty nor most of a page.
    pub fn is_valid(&self) -> bool {
        let styles = [&self.title.style, &self.text.style, &self.caption.style, &self.added.style, &self.folio]
            .iter()
            .all(|s| s.is_valid());
        let boxes =
            [&self.title.frame, &self.text.frame, &self.added.frame].iter().all(|f| f.is_none_or(|r| good_box(&r)));
        let fraction = |v: Option<f64>, (lo, hi): (f64, f64)| v.is_none_or(|v| v.is_finite() && (lo..=hi).contains(&v));
        styles
            && boxes
            && fraction(self.caption.height, CAPTION_H_RANGE)
            && fraction(self.caption.gap, CAPTION_GAP_RANGE)
    }

    /// The caption frame's height and gap; a value out of its range (one written by hand)
    /// is the usual one.
    pub fn caption_box(&self) -> CaptionBox {
        let d = CaptionBox::default();
        let within = |v: Option<f64>, (lo, hi): (f64, f64)| v.filter(|v| v.is_finite() && (lo..=hi).contains(v));
        CaptionBox {
            h: within(self.caption.height, CAPTION_H_RANGE).unwrap_or(d.h),
            gap: within(self.caption.gap, CAPTION_GAP_RANGE).unwrap_or(d.gap),
        }
    }

    /// A kind's box as set, if it is one that fits the page.
    fn frame(kind: &TextKind) -> Option<Rect> {
        kind.frame.filter(good_box)
    }

    /// Where a chapter's title goes on the page `side`, in fractions of a page (x 0..2).
    pub fn title_box(&self, format: &Format, side: usize) -> Rect {
        Self::frame(&self.title).map_or_else(|| text_band(format, side), |f| in_margins(&f, format, side))
    }

    /// Where a text page's words go on the page `side`.
    pub fn text_box(&self, format: &Format, side: usize) -> Rect {
        Self::frame(&self.text).map_or_else(|| text_band(format, side), |f| in_margins(&f, format, side))
    }

    /// Where a text added by hand goes on the page `side`.
    pub fn added_box(&self, format: &Format, side: usize) -> Rect {
        in_margins(&self.boxes(format).added, format, side)
    }

    /// Each kind's box as set, or where it goes when not, in fractions of the margin box.
    pub fn boxes(&self, format: &Format) -> Boxes {
        let band = of_margins(&text_band(format, 1), format, 1);
        Boxes {
            title: Self::frame(&self.title).unwrap_or(band),
            text: Self::frame(&self.text).unwrap_or(band),
            added: Self::frame(&self.added).unwrap_or(Rect { x: 0.0, y: 0.42, w: 1.0, h: 0.12 }),
            caption: self.caption_box(),
        }
    }
}

/// Where each kind of text goes, every box set: fractions of the margin box (x from its
/// left edge on either page), and the caption's frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Boxes {
    pub title: Rect,
    pub text: Rect,
    pub added: Rect,
    pub caption: CaptionBox,
}

/// The band a text page's words and a chapter's title had before boxes could be set: the
/// width of the margin box, a little above the page's middle.
pub fn text_band(format: &Format, side: usize) -> Rect {
    let m = format.page_margins(side);
    Rect { x: side as f64 + m.left, y: 0.36, w: 1.0 - m.left - m.right, h: 0.16 }
}

/// `f`, in fractions of the margin box, in fractions of the page `side` (x 0..2).
pub fn in_margins(f: &Rect, format: &Format, side: usize) -> Rect {
    let m = format.page_margins(side);
    let (bw, bh) = (1.0 - m.left - m.right, 1.0 - m.top - m.bottom);
    Rect { x: side as f64 + m.left + f.x * bw, y: m.top + f.y * bh, w: f.w * bw, h: f.h * bh }
}

/// `r`, in fractions of the page `side` (x 0..2), in fractions of its margin box.
pub fn of_margins(r: &Rect, format: &Format, side: usize) -> Rect {
    let m = format.page_margins(side);
    let (bw, bh) = (1.0 - m.left - m.right, 1.0 - m.top - m.bottom);
    Rect { x: (r.x - side as f64 - m.left) / bw, y: (r.y - m.top) / bh, w: r.w / bw, h: r.h / bh }
}

/// Which text of a book a style of its own is for: named by what the text is, so it follows
/// the text when pages move.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TextOf {
    /// A photo's caption.
    Caption { slot: SlotId },
    /// A chapter's title.
    Section { section: SectionId },
    /// A text of the story.
    Slot { slot: SlotId },
    /// A text page of the book's own.
    Insert { insert: InsertId },
    /// Words of the book's own in a frame of a pinned spread.
    Frame { spread: SpreadId, frame: FrameId },
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

impl TextOf {
    /// The text a frame of the spread `spread` holds, if it holds words.
    pub fn of(spread: SpreadId, frame: FrameId, content: &Content, story_text: bool) -> Option<TextOf> {
        match content {
            Content::Caption { slot } => Some(TextOf::Caption { slot: *slot }),
            Content::Section { section } => Some(TextOf::Section { section: *section }),
            Content::Slot { slot } if story_text => Some(TextOf::Slot { slot: *slot }),
            Content::Insert { insert } => Some(TextOf::Insert { insert: *insert }),
            Content::Text { .. } => Some(TextOf::Frame { spread, frame }),
            _ => None,
        }
    }

    /// Whether it can be hidden in this book by its own mark (a chapter's title is taken
    /// out with its page, and a story's text left out, as before).
    pub fn hides(&self) -> bool {
        matches!(self, TextOf::Caption { .. } | TextOf::Insert { .. } | TextOf::Frame { .. })
    }
}

/// One text's own look in a book, over its kind's, and whether the book hides it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TextOwn {
    pub of: TextOf,
    #[serde(default)]
    pub style: TextStyle,
    /// Hidden: drawn faintly in the book window (when it shows hidden texts), in no export.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
}

impl TextOwn {
    /// Whether it changes nothing (and so is not kept).
    pub fn is_empty(&self) -> bool {
        self.style == TextStyle::default() && !self.hidden
    }
}

/// Pages a book shows no number on, though it shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolioSkip {
    /// A page a photo covers to its edges.
    FullBleed,
    /// A chapter's title page.
    TitlePage,
    /// A page with nothing on it.
    Blank,
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// Which pages show their numbers (*Page numbers* in *Text styles*).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Folios {
    pub show: bool,
    pub not_on: BTreeSet<FolioSkip>,
    /// The number the book's first page carries (the others count on from it); none: 1.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<u32>,
    /// At the foot of the page or its head; none: the foot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<FolioAt>,
}

/// Where the page numbers stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolioAt {
    Bottom,
    Top,
    /// A place a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// The highest number a book's first page may carry.
pub const FOLIO_START_MAX: u32 = 9999;

impl Default for Folios {
    /// A number on every page: what a book from before the setting shows.
    fn default() -> Self {
        Self { show: true, not_on: BTreeSet::new(), start: None, at: None }
    }
}

impl Folios {
    /// What a new book shows: no number on full-bleed photos, title pages or blank pages.
    pub fn new_book() -> Self {
        Self {
            show: true,
            not_on: [FolioSkip::FullBleed, FolioSkip::TitlePage, FolioSkip::Blank].into(),
            ..Self::default()
        }
    }

    pub fn is_known(&self) -> bool {
        !self.not_on.contains(&FolioSkip::Unknown) && self.at != Some(FolioAt::Unknown)
    }

    /// The number printed on the book's page `page` (counted from 1).
    pub fn number(&self, page: u32) -> u32 {
        page.saturating_add(self.start.unwrap_or(1).clamp(1, FOLIO_START_MAX)).saturating_sub(1)
    }

    /// Whether the numbers stand at the head of the page.
    pub fn at_top(&self) -> bool {
        self.at == Some(FolioAt::Top)
    }
}

/// A text's look, every value set: what the window, the PDF and the online zine set it in.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Look {
    /// None: the book window's serif.
    pub font: Option<String>,
    pub size: TextSize,
    /// The size it is set in, points: its own, or for one set to fit its frame, the book
    /// window's size of its kind (what a frame is measured from).
    pub pt: f64,
    pub colour: String,
    pub align: Align,
    pub valign: VAlign,
    pub leading: f64,
    pub weight: u16,
    pub italic: bool,
    /// Thousandths of the font's size.
    pub tracking: f64,
    pub case: Case,
    /// The box behind its words, `#rrggbbaa`; none: no box.
    pub back: Option<String>,
}

/// The look of each kind of text in a book.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Looks {
    pub title: Look,
    pub text: Look,
    pub caption: Look,
    pub added: Look,
    pub folio: Look,
}

/// The size of a caption in the book window before text styles, in hundredths of the
/// spread's width: 1.2 at most, less on pages so low that two lines would not fit the
/// caption's frame. Rounded as the window rounded it; never below 0.1, which only a page
/// over three times as wide as high reaches.
pub fn caption_cqw(page_width_mm: f64, page_height_mm: f64) -> f64 {
    let fit = (CAPTION_H * 50.0 * page_height_mm / page_width_mm - 0.6) / 2.6;
    ((fit * 1000.0).round() / 1000.0).clamp(0.1, 1.2)
}

impl Looks {
    /// What the book window drew before text styles, on pages of `format`: sizes that
    /// follow the page's width (hundredths of the spread's), titles and text pages centred.
    pub fn of_format(format: &Format) -> Self {
        let pt = |cqw: f64| cqw / 100.0 * 2.0 * format.width * PT_PER_MM;
        let look = |cqw: f64, colour: &str, align, valign, leading| Look {
            font: None,
            size: TextSize::Pt(pt(cqw)),
            pt: pt(cqw),
            colour: colour.to_owned(),
            align,
            valign,
            leading,
            weight: 400,
            italic: false,
            tracking: 0.0,
            case: Case::AsTyped,
            back: None,
        };
        Self {
            title: look(3.1, "#2a2622", Align::Centre, VAlign::Middle, 1.15),
            text: look(3.1, "#2a2622", Align::Centre, VAlign::Middle, 1.15),
            caption: look(caption_cqw(format.width, format.height), "#3a352f", Align::Start, VAlign::Top, 1.3),
            added: look(3.1, "#2a2622", Align::Start, VAlign::Top, 1.15),
            folio: look(1.05, "#6b655c", Align::Start, VAlign::Bottom, 1.2),
        }
    }

    /// The looks of a book of `format` with the text styles `styles`.
    pub fn of(styles: &TextStyles, format: &Format) -> Self {
        let base = Self::of_format(format);
        Self {
            title: styles.title.style.over(&base.title),
            text: styles.text.style.over(&base.text),
            caption: styles.caption.style.fixed().over(&base.caption),
            added: styles.added.style.over(&base.added),
            folio: styles.folio.fixed().over(&base.folio),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_is_a_number_or_auto_and_anything_else_is_a_newer_builds() {
        let read = |s: &str| serde_json::from_str::<TextStyle>(s).unwrap();
        assert_eq!(read(r#"{"size":9}"#).size, Some(TextSize::Pt(9.0)));
        assert_eq!(read(r#"{"size":10.5}"#).size, Some(TextSize::Pt(10.5)));
        assert_eq!(read(r#"{"size":"auto"}"#).size, Some(TextSize::Auto));
        let newer = read(r#"{"size":"fill","align":"distributed"}"#);
        assert_eq!((newer.size, newer.align), (Some(TextSize::Unknown), Some(Align::Unknown)));
        assert!(!newer.is_known());
        let back = serde_json::to_string(&TextStyle { size: Some(TextSize::Auto), ..TextStyle::default() }).unwrap();
        assert_eq!(back, r#"{"size":"auto"}"#);
        assert_eq!(serde_json::to_string(&TextStyle::default()).unwrap(), "{}", "nothing set, nothing written");
    }

    #[test]
    fn page_numbers_count_on_from_their_start_and_a_book_without_one_is_written_as_before() {
        let f = Folios::default();
        assert_eq!(f.number(1), 1);
        assert_eq!(f.number(7), 7);
        let f = Folios { start: Some(21), at: Some(FolioAt::Top), ..Folios::default() };
        assert_eq!(f.number(1), 21);
        assert_eq!(f.number(4), 24);
        assert!(f.at_top() && f.is_known());
        // One written by hand out of range counts from 1.
        assert_eq!(Folios { start: Some(0), ..Folios::default() }.number(3), 3);
        assert_eq!(serde_json::to_string(&Folios::default()).unwrap(), r#"{"show":true,"not_on":[]}"#);
        let newer: Folios = serde_json::from_str(r#"{"show":true,"not_on":[],"at":"margin"}"#).unwrap();
        assert!(!newer.is_known(), "a place a newer build wrote");
    }

    #[test]
    fn a_box_colour_is_four_hex_pairs_and_one_written_wrong_is_not_kept() {
        assert_eq!(rgba("#ffffffcc"), Some([255, 255, 255, 204]));
        assert_eq!(rgba("#fffc"), None);
        assert_eq!(rgba("#ffffff"), None);
        let good = TextStyle { back: Some("#10203040".into()), ..TextStyle::default() };
        assert!(good.is_valid());
        let bad = TextStyle { back: Some("white".into()), ..TextStyle::default() };
        assert!(!bad.is_valid());
        let base = Looks::of_format(&Format::default()).caption;
        assert_eq!(base.back, None);
        assert_eq!(good.over(&base).back.as_deref(), Some("#10203040"));
        // Unset: not written, so a book without boxes reads and writes as before.
        assert_eq!(serde_json::to_string(&TextStyle::default()).unwrap(), "{}");
    }

    #[test]
    fn weight_italic_spacing_and_capitals_are_set_over_the_kind_and_kept() {
        let read = |s: &str| serde_json::from_str::<TextStyle>(s).unwrap();
        let s = read(r#"{"weight":700,"italic":true,"tracking":50,"case":"upper"}"#);
        assert_eq!((s.weight, s.italic, s.tracking, s.case), (Some(700), Some(true), Some(50.0), Some(Case::Upper)));
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            r#"{"weight":700,"italic":true,"tracking":50.0,"case":"upper"}"#
        );
        assert!(s.is_known() && s.is_valid());
        let f = Format::default();
        let base = Looks::of_format(&f);
        assert_eq!(
            (base.title.weight, base.title.italic, base.title.tracking, base.title.case),
            (400, false, 0.0, Case::AsTyped)
        );
        let look = s.over(&base.title);
        assert_eq!((look.weight, look.italic, look.tracking, look.case), (700, true, 50.0, Case::Upper));
        // One text set back to upright over an italic kind.
        assert!(!TextStyle { italic: Some(false), ..TextStyle::default() }.over(&look).italic);
        // A case of a newer build, and values no book can have.
        assert!(!read(r#"{"case":"small_caps"}"#).is_known());
        let bad = TextStyle { weight: Some(1200), tracking: Some(f64::NAN), ..TextStyle::default() };
        assert!(!bad.is_valid());
        assert_eq!((bad.over(&base.title).weight, bad.over(&base.title).tracking), (400, 0.0));
    }

    #[test]
    fn unset_values_are_the_book_windows_and_set_ones_win() {
        let f = Format::default();
        let base = Looks::of_format(&f);
        assert_eq!(Looks::of(&TextStyles::default(), &f), base);
        // 3.1 hundredths of a 480 mm spread: 14.88 mm.
        assert!((base.title.pt - 14.88 * PT_PER_MM).abs() < 0.01);
        assert_eq!((base.title.align, base.caption.align), (Align::Centre, Align::Start));
        let mut styles = TextStyles::default();
        styles.caption.style =
            TextStyle { font: Some("Inter".into()), size: Some(TextSize::Pt(8.0)), ..TextStyle::default() };
        let looks = Looks::of(&styles, &f);
        assert_eq!(looks.caption.font.as_deref(), Some("Inter"));
        assert_eq!(looks.caption.size, TextSize::Pt(8.0));
        assert_eq!(looks.caption.colour, base.caption.colour, "what is not set stays");
        assert_eq!(looks.title, base.title);
    }

    #[test]
    fn boxes_are_where_they_were_until_set_then_within_the_margins_of_either_page() {
        let f = Format::default();
        let styles = TextStyles::default();
        assert_eq!(styles.title_box(&f, 1), text_band(&f, 1));
        assert_eq!(styles.caption_box(), CaptionBox { h: CAPTION_H, gap: CAPTION_GAP });
        let band = styles.boxes(&f).text;
        for side in 0..2 {
            let back = in_margins(&band, &f, side);
            let was = text_band(&f, side);
            assert!([back.x - was.x, back.y - was.y, back.w - was.w, back.h - was.h].iter().all(|d| d.abs() < 1e-9));
        }
        let mut set = TextStyles::default();
        set.title.frame = Some(Rect { x: 0.0, y: 0.0, w: 1.0, h: 0.5 });
        let m = f.page_margins(0);
        let left = set.title_box(&f, 0);
        assert!((left.x - m.left).abs() < 1e-9 && (left.y - m.top).abs() < 1e-9);
        assert!((left.w - (1.0 - m.left - m.right)).abs() < 1e-9);
        let right = set.title_box(&f, 1);
        assert!(right.x > 1.0 && (right.x - 1.0 - f.page_margins(1).left).abs() < 1e-9);
    }

    #[test]
    fn what_cannot_be_set_is_refused() {
        let mut s = TextStyles::default();
        assert!(s.is_valid());
        s.text.style.colour = Some("red".into());
        assert!(!s.is_valid());
        s.text.style.colour = Some("#ff0000".into());
        s.caption.height = Some(0.9);
        assert!(!s.is_valid());
        s.caption.height = None;
        s.folio.size = Some(TextSize::Pt(-3.0));
        assert!(!s.is_valid());
        s.folio.size = Some(TextSize::Pt(7.0));
        s.added.frame = Some(Rect { x: 0.2, y: 0.2, w: 0.0, h: 0.1 });
        assert!(!s.is_valid());
        assert_eq!(rgb("#0a0B0c"), Some([10, 11, 12]));
        assert_eq!(rgb("#+1+2+3"), None);
        assert_eq!(rgb("#0a0b0"), None);
    }

    #[test]
    fn values_written_by_hand_that_no_book_can_have_are_left_out() {
        let f = Format::default();
        let base = Looks::of_format(&f);
        let mut s = TextStyles::default();
        s.caption.style = TextStyle {
            font: Some("A\nB".into()),
            size: Some(TextSize::Pt(1e9)),
            colour: Some("red;background:url(x)".into()),
            leading: Some(0.0),
            ..TextStyle::default()
        };
        s.caption.height = Some(0.9);
        s.title.frame = Some(Rect { x: 0.0, y: 0.0, w: 0.0, h: 0.0 });
        let looks = Looks::of(&s, &f);
        assert_eq!(looks.caption, base.caption);
        assert_eq!(s.caption_box(), CaptionBox::default());
        assert_eq!(s.title_box(&f, 0), text_band(&f, 0));
        // The largest captions still leave four photos room.
        let mut s = TextStyles::default();
        s.caption.height = Some(CAPTION_H_RANGE.1);
        s.caption.gap = Some(CAPTION_GAP_RANGE.1);
        assert!(s.is_valid());
        for side in 0..2 {
            for (_, r) in crate::book::template_frames(crate::edition::Template::Four, side, &f, Some(s.caption_box()))
            {
                assert!(r.h > 0.1, "{r:?}");
            }
        }
    }

    #[test]
    fn a_new_book_numbers_only_pages_with_something_on_them_an_old_one_every_page() {
        assert_eq!(Folios::default().not_on.len(), 0);
        assert_eq!(Folios::new_book().not_on.len(), 3);
        let old: Folios = serde_json::from_str("{}").unwrap();
        assert!(old.show && old.not_on.is_empty());
        let newer: Folios = serde_json::from_str(r#"{"show":true,"not_on":["spreads"]}"#).unwrap();
        assert!(!newer.is_known());
    }
}
