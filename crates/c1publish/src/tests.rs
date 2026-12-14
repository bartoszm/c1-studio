//! Tests of the folder an export writes.

use std::path::Path;

use c1projects::publish::{Binding, Item, MmRect, Page, PageSize, Publication, Role, Side, Window};

use super::*;
use crate::{Marker, held_by_another, holder};

fn size() -> PageSize {
    PageSize { width: 148.0, height: 210.0, bleed: 3.0 }
}

fn photo(key: &str, window: Window) -> Item {
    Item::Photo { rect: MmRect { x: 0.0, y: 0.0, w: 148.0, h: 210.0 }, key: key.into(), window, aspect: None }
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
        ..Publication::default()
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

/// An export of the book `edition` into `dir`, one photo.
fn export_of(dir: &Path, edition: &str, title: &str, replace: bool) -> anyhow::Result<Report> {
    let mut p = publication(vec![vec![photo("k", whole())]]);
    p.title = title.into();
    crate::export(&p, dir, edition, replace, &mut |_| Ok(Some(gradient(40, 30))), Options::default())
}

fn names(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    found.sort();
    found
}

#[test]
fn an_export_goes_to_a_new_or_an_empty_folder() {
    let root = tempfile::tempdir().unwrap();
    let new = root.path().join("a").join("zine");
    let report = export_of(&new, "e", "Book", false).unwrap();
    let marker = holder(&new).unwrap();
    assert_eq!((marker.edition.as_str(), marker.title.as_str(), &marker.report), ("e", "Book", &report));
    let empty = root.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    export_of(&empty, "e", "Book", false).unwrap();
    assert_eq!(names(&empty), ["booklet.html", "c1-export.json", "img", "index.html", "print.html"]);
    // Nothing is left beside the folders.
    assert_eq!(names(root.path()), ["a", "empty"]);
    let file = root.path().join("file");
    std::fs::write(&file, b"x").unwrap();
    assert!(export_of(&file, "e", "Book", false).unwrap_err().to_string().contains("not a folder"));
}

#[test]
fn a_folder_with_anything_but_an_export_is_refused() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    std::fs::create_dir_all(dir.join("img")).unwrap();
    std::fs::write(dir.join("img/logo.png"), b"mine").unwrap();
    // A marker that says nothing is no marker.
    std::fs::write(dir.join(MARKER), "{}").unwrap();
    let refused = export_of(&dir, "e", "Book", true).unwrap_err().to_string();
    assert!(refused.contains("not empty"), "{refused}");
    assert_eq!(std::fs::read(dir.join("img/logo.png")).unwrap(), b"mine");
    assert_eq!(std::fs::read_to_string(dir.join(MARKER)).unwrap(), "{}");
    assert_eq!(names(root.path()), ["zine"]);
}

#[test]
fn a_re_export_replaces_its_own_files_and_keeps_the_users() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    export_of(&dir, "e", "Book", false).unwrap();
    std::fs::write(dir.join("img/logo.png"), b"mine").unwrap();
    std::fs::write(dir.join("notes.txt"), b"mine too").unwrap();
    std::fs::write(dir.join("img/stale.jpg"), b"not listed").unwrap();
    // A second export of another picture: the first one's picture goes.
    let mut p = publication(vec![vec![photo("other", Window { x: 0.0, y: 0.0, w: 0.5, h: 0.5 })]]);
    p.title = "Book, again".into();
    let report = crate::export(&p, &dir, "e", false, &mut |_| Ok(Some(gradient(40, 30))), Options::default()).unwrap();
    assert_eq!(holder(&dir).unwrap().title, "Book, again");
    assert_eq!(std::fs::read(dir.join("img/logo.png")).unwrap(), b"mine");
    assert_eq!(std::fs::read(dir.join("notes.txt")).unwrap(), b"mine too");
    assert_eq!(std::fs::read(dir.join("img/stale.jpg")).unwrap(), b"not listed");
    let pictures = pictures(&report);
    assert_eq!(pictures.len(), 1);
    let on_disk = std::fs::read_dir(dir.join("img")).unwrap().count();
    assert_eq!(on_disk, 3, "logo, stale, and the one picture of the export, nothing of the old: {on_disk}");
}

#[test]
fn a_re_export_removes_img_when_nothing_else_is_in_it() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    export_of(&dir, "e", "Book", false).unwrap();
    let report = export_of(&dir, "e", "Book", false).unwrap();
    assert_eq!(std::fs::read_dir(dir.join("img")).unwrap().count(), report.pictures);
    assert_eq!(names(&dir), ["booklet.html", "c1-export.json", "img", "index.html", "print.html"]);
}

#[test]
fn a_failed_export_leaves_the_earlier_one_whole() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    let first = export_of(&dir, "e", "Book", false).unwrap();
    let kept = |dir: &Path| -> Vec<Vec<u8>> {
        first.files.iter().chain([&MARKER.to_owned()]).map(|f| std::fs::read(dir.join(f)).unwrap()).collect()
    };
    let before = kept(&dir);
    // While the export is being built its folder is taken away, so writing it fails.
    let building = root.path().join(format!(".zine.export-{}", std::process::id()));
    let p = publication(vec![vec![photo("k", whole())]]);
    let failed = crate::export(
        &p,
        &dir,
        "e",
        false,
        &mut |_| {
            std::fs::remove_dir_all(building.join("img")).unwrap();
            Ok(Some(gradient(40, 30)))
        },
        Options::default(),
    );
    assert!(failed.is_err());
    assert_eq!(kept(&dir), before, "the earlier export is as it was");
    assert_eq!(names(root.path()), ["zine"], "nothing is left beside it");
    // A folder that was not there is not there after a failure either.
    let new = root.path().join("new");
    let building = root.path().join(format!(".new.export-{}", std::process::id()));
    let failed = crate::export(
        &p,
        &new,
        "e",
        false,
        &mut |_| {
            std::fs::remove_dir_all(building.join("img")).unwrap();
            Ok(Some(gradient(40, 30)))
        },
        Options::default(),
    );
    assert!(failed.is_err());
    assert!(!new.exists(), "no half-made folder");
    assert_eq!(names(root.path()), ["zine"]);
}

#[test]
fn another_books_export_is_replaced_only_when_asked() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    export_of(&dir, "a", "Alpine", false).unwrap();
    assert_eq!(held_by_another(&dir, "a"), None);
    assert_eq!(held_by_another(&dir, "b").as_deref(), Some("Alpine"));
    let asked = export_of(&dir, "b", "Baltic", false).unwrap_err().to_string();
    assert_eq!(asked, "This folder holds the export of “Alpine”. Replace it?");
    assert_eq!(holder(&dir).unwrap().title, "Alpine");
    export_of(&dir, "b", "Baltic", true).unwrap();
    assert_eq!(holder(&dir).unwrap().edition, "b");
}

#[test]
fn a_marker_cannot_make_an_export_remove_what_is_not_its_own() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("zine");
    std::fs::create_dir(&dir).unwrap();
    let outside = root.path().join("outside.txt");
    std::fs::write(&outside, b"keep").unwrap();
    std::fs::create_dir(root.path().join("elsewhere")).unwrap();
    std::fs::write(root.path().join("elsewhere/precious.txt"), b"keep").unwrap();
    let mut files = vec![
        "../outside.txt".to_owned(),
        outside.to_string_lossy().into_owned(),
        "linked/precious.txt".to_owned(),
        "img/../../outside.txt".to_owned(),
        String::new(),
    ];
    files.push("alias.txt".to_owned());
    let marker = Marker {
        edition: "e".into(),
        title: "Book".into(),
        report: Report { files, pictures: 0, warnings: Vec::new() },
    };
    std::fs::write(dir.join(MARKER), serde_json::to_string(&marker).unwrap()).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(root.path().join("elsewhere"), dir.join("linked")).unwrap();
        std::os::unix::fs::symlink(&outside, dir.join("alias.txt")).unwrap();
    }
    export_of(&dir, "e", "Book", false).unwrap();
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
    assert_eq!(std::fs::read(root.path().join("elsewhere/precious.txt")).unwrap(), b"keep");
    #[cfg(unix)]
    assert!(dir.join("alias.txt").is_symlink(), "a link is not followed or removed");
}

#[test]
fn a_picture_is_cut_to_the_shape_its_window_was_worked_out_for() {
    // A portrait picture in a square frame: the middle square of it, not all of it squeezed.
    let mut p = publication(vec![vec![photo("k", whole())]]);
    p.pages[0].items[0] = Item::Photo {
        rect: MmRect { x: 0.0, y: 0.0, w: 100.0, h: 100.0 },
        key: "k".into(),
        window: whole(),
        aspect: Some(1.0),
    };
    let dir = tempfile::tempdir().unwrap();
    let report = export(&p, dir.path(), (100, 200), Options { max_px: 0, quality: 90 });
    let file = pictures(&report)[0].clone();
    assert_eq!(dimensions(dir.path(), &file), (100, 100));
    // It is the middle of the picture: its pixels run from row 50 of 200.
    let middle = image::open(dir.path().join(&file)).unwrap().to_rgb8();
    let top = middle.get_pixel(50, 0)[1] as i32;
    assert!((top - 50).abs() < 6, "the top row of the cut came from row 50: {top}");
    // A picture of the shape it was worked out for is not cut.
    let report = export(&p, dir.path(), (100, 100), Options { max_px: 0, quality: 90 });
    assert_eq!(dimensions(dir.path(), pictures(&report)[0]), (100, 100));
}

#[test]
fn warnings_name_the_file_the_user_knows() {
    let mut p = publication(vec![vec![photo("c0ffee", whole())]]);
    p.names.insert("c0ffee".into(), "IMG_0042.RAF".into());
    let dir = tempfile::tempdir().unwrap();
    let report = write_html(&p, dir.path(), &mut |_| Ok(None), Options::default()).unwrap();
    assert_eq!(report.warnings, ["photo IMG_0042.RAF: no picture to export"]);
}
