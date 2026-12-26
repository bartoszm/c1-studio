//! Imposition: an export's pages put on sheets, each sheet a page of the file written.
//!
//! Two layouts keep the book's own size: [`Imposition::Singles`] gives every page a sheet
//! of its own, for a print shop or a screen; [`Imposition::Spreads`] puts facing pages side
//! by side, as the book lies open. The others put the pages on a printer's paper, for
//! printing at home on both sides, where a sheet is one *side* of the paper, the front
//! before its back:
//!
//! - [`Imposition::OneUp`]: a page on each side, in order.
//! - [`Imposition::Booklet`]: two pages on a side; the papers, folded once and laid into one
//!   another, are the book, stapled in the fold.
//! - [`Imposition::BookletFour`]: four pages on a side. The printed stack is cut across the
//!   middle, its upper half laid on the lower one, and that folded as a booklet.
//!
//! A booklet's cover can be printed apart, on heavier paper ([`Setup::cover_apart`]): then
//! [`sheets`] is the pages inside it, and [`cover_sheets`] the cover's own sheet.
//!
//! On paper the pages are made smaller when they must be to fit, all alike, never larger,
//! and nothing of them is cut. Facing pages meet in the fold. [`print_run`] says what it
//! comes to: how much paper, which edge to turn it over at, the blank pages added.
//!
//! Each page says how far it may draw ([`Placed::clip`]): into the bleed on the sheet's
//! outer edges, never onto the page beside it.

use serde::{Deserialize, Serialize};

use crate::{Binding, ExportDoc, MmRect, Page, Side, SizeMm};

/// How pages go on sheets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Imposition {
    /// One page a sheet, at the book's size.
    #[default]
    Singles,
    /// Facing pages side by side, at the book's size.
    Spreads,
    /// One page on each side of the paper.
    OneUp,
    /// Two pages on each side of the paper, to be folded and stapled.
    Booklet,
    /// Four pages on each side of the paper, to be cut in half, folded and stapled.
    BookletFour,
}

impl Imposition {
    /// Whether it puts the pages on a printer's paper, to be printed on both sides.
    pub fn on_paper(self) -> bool {
        matches!(self, Self::OneUp | Self::Booklet | Self::BookletFour)
    }

    /// Whether the paper is folded into a booklet.
    pub fn folds(self) -> bool {
        matches!(self, Self::Booklet | Self::BookletFour)
    }
}

/// The paper in the printer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Paper {
    #[default]
    A4,
    Letter,
    A3,
    /// A3 with room around it for bleed and marks: what a copy shop prints on.
    Sra3,
}

impl Paper {
    /// Its size, upright.
    pub fn size(self) -> SizeMm {
        match self {
            Self::A4 => SizeMm { w: 210.0, h: 297.0 },
            Self::Letter => SizeMm { w: 215.9, h: 279.4 },
            Self::A3 => SizeMm { w: 297.0, h: 420.0 },
            Self::Sra3 => SizeMm { w: 320.0, h: 450.0 },
        }
    }

    /// What it is called.
    pub fn name(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::Letter => "Letter",
            Self::A3 => "A3",
            Self::Sra3 => "SRA3",
        }
    }
}

/// How pages go on sheets, and on which paper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub layout: Imposition,
    /// The paper, for a layout that is [`Imposition::on_paper`].
    pub paper: Paper,
    /// Whether the paper's outer [`CLEAR_MM`] stay empty, as most printers cannot reach
    /// them. Without, pages are as large as the paper takes.
    pub clear_edge: bool,
    /// Whether a booklet's cover is a sheet of its own ([`cover_sheets`]), for other paper.
    /// Nothing changes for a book with no cover, or a layout that is no booklet.
    pub cover_apart: bool,
}

impl Setup {
    /// Whether `doc` has its cover on a sheet of its own.
    fn parts(&self, doc: &ExportDoc) -> bool {
        self.cover_apart && self.layout.folds() && has_cover(doc) && doc.pages.len() > COVER_PAGES
    }
}

/// The pages of a cover: a leaf in front, and one behind.
const COVER_PAGES: usize = 4;

/// Whether `doc` has a cover, a whole one, that can be a sheet of its own.
pub fn has_cover(doc: &ExportDoc) -> bool {
    doc.pages.iter().filter(|p| p.cover).count() == COVER_PAGES
}

impl From<Imposition> for Setup {
    fn from(layout: Imposition) -> Self {
        Self { layout, paper: Paper::A4, clear_edge: true, cover_apart: false }
    }
}

/// How far from the paper's edge (mm) a home printer can be trusted to print.
pub const CLEAR_MM: f64 = 5.0;

/// A sheet: its size as cut, and the pages on it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sheet {
    pub size: SizeMm,
    /// How far past its edges its pages draw.
    pub bleed: f64,
    pub placed: Vec<Placed>,
    pub marks: Vec<Mark>,
}

/// A page on a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Placed {
    /// Its index in [`ExportDoc::pages`].
    pub page: usize,
    /// Where its trimmed top left corner is on the sheet.
    pub x: f64,
    pub y: f64,
    /// How large it is there, of its own size.
    pub scale: f64,
    /// The part of the sheet (and of the bleed around it) it may draw on.
    pub clip: MmRect,
}

/// A thin line that shows where the paper is cut or folded.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Mark {
    pub kind: MarkKind,
    /// The line: no height for one across the sheet, no width for one down it.
    pub line: MmRect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    Cut,
    Fold,
}

/// The edge the paper is turned over at for its back: what a printer's two-sided setting asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flip {
    Long,
    Short,
}

/// What printing a book on paper comes to.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct PrintRun {
    pub paper: Paper,
    /// Sheets of paper, each printed on both sides; without the cover's when that is apart.
    pub papers: usize,
    pub flip: Flip,
    /// How large the pages are, of the book's size.
    pub scale: f64,
    /// Blank pages added before the first, so that facing pages stay facing, and after the
    /// last, so that the paper can be folded.
    pub blanks_first: usize,
    pub blanks_last: usize,
    /// For a booklet, how many sheets are folded into one another (after the cut), the
    /// cover's too; else 0.
    pub folded: usize,
    /// For a cover on a sheet of its own, the edge that one is turned over at.
    pub cover: Option<Flip>,
    /// Whether the cut leaves one half of the last paper with nothing on it.
    pub spare_half: bool,
}

/// The sheets of `doc`, imposed as `how`: without its cover when that is apart.
pub fn sheets(doc: &ExportDoc, how: impl Into<Setup>) -> Vec<Sheet> {
    let how = how.into();
    match how.layout {
        Imposition::Singles => doc.pages.iter().enumerate().map(|(at, _)| single(doc, at)).collect(),
        Imposition::Spreads => spreads(doc),
        Imposition::OneUp | Imposition::Booklet | Imposition::BookletFour => {
            let Some(grid) = Grid::of(doc, how) else { return Vec::new() };
            let sides = sides(doc, how);
            sides.iter().enumerate().map(|(at, cells)| grid.sheet(doc, cells, at.is_multiple_of(2))).collect()
        }
    }
}

/// The front and the back of the cover's own sheet; none when the cover is not apart.
///
/// Always two pages on a side, as large as the pages inside it.
pub fn cover_sheets(doc: &ExportDoc, how: impl Into<Setup>) -> Vec<Sheet> {
    let how = how.into();
    let Some(grid) = how.parts(doc).then(|| Grid::of_cover(doc, how)).flatten() else { return Vec::new() };
    let all = doc.pages.len();
    let order = [Some(0), Some(1), Some(all - 2), Some(all - 1)];
    let sides = folded(&order, doc.binding).into_iter().flatten();
    sides.enumerate().map(|(at, cells)| grid.sheet(doc, &cells, at == 0)).collect()
}

/// What printing `doc` as `how` comes to; none for a layout that is not for paper, and for
/// a book with no pages.
pub fn print_run(doc: &ExportDoc, how: impl Into<Setup>) -> Option<PrintRun> {
    let how = how.into();
    if !how.layout.on_paper() {
        return None;
    }
    let grid = Grid::of(doc, how)?;
    let Padded { order, lead, tail } = padded(doc, how);
    let booklet = how.layout.folds();
    let inside = if booklet { order.len() / 4 } else { 0 };
    let cover = how.parts(doc).then(|| Grid::of_cover(doc, how)).flatten().map(|g| g.flip());
    Some(PrintRun {
        paper: how.paper,
        papers: sides(doc, how).len() / 2,
        flip: grid.flip(),
        scale: grid.scale,
        blanks_first: lead,
        // The empty back of a last single page is no page added.
        blanks_last: if booklet { tail } else { 0 },
        folded: inside + usize::from(cover.is_some()),
        cover,
        spare_half: how.layout == Imposition::BookletFour && inside % 2 == 1,
    })
}

fn single(doc: &ExportDoc, at: usize) -> Sheet {
    let page = &doc.pages[at];
    Sheet {
        size: page.trim,
        bleed: page.bleed,
        placed: vec![Placed { page: at, x: 0.0, y: 0.0, scale: 1.0, clip: page.with_bleed() }],
        marks: Vec::new(),
    }
}

/// The side of an open book that reads first.
pub(crate) fn first_side(doc: &ExportDoc) -> Side {
    if doc.binding == Binding::Left { Side::Left } else { Side::Right }
}

/// Facing pages on one sheet: the page that reads first on the side the book is bound at
/// is alone on its sheet's other half, as a book's first page lies beside its cover.
fn spreads(doc: &ExportDoc) -> Vec<Sheet> {
    let first = first_side(doc);
    let mut out = Vec::new();
    let mut at = 0;
    while at < doc.pages.len() {
        let page = &doc.pages[at];
        let pair =
            doc.pages.get(at + 1).filter(|next| page.side == first && next.side != first && next.trim == page.trim);
        let (w, h, bleed) = (page.trim.w, page.trim.h, page.bleed);
        let half = |index: usize, side: Side| {
            let x = if side == Side::Left { 0.0 } else { w };
            // Into the bleed at the top, the bottom and its outer edge; to the spine only.
            let clip =
                MmRect { x: if side == Side::Left { -bleed } else { w }, y: -bleed, w: w + bleed, h: h + 2.0 * bleed };
            Placed { page: index, x, y: 0.0, scale: 1.0, clip }
        };
        let mut placed = vec![half(at, page.side)];
        if let Some(next) = pair {
            placed.push(half(at + 1, next.side));
        }
        out.push(Sheet { size: SizeMm { w: 2.0 * w, h }, bleed, placed, marks: Vec::new() });
        at += placed_pages(pair.is_some());
    }
    out
}

fn placed_pages(pair: bool) -> usize {
    if pair { 2 } else { 1 }
}

/// The pages of `doc` in the order they are read on paper, with blanks (none): `lead`
/// before the first page and `tail` after the last, inside the cover when it has one; the
/// cover itself is left out when it is apart. A book
/// that starts on the side read first begins with a blank: on paper, the first page is
/// always the front of a leaf.
struct Padded {
    order: Vec<Option<usize>>,
    lead: usize,
    tail: usize,
}

fn padded(doc: &ExportDoc, how: Setup) -> Padded {
    let all = doc.pages.len();
    // A leaf of the cover in front, and one behind.
    let leaf = doc.pages.iter().take_while(|p| p.cover).count().min(2);
    let inner = leaf..all - if leaf == 0 { 0 } else { 2.min(all - leaf) };
    let lead = usize::from(doc.pages[inner.clone()].first().is_some_and(|p| p.side == first_side(doc)));
    let by = if how.layout.folds() { 4 } else { 2 };
    let tail = (all + lead).next_multiple_of(by) - all - lead;
    let blank = |n| std::iter::repeat_n(None, n);
    // Four pages of cover are a folded sheet: taken out, the rest still folds.
    let (front, back) = if how.parts(doc) { (0..0, 0..0) } else { (0..inner.start, inner.end..all) };
    let order = front
        .map(Some)
        .chain(blank(lead))
        .chain(inner.clone().map(Some))
        .chain(blank(tail))
        .chain(back.map(Some))
        .collect();
    Padded { order, lead, tail }
}

/// The pages on a side of the paper, from the top left across and down; none for a blank.
type Cells = Vec<Option<usize>>;

/// The sides of the paper in printing order, a front and its back in turn.
fn sides(doc: &ExportDoc, how: impl Into<Setup>) -> Vec<Cells> {
    let how = how.into();
    let order = padded(doc, how).order;
    if !how.layout.folds() {
        return order.into_iter().map(|page| vec![page]).collect();
    }
    let mut folded = folded(&order, doc.binding);
    if how.layout == Imposition::BookletFour {
        // The first half of them above the cut, the rest below: the two stacks the cut makes
        // are laid one on the other and are in order.
        let papers = folded.len().div_ceil(2);
        folded.resize(2 * papers, [vec![None; 2], vec![None; 2]]);
        let below = folded.split_off(papers);
        for (above, below) in folded.iter_mut().zip(below) {
            for (side, more) in above.iter_mut().zip(below) {
                side.extend(more);
            }
        }
    }
    folded.into_iter().flatten().collect()
}

/// The front and the back of each folded sheet of the pages `order`, the outermost first.
/// Behind a front's right half is its back's left.
fn folded(order: &[Option<usize>], binding: Binding) -> Vec<[Cells; 2]> {
    let total = order.len();
    let pair = |left: usize, right: usize| match binding {
        Binding::Left => vec![order[left], order[right]],
        Binding::Right => vec![order[right], order[left]],
    };
    (0..total / 4).map(|k| [pair(total - 1 - 2 * k, 2 * k), pair(2 * k + 1, total - 2 - 2 * k)]).collect()
}

/// A side of the paper divided into equal cells, a page in each.
struct Grid {
    paper: SizeMm,
    columns: usize,
    cell: SizeMm,
    scale: f64,
    clear_edge: bool,
}

/// The least room (mm) above a page that a fold is marked in.
const MARK_ROOM: f64 = 3.0;
/// The longest a fold's mark is.
const MARK_LONG: f64 = 12.0;

impl Grid {
    fn of(doc: &ExportDoc, how: Setup) -> Option<Self> {
        let page = doc.pages.first()?.trim;
        let upright = how.paper.size();
        let lying = SizeMm { w: upright.h, h: upright.w };
        let (paper, columns, rows) = match how.layout {
            Imposition::Booklet => (lying, 2, 1),
            Imposition::BookletFour => (upright, 2, 2),
            _ if page.w > page.h => (lying, 1, 1),
            _ => (upright, 1, 1),
        };
        let cell = SizeMm { w: paper.w / columns as f64, h: paper.h / rows as f64 };
        let edge = if how.clear_edge { CLEAR_MM } else { 0.0 };
        // At the fold a page goes up to its neighbour; at the cut it keeps the edge as well,
        // so that pages above and below it are in the same place once cut.
        let across = cell.w - edge * if columns == 1 { 2.0 } else { 1.0 };
        let scale = (across / page.w).min((cell.h - 2.0 * edge) / page.h).min(1.0);
        Some(Self { paper, columns, cell, scale, clear_edge: how.clear_edge })
    }

    /// The cover's own sheet, its pages as large as those inside it.
    fn of_cover(doc: &ExportDoc, how: Setup) -> Option<Self> {
        let inside = Self::of(doc, how)?.scale;
        let grid = Self::of(doc, Setup { layout: Imposition::Booklet, ..how })?;
        Some(Self { scale: grid.scale.min(inside), ..grid })
    }

    /// Turned over sideways, as the pages of a book are: at the paper's upright edge.
    fn flip(&self) -> Flip {
        if self.paper.w < self.paper.h { Flip::Long } else { Flip::Short }
    }

    fn sheet(&self, doc: &ExportDoc, cells: &[Option<usize>], front: bool) -> Sheet {
        let placed = cells.iter().enumerate().filter_map(|(at, page)| Some(self.place(doc, at, (*page)?))).collect();
        let marks = if front { self.marks(doc, cells.len() / self.columns) } else { Vec::new() };
        Sheet { size: self.paper, bleed: 0.0, placed, marks }
    }

    /// The page `page` in the cell `at`: in the middle of its height, against the fold.
    fn place(&self, doc: &ExportDoc, at: usize, page: usize) -> Placed {
        let (column, row) = (at % self.columns, at / self.columns);
        let Page { trim, bleed, .. } = &doc.pages[page];
        let (w, h) = (trim.w * self.scale, trim.h * self.scale);
        let cell =
            MmRect { x: column as f64 * self.cell.w, y: row as f64 * self.cell.h, w: self.cell.w, h: self.cell.h };
        let x = match (self.columns, column) {
            (1, _) => cell.x + (cell.w - w) / 2.0,
            (_, 0) => cell.right() - w,
            _ => cell.x,
        };
        let y = cell.y + (cell.h - h) / 2.0;
        let (mut left, mut top, mut right, mut bottom) = (x, y, x + w, y + h);
        if !self.clear_edge {
            // A hair short of the paper's edge, a photo that bleeds goes on to it.
            let reach = bleed * self.scale;
            let to = |edge: &mut f64, paper: f64| {
                if (*edge - paper).abs() <= reach {
                    *edge = paper;
                }
            };
            to(&mut left, cell.x);
            to(&mut right, cell.right());
            to(&mut top, cell.y);
            to(&mut bottom, cell.bottom());
        }
        Placed { page, x, y, scale: self.scale, clip: MmRect { x: left, y: top, w: right - left, h: bottom - top } }
    }

    /// Where a side is cut, and the fold above and below its pages where there is room.
    fn marks(&self, doc: &ExportDoc, rows: usize) -> Vec<Mark> {
        let mut out = Vec::new();
        let middle = self.paper.w / 2.0;
        let room = (self.cell.h - doc.pages[0].trim.h * self.scale) / 2.0;
        for row in 0..rows {
            let top = row as f64 * self.cell.h;
            if row > 0 {
                out.push(Mark { kind: MarkKind::Cut, line: MmRect { x: 0.0, y: top, w: self.paper.w, h: 0.0 } });
            }
            if self.columns == 2 && room >= MARK_ROOM {
                let long = (room - 1.0).min(MARK_LONG);
                for y in [top, top + self.cell.h - long] {
                    out.push(Mark { kind: MarkKind::Fold, line: MmRect { x: middle, y, w: 0.0, h: long } });
                }
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "impose_tests.rs"]
mod tests;
