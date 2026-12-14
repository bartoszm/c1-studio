//! Imposition: an export's pages put on sheets, each sheet a page of the file written.
//!
//! [`Imposition::Singles`] gives every page a sheet of its own, for a print shop or a
//! screen. [`Imposition::Spreads`] puts facing pages side by side, as the book lies open:
//! for reading on a screen. (A stapled booklet's sheets, with pages out of order, are a
//! third way to come.)
//!
//! A sheet is as large as what it holds, cut: with `bleed` the writer leaves that much
//! around it, and what the pages draw past their edges shows there. Each page says how far
//! it may draw ([`Placed::clip`]): into the bleed on the sheet's outer edges, never onto
//! the page beside it.

use serde::{Deserialize, Serialize};

use crate::{Binding, ExportDoc, MmRect, Side, SizeMm};

/// How pages go on sheets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Imposition {
    /// One page a sheet.
    #[default]
    Singles,
    /// Facing pages side by side.
    Spreads,
}

/// A sheet: its size as cut, and the pages on it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Sheet {
    pub size: SizeMm,
    /// How far past its edges its pages draw.
    pub bleed: f64,
    pub placed: Vec<Placed>,
}

/// A page on a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Placed {
    /// Its index in [`ExportDoc::pages`].
    pub page: usize,
    /// Where its trimmed top left corner is on the sheet.
    pub x: f64,
    pub y: f64,
    /// The part of the sheet (and of the bleed around it) it may draw on.
    pub clip: MmRect,
}

/// The sheets of `doc`, imposed as `how`.
pub fn sheets(doc: &ExportDoc, how: Imposition) -> Vec<Sheet> {
    match how {
        Imposition::Singles => doc.pages.iter().enumerate().map(|(at, _)| single(doc, at)).collect(),
        Imposition::Spreads => spreads(doc),
    }
}

fn single(doc: &ExportDoc, at: usize) -> Sheet {
    let page = &doc.pages[at];
    Sheet {
        size: page.trim,
        bleed: page.bleed,
        placed: vec![Placed { page: at, x: 0.0, y: 0.0, clip: page.with_bleed() }],
    }
}

/// Facing pages on one sheet: the page that reads first on the side the book is bound at
/// is alone on its sheet's other half, as a book's first page lies beside its cover.
fn spreads(doc: &ExportDoc) -> Vec<Sheet> {
    // On the sheet, which side comes first in reading order.
    let first = if doc.binding == Binding::Left { Side::Left } else { Side::Right };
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
            Placed { page: index, x, y: 0.0, clip }
        };
        let mut placed = vec![half(at, page.side)];
        if let Some(next) = pair {
            placed.push(half(at + 1, next.side));
        }
        out.push(Sheet { size: SizeMm { w: 2.0 * w, h }, bleed, placed });
        at += placed_pages(pair.is_some());
    }
    out
}

fn placed_pages(pair: bool) -> usize {
    if pair { 2 } else { 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Page, SCHEMA, Styles};

    fn doc(sides: &[Side]) -> ExportDoc {
        let page = |side: &Side| Page {
            trim: SizeMm { w: 148.0, h: 210.0 },
            bleed: 3.0,
            side: *side,
            number: None,
            items: Vec::new(),
        };
        ExportDoc {
            schema: SCHEMA,
            title: String::new(),
            binding: Binding::Left,
            styles: Styles::of_book(148.0),
            pages: sides.iter().map(page).collect(),
        }
    }

    #[test]
    fn singles_give_each_page_a_sheet_with_bleed_all_round() {
        let sheets = sheets(&doc(&[Side::Right, Side::Left]), Imposition::Singles);
        assert_eq!(sheets.len(), 2);
        assert_eq!(sheets[1].size, SizeMm { w: 148.0, h: 210.0 });
        assert_eq!(sheets[1].placed[0].clip, MmRect { x: -3.0, y: -3.0, w: 154.0, h: 216.0 });
    }

    #[test]
    fn spreads_pair_facing_pages_and_leave_a_first_right_page_alone() {
        use Side::{Left, Right};
        let sheets = sheets(&doc(&[Right, Left, Right, Left, Right, Left]), Imposition::Spreads);
        let pages: Vec<Vec<usize>> = sheets.iter().map(|s| s.placed.iter().map(|p| p.page).collect()).collect();
        assert_eq!(pages, [vec![0], vec![1, 2], vec![3, 4], vec![5]]);
        assert!(sheets.iter().all(|s| s.size == SizeMm { w: 296.0, h: 210.0 }));
        // The first page is a right page: on the right half, the left half empty.
        assert_eq!(sheets[0].placed[0].x, 148.0);
        let (left, right) = (sheets[1].placed[0], sheets[1].placed[1]);
        assert_eq!((left.x, right.x), (0.0, 148.0));
        // Neither draws over the spine; both draw into the bleed outside.
        assert_eq!(left.clip, MmRect { x: -3.0, y: -3.0, w: 151.0, h: 216.0 });
        assert_eq!(right.clip, MmRect { x: 148.0, y: -3.0, w: 151.0, h: 216.0 });
    }

    #[test]
    fn a_book_bound_at_the_right_pairs_right_page_first() {
        use Side::{Left, Right};
        let mut bound_right = doc(&[Left, Right, Left]);
        bound_right.binding = Binding::Right;
        let sheets = sheets(&bound_right, Imposition::Spreads);
        let pages: Vec<Vec<usize>> = sheets.iter().map(|s| s.placed.iter().map(|p| p.page).collect()).collect();
        assert_eq!(pages, [vec![0], vec![1, 2]]);
        assert_eq!(sheets[1].placed[0].x, 148.0, "the page read first is the right one");
    }
}
