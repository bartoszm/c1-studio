//! What can only be said once the pages are on their sheets: how sharp the photos print and
//! how small the words are at the size they have there.

use std::collections::HashMap;

use crate::impose::{PrintRun, Sheet, first_side};
use crate::{ExportDoc, Item, Problem, TextRole};

/// Below this many pixels per inch a photo prints soft (`SOFT_PPI` in the book window).
pub const SOFT_PPI: f64 = 200.0;

/// Below this size (points) words are hard to read on paper.
pub const SMALL_PT: f64 = 6.0;

/// More sheets than this folded into one another are too thick for most staplers.
pub const STAPLED: usize = 15;

/// What is wrong with the pages of `doc` at the size they have on `sheets`. `pixels` has
/// the width and height of the picture each photo is written with, by its key; a photo that
/// is not there is not looked at. `run` is what the sheets come to on paper, if they do.
pub fn printed(
    doc: &ExportDoc,
    sheets: &[Sheet],
    pixels: &HashMap<String, (u32, u32)>,
    run: Option<&PrintRun>,
) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut scales = vec![1.0; doc.pages.len()];
    for placed in sheets.iter().flat_map(|s| &s.placed) {
        if let Some(scale) = scales.get_mut(placed.page) {
            *scale = placed.scale;
        }
    }
    let mut smallest: HashMap<TextRole, f64> = HashMap::new();
    // The photos of the page before: one that goes on across the spread is said once.
    let mut before: Vec<(&str, f64)> = Vec::new();
    for (page, scale) in doc.pages.iter().zip(scales) {
        // A page read first has none beside it yet: the same photo there is another print.
        if page.side == first_side(doc) {
            before.clear();
        }
        let mut here = Vec::new();
        for item in &page.items {
            match item {
                Item::Image { key, photo, .. } => {
                    here.push((key.as_str(), photo.w));
                    if before.contains(&(key.as_str(), photo.w)) {
                        continue;
                    }
                    let Some((w, _)) = pixels.get(key) else { continue };
                    let ppi = f64::from(*w) / (photo.w * scale / 25.4);
                    if ppi < SOFT_PPI {
                        let photo = if page.cover { "The cover's photo" } else { "A photo" };
                        let what = format!("{photo} prints at {} ppi, which may look soft", ppi.round());
                        out.push(Problem::note(page.number, what));
                    }
                }
                Item::Text { role, style, .. } => {
                    let size = doc.styles.of_text(*role, style).size_pt * scale;
                    smallest.entry(*role).and_modify(|s| *s = s.min(size)).or_insert(size);
                }
            }
        }
        before = here;
    }
    // Page numbers are small on purpose.
    let words = [
        (TextRole::Title, "Chapter titles"),
        (TextRole::Text, "Texts"),
        (TextRole::Added, "Added texts"),
        (TextRole::Caption, "Captions"),
    ];
    for (role, words) in words {
        if let Some(size) = smallest.get(&role).filter(|s| **s < SMALL_PT) {
            out.push(Problem::note(None, format!("{words} print at {size:.1} pt, which may be too small to read")));
        }
    }
    if let Some(run) = run.filter(|r| r.marks == Some(false)) {
        let what = format!(
            "{} has no room for cut marks around the pages, so there are none: use larger paper, or fewer pages on a side",
            run.paper.name()
        );
        out.push(Problem::warning(None, what));
    }
    if let Some(run) = run.filter(|r| r.folded > STAPLED) {
        let what = format!("{} sheets are folded into one another, likely too many to staple", run.folded);
        out.push(Problem::warning(None, what));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::impose::{self, Imposition};
    use crate::{Align, Binding, Level, MmRect, Page, SCHEMA, Side, SizeMm, Styles, VAlign};

    /// A 240 × 300 mm book of `n` pages that starts on the left, the photo `k` over the
    /// first two, a caption on each.
    fn book(n: usize) -> ExportDoc {
        let page = |i: usize| {
            let at = MmRect { x: 10.0, y: 250.0, w: 100.0, h: 20.0 };
            let (align, valign) = (Align::Start, VAlign::Top);
            let mut items =
                vec![Item::Text { text: "Words".into(), role: TextRole::Caption, at, align, valign, style: None }];
            if i < 2 {
                let photo = MmRect { x: -240.0 * i as f64, y: 0.0, w: 480.0, h: 320.0 };
                items.push(Item::Image { key: "k".into(), clip: photo, photo });
            }
            Page {
                trim: SizeMm { w: 240.0, h: 300.0 },
                bleed: 3.0,
                side: if i.is_multiple_of(2) { Side::Left } else { Side::Right },
                number: Some(i as u32 + 1),
                cover: false,
                items,
            }
        };
        ExportDoc {
            schema: SCHEMA,
            title: String::new(),
            binding: Binding::Left,
            styles: Styles::of_book(240.0, 300.0),
            pages: (0..n).map(page).collect(),
        }
    }

    fn found(doc: &ExportDoc, how: Imposition, wide: u32) -> Vec<Problem> {
        let pixels = HashMap::from([("k".to_owned(), (wide, wide * 2 / 3))]);
        printed(doc, &impose::sheets(doc, how), &pixels, impose::print_run(doc, how).as_ref())
    }

    #[test]
    fn a_photo_is_as_sharp_as_the_size_it_prints_at() {
        let doc = book(4);
        // 480 mm wide at 2560 px: 135 ppi, said once though it is on two pages.
        let soft = found(&doc, Imposition::Spreads, 2560);
        assert_eq!(soft.len(), 1, "{soft:?}");
        assert_eq!((soft[0].level, soft[0].page), (Level::Note, Some(1)));
        assert!(soft[0].what.contains("135 ppi"), "{soft:?}");
        // The same two pages back to back are two prints of it.
        let mut turned = doc.clone();
        turned.pages[0].side = Side::Right;
        turned.pages[1].side = Side::Left;
        assert_eq!(found(&turned, Imposition::Spreads, 2560).len(), 2);
        // On A5 pages it is sharp (its captions, shrunk to A5, are another matter).
        let a5 = found(&doc, Imposition::Booklet, 2560);
        assert!(a5.iter().all(|p| !p.what.contains("ppi")), "{a5:?}");
        assert!(found(&doc, Imposition::Spreads, 6000).is_empty());
    }

    #[test]
    fn words_made_too_small_are_said_once() {
        let mut doc = book(4);
        doc.styles.caption.size_pt = 11.0;
        assert!(found(&doc, Imposition::Booklet, 6000).is_empty());
        let small = found(&doc, Imposition::BookletFour, 6000);
        assert_eq!(small.len(), 1, "{small:?}");
        // 100 mm of paper for a page of 240.
        assert!(small[0].what.starts_with("Captions print at 4.6 pt"), "{small:?}");
        assert_eq!(small[0].page, None);
    }

    #[test]
    fn a_booklet_too_thick_to_staple_is_a_warning() {
        let thick = |n, how| found(&book(n), how, 6000).iter().any(|p| p.what.contains("staple"));
        // The book starts on the left: a blank comes first.
        assert!(!thick(59, Imposition::Booklet) && thick(60, Imposition::Booklet));
        assert!(!thick(80, Imposition::OneUp));
    }
}
