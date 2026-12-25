//! A book's cover: its four pages (*Book setup › Cover*), laid out by themselves, apart from
//! the story's flow. They have no page numbers and count as no pages of the book.
//!
//! A page shows a photo, words, both or nothing ([`CoverLayout`]). A photo not chosen is the
//! book's first (on the front and the page behind it) or its last (on the back and the page
//! before it), and words not typed on the front are the book's name: a cover turned on is
//! one to start from.

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::book::{Kind, Shapes, UNKNOWN_ASPECT, fitted, template_frames};
use crate::crop::Crop;
use crate::edition::{Format, PhotoCrop, Rect, Template};
use crate::text::{Align, Look, Looks, PT_PER_MM, TextSize, TextStyle, VAlign};

/// The pages of a cover, in reading order: as [`Cover::pages`] and [`LaidCover::pages`]
/// have them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoverSide {
    Front,
    InsideFront,
    InsideBack,
    Back,
}

impl CoverSide {
    pub const ALL: [CoverSide; 4] = [Self::Front, Self::InsideFront, Self::InsideBack, Self::Back];

    /// Which page of the open book it is: 0 left, 1 right.
    pub fn side(self) -> usize {
        usize::from(matches!(self, Self::Front | Self::InsideBack))
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "Front cover",
            Self::InsideFront => "Inside front",
            Self::InsideBack => "Inside back",
            Self::Back => "Back cover",
        }
    }
}

/// A book's cover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cover {
    pub front: CoverPage,
    pub inside_front: CoverPage,
    pub inside_back: CoverPage,
    pub back: CoverPage,
}

impl Default for Cover {
    /// As it is when turned on: a photo and the book's name in front, the rest blank.
    fn default() -> Self {
        Self {
            front: CoverPage { layout: CoverLayout::PhotoTitle, ..CoverPage::default() },
            inside_front: CoverPage::default(),
            inside_back: CoverPage::default(),
            back: CoverPage::default(),
        }
    }
}

/// A page of a cover.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoverPage {
    pub layout: CoverLayout,
    /// The photo it shows, by its key; none: the book's first or last.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub photo: Option<String>,
    /// How a photo is cropped on it, kept for that photo; none, or another photo: centred
    /// on its subject.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<PhotoCrop>,
    /// Its words; none: the book's name on the front, nothing elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// How its words look, over the cover's look.
    pub style: TextStyle,
    /// Where its words are, in fractions of the page; none: inside the margins.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Rect>,
    /// Texts added to it, whatever its layout; later ones over earlier.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub more: Vec<CoverText>,
}

/// A text added to a page of a cover.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoverText {
    pub text: String,
    /// In fractions of the page.
    pub at: Rect,
    #[serde(default)]
    pub style: TextStyle,
}

/// Whether `r` is a place on one page (or just past its edges, into the bleed).
fn on_page(r: &Rect) -> bool {
    r.is_valid() && r.x + r.w <= 1.1
}

/// What a page of a cover shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoverLayout {
    /// A photo to the edges, words over it.
    PhotoTitle,
    /// A photo to the edges.
    Full,
    /// On the front: one photo round the outside of the cover, across the back and the front
    /// as they lie open, words over it. The back then shows its half, whatever its own layout.
    Around,
    /// All of a photo, inside the margins.
    Whole,
    /// Words alone.
    Title,
    #[default]
    Blank,
    /// One a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

impl CoverLayout {
    fn photo(self) -> Option<Template> {
        match self {
            Self::PhotoTitle | Self::Full => Some(Template::Full),
            Self::Around => Some(Template::Spread),
            Self::Whole => Some(Template::Whole),
            Self::Title | Self::Blank | Self::Unknown => None,
        }
    }

    fn words(self) -> bool {
        matches!(self, Self::PhotoTitle | Self::Around | Self::Title)
    }
}

impl Cover {
    /// Its pages, as [`CoverSide::ALL`].
    pub fn pages(&self) -> [&CoverPage; 4] {
        [&self.front, &self.inside_front, &self.inside_back, &self.back]
    }

    pub fn is_known(&self) -> bool {
        self.pages().iter().all(|p| {
            p.layout != CoverLayout::Unknown && p.style.is_known() && p.more.iter().all(|t| t.style.is_known())
        })
    }

    /// Why it is not a cover a book can have, if it is not.
    pub(crate) fn check(&self) -> Result<(), Error> {
        if !self.is_known() {
            return Err(Error::Unknown);
        }
        if self.pages().iter().any(|p| !p.style.is_valid() || p.more.iter().any(|t| !t.style.is_valid())) {
            return Err(Error::Invalid("a text style no book can be set in"));
        }
        if self.pages().iter().any(|p| p.at.iter().chain(p.more.iter().map(|t| &t.at)).any(|r| !on_page(r))) {
            return Err(Error::Invalid("a text off its page of the cover"));
        }
        Ok(())
    }
}

/// A cover laid out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidCover {
    /// As [`CoverSide::ALL`].
    pub pages: [LaidCoverPage; 4],
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidCoverPage {
    pub layout: CoverLayout,
    pub photo: Option<LaidCoverPhoto>,
    pub text: Option<LaidCoverText>,
    /// The texts added to it ([`CoverPage::more`]).
    pub more: Vec<LaidCoverText>,
    /// The look a text added to it starts with.
    pub added: Look,
}

/// The photo of a page of the cover. Places are on the open book, as a spread's frames.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidCoverPhoto {
    pub rect: Rect,
    /// None: the book has no photo to show.
    pub key: Option<String>,
    pub crop: Option<Crop>,
}

/// The words of a page of the cover.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidCoverText {
    pub rect: Rect,
    /// None: the book's name, which its layout does not know.
    pub text: Option<String>,
    pub look: Look,
    /// Whether it was put there by hand.
    pub placed: bool,
}

/// How large the words of a cover are to begin with, of the page's width.
const TITLE_SIZE: f64 = 0.09;
/// And a text added to it.
const ADDED_SIZE: f64 = 0.04;

/// The look a cover's words have with no style of their own: the chapter titles' font, large,
/// white at the head of a photo, dark in the middle of an empty page.
fn look(layout: CoverLayout, format: &Format, looks: &Looks) -> Look {
    let pt = (format.width * TITLE_SIZE * PT_PER_MM).round();
    let over = matches!(layout.photo(), Some(Template::Full | Template::Spread));
    Look {
        size: TextSize::Pt(pt),
        pt,
        align: Align::Centre,
        valign: if over { VAlign::Top } else { VAlign::Middle },
        leading: 1.15,
        colour: if over { "#ffffff".to_owned() } else { looks.title.colour.clone() },
        back: None,
        ..looks.title.clone()
    }
}

/// Lays `cover` out on pages of `format`, `ends` the book's first and last photos.
pub(crate) fn lay_out(
    cover: &Cover,
    format: &Format,
    looks: &Looks,
    ends: [Option<&str>; 2],
    shapes: &Shapes,
) -> LaidCover {
    let page = |at: usize| {
        let (page, side) = (cover.pages()[at], CoverSide::ALL[at]);
        let outer = matches!(side, CoverSide::Front | CoverSide::Back);
        // The front's photo, across the back too: open, the back is the left page.
        let around = outer && cover.front.layout == CoverLayout::Around;
        let layout = match page.layout {
            _ if around => CoverLayout::Around,
            CoverLayout::Around => CoverLayout::Full,
            own => own,
        };
        let (from, end) = if around { (&cover.front, ends[0]) } else { (page, ends[at / 2]) };
        let photo = layout.photo().map(|template| {
            let key = from.photo.clone().or_else(|| end.map(str::to_owned));
            let aspect = match key.as_ref().and_then(|k| shapes.get(k)) {
                Some(&(w, h)) if w > 0 && h > 0 => f64::from(w) / f64::from(h),
                _ => UNKNOWN_ASPECT,
            };
            let cell = template_frames(template, side.side(), format, None)
                .into_iter()
                .find_map(|(kind, rect)| (kind == Kind::Photo).then_some(rect))
                .unwrap_or_default();
            // A whole photo is shown whole: a crop made while it filled the page waits for that.
            let crop = from
                .crop
                .as_ref()
                .filter(|c| key.as_ref() == Some(&c.key) && layout != CoverLayout::Whole)
                .map(|c| c.crop);
            LaidCoverPhoto { rect: fitted(template, cell, aspect, format), key, crop }
        });
        let on_spread = |r: Rect| Rect { x: side.side() as f64 + r.x, ..r };
        let text = layout.words().then(|| {
            let m = format.page_margins(side.side());
            let rect =
                Rect { x: side.side() as f64 + m.left, y: m.top, w: 1.0 - m.left - m.right, h: 1.0 - m.top - m.bottom };
            let rect = page.at.map_or(rect, on_spread);
            let text = match &page.text {
                None if side == CoverSide::Front => None,
                text => Some(text.clone().unwrap_or_default()),
            };
            LaidCoverText { rect, text, look: page.style.over(&look(layout, format, looks)), placed: page.at.is_some() }
        });
        let pt = (format.width * ADDED_SIZE * PT_PER_MM).round();
        // As a text added to any page: from the top left.
        let kind = Look {
            size: TextSize::Pt(pt),
            pt,
            align: Align::Start,
            valign: VAlign::Top,
            ..look(layout, format, looks)
        };
        let added = |t: &CoverText| LaidCoverText {
            rect: on_spread(t.at),
            text: Some(t.text.clone()),
            look: t.style.over(&kind),
            placed: true,
        };
        LaidCoverPage { layout, photo, text, more: page.more.iter().map(added).collect(), added: kind.clone() }
    };
    LaidCover { pages: [page(0), page(1), page(2), page(3)] }
}

#[cfg(test)]
#[path = "cover_tests.rs"]
mod tests;
