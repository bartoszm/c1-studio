use super::*;
use c1export::FontFile;
use c1export::{Binding, SCHEMA, Side, SizeMm, Styles};

const W: f64 = 148.0;
const H: f64 = 210.0;

fn page(number: u32, side: Side, items: Vec<Item>) -> Page {
    Page { trim: SizeMm { w: W, h: H }, bleed: 0.0, side, number: Some(number), cover: false, items }
}

fn doc(pages: Vec<Page>) -> ExportDoc {
    ExportDoc {
        schema: SCHEMA,
        title: "Halloween".into(),
        binding: Binding::Left,
        styles: Styles::of_book(W, H),
        pages,
    }
}

fn image(key: &str, clip: MmRect, photo: MmRect) -> Item {
    Item::Image { key: key.into(), clip, photo }
}

fn caption(text: &str) -> Item {
    Item::Text {
        text: text.into(),
        role: TextRole::Caption,
        at: MmRect { x: 10.0, y: 180.0, w: 128.0, h: 0.0 },
        align: Align::Start,
        valign: VAlign::Top,
        style: None,
    }
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> MmRect {
    MmRect { x, y, w, h }
}

/// A picture red on its left half and blue on its right.
fn halves(w: u32, h: u32) -> Vec<u8> {
    let img =
        RgbImage::from_fn(w, h, |x, _| if x < w / 2 { image::Rgb([220, 20, 20]) } else { image::Rgb([20, 20, 220]) });
    c1image::encode_jpeg(&img, 95)
}

/// A book of three pages: a photo on the first, one across the second and third.
fn book() -> ExportDoc {
    doc(vec![
        page(
            1,
            Side::Right,
            vec![
                image("a", rect(10.0, 10.0, 128.0, 85.0), rect(10.0, 10.0, 128.0, 85.0)),
                caption("Kraków <night> & “dzień” 港"),
            ],
        ),
        page(2, Side::Left, vec![image("b", rect(0.0, 20.0, W, 100.0), rect(0.0, 20.0, 2.0 * W, 100.0))]),
        page(3, Side::Right, vec![image("b", rect(0.0, 20.0, W, 100.0), rect(-W, 20.0, 2.0 * W, 100.0))]),
    ])
}

fn written(doc: &ExportDoc, form: Form, sharing: &Sharing) -> Zine {
    let mut photo = |key: &str| Ok(Some(if key == "b" { halves(2960, 1000) } else { halves(1500, 1000) }));
    write(doc, sharing, form, &[], &mut photo, &mut |_, _| true).unwrap().unwrap()
}

fn html(z: &Zine) -> String {
    String::from_utf8(z.files[0].1.clone()).unwrap()
}

fn decoded(z: &Zine, name: &str) -> RgbImage {
    let bytes = &z.files.iter().find(|(n, _)| n == name).unwrap().1;
    image::load_from_memory(bytes).unwrap().into_rgb8()
}

#[test]
fn a_folder_holds_the_page_and_a_picture_for_each_photo_on_each_page() {
    let z = written(&book(), Form::Folder, &Sharing::default());
    let names: Vec<&str> = z.files.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["index.html", "link.jpg", "img/001-1.jpg", "img/002-1.jpg", "img/003-1.jpg"]);
    let page = html(&z);
    for i in 0..3 {
        assert!(page.contains(&format!("data-i=\"{i}\"")), "page {i}");
    }
    for name in &names[2..] {
        assert!(page.contains(&format!("src=\"{name}\"")), "{name}");
    }
    // Two spreads: the first page alone on the right, then 2 and 3.
    assert_eq!(page.matches("<div class=\"sp\">").count(), 2);
    assert!(!page.contains("http"), "nothing is asked of another site");
    assert!(z.problems.is_empty());
}

#[test]
fn one_file_has_its_pictures_inside() {
    let z = written(&book(), Form::OneFile, &Sharing::default());
    assert_eq!(z.files.len(), 1);
    let page = html(&z);
    assert!(!page.contains("img/"));
    assert_eq!(page.matches("src=\"data:image/jpeg;base64,").count(), 3);
    assert!(!page.contains("og:image"), "a link's picture needs an address");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("Halloween.html");
    z.save_file(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap().len() as u64, z.bytes());
}

#[test]
fn a_photo_is_cut_to_what_its_page_shows() {
    // Only the right (blue) half of the photo shows.
    let d =
        doc(vec![page(1, Side::Right, vec![image("a", rect(74.0, 10.0, 64.0, 85.0), rect(10.0, 10.0, 128.0, 85.0))])]);
    let z = written(&d, Form::Folder, &Sharing::default());
    let cut = decoded(&z, "img/001-1.jpg");
    for (x, y, px) in cut.enumerate_pixels() {
        assert!(px.0[2] > 150 && px.0[0] < 90, "red at {x},{y}: {:?}", px.0);
    }
}

#[test]
fn a_photo_across_the_gutter_is_cut_in_two_halves_that_meet() {
    let z = written(&book(), Form::Folder, &Sharing::default());
    let (left, right) = (decoded(&z, "img/002-1.jpg"), decoded(&z, "img/003-1.jpg"));
    assert_eq!(left.dimensions(), right.dimensions());
    assert!(left.get_pixel(left.width() / 2, 10).0[0] > 150, "the left page has the red half");
    assert!(right.get_pixel(right.width() / 2, 10).0[2] > 150, "the right page has the blue half");
    // As large as a screen needs: a page's long edge at PAGE_PX.
    let want = (W * PAGE_PX / H).round() as u32;
    assert!(left.width().abs_diff(want) <= 1, "{} for {want}", left.width());
}

#[test]
fn a_picture_is_never_made_larger_and_keeps_no_metadata() {
    let mut photo = |_: &str| Ok(Some(halves(300, 200)));
    let z = write(&book(), &Sharing::default(), Form::Folder, &[], &mut photo, &mut |_, _| true).unwrap().unwrap();
    let a = decoded(&z, "img/001-1.jpg");
    assert!(a.width() <= 300);
    for (name, bytes) in &z.files[1..] {
        assert!(!bytes.windows(4).any(|w| w == b"Exif"), "{name}");
    }
}

#[test]
fn texts_are_escaped_and_captions_go_below_on_a_phone() {
    let page = html(&written(&book(), Form::Folder, &Sharing::default()));
    let words = "Kraków &lt;night&gt; &amp; “dzień” 港";
    assert!(page.contains(&format!("<span>{words}</span>")), "on the page");
    assert!(page.contains(&format!("<div class=\"caps\" data-i=\"0\"><p>{words}</p></div>")), "below it");
    assert!(!page.contains("<night>"));
}

#[test]
fn sharing_names_the_page_and_its_link() {
    let sharing = Sharing {
        title: "Halloween <2026>".into(),
        description: "Kraków & New York".into(),
        author: "B.".into(),
        rights: "© 2026 B.".into(),
        address: "https://example.com/zines/halloween/".into(),
        picture: Some("b".into()),
    };
    let z = written(&book(), Form::Folder, &sharing);
    let page = html(&z);
    assert!(page.contains("<title>Halloween &lt;2026&gt;</title>"));
    assert!(page.contains("<meta property=\"og:description\" content=\"Kraków &amp; New York\">"));
    assert!(page.contains("<meta property=\"og:image\" content=\"https://example.com/zines/halloween/link.jpg\">"));
    assert!(page.contains("<meta name=\"author\" content=\"B.\">"));
    assert!(page.contains("<span id=\"rights\">© 2026 B.</span>"));
    assert!(page.contains("<link rel=\"icon\" href=\"data:image/jpeg;base64,"));
    let link = decoded(&z, "link.jpg");
    assert_eq!(link.dimensions(), LINK_PX);
    assert!(page.contains("<meta property=\"og:image:width\" content=\"1200\">"));
    // Without an address the picture is named beside the page; the book's name is the title.
    let page = html(&written(&book(), Form::Folder, &Sharing::default()));
    assert!(page.contains("<meta property=\"og:image\" content=\"link.jpg\">"));
    assert!(page.contains("<title>Halloween</title>"));
    assert_eq!(absolute("https://a.b/z/index.html", "link.jpg"), "https://a.b/z/link.jpg");
    assert_eq!(absolute("https://a.b/z", "link.jpg"), "https://a.b/z/link.jpg");
}

#[test]
fn a_links_picture_shows_only_what_the_book_shows() {
    // Only the blue half of "a" shows; "b" is in the book but on no page's paper.
    let d = doc(vec![page(
        1,
        Side::Right,
        vec![
            image("b", rect(-60.0, 10.0, 40.0, 40.0), rect(-60.0, 10.0, 40.0, 40.0)),
            image("a", rect(74.0, 10.0, 64.0, 85.0), rect(10.0, 10.0, 128.0, 85.0)),
        ],
    )]);
    let mut photo = |key: &str| Ok(Some(if key == "b" { halves(400, 400) } else { halves(1500, 1000) }));
    let sharing = Sharing { picture: Some("b".into()), ..Sharing::default() };
    let z = write(&d, &sharing, Form::Folder, &[], &mut photo, &mut |_, _| true).unwrap().unwrap();
    let link = decoded(&z, "link.jpg");
    for (x, y, px) in link.enumerate_pixels() {
        assert!(px.0[2] > 150 && px.0[0] < 90, "red at {x},{y}: {:?}", px.0);
    }
    // A photo across the gutter: both halves, as the spread shows it.
    let (whole, _) = written(&book(), Form::Folder, &Sharing { picture: Some("b".into()), ..Sharing::default() })
        .files
        .into_iter()
        .find(|(n, _)| n == "link.jpg")
        .map(|(_, b)| (image::load_from_memory(&b).unwrap().into_rgb8(), ()))
        .unwrap();
    assert!(whole.get_pixel(100, 300).0[0] > 150 && whole.get_pixel(1100, 300).0[2] > 150);
}

#[test]
fn a_photo_that_cannot_be_had_is_said_and_the_rest_written() {
    let mut photo = |key: &str| Ok((key == "a").then(|| halves(600, 400)));
    let z = write(&book(), &Sharing::default(), Form::Folder, &[], &mut photo, &mut |_, _| true).unwrap().unwrap();
    assert_eq!(z.files.iter().filter(|(n, _)| n.starts_with("img/")).count(), 1);
    assert_eq!(z.problems.len(), 1, "said once, though on two pages: {:?}", z.problems);
    assert!(z.problems[0].what.contains("The photo b is left out"));
}

#[test]
fn a_photo_that_cannot_be_had_is_asked_for_once_and_the_link_takes_the_next() {
    let mut asked = Vec::new();
    let mut photo = |key: &str| {
        asked.push(key.to_owned());
        Ok((key == "b").then(|| halves(600, 400)))
    };
    let mut d = book();
    d.pages.push(page(4, Side::Left, vec![image("a", rect(10.0, 10.0, 50.0, 50.0), rect(10.0, 10.0, 50.0, 50.0))]));
    let z = write(&d, &Sharing::default(), Form::Folder, &[], &mut photo, &mut |_, _| true).unwrap().unwrap();
    assert_eq!(asked.iter().filter(|k| *k == "a").count(), 1, "{asked:?}");
    assert_eq!(z.problems.len(), 1, "{:?}", z.problems);
    assert!(z.files.iter().any(|(n, _)| n == "link.jpg"), "the link shows b");
}

#[test]
fn a_stopped_export_gives_nothing() {
    let mut photo = |_: &str| Ok(Some(halves(60, 40)));
    let mut stop = |done: usize, _: usize| done < 2;
    assert!(write(&book(), &Sharing::default(), Form::Folder, &[], &mut photo, &mut stop).unwrap().is_none());
}

#[test]
fn a_folder_takes_only_this_books_export_and_keeps_the_users_files() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("zine");
    let z = written(&book(), Form::Folder, &Sharing::default());
    z.save_folder(&out, "book-1", "Halloween").unwrap();
    assert!(out.join("index.html").is_file() && out.join("img/003-1.jpg").is_file() && out.join(MARKER).is_file());
    std::fs::write(out.join("notes.txt"), b"mine").unwrap();
    // Again, with a page less: its picture goes, the user's file stays.
    let mut fewer = book();
    fewer.pages.pop();
    written(&fewer, Form::Folder, &Sharing::default()).save_folder(&out, "book-1", "Halloween").unwrap();
    assert!(!out.join("img/003-1.jpg").exists());
    assert!(out.join("img/002-1.jpg").is_file());
    assert_eq!(std::fs::read(out.join("notes.txt")).unwrap(), b"mine");
    // Another book's export, and a folder of other files, are not written to.
    let Err(e) = z.save_folder(&out, "book-2", "Other") else { panic!("another book's folder") };
    assert!(e.to_string().contains("“Halloween”"), "{e}");
    let other = dir.path().join("other");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("a.txt"), b"x").unwrap();
    let Err(e) = z.save_folder(&other, "book-1", "Halloween") else { panic!("a folder of other files") };
    assert!(e.to_string().contains("not empty"), "{e}");
}

#[test]
fn a_marker_cannot_name_files_outside_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("zine");
    std::fs::create_dir(&out).unwrap();
    let outside = dir.path().join("keep.txt");
    std::fs::write(&outside, b"keep").unwrap();
    let marker = Marker {
        book: "book-1".into(),
        title: "x".into(),
        files: vec!["../keep.txt".into(), outside.display().to_string()],
    };
    std::fs::write(out.join(MARKER), serde_json::to_vec(&marker).unwrap()).unwrap();
    written(&book(), Form::Folder, &Sharing::default()).save_folder(&out, "book-1", "Halloween").unwrap();
    assert_eq!(std::fs::read(&outside).unwrap(), b"keep");
}

#[test]
fn base64_is_as_the_standard_says() {
    assert_eq!(data_uri("t", b""), "data:t;base64,");
    assert_eq!(data_uri("t", b"f"), "data:t;base64,Zg==");
    assert_eq!(data_uri("t", b"fo"), "data:t;base64,Zm8=");
    assert_eq!(data_uri("t", b"foobar"), "data:t;base64,Zm9vYmFy");
}

#[test]
fn needed_pixels_follow_the_photos_size_on_the_page() {
    let needed = needed(&book());
    let ppmm = PAGE_PX / H;
    assert_eq!(needed["a"], (128.0 * ppmm).ceil() as u32);
    assert_eq!(needed["b"], (2.0 * W * ppmm).ceil() as u32);
    let size = estimate(&book(), Form::Folder);
    assert!(size > 100_000 && size < estimate(&book(), Form::OneFile));
}

#[test]
fn weight_slant_spacing_and_capitals_are_written_and_nothing_when_unset() {
    let mut d = book();
    d.styles.title.weight = 700;
    d.styles.title.upper = true;
    let own = TextStyle { italic: true, tracking: 50.0, ..d.styles.caption.clone() };
    d.pages[0].items.push(Item::Text {
        text: "Harbour".into(),
        role: TextRole::Caption,
        at: rect(10.0, 190.0, 128.0, 0.0),
        align: Align::Start,
        valign: VAlign::Top,
        style: Some(Box::new(own)),
    });
    let page = html(&written(&d, Form::Folder, &Sharing::default()));
    assert!(page.contains("font-weight: 700; text-transform: uppercase; }"), "the titles' rule");
    assert!(
        page.contains(";font-weight:400;font-style:italic;letter-spacing:0.050em;text-transform:none"),
        "the caption's own"
    );
    // A title set back to plain over its bold, capitalised kind says so.
    let mut d = book();
    d.styles.title.weight = 700;
    d.styles.title.upper = true;
    let plain = TextStyle { weight: 400, upper: false, ..d.styles.title.clone() };
    d.pages[0].items.push(Item::Text {
        text: "Plain".into(),
        role: TextRole::Title,
        at: rect(10.0, 20.0, 128.0, 20.0),
        align: Align::Start,
        valign: VAlign::Top,
        style: Some(Box::new(plain)),
    });
    let page = html(&written(&d, Form::Folder, &Sharing::default()));
    assert!(
        page.contains(";font-weight:400;font-style:normal;letter-spacing:0.000em;text-transform:none"),
        "the title's own"
    );
    let plain = html(&written(&book(), Form::Folder, &Sharing::default()));
    assert!(!plain.contains("font-weight") && !plain.contains("letter-spacing") && !plain.contains("text-transform"));
}

#[test]
fn a_box_behind_a_text_is_its_background() {
    let mut d = book();
    let own = TextStyle { back: Some([255, 255, 255, 204]), ..d.styles.caption.clone() };
    d.pages[0].items.push(Item::Text {
        text: "On the photo".into(),
        role: TextRole::Caption,
        at: rect(10.0, 20.0, 60.0, 0.0),
        align: Align::Start,
        valign: VAlign::Top,
        style: Some(Box::new(own)),
    });
    let page = html(&written(&d, Form::Folder, &Sharing::default()));
    assert!(page.contains(";background:rgb(255 255 255 / 0.800)"), "the caption's box");
}

#[test]
fn fonts_carried_are_files_beside_the_page_or_in_it_with_their_faces() {
    let fonts = [
        FontFile { family: "Inter".into(), weight: (100, 900), italic: false, data: b"\0\x01\0\0font".to_vec() },
        FontFile { family: "Lora".into(), weight: (400, 400), italic: true, data: b"OTTOfont".to_vec() },
    ];
    let mut photo = |_: &str| Ok(None);
    let z = write(&book(), &Sharing::default(), Form::Folder, &fonts, &mut photo, &mut |_, _| true).unwrap().unwrap();
    let page = html(&z);
    assert!(page.contains(r#"@font-face { font-family: "Inter"; src: url("fonts/01-inter.ttf"); font-weight: 100 900; font-style: normal;"#), "{page}");
    assert!(page.contains(r#"src: url("fonts/02-lora.otf"); font-weight: 400; font-style: italic;"#));
    assert!(z.files.iter().any(|(n, d)| n == "fonts/01-inter.ttf" && d == &fonts[0].data));
    let z = write(&book(), &Sharing::default(), Form::OneFile, &fonts, &mut photo, &mut |_, _| true).unwrap().unwrap();
    assert!(html(&z).contains("url(\"data:font/otf;base64,"));
    assert!(!z.files.iter().any(|(n, _)| n.starts_with("fonts/")));
}
