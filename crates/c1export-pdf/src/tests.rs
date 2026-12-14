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

/// A box in the file's own points, from the page's bottom left corner: left, bottom, right, top.
type Box = [f64; 4];

fn meet(a: Box, b: Box) -> Box {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Every picture drawn on the pages of `pdf`, page by page: where the whole picture lies,
/// and the part of the page it is cut to. Read from the page's drawing itself, following
/// its moves (`cm`), its cuts (`W`) and what `q` and `Q` keep and put back.
fn drawn(pdf: &lopdf::Document) -> Vec<Vec<(Box, Box)>> {
    const ALL: Box = [f64::MIN, f64::MIN, f64::MAX, f64::MAX];
    let through = |m: &[f64; 6], x: f64, y: f64| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
    pdf.page_iter()
        .map(|id| {
            let content = lopdf::content::Content::decode(&pdf.get_page_content(id)).unwrap();
            let (mut matrix, mut cut) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], ALL);
            let (mut kept, mut path, mut out) = (Vec::new(), Vec::new(), Vec::new());
            for op in &content.operations {
                let n: Vec<f64> = op.operands.iter().filter_map(|o| o.as_float().ok().map(f64::from)).collect();
                match op.operator.as_str() {
                    "q" => kept.push((matrix, cut)),
                    "Q" => (matrix, cut) = kept.pop().unwrap(),
                    "cm" => {
                        let (a, b) = (n.clone(), matrix);
                        matrix = [
                            a[0] * b[0] + a[1] * b[2],
                            a[0] * b[1] + a[1] * b[3],
                            a[2] * b[0] + a[3] * b[2],
                            a[2] * b[1] + a[3] * b[3],
                            a[4] * b[0] + a[5] * b[2] + b[4],
                            a[4] * b[1] + a[5] * b[3] + b[5],
                        ];
                    }
                    "m" | "l" => path.push(through(&matrix, n[0], n[1])),
                    "re" => path.extend([through(&matrix, n[0], n[1]), through(&matrix, n[0] + n[2], n[1] + n[3])]),
                    "W" => cut = meet(cut, around(&path)),
                    "n" | "f" | "S" => path.clear(),
                    "Do" => out.push((around(&[through(&matrix, 0.0, 0.0), through(&matrix, 1.0, 1.0)]), cut)),
                    _ => {}
                }
            }
            out
        })
        .collect()
}

fn around(points: &[(f64, f64)]) -> Box {
    points.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, (x, y)| {
        [b[0].min(*x), b[1].min(*y), b[2].max(*x), b[3].max(*y)]
    })
}

/// `b` is the box at `x`, `y` (mm from the page's bottom left corner) of `w` × `h` mm.
fn is_mm(b: Box, x: f64, y: f64, w: f64, h: f64) -> bool {
    let want = [x, y, x + w, y + h].map(|v| v * PT_PER_MM);
    b.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.05)
}

#[test]
fn a_full_page_photo_is_drawn_to_the_edge_of_the_bleed_and_no_further() {
    let doc = zine(3, PageDefault::Full);
    let (pdf, _, _) = written(&doc, Imposition::Singles, true);
    let pages = drawn(&pdf);
    let full: Vec<&(Box, Box)> = pages.iter().filter(|p| p.len() == 1).map(|p| &p[0]).collect();
    assert_eq!(full.len(), 3, "{pages:?}");
    for (picture, cut) in full {
        // The page is 148 × 210 with 3 mm around it: all of that is the photo's, the
        // edge at the spine too, so a page cut on four sides has no white edge.
        assert!(is_mm(*cut, 0.0, 0.0, 154.0, 216.0), "{cut:?}");
        assert_eq!(meet(*picture, *cut), *cut, "the picture covers what it is cut to: {picture:?}");
        let shape = (picture[2] - picture[0]) / (picture[3] - picture[1]);
        assert!((shape - 1.5).abs() < 1e-3, "and keeps its shape: {shape}");
    }
    // Cut to size, the same page shows the page alone.
    let (pdf, _, _) = written(&doc, Imposition::Singles, false);
    let cut = drawn(&pdf).iter().find(|p| p.len() == 1).unwrap()[0].1;
    assert!(is_mm(cut, 0.0, 0.0, 148.0, 210.0), "{cut:?}");
}

#[test]
fn on_a_spread_each_page_is_cut_at_the_spine() {
    let doc = zine(3, PageDefault::Full);
    let (pdf, _, _) = written(&doc, Imposition::Spreads, true);
    let pages = drawn(&pdf);
    let both = pages.iter().find(|p| p.len() == 2).expect("a sheet with two full pages");
    // The sheet is 2 × 148 wide with 3 mm around it: the spine is 151 mm in.
    let (left, right) = (both[0].1, both[1].1);
    assert!(is_mm(left, 0.0, 0.0, 151.0, 216.0), "the left page, its bleed outside only: {left:?}");
    assert!(is_mm(right, 151.0, 0.0, 151.0, 216.0), "the right page: {right:?}");
    for (picture, cut) in both {
        assert_eq!(meet(*picture, *cut), *cut, "{picture:?} covers {cut:?}");
    }
}

#[test]
fn a_picture_of_another_shape_than_the_page_was_told_is_not_stretched() {
    // The library does not know these photos' size, and one is told a wrong one: the
    // pictures themselves are 60 × 40.
    let mut doc = zine(2, PageDefault::Margin);
    for page in &mut doc.pages {
        for item in &mut page.items {
            if let Item::Image { clip, photo, .. } = item {
                *photo = if page.side == c1export::Side::Left { *clip } else { MmRect { w: photo.h, ..*photo } };
            }
        }
    }
    let (pdf, problems, _) = written(&doc, Imposition::Singles, false);
    assert!(problems.iter().all(|p| p.what.contains("No font")), "{problems:?}");
    let pictures: Vec<(Box, Box)> = drawn(&pdf).into_iter().flatten().collect();
    assert_eq!(pictures.len(), 2);
    for (picture, cut) in pictures {
        let shape = (picture[2] - picture[0]) / (picture[3] - picture[1]);
        assert!((shape - 1.5).abs() < 1e-3, "{shape}");
        assert_eq!(meet(picture, cut), cut, "it covers its frame: {picture:?}, {cut:?}");
    }
}

#[test]
fn a_picture_that_cannot_be_read_is_left_out_and_the_rest_is_written() {
    let doc = zine(3, PageDefault::Margin);
    let sheets = impose::sheets(&doc, Imposition::Singles);
    let mut photo = |key: &str| match key {
        "k0" => Err(anyhow!("P0.jpg is cut short")),
        "k1" => Ok(Some(b"not a picture".to_vec())),
        _ => Ok(Some(jpeg(key))),
    };
    let out = write(&doc, &sheets, Options::default(), &mut photo, &mut |_, _| true).unwrap().unwrap();
    let said = |key: &str, why: &str| out.problems.iter().any(|p| p.what.contains(key) && p.what.contains(why));
    assert!(said("k0", "P0.jpg is cut short") && said("k1", "neither a JPEG nor a PNG"), "{:?}", out.problems);
    let pdf = lopdf::Document::load_mem(&out.pdf).unwrap();
    assert_eq!(drawn(&pdf).iter().flatten().count(), 1, "the one good picture is there");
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
