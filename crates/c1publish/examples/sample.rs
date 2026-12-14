//! Writes a small A5 book with made-up pictures and words to a folder, to look at in a
//! browser: `cargo run -p c1publish --example sample -- <folder>`.

use std::collections::HashMap;
use std::path::PathBuf;

use c1image::RgbImage;
use c1projects::book::{self, Pairs};
use c1projects::crop::Crop;
use c1projects::edition::{Book, Edition, Format, Layout, PhotoCrop};
use c1projects::publish::{Shown, from_book};
use c1projects::{
    ChapterStart, Doc, FirstPage, PhotoRef, PoolEntry, Section, SectionId, Slot, SlotId, SlotKind, VersionId,
};
use c1publish::Options;

/// A picture of `w` × `h` pixels: a colour wash with a grid, a ring and its own number, so a
/// cut shows where it was taken from and two halves show whether they join.
fn picture(n: u32, w: u32, h: u32) -> RgbImage {
    let hue = |t: f32, shift: f32| (127.5 + 127.5 * (t * std::f32::consts::TAU + shift).sin()) as u8;
    RgbImage::from_fn(w, h, |x, y| {
        let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
        let mut c = [hue(u, n as f32), hue(v, n as f32 * 2.0), hue(u + v, 1.0)];
        let (dx, dy) = (u - 0.5, (v - 0.5) * h as f32 / w as f32);
        let ring = ((dx * dx + dy * dy).sqrt() - 0.18).abs() < 0.012;
        if x % (w / 10).max(1) < 2 || y % (h / 10).max(1) < 2 || ring {
            c = [250, 250, 250];
        }
        image::Rgb(c)
    })
}

fn main() -> anyhow::Result<()> {
    let dir: PathBuf = std::env::args().nth(1).ok_or_else(|| anyhow::anyhow!("which folder?"))?.into();
    // A second argument, "left", has the book start on the left page.
    let first_page =
        if std::env::args().nth(2).as_deref() == Some("left") { FirstPage::Left } else { FirstPage::Right };
    write(&dir, first_page)
}

fn write(dir: &std::path::Path, first_page: FirstPage) -> anyhow::Result<()> {
    let mut doc = Doc::default();
    let mut shapes = HashMap::new();
    let mut slots = Vec::new();
    for n in 0..8u32 {
        let key = format!("photo-{n}");
        // A few portraits, one panorama.
        let size = match n {
            2 | 5 => (1000, 1500),
            3 => (3200, 1000),
            _ => (1500, 1000),
        };
        shapes.insert(key.clone(), size);
        doc.pool.push(PoolEntry {
            photo: PhotoRef { key: key.clone(), name: format!("IMG_{n:04}.RAF") },
            note: String::new(),
        });
        slots.push(Slot { id: SlotId::new(), kind: SlotKind::photo(key), note: String::new() });
    }
    slots.insert(
        4,
        Slot {
            id: SlotId::new(),
            kind: SlotKind::Text {
                text: "A page of words, set as in the editor: <b>not</b> bold, & \"quoted\".\nZażółć gęślą jaźń."
                    .into(),
            },
            note: String::new(),
        },
    );
    let ids: Vec<SlotId> = slots.iter().map(|s| s.id).collect();
    doc.sequence.sections.push(Section { id: SectionId::new(), title: "Morning".into(), note: String::new(), slots });
    let mut edition =
        Edition { version: VersionId::new(), layout: Layout::Book(Book::default()), ..Edition::default() };
    if let Layout::Book(book) = &mut edition.layout {
        book.format = Format { width: 148.0, height: 210.0, bleed: 3.0, ..Format::default() };
    }
    edition.captions.insert(ids[0], "Harbour, before the boats went out".into());
    edition.captions.insert(ids[1], "Nets, ropes, and a long line of ąęłżź".into());
    edition.crops.insert(ids[1], PhotoCrop { key: "photo-1".into(), crop: Crop { zoom: 0.5, cx: 0.5, cy: 0.5 } });
    edition.crops.insert(ids[2], PhotoCrop { key: "photo-2".into(), crop: Crop { zoom: 2.0, cx: 0.3, cy: 0.3 } });
    let laid = book::layout(&edition, &doc, Pairs { chapter_start: ChapterStart::NewSpread, first_page });
    let made = from_book(&laid, &doc, &edition, "Sample <zine>", &|key| {
        shapes.get(key).map(|size| Shown {
            size: Some(*size),
            subject: None,
            caption: Some(format!("{key} in the catalog")),
        })
    });
    println!("{} pages, warnings: {:?}", made.publication.pages.len(), made.warnings);
    let report = c1publish::export(
        &made.publication,
        dir,
        "sample",
        true,
        &mut |key| {
            Ok(shapes.get(key).map(|(w, h)| picture(key.trim_start_matches("photo-").parse().unwrap_or(0), *w, *h)))
        },
        Options::default(),
    )?;
    println!("{} files, {} pictures", report.files.len(), report.pictures);
    Ok(())
}
