use std::collections::HashMap;

use c1export::book::{self, Options as BookOptions, PhotoInfo};
use c1export::impose::{self, Imposition};
use c1export::{Align, ExportDoc, Item, MmRect, TextRole, VAlign};
use c1projects::book::Pairs;
use c1projects::edition::{Edition, EditionOp, Format, Margins, PageDefault};
use c1projects::{Doc, FirstPage, Op, PhotoRef, SectionId, Slot, SlotId, SlotKind, VersionId, apply};

use super::*;

/// An A5 book of `n` photos with a title page, the second photo captioned, laid out with `default`.
fn zine(n: usize, default: PageDefault) -> ExportDoc {
    let section = SectionId::new();
    let mut doc = Doc::new(section);
    let slots: Vec<Slot> = (0..n)
        .map(|i| Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{i}")), note: String::new() })
        .collect();
    let second = slots.get(1).map(|s| s.id);
    let ops = vec![
        Op::AddPhotos {
            photos: (0..n).map(|i| PhotoRef { key: format!("k{i}"), name: format!("P{i}.jpg") }).collect(),
        },
        Op::RenameSection { id: section, title: "Harbour 港".to_owned() },
        Op::InsertSlots { section, after: None, slots },
    ];
    apply(&mut doc, &ops).unwrap();
    let mut edition = Edition::book(VersionId::new());
    let format = Format {
        width: 148.0,
        height: 210.0,
        bleed: 3.0,
        margins: Margins { outer: 10.0, inner: 12.0, top: 12.0, bottom: 16.0 },
    };
    let ops = [EditionOp::SetFormat { format }, EditionOp::SetDefaultLayout { layout: default }];
    c1projects::edition::apply(&mut edition, &ops).unwrap();
    if let Some(slot) = second {
        edition.captions.insert(slot, "Three boats and a gull, Zażółć gęślą jaźń".to_owned());
    }
    let photos: HashMap<String, PhotoInfo> = (0..n)
        .map(|i| (format!("k{i}"), PhotoInfo { shown: Some((600, 400)), available: true, ..PhotoInfo::default() }))
        .collect();
    let layout = c1projects::book::layout(&edition, &doc, Pairs { first_page: FirstPage::Right, ..Pairs::default() });
    book::build(&layout, &edition, &doc, &photos, "Zine", BookOptions::default()).doc
}

/// A small JPEG, a different one for each key.
fn jpeg(key: &str) -> Vec<u8> {
    let shade = key.bytes().fold(0u8, |a, b| a.wrapping_mul(31).wrapping_add(b));
    let image = image::RgbImage::from_fn(60, 40, |x, y| image::Rgb([shade, (x * 4) as u8, (y * 6) as u8]));
    let mut out = std::io::Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
    out.into_inner()
}

fn written(doc: &ExportDoc, how: Imposition, bleed: bool) -> (lopdf::Document, Vec<Problem>, Vec<u8>) {
    let sheets = impose::sheets(doc, how);
    let out =
        write(doc, &sheets, Options { bleed }, &mut |key| Ok(Some(jpeg(key))), &mut |_, _| true).unwrap().unwrap();
    // To look at what the tests write: C1EXPORT_DUMP=<folder> cargo test -p c1export-pdf
    if let Some(dir) = std::env::var_os("C1EXPORT_DUMP") {
        let name = format!("{how:?}-{}-{}.pdf", doc.pages.len(), if bleed { "bleed" } else { "cut" });
        std::fs::write(std::path::Path::new(&dir).join(name), &out.pdf).unwrap();
    }
    (lopdf::Document::load_mem(&out.pdf).unwrap(), out.problems, out.pdf)
}

fn page_boxes(pdf: &lopdf::Document, name: &[u8]) -> Vec<Vec<f32>> {
    pdf.page_iter()
        .map(|id| {
            let page = pdf.get_dictionary(id).unwrap();
            page.get(name).unwrap().as_array().unwrap().iter().map(|n| n.as_float().unwrap()).collect()
        })
        .collect()
}

fn close(a: f32, mm: f64) -> bool {
    (f64::from(a) - mm * PT_PER_MM).abs() < 0.05
}

#[test]
fn a_page_of_the_pdf_is_a_page_of_the_book_cut_to_size() {
    let doc = zine(5, PageDefault::Margin);
    let (pdf, problems, bytes) = written(&doc, Imposition::Singles, false);
    assert!(bytes.starts_with(b"%PDF-"));
    assert_eq!(pdf.get_pages().len(), doc.pages.len());
    for media in page_boxes(&pdf, b"MediaBox") {
        assert!(close(media[2] - media[0], 148.0) && close(media[3] - media[1], 210.0), "{media:?}");
    }
    // A machine without a Japanese font says so; nothing else is wrong.
    assert!(problems.iter().all(|p| p.what.contains("No font")), "{problems:?}");
}

#[test]
fn with_bleed_a_page_is_larger_and_says_where_to_cut() {
    let doc = zine(3, PageDefault::Full);
    let (pdf, _, _) = written(&doc, Imposition::Singles, true);
    let (media, trim) = (page_boxes(&pdf, b"MediaBox"), page_boxes(&pdf, b"TrimBox"));
    for (media, trim) in media.iter().zip(&trim) {
        assert!(close(media[2] - media[0], 154.0) && close(media[3] - media[1], 216.0), "{media:?}");
        assert!(close(trim[2] - trim[0], 148.0) && close(trim[3] - trim[1], 210.0), "{trim:?}");
        assert!(close(trim[0] - media[0], 3.0), "the cut is the bleed in from the edge");
    }
}

#[test]
fn spreads_put_facing_pages_on_one_page_twice_as_wide() {
    let doc = zine(5, PageDefault::Margin);
    let (pdf, _, _) = written(&doc, Imposition::Spreads, false);
    assert_eq!(pdf.get_pages().len(), doc.pages.len() / 2 + 1, "the first page lies alone beside the cover");
    assert!(page_boxes(&pdf, b"MediaBox").iter().all(|m| close(m[2] - m[0], 296.0)));
}

#[test]
fn a_photo_goes_in_once_and_as_the_jpeg_it_is() {
    let mut doc = zine(1, PageDefault::Margin);
    // The same photo on a second page: still one picture in the file.
    let again = doc.pages.iter().find(|p| p.items.iter().any(|i| matches!(i, Item::Image { .. }))).unwrap().clone();
    doc.pages.push(again);
    let (pdf, _, bytes) = written(&doc, Imposition::Singles, false);
    let images: Vec<&lopdf::Stream> = pdf
        .objects
        .values()
        .filter_map(|o| o.as_stream().ok())
        .filter(|s| s.dict.get(b"Subtype").and_then(|t| t.as_name()).is_ok_and(|n| n == b"Image"))
        .collect();
    assert_eq!(images.len(), 1);
    let source = jpeg("k0");
    assert_eq!(images[0].content, source, "the JPEG is stored as it came");
    assert!(bytes.len() < source.len() * 2 + 20_000);
}

#[test]
fn texts_are_set_in_a_font_kept_in_the_file() {
    let doc = zine(2, PageDefault::Margin);
    let texts = doc.pages.iter().flat_map(|p| &p.items).filter(|i| matches!(i, Item::Text { .. })).count();
    assert!(texts > doc.pages.len(), "page numbers (not on the title page), a title and a caption");
    let (pdf, _, _) = written(&doc, Imposition::Singles, false);
    let fonts = pdf
        .objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| d.get(b"Type").and_then(|t| t.as_name()).is_ok_and(|n| n == b"FontDescriptor"))
        .filter(|d| d.has(b"FontFile2") || d.has(b"FontFile3"))
        .count();
    // A machine with no fonts at all writes none, and says so for every text.
    if check(&doc).iter().all(|p| !p.what.contains("No font")) {
        assert!(fonts >= 1);
    }
}

#[test]
fn a_text_too_long_for_its_frame_and_a_lost_photo_are_reported() {
    let mut doc = zine(1, PageDefault::Margin);
    let long = "A sentence that goes on. ".repeat(40);
    for page in &mut doc.pages {
        for item in &mut page.items {
            if let Item::Text { text, role: TextRole::Title, .. } = item {
                *text = long.clone();
            }
        }
    }
    let found = check(&doc);
    assert!(found.iter().any(|p| p.what.contains("its frame")), "{found:?}");
    let sheets = impose::sheets(&doc, Imposition::Singles);
    let out = write(&doc, &sheets, Options::default(), &mut |_| Ok(None), &mut |_, _| true).unwrap().unwrap();
    assert!(out.problems.iter().any(|p| p.what.contains("k0") && p.what.contains("left out")), "{:?}", out.problems);
    assert!(out.problems.iter().any(|p| p.what.contains("its frame")));
}

#[test]
fn writing_stops_when_told_to() {
    let doc = zine(4, PageDefault::Margin);
    let sheets = impose::sheets(&doc, Imposition::Singles);
    let mut asked = 0;
    let out = write(&doc, &sheets, Options::default(), &mut |key| Ok(Some(jpeg(key))), &mut |done, _| {
        asked += 1;
        done < 2
    })
    .unwrap();
    assert!(out.is_none());
    assert_eq!(asked, 3);
}

#[test]
fn a_booklet_is_the_papers_size_with_four_pages_on_a_side() {
    let doc = zine(7, PageDefault::Full);
    let (pdf, _, _) = written(&doc, Imposition::Booklet, false);
    assert_eq!(pdf.get_pages().len(), 2 * doc.pages.len().div_ceil(4), "a front and a back for each paper");
    for media in page_boxes(&pdf, b"MediaBox") {
        assert!(close(media[2] - media[0], 297.0) && close(media[3] - media[1], 210.0), "{media:?}");
    }
    // The title page is drawn at 200/210 of its size from the fold on, and the fold is
    // marked on the front only.
    let drawn = |page: usize| {
        let id = pdf.page_iter().nth(page).unwrap();
        lopdf::content::Content::decode(&pdf.get_page_content(id)).unwrap().operations
    };
    let placed = drawn(0).iter().any(|o| {
        let at: Vec<f32> = o.operands.iter().filter_map(|n| n.as_float().ok()).collect();
        o.operator == "cm" && (at[0] - 200.0 / 210.0).abs() < 1e-4 && close(at[4], 148.5) && close(at[5], 205.0)
    });
    assert!(placed, "{:?}", drawn(0));
    let filled = |page: usize| drawn(page).iter().filter(|o| o.operator == "f").count();
    assert_eq!((filled(0), filled(1)), (4, 0), "two dashes above the pages and two below");
    let (pdf, _, _) = written(&doc, Imposition::BookletFour, false);
    assert_eq!(pdf.get_pages().len(), 2 * doc.pages.len().div_ceil(8));
    for media in page_boxes(&pdf, b"MediaBox") {
        assert!(close(media[2] - media[0], 210.0) && close(media[3] - media[1], 297.0), "{media:?}");
    }
    let (pdf, _, _) = written(&doc, Imposition::OneUp, false);
    assert_eq!(pdf.get_pages().len(), doc.pages.len().next_multiple_of(2));
}

/// What a page of `pdf` draws: where each picture goes and the rectangle it is cut by last,
/// both as x, y, w, h in mm from the page's top left corner.
fn pictures(pdf: &lopdf::Document, page: usize) -> Vec<([f64; 4], [f64; 4])> {
    let id = pdf.page_iter().nth(page).unwrap();
    let high = f64::from(page_boxes(pdf, b"MediaBox")[page][3]);
    let then = |m: [f64; 6], n: [f64; 6]| {
        // `m` first, then `n`.
        [
            m[0] * n[0] + m[1] * n[2],
            m[0] * n[1] + m[1] * n[3],
            m[2] * n[0] + m[3] * n[2],
            m[2] * n[1] + m[3] * n[3],
            m[4] * n[0] + m[5] * n[2] + n[4],
            m[4] * n[1] + m[5] * n[3] + n[5],
        ]
    };
    let bounds = |points: &[(f64, f64)], m: [f64; 6]| {
        let at = points.iter().map(|(x, y)| (x * m[0] + y * m[2] + m[4], high - (x * m[1] + y * m[3] + m[5])));
        let (xs, ys): (Vec<f64>, Vec<f64>) = at.unzip();
        let least = |v: &[f64]| v.iter().copied().fold(f64::INFINITY, f64::min);
        let most = |v: &[f64]| v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let (x, y) = (least(&xs), least(&ys));
        [x, y, most(&xs) - x, most(&ys) - y].map(|v| v / PT_PER_MM)
    };
    let mut out = Vec::new();
    let (mut now, mut kept) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], Vec::new());
    let (mut path, mut cut) = (Vec::new(), [0.0; 4]);
    for o in lopdf::content::Content::decode(&pdf.get_page_content(id)).unwrap().operations {
        let n: Vec<f64> = o.operands.iter().filter_map(|n| n.as_float().ok()).map(f64::from).collect();
        match o.operator.as_str() {
            "q" => kept.push(now),
            "Q" => now = kept.pop().unwrap(),
            "cm" => now = then(n.try_into().unwrap(), now),
            "m" => path = vec![(n[0], n[1])],
            "l" => path.push((n[0], n[1])),
            "re" => path = vec![(n[0], n[1]), (n[0] + n[2], n[1] + n[3])],
            "W" => cut = bounds(&path, now),
            "Do" => out.push((bounds(&[(0.0, 0.0), (1.0, 1.0)], now), cut)),
            _ => {}
        }
    }
    out
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.02)
}

#[test]
fn a_photo_at_the_edge_is_drawn_through_the_bleed_and_stops_at_the_spine() {
    let doc = zine(4, PageDefault::Full);
    let (pdf, _, _) = written(&doc, Imposition::Singles, true);
    let mut sides = [0, 0];
    for (at, page) in doc.pages.iter().enumerate() {
        for (place, cut) in pictures(&pdf, at) {
            // The page's corner is 3 mm into the PDF's page.
            let left = page.side == c1export::Side::Left;
            sides[usize::from(!left)] += 1;
            assert!(near(cut, [if left { 0.0 } else { 3.0 }, 0.0, 151.0, 216.0]), "{cut:?}");
            assert!((place[3] - 216.0).abs() < 0.02 && (place[2] / place[3] - 1.5).abs() < 0.001, "{place:?}");
        }
    }
    assert!(sides[0] > 0 && sides[1] > 0, "{sides:?}");
    // Facing pages: the left one's photo ends where the right one's begins.
    let (pdf, _, _) = written(&doc, Imposition::Spreads, true);
    let spread = (0..pdf.get_pages().len()).map(|p| pictures(&pdf, p)).find(|p| p.len() == 2).unwrap();
    assert!(near(spread[0].1, [0.0, 0.0, 151.0, 216.0]) && near(spread[1].1, [151.0, 0.0, 151.0, 216.0]), "{spread:?}");
}

#[test]
fn a_photo_of_another_shape_than_expected_covers_its_place_and_is_not_stretched() {
    let doc = zine(1, PageDefault::Margin);
    let (at, placed) = doc
        .pages
        .iter()
        .enumerate()
        .find_map(|(at, p)| {
            p.items.iter().find_map(|i| match i {
                Item::Image { photo, .. } => Some((at, *photo)),
                Item::Text { .. } => None,
            })
        })
        .unwrap();
    // Laid out for 3:2, and the picture is upright.
    let upright = {
        let mut out = std::io::Cursor::new(Vec::new());
        image::RgbImage::new(40, 60).write_to(&mut out, image::ImageFormat::Jpeg).unwrap();
        out.into_inner()
    };
    let sheets = impose::sheets(&doc, Imposition::Singles);
    let out = write(&doc, &sheets, Options::default(), &mut |_| Ok(Some(upright.clone())), &mut |_, _| true);
    let pdf = lopdf::Document::load_mem(&out.unwrap().unwrap().pdf).unwrap();
    let (place, cut) = pictures(&pdf, at)[0];
    assert!((place[2] / place[3] - 40.0 / 60.0).abs() < 0.001, "its own shape: {place:?}");
    assert!((place[2] - placed.w).abs() < 0.02 && place[3] > placed.h, "it covers {placed:?}: {place:?}");
    assert!((place[1] + place[3] / 2.0 - (placed.y + placed.h / 2.0)).abs() < 0.02, "about the same middle");
    assert!(cut[3] <= placed.h + 0.02, "and does not show past it: {cut:?}");
}

#[test]
fn a_photo_that_fails_is_left_out_and_the_rest_is_written() {
    let doc = zine(3, PageDefault::Margin);
    let sheets = impose::sheets(&doc, Imposition::Singles);
    let mut photo = |key: &str| if key == "k1" { Err(anyhow!("the file is cut short")) } else { Ok(Some(jpeg(key))) };
    let out = write(&doc, &sheets, Options::default(), &mut photo, &mut |_, _| true).unwrap().unwrap();
    let lost: Vec<_> = out.problems.iter().filter(|p| p.what.contains("left out")).collect();
    assert!(lost.len() == 1 && lost[0].what.contains("k1") && lost[0].what.contains("cut short"), "{lost:?}");
    let pdf = lopdf::Document::load_mem(&out.pdf).unwrap();
    assert_eq!((0..doc.pages.len()).map(|p| pictures(&pdf, p).len()).sum::<usize>(), 2);
}

#[test]
fn a_file_is_replaced_whole_and_nothing_is_left_beside_it() {
    let dir = tempfile::tempdir().unwrap();
    let file = |bytes: &[u8]| Written { pdf: bytes.to_vec(), cover: None, problems: Vec::new() };
    let path = dir.path().join("z.pdf");
    file(b"one").save(&path).unwrap();
    file(b"two").save(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"two");
    // A folder is in the way: it stays, and what was written goes.
    let taken = dir.path().join("taken.pdf");
    std::fs::create_dir(&taken).unwrap();
    std::fs::write(taken.join("in it"), b"").unwrap();
    assert!(file(b"three").save(&taken).is_err());
    assert!(taken.join("in it").exists());
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn a_cover_apart_is_saved_beside_and_never_over_a_file_nobody_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let book = |bytes: &[u8]| Written { pdf: b"in".to_vec(), cover: Some(bytes.to_vec()), problems: Vec::new() };
    let path = dir.path().join("Zine v1.2.pdf");
    let cover = dir.path().join("Zine v1.2 cover.pdf");
    book(b"one").save(&path).unwrap();
    book(b"two").save(&path).unwrap();
    assert_eq!((std::fs::read(&path).unwrap(), std::fs::read(&cover).unwrap()), (b"in".to_vec(), b"two".to_vec()));
    // Only the cover's file is there: it stays.
    std::fs::remove_file(&path).unwrap();
    let refused = book(b"three").save(&path).unwrap_err().to_string();
    assert!(refused.contains("Zine v1.2 cover.pdf"), "{refused}");
    assert_eq!(std::fs::read(&cover).unwrap(), b"two");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn a_cover_apart_is_two_pages_of_its_paper() {
    let mut doc = zine(12, PageDefault::Margin);
    let at = [0, 1, doc.pages.len() - 2, doc.pages.len() - 1];
    for page in at {
        doc.pages[page].cover = true;
    }
    let paper = impose::Paper::Sra3;
    let how = impose::Setup { paper, cover_apart: true, ..Imposition::BookletFour.into() };
    let sheets = impose::cover_sheets(&doc, how);
    let out = write(&doc, &sheets, Options::default(), &mut |key| Ok(Some(jpeg(key))), &mut |_, _| true);
    let pdf = lopdf::Document::load_mem(&out.unwrap().unwrap().pdf).unwrap();
    let media = page_boxes(&pdf, b"MediaBox");
    assert_eq!(media.len(), 2);
    assert!(media.iter().all(|m| close(m[2], 450.0) && close(m[3], 320.0)), "{media:?}");
}

#[test]
fn a_photo_runs_past_the_marks_it_is_trimmed_to() {
    let doc = zine(8, PageDefault::Full);
    let how =
        |marks| impose::Setup { paper: impose::Paper::Sra3, clear_edge: false, marks, ..Imposition::Booklet.into() };
    let write = |marks| {
        let sheets = impose::sheets(&doc, how(marks));
        let out = write(&doc, &sheets, Options::default(), &mut |key| Ok(Some(jpeg(key))), &mut |_, _| true);
        lopdf::Document::load_mem(&out.unwrap().unwrap().pdf).unwrap()
    };
    let (marked, plain) = (write(true), write(false));
    // A5 on SRA3 lying: pages from 77 to 373 mm across and 55 to 265 down, folded at 225.
    let cuts = |pdf: &lopdf::Document| -> Vec<[f64; 4]> {
        (0..pdf.get_pages().len()).flat_map(|p| pictures(pdf, p)).map(|(_, cut)| cut).collect()
    };
    let (with, without) = (cuts(&marked), cuts(&plain));
    assert!(!with.is_empty() && with.len() == without.len());
    for cut in with {
        assert!(near(cut, [74.0, 52.0, 151.0, 216.0]) || near(cut, [225.0, 52.0, 151.0, 216.0]), "{cut:?}");
    }
    // The marks: eight lines on every side of the paper, black.
    let black = |pdf: &lopdf::Document, page: usize| {
        let id = pdf.page_iter().nth(page).unwrap();
        let (mut thin, mut path) = (0, Vec::new());
        for o in lopdf::content::Content::decode(&pdf.get_page_content(id)).unwrap().operations {
            let n: Vec<f64> = o.operands.iter().filter_map(|n| n.as_float().ok()).map(f64::from).collect();
            match o.operator.as_str() {
                "re" => path = vec![n[2].abs(), n[3].abs()],
                "m" => path = vec![n[0], n[1], n[0], n[1]],
                "l" if path.len() == 4 => {
                    path = vec![path[0].min(n[0]), path[1].min(n[1]), path[2].max(n[0]), path[3].max(n[1])];
                }
                "f" | "f*" => {
                    let (w, h) =
                        if path.len() == 4 { (path[2] - path[0], path[3] - path[1]) } else { (path[0], path[1]) };
                    let long = |v: f64| (v - 5.0 * PT_PER_MM).abs() < 0.05;
                    let hair = |v: f64| (v - MARK_MM * PT_PER_MM).abs() < 0.05;
                    thin += usize::from((long(w) && hair(h)) || (long(h) && hair(w)));
                }
                _ => {}
            }
        }
        thin
    };
    for page in 0..marked.get_pages().len() {
        assert_eq!((black(&marked, page), black(&plain, page)), (8, 0), "side {page}");
    }
}

#[test]
fn justified_words_fill_their_lines_and_right_to_left_ones_are_set_as_they_are() {
    let mut doc = zine(1, PageDefault::Margin);
    let at = c1export::MmRect { x: 10.0, y: 20.0, w: 60.0, h: 120.0 };
    let words = "The harbour wakes before the city does, and the red taxis wait in a long line by the ferry pier for the first boat. ".repeat(3);
    for (text, align) in
        [(words.as_str(), c1export::Align::Justify), ("שלום עולם ".repeat(20).as_str(), c1export::Align::Justify)]
    {
        doc.pages[0].items.push(Item::Text {
            text: text.into(),
            role: TextRole::Text,
            at,
            align,
            valign: c1export::VAlign::Top,
            style: None,
        });
    }
    // Both are set without a panic.
    let (pdf, _, _) = written(&doc, Imposition::Singles, false);
    assert!(!pdf.get_pages().is_empty());
}

#[test]
fn a_text_set_to_fit_grows_or_shrinks_to_its_frame() {
    let mut doc = zine(1, PageDefault::Margin);
    let at = c1export::MmRect { x: 10.0, y: 20.0, w: 100.0, h: 40.0 };
    let mut style = doc.styles.text.clone();
    style.fit = true;
    let long =
        "The harbour wakes before the city does, and the red taxis wait in a long line by the ferry pier. ".repeat(6);
    for text in ["Harbour", long.as_str()] {
        doc.pages[0].items.push(Item::Text {
            text: text.into(),
            role: TextRole::Text,
            at,
            align: c1export::Align::Start,
            valign: c1export::VAlign::Top,
            style: Some(Box::new(style.clone())),
        });
    }
    let start = style.size_pt;
    text::fit(&mut doc);
    let sizes: Vec<f64> = doc.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Text { style: Some(s), .. } => {
                assert!(!s.fit, "no size left to find");
                Some(s.size_pt)
            }
            _ => None,
        })
        .collect();
    assert_eq!(sizes.len(), 2);
    assert!(sizes[0] > start * 2.0, "a word grows: {} from {start}", sizes[0]);
    assert!(sizes[1] < start, "a long text shrinks: {} from {start}", sizes[1]);
    // And it fits: nothing runs past its frame.
    assert!(check(&doc).iter().all(|p| !p.what.contains("runs")), "{:?}", check(&doc));
}

#[test]
fn a_caption_set_to_fit_stops_at_six_points_and_runs_down_and_long_words_break() {
    let mut doc = zine(1, PageDefault::Margin);
    // A caption's box: one line high.
    let at = c1export::MmRect { x: 10.0, y: 20.0, w: 60.0, h: 4.0 };
    let mut style = doc.styles.caption.clone();
    style.fit = true;
    let long = "Red taxis wait by the ferry pier for the first boat of the morning. ".repeat(4);
    doc.pages[0].items.push(Item::Text {
        text: long.clone(),
        role: TextRole::Caption,
        at,
        align: c1export::Align::Start,
        valign: c1export::VAlign::Top,
        style: Some(Box::new(style.clone())),
    });
    text::fit(&mut doc);
    let s = doc.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Item::Text { text, style: Some(s), .. } if *text == long => Some(s.clone()),
            _ => None,
        })
        .expect("the caption");
    let s = &*s;
    assert_eq!(s.size_pt, text::CAPTION_FIT_MIN_PT, "never under six points");
    // It runs down past its box, as every caption may, and that is no problem on the page.
    let mut setter = text::Setter::new();
    let set = setter.set(&long, s, at.w);
    assert!(f64::from(set.height) / c1export::PT_PER_MM > at.h);
    let problems = check(&doc);
    assert!(!problems.iter().any(|p| p.what.contains("Red taxis")), "{problems:?}");
    // A word too long for its line is broken, not left to run off the side.
    let word = "Tsimshatsuitaxirankferrypierstarferry".repeat(3);
    let set = setter.set(&word, &doc.styles.caption, 20.0);
    assert!(set.lines() > 1, "broken over {} lines", set.lines());
}

#[test]
fn a_text_set_to_fit_keeps_its_words_whole() {
    let mut doc = zine(1, PageDefault::Margin);
    // A square box, far higher than one line: broken words would let the size grow to it.
    let at = c1export::MmRect { x: 10.0, y: 20.0, w: 20.0, h: 20.0 };
    let mut style = doc.styles.caption.clone();
    style.fit = true;
    let word = "Tsimshatsui";
    doc.pages[0].items.push(Item::Text {
        text: word.into(),
        role: TextRole::Caption,
        at,
        align: c1export::Align::Start,
        valign: c1export::VAlign::Top,
        style: Some(Box::new(style)),
    });
    text::fit(&mut doc);
    let s = doc.pages[0]
        .items
        .iter()
        .find_map(|i| match i {
            Item::Text { text, style: Some(s), .. } if text == word => Some(s.clone()),
            _ => None,
        })
        .expect("the caption");
    assert!(s.size_pt > text::CAPTION_FIT_MIN_PT, "it grows: {}", s.size_pt);
    let set = text::Setter::new().set(word, &s, at.w);
    assert_eq!(set.lines(), 1, "as large as the word fits its line whole, at {} pt", s.size_pt);
}

/// The names of the fonts a PDF embeds.
fn font_names(pdf: &lopdf::Document) -> Vec<String> {
    pdf.objects
        .values()
        .filter_map(|o| o.as_dict().ok())
        .filter(|d| d.get(b"Type").and_then(|t| t.as_name()).is_ok_and(|n| n == b"FontDescriptor"))
        .filter_map(|d| d.get(b"FontName").and_then(|n| n.as_name()).ok())
        .map(|n| String::from_utf8_lossy(n).into_owned())
        .collect()
}

#[test]
fn a_bold_title_in_capitals_is_set_in_the_bold_face_and_polish_letters_all_have_glyphs() {
    let mut doc = zine(3, PageDefault::Margin);
    let (plain, _, _) = written(&doc, Imposition::Singles, false);
    let regular = font_names(&plain);
    assert!(!regular.iter().any(|n| n.contains("Bold")), "{regular:?}");
    doc.styles.title.weight = 700;
    doc.styles.title.upper = true;
    let (pdf, problems, _) = written(&doc, Imposition::Singles, false);
    let names = font_names(&pdf);
    assert!(names.iter().any(|n| n.contains("Bold")), "a bold face is embedded: {names:?}");
    // The caption "Zażółć gęślą jaźń": every letter has a glyph in some font of this machine.
    assert!(!problems.iter().any(|p| p.what.contains("No font") && p.what.contains("Three boats")), "{problems:?}");
    // In capitals: what is set is the title upper-cased.
    let title = doc.pages.iter().flat_map(|p| &p.items).find_map(|i| match i {
        Item::Text { text, role: TextRole::Title, .. } => Some(text.clone()),
        _ => None,
    });
    let title = title.expect("a title page");
    assert_eq!(doc.styles.title.cased(&title), "HARBOUR 港");
}

#[test]
fn a_text_near_the_cut_or_past_it_is_named_and_a_box_is_drawn_behind_a_text() {
    let mut doc = zine(2, PageDefault::Margin);
    let added = |x: f64, text: &str, back: Option<[u8; 4]>| Item::Text {
        text: text.into(),
        role: TextRole::Added,
        at: MmRect { x, y: 60.0, w: 60.0, h: 20.0 },
        align: Align::Start,
        valign: VAlign::Top,
        style: back.map(|b| Box::new(c1export::TextStyle { back: Some(b), ..doc.styles.added.clone() })),
    };
    let last = doc.pages.len() - 1;
    doc.pages[last].items.push(added(30.0, "Well inside", Some([255, 255, 255, 204])));
    doc.pages[last].items.push(added(2.0, "Near the cut", None));
    doc.pages[last].items.push(added(-2.0, "Past the cut", None));
    let problems = check(&doc);
    let about = |t: &str| problems.iter().filter(|p| p.what.contains(t)).map(|p| p.what.clone()).collect::<Vec<_>>();
    assert!(about("Well inside").is_empty(), "{problems:?}");
    assert!(about("Near the cut").iter().any(|w| w.contains("2 mm from the page's edge")), "{problems:?}");
    assert!(about("Past the cut").iter().any(|w| w.contains("past the page's edge")), "{problems:?}");
    // The box: one fill more than the page without it.
    let fills = |doc: &ExportDoc| {
        let (pdf, _, _) = written(doc, Imposition::Singles, false);
        let id = pdf.page_iter().nth(last).unwrap();
        lopdf::content::Content::decode(&pdf.get_page_content(id))
            .unwrap()
            .operations
            .iter()
            .filter(|o| o.operator == "f")
            .count()
    };
    let with = fills(&doc);
    if let Some(Item::Text { style, .. }) =
        doc.pages[last].items.iter_mut().find(|i| matches!(i, Item::Text { text, .. } if text == "Well inside"))
    {
        *style = None;
    }
    assert_eq!(fills(&doc) + 1, with);
}
