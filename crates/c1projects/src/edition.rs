//! Editions: a version laid out for print, a book or an exhibition's walls (`walls`).
//!
//! An edition is a document of its own with a history of its own (`history`), changed only
//! by [`EditionOp`]s as a version is by `Op`s. It names the version whose sequence it lays
//! out and keeps only what the user decided for it: the book's format, the spreads the
//! user changed by hand (pinned), and per slot the alternate it shows, its caption and its
//! crop. Every other spread is laid out from the sequence each time it is shown
//! (`book::layout`), so a change to the sequence reaches it at once, and a pinned spread is
//! never rewritten: it is marked for review instead.
//!
//! An edition follows its version's sequence (the story) live, with changes of its own on
//! top (`overlay`): slots it leaves out, slots it puts elsewhere (anchored before or after
//! another slot, as pinned spreads are), and in a book, pages and breaks of its own between
//! them. Each is shown as differing from the story, to be applied to it or dropped.
//!
//! Places on a spread are in fractions of a page: `x` runs from 0 (the left page's outer
//! edge) to 2 (the right page's), `y` from 0 (top) to 1 (bottom), so a pinned spread keeps
//! its look when the format changes.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use serde::{Deserialize, Serialize};

use crate::cover::Cover;
use crate::crop::Crop;
use crate::frames::{FrameTypeId, PrintFrame, ShowFrame};
use crate::history::Document;
use crate::text::{Folios, TextOwn, TextStyles};
use crate::walls::{self, Arrange, Hang, Wall, WallId, Walls};
use crate::{Error, FirstPage, SCHEMA, SectionId, SlotId, VersionId};

id!(
    /// An edition of a project: a book (later an exhibition) with a history of its own.
    EditionId
);
id!(
    /// A spread of a book. One laid out from the sequence has an id made from what it
    /// shows, so it keeps it while that stays; pinned, it keeps it for good.
    SpreadId
);
id!(
    /// A frame of a spread.
    FrameId
);
id!(
    /// A page or a break a book puts among the story's slots, of its own.
    InsertId
);

/// What the user calls an edition. Not part of any history.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditionMeta {
    pub name: String,
}

/// An edition: the version it lays out, the choices made for it alone, and its layout.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Edition {
    /// The [`SCHEMA`] it was written with.
    pub schema: u32,
    /// The version whose sequence it lays out.
    pub version: VersionId,
    /// The alternate a slot shows in this edition, where it is not the version's choice.
    /// One no longer in the slot's stack is passed over.
    pub chosen: BTreeMap<SlotId, String>,
    /// A slot's caption in this edition, in place of the photo's caption in the catalog.
    pub captions: BTreeMap<SlotId, String>,
    /// How a slot's photo is cropped in its frame; a slot with none is centred on its
    /// subject. Kept for the photo it was set on: another alternate starts afresh.
    pub crops: BTreeMap<SlotId, PhotoCrop>,
    /// The story's slots this edition leaves out.
    pub left_out: BTreeSet<SlotId>,
    /// The slots this edition puts elsewhere than the story does, in the order they were
    /// put there (one per slot). A move whose slot or anchor the story no longer has is
    /// passed over.
    pub moves: Vec<LocalMove>,
    pub layout: Layout,
}

impl Default for Edition {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            version: VersionId::default(),
            chosen: BTreeMap::new(),
            captions: BTreeMap::new(),
            crops: BTreeMap::new(),
            left_out: BTreeSet::new(),
            moves: Vec::new(),
            layout: Layout::default(),
        }
    }
}

impl Edition {
    /// A new book of `version`, in the default format, every spread laid out from it, its
    /// photo pages on the *Whole photo* layout. (A book from before page layouts has no default
    /// layout: it keeps its rhythm, see [`PageDefault::Rhythm`].)
    pub fn book(version: VersionId) -> Self {
        let book =
            Book { default_layout: Some(PageDefault::Whole), folios: Some(Folios::new_book()), ..Book::default() };
        Self { version, layout: Layout::Book(book), ..Self::default() }
    }

    /// A new book of `version` as [`Edition::book`], started as `start` says.
    pub fn book_as(version: VersionId, start: &NewBook) -> Result<Self, Error> {
        if start.fastening == Fastening::Unknown {
            return Err(Error::Unknown);
        }
        if let Some(why) = start.format.problem() {
            return Err(Error::Invalid(why));
        }
        let mut edition = Self::book(version);
        let book = edition.book_mut()?;
        (book.format, book.fastening) = (start.format, Some(start.fastening));
        book.cover = start.cover.then(Box::default);
        Ok(edition)
    }

    /// New walls for an exhibition of `version`, each `like` that one, its photos flowing
    /// across them.
    pub fn walls(version: VersionId, like: &walls::NewWall) -> Result<Self, Error> {
        Ok(Self { version, layout: Layout::Walls(walls::first_walls(like)?), ..Self::default() })
    }

    /// The book it lays out; none for walls, or a layout of a kind only a newer build knows.
    pub fn as_book(&self) -> Option<&Book> {
        match &self.layout {
            Layout::Book(book) => Some(book),
            Layout::Walls(_) | Layout::Unknown => None,
        }
    }

    /// The walls it hangs; none for a book, or a layout only a newer build knows.
    pub fn as_walls(&self) -> Option<&Walls> {
        match &self.layout {
            Layout::Walls(walls) => Some(walls),
            Layout::Book(_) | Layout::Unknown => None,
        }
    }

    /// The kind of edition it is.
    pub fn kind(&self) -> EditionKind {
        match &self.layout {
            Layout::Book(_) => EditionKind::Book,
            Layout::Walls(_) => EditionKind::Walls,
            Layout::Unknown => EditionKind::Unknown,
        }
    }

    fn book_mut(&mut self) -> Result<&mut Book, Error> {
        match &mut self.layout {
            Layout::Book(book) => Ok(book),
            Layout::Walls(_) => Err(Error::Invalid("that is a book's change")),
            Layout::Unknown => Err(Error::Unknown),
        }
    }

    fn walls_mut(&mut self) -> Result<&mut Walls, Error> {
        match &mut self.layout {
            Layout::Walls(walls) => Ok(walls),
            Layout::Book(_) => Err(Error::Invalid("that is an exhibition's change")),
            Layout::Unknown => Err(Error::Unknown),
        }
    }

    /// Its pages and breaks of its own (an exhibition's are breaks), in the order it keeps
    /// them.
    pub fn inserts(&self) -> &[Insert] {
        match &self.layout {
            Layout::Book(book) => &book.inserts,
            Layout::Walls(walls) => &walls.inserts,
            Layout::Unknown => &[],
        }
    }

    fn inserts_mut(&mut self) -> Result<&mut Vec<Insert>, Error> {
        match &mut self.layout {
            Layout::Book(book) => Ok(&mut book.inserts),
            Layout::Walls(walls) => Ok(&mut walls.inserts),
            Layout::Unknown => Err(Error::Unknown),
        }
    }
}

/// What an edition lays its story out as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditionKind {
    #[default]
    Book,
    Walls,
    /// A kind a newer build wrote.
    #[serde(other)]
    Unknown,
}

/// Before or after the slot something is anchored to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Before,
    #[default]
    After,
}

/// A slot of the story an edition puts elsewhere: right before or after `anchor`, wherever
/// the story has that, so the move survives any change to the story that keeps both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LocalMove {
    pub slot: SlotId,
    pub anchor: SlotId,
    pub place: Place,
}

/// A page or break of a book's own, anchored before or after a slot of the story. Those
/// anchored to the same slot on the same side come in the order the book keeps them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Insert {
    pub id: InsertId,
    pub kind: InsertKind,
    pub anchor: SlotId,
    pub place: Place,
    /// The words of a text page.
    pub text: String,
}

/// What a book puts among the story's slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsertKind {
    /// A page left blank.
    #[default]
    Blank,
    /// A page of words.
    Text,
    /// No page: the next page starts on a new spread.
    Break,
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// How a book opens its chapters (its *Chapter start*). A chapter with no title, or whose
/// title page the book took out, gets none of it: it runs on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterOpening {
    /// No title page: the chapter runs on from the one before.
    Continue,
    /// The title on a page of its own, where the chapter comes; its photos go on from the
    /// next page.
    TitlePage,
    /// On a new spread: the title on its left page (a blank before it when needed), the
    /// chapter's first photo full on the right.
    #[default]
    TitleSpread,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// How a book lays its photos on spreads (its *Pairs*): on facing pages, two pages a spread
/// as its rhythm has them, or one photo to a spread, on the right page with the left one
/// left blank.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pairing {
    /// Facing pages: what every book laid out before the setting.
    #[default]
    Facing,
    /// One photo on each spread, on its right page.
    OnePerSpread,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// How a book's leaves are held together (its *Binding*), which says how many pages it can
/// have.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fastening {
    /// Sheets folded into one another and stapled in the fold: four pages each.
    Stapled,
    /// Single leaves glued (or sewn) at the spine: two pages each.
    Glued,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// What a new book starts as.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewBook {
    pub format: Format,
    pub fastening: Fastening,
    /// Whether it has a cover ([`Cover::default`]).
    #[serde(default)]
    pub cover: bool,
}

/// Which captions a book shows (its *Captions*): where the words come from, or none at all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptionMode {
    /// The caption (or description) of Capture One, unless one was typed in the book: what
    /// every book showed before the setting.
    #[default]
    FromC1,
    /// Only the captions typed in this book.
    Typed,
    /// None: no caption frames, and no room kept for them in the templates.
    None,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// The layout a book gives the photo pages that have none of their own (*Default layout*).
///
/// A book from before page layouts has none set and keeps its rhythm ([`PageDefault::Rhythm`]):
/// the spreads it showed, page for page. New books start on [`PageDefault::Whole`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PageDefault {
    /// One photo a page, within the margins.
    #[default]
    Margin,
    /// One photo a page, all of it, as large as the margins allow.
    Whole,
    /// One photo a page, to the trim edges and into the bleed.
    Full,
    /// One photo a page, smaller, with room around it.
    Window,
    /// One photo a page, in turn: Margin, Window, Margin, Full ([`VARIED`]), whatever the
    /// photo's shape (*Varied (classic)*: only for books already on it).
    Varied,
    /// One photo a page, in turn: Whole, Window, Whole, Full, but Whole where the photo's
    /// shape does not suit the turn ([`varied_by_shape`]).
    VariedByShape,
    /// The rhythm of templates books were laid out on before page layouts, spread by spread
    /// ([`Book::rhythm`]), with the chapters' first photos full facing their titles.
    Rhythm,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// The layouts [`PageDefault::Varied`] gives photo pages, in turn.
pub const VARIED: [Template; 4] = [Template::Margin, Template::Window, Template::Margin, Template::Full];

/// The most of a photo (0 to 1) a *Window* or *Full* page of [`PageDefault::VariedByShape`] cuts.
const MOST_CUT: f64 = 0.25;

/// The layout [`PageDefault::VariedByShape`] gives the photo page that takes the default
/// `turn`th (from 0), for a photo of shape `photo` on a page of shape `page` whose *Window*
/// has the shape `window` (width / height): a *Window* only for a landscape photo, and it or
/// a *Full* only if it cuts a quarter of the photo or less. Always a layout of one photo, so shapes never change the paging.
pub fn varied_by_shape(turn: usize, photo: f64, page: f64, window: f64) -> Template {
    let suits = |frame: f64| 1.0 - (photo / frame).min(frame / photo) <= MOST_CUT + 1e-9;
    match turn % 4 {
        1 if photo > 1.0 && suits(window) => Template::Window,
        3 if suits(page) => Template::Full,
        _ => Template::Whole,
    }
}

impl PageDefault {
    /// The one template it gives every photo page, if it gives one.
    pub fn template(self) -> Option<Template> {
        match self {
            PageDefault::Margin => Some(Template::Margin),
            PageDefault::Whole => Some(Template::Whole),
            PageDefault::Full => Some(Template::Full),
            PageDefault::Window => Some(Template::Window),
            PageDefault::Varied | PageDefault::VariedByShape | PageDefault::Rhythm | PageDefault::Unknown => None,
        }
    }
}

/// A page's layout of its own: its template and, for a text layout, its words.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageLayout {
    pub template: Template,
    /// The words of a [`Template::Text`] page.
    pub text: String,
}

/// A crop kept for the photo it was set on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoCrop {
    pub key: String,
    pub crop: Crop,
}

/// What an edition lays its sequence out as.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Layout {
    Book(Book),
    /// An exhibition's walls.
    Walls(Walls),
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

impl Default for Layout {
    fn default() -> Self {
        Layout::Book(Book::default())
    }
}

/// A book: its format, the rhythm of templates its spreads are laid out with, and the
/// spreads the user pinned.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub format: Format,
    /// The spreads a run of photos is laid out on, in turn, over and over.
    pub rhythm: Vec<[Template; 2]>,
    /// The spreads changed by hand, which the layout keeps as they are (any order: each
    /// goes where its slots are in the sequence).
    pub spreads: Vec<Spread>,
    /// How its chapters opened before *Chapter start* (a book of 0.12): read only while
    /// `chapter_start` is not set, with the project's setting (see
    /// [`ChapterOpening::from_legacy`]).
    pub chapter_pages: ChapterPages,
    /// The chapters whose title page was taken out of this book: their titles are shown
    /// nowhere in it (on a pinned spread, the title's frame is left out).
    pub untitled: BTreeSet<SectionId>,
    /// Its pages and breaks of its own, anchored among the story's slots.
    pub inserts: Vec<Insert>,
    /// How its chapters open; none for a book from before the setting, which keeps what it
    /// showed (from the project's setting and its `chapter_pages`).
    pub chapter_start: Option<ChapterOpening>,
    /// Which page of its first spread it starts on; none for a book from before the
    /// setting: the project's.
    pub first_page: Option<FirstPage>,
    /// How it lays its photos on spreads; none for a book from before the setting, which
    /// keeps facing pages (the only way a book was laid out then: the project's old *Pairs*
    /// was a way of showing the sequence, never a book's).
    pub pairing: Option<Pairing>,
    /// Which captions it shows (*Captions*).
    pub captions: CaptionMode,
    /// It took the story's blank pages and pauses over as pages and breaks of its own
    /// ([`EditionOp::TakeLayout`]): it lays out none that come back to the story (an undo
    /// there), so they are never shown twice.
    pub layout_taken: bool,
    /// The layout of its photo pages that have none of their own (its *Default layout*);
    /// none for a book from before page layouts, which keeps its rhythm
    /// ([`PageDefault::Rhythm`]).
    pub default_layout: Option<PageDefault>,
    /// The pages with a layout of their own that holds no photo (text, blank), by page
    /// number (the page where the layout starts: before a blank the layout puts in front
    /// of it). A page that leads no photo has nothing else to be kept by: one whose number
    /// holds no such page any more loses it (`book::stale_layouts`). A book from before
    /// layouts by photo may have photo layouts here too: they are moved to `slots` once
    /// the book is laid out (`book::migrate_layouts`) and read from here until then.
    #[serde(with = "page_numbers")]
    pub pages: BTreeMap<u32, PageLayout>,
    /// The photo pages with a layout of their own, by the slot that leads the page (its
    /// first photo), as a print's frame on a wall is kept by its slot: they follow their
    /// photo when pages move. One whose slot is not in the story (or leads no page now) is
    /// kept and not used, so the story's undo brings it back.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub slots: BTreeMap<SlotId, PageLayout>,
    /// How each kind of its texts looks and where it goes (*Text styles*).
    #[serde(skip_serializing_if = "TextStyles::is_default")]
    pub styles: Box<TextStyles>,
    /// Which pages show their numbers; none for a book from before the setting: every page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub folios: Option<Folios>,
    /// Texts with a look of their own, or hidden, one entry a text.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub texts: Vec<TextOwn>,
    /// Pages whose number is shown or hidden by hand, over the rules of `folios`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty", with = "page_numbers")]
    pub folio_pages: BTreeMap<u32, bool>,
    /// How its leaves are held together (*Binding*); none for a book from before the
    /// setting, which is not told how many pages it needs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fastening: Option<Fastening>,
    /// Its cover; none: it has none, its first page is its front.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover: Option<Box<Cover>>,
}

/// A book's own page layouts in JSON: an object by page number, its keys as text, as JSON
/// has them (and as a book read inside its tagged [`Layout`] can read them back).
mod page_numbers {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<V: Serialize, S: Serializer>(pages: &BTreeMap<u32, V>, s: S) -> Result<S::Ok, S::Error> {
        let by_text: BTreeMap<String, &V> = pages.iter().map(|(k, v)| (k.to_string(), v)).collect();
        by_text.serialize(s)
    }

    /// A key that is not a page number is passed over.
    pub fn deserialize<'de, V: Deserialize<'de>, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u32, V>, D::Error> {
        let by_text = BTreeMap::<String, V>::deserialize(d)?;
        Ok(by_text.into_iter().filter_map(|(k, v)| Some((k.parse().ok()?, v))).collect())
    }
}

impl Default for Book {
    fn default() -> Self {
        Self {
            format: Format::default(),
            rhythm: default_rhythm(),
            spreads: Vec::new(),
            chapter_pages: ChapterPages::default(),
            untitled: BTreeSet::new(),
            inserts: Vec::new(),
            chapter_start: None,
            first_page: None,
            pairing: None,
            captions: CaptionMode::default(),
            layout_taken: false,
            default_layout: None,
            pages: BTreeMap::new(),
            slots: BTreeMap::new(),
            styles: Box::default(),
            folios: None,
            texts: Vec::new(),
            folio_pages: BTreeMap::new(),
            fastening: None,
            cover: None,
        }
    }
}

impl Book {
    /// How its chapters open: its own setting or, for a book from before it, what it showed
    /// with the project's `legacy` setting.
    pub fn opening(&self, legacy: crate::ChapterStart) -> ChapterOpening {
        self.chapter_start.unwrap_or_else(|| ChapterOpening::from_legacy(legacy, self.chapter_pages))
    }

    /// How it lays its photos on spreads: its own setting, else facing pages.
    pub fn pairs(&self) -> Pairing {
        self.pairing.unwrap_or_default()
    }

    /// The layout of its photo pages that have none of their own: its own setting, else (a
    /// book from before page layouts) its rhythm.
    pub fn page_default(&self) -> PageDefault {
        self.default_layout.unwrap_or(PageDefault::Rhythm)
    }

    /// The insert `id`.
    pub fn insert(&self, id: InsertId) -> Option<&Insert> {
        self.inserts.iter().find(|i| i.id == id)
    }
}

impl ChapterOpening {
    /// What a book of 0.12 showed, with the project's `start` and the book's `pages`:
    ///
    /// | project's chapter start | book's chapter pages | Chapter start |
    /// |---|---|---|
    /// | new spread | title and photo, title only | Title spread |
    /// | continuous | title and photo, title only | Title page |
    /// | either | none | Continue |
    ///
    /// Title only on a new spread had the rhythm's photo facing the title, where a title
    /// spread has the chapter's first photo full; chapters with no title page on new
    /// spreads now run on.
    pub fn from_legacy(start: crate::ChapterStart, pages: ChapterPages) -> Self {
        match (pages, start) {
            (ChapterPages::None, _) => ChapterOpening::Continue,
            (_, crate::ChapterStart::NewSpread) => ChapterOpening::TitleSpread,
            (_, crate::ChapterStart::Continuous) => ChapterOpening::TitlePage,
        }
    }
}

/// How a book opens its chapters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterPages {
    /// The title on a page, and the chapter's first photo full on the page facing it (when
    /// the title is on the left).
    #[default]
    TitleAndPhoto,
    /// The title on a page; the chapter's photos go on from the next page, on the rhythm.
    TitleOnly,
    /// No title pages: each chapter starts with its photos (on a spread of its own, as the
    /// project says).
    None,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// The prototype's rhythm: a breath, two on a page, a photo across the spread, …
pub fn default_rhythm() -> Vec<[Template; 2]> {
    use Template::*;
    vec![[Blank, Window], [TwoTall, Margin], [Spread, Spread], [Margin, Blank], [TwoWide, Full], [Window, Window]]
}

/// A book's page, in millimetres: its trimmed size, the bleed past the trim, and the
/// margins (outer: away from the spine, inner: at it).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Format {
    pub width: f64,
    pub height: f64,
    pub bleed: f64,
    pub margins: Margins,
}

impl Default for Format {
    /// 24 × 30 cm, upright: the prototype's.
    fn default() -> Self {
        Self {
            width: 240.0,
            height: 300.0,
            bleed: 3.0,
            margins: Margins { outer: 15.0, inner: 20.0, top: 18.0, bottom: 26.0 },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Margins {
    pub outer: f64,
    pub inner: f64,
    pub top: f64,
    pub bottom: f64,
}

/// The sizes a format may have, in millimetres.
pub const PAGE_MM: std::ops::RangeInclusive<f64> = 50.0..=1000.0;
pub const BLEED_MM: std::ops::RangeInclusive<f64> = 0.0..=25.0;

impl Format {
    /// Why it is not a format a book can have, if it is not.
    pub fn problem(&self) -> Option<&'static str> {
        let Margins { outer, inner, top, bottom } = self.margins;
        let all = [self.width, self.height, self.bleed, outer, inner, top, bottom];
        if all.iter().any(|v| !v.is_finite() || *v < 0.0) {
            return Some("a format's sizes are numbers of millimetres, none below 0");
        }
        if !PAGE_MM.contains(&self.width) || !PAGE_MM.contains(&self.height) {
            return Some("a page is 50 to 1000 mm on each side");
        }
        if !BLEED_MM.contains(&self.bleed) {
            return Some("a bleed is 0 to 25 mm");
        }
        if outer + inner >= self.width * 0.8 || top + bottom >= self.height * 0.8 {
            return Some("the margins leave too little of the page");
        }
        None
    }

    /// The margins of the page `side` (0 left, 1 right), in fractions of the page.
    pub fn page_margins(&self, side: usize) -> PageMargins {
        let Margins { outer, inner, top, bottom } = self.margins;
        let (left, right) = if side == 0 { (outer, inner) } else { (inner, outer) };
        PageMargins {
            left: left / self.width,
            right: right / self.width,
            top: top / self.height,
            bottom: bottom / self.height,
        }
    }
}

/// A page's margins in fractions of the page, as seen on it: left and right, not inner
/// and outer.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PageMargins {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

/// A layout of a page (or with [`Template::Spread`], of both pages as one). The window
/// names them as the prototype did (pusta, pełna, margines, okno, 2 pion, 2 poziom, 4,
/// tekst, rozkładówka).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Template {
    /// Nothing on it.
    #[default]
    Blank,
    /// One photo to the trim edges and past them (into the bleed).
    Full,
    /// One photo filling the page within its margins.
    Margin,
    /// One photo, all of it, as large as the margins allow: its frame has its shape.
    Whole,
    /// One photo, smaller, with room around it.
    Window,
    /// Two photos side by side, upright.
    TwoTall,
    /// Two photos one above the other.
    TwoWide,
    /// Three photos one above the other, all of each.
    ThreeWide,
    /// Four photos one above the other, all of each.
    FourColumn,
    /// Four photos, two by two.
    Four,
    /// A line of text: a chapter's title, a text of the sequence.
    Text,
    /// One photo across both pages: a spread's template on both sides.
    Spread,
    /// A template a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// A place on a spread, in fractions of a page: `x` 0..2 across both pages, `y` 0..1 down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    /// Whether it is a place a frame can have: finite, not empty, and on the spread (or
    /// just past its edges, into the bleed).
    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.w, self.h].iter().all(|v| v.is_finite())
            && self.w > 0.0
            && self.h > 0.0
            && self.x >= -0.1
            && self.y >= -0.1
            && self.x + self.w <= 2.1
            && self.y + self.h <= 1.1
    }

    /// The page its centre is on: 0 left, 1 right.
    pub fn side(&self) -> usize {
        usize::from(self.x + self.w / 2.0 >= 1.0)
    }
}

/// A spread the user changed, kept as it is: its template, its frames and the slots it
/// holds. Laid out where the first of its slots is in the sequence.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spread {
    pub id: SpreadId,
    /// Its pages' templates: the left and the right, or [`Template::Spread`] on both.
    pub template: [Template; 2],
    /// To be looked at again: the format changed since it was pinned. (The layout adds
    /// other reasons of its own: a slot gone from the sequence, or moved.)
    pub review: bool,
    /// The slot laid out last before it when it was pinned: where it goes when none of
    /// its slots is in the sequence any more (none: the start).
    pub after: Option<SlotId>,
    /// The slots it holds: those its frames show, and the blank pages and pauses of the
    /// sequence laid out on it.
    pub slots: Vec<SlotId>,
    pub frames: Vec<Frame>,
    /// The chapter it opened when it was pinned: the layout counts its title as shown here,
    /// so a title page the user took off stays off (none: it opened none).
    pub opens: Option<SectionId>,
    /// The book's own pages laid out on it (its text pages are shown by its frames too).
    pub inserts: Vec<InsertId>,
}

impl Spread {
    /// Every slot it holds: those it lists, and those its frames show.
    pub fn held(&self) -> Vec<SlotId> {
        let mut out = self.slots.clone();
        for frame in &self.frames {
            if let Content::Slot { slot } = frame.content
                && !out.contains(&slot)
            {
                out.push(slot);
            }
        }
        out
    }

    fn frame_mut(&mut self, id: FrameId) -> Result<&mut Frame, Error> {
        self.frames.iter_mut().find(|f| f.id == id).ok_or(Error::Invalid("the spread has no such frame"))
    }
}

/// A frame of a spread and what it shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Frame {
    pub id: FrameId,
    pub rect: Rect,
    pub content: Content,
}

/// What a frame shows.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Content {
    /// Nothing yet: a photo frame of a template with more frames than photos.
    #[default]
    Empty,
    /// A slot of the sequence: its photo (the edition's alternate), its placeholder or
    /// its text.
    Slot { slot: SlotId },
    /// A section's title, as the sequence has it.
    Section { section: SectionId },
    /// Words of the edition's own: a template's text frame, or one added anywhere (*Add
    /// text*, set in the Added kind of Text styles).
    Text {
        #[serde(default)]
        text: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        added: bool,
    },
    /// The caption of the slot's photo: the edition's own, or the catalog's.
    Caption { slot: SlotId },
    /// The words of a text page of the book's own.
    Insert { insert: InsertId },
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// One change to an edition. Only ever added to, as `Op` is; one this build does not know
/// reads as [`EditionOp::Unknown`] and opens the edition read-only. A change to a spread
/// laid out from the sequence first pins it ([`EditionOp::PinSpread`], with what it shows
/// then), in the same batch: replaying the history needs no sequence.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum EditionOp {
    /// Lays out another version of the project.
    SetVersion {
        version: VersionId,
    },
    /// Changes the format. Pinned spreads keep their frames (in fractions of a page) and
    /// are marked for review.
    SetFormat {
        format: Format,
    },
    /// Keeps a spread as it is, from now on. None of its slots may be held by another
    /// pinned spread.
    PinSpread {
        spread: Spread,
    },
    /// Replaces a pinned spread (a new template): same id, new frames and slots.
    SetSpread {
        spread: Spread,
    },
    /// Moves or resizes a frame of a pinned spread (a caption's too).
    SetFrame {
        spread: SpreadId,
        frame: FrameId,
        rect: Rect,
    },
    /// Swaps what two frames of a pinned spread show.
    SwapFrames {
        spread: SpreadId,
        a: FrameId,
        b: FrameId,
    },
    /// Sets the words of a text frame of a pinned spread.
    SetText {
        spread: SpreadId,
        frame: FrameId,
        text: String,
    },
    /// Crops a slot's photo `key` in its frame; none: centred on its subject again. Pins
    /// nothing: the crop goes with the slot wherever it is laid out.
    SetCrop {
        slot: SlotId,
        key: String,
        crop: Option<Crop>,
    },
    /// A slot's caption in this edition; none: the catalog's again.
    SetCaption {
        slot: SlotId,
        text: Option<String>,
    },
    /// The alternate a slot shows in this edition; none: the version's choice again.
    Choose {
        slot: SlotId,
        key: Option<String>,
    },
    /// Lets a pinned spread go: it is laid out from the sequence again.
    ResetSpread {
        spread: SpreadId,
    },
    /// Takes a pinned spread's review mark off.
    Reviewed {
        spread: SpreadId,
    },
    /// How the book's chapters open.
    SetChapterPages {
        pages: ChapterPages,
    },
    /// Takes a chapter's title page out of the book.
    RemoveChapterPage {
        section: SectionId,
    },
    /// Puts a chapter's title page taken out of the book back.
    RestoreChapterPage {
        section: SectionId,
    },
    /// Leaves slots of the story out of this edition.
    LeaveOut {
        slots: Vec<SlotId>,
    },
    /// Brings slots left out back, where the edition has them.
    BringBack {
        slots: Vec<SlotId>,
    },
    /// Puts a slot before or after another in this edition, in place of any move of it
    /// before. Not checked against the story: a move whose slots it lacks is passed over.
    MoveLocal {
        slot: SlotId,
        anchor: SlotId,
        place: Place,
    },
    /// Drops the edition's move of a slot: it goes where the story has it.
    FollowOrder {
        slot: SlotId,
    },
    /// Puts a page or break of the book's own into it: before the insert `before` among
    /// its inserts, at their end for none.
    Insert {
        insert: Insert,
        before: Option<InsertId>,
    },
    /// Takes a page or break of the book's own out.
    RemoveInsert {
        insert: InsertId,
    },
    /// The words of a text page of the book's own.
    SetInsertText {
        insert: InsertId,
        text: String,
    },
    /// Anchors a page or break elsewhere (its anchor left the story), and moves it before
    /// the insert `before` (to the end for none).
    Reanchor {
        insert: InsertId,
        anchor: SlotId,
        place: Place,
        before: Option<InsertId>,
    },
    /// How the book opens its chapters.
    SetChapterStart {
        start: ChapterOpening,
    },
    /// Which page of its first spread the book starts on.
    SetFirstPage {
        page: FirstPage,
    },
    /// The book took the story's blank pages and pauses over (see [`Book::layout_taken`]).
    TakeLayout,
    /// How the book lays its photos on spreads (*Pairs*).
    SetPairing {
        pairing: Pairing,
    },
    /// How the book's leaves are held together (*Binding*).
    SetFastening {
        fastening: Fastening,
    },
    /// The book's cover, all of it; none: no cover.
    SetCover {
        #[serde(default)]
        cover: Option<Box<Cover>>,
    },
    /// Which captions the book shows (*Captions*).
    SetCaptionMode {
        mode: CaptionMode,
    },
    /// The book's *Text styles*, all of them.
    SetTextStyles {
        styles: Box<TextStyles>,
    },
    /// Which of the book's pages show their numbers.
    SetFolios {
        folios: Folios,
    },
    /// One text's own look, and whether it is hidden; one that changes nothing takes the
    /// text's entry away.
    SetTextOwn {
        own: Box<TextOwn>,
    },
    /// A page's number shown or hidden by hand; none: as the rules say again.
    SetFolioPage {
        page: u32,
        show: Option<bool>,
    },
    /// The layout of the book's photo pages that have none of their own.
    SetDefaultLayout {
        layout: PageDefault,
    },
    /// The layout of the page `page` of its own that holds no photo (its page number, see
    /// [`Book::pages`]); none: the book's default again.
    SetPageLayout {
        page: u32,
        #[serde(default)]
        layout: Option<PageLayout>,
    },
    /// The layout of the photo page `slot` leads, of its own (see [`Book::slots`]); none:
    /// the book's default again.
    SetSlotLayout {
        slot: SlotId,
        #[serde(default)]
        layout: Option<PageLayout>,
    },
    /// A wall of an exhibition's room, before the wall `before` (at the end for none).
    AddWall {
        wall: Wall,
        before: Option<WallId>,
    },
    RemoveWall {
        wall: WallId,
    },
    /// A wall put before another (at the end for none).
    MoveWall {
        wall: WallId,
        before: Option<WallId>,
    },
    /// A wall's name, size and arrangement; what it keeps pinned stays.
    SetWall {
        wall: WallId,
        name: String,
        width_mm: u32,
        height_mm: u32,
        arrange: Arrange,
    },
    /// How an exhibition is hung.
    SetHang {
        hang: Hang,
    },
    /// A frame the exhibition keeps (a copy of one of the library's, or its own).
    AddShowFrame {
        frame: ShowFrame,
    },
    /// One of the exhibition's frames changed (every print in it hangs anew).
    SetShowFrame {
        frame: ShowFrame,
    },
    /// One of the exhibition's frames gone: neither the show's nor any print's.
    RemoveShowFrame {
        frame: FrameTypeId,
    },
    /// How a print is framed, when not as the show frames it; none: as the show does.
    SetPrintFrame {
        slot: SlotId,
        print: Option<PrintFrame>,
    },
    /// Keeps `slots` on a wall, in this order, from now on (in place of what it kept: the
    /// offsets of slots it no longer keeps go). None may be kept by another wall.
    PinWall {
        wall: WallId,
        slots: Vec<SlotId>,
    },
    /// Lets a pinned wall go: it takes what the flow gives it again, nothing moved.
    UnpinWall {
        wall: WallId,
    },
    /// How far a print on a pinned wall was moved by hand; none: where the wall puts it.
    SetOffset {
        wall: WallId,
        slot: SlotId,
        offset: Option<[i32; 2]>,
    },
    /// An op a newer build wrote: applying it fails, and the edition opens read-only.
    #[serde(other)]
    Unknown,
}

impl EditionOp {
    /// Whether this build knows the op and everything in it.
    pub fn is_known(&self) -> bool {
        let spread_known = |s: &Spread| {
            s.template.iter().all(|t| *t != Template::Unknown)
                && s.frames.iter().all(|f| !matches!(f.content, Content::Unknown))
        };
        match self {
            EditionOp::Unknown
            | EditionOp::SetChapterPages { pages: ChapterPages::Unknown }
            | EditionOp::SetChapterStart { start: ChapterOpening::Unknown }
            | EditionOp::SetPairing { pairing: Pairing::Unknown }
            | EditionOp::SetFastening { fastening: Fastening::Unknown }
            | EditionOp::SetCaptionMode { mode: CaptionMode::Unknown }
            | EditionOp::SetDefaultLayout { layout: PageDefault::Unknown } => false,
            EditionOp::SetPageLayout { layout: Some(l), .. } | EditionOp::SetSlotLayout { layout: Some(l), .. } => {
                l.template != Template::Unknown
            }
            EditionOp::Insert { insert, .. } => insert.kind != InsertKind::Unknown,
            EditionOp::PinSpread { spread } | EditionOp::SetSpread { spread } => spread_known(spread),
            EditionOp::AddWall { wall: Wall { arrange, .. }, .. } | EditionOp::SetWall { arrange, .. } => {
                arrange.is_known()
            }
            EditionOp::SetHang { hang } => hang.is_known(),
            EditionOp::SetTextStyles { styles } => styles.is_known(),
            EditionOp::SetCover { cover: Some(cover) } => cover.is_known(),
            EditionOp::SetFolios { folios } => folios.is_known(),
            EditionOp::SetTextOwn { own } => own.of != crate::text::TextOf::Unknown && own.style.is_known(),
            EditionOp::AddShowFrame { frame } | EditionOp::SetShowFrame { frame } => frame.frame.is_known(),
            EditionOp::SetPrintFrame { print: Some(p), .. } => p.is_known(),
            _ => true,
        }
    }

    /// What it acts on (see `history::Document::target`). A pin comes along with the
    /// change that made it, so a drag that pinned its spread joins the drags after it.
    pub(crate) fn target(&self) -> String {
        match self {
            EditionOp::SetVersion { .. } => "version".to_owned(),
            EditionOp::SetFormat { .. } => "format".to_owned(),
            EditionOp::PinSpread { .. } => String::new(),
            EditionOp::SetSpread { spread } => spread.id.to_string(),
            EditionOp::SetFrame { frame, .. } | EditionOp::SetText { frame, .. } => frame.to_string(),
            EditionOp::SwapFrames { a, b, .. } => format!("{a}+{b}"),
            EditionOp::SetCrop { slot, .. } | EditionOp::SetCaption { slot, .. } | EditionOp::Choose { slot, .. } => {
                slot.to_string()
            }
            EditionOp::ResetSpread { spread } | EditionOp::Reviewed { spread } => spread.to_string(),
            EditionOp::SetChapterPages { .. } => "chapter pages".to_owned(),
            EditionOp::RemoveChapterPage { section } | EditionOp::RestoreChapterPage { section } => section.to_string(),
            EditionOp::LeaveOut { slots } | EditionOp::BringBack { slots } => {
                slots.iter().map(SlotId::to_string).collect::<Vec<_>>().join(",")
            }
            EditionOp::MoveLocal { slot, .. } | EditionOp::FollowOrder { slot } => slot.to_string(),
            EditionOp::Insert { insert, .. } => insert.id.to_string(),
            EditionOp::RemoveInsert { insert }
            | EditionOp::SetInsertText { insert, .. }
            | EditionOp::Reanchor { insert, .. } => insert.to_string(),
            EditionOp::SetChapterStart { .. } => "chapter start".to_owned(),
            EditionOp::SetFirstPage { .. } => "first page".to_owned(),
            EditionOp::TakeLayout => "layout taken".to_owned(),
            EditionOp::SetPairing { .. } => "pairing".to_owned(),
            EditionOp::SetFastening { .. } => "binding".to_owned(),
            EditionOp::SetCover { .. } => "cover".to_owned(),
            EditionOp::SetCaptionMode { .. } => "caption mode".to_owned(),
            EditionOp::SetTextStyles { .. } => "text styles".to_owned(),
            EditionOp::SetFolios { .. } => "page numbers".to_owned(),
            EditionOp::SetTextOwn { own } => format!("text {:?}", own.of),
            EditionOp::SetFolioPage { page, .. } => format!("page number {page}"),
            EditionOp::SetDefaultLayout { .. } => "default layout".to_owned(),
            EditionOp::SetPageLayout { page, .. } => format!("page {page}"),
            EditionOp::SetSlotLayout { slot, .. } => format!("page of {slot}"),
            EditionOp::AddWall { wall, .. } => wall.id.to_string(),
            EditionOp::RemoveWall { wall }
            | EditionOp::MoveWall { wall, .. }
            | EditionOp::SetWall { wall, .. }
            | EditionOp::UnpinWall { wall } => wall.to_string(),
            EditionOp::SetHang { .. } => "hang".to_owned(),
            EditionOp::SetOffset { slot, .. } | EditionOp::SetPrintFrame { slot, .. } => slot.to_string(),
            EditionOp::AddShowFrame { frame } | EditionOp::SetShowFrame { frame } => frame.frame.id.to_string(),
            EditionOp::RemoveShowFrame { frame } => frame.to_string(),
            EditionOp::PinWall { .. } => String::new(),
            EditionOp::Unknown => String::new(),
        }
    }
}

impl Document for Edition {
    type Op = EditionOp;

    fn apply_ops(&mut self, ops: &[EditionOp]) -> Result<(), Error> {
        ops.iter().try_for_each(|op| apply_one(self, op))
    }

    fn unreadable(&self) -> Option<String> {
        if self.schema > SCHEMA {
            return Some(format!("written by a newer C1 Studio (schema {}, this build reads {SCHEMA})", self.schema));
        }
        let book = match &self.layout {
            Layout::Book(book) => book,
            Layout::Walls(walls) => {
                return (!walls.is_known())
                    .then(|| "holds an arrangement, frame or setting only a newer C1 Studio knows".to_owned());
            }
            Layout::Unknown => return Some("is laid out in a way only a newer C1 Studio knows".to_owned()),
        };
        let unknown = book.rhythm.iter().flatten().any(|t| *t == Template::Unknown)
            || book.chapter_pages == ChapterPages::Unknown
            || book.chapter_start == Some(ChapterOpening::Unknown)
            || book.pairing == Some(Pairing::Unknown)
            || book.fastening == Some(Fastening::Unknown)
            || book.captions == CaptionMode::Unknown
            || !book.styles.is_known()
            || book.cover.as_ref().is_some_and(|c| !c.is_known())
            || book.texts.iter().any(|t| t.of == crate::text::TextOf::Unknown || !t.style.is_known())
            || book.folios.as_ref().is_some_and(|f| !f.is_known())
            || book.default_layout == Some(PageDefault::Unknown)
            || book.pages.values().chain(book.slots.values()).any(|l| l.template == Template::Unknown)
            || book.inserts.iter().any(|i| i.kind == InsertKind::Unknown)
            || book.spreads.iter().any(|s| !EditionOp::PinSpread { spread: s.clone() }.is_known());
        unknown.then(|| "holds a template, frame or setting only a newer C1 Studio knows".to_owned())
    }

    fn target(op: &EditionOp) -> String {
        op.target()
    }
}

/// Applies `ops` to `edition` as one change: if one fails, it is left as it was.
pub fn apply(edition: &mut Edition, ops: &[EditionOp]) -> Result<(), Error> {
    let mut next = edition.clone();
    next.apply_ops(ops)?;
    *edition = next;
    Ok(())
}

fn apply_one(edition: &mut Edition, op: &EditionOp) -> Result<(), Error> {
    match op {
        EditionOp::SetVersion { version } => {
            if version.0.is_nil() {
                return Err(Error::Invalid("an edition lays out a version"));
            }
            edition.version = *version;
            Ok(())
        }
        EditionOp::SetFormat { format } => {
            if let Some(why) = format.problem() {
                return Err(Error::Invalid(why));
            }
            let book = edition.book_mut()?;
            if book.format != *format {
                book.format = *format;
                for spread in &mut book.spreads {
                    spread.review = true;
                }
            }
            Ok(())
        }
        EditionOp::PinSpread { spread } => {
            let book = edition.book_mut()?;
            if book.spreads.iter().any(|s| s.id == spread.id) {
                return Err(Error::Taken(spread.id.to_string()));
            }
            check_spread(book, spread)?;
            book.spreads.push(spread.clone());
            Ok(())
        }
        EditionOp::SetSpread { spread } => {
            let book = edition.book_mut()?;
            let at = pinned(book, spread.id)?;
            check_spread(book, spread)?;
            book.spreads[at] = spread.clone();
            Ok(())
        }
        EditionOp::SetFrame { spread, frame, rect } => {
            if !rect.is_valid() {
                return Err(Error::Invalid("a frame's place must be on the spread"));
            }
            let book = edition.book_mut()?;
            let at = pinned(book, *spread)?;
            book.spreads[at].frame_mut(*frame)?.rect = *rect;
            Ok(())
        }
        EditionOp::SwapFrames { spread, a, b } => {
            if a == b {
                return Err(Error::Invalid("a frame cannot be swapped with itself"));
            }
            let book = edition.book_mut()?;
            let at = pinned(book, *spread)?;
            let spread = &mut book.spreads[at];
            let first = spread.frame_mut(*a)?.content.clone();
            let second = std::mem::replace(&mut spread.frame_mut(*b)?.content, first);
            spread.frame_mut(*a)?.content = second;
            Ok(())
        }
        EditionOp::SetText { spread, frame, text } => {
            let book = edition.book_mut()?;
            let at = pinned(book, *spread)?;
            let frame = book.spreads[at].frame_mut(*frame)?;
            match &mut frame.content {
                Content::Text { text: words, .. } => {
                    words.clone_from(text);
                    Ok(())
                }
                _ => Err(Error::Invalid("only a text frame takes words")),
            }
        }
        EditionOp::SetCrop { slot, key, crop } => {
            match crop {
                Some(crop) if !crop.is_valid() => return Err(Error::Invalid("not a crop a frame can have")),
                Some(crop) => {
                    if key.is_empty() {
                        return Err(Error::Invalid("a crop is of a photo"));
                    }
                    edition.crops.insert(*slot, PhotoCrop { key: key.clone(), crop: *crop });
                }
                None => {
                    edition.crops.remove(slot);
                }
            }
            Ok(())
        }
        EditionOp::SetCaption { slot, text } => {
            match text {
                Some(text) => edition.captions.insert(*slot, text.clone()),
                None => edition.captions.remove(slot),
            };
            Ok(())
        }
        EditionOp::Choose { slot, key } => {
            match key {
                Some(key) if key.is_empty() => return Err(Error::Invalid("a photo with no key")),
                Some(key) => edition.chosen.insert(*slot, key.clone()),
                None => edition.chosen.remove(slot),
            };
            Ok(())
        }
        EditionOp::ResetSpread { spread } => {
            let book = edition.book_mut()?;
            let at = pinned(book, *spread)?;
            book.spreads.remove(at);
            Ok(())
        }
        EditionOp::Reviewed { spread } => {
            let book = edition.book_mut()?;
            let at = pinned(book, *spread)?;
            book.spreads[at].review = false;
            Ok(())
        }
        EditionOp::SetChapterPages { pages } => {
            if *pages == ChapterPages::Unknown {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.chapter_pages = *pages;
            Ok(())
        }
        EditionOp::RemoveChapterPage { section } => {
            edition.book_mut()?.untitled.insert(*section);
            Ok(())
        }
        EditionOp::RestoreChapterPage { section } => {
            edition.book_mut()?.untitled.remove(section);
            Ok(())
        }
        EditionOp::LeaveOut { slots } => {
            edition.left_out.extend(slots.iter().copied());
            Ok(())
        }
        EditionOp::BringBack { slots } => {
            for slot in slots {
                edition.left_out.remove(slot);
            }
            Ok(())
        }
        EditionOp::MoveLocal { slot, anchor, place } => {
            if slot == anchor {
                return Err(Error::Invalid("a slot cannot be put next to itself"));
            }
            edition.moves.retain(|m| m.slot != *slot);
            edition.moves.push(LocalMove { slot: *slot, anchor: *anchor, place: *place });
            Ok(())
        }
        EditionOp::FollowOrder { slot } => {
            edition.moves.retain(|m| m.slot != *slot);
            Ok(())
        }
        EditionOp::Insert { insert, before } => {
            if insert.kind == InsertKind::Unknown {
                return Err(Error::Unknown);
            }
            if insert.id.0.is_nil() {
                return Err(Error::Invalid("a page of the book's own needs an id"));
            }
            if edition.as_walls().is_some() && insert.kind != InsertKind::Break {
                return Err(Error::Invalid("an exhibition takes breaks, not pages"));
            }
            let inserts = edition.inserts_mut()?;
            if inserts.iter().any(|i| i.id == insert.id) {
                return Err(Error::Taken(insert.id.to_string()));
            }
            let at = insert_at(inserts, *before)?;
            inserts.insert(at, insert.clone());
            Ok(())
        }
        EditionOp::RemoveInsert { insert } => {
            let inserts = edition.inserts_mut()?;
            let at = inserted(inserts, *insert)?;
            inserts.remove(at);
            Ok(())
        }
        EditionOp::SetInsertText { insert, text } => {
            let book = edition.book_mut()?;
            let at = inserted(&book.inserts, *insert)?;
            if book.inserts[at].kind != InsertKind::Text {
                return Err(Error::Invalid("only a text page takes words"));
            }
            book.inserts[at].text.clone_from(text);
            Ok(())
        }
        EditionOp::Reanchor { insert, anchor, place, before } => {
            if before == &Some(*insert) {
                return Err(Error::Invalid("a page cannot be put before itself"));
            }
            let inserts = edition.inserts_mut()?;
            let at = inserted(inserts, *insert)?;
            let mut moved = inserts.remove(at);
            moved.anchor = *anchor;
            moved.place = *place;
            let to = insert_at(inserts, *before)?;
            inserts.insert(to, moved);
            Ok(())
        }
        EditionOp::SetChapterStart { start } => {
            if *start == ChapterOpening::Unknown {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.chapter_start = Some(*start);
            Ok(())
        }
        EditionOp::SetFirstPage { page } => {
            edition.book_mut()?.first_page = Some(*page);
            Ok(())
        }
        EditionOp::TakeLayout => {
            edition.book_mut()?.layout_taken = true;
            Ok(())
        }
        EditionOp::SetFastening { fastening } => {
            if *fastening == Fastening::Unknown {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.fastening = Some(*fastening);
            Ok(())
        }
        EditionOp::SetCover { cover } => {
            if let Some(cover) = cover {
                cover.check()?;
            }
            edition.book_mut()?.cover = cover.clone();
            Ok(())
        }
        EditionOp::SetCaptionMode { mode } => {
            if *mode == CaptionMode::Unknown {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.captions = *mode;
            Ok(())
        }
        EditionOp::SetTextStyles { styles } => {
            if !styles.is_known() {
                return Err(Error::Unknown);
            }
            if !styles.is_valid() {
                return Err(Error::Invalid("a text style no book can be set in"));
            }
            edition.book_mut()?.styles = styles.clone();
            Ok(())
        }
        EditionOp::SetFolios { folios } => {
            if !folios.is_known() {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.folios = Some(folios.clone());
            Ok(())
        }
        EditionOp::SetTextOwn { own } => {
            if own.of == crate::text::TextOf::Unknown || !own.style.is_known() {
                return Err(Error::Unknown);
            }
            if !own.style.is_valid() {
                return Err(Error::Invalid("a text style no book can be set in"));
            }
            let texts = &mut edition.book_mut()?.texts;
            texts.retain(|t| t.of != own.of);
            if !own.is_empty() {
                texts.push((**own).clone());
            }
            Ok(())
        }
        EditionOp::SetFolioPage { page, show } => {
            let pages = &mut edition.book_mut()?.folio_pages;
            match show {
                Some(show) => pages.insert(*page, *show),
                None => pages.remove(page),
            };
            Ok(())
        }
        EditionOp::SetPairing { pairing } => {
            if *pairing == Pairing::Unknown {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.pairing = Some(*pairing);
            Ok(())
        }
        EditionOp::SetDefaultLayout { layout } => {
            if *layout == PageDefault::Unknown {
                return Err(Error::Unknown);
            }
            edition.book_mut()?.default_layout = Some(*layout);
            Ok(())
        }
        EditionOp::SetPageLayout { page, layout } => {
            if *page == 0 {
                return Err(Error::Invalid("pages are numbered from 1"));
            }
            let book = edition.book_mut()?;
            match layout {
                Some(l) if l.template == Template::Unknown => return Err(Error::Unknown),
                Some(l) => book.pages.insert(*page, l.clone()),
                None => book.pages.remove(page),
            };
            Ok(())
        }
        EditionOp::SetSlotLayout { slot, layout } => {
            let book = edition.book_mut()?;
            match layout {
                Some(l) if l.template == Template::Unknown => return Err(Error::Unknown),
                Some(l) => book.slots.insert(*slot, l.clone()),
                None => book.slots.remove(slot),
            };
            Ok(())
        }
        EditionOp::AddWall { .. }
        | EditionOp::RemoveWall { .. }
        | EditionOp::MoveWall { .. }
        | EditionOp::SetWall { .. }
        | EditionOp::SetHang { .. }
        | EditionOp::AddShowFrame { .. }
        | EditionOp::SetShowFrame { .. }
        | EditionOp::RemoveShowFrame { .. }
        | EditionOp::SetPrintFrame { .. }
        | EditionOp::PinWall { .. }
        | EditionOp::UnpinWall { .. }
        | EditionOp::SetOffset { .. } => walls::apply_op(edition.walls_mut()?, op),
        EditionOp::Unknown => Err(Error::Unknown),
    }
}

/// The index of the insert `id`.
fn inserted(inserts: &[Insert], id: InsertId) -> Result<usize, Error> {
    inserts.iter().position(|i| i.id == id).ok_or(Error::Invalid("no such page or break of its own"))
}

/// Where an insert put before `before` goes among the inserts (at their end for none).
fn insert_at(inserts: &[Insert], before: Option<InsertId>) -> Result<usize, Error> {
    match before {
        None => Ok(inserts.len()),
        Some(id) => inserted(inserts, id),
    }
}

/// The index of the pinned spread `id`.
fn pinned(book: &Book, id: SpreadId) -> Result<usize, Error> {
    book.spreads.iter().position(|s| s.id == id).ok_or(Error::Invalid("no such pinned spread"))
}

/// An error unless `spread` can be pinned in `book` (in place of the pinned spread of its
/// id, if there is one): known templates, frames with ids of their own in places on the
/// spread, and no slot held twice, by it or by it and another pinned spread.
fn check_spread(book: &Book, spread: &Spread) -> Result<(), Error> {
    if spread.id.0.is_nil() {
        return Err(Error::Invalid("a spread needs an id"));
    }
    if !(EditionOp::PinSpread { spread: spread.clone() }).is_known() {
        return Err(Error::Unknown);
    }
    let full = spread.template.contains(&Template::Spread);
    if full && spread.template != [Template::Spread; 2] {
        return Err(Error::Invalid("a template across the spread is on both of its pages"));
    }
    let mut frames = HashSet::new();
    for frame in &spread.frames {
        if frame.id.0.is_nil() || !frames.insert(frame.id) {
            return Err(Error::Invalid("each frame needs an id of its own"));
        }
        if !frame.rect.is_valid() {
            return Err(Error::Invalid("a frame's place must be on the spread"));
        }
    }
    let mut shown = HashSet::new();
    for frame in &spread.frames {
        if let Content::Slot { slot } = frame.content
            && !shown.insert(slot)
        {
            return Err(Error::Invalid("a slot is shown in one frame at most"));
        }
    }
    if has_repeats(&spread.slots) {
        return Err(Error::Invalid("a spread lists a slot once"));
    }
    if has_repeats(&spread.inserts) {
        return Err(Error::Invalid("a spread lists a page of the book's own once"));
    }
    let mine: HashSet<SlotId> = spread.held().into_iter().collect();
    for other in book.spreads.iter().filter(|s| s.id != spread.id) {
        if let Some(slot) = other.held().iter().find(|s| mine.contains(s)) {
            return Err(Error::Taken(format!("slot {slot} on another pinned spread")));
        }
        if let Some(insert) = other.inserts.iter().find(|i| spread.inserts.contains(i)) {
            return Err(Error::Taken(format!("page {insert} on another pinned spread")));
        }
    }
    Ok(())
}

fn has_repeats<T: Eq + std::hash::Hash + Copy>(ids: &[T]) -> bool {
    let mut seen = HashSet::new();
    ids.iter().any(|id| !seen.insert(*id))
}
