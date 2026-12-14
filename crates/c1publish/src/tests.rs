//! Tests of the folder an export writes.

use std::path::Path;

use c1projects::publish::{Binding, Item, MmRect, Page, PageSize, Publication, Role, Side, Window};

use super::*;

fn size() -> PageSize {
    PageSize { width: 148.0, height: 210.0, bleed: 3.0 }
}

fn photo(key: &str, window: Window) -> Item {
    Item::Photo { rect: MmRect { x: 0.0, y: 0.0, w: 148.0, h: 210.0 }, key: key.into(), window }
}

fn whole() -> Window {
    Window { x: 0.0, y: 0.0, w: 1.0, h: 1.0 }
}

fn publication(pages: Vec<Vec<Item>>) -> Publication {
    Publication {
        title: "Test".into(),
        page: size(),
        binding: Binding::Left,
        starts: Side::Right,
        pages: pages.into_iter().map(|items| Page { number: None, items }).collect(),
    }
}

/// A picture whose every pixel is its own, so a cut shows where it was cut from.
fn gradient(w: u32, h: u32) -> RgbImage {
    RgbImage::from_fn(w, h, |x, y| image::Rgb([(x % 256) as u8, (y % 256) as u8, 90]))
}

fn export(p: &Publication, dir: &Path, source: (u32, u32), options: Options) -> Report {
    write_html(p, dir, &mut |_| Ok(Some(gradient(source.0, source.1))), options).unwrap()
}

fn dimensions(dir: &Path, file: &str) -> (u32, u32) {
    image::open(dir.join(file)).unwrap().to_rgb8().dimensions()
}

fn pictures(report: &Report) -> Vec<&String> {
    report.files.iter().filter(|f| f.starts_with("img/")).collect()
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

#[test]
fn a_photo_across_the_gutter_is_two_pictures_that_add_up() {
    let left = Window { x: 0.0, y: 0.0, w: 0.5, h: 1.0 };
    let right = Window { x: 0.5, y: 0.0, w: 0.5, h: 1.0 };
    let p = publication(vec![vec![photo("k", left)], vec![photo("k", right)]]);
    let dir = tempfile::tempdir().unwrap();
    // An odd width: the two halves must still meet on one pixel boundary.
    let report = export(&p, dir.path(), (301, 200), Options { max_px: 4000, quality: 80 });
    let files = pictures(&report);
    assert_eq!(files.len(), 2);
    let widths: u32 = files.iter().map(|f| dimensions(dir.path(), f).0).sum();
    assert_eq!(widths, 301);
    assert!(files.iter().all(|f| dimensions(dir.path(), f).1 == 200));
    assert_eq!(report.pictures, 2);
    assert!(report.warnings.is_empty());
}

#[test]
fn pictures_are_scaled_down_never_up() {
    let p = publication(vec![vec![photo("k", whole())]]);
    let dir = tempfile::tempdir().unwrap();
    let small = export(&p, dir.path(), (100, 50), Options { max_px: 1000, quality: 80 });
    assert_eq!(dimensions(dir.path(), pictures(&small)[0]), (100, 50));
    let dir = tempfile::tempdir().unwrap();
    let large = export(&p, dir.path(), (4000, 2000), Options { max_px: 1000, quality: 80 });
    assert_eq!(dimensions(dir.path(), pictures(&large)[0]), (1000, 500));
}

#[test]
fn equal_items_share_a_file_and_an_export_made_twice_is_the_same() {
    let p = publication(vec![vec![photo("k", whole())], vec![photo("k", whole())], vec![photo("other", whole())]]);
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let first = export(&p, a.path(), (300, 200), Options::default());
    let second = export(&p, b.path(), (300, 200), Options::default());
    assert_eq!(first.pictures, 2, "one for the photo shown twice, one for the other");
    assert_eq!(first, second);
    for file in &first.files {
        assert_eq!(std::fs::read(a.path().join(file)).unwrap(), std::fs::read(b.path().join(file)).unwrap(), "{file}");
    }
    // A different size is another file.
    let c = tempfile::tempdir().unwrap();
    let smaller = export(&p, c.path(), (300, 200), Options { max_px: 100, quality: 85 });
    assert_ne!(pictures(&first), pictures(&smaller));
}

#[test]
fn each_source_is_read_once() {
    let part = |x| Window { x, y: 0.0, w: 0.25, h: 1.0 };
    let p = publication(vec![
        vec![photo("a", part(0.0)), photo("a", part(0.25)), photo("b", part(0.5))],
        vec![photo("a", part(0.5))],
    ]);
    let dir = tempfile::tempdir().unwrap();
    let mut asked = Vec::new();
    let report = write_html(
        &p,
        dir.path(),
        &mut |key| {
            asked.push(key.to_owned());
            Ok(Some(gradient(80, 40)))
        },
        Options::default(),
    )
    .unwrap();
    assert_eq!(asked, ["a", "b"]);
    assert_eq!(report.pictures, 4);
}

#[test]
fn a_photo_with_no_picture_is_left_out_with_a_warning() {
    let p = publication(vec![vec![photo("gone", whole()), photo("broken", whole()), photo("fine", whole())]]);
    let dir = tempfile::tempdir().unwrap();
    let report = write_html(
        &p,
        dir.path(),
        &mut |key| match key {
            "gone" => Ok(None),
            "broken" => Err(anyhow::anyhow!("not a picture")),
            _ => Ok(Some(gradient(30, 20))),
        },
        Options::default(),
    )
    .unwrap();
    assert_eq!(
        report.warnings,
        ["photo broken: its picture could not be read: not a picture", "photo gone: no picture to export"]
    );
    assert_eq!(report.pictures, 1);
    assert_eq!(read(dir.path(), "print.html").matches("<img ").count(), 1);
}

#[test]
fn words_are_escaped() {
    let words = "<script>alert(\"x\")</script> & 'q' Zażółć gęślą jaźń: ąęłżź\nsecond line";
    let text = |role| Item::Text {
        rect: MmRect { x: 10.0, y: 10.0, w: 50.0, h: 20.0 },
        text: words.into(),
        role,
        number: Some(3),
    };
    let mut p = publication(vec![vec![text(Role::Caption), text(Role::Body), text(Role::Title), text(Role::Folio)]]);
    p.title = "A <b>&\"book\"".into();
    let dir = tempfile::tempdir().unwrap();
    export(&p, dir.path(), (10, 10), Options::default());
    for name in ["index.html", "print.html", "booklet.html"] {
        let html = read(dir.path(), name);
        assert!(!html.contains("<script>alert"), "{name}");
        assert!(!html.contains("<b>"), "{name}");
        assert_eq!(html.matches("&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt; &amp; &#39;q&#39; Zażółć gęślą jaźń: ąęłżź\nsecond line").count(), 4, "{name}");
        assert!(html.contains("<title>A &lt;b&gt;&amp;&quot;book&quot;</title>"), "{name}");
        assert!(html.contains("<meta charset=\"utf-8\">"));
    }
    assert!(!read(dir.path(), "print.html").contains("<script"), "only the zine has a script");
    assert_eq!(read(dir.path(), "index.html").matches("<script").count(), 1);
}

#[test]
fn the_three_files_hold_the_same_pages() {
    let pages: Vec<Vec<Item>> = (0..6).map(|i| vec![photo(&format!("k{i}"), whole())]).collect();
    let p = publication(pages);
    let dir = tempfile::tempdir().unwrap();
    let report = export(&p, dir.path(), (60, 40), Options::default());
    assert_eq!(&report.files[..3], ["index.html", "print.html", "booklet.html"]);
    let images = |name: &str| {
        let html = read(dir.path(), name);
        let mut found: Vec<String> =
            html.split("<img src=\"").skip(1).map(|s| s.split('"').next().unwrap().to_owned()).collect();
        found.sort();
        found
    };
    let print = images("print.html");
    assert_eq!(print.len(), 6);
    // The booklet pads to eight pages with blanks: the same six pictures. The zine has them all.
    assert_eq!(images("booklet.html"), print);
    assert_eq!(images("index.html"), print);
    for name in ["index.html", "print.html", "booklet.html"] {
        let html = read(dir.path(), name);
        assert!(!html.contains("http://") && !html.contains("https://"), "{name} asks nothing of the network");
    }
}

#[test]
fn print_sets_the_trim_size_and_the_booklet_twice_the_width() {
    let pages: Vec<Vec<Item>> = (0..4).map(|i| vec![photo(&format!("k{i}"), whole())]).collect();
    let p = publication(pages);
    let dir = tempfile::tempdir().unwrap();
    export(&p, dir.path(), (60, 40), Options::default());
    let print = read(dir.path(), "print.html");
    assert!(print.contains("@page { size: 148mm 210mm; margin: 0; }"), "{print}");
    assert!(print.contains("width: 148mm; height: 210mm;"));
    assert_eq!(print.matches("<section class=\"pg\"").count(), 4);
    let booklet = read(dir.path(), "booklet.html");
    assert!(booklet.contains("@page { size: 296mm 210mm; margin: 0; }"));
    assert!(booklet.contains("flipping on the short edge"));
    // Four pages are one sheet: 4 and 1 on the front, 2 and 3 on the back.
    let order: Vec<&str> = booklet.split("data-i=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
    assert_eq!(order, ["3", "0", "1", "2"]);
    let zine = read(dir.path(), "index.html");
    assert!(zine.contains("data-pages=\"4\""));
    // Starting on the right: the first spread has a blank on the left.
    assert!(zine.contains("<div class=\"sp\"><section class=\"pg\"></section><section class=\"pg\" data-i=\"0\">"));
}

#[test]
fn a_folder_is_made_for_an_export_or_left_alone() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    claim(&dir).unwrap();
    assert!(dir.is_dir());
    claim(&dir).unwrap();
    let p = publication(vec![vec![photo("k", whole())]]);
    let report = export(&p, &dir, (40, 30), Options::default());
    mark(&dir, &report).unwrap();
    let marked: Report = serde_json::from_str(&read(&dir, MARKER)).unwrap();
    assert_eq!(marked, report);
    // An export's folder is made ready again: its old pictures go, its marker too.
    std::fs::write(dir.join("img/stale.jpg"), b"x").unwrap();
    claim(&dir).unwrap();
    assert!(std::fs::read_dir(&dir).unwrap().next().is_none());
    // Anything else is refused.
    std::fs::write(dir.join("notes.txt"), b"mine").unwrap();
    let refused = claim(&dir).unwrap_err().to_string();
    assert!(refused.contains("not empty"), "{refused}");
    assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), b"mine");
    let file = root.path().join("file");
    std::fs::write(&file, b"x").unwrap();
    assert!(claim(&file).unwrap_err().to_string().contains("not a folder"));
}
