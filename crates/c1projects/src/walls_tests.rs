//! Tests of an exhibition's walls: arrangements, the flow across walls, pins and actions.

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};

use super::*;
use crate::edition::apply;
use crate::history::Document;
use crate::{Op, PhotoRef, Section, SectionId, Slot};

/// A version of chapters of so many photo slots each (keys `c<i>p<j>`).
fn story(chapters: &[usize]) -> Doc {
    let mut doc = Doc::default();
    for (c, n) in chapters.iter().enumerate() {
        let slots = (0..*n)
            .map(|j| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("c{c}p{j}")), note: String::new() })
            .collect();
        doc.sequence.sections.push(Section {
            id: SectionId::new(),
            title: format!("Chapter {c}"),
            note: String::new(),
            slots,
        });
    }
    doc.pool = doc
        .sequence
        .slots()
        .flat_map(|s| s.kind.keys().map(str::to_owned).collect::<Vec<_>>())
        .map(|key| crate::PoolEntry { photo: PhotoRef { name: key.clone(), key }, note: String::new() })
        .collect();
    doc
}

/// Every photo of `doc` 3:2 wide.
fn wide(doc: &Doc) -> HashMap<String, (u32, u32)> {
    doc.sequence.slots().flat_map(|s| s.kind.keys().map(|k| (k.to_owned(), (3000, 2000))).collect::<Vec<_>>()).collect()
}

fn ids(doc: &Doc) -> Vec<SlotId> {
    doc.sequence.slots().map(|s| s.id).collect()
}

/// An exhibition of `doc` on walls of these widths (3 m high), chapters running on.
fn hung(doc: &Doc, widths: &[u32]) -> Edition {
    let mut e = Edition::walls(VersionId::new());
    let Layout::Walls(w) = &mut e.layout else { unreachable!() };
    w.walls = widths
        .iter()
        .enumerate()
        .map(|(i, &width_mm)| Wall { id: WallId::new(), name: format!("Wall {}", i + 1), width_mm, ..Wall::default() })
        .collect();
    w.hang.chapter_start = WallStart::Continue;
    let _ = doc;
    e
}

/// A frame of the show's own: `w_mm` × `h_mm` glass, turned with the photo or not.
fn show_frame(w_mm: u32, h_mm: u32, turns: bool, mat_mm: u32, fit: Fit) -> ShowFrame {
    ShowFrame {
        frame: FrameType {
            id: crate::frames::FrameTypeId::new(),
            name: format!("{w_mm}x{h_mm}"),
            size: crate::frames::FrameSize::Exact { w_mm, h_mm, turns },
            mat_mm,
            face_mm: 20,
            fit,
            outer: false,
        },
        from: None,
    }
}

fn counts(laid: &WallsLayout) -> Vec<usize> {
    laid.walls.iter().map(|w| w.prints.len()).collect()
}

fn wall_ids(e: &Edition) -> Vec<WallId> {
    e.as_walls().unwrap().walls.iter().map(|w| w.id).collect()
}

fn act(e: &mut Edition, doc: &Doc, actions: &[Action]) -> Vec<EditionOp> {
    let ops = plan(e, doc, &wide(doc), actions).unwrap();
    apply(e, &ops).unwrap();
    ops
}

use crate::edition::Layout;

#[test]
fn a_new_exhibition_reads_back_and_one_of_a_newer_kind_is_read_only() {
    let e = Edition::walls(VersionId::new());
    assert_eq!(e.kind(), crate::edition::EditionKind::Walls);
    assert_eq!(e.as_walls().unwrap().walls.len(), 2);
    assert!(e.unreadable().is_none());
    let back: Edition = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(back, e);
    let bare: Edition = serde_json::from_str(r#"{"layout":{"type":"walls"}}"#).unwrap();
    assert_eq!(bare.as_walls().unwrap().hang, Hang::default());
    for newer in [
        r#"{"layout":{"type":"walls","walls":[{"arrange":{"kind":{"type":"salon"}}}]}}"#,
        r#"{"layout":{"type":"walls","hang":{"frame":{"type":"oval"}}}}"#,
        r#"{"layout":{"type":"walls","hang":{"chapter_start":"spiral"}}}"#,
        r#"{"layout":{"type":"walls","inserts":[{"kind":"text"}]}}"#,
        r#"{"layout":{"type":"walls","frames":[{"frame":{"id":"00000000-0000-0000-0000-000000000009","name":"o","size":{"type":"oval"}}}]}}"#,
        r#"{"layout":{"type":"walls","prints":{"00000000-0000-0000-0000-000000000001":{"fit":"stretch"}}}}"#,
    ] {
        let e: Edition = serde_json::from_str(newer).unwrap();
        assert!(e.unreadable().is_some(), "{newer}");
    }
    let op: EditionOp = serde_json::from_str(r#"{"op":"set_hang","hang":{"chapter_start":"spiral"}}"#).unwrap();
    assert!(!op.is_known());
    // A book's change is refused on walls, and an exhibition's on a book.
    let mut book = Edition::book(VersionId::new());
    assert!(apply(&mut book, &[EditionOp::UnpinWall { wall: WallId::new() }]).is_err());
    let mut walls = Edition::walls(VersionId::new());
    assert!(apply(&mut walls, &[EditionOp::TakeLayout]).is_err());
}

#[test]
fn a_row_hangs_on_the_centre_line_centred_across_with_mats_cut_to_the_photo() {
    let doc = story(&[3]);
    let e = hung(&doc, &[5000]);
    let mut shapes = wide(&doc);
    shapes.insert("c0p1".into(), (2000, 3000));
    let laid = layout(&e, &doc, &shapes);
    let w = &laid.walls[0];
    assert_eq!(w.prints.len(), 3);
    let face = 20.0;
    // A new show's 50×70 frame is its outer edge, the face inside it, and turns with the photo.
    assert_eq!((w.prints[0].frame.w, w.prints[0].frame.h), (700.0, 500.0));
    assert_eq!(w.prints[0].glass, [700.0 - 2.0 * face, 500.0 - 2.0 * face]);
    assert_eq!(w.prints[1].glass, [500.0 - 2.0 * face, 700.0 - 2.0 * face]);
    // Centres on the line 145 cm from the floor of a 3 m wall.
    for p in &w.prints {
        assert!((p.frame.y + p.frame.h / 2.0 - (3000.0 - 1450.0)).abs() < 1e-6);
        let o = p.opening;
        assert!((o.w / o.h - if p.glass[0] > p.glass[1] { 1.5 } else { 2.0 / 3.0 }).abs() < 1e-9);
        // The mat is at least 5 cm on every side, and the photo is centred in the glass.
        let (gx, gy) = (p.frame.x + face, p.frame.y + face);
        assert!(o.x - gx >= 50.0 - 1e-9 && o.y - gy >= 50.0 - 1e-9);
        assert!(((o.x - gx) - (gx + p.glass[0] - o.x - o.w)).abs() < 1e-9);
    }
    // Centred across, 8 cm apart.
    let (left, right) = (w.prints[0].frame.x, w.prints[2].frame.x + w.prints[2].frame.w);
    assert!((left - (5000.0 - right)).abs() < 1e-6);
    assert!((w.prints[1].frame.x - (w.prints[0].frame.x + w.prints[0].frame.w) - 80.0).abs() < 1e-6);
    assert!(w.over_w < 0.0 && w.over_h < 0.0);
    // A frame of the print's own, not turned, is as given; one an earlier build gave whose
    // mat leaves no room says so.
    let mut e = e;
    let given = show_frame(400, 900, false, 50, Fit::Fit);
    act(
        &mut e,
        &doc,
        &[
            Action::AddFrame { frame: given.clone() },
            Action::SetPrintFrame { slots: vec![ids(&doc)[0]], frame: Some(given.frame.id) },
        ],
    );
    apply(
        &mut e,
        &[EditionOp::SetPrintSize { slot: ids(&doc)[2], size: Some(PrintSize::Custom { w_mm: 90, h_mm: 90 }) }],
    )
    .unwrap();
    let laid = layout(&e, &doc, &shapes);
    assert_eq!(laid.walls[0].prints[0].glass, [400.0, 900.0]);
    assert!(laid.walls[0].prints[0].own_frame && laid.walls[0].prints[0].frame_id == given.frame.id);
    assert!(laid.walls[0].prints[2].too_small);
    // An unknown shape is taken as 3:2, and said to be.
    let laid = layout(&e, &doc, &HashMap::new());
    assert!(laid.walls[0].prints.iter().all(|p| !p.shape_known));
}

#[test]
fn rows_split_in_order_as_evenly_as_any_split_can() {
    let mut rng = SmallRng::seed_from_u64(7);
    for _ in 0..300 {
        let m = rng.random_range(1..9usize);
        let n = rng.random_range(1..5usize);
        let widths: Vec<f64> = (0..m).map(|_| rng.random_range(30..120u32) as f64 * 10.0).collect();
        let rows = balanced(&widths, n, 80.0);
        assert_eq!(rows.iter().map(|r| r.len()).sum::<usize>(), m);
        assert!(rows.windows(2).all(|p| p[0].end == p[1].start) && rows[0].start == 0);
        let width = |r: &std::ops::Range<usize>| widths[r.clone()].iter().sum::<f64>() + 80.0 * (r.len() as f64 - 1.0);
        let got = rows.iter().map(width).fold(0.0, f64::max);
        // Every way of cutting into at most n rows, by brute force.
        let mut best = f64::INFINITY;
        for mask in 0u32..(1 << (m - 1)) {
            if mask.count_ones() as usize >= n {
                continue;
            }
            let (mut start, mut widest) = (0, 0.0f64);
            for i in 0..m {
                if i == m - 1 || mask & (1 << i) != 0 {
                    widest = widest.max(width(&(start..i + 1)));
                    start = i + 1;
                }
            }
            best = best.min(widest);
        }
        assert!((got - best).abs() < 1e-9, "{widths:?} in {n}: {got} vs {best}");
    }
}

#[test]
fn rows_grids_and_symmetric_walls_stack_and_mirror() {
    let doc = story(&[6]);
    let mut e = hung(&doc, &[5000]);
    let wall = wall_ids(&e)[0];
    let set = |e: &mut Edition, kind: ArrangeKind| {
        act(
            e,
            &doc,
            &[Action::SetWall {
                wall,
                name: "W".into(),
                width_mm: 5000,
                height_mm: 3000,
                arrange: Arrange { kind, ..Arrange::default() },
            }],
        );
        layout(e, &doc, &wide(&doc))
    };
    let tops = |laid: &WallsLayout| {
        let mut ys: Vec<i64> = laid.walls[0].prints.iter().map(|p| p.frame.y.round() as i64).collect();
        ys.dedup();
        ys
    };
    let laid = set(&mut e, ArrangeKind::Rows { n: 2 });
    assert_eq!(counts(&laid), [6]);
    assert_eq!(tops(&laid).len(), 2);
    // The two rows are centred together on the line.
    let p = &laid.walls[0].prints;
    let mid = (p[0].frame.y + p[5].frame.y + p[5].frame.h) / 2.0;
    assert!((mid - 1550.0).abs() < 1e-6);
    let laid = set(&mut e, ArrangeKind::Grid { cols: 4 });
    assert_eq!(tops(&laid).len(), 2);
    assert_eq!(laid.walls[0].prints[4].frame.x, laid.walls[0].prints[0].frame.x);
    // Symmetric: each print as far from the middle as its mirror.
    let mut shapes = wide(&doc);
    shapes.insert("c0p0".into(), (2000, 3000));
    act(
        &mut e,
        &doc,
        &[Action::SetWall {
            wall,
            name: "W".into(),
            width_mm: 6000,
            height_mm: 3000,
            arrange: Arrange { kind: ArrangeKind::Symmetric, ..Arrange::default() },
        }],
    );
    let laid = layout(&e, &doc, &shapes);
    let p = &laid.walls[0].prints;
    let centre = |r: &MmRect| r.x + r.w / 2.0;
    assert!(((centre(&p[0].frame) + centre(&p[5].frame)) / 2.0 - 3000.0).abs() < 1e-6);
    assert!(((centre(&p[1].frame) + centre(&p[4].frame)) / 2.0 - 3000.0).abs() < 1e-6);
}

#[test]
fn prints_flow_across_the_walls_and_what_has_no_room_is_listed() {
    // A 5 m wall keeps 4.4 m for 74 cm frames 8 cm apart: five a wall.
    let doc = story(&[12]);
    let e = hung(&doc, &[5000, 5000]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(counts(&laid), [5, 5]);
    assert_eq!(laid.unplaced.len(), 2);
    assert!(laid.unplaced.iter().all(|u| u.why == NoWall::NoRoom));
    let numbers: Vec<u32> = laid.walls.iter().flat_map(|w| w.prints.iter().map(|p| p.number)).collect();
    assert_eq!(numbers, (1..=10).collect::<Vec<_>>());
    // Chapters on new walls.
    let doc = story(&[3, 3]);
    let mut e = hung(&doc, &[5000, 5000]);
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [5, 1]);
    let mut hang = e.as_walls().unwrap().hang;
    hang.chapter_start = WallStart::NewWall;
    act(&mut e, &doc, &[Action::SetHang { hang }]);
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [3, 3]);
    // A break of its own, and a pause in the story, start a wall too.
    let doc = story(&[6]);
    let mut e = hung(&doc, &[5000, 5000, 5000]);
    act(&mut e, &doc, &[Action::BreakAfter { slot: ids(&doc)[1] }]);
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [2, 4, 0]);
    let mut paused = doc.clone();
    let pause = Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind: PlaceholderKind::Pause, label: String::new() },
        note: String::new(),
    };
    paused.sequence.sections[0].slots.insert(4, pause);
    assert_eq!(counts(&layout(&e, &paused, &wide(&doc))), [2, 2, 2]);
    // Slots left out hang nowhere, and are not listed.
    act(&mut e, &doc, &[Action::LeaveOut { slots: ids(&doc)[..2].to_vec() }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(counts(&laid), [4, 0, 0]);
    assert!(laid.unplaced.is_empty());
}

#[test]
fn a_pinned_wall_keeps_its_prints_and_holds_back_the_flow_before_it() {
    let doc = story(&[12]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[5000, 5000, 5000]);
    let w = wall_ids(&e);
    // Wall 2 keeps prints 8 and 9 of the story.
    apply(&mut e, &[EditionOp::PinWall { wall: w[1], slots: vec![s[7], s[8]] }]).unwrap();
    let laid = layout(&e, &doc, &wide(&doc));
    let on = |laid: &WallsLayout, i: usize| laid.walls[i].prints.iter().map(|p| p.slot).collect::<Vec<_>>();
    assert_eq!(on(&laid, 0), s[..5]);
    assert_eq!(on(&laid, 1), [s[7], s[8]]);
    assert_eq!(on(&laid, 2), [s[9], s[10], s[11]]);
    // Prints 6 and 7 come before it, with no room on the walls before it.
    let before: Vec<(SlotId, NoWall)> = laid.unplaced.iter().map(|u| (u.slot, u.why)).collect();
    assert_eq!(before, [(s[5], NoWall::BeforePinned), (s[6], NoWall::BeforePinned)]);
    assert!(laid.walls[1].pinned && laid.walls[1].review.is_empty());
    // A slot of it moved away in the story: it keeps it, and wants looking at.
    let mut moved = doc.clone();
    crate::apply(&mut moved, &[Op::MoveSlots { ids: vec![s[8]], section: doc.sequence.sections[0].id, after: None }])
        .unwrap();
    let laid = layout(&e, &moved, &wide(&doc));
    assert_eq!(on(&laid, 1), [s[7], s[8]]);
    assert!(laid.walls[1].review.contains(&Why::Moved));
    // Its slots all left out: it holds nothing back, and says why.
    act(&mut e, &doc, &[Action::LeaveOut { slots: vec![s[7], s[8]] }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(counts(&laid), [5, 0, 5]);
    assert!(laid.walls[1].review.contains(&Why::Missing));
    // Reset: laid out from the story again.
    act(&mut e, &doc, &[Action::ResetWall { wall: w[1] }]);
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [5, 5, 0]);
}

#[test]
fn a_print_moved_by_hand_pins_its_wall_and_keeps_its_offset() {
    let doc = story(&[3]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[5000]);
    let w = wall_ids(&e)[0];
    let before = layout(&e, &doc, &wide(&doc));
    let ops = act(&mut e, &doc, &[Action::MovePrint { wall: w, slot: s[1], offset: [120, -40] }]);
    assert!(matches!(ops[0], EditionOp::PinWall { .. }));
    let laid = layout(&e, &doc, &wide(&doc));
    let p = &laid.walls[0].prints[1];
    assert_eq!(p.offset, [120, -40]);
    assert_eq!(p.base, before.walls[0].prints[1].base);
    assert_eq!(p.frame.x, p.base.x + 120.0);
    // Moved again: no second pin; back to nothing drops the offset.
    let ops = act(&mut e, &doc, &[Action::MovePrint { wall: w, slot: s[1], offset: [0, 0] }]);
    assert_eq!(ops, [EditionOp::SetOffset { wall: w, slot: s[1], offset: None }]);
    assert!(plan(&e, &doc, &wide(&doc), &[Action::ResetPrint { wall: w, slot: s[1] }]).is_err());
    // Moved off the wall's clear room: it says so.
    act(&mut e, &doc, &[Action::MovePrint { wall: w, slot: s[0], offset: [-2000, 0] }]);
    assert!(layout(&e, &doc, &wide(&doc)).walls[0].prints[0].off_wall);
    // The two ops of a first drag and the nudges after it join one revision.
    let first = [
        EditionOp::PinWall { wall: w, slots: s.clone() },
        EditionOp::SetOffset { wall: w, slot: s[2], offset: Some([1, 0]) },
    ];
    let then = [EditionOp::SetOffset { wall: w, slot: s[2], offset: Some([2, 0]) }];
    assert_eq!(crate::history::scoped::<Edition>("print", &first), crate::history::scoped::<Edition>("print", &then));
}

#[test]
fn prints_trade_places_in_the_order_and_on_their_walls_and_that_can_go_to_the_story() {
    let doc = story(&[8]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[5000, 5000]);
    let w = wall_ids(&e);
    // On one wall.
    act(&mut e, &doc, &[Action::SwapPrints { a: s[0], b: s[2] }]);
    let order: Vec<SlotId> = overlay::effective(&e, &doc).into_iter().map(|p| p.0).collect();
    assert_eq!(order[..3], [s[2], s[1], s[0]]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(laid.walls[0].prints.iter().map(|p| p.slot).take(3).collect::<Vec<_>>(), [s[2], s[1], s[0]]);
    assert!(laid.walls[0].pinned && !laid.walls[1].pinned);
    // Across walls: both pinned, each with the other's print.
    act(&mut e, &doc, &[Action::SwapPrints { a: s[4], b: s[5] }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert!(laid.walls[0].prints.iter().any(|p| p.slot == s[5]));
    assert_eq!(laid.walls[1].prints[0].slot, s[4]);
    assert!(laid.walls[1].pinned);
    // A step trades with the neighbour.
    act(&mut e, &doc, &[Action::Step { slot: s[6], by: 1 }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(laid.walls[1].prints.iter().map(|p| p.slot).collect::<Vec<_>>(), [s[4], s[7], s[6]]);
    // The order is a change against the story, and goes there.
    let changes = overlay::changes(&e, &doc);
    let moved = changes.iter().find(|c| matches!(c, Change::Moved { .. })).unwrap().clone();
    let (story_ops, own) = overlay::apply_to_story(&e, &doc, &moved).unwrap();
    let mut after = doc.clone();
    crate::apply(&mut after, &story_ops).unwrap();
    let mut mine = e.clone();
    apply(&mut mine, &own).unwrap();
    let was: Vec<SlotId> = overlay::effective(&e, &doc).into_iter().map(|p| p.0).collect();
    assert_eq!(overlay::effective(&mine, &after).into_iter().map(|p| p.0).collect::<Vec<_>>(), was);
    // Both walls pinned already: traded all the same, and stepped across too.
    assert!(laid.walls[0].pinned && laid.walls[1].pinned);
    act(&mut e, &doc, &[Action::SwapPrints { a: s[0], b: s[7] }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert!(laid.walls[0].prints.iter().any(|p| p.slot == s[7]));
    assert!(laid.walls[1].prints.iter().any(|p| p.slot == s[0]));
    let last = laid.walls[0].prints.last().unwrap().slot;
    act(&mut e, &doc, &[Action::Step { slot: last, by: 1 }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert!(laid.walls[1].prints.iter().any(|p| p.slot == last));
    // An offset past any wall is refused, the least i32 too.
    let far = [EditionOp::SetOffset { wall: w[0], slot: laid.walls[0].prints[0].slot, offset: Some([i32::MIN, 0]) }];
    assert!(apply(&mut e.clone(), &far).is_err());
    // An offset of a print traded on its own wall goes.
    act(&mut e, &doc, &[Action::MovePrint { wall: w[0], slot: s[1], offset: [10, 10] }]);
    act(&mut e, &doc, &[Action::SwapPrints { a: s[1], b: s[3] }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert!(laid.walls[0].prints.iter().all(|p| p.offset == [0, 0]));
}

#[test]
fn a_break_moves_to_a_neighbour_when_its_slot_leaves_the_story() {
    let doc = story(&[6]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[5000, 5000]);
    act(&mut e, &doc, &[Action::BreakAfter { slot: s[2] }]);
    assert!(plan(&e, &doc, &wide(&doc), &[Action::BreakAfter { slot: s[2] }]).is_err());
    let mut after = doc.clone();
    crate::apply(&mut after, &[Op::RemoveSlots { ids: vec![s[2]] }]).unwrap();
    let ops = overlay::reanchor(&e, &doc, &after);
    assert_eq!(ops.len(), 1);
    apply(&mut e, &ops).unwrap();
    assert_eq!(counts(&layout(&e, &after, &wide(&doc))), [2, 3]);
    // It shows among the changes against the story, and the story is followed again.
    let change = overlay::changes(&e, &after).into_iter().find(|c| matches!(c, Change::Insert { .. })).unwrap();
    act(&mut e, &after, &[Action::FollowStory { change }]);
    assert_eq!(counts(&layout(&e, &after, &wide(&doc))), [5, 0]);
    // An exhibition takes breaks only.
    let page =
        Insert { id: InsertId::new(), kind: InsertKind::Blank, anchor: s[0], place: Place::After, text: String::new() };
    assert!(apply(&mut e, &[EditionOp::Insert { insert: page, before: None }]).is_err());
}

#[test]
fn walls_are_added_moved_resized_and_taken_away() {
    let doc = story(&[12]);
    let mut e = hung(&doc, &[5000]);
    let first = wall_ids(&e)[0];
    act(
        &mut e,
        &doc,
        &[Action::AddWall { before: Some(first), name: " Entrance ".into(), width_mm: 3000, height_mm: 3000 }],
    );
    let w = wall_ids(&e);
    assert_eq!(w[1], first);
    assert_eq!(e.as_walls().unwrap().walls[0].name, "Entrance");
    // 3 m keeps 2.4 m: three frames.
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [3, 5]);
    act(&mut e, &doc, &[Action::MoveWall { wall: w[0], before: None }]);
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [5, 3]);
    let bad =
        Action::SetWall { wall: first, name: "x".into(), width_mm: 100, height_mm: 3000, arrange: Arrange::default() };
    assert!(plan(&e, &doc, &wide(&doc), &[bad]).is_err());
    act(&mut e, &doc, &[Action::RemoveWall { wall: first }]);
    assert_eq!(counts(&layout(&e, &doc, &wide(&doc))), [3]);
    assert_eq!(layout(&e, &doc, &wide(&doc)).unplaced.len(), 9);
}

#[test]
fn photos_dropped_on_a_pinned_wall_hang_on_it_where_dropped() {
    let mut doc = story(&[4]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[5000, 5000]);
    let w = wall_ids(&e);
    // Wall 1 pinned with prints 1 and 2; a new photo goes into the story after print 1.
    apply(&mut e, &[EditionOp::PinWall { wall: w[0], slots: vec![s[0], s[1]] }]).unwrap();
    let new = Slot { id: SlotId::new(), kind: SlotKind::photo("new".to_owned()), note: String::new() };
    let section = doc.sequence.sections[0].id;
    let photos = vec![PhotoRef { key: "new".to_owned(), name: "new".to_owned() }];
    crate::apply(
        &mut doc,
        &[Op::AddPhotos { photos }, Op::InsertSlots { section, after: Some(s[0]), slots: vec![new.clone()] }],
    )
    .unwrap();
    let mut shapes = wide(&doc);
    shapes.insert("new".to_owned(), (3000, 2000));
    // Not kept by the pinned wall, it flows on past it.
    assert!(!layout(&e, &doc, &shapes).walls[0].prints.iter().any(|p| p.slot == new.id));
    let hang = Action::HangOn { wall: w[0], slots: vec![new.id], anchor: Some(s[0]), place: Place::After };
    let ops = plan(&e, &doc, &shapes, std::slice::from_ref(&hang)).unwrap();
    assert_eq!(ops, [EditionOp::PinWall { wall: w[0], slots: vec![s[0], new.id, s[1]] }]);
    apply(&mut e, &ops).unwrap();
    let laid = layout(&e, &doc, &shapes);
    assert_eq!(laid.walls[0].prints.iter().map(|p| p.slot).collect::<Vec<_>>(), [s[0], new.id, s[1]]);
    assert!(laid.unplaced.is_empty());
    // Kept already (by a pinned wall), or on a wall that follows the story: refused.
    assert!(plan(&e, &doc, &shapes, &[hang]).is_err());
    let free = Action::HangOn { wall: w[1], slots: vec![s[2]], anchor: None, place: Place::After };
    assert!(plan(&e, &doc, &shapes, &[free]).is_err());
}

#[test]
fn a_block_too_tall_for_the_centre_line_moves_up_into_the_clear_room() {
    let doc = story(&[5]);
    let mut e = hung(&doc, &[5000]);
    let wall = wall_ids(&e)[0];
    // One column of five 50 × 70 frames (turned: 70 wide, 50 high) on a 5 m high wall: 2.82 m
    // high, more than twice the 1.45 m centre line, less than the 4.2 m the wall keeps clear.
    let grid = |e: &mut Edition, height_mm: u32| {
        act(
            e,
            &doc,
            &[Action::SetWall {
                wall,
                name: "W".into(),
                width_mm: 5000,
                height_mm,
                arrange: Arrange { kind: ArrangeKind::Grid { cols: 1 }, gap_mm: 80, ..Arrange::default() },
            }],
        );
        layout(e, &doc, &wide(&doc))
    };
    let laid = grid(&mut e, 5000);
    let w = &laid.walls[0];
    assert_eq!(w.prints.len(), 5);
    let bottom = w.prints.iter().map(|p| p.frame.y + p.frame.h).fold(0.0, f64::max);
    assert!((bottom - (5000.0 - 600.0)).abs() < 1e-6, "{bottom}");
    assert!(w.over_h <= 0.0 && w.prints.iter().all(|p| !p.off_wall));
    // On a wall too low for it: it starts under the ceiling, and says how much is too high.
    let mut pinned = e.clone();
    apply(&mut pinned, &[EditionOp::PinWall { wall, slots: ids(&doc) }]).unwrap();
    let laid = grid(&mut pinned, 3000);
    let w = &laid.walls[0];
    assert!((w.prints[0].frame.y - 200.0).abs() < 1e-6);
    let block = w.prints[4].frame.y + w.prints[4].frame.h - w.prints[0].frame.y;
    assert!(block > 2200.0 && (w.over_h - (block - 2200.0)).abs() < 1e-6, "{} {block}", w.over_h);
}

#[test]
fn even_gaps_keep_every_print_the_gap_from_the_next_whatever_its_size() {
    let doc = story(&[6]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[7000]);
    let wall = wall_ids(&e)[0];
    let arrange = Arrange { kind: ArrangeKind::Even { cols: 4 }, align: Align::Bottom, gap_mm: 100 };
    act(&mut e, &doc, &[Action::SetWall { wall, name: "W".into(), width_mm: 7000, height_mm: 3000, arrange }]);
    // Two prints in their own larger frames, the rest in the show's.
    let big = show_frame(700, 1000, true, 50, Fit::Fit);
    act(
        &mut e,
        &doc,
        &[
            Action::AddFrame { frame: big.clone() },
            Action::SetPrintFrame { slots: vec![s[2], s[3]], frame: Some(big.frame.id) },
        ],
    );
    let laid = layout(&e, &doc, &wide(&doc));
    let p = &laid.walls[0].prints;
    assert_eq!(p.len(), 6);
    let rows: [&[LaidPrint]; 2] = [&p[..4], &p[4..]];
    for row in rows {
        for pair in row.windows(2) {
            let edge = pair[1].frame.x - (pair[0].frame.x + pair[0].frame.w);
            assert!((edge - 100.0).abs() < 1e-6, "{edge}");
        }
        // Centred across the wall, its prints' bottoms in line.
        let (left, right) = (row[0].frame.x, row[row.len() - 1].frame.x + row[row.len() - 1].frame.w);
        assert!(((left + right) / 2.0 - 3500.0).abs() < 1e-6);
        let bottom = row[0].frame.y + row[0].frame.h;
        assert!(row.iter().all(|x| (x.frame.y + x.frame.h - bottom).abs() < 1e-6));
    }
    // The second row the gap under the first row's tallest print.
    let first_bottom = p[..4].iter().map(|x| x.frame.y + x.frame.h).fold(0.0, f64::max);
    let second_top = p[4..].iter().map(|x| x.frame.y).fold(f64::INFINITY, f64::min);
    assert!((second_top - first_bottom - 100.0).abs() < 1e-6);
    // A grid of the same prints: cells the size of the largest, so the gaps differ.
    let grid = Arrange { kind: ArrangeKind::Grid { cols: 4 }, ..arrange };
    act(&mut e, &doc, &[Action::SetWall { wall, name: "W".into(), width_mm: 7000, height_mm: 3000, arrange: grid }]);
    let laid = layout(&e, &doc, &wide(&doc));
    let p = &laid.walls[0].prints;
    let edges: Vec<f64> = p[..4].windows(2).map(|w| w[1].frame.x - (w[0].frame.x + w[0].frame.w)).collect();
    assert!(edges.iter().any(|g| (g - 100.0).abs() > 1.0), "{edges:?}");
    // It reads back, and more than 20 across is refused.
    let back: Arrange = serde_json::from_str(&serde_json::to_string(&arrange).unwrap()).unwrap();
    assert_eq!(back, arrange);
    let wide_open = Arrange { kind: ArrangeKind::Even { cols: 21 }, ..arrange };
    let bad = Action::SetWall { wall, name: "W".into(), width_mm: 7000, height_mm: 3000, arrange: wide_open };
    assert!(plan(&e, &doc, &wide(&doc), &[bad]).is_err());
}

#[test]
fn an_earlier_builds_exhibition_reads_its_frames_as_the_shows() {
    // One frame size for the show with its mat and face, and a print's own size.
    let slot = SlotId::new();
    let old = format!(
        r#"{{"layout":{{"type":"walls","hang":{{"frame":{{"type":"standard","w_mm":400,"h_mm":500}},"mat_mm":30,"face_mm":15}},"sizes":{{"{slot}":{{"type":"custom","w_mm":400,"h_mm":900}}}}}}}}"#
    );
    let e: Edition = serde_json::from_str(&old).unwrap();
    assert!(e.unreadable().is_none());
    let w = e.as_walls().unwrap();
    let show = w.frame(w.hang.frame).unwrap();
    assert_eq!(show.size, crate::frames::FrameSize::Exact { w_mm: 400, h_mm: 500, turns: true });
    assert_eq!((show.mat_mm, show.face_mm), (30, 15));
    let own = w.framing_of(slot);
    assert_eq!(own.size, crate::frames::FrameSize::Exact { w_mm: 400, h_mm: 900, turns: false });
    assert_eq!(own.mat_mm, 30);
    // Written again, it reads back the same; an earlier build's ops replay onto it.
    let back: Edition = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(back, e);
    let mut e = e;
    let old_hang: EditionOp = serde_json::from_str(
        r#"{"op":"set_hang","hang":{"frame":{"type":"standard","w_mm":600,"h_mm":800},"mat_mm":50,"face_mm":20}}"#,
    )
    .unwrap();
    apply(&mut e, &[old_hang]).unwrap();
    let w = e.as_walls().unwrap();
    assert_eq!(
        w.frame(w.hang.frame).unwrap().size,
        crate::frames::FrameSize::Exact { w_mm: 600, h_mm: 800, turns: true }
    );
    assert_eq!(w.frames.len(), 3);
}

#[test]
fn frames_mix_on_a_wall_and_one_taken_away_gives_its_prints_another() {
    let doc = story(&[3]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[6000]);
    let bare = show_frame(500, 700, true, 0, Fit::Fill);
    let square = show_frame(500, 500, false, 50, Fit::Fit);
    act(
        &mut e,
        &doc,
        &[
            Action::AddFrame { frame: bare.clone() },
            Action::AddFrame { frame: square.clone() },
            Action::SetPrintFrame { slots: vec![s[0]], frame: Some(bare.frame.id) },
            Action::SetPrintFrame { slots: vec![s[1]], frame: Some(square.frame.id) },
            Action::SetPrintOwn { slots: vec![s[1]], own: Own::Fit(Some(Fit::Fill)) },
        ],
    );
    let laid = layout(&e, &doc, &wide(&doc));
    let p = &laid.walls[0].prints;
    // No mat: the photo fills the glass. The square, filled at the print's wish: cropped.
    assert_eq!((p[0].opening.w, p[0].opening.h), (700.0, 500.0));
    assert!(p[1].crop > 0.3 && !p[1].fitted && p[1].own_fit == Some(Fit::Fill));
    // The show's frame: a 3:2 photo in 70×50 (outer) with a 5 cm mat is fitted, not cropped.
    assert!(!p[2].own_frame && p[2].fitted && p[2].crop == 0.0);
    // The square back to fitting: fitted, the mat wider above and below.
    act(&mut e, &doc, &[Action::SetPrintOwn { slots: vec![s[1]], own: Own::Fit(None) }]);
    assert!(layout(&e, &doc, &wide(&doc)).walls[0].prints[1].fitted);
    // The show's frame stays; another taken away gives its prints the one named.
    let show = e.as_walls().unwrap().hang.frame;
    assert!(plan(&e, &doc, &wide(&doc), &[Action::RemoveFrame { frame: show, replace: None }]).is_err());
    act(&mut e, &doc, &[Action::RemoveFrame { frame: bare.frame.id, replace: Some(square.frame.id) }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(laid.walls[0].prints[0].frame_id, square.frame.id);
    assert_eq!(e.as_walls().unwrap().frames.len(), 2);
    // Changed, the frame reflows every print in it.
    let mut bigger = square.clone();
    bigger.frame.size = crate::frames::FrameSize::Exact { w_mm: 600, h_mm: 600, turns: false };
    act(&mut e, &doc, &[Action::SetFrame { frame: bigger }]);
    let laid = layout(&e, &doc, &wide(&doc));
    assert_eq!(laid.walls[0].prints[0].glass, [600.0, 600.0]);
    assert_eq!(laid.walls[0].prints[1].glass, [600.0, 600.0]);
}

#[test]
fn a_print_makes_part_of_its_frame_its_own_without_a_frame_of_its_own() {
    let doc = story(&[3]);
    let s = ids(&doc);
    let mut e = hung(&doc, &[6000]);
    let was = layout(&e, &doc, &wide(&doc)).walls[0].prints[0].clone();
    // A narrower mat on two prints: the same glass, a bigger opening; the frame stays shared.
    act(&mut e, &doc, &[Action::SetPrintOwn { slots: vec![s[0], s[1]], own: Own::Mat(Some(20)) }]);
    let laid = layout(&e, &doc, &wide(&doc));
    let p = &laid.walls[0].prints;
    assert_eq!(p[0].glass, was.glass);
    assert!(p[0].opening.w > was.opening.w && p[1].opening.w > was.opening.w);
    assert_eq!((p[0].frame_id, p[0].own_frame, p[0].own.clone()), (was.frame_id, false, vec!["mat"]));
    assert!(p[2].own.is_empty());
    assert_eq!(e.as_walls().unwrap().frames.len(), 1, "no frame made");
    // By its long edge, on a print of an exact frame.
    act(
        &mut e,
        &doc,
        &[Action::SetPrintOwn { slots: vec![s[0]], own: Own::Size(Some(FrameSize::LongEdge { long_mm: 400 })) }],
    );
    let p0 = layout(&e, &doc, &wide(&doc)).walls[0].prints[0].clone();
    assert_eq!(p0.frame.w, 400.0, "the long edge is the outer edge, as its frame's size is");
    assert_eq!(p0.own, vec!["size", "mat"]);
    // A mat leaving the photo no room is refused, not drawn empty.
    let small = plan(&e, &doc, &wide(&doc), &[Action::SetPrintOwn { slots: vec![s[0]], own: Own::Mat(Some(200)) }]);
    assert!(small.is_err());
    // Back to its frame as it is; then its framing saved as a frame, in one step.
    act(&mut e, &doc, &[Action::ResetPrintOwn { slots: vec![s[0]] }]);
    let p0 = layout(&e, &doc, &wide(&doc)).walls[0].prints[0].clone();
    assert!(p0.own.is_empty() && p0.glass == was.glass);
    let saved = show_frame(400, 400, false, 20, Fit::Fill);
    act(&mut e, &doc, &[Action::SaveAsFrame { slots: vec![s[1]], frame: saved.clone() }]);
    let p1 = layout(&e, &doc, &wide(&doc)).walls[0].prints[1].clone();
    assert!(p1.own_frame && p1.frame_id == saved.frame.id && p1.own.is_empty());
    assert_eq!(e.as_walls().unwrap().frames.len(), 2);
    // An earlier build's print framing (no parts of its own) reads as it was.
    let old: crate::frames::PrintFrame = serde_json::from_str(r#"{"fit":"fill"}"#).unwrap();
    assert_eq!(old.own(), vec!["fit"]);
    let newer: crate::frames::PrintFrame = serde_json::from_str(r#"{"size":{"type":"oval"}}"#).unwrap();
    assert!(!newer.is_known());
}
