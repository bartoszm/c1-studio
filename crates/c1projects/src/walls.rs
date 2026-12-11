//! Walls: a version laid out for an exhibition, print by print, on the walls of a room.
//!
//! An edition of this kind keeps the room's walls (their sizes, how each arranges its
//! prints, and those the user pinned), how the show is hung (its centre line, the room kept
//! clear, its default frame), the frames it uses (copies, see [`crate::frames`]), a print's
//! frame where it is not the show's, and breaks of its own (a new
//! wall after a slot, an [`Insert`] of kind [`InsertKind::Break`]). Everything else is laid
//! out from the story each time ([`layout`]): its photos flow across the walls in order, a
//! wall taking what its arrangement fits and the next wall going on, so a change to the
//! story reaches the walls at once, as it reaches a book's pages.
//!
//! A pinned wall keeps the prints it held, in their order, and prints moved on it by hand
//! keep their offsets from the places its arrangement gives them. It is a barrier to the
//! flow: the prints that come before it in the order hang on the walls before it, or not
//! at all (and are listed). Nothing is ever lost: a print with no room is listed with why.
//!
//! Sizes are in millimetres: whole ones in the document, any in the layout. A print's
//! size is the size of its frame's glass (a "50×70 frame"); the frame's face goes around
//! it, and the mat's opening is cut to the photo's shape inside it (or the photo is cropped
//! to the frame's, when the frame fills).

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::edition::{Edition, EditionOp, Insert, InsertId, InsertKind, Place};
use crate::flow::{self, Step, Unit, Why};
use crate::frames::{Fit, FrameSize, FrameType, FrameTypeId, Framing, PrintFrame, ShowFrame};
use crate::overlay::{self, Change};
use crate::{Doc, Error, PlaceholderKind, SlotId, SlotKind, VersionId};

id!(
    /// A wall of an exhibition's room.
    WallId
);

/// An exhibition: how it is hung, the walls of its room in order, its own breaks, the
/// frames it uses, and how prints are framed that are not framed as the show frames them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "WallsRead")]
pub struct Walls {
    pub hang: Hang,
    pub walls: Vec<Wall>,
    /// Breaks of the exhibition's own: the print after one starts a new wall.
    pub inserts: Vec<Insert>,
    /// The frames the show uses: its own copies (the default, [`Hang::frame`], among them).
    pub frames: Vec<ShowFrame>,
    /// A print's frame or fit, where it is not the show's ([`Hang::frame`], as it fits).
    pub prints: BTreeMap<SlotId, PrintFrame>,
}

impl Default for Walls {
    fn default() -> Self {
        let frame = default_frame();
        Walls {
            hang: Hang { frame: frame.id, ..Hang::default() },
            walls: Vec::new(),
            inserts: Vec::new(),
            frames: vec![ShowFrame { frame, from: None }],
            prints: BTreeMap::new(),
        }
    }
}

/// The frame a new exhibition hangs its prints in: 50×70, turned with the photo, a 5 cm mat.
fn default_frame() -> FrameType {
    FrameType::legacy(PrintSize::default(), 50, 20)
}

/// An exhibition as any build wrote it: one of an earlier build had one frame size for the
/// show with its mat and face in the hang, and prints' own sizes ([`PrintSize`]); those
/// read as frames of the show's ([`FrameType::legacy`]).
#[derive(Default, Deserialize)]
#[serde(default)]
struct WallsRead {
    hang: Hang,
    walls: Vec<Wall>,
    inserts: Vec<Insert>,
    frames: Vec<ShowFrame>,
    prints: BTreeMap<SlotId, PrintFrame>,
    sizes: BTreeMap<SlotId, PrintSize>,
}

impl From<WallsRead> for Walls {
    fn from(r: WallsRead) -> Self {
        let mut walls = Walls { hang: r.hang, walls: r.walls, inserts: r.inserts, frames: r.frames, prints: r.prints };
        let (mat, face) = walls.hang.legacy.map_or((50, 20), |(_, m, f)| (m, f));
        walls.take_legacy_hang();
        for (slot, size) in r.sizes {
            let frame = walls.keep_frame(FrameType::legacy(size, mat, face));
            walls.prints.entry(slot).or_default().frame = Some(frame);
        }
        if walls.frames.is_empty() {
            walls.frames.push(ShowFrame { frame: default_frame(), from: None });
        }
        if walls.frame(walls.hang.frame).is_none() {
            walls.hang.frame = walls.frames[0].frame.id;
        }
        walls
    }
}

impl Walls {
    /// The show's frame `id`.
    pub fn frame(&self, id: FrameTypeId) -> Option<&FrameType> {
        self.frames.iter().find(|f| f.frame.id == id).map(|f| &f.frame)
    }

    /// Keeps `frame` among the show's frames (unless one with its id is there): its id.
    fn keep_frame(&mut self, frame: FrameType) -> FrameTypeId {
        let id = frame.id;
        if self.frame(id).is_none() {
            self.frames.push(ShowFrame { frame, from: None });
        }
        id
    }

    /// A hang of an earlier build (its frame a size, with a mat and face): the frame it
    /// names kept among the show's, and the default.
    fn take_legacy_hang(&mut self) {
        // A size only a newer build knows stays in the hang: the show opens read-only.
        if let Some((size, mat, face)) = self.hang.legacy.filter(|(size, ..)| *size != PrintSize::Unknown) {
            self.hang.legacy = None;
            self.hang.frame = self.keep_frame(FrameType::legacy(size, mat, face));
        }
    }

    /// The frame print `slot` hangs in, and its fit in place of the frame's (if any).
    pub fn framing_of(&self, slot: SlotId) -> FrameType {
        let own = self.prints.get(&slot).copied().unwrap_or_default();
        own.apply(self.frame_of(slot))
    }

    /// The show's frame print `slot` hangs in (its own size, mat, face or fit aside).
    pub fn frame_of(&self, slot: SlotId) -> &FrameType {
        let own = self.prints.get(&slot).copied().unwrap_or_default();
        own.frame
            .and_then(|id| self.frame(id))
            .or_else(|| self.frame(self.hang.frame))
            .or_else(|| self.frames.first().map(|f| &f.frame))
            .expect("an exhibition keeps a frame at least")
    }

    /// The wall `id`.
    pub fn wall(&self, id: WallId) -> Option<&Wall> {
        self.walls.iter().find(|w| w.id == id)
    }

    fn at(&self, id: WallId) -> Result<usize, Error> {
        self.walls.iter().position(|w| w.id == id).ok_or(Error::Invalid("no such wall"))
    }

    /// Where a wall put before `before` goes among the walls (at their end for none).
    fn before(&self, before: Option<WallId>) -> Result<usize, Error> {
        match before {
            None => Ok(self.walls.len()),
            Some(id) => self.at(id),
        }
    }

    /// Whether this build knows everything in it.
    pub fn is_known(&self) -> bool {
        self.hang.is_known()
            && self.walls.iter().all(|w| w.arrange.is_known())
            && self.frames.iter().all(|f| f.frame.is_known())
            && self.prints.values().all(PrintFrame::is_known)
            && self.inserts.iter().all(|i| i.kind == InsertKind::Break)
    }
}

/// How an exhibition is hung: where, what is kept clear, and the frame prints take.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "HangRead")]
pub struct Hang {
    /// The height of the centre line from the floor: the centre of what a wall shows.
    pub centre_mm: u32,
    /// The show's frame a print takes unless it has one of its own.
    pub frame: FrameTypeId,
    /// Room kept clear at each end of a wall.
    pub side_mm: u32,
    /// Room kept clear under the ceiling.
    pub top_mm: u32,
    /// Room kept clear above the floor.
    pub floor_mm: u32,
    /// Whether a chapter starts on a new wall.
    pub chapter_start: WallStart,
    /// A hang an earlier build wrote: its frame's size, mat and face (see [`Walls`]); none
    /// once the show has taken it.
    #[serde(skip)]
    pub legacy: Option<(PrintSize, u32, u32)>,
}

/// A hang as any build wrote it: an earlier one gave its frame as a size, and the mat and
/// the face apart.
#[derive(Deserialize)]
#[serde(default)]
struct HangRead {
    centre_mm: u32,
    frame: Option<FrameRead>,
    mat_mm: Option<u32>,
    face_mm: Option<u32>,
    side_mm: u32,
    top_mm: u32,
    floor_mm: u32,
    chapter_start: WallStart,
}

/// A hang's frame: the show's frame, or (an earlier build) a size.
#[derive(Deserialize)]
#[serde(untagged)]
enum FrameRead {
    Id(FrameTypeId),
    Size(PrintSize),
}

impl Default for HangRead {
    fn default() -> Self {
        let h = Hang::default();
        HangRead {
            centre_mm: h.centre_mm,
            frame: None,
            mat_mm: None,
            face_mm: None,
            side_mm: h.side_mm,
            top_mm: h.top_mm,
            floor_mm: h.floor_mm,
            chapter_start: h.chapter_start,
        }
    }
}

impl From<HangRead> for Hang {
    fn from(r: HangRead) -> Self {
        let (mat, face) = (r.mat_mm.unwrap_or(50), r.face_mm.unwrap_or(20));
        let (frame, legacy) = match r.frame {
            Some(FrameRead::Id(id)) => (id, None),
            Some(FrameRead::Size(size)) => (FrameType::legacy(size, mat, face).id, Some((size, mat, face))),
            _ if r.mat_mm.is_some() || r.face_mm.is_some() => {
                (FrameType::legacy(PrintSize::default(), mat, face).id, Some((PrintSize::default(), mat, face)))
            }
            _ => (default_frame().id, None),
        };
        Hang {
            centre_mm: r.centre_mm,
            frame,
            side_mm: r.side_mm,
            top_mm: r.top_mm,
            floor_mm: r.floor_mm,
            chapter_start: r.chapter_start,
            legacy,
        }
    }
}

impl Default for Hang {
    fn default() -> Self {
        Self {
            centre_mm: 1450,
            frame: default_frame().id,
            side_mm: 300,
            top_mm: 200,
            floor_mm: 600,
            chapter_start: WallStart::NewWall,
            legacy: None,
        }
    }
}

impl Hang {
    fn is_known(&self) -> bool {
        self.chapter_start != WallStart::Unknown && !matches!(self.legacy, Some((PrintSize::Unknown, ..)))
    }

    fn problem(&self) -> Option<&'static str> {
        if self.chapter_start == WallStart::Unknown {
            return Some("a way to start chapters only a newer C1 Studio knows");
        }
        if !(300..=3000).contains(&self.centre_mm) {
            return Some("the centre line is between 30 cm and 3 m from the floor");
        }
        if let Some((size, ..)) = self.legacy {
            return size.problem();
        }
        None
    }
}

/// Whether a chapter starts on a new wall, or hangs on from where the one before ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WallStart {
    #[default]
    NewWall,
    Continue,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// The size of a print's frame, its glass (the face goes around it), as an earlier build
/// gave it: read into a frame of the show's ([`FrameType::legacy`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PrintSize {
    /// A frame as frames are sold (50×70): it hangs the way the photo is, upright or wide.
    Standard { w_mm: u32, h_mm: u32 },
    /// A frame made to measure: as given, width by height.
    Custom { w_mm: u32, h_mm: u32 },
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

impl Default for PrintSize {
    fn default() -> Self {
        PrintSize::Standard { w_mm: 500, h_mm: 700 }
    }
}

impl PrintSize {
    fn problem(&self) -> Option<&'static str> {
        match self {
            PrintSize::Standard { w_mm, h_mm } | PrintSize::Custom { w_mm, h_mm } => {
                let ok = |v: &u32| (50..=5000).contains(v);
                (!ok(w_mm) || !ok(h_mm)).then_some("a frame is from 5 cm to 5 m a side")
            }
            PrintSize::Unknown => Some("a frame only a newer C1 Studio knows"),
        }
    }

    /// Its glass, width by height, for a photo `aspect` wide to high.
    pub fn glass(&self, aspect: f64) -> (f64, f64) {
        match *self {
            PrintSize::Standard { w_mm, h_mm } => {
                let (small, large) = (w_mm.min(h_mm) as f64, w_mm.max(h_mm) as f64);
                if aspect > 1.0 {
                    (large, small)
                } else if aspect < 1.0 {
                    (small, large)
                } else {
                    (w_mm as f64, h_mm as f64)
                }
            }
            PrintSize::Custom { w_mm, h_mm } => (w_mm as f64, h_mm as f64),
            PrintSize::Unknown => (0.0, 0.0),
        }
    }
}

/// A wall of the room.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wall {
    pub id: WallId,
    pub name: String,
    pub width_mm: u32,
    pub height_mm: u32,
    pub arrange: Arrange,
    /// The prints it keeps, when the user pinned it (by moving or swapping one there).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pin: Option<WallPin>,
}

impl Default for Wall {
    fn default() -> Self {
        Self {
            id: WallId::default(),
            name: String::new(),
            width_mm: 5000,
            height_mm: 3000,
            arrange: Arrange::default(),
            pin: None,
        }
    }
}

impl Wall {
    fn problem(&self) -> Option<&'static str> {
        if !(500..=50_000).contains(&self.width_mm) || !(1000..=10_000).contains(&self.height_mm) {
            return Some("a wall is from 50 cm to 50 m wide and from 1 m to 10 m high");
        }
        if !self.arrange.is_known() {
            return Some("an arrangement only a newer C1 Studio knows");
        }
        match self.arrange.kind {
            ArrangeKind::Rows { n } if !(1..=10).contains(&n) => Some("a wall has from 1 to 10 rows"),
            ArrangeKind::Grid { cols } | ArrangeKind::Even { cols } if !(1..=20).contains(&cols) => {
                Some("a wall has from 1 to 20 prints across")
            }
            _ if self.arrange.gap_mm > 2000 => Some("prints are at most 2 m apart"),
            _ => None,
        }
    }
}

/// The prints a pinned wall keeps, in order, and how far each was moved by hand from the
/// place the wall's arrangement gives it (x right, y down).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallPin {
    pub slots: Vec<SlotId>,
    pub offsets: BTreeMap<SlotId, [i32; 2]>,
}

/// How a wall arranges its prints: as `kind` says, `gap_mm` apart, lined up in a row by
/// their centres, tops or bottoms. The whole is centred on the centre line, and across.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Arrange {
    pub kind: ArrangeKind,
    pub align: Align,
    pub gap_mm: u32,
}

impl Default for Arrange {
    fn default() -> Self {
        Self { kind: ArrangeKind::Row, align: Align::Centre, gap_mm: 80 }
    }
}

impl Arrange {
    fn is_known(&self) -> bool {
        self.kind != ArrangeKind::Unknown && self.align != Align::Unknown
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ArrangeKind {
    /// One row.
    #[default]
    Row,
    /// `n` rows, in order, as near the same width as the prints allow.
    Rows { n: u32 },
    /// Rows of `cols` prints, each in a cell the size of the largest: the columns line up,
    /// and a smaller print has more room around it.
    Grid { cols: u32 },
    /// Rows of `cols` prints, each exactly the gap from the next whatever their sizes: the
    /// gaps are even, the columns do not line up.
    Even { cols: u32 },
    /// One row whose prints mirror around the middle: each pair as far out as the other.
    Symmetric,
    /// A kind a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    #[default]
    Centre,
    Top,
    Bottom,
    /// A way a newer build wrote: the edition opens read-only.
    #[serde(other)]
    Unknown,
}

/// The walls a new exhibition starts with.
pub fn first_walls() -> Walls {
    let wall = |n: u32| Wall { id: WallId::new(), name: format!("Wall {n}"), ..Wall::default() };
    // Its frame 50×70 at its outer edge, as a library frame (an earlier build's shows keep
    // theirs, the glass's).
    let frame = FrameType { id: FrameTypeId::new(), outer: true, ..default_frame() };
    Walls {
        hang: Hang { frame: frame.id, ..Hang::default() },
        walls: vec![wall(1), wall(2)],
        frames: vec![ShowFrame { frame, from: None }],
        ..Walls::default()
    }
}

// ---------------------------------------------------------------------------------------
// Layout

/// A place on a wall, in millimetres from its top left corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct MmRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl MmRect {
    fn moved(self, by: [i32; 2]) -> Self {
        MmRect { x: self.x + by[0] as f64, y: self.y + by[1] as f64, ..self }
    }
}

/// A print as a wall hangs it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidPrint {
    pub slot: SlotId,
    /// The photo it shows; none for a photo still wanted.
    pub key: Option<String>,
    /// Its number in the show, counted wall by wall.
    pub number: u32,
    /// Where the wall's arrangement puts its frame (the face's outer edge).
    pub base: MmRect,
    /// How far it was moved by hand from there.
    pub offset: [i32; 2],
    /// Its frame, where it hangs.
    pub frame: MmRect,
    /// The mat's opening: the photo, where it hangs.
    pub opening: MmRect,
    /// Its frame's glass, width by height, as it hangs.
    pub glass: [f64; 2],
    /// The show's frame it hangs in.
    pub frame_id: FrameTypeId,
    /// Whether that frame is its own (not the show's default).
    pub own_frame: bool,
    /// Its own fit or fill, in place of its frame's.
    pub own_fit: Option<Fit>,
    /// What of its frame is its own: "size", "mat", "face", "fit".
    pub own: Vec<&'static str>,
    /// The photo fitted in a frame of another shape: the mat (or the paper) wider on a side.
    pub fitted: bool,
    /// How much of the photo is cut away to fill a frame of another shape (0 to 1).
    pub crop: f64,
    /// Whether its photo's shape is known (else it is taken as 3:2).
    pub shape_known: bool,
    /// Whether it reaches past the room kept clear on the wall.
    pub off_wall: bool,
    /// Whether the mat leaves no room for the photo.
    pub too_small: bool,
}

/// A wall as it hangs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct LaidWall {
    pub id: WallId,
    pub name: String,
    pub width_mm: u32,
    pub height_mm: u32,
    pub arrange: Arrange,
    pub pinned: bool,
    /// Why a pinned wall wants looking at.
    pub review: Vec<Why>,
    pub prints: Vec<LaidPrint>,
    /// How much wider and higher its prints are than the room the wall keeps for them
    /// (none or less than nothing: they fit).
    pub over_w: f64,
    pub over_h: f64,
}

/// Why a print hangs on no wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoWall {
    /// The walls after the last that took a print are full, or there are none.
    NoRoom,
    /// It comes before a pinned wall in the order, and the walls before that are full.
    BeforePinned,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Unplaced {
    pub slot: SlotId,
    pub key: Option<String>,
    pub why: NoWall,
}

/// An exhibition laid out.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct WallsLayout {
    pub hang: Hang,
    pub walls: Vec<LaidWall>,
    pub unplaced: Vec<Unplaced>,
}

/// A print the story gives, in the edition's order.
#[derive(Clone, Debug)]
struct Item {
    slot: SlotId,
    key: Option<String>,
    /// A new wall before it: a break, a pause, or a chapter that starts one.
    breaks: bool,
}

/// The keys of the photos `edition` hangs from the story of `doc`: what [`layout`] wants
/// the shapes of.
pub fn keys(edition: &Edition, doc: &Doc) -> Vec<String> {
    items(edition, doc).into_iter().filter_map(|i| i.key).collect()
}

/// The prints of the story in `edition`'s order (those it leaves out left out), each
/// marked where a new wall starts before it.
fn items(edition: &Edition, doc: &Doc) -> Vec<Item> {
    let Some(walls) = edition.as_walls() else { return Vec::new() };
    let order = overlay::effective(edition, doc);
    let at: HashMap<SlotId, usize> = order.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
    // A break before the slot at an index of the order, or after it.
    let mut before: HashSet<usize> = HashSet::new();
    let mut after: HashSet<usize> = HashSet::new();
    for insert in walls.inserts.iter().filter(|i| i.kind == InsertKind::Break) {
        if let Some(&i) = at.get(&insert.anchor) {
            match insert.place {
                Place::Before => before.insert(i),
                Place::After => after.insert(i),
            };
        }
    }
    let new_chapters = walls.hang.chapter_start == WallStart::NewWall;
    let mut out: Vec<Item> = Vec::new();
    let mut pending = false;
    let mut section = None;
    for (i, (id, s)) in order.iter().enumerate() {
        pending |= before.contains(&i);
        let Some(slot) = doc.sequence.slot(*id) else { continue };
        let left = edition.left_out.contains(id);
        let key = match &slot.kind {
            SlotKind::Photo { .. } if !left => Some(crate::book::shown_key(edition, slot)),
            SlotKind::Placeholder { kind: PlaceholderKind::Wanted, .. } if !left => Some(None),
            SlotKind::Placeholder { kind: PlaceholderKind::Pause, .. } if !left => {
                pending = true;
                None
            }
            _ => None,
        };
        if let Some(key) = key {
            let chapter = new_chapters && section.is_some_and(|was| was != *s);
            out.push(Item { slot: *id, key, breaks: !out.is_empty() && (pending || chapter) });
            pending = false;
            section = Some(*s);
        }
        pending |= after.contains(&i);
    }
    out
}

/// A print's frame and photo, before the wall places it.
#[derive(Clone, Copy, Debug)]
struct Shape {
    /// Its frame, face included.
    w: f64,
    h: f64,
    framing: Framing,
    frame: FrameTypeId,
    known: bool,
}

/// Print `slot`'s frame round its photo (`shape`, as shown; unknown: taken as 3:2).
fn shape_of(walls: &Walls, slot: SlotId, shape: Option<(u32, u32)>) -> Shape {
    let (aspect, known) = match shape {
        Some((w, h)) if w > 0 && h > 0 => (w as f64 / h as f64, true),
        _ => (1.5, false),
    };
    let frame = walls.framing_of(slot);
    let framing = frame.framing(aspect, None);
    let (w, h) = framing.outer();
    Shape { w, h, framing, frame: frame.id, known }
}

/// Where `shapes` go on `wall`, in order: each frame's place, and how much wider and higher
/// they are than the room the wall keeps clear.
fn arrange(hang: &Hang, wall: &Wall, shapes: &[Shape]) -> (Vec<MmRect>, f64, f64) {
    let (ww, wh) = (wall.width_mm as f64, wall.height_mm as f64);
    let room_w = ww - 2.0 * hang.side_mm as f64;
    let room_h = wh - hang.top_mm as f64 - hang.floor_mm as f64;
    if shapes.is_empty() {
        return (Vec::new(), -room_w, -room_h);
    }
    let a = wall.arrange;
    let gap = a.gap_mm as f64;
    let widths: Vec<f64> = shapes.iter().map(|s| s.w).collect();
    let (cell_w, cell_h) = shapes.iter().fold((0.0f64, 0.0f64), |(w, h), s| (w.max(s.w), h.max(s.h)));
    // The rows, as ranges of the shapes, and each shape's cell width.
    let (rows, cells): (Vec<std::ops::Range<usize>>, Vec<f64>) = match a.kind {
        ArrangeKind::Rows { n } => (balanced(&widths, n.max(1) as usize, gap), widths.clone()),
        ArrangeKind::Grid { cols } => {
            let c = cols.max(1) as usize;
            ((0..shapes.len()).step_by(c).map(|s| s..(s + c).min(shapes.len())).collect(), vec![cell_w; shapes.len()])
        }
        // As a grid's rows, each print in a cell of its own width.
        ArrangeKind::Even { cols } => {
            let c = cols.max(1) as usize;
            ((0..shapes.len()).step_by(c).map(|s| s..(s + c).min(shapes.len())).collect(), widths.clone())
        }
        ArrangeKind::Symmetric => {
            let n = widths.len();
            (std::iter::once(0..n).collect(), (0..n).map(|i| widths[i].max(widths[n - 1 - i])).collect())
        }
        ArrangeKind::Row | ArrangeKind::Unknown => (std::iter::once(0..shapes.len()).collect(), widths.clone()),
    };
    let grid = matches!(a.kind, ArrangeKind::Grid { .. });
    let heights: Vec<f64> = rows
        .iter()
        .map(|r| if grid { cell_h } else { shapes[r.clone()].iter().map(|s| s.h).fold(0.0, f64::max) })
        .collect();
    let block_h = heights.iter().sum::<f64>() + gap * (rows.len() as f64 - 1.0);
    // Centred on the centre line, as far as the room the wall keeps clear allows: a block
    // that would reach down to the floor or up to the ceiling moves only as far as it must
    // (one taller than the room starts under the ceiling).
    let (lowest, highest) = (hang.top_mm as f64, wh - hang.floor_mm as f64 - block_h);
    let centred = wh - hang.centre_mm as f64 - block_h / 2.0;
    let mut top = if highest >= lowest { centred.clamp(lowest, highest) } else { lowest };
    let mut out = vec![MmRect::default(); shapes.len()];
    let mut block_w: f64 = 0.0;
    for (r, range) in rows.iter().enumerate() {
        // A grid's short last row keeps to its columns, from the left.
        let across = if grid { rows[0].len() } else { range.len() };
        let row_w = if grid {
            cell_w * across as f64 + gap * (across as f64 - 1.0)
        } else {
            cells[range.clone()].iter().sum::<f64>() + gap * (range.len() as f64 - 1.0)
        };
        block_w = block_w.max(row_w);
        let mut x = (ww - row_w) / 2.0;
        for i in range.clone() {
            let s = shapes[i];
            let y = match a.align {
                Align::Top => top,
                Align::Bottom => top + heights[r] - s.h,
                Align::Centre | Align::Unknown => top + (heights[r] - s.h) / 2.0,
            };
            out[i] = MmRect { x: x + (cells[i] - s.w) / 2.0, y, w: s.w, h: s.h };
            x += cells[i] + gap;
        }
        top += heights[r] + gap;
    }
    (out, block_w - room_w, block_h - room_h)
}

/// `widths` split into at most `n` rows, in order, so the widest is as narrow as it can be
/// (each row its widths and the gaps between them).
fn balanced(widths: &[f64], n: usize, gap: f64) -> Vec<std::ops::Range<usize>> {
    let m = widths.len();
    let n = n.min(m).max(1);
    let mut pre = vec![0.0; m + 1];
    for i in 0..m {
        pre[i + 1] = pre[i] + widths[i];
    }
    let width = |a: usize, b: usize| pre[b] - pre[a] + gap * (b - a - 1) as f64;
    // best[k][i]: the narrowest widest row the first i widths make in k rows.
    let mut best = vec![vec![f64::INFINITY; m + 1]; n + 1];
    let mut cut = vec![vec![0usize; m + 1]; n + 1];
    best[0][0] = 0.0;
    for k in 1..=n {
        for i in k..=m {
            for j in (k - 1)..i {
                let v = best[k - 1][j].max(width(j, i));
                // Ties go to the later cut: the earlier rows the fuller.
                if v <= best[k][i] {
                    best[k][i] = v;
                    cut[k][i] = j;
                }
            }
        }
    }
    let mut rows = Vec::with_capacity(n);
    let mut i = m;
    for k in (1..=n).rev() {
        let j = cut[k][i];
        rows.push(j..i);
        i = j;
    }
    rows.reverse();
    rows.retain(|r| !r.is_empty());
    rows
}

/// Whether `shapes` fit on `wall`, arranged as it arranges them.
fn fits(hang: &Hang, wall: &Wall, shapes: &[Shape]) -> bool {
    let (_, over_w, over_h) = arrange(hang, wall, shapes);
    over_w <= 0.0 && over_h <= 0.0
}

/// `edition`'s walls laid out from the story of `doc`, the photos `shapes` (width by
/// height, as shown) giving the prints' shapes. An edition of another kind lays out as
/// none.
pub fn layout(edition: &Edition, doc: &Doc, shapes: &HashMap<String, (u32, u32)>) -> WallsLayout {
    let Some(walls) = edition.as_walls() else { return WallsLayout::default() };
    let hang = walls.hang;
    let items = items(edition, doc);
    let shape = |item: &Item| shape_of(walls, item.slot, item.key.as_ref().and_then(|k| shapes.get(k).copied()));
    let ids: Vec<SlotId> = items.iter().map(|i| i.slot).collect();
    let index: HashMap<SlotId, usize> = ids.iter().enumerate().map(|(i, s)| (*s, i)).collect();
    let pinned: Vec<usize> = (0..walls.walls.len()).filter(|&w| walls.walls[w].pin.is_some()).collect();
    let units: Vec<Unit> = pinned
        .iter()
        .map(|&w| Unit {
            slots: walls.walls[w].pin.as_ref().expect("pinned").slots.clone(),
            after: None,
            review: false,
        })
        .collect();
    // What each wall holds, by index into `items`; and why a pinned one wants looking at.
    let mut held: Vec<Vec<usize>> = vec![Vec::new(); walls.walls.len()];
    let mut review: Vec<Vec<Why>> = vec![Vec::new(); walls.walls.len()];
    // A pinned wall the flow has not come to yet stops it: the walls after it wait.
    let live = |w: usize| walls.walls[w].pin.as_ref().is_some_and(|p| p.slots.iter().any(|s| index.contains_key(s)));
    let mut reached: Vec<bool> = (0..walls.walls.len()).map(|w| walls.walls[w].pin.is_some() && !live(w)).collect();
    let mut unplaced: Vec<(usize, NoWall)> = Vec::new();
    let mut cur = 0usize;
    // The next unpinned wall at or after `from`: Ok, or the pinned wall in the way.
    let next_free = |from: usize, reached: &[bool]| -> Result<usize, NoWall> {
        let mut w = from;
        while w < walls.walls.len() {
            if walls.walls[w].pin.is_none() {
                return Ok(w);
            }
            if !reached[w] {
                return Err(NoWall::BeforePinned);
            }
            w += 1;
        }
        Err(NoWall::NoRoom)
    };
    let mut shaped: Vec<Shape> = Vec::new();
    for step in flow::interleave(&ids, &units) {
        match step {
            Step::Pinned(u, why) => {
                let w = pinned[u];
                let pin = walls.walls[w].pin.as_ref().expect("pinned");
                held[w] = pin.slots.iter().filter_map(|s| index.get(s).copied()).collect();
                review[w] = why;
                if !reached[w] {
                    reached[w] = true;
                    if cur <= w {
                        cur = w + 1;
                        shaped.clear();
                    }
                }
            }
            Step::Free(i) => {
                let s = shape(&items[i]);
                let mut target = next_free(cur, &reached);
                if let Ok(w) = target
                    && w != cur
                {
                    cur = w;
                    shaped.clear();
                }
                if let Ok(w) = target
                    && !held[w].is_empty()
                {
                    shaped.push(s);
                    let full = items[i].breaks || !fits(&hang, &walls.walls[w], &shaped);
                    shaped.pop();
                    if full {
                        target = next_free(w + 1, &reached);
                        if let Ok(next) = target {
                            cur = next;
                            shaped.clear();
                        } else {
                            // Nothing after it takes prints: the flow waits here (a pinned
                            // wall to come) or ends.
                            cur = w + 1;
                        }
                    }
                }
                match target {
                    Ok(w) => {
                        held[w].push(i);
                        shaped.push(s);
                    }
                    Err(why) => unplaced.push((i, why)),
                }
            }
        }
    }
    let mut number = 0u32;
    let laid_walls = walls
        .walls
        .iter()
        .enumerate()
        .map(|(w, wall)| {
            let these: Vec<Shape> = held[w].iter().map(|&i| shape(&items[i])).collect();
            let (places, over_w, over_h) = arrange(&hang, wall, &these);
            let (ww, wh) = (wall.width_mm as f64, wall.height_mm as f64);
            let prints = held[w]
                .iter()
                .zip(these.iter().zip(places))
                .map(|(&i, (s, base))| {
                    number += 1;
                    let item = &items[i];
                    let offset = wall.pin.as_ref().and_then(|p| p.offsets.get(&item.slot)).copied().unwrap_or([0, 0]);
                    let frame = base.moved(offset);
                    let f = s.framing;
                    let opening = MmRect {
                        x: frame.x + f.face + (f.glass.0 - f.opening.0) / 2.0,
                        y: frame.y + f.face + (f.glass.1 - f.opening.1) / 2.0,
                        w: f.opening.0,
                        h: f.opening.1,
                    };
                    let own = walls.prints.get(&item.slot).copied().unwrap_or_default();
                    let clear = |r: &MmRect| {
                        r.x >= hang.side_mm as f64 - 0.5
                            && r.x + r.w <= ww - hang.side_mm as f64 + 0.5
                            && r.y >= hang.top_mm as f64 - 0.5
                            && r.y + r.h <= wh - hang.floor_mm as f64 + 0.5
                    };
                    LaidPrint {
                        slot: item.slot,
                        key: item.key.clone(),
                        number,
                        base,
                        offset,
                        frame,
                        opening,
                        glass: [f.glass.0, f.glass.1],
                        frame_id: s.frame,
                        own_frame: own.frame.is_some_and(|id| id != hang.frame && walls.frame(id).is_some()),
                        own_fit: own.fit,
                        own: own.own(),
                        fitted: f.fitted,
                        crop: f.crop,
                        shape_known: s.known,
                        off_wall: !clear(&frame),
                        too_small: f.too_small,
                    }
                })
                .collect();
            LaidWall {
                id: wall.id,
                name: wall.name.clone(),
                width_mm: wall.width_mm,
                height_mm: wall.height_mm,
                arrange: wall.arrange,
                pinned: wall.pin.is_some(),
                review: std::mem::take(&mut review[w]),
                prints,
                over_w,
                over_h,
            }
        })
        .collect();
    let unplaced =
        unplaced.into_iter().map(|(i, why)| Unplaced { slot: items[i].slot, key: items[i].key.clone(), why }).collect();
    WallsLayout { hang, walls: laid_walls, unplaced }
}

// ---------------------------------------------------------------------------------------
// Actions

/// A change the window makes to an exhibition, as the user made it; [`plan`] turns it into
/// ops. Those it shares with a book have the same shape as a book's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Action {
    /// Another version of the project laid out.
    SetVersion {
        version: VersionId,
    },
    /// The alternate a slot shows here (none: the version's again).
    Choose {
        slot: SlotId,
        key: Option<String>,
    },
    /// Slots of the story left out of the exhibition.
    LeaveOut {
        slots: Vec<SlotId>,
    },
    /// Slots left out brought back.
    BringBack {
        slots: Vec<SlotId>,
    },
    /// Slots put right before or after `anchor` here only, in the order given.
    MoveLocal {
        slots: Vec<SlotId>,
        anchor: SlotId,
        place: Place,
    },
    /// A change dropped: the exhibition follows the story there again.
    FollowStory {
        change: Change,
    },
    /// A print moved by hand: `offset` from the place its wall's arrangement gives it,
    /// as the window snapped it. Pins the wall.
    MovePrint {
        wall: WallId,
        slot: SlotId,
        offset: [i32; 2],
    },
    /// A print back where its wall's arrangement puts it.
    ResetPrint {
        wall: WallId,
        slot: SlotId,
    },
    /// Two prints trade places (Alt + drag): in the exhibition's order, and on their walls,
    /// which it pins.
    SwapPrints {
        a: SlotId,
        b: SlotId,
    },
    /// A print trades places with the one before it (`by` -1) or after it (1).
    Step {
        slot: SlotId,
        by: i32,
    },
    /// A wall laid out from the story again: its prints as the flow gives them, none moved.
    ResetWall {
        wall: WallId,
    },
    /// Slots (new in the story: photos dropped on a wall) kept by a pinned wall, `place`d
    /// before or after `anchor` among its prints (none, or not on it: at its end). A wall
    /// that follows the story takes them as the flow gives them, and needs none of this.
    HangOn {
        wall: WallId,
        slots: Vec<SlotId>,
        anchor: Option<SlotId>,
        place: Place,
    },
    /// The print after `slot` starts a new wall.
    BreakAfter {
        slot: SlotId,
    },
    RemoveBreak {
        insert: InsertId,
    },
    /// A frame the show keeps from now on: a copy of one of the library's (`from`), or one
    /// of its own.
    AddFrame {
        frame: ShowFrame,
    },
    /// One of the show's frames changed: every print in it hangs anew.
    SetFrame {
        frame: ShowFrame,
    },
    /// One of the show's frames taken away: its prints hang in `replace` (none: the
    /// show's frame).
    RemoveFrame {
        frame: FrameTypeId,
        replace: Option<FrameTypeId>,
    },
    /// The frame prints hang in (none: the show's again).
    SetPrintFrame {
        slots: Vec<SlotId>,
        frame: Option<FrameTypeId>,
    },
    /// A part of their frame made the prints' own (its size, mat, face, fit or fill), or
    /// their frame's again (none).
    SetPrintOwn {
        slots: Vec<SlotId>,
        own: Own,
    },
    /// The prints framed as their frame is again (the frame they hang in kept).
    ResetPrintOwn {
        slots: Vec<SlotId>,
    },
    /// A frame the show keeps from now on, which the prints then hang in as it is (none of
    /// it their own): their framing saved as a frame.
    SaveAsFrame {
        slots: Vec<SlotId>,
        frame: ShowFrame,
    },
    /// How the show is hung.
    SetHang {
        hang: Hang,
    },
    /// A new wall, before the wall `before` (at the end for none).
    AddWall {
        before: Option<WallId>,
        name: String,
        width_mm: u32,
        height_mm: u32,
    },
    RemoveWall {
        wall: WallId,
    },
    /// A wall put before another in the room (at the end for none).
    MoveWall {
        wall: WallId,
        before: Option<WallId>,
    },
    /// A wall's name, size and arrangement.
    SetWall {
        wall: WallId,
        name: String,
        width_mm: u32,
        height_mm: u32,
        arrange: Arrange,
    },
}

impl Action {
    /// The kind of small change it is, for joining a run of them into one revision: a
    /// print dragged or nudged.
    pub fn coalesce(&self) -> Option<&'static str> {
        match self {
            Action::MovePrint { .. } => Some("print"),
            _ => None,
        }
    }
}

/// The ops that make `actions` in `edition`, laid out from `doc` with the photos `shapes`:
/// each read against the exhibition as the ones before it left it. One that cannot be made
/// is an error, and none is.
pub fn plan(
    edition: &Edition,
    doc: &Doc,
    shapes: &HashMap<String, (u32, u32)>,
    actions: &[Action],
) -> Result<Vec<EditionOp>, Error> {
    let mut now = edition.clone();
    let mut out = Vec::new();
    for action in actions {
        let ops = plan_one(&now, doc, shapes, action)?;
        crate::edition::apply(&mut now, &ops)?;
        out.extend(ops);
    }
    Ok(out)
}

/// The wall `slot` hangs on, laid out, and the slots it holds.
fn hung_on(laid: &WallsLayout, slot: SlotId) -> Option<(&LaidWall, Vec<SlotId>)> {
    let wall = laid.walls.iter().find(|w| w.prints.iter().any(|p| p.slot == slot))?;
    Some((wall, wall.prints.iter().map(|p| p.slot).collect()))
}

fn plan_one(
    edition: &Edition,
    doc: &Doc,
    shapes: &HashMap<String, (u32, u32)>,
    action: &Action,
) -> Result<Vec<EditionOp>, Error> {
    let walls = edition.as_walls().ok_or(Error::Invalid("that is an exhibition's change"))?;
    let laid = || layout(edition, doc, shapes);
    Ok(match action {
        Action::SetVersion { version } => vec![EditionOp::SetVersion { version: *version }],
        Action::Choose { slot, key } => {
            if let Some(key) = key {
                let s = doc.sequence.slot(*slot).ok_or(Error::NoSlot(*slot))?;
                if !s.kind.keys().any(|k| k == key) {
                    return Err(Error::Invalid("that photo is not in the stack"));
                }
            }
            vec![EditionOp::Choose { slot: *slot, key: key.clone() }]
        }
        Action::LeaveOut { slots } => {
            let mut out = Vec::new();
            for slot in slots {
                doc.sequence.find(*slot).ok_or(Error::NoSlot(*slot))?;
                if !edition.left_out.contains(slot) && !out.contains(slot) {
                    out.push(*slot);
                }
            }
            if out.is_empty() {
                return Err(Error::Invalid("that is left out of this exhibition already"));
            }
            vec![EditionOp::LeaveOut { slots: out }]
        }
        Action::BringBack { slots } => {
            let back: Vec<SlotId> = slots.iter().copied().filter(|s| edition.left_out.contains(s)).collect();
            if back.is_empty() {
                return Err(Error::Invalid("that is not left out of this exhibition"));
            }
            vec![EditionOp::BringBack { slots: back }]
        }
        Action::MoveLocal { slots, anchor, place } => overlay::move_local(edition, doc, slots, *anchor, *place)?,
        Action::FollowStory { change } => match change {
            Change::Moved { slot, .. } => {
                if !edition.moves.iter().any(|m| m.slot == *slot) {
                    return Err(Error::Invalid("this exhibition does not put that slot elsewhere"));
                }
                vec![EditionOp::FollowOrder { slot: *slot }]
            }
            Change::LeftOut { slot } => plan_one(edition, doc, shapes, &Action::BringBack { slots: vec![*slot] })?,
            Change::Insert { insert, .. } => {
                walls.inserts.iter().find(|i| i.id == *insert).ok_or(Error::Invalid("no such break"))?;
                vec![EditionOp::RemoveInsert { insert: *insert }]
            }
            Change::ChapterPage { .. } | Change::PageLayout { .. } => {
                return Err(Error::Invalid("an exhibition has no pages"));
            }
        },
        Action::MovePrint { wall, slot, offset } => {
            let w = walls.wall(*wall).ok_or(Error::Invalid("no such wall"))?;
            let mut ops = Vec::new();
            if w.pin.is_none() {
                let laid = laid();
                let (on, slots) = hung_on(&laid, *slot).ok_or(Error::Invalid("that print hangs on no wall"))?;
                if on.id != *wall {
                    return Err(Error::Invalid("that print hangs on another wall"));
                }
                ops.push(EditionOp::PinWall { wall: *wall, slots });
            } else if !w.pin.as_ref().is_some_and(|p| p.slots.contains(slot)) {
                return Err(Error::Invalid("that print is not on this wall"));
            }
            let offset = (*offset != [0, 0]).then_some(*offset);
            ops.push(EditionOp::SetOffset { wall: *wall, slot: *slot, offset });
            ops
        }
        Action::ResetPrint { wall, slot } => {
            let w = walls.wall(*wall).ok_or(Error::Invalid("no such wall"))?;
            if !w.pin.as_ref().is_some_and(|p| p.offsets.contains_key(slot)) {
                return Err(Error::Invalid("that print hangs where its wall puts it"));
            }
            vec![EditionOp::SetOffset { wall: *wall, slot: *slot, offset: None }]
        }
        Action::SwapPrints { a, b } => swap(edition, doc, &laid(), *a, *b)?,
        Action::Step { slot, by } => {
            if by.abs() != 1 {
                return Err(Error::Invalid("a print steps one place"));
            }
            let laid = laid();
            let order: Vec<SlotId> = laid.walls.iter().flat_map(|w| w.prints.iter().map(|p| p.slot)).collect();
            let at = order.iter().position(|s| s == slot).ok_or(Error::Invalid("that print hangs on no wall"))?;
            let other = at
                .checked_add_signed(*by as isize)
                .and_then(|i| order.get(i))
                .ok_or(Error::Invalid("there is no print there to trade places with"))?;
            swap(edition, doc, &laid, *slot, *other)?
        }
        Action::ResetWall { wall } => {
            let w = walls.wall(*wall).ok_or(Error::Invalid("no such wall"))?;
            if w.pin.is_none() {
                return Err(Error::Invalid("that wall is laid out from the story already"));
            }
            vec![EditionOp::UnpinWall { wall: *wall }]
        }
        Action::HangOn { wall, slots, anchor, place } => {
            let w = walls.wall(*wall).ok_or(Error::Invalid("no such wall"))?;
            let pin =
                w.pin.as_ref().ok_or(Error::Invalid("that wall follows the story: it takes them as they come"))?;
            let mut adding = Vec::new();
            for slot in slots {
                doc.sequence.find(*slot).ok_or(Error::NoSlot(*slot))?;
                if walls.walls.iter().any(|o| o.pin.as_ref().is_some_and(|p| p.slots.contains(slot))) {
                    return Err(Error::Invalid("another pinned wall keeps that print"));
                }
                if !adding.contains(slot) {
                    adding.push(*slot);
                }
            }
            if adding.is_empty() {
                return Err(Error::Invalid("no print to hang"));
            }
            let mut kept = pin.slots.clone();
            let at = anchor
                .and_then(|a| kept.iter().position(|s| *s == a))
                .map_or(kept.len(), |i| if *place == Place::After { i + 1 } else { i });
            kept.splice(at..at, adding);
            vec![EditionOp::PinWall { wall: *wall, slots: kept }]
        }
        Action::BreakAfter { slot } => {
            doc.sequence.find(*slot).ok_or(Error::NoSlot(*slot))?;
            if walls.inserts.iter().any(|i| i.anchor == *slot && i.place == Place::After) {
                return Err(Error::Invalid("a new wall starts after that print already"));
            }
            let insert = Insert {
                id: InsertId::new(),
                kind: InsertKind::Break,
                anchor: *slot,
                place: Place::After,
                text: String::new(),
            };
            vec![EditionOp::Insert { insert, before: None }]
        }
        Action::RemoveBreak { insert } => {
            walls.inserts.iter().find(|i| i.id == *insert).ok_or(Error::Invalid("no such break"))?;
            vec![EditionOp::RemoveInsert { insert: *insert }]
        }
        Action::AddFrame { frame } => {
            if let Some(why) = frame.frame.problem() {
                return Err(Error::Invalid(why));
            }
            if walls.frame(frame.frame.id).is_some() {
                return Err(Error::Invalid("the show has that frame already"));
            }
            vec![EditionOp::AddShowFrame { frame: frame.clone() }]
        }
        Action::SetFrame { frame } => {
            if let Some(why) = frame.frame.problem() {
                return Err(Error::Invalid(why));
            }
            walls.frame(frame.frame.id).ok_or(Error::Invalid("no such frame in this show"))?;
            vec![EditionOp::SetShowFrame { frame: frame.clone() }]
        }
        Action::RemoveFrame { frame, replace } => {
            walls.frame(*frame).ok_or(Error::Invalid("no such frame in this show"))?;
            if walls.hang.frame == *frame {
                return Err(Error::Invalid("the show's frame stays: make another the show's first"));
            }
            if let Some(r) = replace {
                if r == frame {
                    return Err(Error::Invalid("a frame cannot take its own place"));
                }
                walls.frame(*r).ok_or(Error::Invalid("no such frame in this show"))?;
            }
            let mut ops: Vec<EditionOp> = walls
                .prints
                .iter()
                .filter(|(_, p)| p.frame == Some(*frame))
                .map(|(slot, p)| {
                    let next = PrintFrame { frame: replace.filter(|r| *r != walls.hang.frame), ..*p };
                    EditionOp::SetPrintFrame { slot: *slot, print: (!next.is_empty()).then_some(next) }
                })
                .collect();
            ops.push(EditionOp::RemoveShowFrame { frame: *frame });
            ops
        }
        Action::SetPrintFrame { slots, frame } => {
            if slots.is_empty() {
                return Err(Error::Invalid("no print to frame"));
            }
            if let Some(id) = frame {
                walls.frame(*id).ok_or(Error::Invalid("no such frame in this show"))?;
            }
            let own = frame.filter(|id| *id != walls.hang.frame);
            print_ops(walls, slots, |p| PrintFrame { frame: own, ..p })
        }
        Action::SetPrintOwn { slots, own } => {
            if slots.is_empty() {
                return Err(Error::Invalid("no print to frame"));
            }
            let change = |p: PrintFrame| match *own {
                Own::Size(size) => PrintFrame { size, ..p },
                Own::Mat(mat_mm) => PrintFrame { mat_mm, ..p },
                Own::Face(face_mm) => PrintFrame { face_mm, ..p },
                Own::Fit(fit) => PrintFrame { fit, ..p },
            };
            // Each print's frame as it would be, whole: a mat too wide for a print's frame is
            // refused when set. A frame changed or swapped later is not refused for a print's
            // own parts: such a print hangs marked (`too_small`, in red) until changed.
            for slot in slots {
                let next = change(walls.prints.get(slot).copied().unwrap_or_default());
                if !next.is_known() {
                    return Err(Error::Invalid("a size or fit only a newer C1 Studio knows"));
                }
                if let Some(why) = next.problem().or_else(|| next.apply(walls.frame_of(*slot)).problem()) {
                    return Err(Error::Invalid(why));
                }
            }
            print_ops(walls, slots, change)
        }
        Action::ResetPrintOwn { slots } => {
            if slots.is_empty() {
                return Err(Error::Invalid("no print to frame"));
            }
            print_ops(walls, slots, |p| PrintFrame { frame: p.frame, ..PrintFrame::default() })
        }
        Action::SaveAsFrame { slots, frame } => {
            if slots.is_empty() {
                return Err(Error::Invalid("no print to frame"));
            }
            if let Some(why) = frame.frame.problem() {
                return Err(Error::Invalid(why));
            }
            if walls.frame(frame.frame.id).is_some() {
                return Err(Error::Invalid("the show has that frame already"));
            }
            let id = frame.frame.id;
            let mut ops = vec![EditionOp::AddShowFrame { frame: frame.clone() }];
            ops.extend(print_ops(walls, slots, |_| PrintFrame { frame: Some(id), ..PrintFrame::default() }));
            ops
        }
        Action::SetHang { hang } => vec![EditionOp::SetHang { hang: *hang }],
        Action::AddWall { before, name, width_mm, height_mm } => {
            let wall = Wall {
                id: WallId::new(),
                name: name.trim().to_owned(),
                width_mm: *width_mm,
                height_mm: *height_mm,
                ..Wall::default()
            };
            vec![EditionOp::AddWall { wall, before: *before }]
        }
        Action::RemoveWall { wall } => vec![EditionOp::RemoveWall { wall: *wall }],
        Action::MoveWall { wall, before } => vec![EditionOp::MoveWall { wall: *wall, before: *before }],
        Action::SetWall { wall, name, width_mm, height_mm, arrange } => vec![EditionOp::SetWall {
            wall: *wall,
            name: name.trim().to_owned(),
            width_mm: *width_mm,
            height_mm: *height_mm,
            arrange: *arrange,
        }],
    })
}

/// A part of a frame a print can make its own (none: its frame's again).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "part", content = "value", rename_all = "snake_case")]
pub enum Own {
    Size(Option<FrameSize>),
    Mat(Option<u32>),
    Face(Option<u32>),
    Fit(Option<Fit>),
}

/// The ops that frame each of `slots` as `change` makes its framing (those it changes).
fn print_ops(walls: &Walls, slots: &[SlotId], change: impl Fn(PrintFrame) -> PrintFrame) -> Vec<EditionOp> {
    let mut seen = HashSet::new();
    slots
        .iter()
        .filter(|s| seen.insert(**s))
        .filter_map(|slot| {
            let was = walls.prints.get(slot).copied().unwrap_or_default();
            let next = change(was);
            (next != was).then(|| EditionOp::SetPrintFrame { slot: *slot, print: (!next.is_empty()).then_some(next) })
        })
        .collect()
}

/// The ops that make prints `a` and `b` trade places: in the exhibition's order (so its
/// changes against the story show it, and it can go to the story), and on the walls they
/// hang on, pinned with them traded (neither keeps an offset: each takes the other's place).
fn swap(edition: &Edition, doc: &Doc, laid: &WallsLayout, a: SlotId, b: SlotId) -> Result<Vec<EditionOp>, Error> {
    if a == b {
        return Err(Error::Invalid("a print cannot trade places with itself"));
    }
    let (wa, sa) = hung_on(laid, a).ok_or(Error::Invalid("that print hangs on no wall"))?;
    let (wb, sb) = hung_on(laid, b).ok_or(Error::Invalid("that print hangs on no wall"))?;
    let order: Vec<SlotId> = overlay::effective(edition, doc).into_iter().map(|p| p.0).collect();
    let (ia, ib) = (
        order.iter().position(|s| *s == a).ok_or(Error::NoSlot(a))?,
        order.iter().position(|s| *s == b).ok_or(Error::NoSlot(b))?,
    );
    let (first, second, i1, i2) = if ia < ib { (a, b, ia, ib) } else { (b, a, ib, ia) };
    let mut ops = if i2 == i1 + 1 {
        vec![EditionOp::MoveLocal { slot: first, anchor: second, place: Place::After }]
    } else {
        vec![
            EditionOp::MoveLocal { slot: second, anchor: first, place: Place::Before },
            EditionOp::MoveLocal { slot: first, anchor: order[i2 - 1], place: Place::After },
        ]
    };
    let mut next = edition.clone();
    crate::edition::apply(&mut next, &ops)?;
    ops.extend(overlay::idle_moves(&next, doc).into_iter().map(|slot| EditionOp::FollowOrder { slot }));
    let traded = |slots: &[SlotId]| -> Vec<SlotId> {
        slots
            .iter()
            .map(|s| {
                if *s == a {
                    b
                } else if *s == b {
                    a
                } else {
                    *s
                }
            })
            .collect()
    };
    let moved = |wall: WallId| {
        let pin = edition.as_walls().and_then(|x| x.wall(wall)).and_then(|w| w.pin.as_ref());
        pin.map(|p| p.offsets.keys().copied().collect::<HashSet<SlotId>>()).unwrap_or_default()
    };
    let mut pins = vec![(wa.id, traded(&sa))];
    if wb.id != wa.id {
        // Each print goes to the other's wall: `a` leaves its wall first, so that `b`'s wall
        // may keep it (a pinned wall keeps no print another keeps).
        let without: Vec<SlotId> = sa.iter().copied().filter(|s| *s != a).collect();
        ops.push(EditionOp::PinWall { wall: wa.id, slots: without });
        pins.insert(0, (wb.id, traded(&sb)));
    }
    for (wall, slots) in pins {
        // On another wall, a print's offset there goes with the pin; on the same wall, it
        // stays unless taken off.
        let drop: Vec<SlotId> = [a, b].into_iter().filter(|s| slots.contains(s) && moved(wall).contains(s)).collect();
        ops.push(EditionOp::PinWall { wall, slots });
        ops.extend(drop.into_iter().map(|slot| EditionOp::SetOffset { wall, slot, offset: None }));
    }
    Ok(ops)
}

// ---------------------------------------------------------------------------------------
// Ops

/// Applies one of an exhibition's own ops (see [`EditionOp`]).
pub(crate) fn apply_op(walls: &mut Walls, op: &EditionOp) -> Result<(), Error> {
    match op {
        EditionOp::AddWall { wall, before } => {
            if wall.id.0.is_nil() {
                return Err(Error::Invalid("a wall needs an id"));
            }
            if walls.wall(wall.id).is_some() {
                return Err(Error::Taken(wall.id.to_string()));
            }
            if !wall.arrange.is_known() {
                return Err(Error::Unknown);
            }
            if let Some(why) = wall.problem() {
                return Err(Error::Invalid(why));
            }
            let at = walls.before(*before)?;
            let mut wall = wall.clone();
            if let Some(pin) = &wall.pin {
                check_pin(walls, wall.id, pin)?;
            }
            wall.name = wall.name.trim().to_owned();
            walls.walls.insert(at, wall);
        }
        EditionOp::RemoveWall { wall } => {
            let at = walls.at(*wall)?;
            walls.walls.remove(at);
        }
        EditionOp::MoveWall { wall, before } => {
            if *before == Some(*wall) {
                return Err(Error::Invalid("a wall cannot be put before itself"));
            }
            let at = walls.at(*wall)?;
            let moved = walls.walls.remove(at);
            let to = walls.before(*before)?;
            walls.walls.insert(to, moved);
        }
        EditionOp::SetWall { wall, name, width_mm, height_mm, arrange } => {
            if !arrange.is_known() {
                return Err(Error::Unknown);
            }
            let at = walls.at(*wall)?;
            let next = Wall {
                name: name.trim().to_owned(),
                width_mm: *width_mm,
                height_mm: *height_mm,
                arrange: *arrange,
                ..walls.walls[at].clone()
            };
            if let Some(why) = next.problem() {
                return Err(Error::Invalid(why));
            }
            walls.walls[at] = next;
        }
        EditionOp::SetHang { hang } => {
            if !hang.is_known() {
                return Err(Error::Unknown);
            }
            if let Some(why) = hang.problem() {
                return Err(Error::Invalid(why));
            }
            walls.hang = *hang;
            // An earlier build's hang names its frame by size: kept among the show's.
            walls.take_legacy_hang();
            if walls.frame(walls.hang.frame).is_none() {
                return Err(Error::Invalid("no such frame in this show"));
            }
        }
        // An earlier build's: a print's size, read as a frame of the show's with the mat and
        // face of its default frame.
        EditionOp::SetPrintSize { slot, size } => match size {
            Some(PrintSize::Unknown) => return Err(Error::Unknown),
            Some(size) => {
                if let Some(why) = size.problem() {
                    return Err(Error::Invalid(why));
                }
                let (mat, face) = walls.frame(walls.hang.frame).map_or((50, 20), |f| (f.mat_mm, f.face_mm));
                let frame = walls.keep_frame(FrameType::legacy(*size, mat, face));
                walls.prints.entry(*slot).or_default().frame = Some(frame);
            }
            None => {
                if let Some(p) = walls.prints.get_mut(slot) {
                    p.frame = None;
                    if p.is_empty() {
                        walls.prints.remove(slot);
                    }
                }
            }
        },
        EditionOp::AddShowFrame { frame } => {
            if !frame.frame.is_known() {
                return Err(Error::Unknown);
            }
            if let Some(why) = frame.frame.problem() {
                return Err(Error::Invalid(why));
            }
            if walls.frame(frame.frame.id).is_some() {
                return Err(Error::Taken(frame.frame.id.to_string()));
            }
            let mut frame = frame.clone();
            frame.frame.name = frame.frame.name.trim().to_owned();
            walls.frames.push(frame);
        }
        EditionOp::SetShowFrame { frame } => {
            if !frame.frame.is_known() {
                return Err(Error::Unknown);
            }
            if let Some(why) = frame.frame.problem() {
                return Err(Error::Invalid(why));
            }
            let at = walls
                .frames
                .iter()
                .position(|f| f.frame.id == frame.frame.id)
                .ok_or(Error::Invalid("no such frame in this show"))?;
            let mut frame = frame.clone();
            frame.frame.name = frame.frame.name.trim().to_owned();
            walls.frames[at] = frame;
        }
        EditionOp::RemoveShowFrame { frame } => {
            if walls.hang.frame == *frame {
                return Err(Error::Invalid("the show's frame stays: make another the show's first"));
            }
            if walls.prints.values().any(|p| p.frame == Some(*frame)) {
                return Err(Error::Invalid("prints hang in that frame: give them another first"));
            }
            let at = walls
                .frames
                .iter()
                .position(|f| f.frame.id == *frame)
                .ok_or(Error::Invalid("no such frame in this show"))?;
            walls.frames.remove(at);
        }
        EditionOp::SetPrintFrame { slot, print } => match print {
            Some(p) if !p.is_empty() => {
                if !p.is_known() {
                    return Err(Error::Unknown);
                }
                if let Some(why) = p.problem() {
                    return Err(Error::Invalid(why));
                }
                if let Some(id) = p.frame
                    && walls.frame(id).is_none()
                {
                    return Err(Error::Invalid("no such frame in this show"));
                }
                walls.prints.insert(*slot, *p);
            }
            _ => {
                walls.prints.remove(slot);
            }
        },
        EditionOp::PinWall { wall, slots } => {
            let at = walls.at(*wall)?;
            let mut pin = walls.walls[at].pin.clone().unwrap_or_default();
            pin.slots.clone_from(slots);
            pin.offsets.retain(|s, _| slots.contains(s));
            check_pin(walls, *wall, &pin)?;
            walls.walls[at].pin = Some(pin);
        }
        EditionOp::UnpinWall { wall } => {
            let at = walls.at(*wall)?;
            walls.walls[at].pin = None;
        }
        EditionOp::SetOffset { wall, slot, offset } => {
            let at = walls.at(*wall)?;
            let pin = walls.walls[at].pin.as_mut().ok_or(Error::Invalid("only a pinned wall keeps prints moved"))?;
            if !pin.slots.contains(slot) {
                return Err(Error::Invalid("that print is not on this wall"));
            }
            match offset {
                Some(o) if o[0].unsigned_abs() > 50_000 || o[1].unsigned_abs() > 50_000 => {
                    return Err(Error::Invalid("a print is moved at most 50 m"));
                }
                Some(o) => {
                    pin.offsets.insert(*slot, *o);
                }
                None => {
                    pin.offsets.remove(slot);
                }
            }
        }
        _ => return Err(Error::Invalid("that is a book's change")),
    }
    Ok(())
}

/// An error unless `pin` can be the pin of the wall `wall`: each slot once, none kept by
/// another pinned wall.
fn check_pin(walls: &Walls, wall: WallId, pin: &WallPin) -> Result<(), Error> {
    let mut seen = HashSet::new();
    if pin.slots.iter().any(|s| !seen.insert(*s)) {
        return Err(Error::Invalid("a wall keeps a print once"));
    }
    for other in walls.walls.iter().filter(|w| w.id != wall) {
        if let Some(slot) = other.pin.iter().flat_map(|p| &p.slots).find(|s| seen.contains(s)) {
            return Err(Error::Taken(format!("slot {slot} on another pinned wall")));
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "walls_tests.rs"]
mod tests;
