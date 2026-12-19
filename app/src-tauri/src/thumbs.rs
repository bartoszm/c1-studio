//! The thumbnails and previews: filling them in the background, counting those missing,
//! and serving images to the window.

use super::*;

/// Changes the footer's thumbnail state, and tells the window.
pub(crate) fn report_fill(app: &AppHandle, s: &Arc<Session>, change: impl FnOnce(FillState) -> FillState) {
    let state = {
        let mut fill = s.fill.lock().unwrap_or_else(|e| e.into_inner());
        *fill = change(std::mem::take(&mut *fill));
        fill.clone()
    };
    if is_current(app, s) {
        let _ = app.emit("thumbs", state);
    }
}

/// Counts the photos without a thumbnail, in the background. Asked while counting, it
/// counts once more after.
pub(crate) fn count_missing(app: &AppHandle) {
    let Ok(s) = app.state::<App>().session() else { return };
    in_turn(
        app,
        s,
        |s| &s.counting,
        |s| &s.count_again,
        |app, s| {
            let counted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                s.thumbs.missing(&s.library, s.source.as_ref())
            }));
            match counted {
                Ok(Ok(missing)) => report_fill(app, s, |state| state.counted(missing.len())),
                Ok(Err(e)) => s.log.event(&format!("Counting the photos without a thumbnail failed: {e:#}"), &[]),
                Err(_) => s.log.event("Counting the photos without a thumbnail crashed", &[]),
            }
        },
    );
}

/// Runs `work` on a thread of its own, one run at a time. Asked while a run is under way
/// (`again`), it runs once more after, however often it was asked meanwhile.
pub(crate) fn in_turn(
    app: &AppHandle,
    s: Arc<Session>,
    running: fn(&Session) -> &AtomicBool,
    again: fn(&Session) -> &AtomicBool,
    work: fn(&AppHandle, &Arc<Session>),
) {
    again(&s).store(true, Ordering::SeqCst);
    if running(&s).swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        loop {
            while again(&s).swap(false, Ordering::SeqCst) && is_current(&handle, &s) {
                work(&handle, &s);
            }
            running(&s).store(false, Ordering::SeqCst);
            // Asked again just as this run ended: run once more, unless another run has
            // started meanwhile.
            if !again(&s).load(Ordering::SeqCst) || running(&s).swap(true, Ordering::SeqCst) {
                break;
            }
        }
    });
}

/// Counts the photos (as the library shows them unfiltered) with no preview of the
/// source's own, in the background apart from the thumbnail count, and tells the window.
pub(crate) fn count_no_preview(app: &AppHandle) {
    let Ok(s) = app.state::<App>().session() else { return };
    if !s.source.capabilities().lists_missing_previews {
        return;
    }
    in_turn(
        app,
        s,
        |s| &s.counting_previews,
        |s| &s.previews_again,
        |app, s| {
            let counted = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                rows_without_preview_in(s, &Filter::default(), Duration::ZERO)
            }));
            let count = match counted {
                Ok(Ok(rows)) => Some(rows.len()),
                Ok(Err(e)) => {
                    s.log.event(&format!("Counting the photos without a preview failed: {e:#}"), &[]);
                    None
                }
                Err(_) => {
                    s.log.event("Counting the photos without a preview crashed", &[]);
                    None
                }
            };
            *s.no_preview.lock().unwrap_or_else(|e| e.into_inner()) = count;
            if is_current(app, s) {
                let _ = app.emit("no-preview", count);
            }
        },
    );
}

/// How long the source's list of photos without a preview is used again rather than
/// asked afresh: long enough for a Select clicked just after the count came in.
pub(crate) const NO_PREVIEW_KEPT: Duration = Duration::from_secs(30);

/// Of the photos `filter` selects, in row order, those with no preview of the source's
/// own: one listing from the source (a few seconds for a whole catalog), or the last one
/// when it is younger than `reuse`.
pub(crate) fn rows_without_preview_in(s: &Session, filter: &Filter, reuse: Duration) -> anyhow::Result<Vec<u64>> {
    let kept = s.no_preview_listed.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let missing = match kept {
        Some((at, keys)) if at.elapsed() < reuse => keys,
        _ => {
            let keys: Arc<HashSet<String>> = Arc::new(s.source.missing_previews()?.iter().map(PhotoId::key).collect());
            *s.no_preview_listed.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), keys.clone()));
            keys
        }
    };
    if missing.is_empty() {
        return Ok(Vec::new());
    }
    let options = QueryOptions { sort: c1index::Sort::Row, ..QueryOptions::default() };
    let rows = s.library.query(filter, &options)?.rows;
    Ok(s.library.rows_with_key(rows, |key| missing.contains(key)))
}

/// Photos counted without a preview of the source's own, for the footer; `None` until
/// counted, or for a source that cannot tell.
#[tauri::command]
pub(crate) async fn no_preview_count(app: State<'_, App>) -> Result<Option<usize>, String> {
    Ok(*app.session()?.no_preview.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Of the photos `filter` selects, those with no preview of the source's own (Capture
/// One never built it), in row order. Uses the count's listing while it is seconds old,
/// else asks the source afresh: previews built since are left out.
#[tauri::command]
pub(crate) async fn rows_without_preview(app: State<'_, App>, filter: Filter) -> Result<Vec<u64>, String> {
    blocking(app, move |s| rows_without_preview_in(s, &filter, NO_PREVIEW_KEPT)).await
}

/// What `/large/<row>` last sent for the photo: `"original"` when it stood in for a
/// preview the source lacks or could not read, else `"preview"`. Asked once the image
/// has loaded, so it needs no look at the source.
#[tauri::command]
pub(crate) async fn preview_kind(app: State<'_, App>, row: u64) -> Result<&'static str, String> {
    let from_original = app.session()?.from_original.lock().unwrap_or_else(|e| e.into_inner()).contains(&row);
    Ok(if from_original { "original" } else { "preview" })
}

/// Makes a thumbnail for every photo without one, from its preview or else its original,
/// then measures the new ones. Photos that failed before are tried again.
#[tauri::command]
pub(crate) async fn fill_thumbnails(app: AppHandle) -> Result<(), String> {
    start_fill(&app)
}

/// Starts [`fill_thumbnails`]' run in the background, unless one is under way.
pub(crate) fn start_fill(app: &AppHandle) -> Result<(), String> {
    let s = app.state::<App>().session()?;
    if s.filling.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let _done = Lowers(&s.filling);
        s.thumbs.forget();
        let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_fill(&app, &s)));
        if run.is_err() {
            s.log.event("Making thumbnails stopped: it crashed", &[]);
            report_fill(&app, &s, |state| FillState { running: false, ..state });
        }
        if is_current(&app, &s) {
            let _ = app.emit("thumbs-done", ());
            start_analysis(&app);
        }
    });
    Ok(())
}

pub(crate) fn run_fill(app: &AppHandle, s: &Arc<Session>) {
    let missing = match s.thumbs.missing(&s.library, s.source.as_ref()) {
        Ok(missing) => missing,
        Err(e) => {
            s.log.event(&format!("Making thumbnails failed: {e:#}"), &[]);
            if is_current(app, s) {
                let _ = app.emit("sync-failed", format!("thumbnails: {e:#}"));
            }
            return;
        }
    };
    s.log.event(&format!("Making thumbnails for {} photos the source has none for", missing.len()), &[]);
    // One place of the few is left for the window's tiles.
    let threads = (c1index::thumbs::MAKERS - 1).max(1);
    let (done, failures) = s.thumbs.fill(s.source.as_ref(), &missing, threads, &s.fill_stop, |p| {
        report_fill(app, s, |_| FillState::under_way(p));
    });
    let reasons = log_fill(s, &done, &failures);
    report_fill(app, s, |_| FillState::finished(done, reasons));
}

/// Writes how a thumbnail run went to the events log: a summary, why photos failed and
/// where their originals were looked for, then each photo. Returns the reasons counted.
pub(crate) fn log_fill(s: &Session, done: &Progress, failures: &[Failure]) -> Vec<(String, usize)> {
    let stopped = if done.done < done.total { " (stopped early)" } else { "" };
    let summary =
        format!("Thumbnails: made {} of {}, {} could not be made{stopped}", done.made, done.total, done.failed);
    if failures.is_empty() {
        s.log.event(&summary, &[]);
        return Vec::new();
    }
    let mut reasons = BTreeMap::<Kind, usize>::new();
    // Folders whose originals were not found: usually one drive not connected.
    let mut folders = BTreeMap::<String, usize>::new();
    let mut lines = Vec::new();
    for f in failures {
        *reasons.entry(f.why.kind).or_default() += 1;
        let photo = s.library.photo(f.row).ok().flatten();
        let name = photo.as_ref().map_or_else(
            || format!("row {}", f.row),
            |p| match p.variant_index {
                0 => p.file.name.clone(),
                n => format!("{} (variant {})", p.file.name, n + 1),
            },
        );
        let path = photo.as_ref().and_then(|p| p.file.path.clone());
        if f.why.kind == Kind::Unreachable {
            let folder = path.as_deref().and_then(|p| std::path::Path::new(p).parent());
            *folders
                .entry(folder.map_or("(no path in the catalog)".into(), |d| d.display().to_string()))
                .or_default() += 1;
        }
        lines.push(format!(
            "{name}  —  {}  —  {}",
            f.why.detail,
            path.as_deref().unwrap_or("(no path in the catalog)")
        ));
    }
    let mut reasons: Vec<(String, usize)> = reasons.into_iter().map(|(k, n)| (k.reason().to_string(), n)).collect();
    reasons.sort_by_key(|r| std::cmp::Reverse(r.1));
    let mut folders: Vec<_> = folders.into_iter().collect();
    folders.sort_by_key(|f| std::cmp::Reverse(f.1));
    let mut details = vec!["Why:".to_string()];
    details.extend(reasons.iter().map(|(r, n)| format!("  {n:>6}  {r}")));
    if !folders.is_empty() {
        details.push("Originals not found, by folder (is the drive connected?):".into());
        details.extend(folders.iter().take(30).map(|(d, n)| format!("  {n:>6}  {d}")));
        if folders.len() > 30 {
            details.push(format!("  … and {} more folders", folders.len() - 30));
        }
    }
    details.push("Photos:".into());
    details.extend(lines.into_iter().map(|l| format!("  {l}")));
    s.log.event(&summary, &details);
    reasons
}

#[tauri::command]
pub(crate) async fn thumbs_state(app: State<'_, App>) -> Result<FillState, String> {
    Ok(app.session()?.fill.lock().unwrap().clone())
}

/// `/thumb/<row>` serves the source's own thumbnail (Capture One's): a JPEG with every edit, cut to the crop;
/// for a photo without one, one made here (from its preview or original) the first time.
/// `/preview/<row>` renders the source's large preview (~300 ms), framed alike, and sends
/// it as JPEG; a photo without one gets nothing, and a grid tile keeps its thumbnail.
/// `/large/<row>` is the preview for the viewer and Compare: a photo the source has no
/// preview for (Capture One never built it, or left one it cannot read) gets its
/// original instead when that can be reached (a camera raw's embedded JPEG: turned and
/// cropped, without the edits), scaled to [`PREVIEW_EDGE`]; else nothing, and the window
/// keeps the thumbnail. Grid tiles stay off it: decoding originals for a screen of tiles
/// costs too much.
/// `/sheet/<run>/<call>` is the contact sheet an AI run sent in that call, while it is kept
/// (the run's start in the path keeps a cached one from passing for another run's).
///
/// Without `make`, `/preview/` and `/large/` send only a preview kept from before, and
/// nothing when there is none: [`image_response`] then waits for a turn to make it.
pub(crate) fn serve(app: &AppHandle, path: &str, make: bool) -> anyhow::Result<Option<Served>> {
    let mut parts = path.trim_start_matches('/').split('/');
    let what = parts.next();
    match what {
        Some("thumb" | "preview" | "large") => {}
        Some("final") => {
            let Some(tag) = parts.next() else { return Ok(None) };
            return Ok(edition_export::final_thumb(tag).map(Served::kept));
        }
        Some("sheet") => {
            let Some(call) = parts.nth(1).and_then(|c| c.parse::<usize>().ok()) else { return Ok(None) };
            let s = app.state::<App>().session().map_err(anyhow::Error::msg)?;
            let sheets = s.describe_sheets.lock().unwrap_or_else(|e| e.into_inner());
            return Ok(sheets.iter().find(|(n, _)| *n == call).map(|(_, jpeg)| Served::kept(jpeg.clone())));
        }
        _ => return Ok(None),
    }
    let Some(row) = parts.next().and_then(|r| r.parse::<u64>().ok()) else { return Ok(None) };
    let s = app.state::<App>().session().map_err(anyhow::Error::msg)?;
    let Some(id) = s.library.photo_id(row) else { return Ok(None) };
    if let Some(what @ ("preview" | "large")) = what {
        let or_original = what == "large";
        let found = if make {
            s.previews.get(s.source.as_ref(), &id, or_original)?
        } else {
            s.previews.find(s.source.as_ref(), &id, or_original)?
        };
        let from_original = found.as_ref().is_some_and(|large| large.tier == ImageTier::Original);
        if or_original && (make || found.is_some()) {
            let mut sent = s.from_original.lock().unwrap_or_else(|e| e.into_inner());
            if from_original {
                sent.insert(row)
            } else {
                sent.remove(&row)
            };
        }
        return Ok(found.map(|Large { jpeg, .. }| Served { jpeg, from_original }));
    }
    let made = s.thumbs.get_or_make(s.source.as_ref(), &id)?;
    if made.as_ref().is_some_and(|made| made.new) {
        report_fill(app, &s, FillState::made_one);
    }
    let Some(source) = made.map(|made| made.image) else { return Ok(None) };
    // A thumbnail without a crop is sent as stored; cutting one costs ~5 ms.
    if source.crop.is_none() {
        return Ok(Some(Served::kept(std::fs::read(&source.path)?)));
    }
    Ok(Some(Served::kept(c1image::encode_jpeg(&c1image::load(&source)?, 90))))
}

/// A JPEG [`serve`] sends, and whether it is an original standing in for the source's
/// preview: the window keeps that one only briefly, so a preview built later shows.
#[derive(Debug, PartialEq)]
pub(crate) struct Served {
    jpeg: Vec<u8>,
    from_original: bool,
}

impl Served {
    fn kept(jpeg: Vec<u8>) -> Self {
        Self { jpeg, from_original: false }
    }
}

/// A large JPEG of the photo and the tier it was made from, not kept: see
/// [`c1index::previews::large_image`]. [`serve`] keeps them ([`c1index::previews::Previews`]).
#[cfg(test)]
pub(crate) fn large_image(
    source: &dyn PhotoSource,
    id: &PhotoId,
    or_original: bool,
) -> anyhow::Result<Option<(Vec<u8>, ImageTier)>> {
    Ok(c1index::previews::large_image(source, id, or_original)?.map(|l| (l.jpeg, l.tier)))
}

/// What the protocol sends for `path`. A large preview not kept from before waits for its
/// turn to be made as a future, holding no thread, the viewer's (`/large/`) before the
/// book's and the grid's (`/preview/`): see [`turns`].
pub(crate) async fn image_response(app: AppHandle, path: String) -> Response<Vec<u8>> {
    let on_pool = |make: bool| {
        let (app, path) = (app.clone(), path.clone());
        async move {
            tauri::async_runtime::spawn_blocking(move || serve(&app, &path, make))
                .await
                .unwrap_or_else(|e| Err(anyhow::anyhow!("{e}")))
        }
    };
    let urgent = match path.trim_start_matches('/').split('/').next() {
        Some("large") => true,
        Some("preview") => false,
        _ => return response(on_pool(true).await),
    };
    match on_pool(false).await {
        Ok(None) => {}
        done => return response(done),
    }
    let making = match app.state::<App>().session() {
        Ok(s) => s.making.clone(),
        Err(e) => return response(Err(anyhow::Error::msg(e))),
    };
    let _turn = making.take(urgent).await;
    response(on_pool(true).await)
}

/// The protocol's answer to what [`serve`] found.
pub(crate) fn response(served: anyhow::Result<Option<Served>>) -> Response<Vec<u8>> {
    // Rows are stable and pixels change only when Capture One re-renders. An original
    // standing in for a preview is kept a minute: the viewer's warm-up of the next photo
    // still finds it, and a preview Capture One builds later shows soon. A missing image
    // is not kept: one may be made for it any moment.
    let (status, mime, body, keep) = match served {
        Ok(Some(Served { jpeg, from_original })) => {
            (StatusCode::OK, "image/jpeg", jpeg, if from_original { "max-age=60" } else { "max-age=600" })
        }
        Ok(None) => (StatusCode::NOT_FOUND, "text/plain", b"no such image".to_vec(), "no-store"),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, "text/plain", format!("{e:#}").into_bytes(), "no-store"),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, keep)
        .body(body)
        .expect("a static response always builds")
}

#[cfg(test)]
mod tests {
    use super::*;
    use c1model::{ImageRef, SourceId};

    /// A source whose preview and original are what a test puts there.
    #[derive(Default)]
    struct Pictures {
        preview: Option<ImageRef>,
        original: Option<ImageRef>,
    }

    impl PhotoSource for Pictures {
        fn info(&self) -> c1model::SourceInfo {
            c1model::SourceInfo {
                id: SourceId("t".into()),
                name: "pictures".into(),
                version: "1".into(),
                compatibility: Compatibility::tested("pictures"),
            }
        }
        fn capabilities(&self) -> c1model::Capabilities {
            c1model::Capabilities::default()
        }
        fn snapshot(
            &self,
            _: Option<&c1model::Cursor>,
            _: &mut dyn FnMut(c1model::SourceEvent) -> c1model::source::Result<()>,
        ) -> c1model::source::Result<()> {
            Ok(())
        }
        fn image(&self, _: &PhotoId, tier: ImageTier) -> c1model::source::Result<Option<ImageRef>> {
            Ok(match tier {
                ImageTier::Thumb => None,
                ImageTier::Preview => self.preview.clone(),
                ImageTier::Original => self.original.clone(),
            })
        }
        fn write_status(&self) -> WriteStatus {
            WriteStatus::ReadOnly
        }
        fn plan(&self, _: &[Change]) -> c1model::source::Result<c1model::ApplyPlan> {
            Ok(c1model::ApplyPlan::default())
        }
        fn apply(&self, _: &c1model::ApplyPlan) -> c1model::source::Result<c1model::ApplyReport> {
            Ok(c1model::ApplyReport::default())
        }
    }

    fn jpeg(dir: &Path, name: &str, width: u32, height: u32) -> ImageRef {
        let path = dir.join(name);
        let pixels = c1image::RgbImage::from_pixel(width, height, [200, 100, 50].into());
        std::fs::write(&path, c1image::encode_jpeg(&pixels, 90)).unwrap();
        ImageRef {
            path,
            format: c1model::ImageFormat::Jpeg,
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

    /// The size of the JPEG sent.
    fn size(jpeg: &[u8]) -> (u32, u32) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sent.jpg");
        std::fs::write(&path, jpeg).unwrap();
        c1image::load_jpeg_file(&path).unwrap().dimensions()
    }

    #[test]
    fn a_photo_without_a_preview_shows_its_original_when_it_can() {
        let dir = tempfile::tempdir().unwrap();
        let id = PhotoId::new(&SourceId("t".into()), "1");
        let original = jpeg(dir.path(), "original.jpg", 4000, 3000);
        // The source's own preview comes first, as it is.
        let source =
            Pictures { preview: Some(jpeg(dir.path(), "preview.jpg", 1920, 1440)), original: Some(original.clone()) };
        let (sent, tier) = large_image(&source, &id, true).unwrap().unwrap();
        assert_eq!((size(&sent), tier), ((1920, 1440), ImageTier::Preview));
        // Without one, the original, scaled down to a preview's size.
        let source = Pictures { preview: None, original: Some(original) };
        let (sent, tier) = large_image(&source, &id, true).unwrap().unwrap();
        assert_eq!((size(&sent), tier), ((c1index::previews::PREVIEW_EDGE, 1920), ImageTier::Original));
        // A grid tile's `/preview/` does not decode originals.
        assert_eq!(large_image(&source, &id, false).unwrap(), None);
        // Neither: nothing, and the window keeps the thumbnail.
        assert_eq!(large_image(&Pictures::default(), &id, true).unwrap(), None);
    }

    #[test]
    fn a_preview_that_cannot_be_read_gives_way_to_the_original() {
        let dir = tempfile::tempdir().unwrap();
        let id = PhotoId::new(&SourceId("t".into()), "1");
        // A `.cop` Capture One left cut short.
        let broken = ImageRef { path: dir.path().join("broken.jpg"), ..jpeg(dir.path(), "broken.jpg", 8, 8) };
        std::fs::write(&broken.path, b"\xFF\xD8\xFF\xE0 cut short").unwrap();
        let original = jpeg(dir.path(), "original.jpg", 4000, 3000);
        let source = Pictures { preview: Some(broken.clone()), original: Some(original) };
        let (sent, tier) = large_image(&source, &id, true).unwrap().unwrap();
        assert_eq!((size(&sent), tier), ((c1index::previews::PREVIEW_EDGE, 1920), ImageTier::Original));
        // Without the original to fall back on, or for a grid tile, the failure shows.
        assert!(large_image(&Pictures { preview: Some(broken.clone()), original: None }, &id, true).is_err());
        assert!(large_image(&source, &id, false).is_err());
    }

    #[test]
    fn an_original_standing_in_for_a_preview_is_kept_only_briefly() {
        let keep = |served| response(served).headers()[header::CACHE_CONTROL].to_str().unwrap().to_owned();
        assert_eq!(keep(Ok(Some(Served::kept(vec![1])))), "max-age=600");
        assert_eq!(keep(Ok(Some(Served { jpeg: vec![1], from_original: true }))), "max-age=60");
        assert_eq!(keep(Ok(None)), "no-store");
        assert_eq!(keep(Err(anyhow::anyhow!("unreadable"))), "no-store");
        assert_eq!(response(Ok(None)).status(), StatusCode::NOT_FOUND);
    }

    #[test]
    fn the_thumbnail_footer_follows_runs_counts_and_tiles() {
        let progress = |done, total, made, failed| Progress { done, total, made, failed };
        let run = FillState::under_way(progress(10, 40, 8, 2));
        assert_eq!((run.running, run.missing), (true, Some(32)));
        // A run under way counts for itself.
        assert_eq!(run.clone().counted(5).missing, Some(32));
        assert_eq!(run.made_one().missing, Some(32));
        let done = FillState::finished(progress(40, 40, 30, 10), vec![("drive".into(), 10)]);
        assert_eq!((done.running, done.missing, done.failed), (false, Some(10), 10));
        // Counted again with the same photos left: still "Try again", with the reasons.
        let same = done.clone().counted(10);
        assert_eq!((same.total, same.failed, same.reasons.len()), (40, 10, 1));
        // New photos imported: "Make them" again, the last run forgotten.
        let more = done.clone().counted(25);
        assert_eq!((more.missing, more.total, more.failed), (Some(25), 0, 0));
        assert!(more.reasons.is_empty());
        // A tile made one of the failed ones (its drive is back).
        let tile = done.made_one();
        assert_eq!((tile.missing, tile.failed), (Some(9), 9));
        // Nothing counted yet: a tile changes nothing.
        assert_eq!(FillState::default().made_one().missing, None);
    }
}
