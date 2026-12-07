//! Tests of the kept previews.

use std::time::Duration;

use c1model::{
    ApplyPlan, ApplyReport, Capabilities, Change, Compatibility, Cursor, ImageFormat, SourceEvent, SourceId,
    SourceInfo, WriteStatus,
};

use super::*;

/// A source with a preview and an original on disk, as the test sets them.
#[derive(Default)]
struct Fake {
    preview: Mutex<Option<ImageRef>>,
    original: Mutex<Option<ImageRef>>,
}

impl PhotoSource for Fake {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: SourceId("t".into()),
            name: "fake".into(),
            version: "1".into(),
            compatibility: Compatibility::tested("fake"),
        }
    }
    fn capabilities(&self) -> Capabilities {
        Capabilities::default()
    }
    fn snapshot(
        &self,
        _: Option<&Cursor>,
        _: &mut dyn FnMut(SourceEvent) -> c1model::source::Result<()>,
    ) -> c1model::source::Result<()> {
        Ok(())
    }
    fn image(&self, _: &PhotoId, tier: ImageTier) -> c1model::source::Result<Option<ImageRef>> {
        Ok(match tier {
            ImageTier::Thumb => None,
            ImageTier::Preview => lock(&self.preview).clone(),
            ImageTier::Original => lock(&self.original).clone(),
        })
    }
    fn write_status(&self) -> WriteStatus {
        WriteStatus::ReadOnly
    }
    fn plan(&self, _: &[Change]) -> c1model::source::Result<ApplyPlan> {
        Ok(ApplyPlan::default())
    }
    fn apply(&self, _: &ApplyPlan) -> c1model::source::Result<ApplyReport> {
        Ok(ApplyReport::default())
    }
}

fn jpeg(dir: &Path, name: &str, width: u32, height: u32, shade: u8) -> ImageRef {
    let path = dir.join(name);
    let pixels = c1image::RgbImage::from_pixel(width, height, [shade, 100, 50].into());
    std::fs::write(&path, c1image::encode_jpeg(&pixels, 90)).unwrap();
    ImageRef {
        path,
        format: ImageFormat::Jpeg,
        white_balance: None,
        rotation: 0,
        as_stored: true,
        monochrome: false,
        look: None,
        straighten: 0.0,
        crop: None,
        local_contrast: Default::default(),
    }
}

fn id(n: u32) -> PhotoId {
    PhotoId { source: SourceId("t".into()), ext: n.to_string() }
}

#[test]
fn a_preview_is_made_once_and_again_when_its_source_changes() {
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 64, 48, 10));
    let previews = Previews::new(dir.path().join("previews"));
    let first = previews.get(&source, &id(1), true).unwrap().unwrap();
    assert_eq!(first.tier, ImageTier::Preview);
    let again = previews.get(&source, &id(1), false).unwrap().unwrap();
    assert_eq!(again, first);
    assert_eq!(previews.counts(), Counts { kept: 1, made: 1 });
    // Capture One renders it again: made again.
    std::thread::sleep(Duration::from_millis(20));
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 80, 48, 200));
    let new = previews.get(&source, &id(1), true).unwrap().unwrap();
    assert_ne!(new.jpeg, first.jpeg);
    assert_eq!(previews.counts().made, 2);
    // The same as `large_image` gives, uncached.
    assert_eq!(large_image(&source, &id(1), true).unwrap().unwrap(), new);
}

#[test]
fn without_a_preview_the_original_stands_in_only_where_asked() {
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.original) = Some(jpeg(dir.path(), "o.jpg", 4000, 3000, 30));
    let previews = Previews::new(dir.path().join("previews"));
    assert_eq!(previews.get(&source, &id(2), false).unwrap(), None, "a grid tile: nothing");
    let large = previews.get(&source, &id(2), true).unwrap().unwrap();
    assert_eq!(large.tier, ImageTier::Original);
    let fitted = c1image::load(&ImageRef {
        path: {
            let p = dir.path().join("check.jpg");
            std::fs::write(&p, &large.jpeg).unwrap();
            p
        },
        ..lock(&source.original).clone().unwrap()
    })
    .unwrap();
    assert_eq!(fitted.width(), PREVIEW_EDGE);
    assert_eq!(previews.get(&source, &id(2), true).unwrap().unwrap(), large);
    assert_eq!(previews.counts(), Counts { kept: 1, made: 1 });
    assert_eq!(previews.get(&source, &id(2), false).unwrap(), None, "kept, but not for a grid tile");
    // A preview made since wins.
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 64, 48, 10));
    assert_eq!(previews.get(&source, &id(2), true).unwrap().unwrap().tier, ImageTier::Preview);
    // An unreadable preview: the original, kept until either changes.
    std::fs::write(dir.path().join("p.jpg"), b"not a jpeg").unwrap();
    assert!(previews.get(&source, &id(2), false).is_err());
    assert_eq!(previews.get(&source, &id(2), true).unwrap().unwrap().tier, ImageTier::Original);
    let made = previews.counts().made;
    assert_eq!(previews.get(&source, &id(2), true).unwrap().unwrap().tier, ImageTier::Original);
    assert_eq!(previews.counts().made, made, "the unreadable preview is not tried again");
}

#[test]
fn past_the_cap_the_previews_used_longest_ago_go() {
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 600, 400, 10));
    let one = Previews::new(dir.path().join("probe")).get(&source, &id(0), false).unwrap().unwrap().jpeg.len() as u64;
    let previews = Previews::with_cap(dir.path().join("previews"), one * 3 + one / 2);
    for n in 1..=3 {
        previews.get(&source, &id(n), false).unwrap();
        std::thread::sleep(Duration::from_millis(20));
    }
    // 1 used again: 2 is now the oldest used.
    previews.get(&source, &id(1), false).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    previews.get(&source, &id(4), false).unwrap();
    let left: Vec<bool> = (1..=4).map(|n| previews.path(&id(n)).is_file()).collect();
    assert_eq!(left, [true, false, true, true]);
    assert!(previews.count() <= one * 3 + one / 2);
}

#[test]
fn many_asking_for_one_photo_at_once_share_one_making() {
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 1200, 800, 10));
    let previews = Previews::new(dir.path().join("previews"));
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| previews.get(&source, &id(5), true).unwrap().unwrap());
        }
    });
    assert_eq!(previews.counts(), Counts { kept: 5, made: 1 });
    assert!(lock(&previews.making).is_empty());
    assert_eq!(*lock(&previews.gate.free), MAKERS);
}

#[test]
fn no_more_than_makers_are_made_at_once_and_different_photos_do_not_wait_on_each_other() {
    use std::sync::atomic::AtomicUsize;
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.original) = Some(jpeg(dir.path(), "o.jpg", 300, 200, 30));
    let previews = Previews::new(dir.path().join("previews"));
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let (n, m) = (now.clone(), most.clone());
    *lock(&previews.rendered) = Some(Arc::new(move || {
        let in_flight = n.fetch_add(1, Ordering::SeqCst) + 1;
        m.fetch_max(in_flight, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(60));
        n.fetch_sub(1, Ordering::SeqCst);
    }));
    std::thread::scope(|s| {
        for k in 10..18 {
            let (previews, source) = (&previews, &source);
            s.spawn(move || previews.get(source, &id(k), true).unwrap().unwrap());
        }
    });
    assert_eq!(most.load(Ordering::SeqCst), MAKERS, "as many as the gate lets, and no more");
    assert_eq!(previews.counts().made, 8);
}

#[test]
fn a_file_rewritten_while_its_preview_is_made_is_shown_but_not_kept() {
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 64, 48, 10));
    let previews = Previews::new(dir.path().join("previews"));
    let file = dir.path().to_owned();
    *lock(&previews.rendered) = Some(Arc::new(move || {
        // Capture One renders it again meanwhile.
        jpeg(&file, "p.jpg", 96, 48, 220);
    }));
    assert!(previews.get(&source, &id(1), false).unwrap().is_some());
    *lock(&previews.rendered) = None;
    assert!(!previews.path(&id(1)).with_extension("json").exists(), "not kept");
    let new = previews.get(&source, &id(1), false).unwrap().unwrap();
    assert_eq!(previews.counts(), Counts { kept: 0, made: 2 }, "made again from the new file");
    assert_eq!(previews.get(&source, &id(1), false).unwrap().unwrap(), new);
}

#[test]
fn a_preview_of_another_renderer_or_with_a_broken_note_is_made_again() {
    let dir = tempfile::tempdir().unwrap();
    let source = Fake::default();
    *lock(&source.preview) = Some(jpeg(dir.path(), "p.jpg", 64, 48, 10));
    let previews = Previews::new(dir.path().join("previews"));
    previews.get(&source, &id(1), false).unwrap();
    let note = previews.path(&id(1)).with_extension("json");
    // Made by an older build.
    let mut record: serde_json::Value = serde_json::from_slice(&std::fs::read(&note).unwrap()).unwrap();
    record.as_object_mut().unwrap().remove("render");
    std::fs::write(&note, serde_json::to_vec(&record).unwrap()).unwrap();
    previews.get(&source, &id(1), false).unwrap();
    assert_eq!(previews.counts(), Counts { kept: 0, made: 2 });
    // A note cut short, then one with its preview let go.
    std::fs::write(&note, b"{\"render\": 1, \"fr").unwrap();
    previews.get(&source, &id(1), false).unwrap();
    std::fs::remove_file(previews.path(&id(1))).unwrap();
    assert!(previews.get(&source, &id(1), false).unwrap().is_some());
    assert_eq!(previews.counts(), Counts { kept: 0, made: 4 });
    // A note left alone is taken out when the previews are counted.
    std::fs::write(previews.path(&id(9)).with_extension("json"), b"{}").unwrap();
    previews.count();
    assert!(!previews.path(&id(9)).with_extension("json").exists());
    assert_eq!(previews.get(&source, &id(1), false).unwrap().map(|l| l.tier), Some(ImageTier::Preview));
    assert_eq!(previews.counts().kept, 1);
}
