use std::collections::HashMap;

use c1export::book::{self, Options as BookOptions, PhotoInfo};
use c1export::impose::{self, Imposition};
use c1export::{ExportDoc, Item, TextRole};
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
    assert!(texts >= doc.pages.len() + 2, "page numbers, a title and a caption");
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
