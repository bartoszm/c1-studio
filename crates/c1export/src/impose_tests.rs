use super::*;
use crate::{SCHEMA, Styles};

const A5: SizeMm = SizeMm { w: 148.0, h: 210.0 };

fn doc_of(trim: SizeMm, sides: &[Side]) -> ExportDoc {
    let page = |side: &Side| Page { trim, bleed: 3.0, side: *side, number: None, cover: false, items: Vec::new() };
    ExportDoc {
        schema: SCHEMA,
        title: String::new(),
        binding: Binding::Left,
        styles: Styles::of_book(trim.w, trim.h),
        pages: sides.iter().map(page).collect(),
    }
}

fn doc(sides: &[Side]) -> ExportDoc {
    doc_of(A5, sides)
}

/// An A5 book of `n` pages, the first on the side `first`.
fn book(n: usize, first: Side, binding: Binding) -> ExportDoc {
    let other = if first == Side::Left { Side::Right } else { Side::Left };
    let sides: Vec<Side> = (0..n).map(|i| if i.is_multiple_of(2) { first } else { other }).collect();
    ExportDoc { binding, ..doc(&sides) }
}

/// [`book`] with a cover round it.
fn covered(n: usize, first: Side) -> ExportDoc {
    let mut doc = book(n, first, Binding::Left);
    let cover = |side| Page { trim: A5, bleed: 3.0, side, number: None, cover: true, items: Vec::new() };
    doc.pages.splice(0..0, [cover(Side::Right), cover(Side::Left)]);
    doc.pages.extend([cover(Side::Right), cover(Side::Left)]);
    doc
}

#[test]
fn a_cover_is_the_outer_sheet_of_a_booklet_and_blanks_go_inside_it() {
    let on = |doc: &ExportDoc, how: Imposition| sides(doc, how);
    // Four pages and the cover: the cover's back and front outside, its inner pages behind.
    let four = on(&covered(4, Side::Right), Imposition::Booklet);
    assert_eq!(four[0], [Some(7), Some(0)]);
    assert_eq!(four[1], [Some(1), Some(6)]);
    // Three pages lack one: before the inside of the back, not after the back.
    let three = covered(3, Side::Right);
    assert_eq!(on(&three, Imposition::Booklet)[..2], [[Some(6), Some(0)], [Some(1), Some(5)]]);
    let run = print_run(&three, Imposition::Booklet).unwrap();
    assert_eq!((run.papers, run.blanks_first, run.blanks_last), (2, 0, 1));
    // A book that starts on the left has its blank behind the front cover's leaf.
    let left = on(&covered(3, Side::Left), Imposition::Booklet);
    assert_eq!(left[2], [Some(4), None]);
    // Single pages: a leaf of the cover, the pages, a leaf of the cover.
    let leaves: Vec<Option<usize>> = on(&three, Imposition::OneUp).into_iter().flatten().collect();
    assert_eq!(leaves, [Some(0), Some(1), Some(2), Some(3), Some(4), None, Some(5), Some(6)]);
    // Open, its inner pages face the first page and the last.
    let open = sheets(&covered(4, Side::Right), Imposition::Spreads);
    let pages: Vec<Vec<usize>> = open.iter().map(|s| s.placed.iter().map(|p| p.page).collect()).collect();
    assert_eq!(pages, [vec![0], vec![1, 2], vec![3, 4], vec![5, 6], vec![7]]);
}

const PAPERS: [Paper; 4] = [Paper::A4, Paper::Letter, Paper::A3, Paper::Sra3];
const PAPER: [Imposition; 3] = [Imposition::OneUp, Imposition::Booklet, Imposition::BookletFour];

#[test]
fn singles_give_each_page_a_sheet_with_bleed_all_round() {
    let sheets = sheets(&doc(&[Side::Right, Side::Left]), Imposition::Singles);
    assert_eq!(sheets.len(), 2);
    assert_eq!(sheets[1].size, A5);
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

/// A leaf of the finished book: the pages on its front and its back, none for a blank.
type Leaf = [Option<usize>; 2];

/// The page whose middle is in the part of `sheet` from (`x0`, `y0`) to (`x1`, `y1`), in
/// fractions of the paper.
fn at(sheet: &Sheet, [x0, y0, x1, y1]: [f64; 4]) -> Option<usize> {
    let inside = |p: &&Placed| {
        let (x, y) = (p.x + A5.w * p.scale / 2.0, p.y + A5.h * p.scale / 2.0);
        (x0 * sheet.size.w..x1 * sheet.size.w).contains(&x) && (y0 * sheet.size.h..y1 * sheet.size.h).contains(&y)
    };
    let found: Vec<_> = sheet.placed.iter().filter(inside).collect();
    assert!(found.len() <= 1);
    found.first().map(|p| p.page)
}

/// Prints `doc` on paper, turns each paper over sideways, cuts, stacks, folds and reads the
/// leaves in order, as one does by hand. Turned over, what was at the right is at the left.
fn made(doc: &ExportDoc, how: impl Into<Setup>) -> Vec<Leaf> {
    let how = how.into();
    let layout = how.layout;
    let sides = sheets(doc, how);
    assert_eq!(sides.len() % 2, 0, "every paper has a front and a back");
    let whole = [0.0, 0.0, 1.0, 1.0];
    if layout == Imposition::OneUp {
        return sides.chunks(2).map(|p| [at(&p[0], whole), at(&p[1], whole)]).collect();
    }
    let rows: &[[f64; 2]] = if layout == Imposition::Booklet { &[[0.0, 1.0]] } else { &[[0.0, 0.5], [0.5, 1.0]] };
    // The cut makes a stack of each row; the upper goes on the lower.
    let mut stack: Vec<[Leaf; 2]> = Vec::new();
    for [y0, y1] in rows {
        for paper in sides.chunks(2) {
            let half = |s: &Sheet, x0: f64| at(s, [x0, *y0, x0 + 0.5, *y1]);
            let (front, back) = (&paper[0], &paper[1]);
            // Folded with the front outside: its right half is a leaf with the back's left
            // half behind it, and its left half is the last leaf's back.
            stack.push([[half(front, 0.5), half(back, 0.0)], [half(back, 0.5), half(front, 0.0)]]);
        }
    }
    // A cover printed apart goes round the rest: it is never cut.
    if let [front, back] = cover_sheets(doc, how).as_slice() {
        let half = |s: &Sheet, x0: f64| at(s, [x0, 0.0, x0 + 0.5, 1.0]);
        stack.insert(0, [[half(front, 0.5), half(back, 0.0)], [half(back, 0.5), half(front, 0.0)]]);
    }
    let mut leaves: Vec<Leaf> = stack.iter().map(|s| s[0]).chain(stack.iter().rev().map(|s| s[1])).collect();
    if doc.binding == Binding::Right {
        // Read from the other end: the leaves turn the other way.
        leaves.reverse();
        leaves.iter_mut().for_each(|l| l.reverse());
    }
    leaves
}

#[test]
fn printed_cut_and_folded_the_pages_are_in_order() {
    let books = [
        (Side::Right, Binding::Left),
        (Side::Left, Binding::Left),
        (Side::Left, Binding::Right),
        (Side::Right, Binding::Right),
    ];
    for layout in PAPER {
        for (first, binding) in books {
            for n in 1..=100 {
                let doc = book(n, first, binding);
                let read: Vec<Option<usize>> = made(&doc, layout).into_iter().flatten().collect();
                let pages: Vec<usize> = read.iter().flatten().copied().collect();
                assert_eq!(pages, (0..n).collect::<Vec<_>>(), "{layout:?} of {n} from {first:?}, {binding:?}");
                // The first page is the front of a leaf, unless the book has it facing one.
                let faces = (first == Side::Left) == (binding == Binding::Left);
                let run = print_run(&doc, layout).unwrap();
                assert_eq!(run.blanks_first, usize::from(faces));
                assert_eq!(read.iter().position(|p| *p == Some(0)), Some(run.blanks_first));
                assert_eq!(run.papers * 2, sheets(&doc, layout).len());
            }
        }
    }
}

#[test]
fn facing_pages_stay_facing_in_a_booklet_that_starts_on_the_left() {
    let leaves = made(&book(6, Side::Left, Binding::Left), Imposition::Booklet);
    let open: Vec<(Option<usize>, Option<usize>)> = leaves.windows(2).map(|w| (w[0][1], w[1][0])).collect();
    assert_eq!(open, [(Some(0), Some(1)), (Some(2), Some(3)), (Some(4), Some(5))]);
}

#[test]
fn a_booklet_of_eight_pages_is_two_papers_or_one() {
    let book = book(8, Side::Right, Binding::Left);
    let numbers = |layout: Imposition| -> Vec<Vec<usize>> {
        sheets(&book, layout).iter().map(|s| s.placed.iter().map(|p| p.page + 1).collect()).collect()
    };
    assert_eq!(numbers(Imposition::Booklet), [vec![8, 1], vec![2, 7], vec![6, 3], vec![4, 5]]);
    assert_eq!(numbers(Imposition::BookletFour), [vec![8, 1, 6, 3], vec![2, 7, 4, 5]]);
    let two = print_run(&book, Imposition::Booklet).unwrap();
    assert_eq!((two.papers, two.flip, two.folded, two.blanks_last), (2, Flip::Short, 2, 0));
    let four = print_run(&book, Imposition::BookletFour).unwrap();
    assert_eq!((four.papers, four.flip, four.folded, four.spare_half), (1, Flip::Long, 2, false));
}

#[test]
fn blanks_and_a_spare_half_are_counted() {
    let run = |n, layout: Imposition| print_run(&book(n, Side::Right, Binding::Left), layout);
    let two = run(93, Imposition::Booklet).unwrap();
    assert_eq!((two.papers, two.folded, two.blanks_first, two.blanks_last), (24, 24, 0, 3));
    let four = run(10, Imposition::BookletFour).unwrap();
    assert_eq!((four.papers, four.folded, four.blanks_last, four.spare_half), (2, 3, 2, true));
    let one = run(3, Imposition::OneUp).unwrap();
    assert_eq!((one.papers, one.folded, one.blanks_last), (2, 0, 0), "the last back is empty, no page added");
    assert!(run(3, Imposition::Spreads).is_none());
    assert!(run(0, Imposition::Booklet).is_none());
    assert!(sheets(&book(0, Side::Right, Binding::Left), Imposition::Booklet).is_empty());
}

#[test]
fn pages_fit_the_paper_whole_and_meet_in_the_fold() {
    use Side::{Left, Right};
    let shapes = [A5, SizeMm { w: 240.0, h: 300.0 }, SizeMm { w: 300.0, h: 210.0 }, SizeMm { w: 90.0, h: 90.0 }];
    for trim in shapes {
        let doc = doc_of(trim, &[Right, Left, Right, Left, Right, Left]);
        for layout in PAPER {
            for clear_edge in [true, false] {
                let edge = if clear_edge { CLEAR_MM } else { 0.0 };
                for sheet in
                    PAPERS.iter().flat_map(|paper| sheets(&doc, Setup { paper: *paper, clear_edge, ..layout.into() }))
                {
                    assert_eq!(sheet.bleed, 0.0);
                    for p in &sheet.placed {
                        let page = MmRect { x: p.x, y: p.y, w: trim.w * p.scale, h: trim.h * p.scale };
                        assert!(p.scale <= 1.0, "never enlarged");
                        assert!(page.x >= edge - 1e-6 && page.y >= edge - 1e-6, "{layout:?} of {trim:?}");
                        assert!(page.right() <= sheet.size.w - edge + 1e-6, "{layout:?} of {trim:?}");
                        assert!(page.bottom() <= sheet.size.h - edge + 1e-6, "{layout:?} of {trim:?}");
                        // All of the page shows.
                        assert!(p.clip.x <= page.x + 1e-6 && p.clip.right() >= page.right() - 1e-6);
                        assert!(p.clip.y <= page.y + 1e-6 && p.clip.bottom() >= page.bottom() - 1e-6);
                        let fold = sheet.size.w / 2.0;
                        assert!(
                            layout == Imposition::OneUp
                                || (page.x - fold).abs() < 1e-6
                                || (page.right() - fold).abs() < 1e-6
                        );
                    }
                    for (i, a) in sheet.placed.iter().enumerate() {
                        assert!(sheet.placed[i + 1..].iter().all(|b| a.clip.within(&b.clip).is_none()), "{layout:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn at_full_size_an_a5_page_keeps_its_size_and_its_photos_reach_the_edge() {
    let doc = book(4, Side::Right, Binding::Left);
    let full = Setup { clear_edge: false, ..Imposition::Booklet.into() };
    let front = &sheets(&doc, full)[0];
    assert!(front.placed.iter().all(|p| p.scale == 1.0));
    // A4 is a millimetre wider than two A5 pages: what bleeds goes on to the paper's edge.
    assert_eq!(front.placed[0].clip, MmRect { x: 0.0, y: 0.0, w: 148.5, h: 210.0 });
    let clear = &sheets(&doc, Imposition::Booklet)[0];
    assert!((clear.placed[0].scale - 200.0 / 210.0).abs() < 1e-9);
    assert!((clear.placed[0].clip.w - 148.0 * 200.0 / 210.0).abs() < 1e-9, "cut at the page's own edge");
}

#[test]
fn the_cut_and_the_fold_are_marked_on_the_front_off_the_pages() {
    let doc = book(8, Side::Right, Binding::Left);
    let sides = sheets(&doc, Imposition::BookletFour);
    assert!(sides[1].marks.is_empty());
    let of = |kind| sides[0].marks.iter().filter(|m| m.kind == kind).map(|m| m.line).collect::<Vec<_>>();
    assert_eq!(of(MarkKind::Cut), [MmRect { x: 0.0, y: 148.5, w: 210.0, h: 0.0 }]);
    let folds = of(MarkKind::Fold);
    assert_eq!(folds.len(), 4);
    for fold in folds {
        assert_eq!(fold.x, 105.0);
        let clear = |p: &Placed| fold.bottom() < p.y || fold.y > p.y + A5.h * p.scale;
        assert!(sides[0].placed.iter().all(clear), "{fold:?}");
    }
    assert!(sheets(&doc, Imposition::Spreads).iter().all(|s| s.marks.is_empty()));
}

#[test]
fn a_cover_printed_apart_goes_round_the_rest() {
    for layout in [Imposition::Booklet, Imposition::BookletFour] {
        for binding in [Binding::Left, Binding::Right] {
            for n in 1..=100 {
                let first = if binding == Binding::Left { Side::Right } else { Side::Left };
                let doc = ExportDoc { binding, ..covered(n, first) };
                let apart = Setup { cover_apart: true, ..layout.into() };
                let read: Vec<usize> = made(&doc, apart).into_iter().flatten().flatten().collect();
                assert_eq!(read, (0..n + 4).collect::<Vec<_>>(), "{layout:?} of {n}, {binding:?}");
                // Taken out of the booklet, it leaves the leaves as they were. (Four on a side,
                // the half left empty by the cut comes or goes with it.)
                if layout == Imposition::Booklet {
                    assert_eq!(made(&doc, apart), made(&doc, layout), "{n}, {binding:?}");
                }
                let run = print_run(&doc, apart).unwrap();
                assert_eq!(run.papers * 2, sheets(&doc, apart).len());
                assert_eq!((run.folded, run.cover), (n.div_ceil(4) + 1, Some(Flip::Short)));
                let inside = sheets(&doc, apart);
                assert!(inside.iter().flat_map(|s| &s.placed).all(|p| !doc.pages[p.page].cover));
            }
        }
    }
}

#[test]
fn a_cover_apart_is_as_large_as_the_pages_inside_it() {
    let doc = covered(8, Side::Right);
    for paper in PAPERS {
        for layout in [Imposition::Booklet, Imposition::BookletFour] {
            let how = Setup { paper, cover_apart: true, ..layout.into() };
            let cover = cover_sheets(&doc, how);
            assert_eq!(cover.len(), 2);
            let inside = sheets(&doc, how)[0].placed[0].scale;
            assert!(cover.iter().flat_map(|s| &s.placed).all(|p| p.scale == inside), "{layout:?} on {paper:?}");
        }
    }
}

#[test]
fn only_a_booklet_with_a_cover_has_it_apart() {
    let apart = |layout: Imposition| Setup { cover_apart: true, ..layout.into() };
    let plain = book(8, Side::Right, Binding::Left);
    let cover_only = covered(0, Side::Right);
    let doc = covered(8, Side::Right);
    let cases = [
        (&plain, Imposition::Booklet),
        (&cover_only, Imposition::Booklet),
        (&doc, Imposition::OneUp),
        (&doc, Imposition::Spreads),
        (&doc, Imposition::Singles),
    ];
    for (doc, layout) in cases {
        assert!(cover_sheets(doc, apart(layout)).is_empty(), "{layout:?}");
        assert_eq!(sheets(doc, apart(layout)), sheets(doc, layout), "{layout:?}");
        assert_eq!(print_run(doc, apart(layout)), print_run(doc, layout), "{layout:?}");
    }
}

#[test]
fn a5_keeps_its_size_on_a_copy_shops_paper() {
    let doc = book(8, Side::Right, Binding::Left);
    for (paper, layout) in
        [(Paper::A3, Imposition::Booklet), (Paper::Sra3, Imposition::Booklet), (Paper::Sra3, Imposition::BookletFour)]
    {
        let run = print_run(&doc, Setup { paper, ..layout.into() }).unwrap();
        assert_eq!((run.scale, run.paper), (1.0, paper), "{layout:?} on {paper:?}");
    }
}
