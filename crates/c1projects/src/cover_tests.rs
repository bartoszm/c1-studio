use super::*;
use crate::book::{Action, BookLayout, Pairs, keys, layout_shaped, photo_keys, plan};
use crate::edition::{Edition, EditionOp, PhotoCrop, apply};
use crate::history::Document;
use crate::{Doc, Section, SectionId, Slot, SlotId, SlotKind, VersionId};

fn story(n: usize) -> Doc {
    let slots = (0..n)
        .map(|i| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{i}")), note: String::new() })
        .collect();
    let mut doc = Doc::default();
    doc.sequence.sections = vec![Section { id: SectionId::new(), title: String::new(), note: String::new(), slots }];
    doc
}

fn laid(e: &Edition, doc: &Doc) -> BookLayout {
    let shapes = photo_keys(e, doc).into_iter().map(|k| (k, (6000, 4000))).collect();
    layout_shaped(e, doc, Pairs::default(), &shapes)
}

fn covered(cover: Cover, doc: &Doc) -> Edition {
    let mut e = Edition::book(VersionId::new());
    let action = Action::SetCover { cover: Some(Box::new(cover)) };
    let ops = plan(&e, doc, Pairs::default(), &[action]).unwrap();
    apply(&mut e, &ops).unwrap();
    e
}

#[test]
fn a_cover_turned_on_shows_the_books_first_photo_and_changes_no_page() {
    let doc = story(4);
    let plain = laid(&Edition::book(VersionId::new()), &doc);
    assert!(plain.cover.is_none());
    let with = laid(&covered(Cover::default(), &doc), &doc);
    assert_eq!((with.page_count, with.spreads.len()), (plain.page_count, plain.spreads.len()));
    let cover = with.cover.as_ref().unwrap();
    let photo = cover.pages[0].photo.as_ref().unwrap();
    assert_eq!(photo.key.as_deref(), Some("k0"));
    assert_eq!(photo.rect, Rect { x: 1.0, y: 0.0, w: 1.0, h: 1.0 }, "the front is a right page, to its edges");
    let words = cover.pages[0].text.as_ref().unwrap();
    assert_eq!((words.text.as_ref(), words.look.colour.as_str()), (None, "#ffffff"), "the book's name");
    assert!(cover.pages[1..].iter().all(|p| p.photo.is_none() && p.text.is_none()), "the rest is blank");
    // Taken off again.
    let mut e = covered(Cover::default(), &doc);
    apply(&mut e, &[EditionOp::SetCover { cover: None }]).unwrap();
    assert!(laid(&e, &doc).cover.is_none());
}

#[test]
fn its_photos_are_the_ones_chosen_else_the_books_first_and_last() {
    let doc = story(3);
    let page = |layout| CoverPage { layout, ..CoverPage::default() };
    let crop = Crop::centred(None);
    let cover = Cover {
        front: CoverPage {
            photo: Some("elsewhere".into()),
            crop: Some(PhotoCrop { key: "elsewhere".into(), crop }),
            ..page(CoverLayout::Whole)
        },
        inside_front: CoverPage {
            photo: Some("elsewhere".into()),
            crop: Some(PhotoCrop { key: "elsewhere".into(), crop }),
            ..page(CoverLayout::Full)
        },
        inside_back: page(CoverLayout::Title),
        back: CoverPage { crop: Some(PhotoCrop { key: "k0".into(), crop }), ..page(CoverLayout::Full) },
    };
    let e = covered(cover, &doc);
    let l = laid(&e, &doc);
    let pages = &l.cover.as_ref().unwrap().pages;
    let front = pages[0].photo.as_ref().unwrap();
    assert_eq!((front.key.as_deref(), front.crop), (Some("elsewhere"), None), "a whole photo is not cropped");
    assert_eq!(pages[1].photo.as_ref().unwrap().crop, Some(crop));
    let shape = front.rect.w * l.format.width / (front.rect.h * l.format.height);
    assert!((shape - 1.5).abs() < 1e-6 && front.rect.side() == 1, "all of it: {front:?}");
    let back = pages[3].photo.as_ref().unwrap();
    assert_eq!(
        (back.key.as_deref(), back.crop, back.rect.side()),
        (Some("k2"), None, 0),
        "another photo's crop is not its"
    );
    assert_eq!(pages[2].text.as_ref().unwrap().text.as_deref(), Some(""), "only the front takes the name");
    // Its photos are asked for, and counted among the book's.
    assert!(photo_keys(&e, &doc).contains(&"elsewhere".to_owned()) && keys(&l).contains(&"elsewhere".to_owned()));
    // A book with no photos has a cover with none.
    let empty = laid(&covered(Cover::default(), &story(0)), &story(0));
    assert_eq!(empty.cover.unwrap().pages[0].photo.as_ref().unwrap().key, None);
}

#[test]
fn a_photo_round_the_cover_is_one_across_the_back_and_the_front() {
    let doc = story(3);
    let crop = Crop { zoom: 1.0, cx: 0.4, cy: 0.5 };
    let front = CoverPage {
        layout: CoverLayout::Around,
        photo: Some("k1".into()),
        crop: Some(PhotoCrop { key: "k1".into(), crop }),
        ..CoverPage::default()
    };
    let inside_front = CoverPage { layout: CoverLayout::Around, ..CoverPage::default() };
    let l = laid(&covered(Cover { front, inside_front, ..Cover::default() }, &doc), &doc);
    let pages = &l.cover.as_ref().unwrap().pages;
    let across = pages[0].photo.as_ref().unwrap();
    assert_eq!((across.rect, across.crop), (Rect { x: 0.0, y: 0.0, w: 2.0, h: 1.0 }, Some(crop)));
    assert_eq!(pages[3].photo.as_ref(), Some(across), "the back has the same photo in the same place");
    assert_eq!(pages[3].text.as_ref().unwrap().text.as_deref(), Some(""), "the name is the front's");
    assert_eq!(pages[1].layout, CoverLayout::Full, "nothing is beside an inner page");
}

#[test]
fn its_words_stand_where_they_are_put_and_more_can_be_added() {
    let doc = story(2);
    let at = Rect { x: 0.1, y: 0.7, w: 0.5, h: 0.1 };
    let more = |at| vec![CoverText { text: "No. 1".into(), at, style: TextStyle::default() }];
    let front = CoverPage { layout: CoverLayout::PhotoTitle, at: Some(at), more: more(at), ..CoverPage::default() };
    let back = CoverPage { more: more(at), ..CoverPage::default() };
    let cover = Cover { front, back, ..Cover::default() };
    let kept = serde_json::to_string(&cover).unwrap();
    assert_eq!(serde_json::from_str::<Cover>(&kept).unwrap(), cover);
    let l = laid(&covered(cover, &doc), &doc);
    let pages = &l.cover.as_ref().unwrap().pages;
    let right = Rect { x: 1.1, ..at };
    let title = pages[0].text.as_ref().unwrap();
    assert_eq!((title.rect, title.placed, title.text.as_ref()), (right, true, None), "still the book's name");
    let added = &pages[0].more[0];
    assert_eq!((added.rect, added.look.colour.as_str()), (right, "#ffffff"), "white over a photo");
    assert!(added.look.pt < title.look.pt);
    // On a blank page too, on its own side of the open book.
    assert!(pages[3].text.is_none() && pages[3].more[0].rect == at && pages[3].more[0].look.colour != "#ffffff");
    let off = CoverPage { more: more(Rect { x: 0.8, ..at }), ..CoverPage::default() };
    let op = EditionOp::SetCover { cover: Some(Box::new(Cover { back: off, ..Cover::default() })) };
    assert!(apply(&mut Edition::book(VersionId::new()), &[op]).is_err(), "not past its page");
}

#[test]
fn a_cover_of_a_newer_build_is_not_changed_here() {
    let read = |json: &str| serde_json::from_str::<Cover>(json).unwrap();
    let newer = read(r#"{"front":{"layout":"spiral"}}"#);
    assert!(!newer.is_known());
    let mut e = Edition::book(VersionId::new());
    let op = EditionOp::SetCover { cover: Some(Box::new(newer.clone())) };
    assert!(!op.is_known() && apply(&mut e, &[op]).is_err());
    let crate::edition::Layout::Book(book) = &mut e.layout else { unreachable!() };
    book.cover = Some(Box::new(newer));
    assert!(e.unreadable().is_some());
    // And one kept reads back as it was; a book with none writes nothing of it.
    let cover = Cover { back: CoverPage { text: Some("x".into()), ..CoverPage::default() }, ..Cover::default() };
    assert_eq!(read(&serde_json::to_string(&cover).unwrap()), cover);
    let plain = serde_json::to_string(&Edition::book(VersionId::new())).unwrap();
    assert!(!plain.contains("cover"));
}
