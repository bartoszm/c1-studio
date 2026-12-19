//! Tests of the book layout, the window's actions, and an edition's history.

use std::collections::BTreeMap;

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};

use super::*;
use crate::edition::{ChapterOpening, ChapterPages, Margins, apply};
use crate::history::{self, Batch, Head, Revision, Revisions};
use crate::{Op, PhotoRef, Section, VersionId};

/// A version of chapters named as given, each of so many photo slots (keys `c<i>p<j>`).
fn story(chapters: &[(&str, usize)]) -> Doc {
    let mut doc = Doc::default();
    for (c, (title, n)) in chapters.iter().enumerate() {
        let slots = (0..*n)
            .map(|j| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("c{c}p{j}")), note: String::new() })
            .collect();
        doc.sequence.sections.push(Section {
            id: SectionId::new(),
            title: (*title).into(),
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

const RIGHT: Pairs = Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Right };
const LEFT: Pairs = Pairs { chapter_start: ChapterStart::NewSpread, first_page: FirstPage::Left };

fn templates(layout: &BookLayout) -> Vec<[Template; 2]> {
    layout.spreads.iter().map(|s| s.template).collect()
}

/// Every slot the layout holds, spread by spread.
fn held(layout: &BookLayout) -> Vec<SlotId> {
    layout.spreads.iter().flat_map(|s| s.slots.iter().copied()).collect()
}

/// A book as made before page layouts, laid out on the rhythm of templates: what these
/// tests were written for (page layouts are tested in `page_tests`).
fn legacy_book() -> Edition {
    let mut edition = Edition::book(VersionId::new());
    if let crate::edition::Layout::Book(book) = &mut edition.layout {
        book.default_layout = None;
    }
    edition
}

fn slot_ids(doc: &Doc) -> Vec<SlotId> {
    doc.sequence.slots().map(|s| s.id).collect()
}

fn act(edition: &mut Edition, doc: &Doc, pairs: Pairs, action: Action) -> Vec<EditionOp> {
    let ops = plan(edition, doc, pairs, std::slice::from_ref(&action)).unwrap();
    apply(edition, &ops).unwrap();
    ops
}

/// Each slot of `doc` held exactly once by the layout.
fn whole(layout: &BookLayout, doc: &Doc) {
    let mut laid = held(layout);
    let mut all = slot_ids(doc);
    laid.sort();
    all.sort();
    assert_eq!(laid, all, "every slot laid out once");
}

fn spread(layout: &BookLayout, id: SpreadId) -> &Laid {
    layout.spreads.iter().find(|s| s.id == id).unwrap()
}

fn photo_frames(s: &Laid) -> Vec<&LaidFrame> {
    s.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })).collect()
}

#[test]
fn a_chapter_opens_with_its_title_and_photos_follow_the_rhythm() {
    use Template::*;
    let doc = story(&[("I. Arrival", 7)]);
    let edition = legacy_book();
    let left = layout(&edition, &doc, LEFT);
    // Title on the left, first photo full on the right; then the rhythm: (blank, window)
    // 1, (two tall, margin) 3, across 1, and the last photo on (margin, blank).
    assert_eq!(templates(&left), [[Text, Full], [Blank, Window], [TwoTall, Margin], [Spread, Spread], [Margin, Blank]]);
    assert_eq!(left.spreads[0].pages, [Some(1), Some(2)]);
    assert!(!left.spreads[0].cover);
    whole(&left, &doc);
    // Starting on the right: the inside cover, the title facing it, and no photo there.
    let right = layout(&edition, &doc, RIGHT);
    assert_eq!(right.spreads[0].template, [Blank, Text]);
    assert!(right.spreads[0].cover);
    assert_eq!(right.spreads[0].pages, [None, Some(1)]);
    assert_eq!(right.spreads[1].pages, [Some(2), Some(3)]);
    whole(&right, &doc);
    // A photo's frame and its caption share a number.
    let s = &left.spreads[2];
    let captions: Vec<&LaidFrame> = s.frames.iter().filter(|f| matches!(f.content, Content::Caption { .. })).collect();
    let numbers: Vec<Option<u32>> = photo_frames(s).iter().map(|f| f.number).collect();
    assert_eq!(numbers, [Some(1), Some(2), Some(3)]);
    assert_eq!(captions.len(), 3);
    assert!(captions.iter().all(|c| c.key.is_some() && c.number.is_some()));
    // The same layout twice: the same ids.
    assert_eq!(layout(&edition, &doc, LEFT), left);
}

#[test]
fn chapters_open_on_a_new_spread_or_run_on() {
    use Template::*;
    // "One" ends on a left page (its text), "Two" follows.
    let mut doc = story(&[("One", 1), ("Two", 2)]);
    let words = Slot { id: SlotId::new(), kind: SlotKind::Text { text: "Words".into() }, note: String::new() };
    doc.sequence.sections[0].slots.push(words);
    let edition = legacy_book();
    let own = layout(&edition, &doc, LEFT);
    assert_eq!(templates(&own)[..3], [[Text, Full], [Text, Blank], [Text, Full]], "Two opens a spread of its own");
    assert!(own.spreads[1].sides[1].auto && !own.spreads[1].sides[0].auto, "an automatic blank before Two");
    assert_eq!(own.spreads[2].sides[0].chapter, Some(doc.sequence.sections[1].id));
    assert_eq!(own.spreads.iter().filter(|s| opens(s).is_some()).count(), 2);
    // A project that ran chapters on: their books open them with a title page where they
    // come, the photos following on the rhythm.
    let on = Pairs { chapter_start: ChapterStart::Continuous, first_page: FirstPage::Left };
    let run = layout(&edition, &doc, on);
    assert_eq!(run.chapter_start, ChapterOpening::TitlePage);
    assert_eq!(templates(&run)[..2], [[Text, Margin], [Text, Text]], "Two's title faces One's last page");
    assert!(opens(&run.spreads[1]).is_some());
    whole(&run, &doc);
    let mut untitled = doc.clone();
    untitled.sequence.sections[1].title.clear();
    assert_eq!(layout(&edition, &untitled, LEFT).spreads.iter().filter(|s| opens(s).is_some()).count(), 1);
}

#[test]
fn texts_blank_pages_and_pauses_take_pages() {
    let mut doc = story(&[("", 2)]);
    let section = &mut doc.sequence.sections[0];
    let text = Slot { id: SlotId::new(), kind: SlotKind::Text { text: "Words".into() }, note: String::new() };
    let placeholder = |kind| Slot {
        id: SlotId::new(),
        kind: SlotKind::Placeholder { kind, label: String::new() },
        note: String::new(),
    };
    let (blank, pause) = (placeholder(PlaceholderKind::BlankPage), placeholder(PlaceholderKind::Pause));
    let (t, b, p) = (text.id, blank.id, pause.id);
    section.slots.insert(1, text);
    section.slots.insert(2, blank);
    section.slots.push(pause);
    let l = layout(&legacy_book(), &doc, LEFT);
    whole(&l, &doc);
    let with = |id: SlotId| l.spreads.iter().position(|s| s.slots.contains(&id)).unwrap();
    assert!(l.spreads[with(t)].frames.iter().any(|f| f.content == Content::Slot { slot: t }), "a text in a text frame");
    assert!(with(b) >= with(t));
    assert_eq!(l.spreads[with(p)].template, [Template::Blank; 2], "a pause: a blank spread of its own");
}

#[test]
fn a_frame_moved_pins_its_spread_which_the_sequence_never_rewrites() {
    let mut doc = story(&[("One", 9), ("Two", 5)]);
    let mut edition = legacy_book();
    let before = layout(&edition, &doc, LEFT);
    let target = &before.spreads[2];
    let frame = photo_frames(target)[0];
    let rect = Rect { x: frame.rect.x + 0.05, ..frame.rect };
    let ops = act(&mut edition, &doc, LEFT, Action::MoveFrame { spread: target.id, frame: frame.id, rect });
    assert!(matches!(ops[0], EditionOp::PinSpread { .. }) && ops.len() == 2);
    let pinned = layout(&edition, &doc, LEFT);
    let kept = spread(&pinned, target.id).clone();
    assert!(kept.pinned && kept.review.is_empty());
    assert_eq!(kept.frames.iter().find(|f| f.id == frame.id).unwrap().rect, rect);
    let same = |a: &Laid, b: &Laid| {
        let look = |s: &Laid| s.frames.iter().map(|f| (f.id, f.rect, f.content.clone())).collect::<Vec<_>>();
        look(a) == look(b)
    };
    // The sequence changes around it: photos put in front, the next chapter moved first.
    let new: Vec<Slot> = (0..3)
        .map(|j| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("new{j}")), note: String::new() })
        .collect();
    doc.sequence.sections[0].slots.splice(0..0, new);
    let two = doc.sequence.sections.remove(1);
    doc.sequence.sections.insert(0, two);
    let after = layout(&edition, &doc, LEFT);
    let still = spread(&after, target.id);
    assert!(same(&kept, still), "a pinned spread keeps its frames as they were");
    assert!(still.review.is_empty(), "its slots are still one after another");
    whole(&after, &doc);
    // A slot of it taken out of the sequence, and one put between its slots: marked.
    let (gone, second) = (still.slots[0], still.slots[1]);
    let (s, i) = doc.sequence.find(gone).unwrap();
    doc.sequence.sections[s].slots.remove(i);
    let (s, i) = doc.sequence.find(second).unwrap();
    let wedge = Slot { id: SlotId::new(), kind: SlotKind::photo("wedge"), note: String::new() };
    doc.sequence.sections[s].slots.insert(i + 1, wedge);
    let marked = layout(&edition, &doc, LEFT);
    let m = spread(&marked, target.id);
    assert!(same(&kept, m));
    assert_eq!(m.review, [Why::Missing, Why::Moved]);
    let mut all = slot_ids(&doc);
    all.push(gone);
    all.sort();
    let mut laid = held(&marked);
    laid.sort();
    assert_eq!(laid, all, "the missing slot stays on its pinned spread, every other slot once");
    // Back to the template: laid out from the sequence again.
    act(&mut edition, &doc, LEFT, Action::ResetSpread { spread: target.id });
    let reset = layout(&edition, &doc, LEFT);
    assert!(reset.spreads.iter().all(|s| !s.pinned));
    whole(&reset, &doc);
}

#[test]
fn a_template_with_fewer_frames_sends_photos_on_and_one_with_more_takes_the_next() {
    let doc = story(&[("One", 12)]);
    let mut edition = legacy_book();
    let before = layout(&edition, &doc, LEFT);
    // [two tall, margin]: three photos. A window on the left: one goes on.
    let s = before.spreads.iter().find(|s| s.template == [Template::TwoTall, Template::Margin]).unwrap();
    let three = s.slots.clone();
    act(&mut edition, &doc, LEFT, Action::SetTemplate { spread: s.id, side: Side::Left, template: Template::Window });
    let after = layout(&edition, &doc, LEFT);
    let kept = spread(&after, s.id);
    assert!(kept.pinned);
    assert_eq!(kept.template, [Template::Window, Template::Margin]);
    assert_eq!(kept.slots, [three[0], three[1]], "the first two in reading order stay");
    let at = after.spreads.iter().position(|x| x.id == s.id).unwrap();
    assert_eq!(after.spreads[at + 1].slots[0], three[2], "the one left over opens the next spread");
    whole(&after, &doc);
    // Four on the left: it takes the photos laid out next.
    act(&mut edition, &doc, LEFT, Action::SetTemplate { spread: s.id, side: Side::Left, template: Template::Four });
    let more = layout(&edition, &doc, LEFT);
    let kept = spread(&more, s.id);
    assert_eq!(kept.slots.len(), 5);
    assert!(kept.frames.iter().all(|f| f.content != Content::Empty));
    whole(&more, &doc);
    // Across the spread, then one page back.
    act(&mut edition, &doc, LEFT, Action::SetTemplate { spread: s.id, side: Side::Left, template: Template::Spread });
    assert_eq!(spread(&layout(&edition, &doc, LEFT), s.id).template, [Template::Spread; 2]);
    act(&mut edition, &doc, LEFT, Action::SetTemplate { spread: s.id, side: Side::Right, template: Template::TwoWide });
    let back = layout(&edition, &doc, LEFT);
    assert_eq!(spread(&back, s.id).template, [Template::Blank, Template::TwoWide]);
    whole(&back, &doc);
    // The inside cover takes no template.
    let right = layout(&edition, &doc, RIGHT);
    let cover = Action::SetTemplate { spread: right.spreads[0].id, side: Side::Left, template: Template::Full };
    assert!(plan(&edition, &doc, RIGHT, &[cover]).is_err());
}

#[test]
fn a_new_format_lays_out_again_and_marks_pinned_spreads() {
    let doc = story(&[("One", 6)]);
    let mut edition = legacy_book();
    let before = layout(&edition, &doc, LEFT);
    let s = &before.spreads[1];
    let f = photo_frames(s)[0];
    act(&mut edition, &doc, LEFT, Action::MoveFrame { spread: s.id, frame: f.id, rect: f.rect });
    let margins = Margins { outer: 10.0, inner: 12.0, top: 10.0, bottom: 15.0 };
    let format = Format { width: 300.0, height: 210.0, bleed: 3.0, margins };
    act(&mut edition, &doc, LEFT, Action::SetFormat { format });
    let after = layout(&edition, &doc, LEFT);
    assert_eq!(after.format, format);
    let kept = spread(&after, s.id);
    assert_eq!(kept.review, [Why::Marked]);
    assert_eq!(kept.frames.iter().find(|x| x.id == f.id).unwrap().rect, f.rect, "kept in fractions of a page");
    let pick = |l: &BookLayout| l.spreads.iter().find(|x| x.template == [Template::TwoTall, Template::Margin]).cloned();
    assert_ne!(
        pick(&after).unwrap().frames[0].rect,
        pick(&before).unwrap().frames[0].rect,
        "laid out to the new margins"
    );
    act(&mut edition, &doc, LEFT, Action::Reviewed { spread: s.id });
    assert!(layout(&edition, &doc, LEFT).spreads.iter().all(|x| x.review.is_empty()));
    let bad = Format { width: 10.0, ..format };
    assert!(plan(&edition, &doc, LEFT, &[Action::SetFormat { format: bad }]).is_err());
}

#[test]
fn a_crop_pins_nothing_and_goes_with_its_photo() {
    let mut doc = story(&[("", 3)]);
    let slot = doc.sequence.sections[0].slots[1].id;
    doc.pool.push(crate::PoolEntry { photo: PhotoRef { key: "alt".into(), name: "alt".into() }, note: String::new() });
    crate::apply(&mut doc, &[Op::AddAlternate { id: slot, key: "alt".into() }]).unwrap();
    let mut edition = legacy_book();
    let crop = Crop { zoom: 1.5, cx: 0.4, cy: 0.6 };
    let ops = act(&mut edition, &doc, LEFT, Action::SetCrop { slot, crop: Some(crop) });
    assert_eq!(ops, [EditionOp::SetCrop { slot, key: "c0p1".into(), crop: Some(crop) }]);
    let l = layout(&edition, &doc, LEFT);
    assert!(l.spreads.iter().all(|s| !s.pinned));
    let frame = |l: &BookLayout| {
        l.spreads.iter().flat_map(|s| s.frames.iter()).find(|f| f.content == Content::Slot { slot }).unwrap().clone()
    };
    assert_eq!(frame(&l).crop, Some(crop));
    // Another alternate shown in this edition: centred until cropped itself.
    act(&mut edition, &doc, LEFT, Action::Choose { slot, key: Some("alt".into()) });
    let l = layout(&edition, &doc, LEFT);
    assert_eq!((frame(&l).key.as_deref(), frame(&l).crop), (Some("alt"), None));
    assert!(plan(&edition, &doc, LEFT, &[Action::Choose { slot, key: Some("nope".into()) }]).is_err());
    act(&mut edition, &doc, LEFT, Action::Choose { slot, key: None });
    assert_eq!(frame(&layout(&edition, &doc, LEFT)).crop, Some(crop));
    let bad = Crop { zoom: 99.0, ..crop };
    assert!(plan(&edition, &doc, LEFT, &[Action::SetCrop { slot, crop: Some(bad) }]).is_err());
}

#[test]
fn photos_swap_with_their_captions_and_pin_the_spread() {
    let doc = story(&[("", 8)]);
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, LEFT);
    let s = l.spreads.iter().find(|s| s.template == [Template::TwoTall, Template::Margin]).unwrap();
    let photos = photo_frames(s);
    let (a, b) = (photos[0].clone(), photos[2].clone());
    act(&mut edition, &doc, LEFT, Action::SwapFrames { spread: s.id, a: a.id, b: b.id });
    let after = layout(&edition, &doc, LEFT);
    let kept = spread(&after, s.id);
    let at = |id: FrameId| kept.frames.iter().find(|f| f.id == id).unwrap();
    assert!(kept.pinned);
    assert_eq!((&at(a.id).content, &at(b.id).content), (&b.content, &a.content));
    let Content::Slot { slot } = a.content else { unreachable!() };
    let caption = kept.frames.iter().find(|f| f.content == Content::Caption { slot }).unwrap();
    assert!(caption.rect.x >= 1.0, "the caption went with its photo to the right page");
    let text = s.frames.iter().find(|f| matches!(f.content, Content::Caption { .. })).unwrap();
    assert!(plan(&edition, &doc, LEFT, &[Action::SwapFrames { spread: s.id, a: a.id, b: text.id }]).is_err());
}

#[test]
fn random_changes_keep_every_slot_laid_out_once() {
    let mut rng = SmallRng::seed_from_u64(4);
    for round in 0..30 {
        let sizes: Vec<(String, usize)> = (0..rng.random_range(1..5))
            .map(|c| (if c % 2 == 0 { format!("Ch {c}") } else { String::new() }, rng.random_range(0..12)))
            .collect();
        let named: Vec<(&str, usize)> = sizes.iter().map(|(t, n)| (t.as_str(), *n)).collect();
        let mut doc = story(&named);
        let pairs = if round % 2 == 0 { LEFT } else { RIGHT };
        let mut edition = legacy_book();
        for _ in 0..40 {
            let l = layout(&edition, &doc, pairs);
            whole(&l, &doc);
            if l.spreads.is_empty() {
                break;
            }
            let s = &l.spreads[rng.random_range(0..l.spreads.len())];
            let frames: Vec<&LaidFrame> =
                s.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. } | Content::Empty)).collect();
            let action = match rng.random_range(0..8) {
                6 if !doc.sequence.sections.is_empty() => {
                    let section = doc.sequence.sections[rng.random_range(0..doc.sequence.sections.len())].id;
                    if edition.as_book().unwrap().untitled.contains(&section) {
                        Action::RestoreChapterPage { section }
                    } else {
                        Action::RemoveChapterPage { section }
                    }
                }
                7 => {
                    let modes = [ChapterPages::TitleAndPhoto, ChapterPages::TitleOnly, ChapterPages::None];
                    Action::SetChapterPages { mode: modes[rng.random_range(0..3)] }
                }
                0 if !frames.is_empty() => {
                    let f = frames[rng.random_range(0..frames.len())];
                    Action::MoveFrame { spread: s.id, frame: f.id, rect: Rect { y: f.rect.y + 0.01, ..f.rect } }
                }
                1 if frames.len() >= 2 => Action::SwapFrames { spread: s.id, a: frames[0].id, b: frames[1].id },
                2 => {
                    let t = [Template::Four, Template::Window, Template::TwoWide, Template::Blank, Template::Spread];
                    Action::SetTemplate { spread: s.id, side: Side::Left, template: t[rng.random_range(0..5)] }
                }
                3 if s.pinned => Action::ResetSpread { spread: s.id },
                4 => {
                    // The sequence changes: a slot moved to the front.
                    let all = slot_ids(&doc);
                    if !all.is_empty() {
                        let id = all[rng.random_range(0..all.len())];
                        let (si, i) = doc.sequence.find(id).unwrap();
                        let slot = doc.sequence.sections[si].slots.remove(i);
                        doc.sequence.sections[0].slots.insert(0, slot);
                    }
                    continue;
                }
                _ => {
                    let t = [Template::Margin, Template::TwoTall, Template::Text][rng.random_range(0..3)];
                    Action::SetTemplate { spread: s.id, side: Side::Right, template: t }
                }
            };
            if let Ok(ops) = plan(&edition, &doc, pairs, &[action]) {
                apply(&mut edition, &ops).unwrap();
            }
        }
        whole(&layout(&edition, &doc, pairs), &doc);
    }
}

#[test]
fn a_batch_that_fails_part_way_changes_nothing_and_ops_read_back() {
    let doc = story(&[("One", 5)]);
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, LEFT);
    let s = &l.spreads[1];
    let f = photo_frames(s)[0];
    let mut ops = plan(&edition, &doc, LEFT, &[Action::MoveFrame { spread: s.id, frame: f.id, rect: f.rect }]).unwrap();
    ops.push(EditionOp::SetFrame { spread: s.id, frame: FrameId::new(), rect: f.rect });
    let before = edition.clone();
    assert!(apply(&mut edition, &ops).is_err());
    assert_eq!(edition, before);
    let slot = SlotId::new();
    let all = vec![
        EditionOp::SetVersion { version: VersionId::new() },
        EditionOp::SetFormat { format: Format::default() },
        ops[0].clone(),
        EditionOp::SetSpread { spread: Spread::default() },
        EditionOp::SetFrame { spread: s.id, frame: f.id, rect: f.rect },
        EditionOp::SwapFrames { spread: s.id, a: f.id, b: FrameId::new() },
        EditionOp::SetText { spread: s.id, frame: f.id, text: "t".into() },
        EditionOp::SetCrop { slot, key: "k".into(), crop: Some(Crop::default()) },
        EditionOp::SetCaption { slot, text: Some("c".into()) },
        EditionOp::Choose { slot, key: None },
        EditionOp::ResetSpread { spread: s.id },
        EditionOp::Reviewed { spread: s.id },
        EditionOp::SetChapterPages { pages: ChapterPages::TitleOnly },
        EditionOp::RemoveChapterPage { section: SectionId::new() },
        EditionOp::RestoreChapterPage { section: SectionId::new() },
    ];
    let json = serde_json::to_string(&all).unwrap();
    assert_eq!(serde_json::from_str::<Vec<EditionOp>>(&json).unwrap(), all);
    let newer: Vec<EditionOp> = serde_json::from_str(r#"[{"op":"add_hologram","x":1}]"#).unwrap();
    assert_eq!(newer, [EditionOp::Unknown]);
    assert!(apply(&mut edition, &newer).is_err());
    // A pin of a spread holding a slot another pinned spread holds is refused.
    let mut pinned = edition.clone();
    apply(&mut pinned, &ops[..2]).unwrap();
    let EditionOp::PinSpread { spread: kept } = &ops[0] else { unreachable!() };
    let twin = Spread { id: SpreadId::new(), ..kept.clone() };
    assert!(matches!(apply(&mut pinned.clone(), &[EditionOp::PinSpread { spread: twin }]), Err(Error::Taken(_))));
    // An edition written whole reads back; one of a newer kind is read-only.
    pinned.captions.insert(slot, "x".into());
    pinned.crops.insert(slot, crate::edition::PhotoCrop { key: "k".into(), crop: Crop::default() });
    let back: Edition = serde_json::from_str(&serde_json::to_string(&pinned).unwrap()).unwrap();
    assert_eq!(back, pinned);
    let newer: Edition = serde_json::from_str(r#"{"layout":{"type":"film"}}"#).unwrap();
    assert!(history::Document::unreadable(&newer).is_some());
    assert!(history::Document::unreadable(&Edition::default()).is_none());
    let defaults: Edition = serde_json::from_str("{}").unwrap();
    assert_eq!(defaults.as_book().unwrap().format, Format::default());
}

/// An edition's history kept in memory.
struct Memory {
    revisions: BTreeMap<u64, Revision<EditionOp>>,
    snapshots: BTreeMap<u64, Edition>,
    head: Head,
}

impl Revisions<Edition> for Memory {
    type Error = Error;
    fn revision(&self, rev: u64) -> Result<Revision<EditionOp>, Error> {
        self.revisions.get(&rev).cloned().ok_or_else(|| Error::Broken(format!("no {rev}")))
    }
    fn snapshot(&self, rev: u64) -> Result<Option<Edition>, Error> {
        Ok(self.snapshots.get(&rev).cloned())
    }
}

impl Memory {
    fn new(start: Edition) -> Self {
        let (write, head) = history::start(start, 0, "Made");
        let mut memory = Memory { revisions: BTreeMap::new(), snapshots: BTreeMap::new(), head };
        memory.snapshots.insert(0, write.snapshot.unwrap());
        memory.revisions.insert(0, write.revision);
        memory
    }

    fn edit(&mut self, ops: Vec<EditionOp>, at: i64, coalesce: Option<&str>) -> Edition {
        let batch = Batch { ops, label: "edit".into(), coalesce: coalesce.map(str::to_owned), at };
        let edited = history::edit(self, &self.head, batch).unwrap();
        if let Some(write) = edited.write {
            if let Some(doc) = write.snapshot {
                self.snapshots.insert(write.rev, doc);
            }
            self.revisions.insert(write.rev, write.revision);
        }
        self.head = edited.head;
        edited.doc
    }
}

#[test]
fn a_drag_that_pins_and_the_drags_after_it_are_one_step_and_undo_unpins() {
    let doc = story(&[("One", 6)]);
    let start = legacy_book();
    let mut memory = Memory::new(start.clone());
    let l = layout(&start, &doc, LEFT);
    let s = &l.spreads[2];
    let f = photo_frames(s)[0];
    let mut edition = start.clone();
    for n in 0..5 {
        let rect = Rect { x: f.rect.x + 0.01 * f64::from(n), ..f.rect };
        let action = Action::MoveFrame { spread: s.id, frame: f.id, rect };
        let ops = plan(&edition, &doc, LEFT, std::slice::from_ref(&action)).unwrap();
        edition = memory.edit(ops, 1_000 + i64::from(n) * 300, action.coalesce());
    }
    assert_eq!(memory.head.last, 1, "the pin and the moves after it: one revision");
    assert!(edition.as_book().unwrap().spread(s.id).is_some());
    // A crop then is a step of its own, and pins nothing.
    let Content::Slot { slot } = f.content else { unreachable!() };
    let crop = Action::SetCrop { slot, crop: Some(Crop { zoom: 2.0, cx: 0.5, cy: 0.5 }) };
    let ops = plan(&edition, &doc, LEFT, std::slice::from_ref(&crop)).unwrap();
    edition = memory.edit(ops, 2_600, crop.coalesce());
    assert_eq!(memory.head.last, 2);
    // Another frame moved soon after: a step of its own too.
    let other = photo_frames(s)[1];
    let action = Action::MoveFrame { spread: s.id, frame: other.id, rect: other.rect };
    let ops = plan(&edition, &doc, LEFT, std::slice::from_ref(&action)).unwrap();
    memory.edit(ops, 2_700, action.coalesce());
    assert_eq!(memory.head.last, 2, "a move to where it was changes nothing: no revision");
    let undone = history::undo(&memory, &memory.head).unwrap().unwrap();
    let undone = history::undo(&memory, &undone).unwrap().unwrap();
    let back = history::materialise(&memory, undone.rev).unwrap().doc;
    assert_eq!(back, start, "two undos: unpinned and uncropped");
    assert_ne!(edition, start);
}

#[test]
fn a_pinned_spread_that_comes_first_is_never_drawn_on_the_inside_cover() {
    // The review's case: a book starting on the right, a pinned [two tall, margin] whose
    // first photo is then moved to the start of the sequence.
    let mut doc = story(&[("", 12)]);
    let mut edition = legacy_book();
    let before = layout(&edition, &doc, RIGHT);
    let s = before.spreads.iter().find(|s| s.template == [Template::TwoTall, Template::Margin]).unwrap().clone();
    let f = photo_frames(&s)[0].clone();
    act(&mut edition, &doc, RIGHT, Action::MoveFrame { spread: s.id, frame: f.id, rect: f.rect });
    let (si, i) = doc.sequence.find(s.slots[0]).unwrap();
    let slot = doc.sequence.sections[si].slots.remove(i);
    doc.sequence.sections[0].slots.insert(0, slot);
    let after = layout(&edition, &doc, RIGHT);
    let cover = &after.spreads[0];
    assert!(cover.cover && !cover.pinned);
    assert_eq!((cover.template, cover.frames.len()), ([Template::Blank; 2], 0), "the cover holds nothing");
    let kept = &after.spreads[1];
    assert_eq!(kept.id, s.id);
    assert!(kept.pinned && !kept.cover);
    assert_eq!(kept.pages, [Some(2), Some(3)]);
    whole(&after, &doc);
    // A spread pinned as the first, its left page empty, stays the first, on the cover.
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, RIGHT);
    let s0 = l.spreads[0].clone();
    let f = photo_frames(&s0)[0].clone();
    act(&mut edition, &doc, RIGHT, Action::MoveFrame { spread: s0.id, frame: f.id, rect: f.rect });
    let again = layout(&edition, &doc, RIGHT);
    assert_eq!(again.spreads.len(), l.spreads.len(), "no spread added");
    assert!(again.spreads[0].pinned && again.spreads[0].cover && again.spreads[0].id == s0.id);
}

#[test]
fn a_pinned_spread_with_a_chapters_first_photo_keeps_the_title_before_it() {
    use Template::*;
    // Starting on the right, "One" has its title on page 1 and its first photo on the next
    // spread; pinning that spread must not lose the title, nor put the photos on the cover.
    let doc = story(&[("One", 6), ("Two", 3)]);
    for chapter_start in [ChapterStart::NewSpread, ChapterStart::Continuous] {
        let pairs = Pairs { chapter_start, first_page: FirstPage::Right };
        let mut edition = legacy_book();
        let before = layout(&edition, &doc, pairs);
        assert_eq!(before.spreads[0].template, [Blank, Text]);
        let first = before.spreads[1].clone();
        assert_eq!(first.slots[0], doc.sequence.sections[0].slots[0].id);
        act(&mut edition, &doc, pairs, Action::SetTemplate { spread: first.id, side: Side::Right, template: TwoTall });
        let after = layout(&edition, &doc, pairs);
        let one = doc.sequence.sections[0].id;
        assert_eq!(opens(&after.spreads[0]), Some(one), "the title stays first");
        assert!(after.spreads[0].cover && !after.spreads[0].pinned);
        assert_eq!(after.spreads[0].template, [Blank, Text]);
        let kept = &after.spreads[1];
        assert!(kept.pinned && kept.id == first.id && kept.template == [Blank, TwoTall]);
        assert_eq!(photo_frames(kept).iter().filter(|f| f.key.is_some()).count(), 2);
        assert_eq!(after.spreads.iter().filter(|s| opens(s).is_some()).count(), 2, "each title once");
        whole(&after, &doc);
    }
}

/// Each titled chapter's title laid out once, on or before the first spread holding one of
/// its slots; an untitled chapter's nowhere.
fn titles_lead(layout: &BookLayout, doc: &Doc) {
    for section in &doc.sequence.sections {
        let shows =
            |s: &Laid| s.frames.iter().filter(|f| f.content == Content::Section { section: section.id }).count();
        let at: Vec<usize> = (0..layout.spreads.len()).filter(|&i| shows(&layout.spreads[i]) > 0).collect();
        if section.title.trim().is_empty() {
            assert!(at.is_empty(), "an untitled chapter has no title page");
            continue;
        }
        assert_eq!(at.len(), 1, "“{}” laid out once", section.title);
        assert_eq!(shows(&layout.spreads[at[0]]), 1);
        let ids: HashSet<SlotId> = section.slots.iter().map(|s| s.id).collect();
        if let Some(first) = layout.spreads.iter().position(|s| s.slots.iter().any(|x| ids.contains(x))) {
            assert!(at[0] <= first, "“{}” comes before its first photo", section.title);
        }
    }
}

#[test]
fn a_pinned_spread_opens_its_chapters_in_every_case() {
    use Template::*;
    let starts = [ChapterStart::NewSpread, ChapterStart::Continuous];
    // Starting on the left: the title faces the first photo. Pinning the next spreads (one
    // mid-chapter) or the opener itself keeps the title once, first.
    for chapter_start in starts {
        let pairs = Pairs { chapter_start, first_page: FirstPage::Left };
        let doc = story(&[("One", 6), ("Two", 4)]);
        for at in 0..3 {
            let mut edition = legacy_book();
            let before = layout(&edition, &doc, pairs);
            let s = before.spreads[at].clone();
            act(&mut edition, &doc, pairs, Action::SetTemplate { spread: s.id, side: Side::Right, template: TwoTall });
            let after = layout(&edition, &doc, pairs);
            assert!(spread(&after, s.id).pinned);
            assert_eq!(after.spreads.iter().filter(|x| x.id == s.id).count(), 1, "the pinned spread once");
            assert!(!after.spreads[0].cover, "no inside cover starting on the left");
            titles_lead(&after, &doc);
            whole(&after, &doc);
        }
    }
    // An untitled chapter: pinning its first photo's spread adds no title page, and the
    // inside cover stays empty.
    for chapter_start in starts {
        let pairs = Pairs { chapter_start, first_page: FirstPage::Right };
        let doc = story(&[("", 6)]);
        let mut edition = legacy_book();
        let before = layout(&edition, &doc, pairs);
        let s = before
            .spreads
            .iter()
            .find(|x| x.slots.first() == Some(&doc.sequence.sections[0].slots[0].id))
            .unwrap()
            .clone();
        act(&mut edition, &doc, pairs, Action::SetTemplate { spread: s.id, side: Side::Right, template: TwoTall });
        let after = layout(&edition, &doc, pairs);
        assert!(after.spreads.iter().all(|x| opens(x).is_none()));
        assert!(
            after.spreads.iter().take_while(|x| x.id != s.id).all(|x| x.slots.is_empty()),
            "nothing laid out before it"
        );
        assert!(after.spreads.len() <= before.spreads.len() + 1);
        titles_lead(&after, &doc);
        whole(&after, &doc);
    }
    // A pinned spread holding the first photos of two chapters not opened yet (the second
    // photo moved to the start of "Two" after the pin): both titles, in order, before it.
    for chapter_start in starts {
        let pairs = Pairs { chapter_start, first_page: FirstPage::Right };
        let mut doc = story(&[("One", 4), ("Two", 4)]);
        let mut edition = legacy_book();
        let before = layout(&edition, &doc, pairs);
        let s = before.spreads[1].clone();
        act(&mut edition, &doc, pairs, Action::SetTemplate { spread: s.id, side: Side::Right, template: TwoTall });
        let pinned = layout(&edition, &doc, pairs);
        let held = spread(&pinned, s.id).slots.clone();
        assert_eq!(held.len(), 2);
        let (si, i) = doc.sequence.find(held[1]).unwrap();
        let moved = doc.sequence.sections[si].slots.remove(i);
        doc.sequence.sections[1].slots.insert(0, moved);
        let after = layout(&edition, &doc, pairs);
        let k = after.spreads.iter().position(|x| x.id == s.id).unwrap();
        let (one, two) = (doc.sequence.sections[0].id, doc.sequence.sections[1].id);
        let title_at = |id: SectionId| {
            after.spreads.iter().position(|x| x.frames.iter().any(|f| f.content == Content::Section { section: id }))
        };
        assert!(title_at(one) < title_at(two) && title_at(two) < Some(k), "One's title, Two's, then the spread");
        titles_lead(&after, &doc);
        whole(&after, &doc);
    }
    // A pinned spread whose first photo is mid-chapter, the chapter's earlier photos moved
    // after it: the chapter opens before the pinned spread, not after it.
    for chapter_start in starts {
        let pairs = Pairs { chapter_start, first_page: FirstPage::Right };
        let mut doc = story(&[("One", 8)]);
        let mut edition = legacy_book();
        let before = layout(&edition, &doc, pairs);
        let s = before.spreads.iter().find(|x| x.template == [TwoTall, Margin]).unwrap().clone();
        let f = photo_frames(&s)[0].clone();
        act(&mut edition, &doc, pairs, Action::MoveFrame { spread: s.id, frame: f.id, rect: f.rect });
        let slots = &mut doc.sequence.sections[0].slots;
        let k = slots.iter().position(|x| x.id == s.slots[0]).unwrap();
        assert!(k > 0, "mid-chapter");
        slots.rotate_left(k);
        let after = layout(&edition, &doc, pairs);
        let at = after.spreads.iter().position(|x| x.id == s.id).unwrap();
        assert!(spread(&after, s.id).pinned);
        assert!(
            after.spreads[..at].iter().all(|x| x.slots.is_empty()),
            "the pinned spread holds the chapter's first photos now"
        );
        assert_eq!(opens(&after.spreads[at - 1]), Some(doc.sequence.sections[0].id), "the title right before it");
        titles_lead(&after, &doc);
        whole(&after, &doc);
    }
}

#[test]
fn a_chapter_title_spread_whose_anchor_went_goes_back_before_its_chapter() {
    let mut doc = story(&[("One", 3), ("Two", 3)]);
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, LEFT);
    // Two's title spread with its photo sent on: pinned, holding no slot, after One's last.
    let two = doc.sequence.sections[1].id;
    let title = l.spreads.iter().find(|s| opens(s) == Some(two)).unwrap().clone();
    let blank = Action::SetTemplate { spread: title.id, side: Side::Right, template: Template::Blank };
    act(&mut edition, &doc, LEFT, blank);
    let pinned = edition.as_book().unwrap().spread(title.id).unwrap().clone();
    assert!(pinned.held().is_empty());
    // Its anchor deleted: the title still opens its chapter, not the end of the book.
    let (si, i) = doc.sequence.find(pinned.after.unwrap()).unwrap();
    doc.sequence.sections[si].slots.remove(i);
    let after = layout(&edition, &doc, LEFT);
    let at = after.spreads.iter().position(|s| s.id == title.id).unwrap();
    let first_of_two = doc.sequence.sections[1].slots[0].id;
    let next = after.spreads.iter().position(|s| s.slots.contains(&first_of_two)).unwrap();
    assert_eq!(next, at + 1, "right before its chapter's photos");
    assert!(after.spreads[at].review.is_empty());
    whole(&after, &doc);
}

#[test]
fn a_chapter_page_given_another_template_is_gone_until_reset() {
    use Template::*;
    let doc = story(&[("One", 6), ("Two", 5), ("Three", 2)]);
    let (one, two) = (doc.sequence.sections[0].id, doc.sequence.sections[1].id);
    let first_of_two = doc.sequence.sections[1].slots[0].id;
    let shows = |s: &Laid, id: SectionId| s.frames.iter().any(|f| f.content == Content::Section { section: id });
    for chapter_start in [ChapterStart::NewSpread, ChapterStart::Continuous] {
        for first_page in [FirstPage::Left, FirstPage::Right] {
            let pairs = Pairs { chapter_start, first_page };
            for template in [Blank, Margin] {
                let case = format!("{chapter_start:?} {first_page:?} {template:?}");
                let mut edition = legacy_book();
                let before = layout(&edition, &doc, pairs);
                let at = before.spreads.iter().position(|s| shows(s, two)).unwrap();
                let s = before.spreads[at].clone();
                let title = s.frames.iter().find(|f| f.content == Content::Section { section: two }).unwrap();
                let side = if title.rect.side() == 0 { Side::Left } else { Side::Right };
                act(&mut edition, &doc, pairs, Action::SetTemplate { spread: s.id, side, template });
                assert_eq!(edition.as_book().unwrap().spread(s.id).unwrap().opens, Some(two), "{case}");
                let after = layout(&edition, &doc, pairs);
                assert!(after.spreads.len() <= before.spreads.len(), "{case}: no spread added");
                assert_eq!(after.spreads.iter().position(|x| x.id == s.id), Some(at), "{case}: no page before it");
                assert!(after.spreads.iter().all(|x| !shows(x, two)), "{case}: Two's title page gone");
                assert_eq!(after.spreads.iter().filter(|x| shows(x, one)).count(), 1, "{case}: One's title kept");
                let kept = spread(&after, s.id);
                assert!(kept.pinned);
                if template == Blank {
                    // The photos facing the title stay where they were.
                    let photos =
                        |x: &Laid| photo_frames(x).iter().map(|f| (f.rect, f.content.clone())).collect::<Vec<_>>();
                    assert_eq!(photos(kept), photos(&s), "{case}: the photos stay");
                }
                if s.slots.contains(&first_of_two) {
                    assert!(kept.slots.contains(&first_of_two), "{case}: Two's first photo stays on it");
                }
                whole(&after, &doc);
                // The other page changed too: the chapter stays opened, still without its title.
                let other = if side == Side::Left { Side::Right } else { Side::Left };
                act(&mut edition, &doc, pairs, Action::SetTemplate { spread: s.id, side: other, template: TwoTall });
                let again = layout(&edition, &doc, pairs);
                assert!(again.spreads.iter().all(|x| !shows(x, two)), "{case}: still no title page");
                assert_eq!(again.spreads.iter().position(|x| x.id == s.id), Some(at), "{case}: still none before it");
                whole(&again, &doc);
                // Back to the template: the chapter page is back, as it was.
                act(&mut edition, &doc, pairs, Action::ResetSpread { spread: s.id });
                assert_eq!(layout(&edition, &doc, pairs), before, "{case}: reset lays it out as before");
            }
        }
    }
}

#[test]
fn a_chapter_opener_without_its_title_whose_slots_went_goes_back_before_its_chapter() {
    let mut doc = story(&[("One", 3), ("Two", 3)]);
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, LEFT);
    let two = doc.sequence.sections[1].id;
    let opener = l.spreads.iter().find(|s| opens(s) == Some(two)).unwrap().clone();
    assert_eq!(opener.template, [Template::Text, Template::Full]);
    // The title page taken off: pinned, its first photo kept, the chapter still opened.
    act(
        &mut edition,
        &doc,
        LEFT,
        Action::SetTemplate { spread: opener.id, side: Side::Left, template: Template::Blank },
    );
    let pinned = edition.as_book().unwrap().spread(opener.id).unwrap().clone();
    assert_eq!(pinned.opens, Some(two));
    // Its photo and its anchor deleted: it still goes before its chapter, not to the end.
    for slot in [pinned.held()[0], pinned.after.unwrap()] {
        let (si, i) = doc.sequence.find(slot).unwrap();
        doc.sequence.sections[si].slots.remove(i);
    }
    let after = layout(&edition, &doc, LEFT);
    let at = after.spreads.iter().position(|s| s.id == opener.id).unwrap();
    let first_of_two = doc.sequence.sections[1].slots[0].id;
    let next = after.spreads.iter().position(|s| s.slots.contains(&first_of_two)).unwrap();
    assert_eq!(next, at + 1, "right before its chapter's photos");
    assert!(after.spreads.iter().all(|s| opens(s) != Some(two)), "no title page added");
}

/// `edition` with its chapters opening as `pages`.
fn with_pages(edition: &Edition, pages: ChapterPages) -> Edition {
    let mut e = edition.clone();
    apply(&mut e, &[EditionOp::SetChapterPages { pages }]).unwrap();
    e
}

/// The chapters whose title a layout shows.
fn shown_titles(layout: &BookLayout) -> Vec<SectionId> {
    layout
        .spreads
        .iter()
        .flat_map(|s| s.frames.iter())
        .filter_map(|f| match f.content {
            Content::Section { section } => Some(section),
            _ => None,
        })
        .collect()
}

#[test]
fn chapters_open_on_a_title_spread_a_title_page_or_run_on() {
    use Template::*;
    let mut doc = story(&[("One", 6), ("Two", 5), ("", 3), ("Four", 2)]);
    let words = Slot { id: SlotId::new(), kind: SlotKind::Text { text: "Words".into() }, note: String::new() };
    doc.sequence.sections[1].slots.insert(2, words);
    let chapter_of: HashMap<SlotId, usize> =
        doc.sequence.sections.iter().enumerate().flat_map(|(c, s)| s.slots.iter().map(move |x| (x.id, c))).collect();
    let firsts: HashSet<SlotId> = doc.sequence.sections.iter().filter_map(|s| s.slots.first().map(|x| x.id)).collect();
    let titled: HashSet<usize> = [0, 1, 3].into();
    for first_page in [FirstPage::Left, FirstPage::Right] {
        let start = legacy_book();
        let mut counts = Vec::new();
        for opening in [ChapterOpening::TitleSpread, ChapterOpening::TitlePage, ChapterOpening::Continue] {
            let case = format!("{first_page:?} {opening:?}");
            let mut edition = start.clone();
            act(&mut edition, &doc, LEFT, Action::SetFirstPage { page: first_page });
            act(&mut edition, &doc, LEFT, Action::SetChapterStart { start: opening });
            // The book's own settings win over the project's.
            let l =
                layout(&edition, &doc, Pairs { chapter_start: ChapterStart::Continuous, first_page: FirstPage::Left });
            assert_eq!((l.first_page, l.chapter_start), (first_page, opening), "{case}");
            assert_eq!(l.spreads[0].cover, first_page == FirstPage::Right, "{case}");
            whole(&l, &doc);
            if opening == ChapterOpening::Continue {
                assert!(shown_titles(&l).is_empty(), "{case}: no title page");
            } else {
                titles_lead(&l, &doc);
                assert_eq!(shown_titles(&l).len(), 3, "{case}: the untitled chapter has none");
            }
            // A title on the left with the chapter's first photo full facing it: only on a
            // title spread.
            let opener = |s: &Laid| {
                s.template == [Text, Full]
                    && opens(s).is_some()
                    && photo_frames(s)
                        .iter()
                        .any(|f| matches!(f.content, Content::Slot { slot } if firsts.contains(&slot)))
            };
            let openers = l.spreads.iter().filter(|s| opener(s)).count();
            if opening == ChapterOpening::TitleSpread {
                assert!(openers >= 2, "{case}: chapters open with their photo");
                // Each titled chapter after the first opens a spread of its own, its title on
                // the left: an automatic blank page before it when needed.
                for s in &l.spreads {
                    let mut of: Vec<usize> =
                        s.slots.iter().map(|x| chapter_of[x]).filter(|c| titled.contains(c)).collect();
                    of.dedup();
                    assert!(of.len() <= 1, "{case}: a spread holds one titled chapter's slots");
                    if let Some(at) = s.sides.iter().position(|p| p.chapter.is_some()) {
                        assert!(at == 0 || s.cover, "{case}: a title on the left, or facing the cover");
                    }
                }
            } else {
                assert_eq!(openers, 0, "{case}: no first photo pulled full");
            }
            assert_eq!(layout(&edition, &doc, LEFT), layout(&edition, &doc, LEFT), "{case}: the same layout twice");
            counts.push(l.spreads.len());
        }
        assert!(counts[2] <= counts[1] && counts[1] <= counts[0], "fewer spreads with less opening: {counts:?}");
    }
}

#[test]
fn a_book_from_before_chapter_start_keeps_what_it_showed() {
    // The project's chapter start and the book's chapter pages map to one Chapter start.
    use ChapterOpening::*;
    let cases = [
        (ChapterStart::NewSpread, ChapterPages::TitleAndPhoto, TitleSpread),
        (ChapterStart::NewSpread, ChapterPages::TitleOnly, TitleSpread),
        (ChapterStart::NewSpread, ChapterPages::None, Continue),
        (ChapterStart::Continuous, ChapterPages::TitleAndPhoto, TitlePage),
        (ChapterStart::Continuous, ChapterPages::TitleOnly, TitlePage),
        (ChapterStart::Continuous, ChapterPages::None, Continue),
    ];
    let doc = story(&[("One", 6), ("Two", 5)]);
    for (start, pages, opening) in cases {
        assert_eq!(ChapterOpening::from_legacy(start, pages), opening);
        let old = with_pages(&legacy_book(), pages);
        let pairs = Pairs { chapter_start: start, first_page: FirstPage::Left };
        let l = layout(&old, &doc, pairs);
        assert_eq!(l.chapter_start, opening);
        // Set on the book, the same: nothing changes when the user picks what it shows.
        let mut set = old.clone();
        act(&mut set, &doc, pairs, Action::SetChapterStart { start: opening });
        assert_eq!(layout(&set, &doc, pairs), l, "{start:?} {pages:?}");
        // Set, the project's setting no longer counts.
        let other = Pairs { chapter_start: ChapterStart::Continuous, first_page: FirstPage::Left };
        assert_eq!(layout(&set, &doc, other).chapter_start, opening);
    }
    // A book of 0.12 reads with neither set.
    let old: Edition = serde_json::from_str(r#"{"layout":{"type":"book","chapter_pages":"title_only"}}"#).unwrap();
    let book = old.as_book().unwrap();
    assert_eq!((book.chapter_start, book.first_page), (None, None));
    assert!(book.inserts.is_empty() && old.left_out.is_empty() && old.moves.is_empty());
    let newer: Edition = serde_json::from_str(r#"{"layout":{"type":"book","chapter_start":"in_margin"}}"#).unwrap();
    assert!(history::Document::unreadable(&newer).is_some(), "a Chapter start of a newer build");
    let mut e = legacy_book();
    assert!(apply(&mut e, &[EditionOp::SetChapterStart { start: ChapterOpening::Unknown }]).is_err());
}

#[test]
fn a_chapter_page_taken_out_and_put_back() {
    let doc = story(&[("One", 6), ("Two", 5), ("Three", 2)]);
    let two = doc.sequence.sections[1].id;
    let first_of_two = doc.sequence.sections[1].slots[0].id;
    for chapter_start in [ChapterStart::NewSpread, ChapterStart::Continuous] {
        for first_page in [FirstPage::Left, FirstPage::Right] {
            let pairs = Pairs { chapter_start, first_page };
            let case = format!("{chapter_start:?} {first_page:?}");
            let start = legacy_book();
            let before = layout(&start, &doc, pairs);
            let mut memory = Memory::new(start.clone());
            let remove = Action::RemoveChapterPage { section: two };
            let ops = plan(&start, &doc, pairs, std::slice::from_ref(&remove)).unwrap();
            assert_eq!(ops, [EditionOp::RemoveChapterPage { section: two }]);
            let removed = memory.edit(ops, 1_000, remove.coalesce());
            assert!(removed.as_book().unwrap().untitled.contains(&two));
            let l = layout(&removed, &doc, pairs);
            assert!(!shown_titles(&l).contains(&two), "{case}: Two's title page gone");
            assert_eq!(shown_titles(&l).len(), 2, "{case}: the others stay");
            assert!(l.spreads.len() <= before.spreads.len(), "{case}: no spread added");
            if chapter_start == ChapterStart::NewSpread {
                let at = l.spreads.iter().find(|s| s.slots.contains(&first_of_two)).unwrap();
                assert_eq!(at.slots[0], first_of_two, "{case}: Two still opens a spread of its own");
            }
            whole(&l, &doc);
            // Twice is refused; so is a chapter the version does not have.
            assert!(plan(&removed, &doc, pairs, std::slice::from_ref(&remove)).is_err());
            assert!(plan(&start, &doc, pairs, &[Action::RemoveChapterPage { section: SectionId::new() }]).is_err());
            // Undone: as before. Put back: as before too.
            let undone = history::undo(&memory, &memory.head).unwrap().unwrap();
            assert_eq!(history::materialise(&memory, undone.rev).unwrap().doc, start);
            let restore = Action::RestoreChapterPage { section: two };
            let ops = plan(&removed, &doc, pairs, std::slice::from_ref(&restore)).unwrap();
            let restored = memory.edit(ops, 5_000, restore.coalesce());
            assert!(restored.as_book().unwrap().untitled.is_empty());
            assert_eq!(layout(&restored, &doc, pairs), before, "{case}: put back as it was");
            assert!(plan(&restored, &doc, pairs, &[restore]).is_err(), "{case}: nothing to put back");
        }
    }
}

#[test]
fn a_chapter_page_on_a_pinned_spread_is_left_blank_while_out() {
    use Template::*;
    let doc = story(&[("One", 6), ("Two", 5)]);
    let two = doc.sequence.sections[1].id;
    let mut edition = legacy_book();
    let before = layout(&edition, &doc, LEFT);
    let opener = before.spreads.iter().find(|s| opens(s) == Some(two)).unwrap().clone();
    let f = photo_frames(&opener)[0].clone();
    act(&mut edition, &doc, LEFT, Action::MoveFrame { spread: opener.id, frame: f.id, rect: f.rect });
    let pinned = layout(&edition, &doc, LEFT);
    act(&mut edition, &doc, LEFT, Action::RemoveChapterPage { section: two });
    let out = layout(&edition, &doc, LEFT);
    assert_eq!(out.spreads.len(), pinned.spreads.len(), "the pinned spread keeps its pages");
    let kept = spread(&out, opener.id);
    assert_eq!(kept.template, [Text, Full]);
    assert!(opens(kept).is_none() && !shown_titles(&out).contains(&two), "its title left out");
    whole(&out, &doc);
    act(&mut edition, &doc, LEFT, Action::RestoreChapterPage { section: two });
    assert_eq!(layout(&edition, &doc, LEFT), pinned, "the title back on it");
    // Out again, and another template on the pinned spread's photo page: the frame left out
    // is gone, but the chapter stays opened there; put back, its page comes before it.
    act(&mut edition, &doc, LEFT, Action::RemoveChapterPage { section: two });
    act(&mut edition, &doc, LEFT, Action::SetTemplate { spread: opener.id, side: Side::Right, template: Margin });
    assert_eq!(edition.as_book().unwrap().spread(opener.id).unwrap().opens, Some(two));
    act(&mut edition, &doc, LEFT, Action::RestoreChapterPage { section: two });
    let back = layout(&edition, &doc, LEFT);
    assert_eq!(shown_titles(&back).iter().filter(|s| **s == two).count(), 1);
    titles_lead(&back, &doc);
    whole(&back, &doc);
}

#[test]
fn a_chapter_page_gone_with_another_template_is_put_back_before_its_spread() {
    use Template::*;
    let doc = story(&[("One", 6), ("Two", 5)]);
    let two = doc.sequence.sections[1].id;
    for chapter_start in [ChapterStart::NewSpread, ChapterStart::Continuous] {
        for first_page in [FirstPage::Left, FirstPage::Right] {
            let pairs = Pairs { chapter_start, first_page };
            let case = format!("{chapter_start:?} {first_page:?}");
            let mut edition = legacy_book();
            let before = layout(&edition, &doc, pairs);
            let s = before.spreads.iter().find(|s| opens(s) == Some(two)).unwrap().clone();
            let title = s.frames.iter().find(|f| f.content == Content::Section { section: two }).unwrap();
            let side = if title.rect.side() == 0 { Side::Left } else { Side::Right };
            act(&mut edition, &doc, pairs, Action::SetTemplate { spread: s.id, side, template: Blank });
            assert!(!shown_titles(&layout(&edition, &doc, pairs)).contains(&two), "{case}");
            // Put back: the spread stays as made, and the title page comes before it.
            let ops = plan(&edition, &doc, pairs, &[Action::RestoreChapterPage { section: two }]).unwrap();
            assert!(matches!(&ops[..], [EditionOp::SetSpread { spread }] if spread.opens.is_none()), "{case}");
            apply(&mut edition, &ops).unwrap();
            let back = layout(&edition, &doc, pairs);
            assert!(spread(&back, s.id).pinned, "{case}: still pinned");
            assert_eq!(shown_titles(&back).iter().filter(|x| **x == two).count(), 1, "{case}: the title once");
            titles_lead(&back, &doc);
            whole(&back, &doc);
            assert!(plan(&edition, &doc, pairs, &[Action::RestoreChapterPage { section: two }]).is_err());
            // Reset to template: as it was at first.
            act(&mut edition, &doc, pairs, Action::ResetSpread { spread: s.id });
            assert_eq!(layout(&edition, &doc, pairs), before, "{case}");
        }
    }
}

#[test]
fn a_book_from_before_chapter_pages_opens_chapters_with_title_and_photo() {
    let old: Edition = serde_json::from_str(r#"{"layout":{"type":"book","spreads":[]}}"#).unwrap();
    let book = old.as_book().unwrap();
    assert_eq!(book.chapter_pages, ChapterPages::TitleAndPhoto);
    assert!(book.untitled.is_empty());
    assert!(history::Document::unreadable(&old).is_none());
    let mut e = legacy_book();
    apply(&mut e, &[EditionOp::SetChapterPages { pages: ChapterPages::None }]).unwrap();
    apply(&mut e, &[EditionOp::RemoveChapterPage { section: SectionId::new() }]).unwrap();
    let back: Edition = serde_json::from_str(&serde_json::to_string(&e).unwrap()).unwrap();
    assert_eq!(back, e);
    // A way a newer build wrote: read-only, and not set by this one.
    let newer: Edition = serde_json::from_str(r#"{"layout":{"type":"book","chapter_pages":"in_margin"}}"#).unwrap();
    assert_eq!(newer.as_book().unwrap().chapter_pages, ChapterPages::Unknown);
    assert!(history::Document::unreadable(&newer).is_some());
    assert!(apply(&mut e, &[EditionOp::SetChapterPages { pages: ChapterPages::Unknown }]).is_err());
    let doc = story(&[("One", 2)]);
    assert!(plan(&e, &doc, LEFT, &[Action::SetChapterPages { mode: ChapterPages::Unknown }]).is_err());
}

#[test]
fn one_photo_per_spread_puts_each_photo_on_a_right_page_of_its_own() {
    use crate::edition::Pairing;
    use Template::*;
    let doc = story(&[("One", 4), ("", 3)]);
    let mut edition = legacy_book();
    // A book from before the setting lays out facing pages.
    assert_eq!(layout(&edition, &doc, RIGHT).pairing, Pairing::Facing);
    act(&mut edition, &doc, RIGHT, Action::SetChapterStart { start: ChapterOpening::Continue });
    let before = layout(&edition, &doc, RIGHT);
    let ops = act(&mut edition, &doc, RIGHT, Action::SetPairing { pairing: Pairing::OnePerSpread });
    assert_eq!(ops, vec![EditionOp::SetPairing { pairing: Pairing::OnePerSpread }]);
    let l = layout(&edition, &doc, RIGHT);
    assert_eq!(l.pairing, Pairing::OnePerSpread);
    whole(&l, &doc);
    assert!(l.spreads.len() > before.spreads.len(), "more spreads than facing pages take");
    for s in &l.spreads {
        let photos = photo_frames(s);
        assert!(photos.len() <= 1, "one photo a spread at most: {:?}", s.template);
        if !photos.is_empty() {
            assert_eq!(s.template, [Blank, Margin], "the photo on the right, the left page blank");
            assert!(s.sides[1].slots.len() == 1 && s.sides[0].slots.is_empty());
        }
    }
    assert_eq!(l.spreads.iter().filter(|s| !photo_frames(s).is_empty()).count(), 7, "one spread per photo");
    // Back to facing pages: the book as it was.
    act(&mut edition, &doc, RIGHT, Action::SetPairing { pairing: Pairing::Facing });
    assert_eq!(templates(&layout(&edition, &doc, RIGHT)), templates(&before));
    // A way a newer build wrote is not one to set, and opens the book read-only.
    assert!(plan(&edition, &doc, RIGHT, &[Action::SetPairing { pairing: Pairing::Unknown }]).is_err());
    assert!(apply(&mut edition, &[EditionOp::SetPairing { pairing: Pairing::Unknown }]).is_err());
    let newer: Edition = serde_json::from_str(r#"{"layout":{"type":"book","pairing":"three_up"}}"#).unwrap();
    assert_eq!(newer.as_book().unwrap().pairing, Some(Pairing::Unknown));
    assert!(history::Document::unreadable(&newer).is_some());
    let old: Edition = serde_json::from_str(r#"{"layout":{"type":"book"}}"#).unwrap();
    assert_eq!(old.as_book().unwrap().pairing, None, "a book from before the setting");
    assert_eq!(old.as_book().unwrap().pairs(), Pairing::Facing);
    let back: Edition = serde_json::from_str(&serde_json::to_string(&edition).unwrap()).unwrap();
    assert_eq!(back, edition);
}

/// The rects of the captions and photo frames of every template on every page `side` of
/// `format`, as the layout puts them.
fn caption_boxes(format: &Format, template: Template, side: usize) -> (Vec<Rect>, Vec<Rect>) {
    let photos: Vec<Rect> = template_frames(template, side, format, Some(CaptionBox::default()))
        .into_iter()
        .filter(|(k, _)| *k == Kind::Photo)
        .map(|(_, r)| r)
        .collect();
    let mut sorted = photos.clone();
    sorted.sort_by(reading);
    let captions =
        sorted.iter().enumerate().map(|(i, r)| caption_rect(r, i as u32 + 1, format, CaptionBox::default())).collect();
    (photos, captions)
}

fn overlap(a: &Rect, b: &Rect) -> bool {
    let e = 1e-9;
    a.x < b.x + b.w - e && b.x < a.x + a.w - e && a.y < b.y + b.h - e && b.y < a.y + a.h - e
}

#[test]
fn captions_fit_between_the_photos_of_every_template_at_every_page_size() {
    let sizes = [
        (148.0, 210.0),
        (176.0, 250.0),
        (200.0, 250.0),
        (240.0, 300.0),
        (300.0, 300.0),
        (300.0, 210.0),
        (210.0, 297.0),
    ];
    let templates =
        [Template::Full, Template::Margin, Template::Window, Template::TwoTall, Template::TwoWide, Template::Four];
    for (width, height) in sizes {
        for margins in [
            Margins { outer: 15.0, inner: 20.0, top: 18.0, bottom: 26.0 },
            Margins { outer: 8.0, inner: 8.0, top: 8.0, bottom: 8.0 },
            Margins { outer: 8.0, inner: 8.0, top: 8.0, bottom: 3.0 },
            Margins { outer: 0.0, inner: 0.0, top: 0.0, bottom: 0.0 },
        ] {
            let format = Format { width, height, bleed: 3.0, margins };
            for side in 0..2 {
                let m = format.page_margins(side);
                for template in templates {
                    let (photos, captions) = caption_boxes(&format, template, side);
                    assert_eq!(photos.len(), photos_in(template));
                    let at = format!("{template:?} {width}x{height} {margins:?} side {side}");
                    let many = photos.len() > 1;
                    for (i, c) in captions.iter().enumerate() {
                        assert!(
                            c.x >= side as f64 - 1e-9 && c.x + c.w <= side as f64 + 1.0 + 1e-9,
                            "{at}: caption {i} on its page"
                        );
                        assert!(c.y >= 0.0 && c.y + c.h <= 1.0 + 1e-9, "{at}: caption {i} on the page");
                        if many {
                            assert!(
                                c.x >= side as f64 + m.left - 1e-9 && c.x + c.w <= side as f64 + 1.0 - m.right + 1e-9,
                                "{at}: caption {i} in the margins"
                            );
                            assert!(c.y + c.h <= 1.0 - m.bottom + 1e-9, "{at}: caption {i} above the bottom margin");
                        }
                        for (j, c2) in captions.iter().enumerate().skip(i + 1) {
                            assert!(!overlap(c, c2), "{at}: captions {i} and {j} overlap");
                        }
                        for (j, p) in photos.iter().enumerate() {
                            // Only a photo up to the page's edge has its caption over it.
                            if template != Template::Full {
                                assert!(!overlap(c, p), "{at}: caption {i} over photo {j}");
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_single_photo_keeps_room_for_its_caption_only_when_the_margin_has_none() {
    let usual = Format::default();
    for template in [Template::Margin, Template::Window] {
        let (with, without) = (
            template_frames(template, 0, &usual, Some(CaptionBox::default())),
            template_frames(template, 0, &usual, None),
        );
        assert_eq!(with, without, "{template:?} keeps its size with the usual margins");
        let tight = Format { margins: Margins { outer: 8.0, inner: 8.0, top: 8.0, bottom: 2.0 }, ..Format::default() };
        let (with, without) = (
            template_frames(template, 0, &tight, Some(CaptionBox::default())),
            template_frames(template, 0, &tight, None),
        );
        assert!(
            with[0].1.y + with[0].1.h < without[0].1.y + without[0].1.h,
            "{template:?} is lifted off a tiny margin"
        );
    }
}

#[test]
fn a_spread_pinned_or_rebuilt_with_captions_off_keeps_its_caption_frames_for_later() {
    use crate::edition::CaptionMode;
    let doc = story(&[("", 4)]);
    let mut edition = legacy_book();
    act(&mut edition, &doc, RIGHT, Action::SetCaptions { mode: CaptionMode::None });
    let first = layout(&edition, &doc, RIGHT).spreads[0].clone();
    assert!(!first.frames.iter().any(|f| matches!(f.content, Content::Caption { .. })));
    // Nudge a photo while captions are off, which pins the spread, then show them again.
    let photo = first.frames.iter().find(|f| matches!(f.content, Content::Slot { .. })).unwrap();
    let rect = Rect { x: photo.rect.x + 0.01, ..photo.rect };
    act(&mut edition, &doc, RIGHT, Action::MoveFrame { spread: first.id, frame: photo.id, rect });
    // Re-template it while captions are off: its caption frames stay.
    act(
        &mut edition,
        &doc,
        RIGHT,
        Action::SetTemplate { spread: first.id, side: Side::Right, template: Template::Four },
    );
    act(&mut edition, &doc, RIGHT, Action::SetCaptions { mode: CaptionMode::FromC1 });
    let shown = layout(&edition, &doc, RIGHT).spreads[0].clone();
    assert!(shown.pinned);
    let captions = shown.frames.iter().filter(|f| matches!(f.content, Content::Caption { .. })).count();
    let photos = shown.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })).count();
    assert!(photos > 0 && captions == photos, "a caption frame for each photo again: {captions} of {photos}");
}

#[test]
fn a_captions_box_sized_by_hand_stays_so_and_captions_share_one_size() {
    use crate::edition::CaptionMode;
    use crate::text::{TextSize, TextStyles};
    let doc = story(&[("", 4)]);
    let mut edition = legacy_book();
    let first = layout(&edition, &doc, RIGHT).spreads[0].clone();
    let cap = first.frames.iter().find(|f| matches!(f.content, Content::Caption { .. })).unwrap().clone();
    // Its corner dragged: twice as high and a little narrower.
    let rect = Rect { w: cap.rect.w * 0.8, h: cap.rect.h * 2.0, ..cap.rect };
    act(&mut edition, &doc, RIGHT, Action::MoveFrame { spread: first.id, frame: cap.id, rect });
    let find = |e: &Edition| {
        let s = layout(e, &doc, RIGHT).spreads[0].clone();
        s.frames.iter().find(|f| f.content == cap.content).map(|f| (f.id, f.rect))
    };
    assert_eq!(find(&edition), Some((cap.id, rect)), "kept where it was sized, the spread pinned");
    // Captions off and on again: the box is as it was sized.
    act(&mut edition, &doc, RIGHT, Action::SetCaptions { mode: CaptionMode::None });
    assert_eq!(find(&edition), None);
    act(&mut edition, &doc, RIGHT, Action::SetCaptions { mode: CaptionMode::FromC1 });
    assert_eq!(find(&edition), Some((cap.id, rect)));
    // Captions share one size: the kind takes no Auto (a caption of its own still may).
    let mut styles = TextStyles::default();
    styles.caption.style.size = Some(TextSize::Auto);
    act(&mut edition, &doc, RIGHT, Action::SetTextStyles { styles: Box::new(styles) });
    let looks = layout(&edition, &doc, RIGHT).looks;
    assert!(matches!(looks.caption.size, TextSize::Pt(_)), "{:?}", looks.caption.size);
}

#[test]
fn photos_keep_their_size_when_no_captions_are_shown() {
    let format = Format::default();
    for template in [Template::TwoWide, Template::Four] {
        let with = template_frames(template, 0, &format, Some(CaptionBox::default()));
        let without = template_frames(template, 0, &format, None);
        assert!(with[0].1.h < without[0].1.h, "{template:?} gives room to the captions");
    }
}

#[test]
fn the_captions_setting_decides_which_captions_a_book_shows() {
    use crate::edition::CaptionMode;
    let doc = story(&[("", 4)]);
    let mut edition = legacy_book();
    let captions = |e: &Edition| {
        layout(e, &doc, RIGHT)
            .spreads
            .iter()
            .flat_map(|s| s.frames.iter())
            .filter(|f| matches!(f.content, Content::Caption { .. }))
            .count()
    };
    // A book from before the setting shows captions as before.
    let old: Edition = serde_json::from_str(r#"{"layout":{"type":"book"}}"#).unwrap();
    assert_eq!(old.as_book().unwrap().captions, CaptionMode::FromC1);
    assert_eq!(captions(&edition), 4);
    let ops = act(&mut edition, &doc, RIGHT, Action::SetCaptions { mode: CaptionMode::None });
    assert_eq!(ops, vec![EditionOp::SetCaptionMode { mode: CaptionMode::None }]);
    assert_eq!(layout(&edition, &doc, RIGHT).captions, CaptionMode::None);
    assert_eq!(captions(&edition), 0);
    act(&mut edition, &doc, RIGHT, Action::SetCaptions { mode: CaptionMode::Typed });
    assert_eq!(captions(&edition), 4);
    assert!(plan(&edition, &doc, RIGHT, &[Action::SetCaptions { mode: CaptionMode::Unknown }]).is_err());
    let newer: Edition = serde_json::from_str(r#"{"layout":{"type":"book","captions":"loud"}}"#).unwrap();
    assert!(history::Document::unreadable(&newer).is_some());
}

#[test]
fn text_styles_move_titles_text_pages_and_captions_and_old_books_stay_as_they_were() {
    use crate::text::{CaptionKind, TextKind, TextSize, TextStyle, TextStyles};
    let doc = story(&[("Harbour", 4)]);
    let mut edition = legacy_book();
    let before = layout(&edition, &doc, RIGHT);
    assert_eq!(before.styles, TextStyles::default());
    let title = |l: &BookLayout| {
        l.spreads
            .iter()
            .flat_map(|s| s.frames.iter())
            .find(|f| matches!(f.content, Content::Section { .. }))
            .unwrap()
            .rect
    };
    let caption = |l: &BookLayout| {
        l.spreads
            .iter()
            .flat_map(|s| s.frames.iter())
            .find(|f| matches!(f.content, Content::Caption { .. }))
            .unwrap()
            .rect
    };
    let side = title(&before).side();
    assert_eq!(title(&before), crate::text::text_band(&before.format, side), "where it always was");
    let styles = TextStyles {
        title: TextKind {
            style: TextStyle { size: Some(TextSize::Pt(30.0)), ..TextStyle::default() },
            frame: Some(Rect { x: 0.0, y: 0.0, w: 1.0, h: 0.2 }),
        },
        caption: CaptionKind { height: Some(0.06), gap: Some(0.01), ..CaptionKind::default() },
        ..TextStyles::default()
    };
    let ops = act(&mut edition, &doc, RIGHT, Action::SetTextStyles { styles: Box::new(styles.clone()) });
    assert_eq!(ops, vec![EditionOp::SetTextStyles { styles: Box::new(styles.clone()) }]);
    let after = layout(&edition, &doc, RIGHT);
    let m = after.format.page_margins(side);
    assert!((title(&after).y - m.top).abs() < 1e-9, "the title sits in its box, at the top of the margins");
    assert!((caption(&after).h - 0.06).abs() < 1e-9);
    assert_eq!(after.looks.title.size, TextSize::Pt(30.0));
    // Typing in a size, step by step, is one change.
    assert_eq!(Action::SetTextStyles { styles: Box::new(styles.clone()) }.coalesce(), Some("text styles"));
    let mut bad = styles.clone();
    bad.text.style.colour = Some("blue".into());
    assert!(plan(&edition, &doc, RIGHT, &[Action::SetTextStyles { styles: Box::new(bad) }]).is_err());
    let newer: Edition =
        serde_json::from_str(r#"{"layout":{"type":"book","styles":{"title":{"style":{"align":"distributed"}}}}}"#)
            .unwrap();
    assert!(history::Document::unreadable(&newer).is_some());
}

#[test]
fn page_numbers_follow_the_books_rules() {
    use crate::text::{FolioSkip, Folios};
    let doc = story(&[("Harbour", 3)]);
    // A book from before the setting numbers every page, the inside of the cover apart.
    let mut edition = legacy_book();
    if let crate::edition::Layout::Book(b) = &mut edition.layout {
        b.folios = None;
    }
    let shown = |e: &Edition| {
        layout(e, &doc, RIGHT)
            .spreads
            .iter()
            .flat_map(|s| (0..2).filter(|&i| s.pages[i].is_some()).map(move |i| s.folios[i]))
            .collect::<Vec<_>>()
    };
    assert!(shown(&edition).iter().all(|s| *s));
    let l = layout(&edition, &doc, RIGHT);
    assert!(!l.spreads[0].folios[0] && l.spreads[0].pages[0].is_none(), "no number on the inside of the cover");
    // Not on chapter title pages.
    let folios = Folios { show: true, not_on: [FolioSkip::TitlePage].into(), ..Folios::default() };
    act(&mut edition, &doc, RIGHT, Action::SetFolios { folios: folios.clone() });
    let l = layout(&edition, &doc, RIGHT);
    assert_eq!(l.folios, folios);
    for s in &l.spreads {
        for i in 0..2 {
            let titled = s.sides[i].chapter.is_some();
            if s.pages[i].is_some() {
                assert_eq!(s.folios[i], !titled, "page {:?}", s.pages[i]);
            }
        }
    }
    // Full-bleed photos.
    act(&mut edition, &doc, RIGHT, Action::SetDefaultLayout { layout: crate::edition::PageDefault::Full });
    act(
        &mut edition,
        &doc,
        RIGHT,
        Action::SetFolios { folios: Folios { show: true, not_on: [FolioSkip::FullBleed].into(), ..Folios::default() } },
    );
    let l = layout(&edition, &doc, RIGHT);
    let photo_pages =
        l.spreads.iter().flat_map(|s| (0..2).filter(|&i| !s.sides[i].slots.is_empty()).map(move |i| s.folios[i]));
    assert!(photo_pages.into_iter().all(|f| !f));
    // None at all.
    act(&mut edition, &doc, RIGHT, Action::SetFolios { folios: Folios { show: false, ..Folios::default() } });
    assert!(shown(&edition).iter().all(|s| !*s));
    // A new book leaves out full-bleed, title and blank pages.
    let new = Edition::book(crate::VersionId::new());
    assert_eq!(new.as_book().unwrap().folios, Some(Folios::new_book()));
}

#[test]
fn one_text_gets_a_look_of_its_own_and_can_be_hidden() {
    use crate::text::{TextOf, TextOwn, TextSize, TextStyle};
    let doc = story(&[("Harbour", 3)]);
    let mut edition = legacy_book();
    let caption = |l: &BookLayout| {
        l.spreads
            .iter()
            .flat_map(|s| s.frames.iter())
            .find(|f| matches!(f.content, Content::Caption { .. }))
            .unwrap()
            .clone()
    };
    let before = layout(&edition, &doc, RIGHT);
    let first = caption(&before);
    assert_eq!(first.look.as_ref(), Some(&before.looks.caption), "its kind's look");
    assert!(!first.hidden);
    let Content::Caption { slot } = first.content else { unreachable!() };
    let of = TextOf::Caption { slot };
    let own =
        TextOwn { of, style: TextStyle { size: Some(TextSize::Pt(14.0)), ..TextStyle::default() }, hidden: false };
    act(&mut edition, &doc, RIGHT, Action::SetTextOwn { own: Box::new(own.clone()) });
    let after = layout(&edition, &doc, RIGHT);
    let look = caption(&after).look.unwrap();
    assert_eq!((look.pt, look.colour.as_str()), (14.0, before.looks.caption.colour.as_str()));
    let others = after
        .spreads
        .iter()
        .flat_map(|s| s.frames.iter())
        .filter(|f| matches!(f.content, Content::Caption { slot: s } if s != slot));
    assert!(others.into_iter().all(|f| f.look.as_ref() == Some(&after.looks.caption)), "only that one");
    // A run of changes to one text is one step; to another, a step of its own.
    assert_eq!(Action::SetTextOwn { own: Box::new(own.clone()) }.coalesce(), Some("text look"));
    let a = EditionOp::SetTextOwn { own: Box::new(own.clone()) };
    let b = EditionOp::SetTextOwn {
        own: Box::new(TextOwn { of: TextOf::Insert { insert: crate::edition::InsertId::new() }, ..own.clone() }),
    };
    assert_ne!(a.target(), b.target());
    // Hidden.
    act(&mut edition, &doc, RIGHT, Action::SetTextOwn { own: Box::new(TextOwn { hidden: true, ..own.clone() }) });
    let back: Edition = serde_json::from_str(&serde_json::to_string(&edition).unwrap()).unwrap();
    assert_eq!(back, edition, "kept and read back");
    assert!(caption(&layout(&edition, &doc, RIGHT)).hidden);
    // Nothing of its own: the entry goes.
    act(
        &mut edition,
        &doc,
        RIGHT,
        Action::SetTextOwn { own: Box::new(TextOwn { of, style: TextStyle::default(), hidden: false }) },
    );
    assert!(edition.as_book().unwrap().texts.is_empty());
    let newer: Edition =
        serde_json::from_str(r#"{"layout":{"type":"book","texts":[{"of":{"type":"margin_note"},"style":{}}]}}"#)
            .unwrap();
    assert!(history::Document::unreadable(&newer).is_some());
}

#[test]
fn a_page_number_shown_or_hidden_by_hand_wins_over_the_rules() {
    let doc = story(&[("Harbour", 3)]);
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, RIGHT);
    let (at, side) =
        l.spreads.iter().enumerate().find_map(|(i, s)| (0..2).find(|&k| s.folios[k]).map(|k| (i, k))).unwrap();
    let page = l.spreads[at].pages[side].unwrap();
    act(&mut edition, &doc, RIGHT, Action::SetFolioPage { page, show: Some(false) });
    assert!(!layout(&edition, &doc, RIGHT).spreads[at].folios[side]);
    // Kept and read back as a book is (inside its tagged layout: page numbers as text).
    let back: Edition = serde_json::from_str(&serde_json::to_string(&edition).unwrap()).unwrap();
    assert_eq!(back, edition);
    act(
        &mut edition,
        &doc,
        RIGHT,
        Action::SetFolios { folios: crate::text::Folios { show: false, ..Default::default() } },
    );
    act(&mut edition, &doc, RIGHT, Action::SetFolioPage { page, show: Some(true) });
    let l = layout(&edition, &doc, RIGHT);
    assert!(l.spreads[at].folios[side], "shown by hand, though the book shows none");
    assert_eq!(l.spreads.iter().flat_map(|s| s.folios).filter(|f| *f).count(), 1);
    act(&mut edition, &doc, RIGHT, Action::SetFolioPage { page, show: None });
    assert!(!layout(&edition, &doc, RIGHT).spreads[at].folios[side]);
}

#[test]
fn a_text_added_anywhere_takes_the_added_look_stays_through_a_layout_and_goes_when_taken_away() {
    let doc = story(&[("Harbour", 4)]);
    let mut edition = legacy_book();
    let l = layout(&edition, &doc, RIGHT);
    let s = l.spreads.iter().find(|s| s.template[0] != Template::Spread && s.pages[0].is_some()).unwrap().clone();
    let id = FrameId::new();
    act(&mut edition, &doc, RIGHT, Action::AddText { spread: s.id, side: Side::Left, frame: id, rect: None });
    let l = layout(&edition, &doc, RIGHT);
    let laid = l.spreads.iter().find(|x| x.id == s.id).unwrap();
    assert!(laid.pinned, "a text added pins its spread");
    let f = laid.frames.iter().find(|f| f.id == id).expect("added");
    assert_eq!(f.content, Content::Text { text: String::new(), added: true });
    assert_eq!(f.look.as_ref(), Some(&l.looks.added));
    let book = edition.as_book().unwrap();
    assert_eq!(f.rect, book.styles.added_box(&book.format, 0));
    assert!(
        plan(&edition, &doc, RIGHT, &[Action::AddText { spread: s.id, side: Side::Left, frame: id, rect: None }])
            .is_err(),
        "an id of its own"
    );
    // Kept and read back; through another layout of its page.
    let back: Edition = serde_json::from_str(&serde_json::to_string(&edition).unwrap()).unwrap();
    assert_eq!(back, edition);
    act(&mut edition, &doc, RIGHT, Action::SetTemplate { spread: s.id, side: Side::Left, template: Template::Four });
    let l = layout(&edition, &doc, RIGHT);
    assert!(l.spreads.iter().find(|x| x.id == s.id).unwrap().frames.iter().any(|f| f.id == id));
    // A layout with a text frame of its own: the added text stays one, and where it was.
    let rect = l.spreads.iter().find(|x| x.id == s.id).unwrap().frames.iter().find(|f| f.id == id).unwrap().rect;
    act(&mut edition, &doc, RIGHT, Action::SetTemplate { spread: s.id, side: Side::Left, template: Template::Text });
    let l = layout(&edition, &doc, RIGHT);
    let frames = &l.spreads.iter().find(|x| x.id == s.id).unwrap().frames;
    let added: Vec<_> = frames.iter().filter(|f| matches!(f.content, Content::Text { added: true, .. })).collect();
    assert_eq!(added.len(), 1, "not copied into the layout's text frame");
    assert_eq!((added[0].id, added[0].rect), (id, rect));
    assert!(
        frames.iter().any(|f| f.content == Content::Text { text: String::new(), added: false }),
        "the layout's own text frame"
    );
    // A template's text frame is not taken away so; the added one is.
    let photo = l.spreads.iter().find(|x| x.id == s.id).unwrap().frames.iter().find(|f| f.id != id).unwrap().id;
    assert!(plan(&edition, &doc, RIGHT, &[Action::RemoveText { spread: s.id, frame: photo }]).is_err());
    act(&mut edition, &doc, RIGHT, Action::RemoveText { spread: s.id, frame: id });
    let l = layout(&edition, &doc, RIGHT);
    assert!(!l.spreads.iter().find(|x| x.id == s.id).unwrap().frames.iter().any(|f| f.id == id));
}
