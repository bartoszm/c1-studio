//! The desktop app: the library behind Tauri commands, and pixels behind the `c1img:`
//! protocol (`c1img://localhost/thumb/<row>`, `.../preview/<row>`, `.../large/<row>`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, RwLock, TryLockError};
use std::time::{Duration, Instant};

use c1index::previews::Large;
use c1index::thumbs::{Failure, Kind, Progress, Thumbs};
use c1index::{
    Filter, Library, OpenControl, OpenStep, Origin, PendingEdit, QueryOptions, QueryResult, SyncReport, SyncStep,
};
use c1model::provider::data_root;
use c1model::{
    BackupInfo, Change, Collection, CollectionChange, CollectionId, ColorLabel, Compatibility, GeoOrigin, GeoPoint,
    ImageTier, Iptc, KeywordPath, KeywordRemap, Op, Photo, PhotoId, PhotoSource, Pick, Place, Removal, SourceProgress,
    SourceSpec, Wording, WriteStatus,
};
use events::Log;
use serde::{Deserialize, Serialize};
use sources::{Offered, Recent};
use tauri::http::{Response, StatusCode, header};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;

mod ai;
mod cull;
mod edition_export;
mod events;
mod folders;
mod library;
mod projects;
mod sources;
mod turns;

struct Session {
    /// What is open: which provider, and where.
    spec: SourceSpec,
    source: Box<dyn PhotoSource>,
    library: Library,
    /// One sync or write to the source at a time.
    syncing: Mutex<()>,
    /// When the source was last looked at for changes by [`refresh`].
    last_refresh: Mutex<Instant>,
    /// Why the last sync failed, until one succeeds: shown however late the window asks.
    sync_error: Mutex<Option<String>>,
    /// The source has been read once in this session.
    synced: AtomicBool,
    /// `settings.json` beside the library.
    settings_path: PathBuf,
    /// Why `settings.json` could not be read when the catalog was opened, for the window.
    settings_problem: Option<String>,
    /// Write the queue to the source by itself (off unless the user turns it on).
    autosave: AtomicBool,
    /// When the queue last changed, so autosave waits until the user pauses.
    last_edit: Mutex<Instant>,
    /// What autosave last reported, sent to the window only when it changes.
    autosave_state: Mutex<AutosaveState>,
    /// Measuring photos in the background (stage 3): one run at a time, stopped when
    /// another source opens.
    analysing: AtomicBool,
    analysis_stop: AtomicBool,
    analysis: Mutex<AnalysisState>,
    /// Describing photos with a vision model (stage 5): one run at a time, stopped when
    /// asked or when another source opens.
    describing: AtomicBool,
    /// Shared with the run's provider, so a call under way ends on Stop.
    describe_stop: Arc<AtomicBool>,
    describe: Mutex<ai::DescribeState>,
    /// The local model looking at the photos keyworded by hand, to learn from them: one
    /// pass at a time, stopped when asked or when another source opens.
    learning: AtomicBool,
    learn_stop: AtomicBool,
    learn: Mutex<ai::LearnState>,
    /// The contact sheets of the run's latest calls, by call number, to look at on demand.
    describe_sheets: Mutex<std::collections::VecDeque<(usize, Vec<u8>)>>,
    /// Thumbnails made here for photos the source has none for, and the run that makes
    /// them all (one at a time, stopped when another source opens).
    thumbs: Thumbs,
    /// Large previews made for the viewer, Compare and the book, kept on disk.
    previews: c1index::previews::Previews,
    /// Turns to make one, waited for without holding a thread.
    making: Arc<turns::Turns>,
    filling: AtomicBool,
    fill_stop: AtomicBool,
    fill: Mutex<FillState>,
    /// Counting the photos without a thumbnail, apart from making them; `count_again`
    /// when asked while a count was under way.
    counting: AtomicBool,
    count_again: AtomicBool,
    /// Counting the photos without a preview of the source's own, on a thread of its own:
    /// Capture One's walk of 100,000 preview files must not hold up the thumbnail count.
    /// `previews_again` when asked while a count was under way.
    counting_previews: AtomicBool,
    previews_again: AtomicBool,
    /// Photos shown with no preview of the source's own (Capture One never built it);
    /// `None` until counted, or for a source that cannot tell.
    no_preview: Mutex<Option<usize>>,
    /// The source's latest list of photos without a preview (as keys), and when it was
    /// made: a Select just after the count uses it rather than walk the previews again.
    no_preview_listed: Mutex<Option<(Instant, Arc<HashSet<String>>)>>,
    /// Rows `/large/` last sent the original for (the source's preview missing or not
    /// readable), for the viewer's hint.
    from_original: Mutex<HashSet<u64>>,
    /// `events.log` beside the library: what happened in the background, and what failed.
    log: Log,
}

/// Photos without a thumbnail, and how far making theirs has got, for the footer.
#[derive(Clone, Debug, Default, Serialize)]
struct FillState {
    running: bool,
    done: usize,
    total: usize,
    made: usize,
    failed: usize,
    /// Photos that show no thumbnail now, once counted.
    missing: Option<usize>,
    /// Why the last run could not make some, most common first, with how many each.
    reasons: Vec<(String, usize)>,
}

impl FillState {
    /// Under way, as far as `p`.
    fn under_way(p: Progress) -> Self {
        FillState {
            running: true,
            done: p.done,
            total: p.total,
            made: p.made,
            failed: p.failed,
            missing: Some(p.total - p.made),
            reasons: Vec::new(),
        }
    }

    /// Done (or stopped) at `p`.
    fn finished(p: Progress, reasons: Vec<(String, usize)>) -> Self {
        FillState { running: false, reasons, ..FillState::under_way(p) }
    }

    /// `missing` photos counted without a thumbnail. A run under way counts for itself.
    /// The last run's failures stand while the photos left are no more than it failed
    /// on; with new photos to make (just imported), it is "Make them" again.
    fn counted(self, missing: usize) -> Self {
        if self.running {
            return self;
        }
        if self.failed == 0 || missing > self.failed {
            return FillState { missing: Some(missing), ..FillState::default() };
        }
        FillState { missing: Some(missing), failed: self.failed.min(missing), ..self }
    }

    /// One made for a tile that asked: one fewer missing. A run under way counts for
    /// itself.
    fn made_one(self) -> Self {
        if self.running {
            return self;
        }
        let missing = self.missing.map(|n| n.saturating_sub(1));
        FillState { missing, failed: self.failed.min(missing.unwrap_or(0)), ..self }
    }
}

/// Sets a flag back however the work it marks ends, a panic included.
struct Lowers<'a>(&'a AtomicBool);

impl Drop for Lowers<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// How far the background analysis has got, for the footer.
#[derive(Clone, Debug, Default, Serialize)]
struct AnalysisState {
    running: bool,
    done: usize,
    total: usize,
    failed: usize,
}

impl Session {
    fn touched(&self) {
        *self.last_edit.lock().unwrap() = Instant::now();
    }
}

/// The app's own settings, kept per catalog. The History tab is not one of them: it is
/// the library's own ([`Library::set_history`]), so `c1cat` follows it too.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    autosave: bool,
    /// Where the first builds with the History tab kept it: carried over into the library
    /// once, and not written again.
    #[serde(skip_serializing_if = "Option::is_none")]
    history: Option<bool>,
}

/// The settings in `path`, and what went wrong reading them. None there yet is the
/// defaults. One that does not parse is set aside as `settings.json.bad` rather than taken
/// for the user's choice: the defaults (autosave off) apply, and the window is told.
fn read_settings(path: &Path) -> (Settings, Option<String>) {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Settings::default(), None),
        Err(e) => return (Settings::default(), Some(format!("could not read {}: {e}", path.display()))),
    };
    match serde_json::from_slice(&bytes) {
        Ok(settings) => (settings, None),
        Err(e) => {
            let bad = path.with_extension("json.bad");
            let kept = match std::fs::rename(path, &bad) {
                Ok(()) => format!("set aside as {}", bad.display()),
                Err(e) => format!("could not set it aside: {e}"),
            };
            (Settings::default(), Some(format!("{} is unreadable ({e}); {kept}. Autosave is off.", path.display())))
        }
    }
}

/// Writes the settings whole or not at all: into a file beside it, then over it.
fn write_settings(path: &Path, settings: &Settings) -> std::io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings)?;
    let tmp = path.with_extension("json.tmp");
    {
        let mut file = std::fs::File::create(&tmp)?;
        std::io::Write::write_all(&mut file, &bytes)?;
        file.sync_all()?;
    }
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

impl Session {
    /// Writes the settings with autosave `autosave`.
    fn save_settings(&self, autosave: bool) -> Result<(), String> {
        write_settings(&self.settings_path, &Settings { autosave, history: None })
            .map_err(|e| format!("could not save {}: {e}", self.settings_path.display()))
    }
}

/// The source asked for and its session, or why there is none (nothing chosen yet, the
/// catalog is gone, the library is unreadable). Another source can be opened at any time.
struct Current {
    spec: Option<SourceSpec>,
    session: Result<Arc<Session>, String>,
}

struct App(RwLock<Current>);

/// What `Current::session` says while the first source is still being opened.
const STARTING: &str = "starting";
/// What `Current::session` says once its opening was stopped (Abort), and what opening
/// another source answers then.
const STOPPED: &str = "Opening was stopped";

/// How far opening a source has got, for the window's start-up dialog.
#[derive(Clone, Serialize)]
struct Startup {
    /// "opening", "repairing", "reading", "indexing" or "saving".
    step: &'static str,
    /// While opening or repairing: which part of the library.
    part: Option<&'static str>,
    /// While indexing: photos; while repairing: thousandths.
    done: u64,
    total: u64,
    /// While reading: how far the source has got by its own count (a folder scan).
    source: Option<SourceProgress>,
    /// What holds the photos ("catalog", "library"), once the source is open.
    noun: Option<String>,
}

impl Startup {
    fn at(step: &'static str) -> Self {
        Startup { step, part: None, done: 0, total: 0, source: None, noun: None }
    }
}

/// The start-up dialog's state: set from when a source starts opening until it is ready
/// to use (for a library with no photos yet, until its first fill is in). Syncs outside
/// that, such as the periodic look at Capture One, are not reported.
#[derive(Default)]
struct Boot {
    shown: Mutex<Option<Startup>>,
    active: AtomicBool,
    last_emit: Mutex<Option<Instant>>,
    /// The open source's noun, for the steps that follow.
    noun: Mutex<Option<String>>,
    /// The open under way, until its source is ready to use: Abort stops it. At most one is
    /// kept, for as long as the app runs if its thread dies.
    open: Mutex<Option<OpenControl>>,
    /// Opens whose threads are not done yet, stopped ones among them.
    runs: OpenRuns,
    /// Numbers the opens: one stopped, or overtaken by another, finds a newer number when
    /// it is done, and leaves the app and the dialog as they are.
    ticket: AtomicU64,
}

impl Boot {
    /// Shows the dialog for a new open of `spec`. One still under way is overtaken: it is
    /// stopped, as nothing it makes would be used.
    fn begin(&self, app: &AppHandle, spec: &SourceSpec) -> OpenRun {
        let ticket = self.ticket.fetch_add(1, Ordering::SeqCst) + 1;
        let handle = app.clone();
        let ctl = OpenControl::new(move |step| handle.state::<Boot>().open_step(&handle, ticket, step));
        if let Some(overtaken) = self.open.lock().unwrap().replace(ctl.clone()) {
            overtaken.stop();
        }
        self.active.store(true, Ordering::SeqCst);
        *self.noun.lock().unwrap() = None;
        self.set(app, Some(Startup::at("opening")), true);
        let (before, done) = self.runs.begin(spec);
        OpenRun { ticket, ctl, before, done }
    }

    /// Whether the open with `ticket` is still the one shown: not stopped, nor overtaken.
    fn current(&self, ticket: u64) -> bool {
        self.ticket.load(Ordering::SeqCst) == ticket
    }

    /// The open with `ticket` is done (ready to use, or failed): the dialog goes.
    fn finish(&self, app: &AppHandle, ticket: u64) {
        if !self.current(ticket) {
            return;
        }
        *self.open.lock().unwrap() = None;
        self.active.store(false, Ordering::SeqCst);
        self.set(app, None, true);
    }

    /// Stops the open under way, if there is one: its parts and its first read end
    /// without saving, and whatever it makes when done is let go. The dialog stays until
    /// the caller has said what is open instead ([`Boot::set`] to none).
    fn abort(&self) -> bool {
        let Some(ctl) = self.open.lock().unwrap().take() else { return false };
        ctl.stop();
        self.ticket.fetch_add(1, Ordering::SeqCst);
        self.active.store(false, Ordering::SeqCst);
        true
    }

    /// The library being opened reached `step`: shown with the part it is on.
    fn open_step(&self, app: &AppHandle, ticket: u64, step: OpenStep) {
        if !self.current(ticket) || !self.active.load(Ordering::SeqCst) {
            return;
        }
        let shown = match step {
            OpenStep::Part(part) => Startup { part: Some(part), ..Startup::at("opening") },
            OpenStep::Repairing { part, done } => {
                Startup { part: Some(part), done: (done * 1000.0) as u64, total: 1000, ..Startup::at("repairing") }
            }
        };
        self.set(app, Some(shown), false);
    }

    /// The sync reached `step`. Counts come often, so they reach the window a few times a second.
    fn sync_step(&self, app: &AppHandle, step: SyncStep) {
        if !self.active.load(Ordering::SeqCst) {
            return;
        }
        let (shown, counting) = match step {
            SyncStep::Reading => (Startup::at("reading"), false),
            SyncStep::Indexing { done, total } => {
                (Startup { done: done as u64, total: total as u64, ..Startup::at("indexing") }, true)
            }
            SyncStep::Saving => (Startup::at("saving"), false),
        };
        let noun = self.noun.lock().unwrap().clone();
        self.set(app, Some(Startup { noun, ..shown }), !counting);
    }

    /// The source is open: later steps name what it holds.
    fn named(&self, noun: String) {
        if self.active.load(Ordering::SeqCst) {
            *self.noun.lock().unwrap() = Some(noun);
        }
    }

    /// How far the source has got by its own count, shown while the step is reading. One
    /// stream: the footer gets the same once the dialog is gone.
    fn source_progress(&self, app: &AppHandle, progress: &Option<SourceProgress>) {
        if !self.active.load(Ordering::SeqCst) {
            return;
        }
        // Sent with `shown` held, as in `set`: what reaches the window keeps its order.
        let mut shown = self.shown.lock().unwrap();
        let Some(reading) = shown.as_mut().filter(|s| s.step == "reading") else { return };
        reading.source = progress.clone();
        self.emit(app, Some(reading.clone()), false);
    }

    /// A new step (or part) always reaches the window; counts within one a few times a second.
    fn set(&self, app: &AppHandle, shown: Option<Startup>, always: bool) {
        let mut current = self.shown.lock().unwrap();
        let new_step = current.as_ref().map(|s| (s.step, s.part)) != shown.as_ref().map(|s| (s.step, s.part));
        *current = shown.clone();
        self.emit(app, shown, always || new_step);
    }

    /// Sends `shown` to the window; counts only a few times a second, unless `always`.
    fn emit(&self, app: &AppHandle, shown: Option<Startup>, always: bool) {
        let mut last = self.last_emit.lock().unwrap();
        if always || last.is_none_or(|t| t.elapsed() >= Duration::from_millis(100)) {
            *last = Some(Instant::now());
            let _ = app.emit("startup-progress", shown);
        }
    }
}

/// The start-up dialog's state, for a window that asks after the events went by.
#[tauri::command]
async fn startup_progress(boot: State<'_, Boot>) -> Result<Option<Startup>, String> {
    Ok(boot.shown.lock().unwrap().clone())
}

impl App {
    fn session(&self) -> Result<Arc<Session>, String> {
        self.0.read().unwrap().session.clone()
    }
}

/// Opens a source through its provider, with the app's data about it (library,
/// settings, backups) in a folder of its own. `ctl` is told which part is opening, and
/// stops it.
fn open(spec: &SourceSpec, ctl: &OpenControl) -> anyhow::Result<Session> {
    let started = Instant::now();
    let provider = sources::provider(&spec.provider).map_err(anyhow::Error::msg)?;
    let dir = data_root().join(provider.data_key(&spec.location));
    let source = ctl.timed("source", || Ok(provider.open(&spec.location, &dir.join("work"))?))?;
    let library = Library::open_with(dir.join("library"), ctl)?;
    let settings_path = dir.join("settings.json");
    let (settings, settings_problem) = read_settings(&settings_path);
    // History turned off where the first builds kept it moves into the library, before
    // the first sync, so what that logs follows it; the file then drops it.
    let mut carried = None;
    if let Some(history) = settings.history {
        if !history && library.history_on() {
            library.set_history(false)?;
        }
        carried = Some(write_settings(&settings_path, &Settings { history: None, ..settings }));
    }
    let session = Session {
        spec: spec.clone(),
        source,
        library,
        syncing: Mutex::new(()),
        last_refresh: Mutex::new(Instant::now()),
        sync_error: Mutex::new(None),
        synced: AtomicBool::new(false),
        settings_path,
        settings_problem,
        autosave: AtomicBool::new(settings.autosave),
        last_edit: Mutex::new(Instant::now()),
        autosave_state: Mutex::new(AutosaveState::Off),
        analysing: AtomicBool::new(false),
        analysis_stop: AtomicBool::new(false),
        analysis: Mutex::new(AnalysisState::default()),
        describing: AtomicBool::new(false),
        describe_stop: Arc::default(),
        describe: Mutex::new(ai::DescribeState::default()),
        learning: AtomicBool::new(false),
        learn_stop: AtomicBool::new(false),
        learn: Mutex::new(ai::LearnState::default()),
        describe_sheets: Mutex::default(),
        thumbs: Thumbs::new(dir.join("thumbs")),
        previews: c1index::previews::Previews::new(dir.join("previews")),
        making: turns::Turns::new(c1index::previews::MAKERS),
        filling: AtomicBool::new(false),
        fill_stop: AtomicBool::new(false),
        fill: Mutex::new(FillState::default()),
        counting: AtomicBool::new(false),
        count_again: AtomicBool::new(false),
        counting_previews: AtomicBool::new(false),
        previews_again: AtomicBool::new(false),
        no_preview: Mutex::new(None),
        no_preview_listed: Mutex::new(None),
        from_original: Mutex::default(),
        log: Log::new(dir.join("events.log")),
    };
    // What the slow parts took: a slow start says where its time went.
    let report = ctl.report();
    let details = if report.is_empty() { Vec::new() } else { vec![report] };
    session.log.event(
        &format!(
            "Opened {} in {:.1} s (C1 Studio {})",
            spec.location,
            started.elapsed().as_secs_f64(),
            APP_VERSION.version
        ),
        &details,
    );
    if let Some(problem) = &session.settings_problem {
        session.log.event(&format!("Settings: {problem}"), &[]);
    }
    if let Some(Err(e)) = carried {
        session
            .log
            .event(&format!("Settings: History moved into the library, but settings.json still has it: {e}"), &[]);
    }
    Ok(session)
}

/// Whether `s` is still the session open. Work left over from one closed since (its
/// run stops after the photo it is on) tells the window nothing, nor starts more.
fn is_current(app: &AppHandle, s: &Arc<Session>) -> bool {
    app.state::<App>().session().is_ok_and(|now| Arc::ptr_eq(&now, s))
}

/// Changes the footer's thumbnail state, and tells the window.
fn report_fill(app: &AppHandle, s: &Arc<Session>, change: impl FnOnce(FillState) -> FillState) {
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
fn count_missing(app: &AppHandle) {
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
fn in_turn(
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
fn count_no_preview(app: &AppHandle) {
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
const NO_PREVIEW_KEPT: Duration = Duration::from_secs(30);

/// Of the photos `filter` selects, in row order, those with no preview of the source's
/// own: one listing from the source (a few seconds for a whole catalog), or the last one
/// when it is younger than `reuse`.
fn rows_without_preview_in(s: &Session, filter: &Filter, reuse: Duration) -> anyhow::Result<Vec<u64>> {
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
async fn no_preview_count(app: State<'_, App>) -> Result<Option<usize>, String> {
    Ok(*app.session()?.no_preview.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Of the photos `filter` selects, those with no preview of the source's own (Capture
/// One never built it), in row order. Uses the count's listing while it is seconds old,
/// else asks the source afresh: previews built since are left out.
#[tauri::command]
async fn rows_without_preview(app: State<'_, App>, filter: Filter) -> Result<Vec<u64>, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || rows_without_preview_in(&s, &filter, NO_PREVIEW_KEPT))
        .await
        .map_err(text)?
        .map_err(text_of)
}

/// What `/large/<row>` last sent for the photo: `"original"` when it stood in for a
/// preview the source lacks or could not read, else `"preview"`. Asked once the image
/// has loaded, so it needs no look at the source.
#[tauri::command]
async fn preview_kind(app: State<'_, App>, row: u64) -> Result<&'static str, String> {
    let from_original = app.session()?.from_original.lock().unwrap_or_else(|e| e.into_inner()).contains(&row);
    Ok(if from_original { "original" } else { "preview" })
}

/// Makes a thumbnail for every photo without one, from its preview or else its original,
/// then measures the new ones. Photos that failed before are tried again.
#[tauri::command]
async fn fill_thumbnails(app: AppHandle) -> Result<(), String> {
    start_fill(&app)
}

/// Starts [`fill_thumbnails`]' run in the background, unless one is under way.
fn start_fill(app: &AppHandle) -> Result<(), String> {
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

fn run_fill(app: &AppHandle, s: &Arc<Session>) {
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
fn log_fill(s: &Session, done: &Progress, failures: &[Failure]) -> Vec<(String, usize)> {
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

/// Opens the events log in the system's text viewer.
#[tauri::command]
async fn open_log(app: State<'_, App>) -> Result<(), String> {
    let s = app.session()?;
    s.log.open().map_err(|e| format!("Could not open {}: {e}", s.log.path().display()))
}

#[tauri::command]
async fn thumbs_state(app: State<'_, App>) -> Result<FillState, String> {
    Ok(app.session()?.fill.lock().unwrap().clone())
}

/// Measures the photos not measured yet, in the background, unless that is under way.
/// Uses half the cores, so the window stays quick.
fn start_analysis(app: &AppHandle) {
    let Ok(s) = app.state::<App>().session() else { return };
    if s.analysing.swap(true, Ordering::SeqCst) {
        return;
    }
    let handle = app.clone();
    std::thread::spawn(move || {
        let _done = Lowers(&s.analysing);
        let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1));
        let report = |state: AnalysisState| {
            *s.analysis.lock().unwrap() = state.clone();
            if is_current(&handle, &s) {
                let _ = handle.emit("analysis", state);
            }
        };
        let result = c1index::analyse::run(&s.library, s.source.as_ref(), &s.thumbs, threads, &s.analysis_stop, |p| {
            report(AnalysisState { running: true, done: p.done, total: p.total, failed: p.failed });
        });
        let last = s.analysis.lock().unwrap().clone();
        report(AnalysisState { running: false, ..last });
        match &result {
            Ok(done) if done.unframed > 0 => {
                let n = done.unframed;
                s.log.event(&format!("Measuring photos: the framing of {n} photo(s) was not kept"), &[]);
            }
            Ok(_) => {}
            Err(e) => s.log.event(&format!("Measuring photos failed: {e:#}"), &[]),
        }
        if is_current(&handle, &s) {
            if let Err(e) = result {
                let _ = handle.emit("sync-failed", format!("analysis: {e:#}"));
            }
            let _ = handle.emit("analysis-done", ());
        }
    });
}

/// What the analysis found for a photo: its measures, classes, and the duplicate group
/// and series it is in, with their sizes.
#[derive(Serialize)]
struct LookView {
    analysis: c1analysis::Analysis,
    /// The lines the classes below were drawn with, for saying why.
    lines: c1analysis::ClassSettings,
    shape: &'static str,
    hues: Vec<&'static str>,
    light: Vec<&'static str>,
    focus: &'static str,
    duplicates: Option<(String, usize)>,
    series: Option<(String, usize)>,
}

#[tauri::command]
async fn look(app: State<'_, App>, row: u64) -> Result<Option<LookView>, String> {
    let s = app.session()?;
    let Some(look) = s.library.look(row) else { return Ok(None) };
    let size = |group: Option<String>| -> Result<Option<(String, usize)>, String> {
        let Some(group) = group else { return Ok(None) };
        let filter = Filter { group: Some(group.clone()), ..Filter::default() };
        let options = QueryOptions { limit: Some(0), ..QueryOptions::default() };
        Ok(Some((group, s.library.query(&filter, &options).map_err(text)?.total)))
    };
    let a = &look.analysis;
    let classes = s.library.class_settings();
    Ok(Some(LookView {
        shape: a.shape(&classes),
        hues: a.hues(&classes),
        light: a.light(&classes),
        focus: a.focus(&classes),
        duplicates: size(look.duplicates.clone())?,
        series: size(look.series.clone())?,
        lines: classes.clone(),
        analysis: look.analysis,
    }))
}

/// Where this library draws the lines between analysis classes.
#[tauri::command]
async fn class_settings(app: State<'_, App>) -> Result<c1analysis::ClassSettings, String> {
    Ok(app.session()?.library.class_settings())
}

/// The lines the app draws until the user moves them.
#[tauri::command]
fn default_class_settings() -> c1analysis::ClassSettings {
    c1analysis::ClassSettings::default()
}

/// Classes the measured photos again by these settings; returns what was kept.
#[tauri::command]
async fn set_class_settings(
    app: State<'_, App>,
    settings: c1analysis::ClassSettings,
) -> Result<c1analysis::ClassSettings, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.set_class_settings(&settings))
        .await
        .map_err(text)?
        .map_err(|e| format!("{e:#}"))
}

/// How many photos these settings would put in each class, without applying them.
#[tauri::command]
async fn preview_classes(
    app: State<'_, App>,
    settings: c1analysis::ClassSettings,
) -> Result<c1index::ClassPreview, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.preview_classes(&settings))
        .await
        .map_err(text)?
        .map_err(|e| format!("{e:#}"))
}

/// The system dialog for a GPX track; None if cancelled.
#[tauri::command]
async fn pick_gpx(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_title("GPX track").add_filter("GPX track", &["gpx"]).blocking_pick_file();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

#[derive(Deserialize)]
struct GpxSettings {
    path: String,
    /// The camera clock's distance east of UTC, in minutes: Capture One keeps the time on
    /// the camera's clock.
    offset_minutes: i64,
    /// Fixes further apart than this are a break in the recording.
    max_gap_minutes: i64,
    /// Also move photos that already have a position.
    overwrite: bool,
}

#[derive(Serialize)]
struct GpxPlan {
    fixes: usize,
    /// The track's first and last fix, UTC milliseconds.
    from: i64,
    to: i64,
    /// Photos in view taken during the track.
    candidates: usize,
    /// Of them, the ones the track places.
    matched: usize,
    /// A few of them, to show: row, latitude, longitude.
    sample: Vec<(u64, f64, f64)>,
}

/// How many photos were considered, the track, and the photos it places with where.
type GpxMatches = (usize, Vec<c1index::gpx::Fix>, Vec<(u64, Photo, (f64, f64))>);

/// The photos `filter` selects that the track places: row, the photo's position then (for
/// undo), and the new one.
fn gpx_matches(s: &Session, filter: &Filter, set: &GpxSettings) -> Result<GpxMatches, String> {
    let file = std::fs::read_to_string(&set.path).map_err(|e| format!("{}: {e}", set.path))?;
    let fixes = c1index::gpx::parse(&file).map_err(text_of)?;
    let offset = set.offset_minutes * 60_000;
    let (first, last) = (fixes[0].at + offset, fixes[fixes.len() - 1].at + offset);
    let window = c1index::TimeRange {
        from: Some(filter.captured.and_then(|c| c.from).map_or(first, |f| f.max(first))),
        to: Some(filter.captured.and_then(|c| c.to).map_or(last, |t| t.min(last))),
    };
    let narrowed = Filter {
        captured: Some(window),
        gps: if set.overwrite { filter.gps } else { Some(false) },
        within: if set.overwrite { filter.within } else { None },
        ..filter.clone()
    };
    let rows = s.library.query(&narrowed, &QueryOptions::default()).map_err(text)?.rows;
    let mut found = Vec::new();
    for row in &rows {
        let Some(photo) = s.library.photo(*row).map_err(text)? else { continue };
        let Some(taken) = photo.captured_at else { continue };
        if let Some(at) = c1index::gpx::locate(&fixes, taken - offset, set.max_gap_minutes * 60_000) {
            found.push((*row, photo, at));
        }
    }
    Ok((rows.len(), fixes, found))
}

fn text_of(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// What importing the track would do to the photos `filter` selects.
#[tauri::command]
async fn gpx_plan(app: State<'_, App>, filter: Filter, settings: GpxSettings) -> Result<GpxPlan, String> {
    let s = app.session()?;
    let (candidates, fixes, found) = gpx_matches(&s, &filter, &settings)?;
    Ok(GpxPlan {
        fixes: fixes.len(),
        from: fixes[0].at,
        to: fixes[fixes.len() - 1].at,
        candidates,
        matched: found.len(),
        sample: found.iter().take(5).map(|(row, _, (lat, lon))| (*row, *lat, *lon)).collect(),
    })
}

/// Gives the photos the track places their positions, as one edit. Returns the ops that undo it.
#[tauri::command]
async fn gpx_apply(app: State<'_, App>, filter: Filter, settings: GpxSettings) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let (_, _, found) = gpx_matches(&s, &filter, &settings)?;
    let changes: Vec<(u64, Op)> = found
        .into_iter()
        .map(|(row, photo, (lat, lon))| {
            let value = GeoPoint { lat, lon, alt: None, origin: GeoOrigin::Gpx };
            (row, Op::SetGeo { base: photo.geo, value: Some(value) })
        })
        .collect();
    s.touched();
    s.library.edit_as(&changes, Origin::Gpx).map_err(text_of)
}

/// A page of the duplicate groups (or series) among the photos `filter` selects, biggest
/// first, with how many there are in all.
#[tauri::command]
async fn groups(
    app: State<'_, App>,
    filter: Filter,
    series: bool,
    sort: Option<c1index::GroupSort>,
    reverse: Option<bool>,
    offset: usize,
    limit: usize,
) -> Result<c1index::GroupPage, String> {
    let (sort, reverse) = (sort.unwrap_or_default(), reverse.unwrap_or(false));
    app.session()?.library.groups_sorted(&filter, series, sort, reverse, offset, limit).map_err(text)
}

#[tauri::command]
async fn analysis_state(app: State<'_, App>) -> Result<AnalysisState, String> {
    Ok(app.session()?.analysis.lock().unwrap().clone())
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[derive(Serialize)]
struct Status {
    catalog: String,
    source: String,
    /// How the UI names the source in its text.
    wording: Wording,
    photos: u64,
    writes: WriteStatus,
    sync_error: Option<String>,
    /// What made the source and how far the app is checked against it.
    compatibility: Compatibility,
    /// The provider's id: `capture-one`, `folders`.
    provider: String,
    /// The source can be asked to look at its files again ([`rescan`]).
    can_rescan: bool,
    /// The source can list the photos without a preview of its own ([`rows_without_preview`]).
    can_list_missing_previews: bool,
    /// Places of the source that could not be reached at its last read (a folder source's roots).
    offline_roots: Vec<String>,
    /// How far a scan has got, while one runs.
    progress: Option<SourceProgress>,
    /// What emptying the trash does at the source.
    removes: Removal,
    /// A position belongs to the image, so moving one variant moves the others (Capture One).
    geo_per_asset: bool,
    /// An album's photos can be put in order by hand (a project exported as an album).
    ordered_albums: bool,
    /// Photos in the app's trash.
    binned: usize,
}

#[tauri::command]
async fn status(app: State<'_, App>) -> Result<Status, String> {
    let s = app.session()?;
    Ok(Status {
        catalog: s.spec.location.clone(),
        source: s.source.info().name,
        wording: s.source.wording(),
        photos: s.library.len(),
        writes: s.source.write_status(),
        sync_error: s.sync_error.lock().unwrap().clone(),
        compatibility: s.source.info().compatibility,
        provider: s.spec.provider.clone(),
        can_rescan: s.source.capabilities().rescan,
        can_list_missing_previews: s.source.capabilities().lists_missing_previews,
        offline_roots: s.source.offline_places(),
        progress: s.source.progress(),
        removes: s.source.capabilities().removes,
        geo_per_asset: s.source.capabilities().geo_per_asset,
        ordered_albums: s.source.capabilities().ordered_albums,
        binned: s.library.bin_count(),
    })
}

#[tauri::command]
async fn query(app: State<'_, App>, filter: Filter, options: QueryOptions) -> Result<QueryResult, String> {
    app.session()?.library.query(&filter, &options).map_err(|e| format!("{e:#}"))
}

/// Where `row` is among the photos `filter` selects, in `options`' order; None when it is
/// not one of them.
#[tauri::command]
async fn position(
    app: State<'_, App>,
    filter: Filter,
    options: QueryOptions,
    row: u64,
) -> Result<Option<usize>, String> {
    app.session()?.library.position(&filter, &options, row).map_err(|e| format!("{e:#}"))
}

/// Where each of `rows` is among the photos `filter` selects: (row, position) for those it
/// selects.
#[tauri::command]
async fn positions(
    app: State<'_, App>,
    filter: Filter,
    options: QueryOptions,
    rows: Vec<u64>,
) -> Result<Vec<(u64, usize)>, String> {
    app.session()?.library.positions(&filter, &options, &rows).map_err(|e| format!("{e:#}"))
}

/// The map's markers for the photos `filter` selects, clustered for what the map shows.
#[tauri::command]
async fn map(app: State<'_, App>, filter: Filter, view: c1index::MapView) -> Result<c1index::MapResult, String> {
    app.session()?.library.map(&filter, &view).map_err(|e| format!("{e:#}"))
}

/// Where photos are (their own positions, or their places'), for the map to show them all.
#[tauri::command]
async fn area(app: State<'_, App>, rows: Vec<u64>) -> Result<c1index::Area, String> {
    app.session()?.library.area(&rows).map_err(|e| format!("{e:#}"))
}

/// Where a place is by the offline gazetteer, at the finest level it knows it: where the
/// map goes for an AI guess that names a place but gives no position.
#[tauri::command]
async fn place_point(place: Place) -> Option<c1geo::Approx> {
    c1geo::gazetteer().locate(&place)
}

/// The places `filter`'s photos name that the gazetteer does not know at that level and
/// that were not looked up online yet.
#[tauri::command]
async fn unresolved_places(app: State<'_, App>, filter: Filter) -> Result<Vec<c1index::Unresolved>, String> {
    app.session()?.library.unresolved_places(&filter).map_err(|e| format!("{e:#}"))
}

/// What online lookups found for places (or that they found nothing).
#[tauri::command]
async fn set_place_points(app: State<'_, App>, items: Vec<c1index::PlaceLookup>) -> Result<(), String> {
    app.session()?.library.set_place_points(&items).map_err(|e| format!("{e:#}"))
}

/// Gives the photos at each place (of those `filter` selects, with no position) the
/// place's position. Returns the ops that undo it.
#[tauri::command]
async fn promote_places(app: State<'_, App>, filter: Filter, paths: Vec<String>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.promote(&filter, &paths).map_err(|e| format!("{e:#}"))
}

/// Gives the photos among `rows` with no position their place's position.
#[tauri::command]
async fn promote_rows(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.promote_rows(&rows).map_err(|e| format!("{e:#}"))
}

/// For the photos among `rows` with a position, the place fields it would fill.
#[tauri::command]
async fn fill_plan(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<c1index::FillGroup>, String> {
    app.session()?.library.fill_plan(&rows).map_err(|e| format!("{e:#}"))
}

/// Fills the empty place fields of the photos among `rows` from their positions.
#[tauri::command]
async fn fill_places(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.fill_places(&rows).map_err(|e| format!("{e:#}"))
}

/// What placing `filter`'s photos from the photos taken just before and after would do.
#[tauri::command]
async fn neighbour_plan(
    app: State<'_, App>,
    filter: Filter,
    settings: c1index::NeighbourSettings,
) -> Result<c1index::NeighbourPlan, String> {
    app.session()?.library.neighbour_plan(&filter, &settings).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn neighbour_apply(
    app: State<'_, App>,
    filter: Filter,
    settings: c1index::NeighbourSettings,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.neighbour_apply(&filter, &settings).map_err(|e| format!("{e:#}"))
}

/// Smart album id → how many photos it holds under `filter` (its album pick aside).
#[tauri::command]
async fn smart_counts(app: State<'_, App>, filter: Filter) -> Result<Vec<(String, u64)>, String> {
    app.session()?.library.smart_counts(&filter).map_err(|e| format!("{e:#}"))
}

/// The trips, each counted under `filter` (its own trip aside), and the trip settings.
#[tauri::command]
async fn trips(app: State<'_, App>, filter: Filter) -> Result<c1index::TripList, String> {
    app.session()?.library.trips(&filter).map_err(|e| format!("{e:#}"))
}

/// Photos per day under `filter`: (local midnight in ms, count), in date order.
#[tauri::command]
async fn timeline(app: State<'_, App>, filter: Filter) -> Result<Vec<(i64, usize)>, String> {
    app.session()?.library.timeline(&filter).map_err(|e| format!("{e:#}"))
}

/// The span of the shoot the photo at `row` is part of: no two photos more than `gap_ms` apart.
#[tauri::command]
async fn session_around(app: State<'_, App>, row: u64, gap_ms: i64) -> Result<Option<c1index::TimeRange>, String> {
    app.session()?.library.session_around(row, gap_ms).map_err(|e| format!("{e:#}"))
}

/// The photos `filter` selects that have a position, in the order they were taken.
#[tauri::command]
async fn route(app: State<'_, App>, filter: Filter) -> Result<Vec<c1index::RoutePoint>, String> {
    app.session()?.library.route(&filter).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn set_trip_settings(app: State<'_, App>, settings: c1index::trips::TripSettings) -> Result<(), String> {
    app.session()?.library.set_trip_settings(&settings).map_err(|e| format!("{e:#}"))
}

/// Renames, keeps, merges, splits, dismisses or makes a trip; returns the trip to select.
#[tauri::command]
async fn edit_trips(app: State<'_, App>, edit: c1index::trips::TripEdit) -> Result<Option<u64>, String> {
    app.session()?.library.edit_trips(edit).map_err(|e| format!("{e:#}"))
}

/// A photo as the details panel shows it: what its source holds, and whether it is hidden
/// or in the trash here.
#[derive(Serialize)]
struct PhotoView {
    #[serde(flatten)]
    photo: Photo,
    hidden: bool,
    binned: bool,
    /// The lens as the sidebar lists it (`c1model::lens`); `exif.lens` is what the file says.
    lens_name: Option<String>,
}

#[tauri::command]
async fn photo(app: State<'_, App>, row: u64) -> Result<Option<PhotoView>, String> {
    let s = app.session()?;
    let photo = s.library.photo(row).map_err(text)?;
    Ok(photo.map(|photo| {
        let e = &photo.exif;
        let lens_name =
            c1model::lens::lens_name(e.camera_make.as_deref(), e.camera_model.as_deref(), e.lens.as_deref());
        PhotoView { hidden: s.library.is_hidden(row), binned: s.library.is_binned(row), lens_name, photo }
    }))
}

/// Hides photos from every view (`hidden`), or shows them again; returns the rows whose
/// mark changed, for undo. A mark of C1 Studio's own: nothing is written to the source.
#[tauri::command]
async fn set_hidden(app: State<'_, App>, rows: Vec<u64>, hidden: bool) -> Result<Vec<u64>, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.set_hidden(&rows, hidden))
        .await
        .map_err(text)?
        .map_err(|e| format!("{e:#}"))
}

/// Grades photos in an album (1–5), or takes the grade away (`null`), each photo its own:
/// C1 Studio's own, never written to the source. Returns each photo whose grade changed
/// with the grade it had, which passed back here undoes it.
#[tauri::command]
async fn set_album_grades(
    app: State<'_, App>,
    album: String,
    grades: Vec<(u64, Option<u8>)>,
) -> Result<Vec<(u64, Option<u8>)>, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.set_album_grades(&album, &grades))
        .await
        .map_err(text)?
        .map_err(|e| format!("{e:#}"))
}

/// How many of the photos `filter` selects are not graded in `album`, and how many have
/// each grade there: `[none, 1, 2, 3, 4, 5]`, for the Grade row's counts.
#[tauri::command]
async fn album_grade_counts(app: State<'_, App>, filter: Filter, album: String) -> Result<[u64; 6], String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.album_grade_counts(&filter, &album))
        .await
        .map_err(text)?
        .map_err(|e| format!("{e:#}"))
}

/// These photos' grades in `album`, in order (`null`: not graded there).
#[tauri::command]
async fn album_grades(app: State<'_, App>, album: String, rows: Vec<u64>) -> Result<Vec<Option<u8>>, String> {
    Ok(app.session()?.library.album_grades(&album, &rows))
}

/// Of these photos, the ones that are hidden: what `h` and the Hide button go by.
#[tauri::command]
async fn hidden_of(app: State<'_, App>, rows: Vec<u64>) -> Result<Vec<u64>, String> {
    Ok(app.session()?.library.hidden_of(&rows))
}

/// Of the photos `filter` selects, those that are hidden: for marking their tiles.
#[tauri::command]
async fn hidden_rows(app: State<'_, App>, filter: Filter) -> Result<Vec<u64>, String> {
    app.session()?.library.hidden_rows(&filter).map_err(text)
}

/// Moves photos to the app's trash (`binned`), or restores them; returns the rows whose
/// mark changed, for undo. Nothing reaches the source until the trash is emptied. A source
/// that deletes whole assets (Capture One) takes their other variants along.
#[tauri::command]
async fn set_binned(app: State<'_, App>, rows: Vec<u64>, binned: bool) -> Result<Vec<u64>, String> {
    let s = app.session()?;
    let whole_assets = s.source.capabilities().removes == Removal::MarksTrashed;
    tauri::async_runtime::spawn_blocking(move || {
        let changed = s.library.set_binned(&rows, binned, whole_assets)?;
        // A photo in the trash stands for no group: another one of its group shows when
        // stacked, not none of them.
        s.library.restack(&changed)?;
        Ok(changed)
    })
    .await
    .map_err(text)?
    .map_err(|e: anyhow::Error| format!("{e:#}"))
}

/// What emptying the trash did.
#[derive(Default, Serialize)]
struct EmptyReport {
    removed: usize,
    /// Photos left in the trash, by name, with why.
    failed: Vec<(String, String)>,
    backup: Option<String>,
    warnings: Vec<String>,
}

/// Deletes the photos in the trash for good (only those at `rows`, if given): the source
/// deletes their files, or marks them deleted (refused while Capture One runs). Not undone.
#[tauri::command]
async fn empty_bin(app: AppHandle, rows: Option<Vec<u64>>) -> Result<EmptyReport, String> {
    app.state::<App>().session()?.touched();
    tauri::async_runtime::spawn_blocking(move || empty_trash(&app, rows)).await.map_err(text)?
}

fn empty_trash(app: &AppHandle, rows: Option<Vec<u64>>) -> Result<EmptyReport, String> {
    let s = app.state::<App>().session()?;
    // Held until the source is read back, so no refresh comes in between.
    let _one = s.syncing.lock().unwrap_or_else(|e| e.into_inner());
    let mut going = s.library.bin_photos().map_err(|e| format!("{e:#}"))?;
    if let Some(rows) = &rows {
        going.retain(|(row, _)| rows.contains(row));
    }
    if going.is_empty() {
        return Ok(EmptyReport::default());
    }
    let ids: Vec<PhotoId> = going.iter().map(|(_, id)| id.clone()).collect();
    let name = s.source.info().name;
    let report = s.source.remove(&ids).map_err(|e| {
        s.log.event(&format!("Deleting {} photo(s) in {name} failed: {e:#}", ids.len()), &[]);
        text(e)
    })?;
    s.log.event(
        &format!("Deleted {} photo(s) for good in {name}", report.removed.len()),
        &report.backup.iter().map(|b| format!("backup first: {b}")).chain(report.warnings.clone()).collect::<Vec<_>>(),
    );
    s.library.emptied(&report.removed).map_err(|e| format!("{e:#}"))?;
    let named = |id: &PhotoId| {
        let row = going.iter().find(|(_, i)| i == id).map(|(row, _)| *row);
        row.and_then(|row| s.library.photo(row).ok().flatten()).map_or_else(|| id.to_string(), |p| p.file.name)
    };
    let failed = report.failed.iter().map(|(id, why)| (named(id), why.clone())).collect();
    sync_held(app, &s, true, Origin::Source)?;
    Ok(EmptyReport { removed: report.removed.len(), failed, backup: report.backup, warnings: report.warnings })
}

#[tauri::command]
async fn collections(app: State<'_, App>) -> Result<Vec<Collection>, String> {
    app.session()?.library.collections().map_err(text)
}

#[tauri::command]
async fn sync(app: AppHandle) -> Result<SyncReport, String> {
    tauri::async_runtime::spawn_blocking(move || run_sync(&app)).await.map_err(text)?
}

/// Pulls the source's changes in, and tells the window when anything moved.
fn run_sync(app: &AppHandle) -> Result<SyncReport, String> {
    let s = app.state::<App>().session()?;
    let _one = s.syncing.lock().unwrap_or_else(|e| e.into_inner());
    sync_held(app, &s, true, Origin::Source)
}

/// [`run_sync`] for a caller holding `s.syncing`, with what changed logged as coming from
/// `origin`. With `recheck` false, thumbnails and analysis are looked at again only when
/// the catalog changed.
fn sync_held(app: &AppHandle, s: &Session, recheck: bool, origin: Origin) -> Result<SyncReport, String> {
    let boot = app.state::<Boot>();
    boot.named(s.source.wording().noun);
    let done = Finish::default();
    let report = std::thread::scope(|scope| {
        // Only a source that counts its own work is asked how far it got.
        if s.source.capabilities().progress {
            scope.spawn(|| report_progress(app, s, &done));
        }
        // Ends the poller also if the sync panics, or the scope would wait for it for ever.
        let _ends = FinishOnDrop(&done);
        s.library
            .sync_with(s.source.as_ref(), origin, &mut |step| boot.sync_step(app, step))
            .map_err(|e| format!("{e:#}"))
    });
    // Stopped (Abort, or the library closing): nothing went wrong with the source.
    if report.is_err() && s.library.stopped() {
        s.log.event("Reading the source was stopped", &[]);
        return report;
    }
    let failed = report.as_ref().err().cloned();
    if let Some(e) = &failed
        && s.sync_error.lock().unwrap().as_ref() != Some(e)
    {
        s.log.event(&format!("Reading the source failed: {e}"), &[]);
    }
    *s.sync_error.lock().unwrap() = failed;
    let report = report?;
    let changed = report.changed();
    // A source that makes its own images has none yet for what it just found; the first
    // read of a session also looks for those left from before.
    let first = !s.synced.swap(true, Ordering::SeqCst);
    let fill = (changed || first) && s.source.capabilities().makes_images;
    if changed {
        s.log.event(
            &format!(
                "Read the source{}: {} added, {} updated, {} deleted",
                if report.full { " in full" } else { "" },
                report.added,
                report.updated,
                report.deleted
            ),
            &[],
        );
        let _ = app.emit("library-changed", &report);
    }
    if !recheck && !changed {
        if fill {
            let _ = start_fill(app);
        }
        return Ok(report);
    }
    // Previews may have been rendered, or crops changed: made thumbnails are checked
    // against their sources again, and photos that failed may succeed now.
    s.thumbs.forget();
    start_analysis(app);
    count_missing(app);
    count_no_preview(app);
    if fill {
        let _ = start_fill(app);
    }
    Ok(report)
}

/// How often the source is looked at while the app runs, besides when the app's window
/// comes back to the front: an unchanged Capture One catalog costs a file stat.
const REFRESH_EVERY: Duration = Duration::from_secs(300);
/// Focus can come and go quickly (dialogs): no more than one look this often.
const REFRESH_AT_MOST: Duration = Duration::from_secs(10);

/// Reads the source when it changed, so its changes are seen (and logged) near when
/// they were made. Skipped while another read or a write is under way.
fn refresh(app: &AppHandle) {
    let Ok(s) = app.state::<App>().session() else { return };
    {
        let mut last = s.last_refresh.lock().unwrap();
        if last.elapsed() < REFRESH_AT_MOST {
            return;
        }
        *last = Instant::now();
    }
    let _one = match s.syncing.try_lock() {
        Ok(one) => one,
        Err(TryLockError::WouldBlock) => return,
        Err(TryLockError::Poisoned(e)) => e.into_inner(),
    };
    if let Err(e) = sync_held(app, &s, false, Origin::Source) {
        let _ = app.emit("sync-failed", e);
    }
}

fn refresh_loop(app: AppHandle) {
    loop {
        std::thread::sleep(REFRESH_EVERY);
        refresh(&app);
    }
}

/// One photo's entries in the change log, newest first, with what the albums they name
/// were called when last seen (for albums since deleted, or made here and since written).
#[derive(Serialize)]
struct PhotoHistory {
    events: Vec<c1index::EventView>,
    albums: BTreeMap<String, String>,
    /// When History was off: entries from then kept nothing of what they replaced, and a
    /// keyword tree change or album delete from then is not in a photo's history.
    history_off: Vec<c1index::HistoryOff>,
}

#[tauri::command]
async fn photo_history(app: State<'_, App>, row: u64) -> Result<PhotoHistory, String> {
    let s = app.session()?;
    let Some(id) = s.library.photo_id(row) else {
        return Ok(PhotoHistory { events: Vec::new(), albums: BTreeMap::new(), history_off: Vec::new() });
    };
    let events = s.library.photo_events(&id).map_err(text)?;
    let albums = s.library.album_names(&events).map_err(text)?.into_iter().map(|(id, name)| (id.0, name)).collect();
    let history_off = s.library.history_off().map_err(text)?;
    Ok(PhotoHistory { events: events.iter().map(c1index::EventView::of).collect(), albums, history_off })
}

/// The newest `limit` entries of the change log.
#[tauri::command]
async fn change_log(app: State<'_, App>, limit: usize) -> Result<Vec<c1index::EventView>, String> {
    let events = app.session()?.library.events(limit).map_err(text)?;
    Ok(events.iter().map(c1index::EventView::of).collect())
}

/// A page of the change log, newest first, in groups of one batch each.
#[tauri::command]
async fn change_log_page(app: State<'_, App>, query: c1index::LogQuery) -> Result<c1index::LogPage, String> {
    app.session()?.library.log_page(&query).map_err(text)
}

/// What changed between two times (inclusive, in ms; `to` of null is now).
#[tauri::command]
async fn history_compare(app: State<'_, App>, from: i64, to: Option<i64>) -> Result<c1index::Compare, String> {
    app.session()?.library.compare(from, to).map_err(text)
}

/// Photos per import day under `filter`: (local midnight in ms, count), in date order.
#[tauri::command]
async fn growth(app: State<'_, App>, filter: Filter) -> Result<Vec<(i64, usize)>, String> {
    app.session()?.library.growth(&filter).map_err(text)
}

/// Entries logged per day, and when the log starts.
#[tauri::command]
async fn log_days(app: State<'_, App>) -> Result<c1index::LogDays, String> {
    app.session()?.library.log_days().map_err(text)
}

/// An edit from the UI, applied to every photo it names.
#[derive(Deserialize)]
enum Edit {
    Rating(Option<u8>),
    Color(Option<ColorLabel>),
    /// Keyword paths, levels joined by `|`.
    AddKeywords(Vec<String>),
    RemoveKeywords(Vec<String>),
    /// Location fields by name (`city`, `state`, `country`, `country_code`, `location`);
    /// empty clears one. Fields not named keep each photo's own value.
    Place(BTreeMap<String, String>),
    /// IPTC text fields by name (`description`, `headline`, `title`, `creator`,
    /// `copyright`, `job_id`, `instructions`, `source`); empty clears one.
    Iptc(BTreeMap<String, String>),
    /// Latitude and longitude in degrees; `None` clears.
    Geo(Option<[f64; 2]>),
    /// Into an album, or out of it, by collection id.
    AddToAlbum(String),
    RemoveFromAlbum(String),
}

fn place_slot<'a>(place: &'a mut Place, name: &str) -> Option<&'a mut Option<String>> {
    Some(match name {
        "city" => &mut place.city,
        "state" => &mut place.state,
        "country" => &mut place.country,
        "country_code" => &mut place.country_code,
        "location" => &mut place.location,
        _ => return None,
    })
}

fn iptc_slot<'a>(iptc: &'a mut Iptc, name: &str) -> Option<&'a mut Option<String>> {
    Some(match name {
        "description" => &mut iptc.description,
        "headline" => &mut iptc.headline,
        "title" => &mut iptc.title,
        "creator" => &mut iptc.creator,
        "copyright" => &mut iptc.copyright,
        "job_id" => &mut iptc.job_id,
        "instructions" => &mut iptc.instructions,
        "source" => &mut iptc.source,
        _ => return None,
    })
}

/// A typed field: trimmed at both ends (a description keeps its inner lines), blank is
/// nothing, and a country code is upper case.
fn clean_text(name: &str, text: &str) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    Some(if name == "country_code" { text.to_uppercase() } else { text.to_owned() })
}

fn geo_point(lat: f64, lon: f64) -> Result<GeoPoint, String> {
    if !(lat.is_finite() && lon.is_finite() && (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)) {
        return Err(format!("{lat}, {lon}: latitude is -90 to 90 and longitude -180 to 180"));
    }
    Ok(GeoPoint { lat, lon, alt: None, origin: GeoOrigin::Manual })
}

/// The op `edit` makes on one photo. The library takes each base from the photo; the
/// bases here are placeholders.
fn op_for(edit: &Edit, photo: &Photo) -> Result<Op, String> {
    Ok(match edit {
        Edit::Rating(value) => Op::SetRating { base: None, value: value.filter(|&v| v > 0) },
        Edit::Color(value) => Op::SetColor { base: None, value: *value },
        Edit::AddKeywords(paths) => Op::AddKeywords { paths: keyword_paths(paths)? },
        Edit::RemoveKeywords(paths) => Op::RemoveKeywords { paths: keyword_paths(paths)? },
        Edit::Place(fields) => {
            let mut value = photo.place.clone();
            for (name, text) in fields {
                *place_slot(&mut value, name).ok_or_else(|| format!("no location field {name:?}"))? =
                    clean_text(name, text);
            }
            Op::SetPlace { base: photo.place.clone(), value }
        }
        Edit::Iptc(fields) => {
            let mut value = photo.iptc.clone();
            for (name, text) in fields {
                *iptc_slot(&mut value, name).ok_or_else(|| format!("no caption field {name:?}"))? =
                    clean_text(name, text);
            }
            Op::SetIptc { base: photo.iptc.clone(), value }
        }
        Edit::Geo(value) => {
            Op::SetGeo { base: photo.geo, value: value.map(|[lat, lon]| geo_point(lat, lon)).transpose()? }
        }
        Edit::AddToAlbum(id) => Op::AddToCollection { collection: CollectionId(id.clone()) },
        Edit::RemoveFromAlbum(id) => Op::RemoveFromCollection { collection: CollectionId(id.clone()) },
    })
}

/// What pasting `fields` copied from `from` does to `to`. Keywords are added
/// (`keywords`) or made the same (`keywords_exact`: the ones `from` lacks go first).
/// `fill` only fills what `to` leaves empty: its own values stay, and keywords are added.
fn paste_ops(from: &Photo, fields: &[String], to: &Photo, fill: bool) -> Result<Vec<Op>, String> {
    let mut removes = Vec::new();
    let mut ops = Vec::new();
    let mut place = to.place.clone();
    let mut iptc = to.iptc.clone();
    for name in fields {
        match name.as_str() {
            "rating" if fill => {
                if to.rating.is_none() && from.rating.is_some() {
                    ops.push(Op::SetRating { base: to.rating, value: from.rating })
                }
            }
            "rating" => ops.push(Op::SetRating { base: to.rating, value: from.rating }),
            "color" if fill => {
                if to.color.is_none() && from.color.is_some() {
                    ops.push(Op::SetColor { base: to.color, value: from.color })
                }
            }
            "color" => ops.push(Op::SetColor { base: to.color, value: from.color }),
            "keywords" | "keywords_exact" => {
                if name == "keywords_exact" && !fill {
                    let gone: Vec<KeywordPath> =
                        to.keywords.iter().filter(|k| !from.keywords.contains(k)).cloned().collect();
                    if !gone.is_empty() {
                        removes.push(Op::RemoveKeywords { paths: gone });
                    }
                }
                let new: Vec<KeywordPath> = if fill {
                    from.keywords.iter().filter(|k| !to.keywords.contains(k)).cloned().collect()
                } else {
                    from.keywords.clone()
                };
                if !new.is_empty() {
                    ops.push(Op::AddKeywords { paths: new });
                }
            }
            "geo" if fill => {
                if to.geo.is_none() && from.geo.is_some() {
                    ops.push(Op::SetGeo { base: to.geo, value: from.geo })
                }
            }
            "geo" => ops.push(Op::SetGeo { base: to.geo, value: from.geo }),
            other => {
                let mut source_place = from.place.clone();
                let mut source_iptc = from.iptc.clone();
                let (slot, value) = if let Some(slot) = place_slot(&mut place, other) {
                    (slot, place_slot(&mut source_place, other).and_then(|v| v.take()))
                } else if let Some(slot) = iptc_slot(&mut iptc, other) {
                    (slot, iptc_slot(&mut source_iptc, other).and_then(|v| v.take()))
                } else {
                    return Err(format!("cannot copy {other:?}"));
                };
                if !fill || slot.is_none() {
                    *slot = value;
                }
            }
        }
    }
    if place != to.place {
        ops.push(Op::SetPlace { base: to.place.clone(), value: place });
    }
    if iptc != to.iptc {
        ops.push(Op::SetIptc { base: to.iptc.clone(), value: iptc });
    }
    // A removal takes the keywords under it too; the adds after it put back any that
    // `from` has.
    removes.extend(ops);
    Ok(removes)
}

/// `best | best2018 ` → `best|best2018`. Refuses names Capture One cannot store.
fn keyword_paths(paths: &[String]) -> Result<Vec<KeywordPath>, String> {
    paths
        .iter()
        .map(|path| {
            let levels: Vec<String> = path.split('|').map(|l| l.trim().to_owned()).collect();
            if levels.iter().any(|l| l.is_empty()) {
                return Err(format!("{path:?}: a keyword level is empty"));
            }
            if levels.iter().any(|l| l.contains(',')) {
                return Err(format!("{path:?}: keyword names cannot contain a comma"));
            }
            Ok(KeywordPath(levels))
        })
        .collect()
}

/// Edits photos in the library and queues the edits for the source. Returns the ops
/// that undo it.
#[tauri::command]
async fn edit(app: State<'_, App>, rows: Vec<u64>, edit: Edit) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library
        .edit_photos(&rows, |_, photo| Ok(vec![op_for(&edit, photo).map_err(anyhow::Error::msg)?]))
        .map_err(|e| format!("{e:#}"))
}

/// A place path's levels, `Poland|—|Kraków` → country, no state, city: a level the
/// index writes as `—` is no value.
fn place_levels(path: &str) -> Vec<Option<String>> {
    path.split('|').map(|l| Some(l.trim().to_owned()).filter(|l| !l.is_empty() && l != c1index::NO_PLACE)).collect()
}

/// `place` moved to `to`: its first `to.len()` levels (country, state, city, location)
/// become `to`'s; the levels below stay. `code` sets the ISO country code too.
fn moved_place(place: &Place, to: &[Option<String>], code: Option<&str>) -> Place {
    let mut out = place.clone();
    let levels = [&mut out.country, &mut out.state, &mut out.city, &mut out.location];
    for (level, value) in levels.into_iter().zip(to) {
        *level = value.clone();
    }
    if let Some(code) = code {
        out.country_code = clean_text("country_code", code);
    }
    out
}

/// Renames or joins a place: every photo at or under `from` moves to `to`, a path of the
/// same depth (an existing place joins them, a new one renames), as one edit. `code`,
/// when given, is the ISO code to set with a new country. Returns the ops that undo it.
#[tauri::command]
async fn move_place(
    app: State<'_, App>,
    from: String,
    to: String,
    code: Option<String>,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let target = place_levels(&to);
    if target.len() != from.split('|').count() || target.len() > 4 {
        return Err(format!("{to:?} is not at the level of {from:?}"));
    }
    if target.last().is_none_or(|l| l.is_none()) {
        return Err("the new name cannot be empty".into());
    }
    let filter = Filter {
        places_under: vec![from],
        trashed: c1index::Trashed::Include,
        hidden: c1index::Hidden::Include,
        bin: c1index::Bin::Include,
        ..Filter::default()
    };
    let options = QueryOptions { sort: c1index::Sort::Row, ..QueryOptions::default() };
    let rows = s.library.query(&filter, &options).map_err(|e| format!("{e:#}"))?.rows;
    s.touched();
    s.library
        .edit_photos(&rows, |_, photo| {
            let value = moved_place(&photo.place, &target, code.as_deref());
            Ok(vec![Op::SetPlace { base: photo.place.clone(), value }])
        })
        .map_err(|e| format!("{e:#}"))
}

/// Photos in view with a country but no ISO country code, by country.
#[tauri::command]
async fn missing_country_codes(app: State<'_, App>, filter: Filter) -> Result<Vec<(String, Vec<u64>)>, String> {
    let s = app.session()?;
    let filter = Filter { no_country_code: true, ..filter };
    let options = QueryOptions { sort: c1index::Sort::Row, ..QueryOptions::default() };
    let rows = s.library.query(&filter, &options).map_err(|e| format!("{e:#}"))?.rows;
    let mut by_country: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for row in rows {
        if let Some(country) = s.library.photo(row).map_err(text)?.and_then(|p| p.place.country) {
            by_country.entry(country).or_default().push(row);
        }
    }
    Ok(by_country.into_iter().collect())
}

/// Sets the ISO country code on photos, as one edit (one undo). Each item: the photos
/// and their code.
#[tauri::command]
async fn set_country_codes(app: State<'_, App>, items: Vec<(Vec<u64>, String)>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let mut codes = BTreeMap::new();
    for (rows, code) in items {
        let code = clean_text("country_code", &code).ok_or("an empty country code")?;
        codes.extend(rows.into_iter().map(|row| (row, code.clone())));
    }
    let rows: Vec<u64> = codes.keys().copied().collect();
    s.touched();
    s.library
        .edit_photos(&rows, |row, photo| {
            let Some(code) = codes.get(&row) else { return Ok(vec![]) };
            let value = Place { country_code: Some(code.clone()), ..photo.place.clone() };
            Ok(vec![Op::SetPlace { base: photo.place.clone(), value }])
        })
        .map_err(|e| format!("{e:#}"))
}

/// Pastes fields copied from one photo (as it was when copied) onto others, as one
/// edit; `fill` only fills fields they leave empty. Returns the ops that undo it.
#[tauri::command]
async fn paste(
    app: State<'_, App>,
    rows: Vec<u64>,
    from: Photo,
    fields: Vec<String>,
    fill: Option<bool>,
) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    let fill = fill.unwrap_or(false);
    s.touched();
    s.library
        .edit_photos(&rows, |_, photo| paste_ops(&from, &fields, photo, fill).map_err(anyhow::Error::msg))
        .map_err(|e| format!("{e:#}"))
}

/// Applies ops returned by [`edit`] (undo and redo).
#[tauri::command]
async fn edit_ops(app: State<'_, App>, changes: Vec<(u64, Op)>) -> Result<Vec<(u64, Op)>, String> {
    let s = app.session()?;
    s.touched();
    s.library.edit(&changes).map_err(|e| format!("{e:#}"))
}

/// Every keyword in the catalog's tree with how many photos carry it, for completion.
#[tauri::command]
async fn keywords(app: State<'_, App>) -> Result<Vec<(String, u32)>, String> {
    let nodes = app.session()?.library.keywords().map_err(|e| format!("{e:#}"))?;
    Ok(nodes.into_iter().map(|n| (n.path.to_pipe(), n.uses)).collect())
}

/// A keyword tree change from the UI. Paths join levels with `|`.
#[derive(Deserialize)]
enum RemapRequest {
    Rename {
        path: String,
        name: String,
    },
    /// Several keywords into one, existing or new; with one, a replace.
    Join {
        from: Vec<String>,
        into: String,
    },
    /// Under a parent, existing or new; `None` is the top level.
    Group {
        paths: Vec<String>,
        under: Option<String>,
    },
    Ungroup {
        path: String,
    },
}

fn one_path(path: &str) -> Result<KeywordPath, String> {
    Ok(keyword_paths(&[path.to_owned()])?.remove(0))
}

/// Queues a keyword tree change; the library shows it at once. Returns its number, for
/// undo.
#[tauri::command]
async fn remap_keywords(app: State<'_, App>, request: RemapRequest) -> Result<u64, String> {
    let s = app.session()?;
    let remap = match request {
        RemapRequest::Rename { path, name } => {
            let name = name.trim();
            if name.is_empty() || name.contains(['|', ',']) {
                return Err(format!("{name:?}: a name cannot be empty or contain | or ,"));
            }
            KeywordRemap::rename(one_path(&path)?, name)
        }
        RemapRequest::Join { from, into } => KeywordRemap::join(keyword_paths(&from)?, one_path(&into)?),
        RemapRequest::Group { paths, under } => {
            let under = under.as_deref().map(one_path).transpose()?;
            let paths = keyword_paths(&paths)?;
            if let Some(u) = &under
                && paths.iter().any(|p| u.0.starts_with(&p.0))
            {
                return Err("a keyword cannot go under itself or under one of its own keywords".into());
            }
            KeywordRemap::group(paths, under)
        }
        RemapRequest::Ungroup { path } => {
            let group = one_path(&path)?;
            let children: Vec<KeywordPath> = s
                .library
                .keywords()
                .map_err(|e| format!("{e:#}"))?
                .into_iter()
                .map(|n| n.path)
                .filter(|p| p.0.len() == group.0.len() + 1 && p.0.starts_with(&group.0))
                .collect();
            if children.is_empty() {
                return Err(format!("{path:?} has no keywords under it"));
            }
            KeywordRemap::ungroup(group, children)
        }
    };
    s.touched();
    s.library.remap_keywords(remap).map_err(|e| format!("{e:#}"))
}

/// Drops a queued keyword tree change; the photos it touched are read from the source
/// again.
#[tauri::command]
async fn undo_remap(app: AppHandle, seq: u64) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = app.state::<App>().session()?;
        s.touched();
        s.library.undo_remap(seq).map_err(|e| format!("{e:#}"))?;
        run_sync(&app).map(|_| ())
    })
    .await
    .map_err(text)?
}

/// Queued keyword tree changes: number and what they do.
#[tauri::command]
async fn remaps(app: State<'_, App>) -> Result<Vec<(u64, String)>, String> {
    let list = app.session()?.library.remaps().map_err(|e| format!("{e:#}"))?;
    Ok(list.into_iter().map(|(seq, q)| (seq, q.remap.label)).collect())
}

/// What the photos at `rows` have, for the details panel's batch editing: their keywords,
/// albums and places with how many carry each, and each editable field merged.
#[tauri::command]
async fn selection_summary(app: State<'_, App>, rows: Vec<u64>) -> Result<c1index::Selection, String> {
    app.session()?.library.selection(&rows).map_err(text)
}

/// Queues an album change; a new collection with an empty id gets one. Returns its
/// number (for undo) and the change as queued (for redo, which keeps the id).
#[tauri::command]
async fn change_collection(
    app: State<'_, App>,
    mut change: CollectionChange,
) -> Result<(u64, CollectionChange), String> {
    if let CollectionChange::Create { id, .. } = &mut change
        && id.0.is_empty()
    {
        *id = c1index::new_collection_id();
    }
    if let CollectionChange::Create { id, .. } = &change
        && id.local_uuid().is_none()
    {
        return Err(format!("{} is not an id for a new album", id.0));
    }
    let s = app.session()?;
    s.touched();
    let seq = s.library.change_collection(change.clone()).map_err(|e| format!("{e:#}"))?;
    Ok((seq, change))
}

#[tauri::command]
async fn undo_collection(app: State<'_, App>, seq: u64) -> Result<(), String> {
    let s = app.session()?;
    s.touched();
    s.library.undo_collection(seq).map_err(|e| format!("{e:#}"))
}

/// Queued album changes: number, what it does, and the collection it is about.
#[tauri::command]
async fn collection_changes(app: State<'_, App>) -> Result<Vec<(u64, String, String)>, String> {
    let list = app.session()?.library.collection_changes().map_err(|e| format!("{e:#}"))?;
    Ok(list.into_iter().map(|(seq, q)| (seq, q.label, q.change.id().0.clone())).collect())
}

/// How many photos carry any of these keywords (or keywords under them).
#[tauri::command]
async fn keyword_users(app: State<'_, App>, paths: Vec<String>) -> Result<usize, String> {
    let filter = Filter {
        keywords_under: paths,
        trashed: c1index::Trashed::Include,
        hidden: c1index::Hidden::Include,
        bin: c1index::Bin::Include,
        ..Filter::default()
    };
    let options = QueryOptions { limit: Some(0), ..QueryOptions::default() };
    Ok(app.session()?.library.query(&filter, &options).map_err(|e| format!("{e:#}"))?.total)
}

#[tauri::command]
async fn pending(app: State<'_, App>) -> Result<Vec<PendingEdit>, String> {
    app.session()?.library.pending().map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn discard(app: State<'_, App>, keys: Vec<String>) -> Result<(), String> {
    let s = app.session()?;
    s.touched();
    s.library.discard(&keys).map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn resolve(app: State<'_, App>, keys: Vec<String>, keep_mine: bool) -> Result<(), String> {
    let s = app.session()?;
    s.touched();
    s.library.resolve(&keys, keep_mine).map_err(|e| format!("{e:#}"))
}

/// What writing the queue to the source would do, after pulling its latest state.
#[derive(Serialize)]
struct WritePlan {
    status: WriteStatus,
    /// Why a read-only source is read-only.
    compatibility: Compatibility,
    /// Edits that would be written.
    apply: Vec<PendingEdit>,
    /// Edits the source already matches; writing drops them from the queue.
    unchanged: Vec<PendingEdit>,
    /// Fields changed in the source too: the user picks a side first.
    conflicts: Vec<PendingEdit>,
    /// Edits the source can no longer take (the photo is gone), with why.
    blocked: Vec<(PendingEdit, String)>,
    /// Keyword tree changes that would be written first: number and what they do.
    remaps: Vec<(u64, String)>,
    /// Keyword tree changes the source can no longer take, with why.
    blocked_remaps: Vec<(u64, String, String)>,
    /// Album changes, written after the keyword tree and before photo edits.
    collections: Vec<(u64, String)>,
    /// Album changes the source can no longer take, with why.
    blocked_collections: Vec<(u64, String, String)>,
}

/// The numbers of the queued structural changes a plan carries, settled once written.
struct Carried {
    remaps: Vec<u64>,
    collections: Vec<u64>,
}

/// The plan, what it shows, and the queued keyword tree and album changes it carries.
fn plan_writes(s: &Session) -> Result<(WritePlan, c1model::ApplyPlan, Carried), String> {
    let pending = s.library.pending().map_err(|e| format!("{e:#}"))?;
    let (conflicts, ready): (Vec<_>, Vec<_>) = pending.into_iter().partition(|p| p.pending.theirs.is_some());
    let changes: Vec<Change> = ready.iter().map(|p| p.pending.change.clone()).collect();
    let mut remaps = Vec::new();
    let mut blocked_remaps = Vec::new();
    let queued = s.library.remaps().map_err(|e| format!("{e:#}"))?;
    let whys = s.source.check_remaps(&queued.iter().map(|(_, q)| q.remap.clone()).collect::<Vec<_>>()).map_err(text)?;
    for ((seq, queued), why) in queued.into_iter().zip(whys) {
        match why {
            None => remaps.push((seq, queued.remap)),
            Some(why) => blocked_remaps.push((seq, queued.remap.label, why)),
        }
    }
    let ok: Vec<KeywordRemap> = remaps.iter().map(|(_, r)| r.clone()).collect();
    let mut collections: Vec<(u64, String, CollectionChange)> = Vec::new();
    let mut blocked_collections = Vec::new();
    for (seq, queued) in s.library.collection_changes().map_err(|e| format!("{e:#}"))? {
        let earlier: Vec<CollectionChange> = collections.iter().map(|(_, _, c)| c.clone()).collect();
        match s.source.check_collection(&earlier, &queued.change).map_err(text)? {
            None => collections.push((seq, queued.label, queued.change)),
            Some(why) => blocked_collections.push((seq, queued.label, why)),
        }
    }
    let albums: Vec<CollectionChange> = collections.iter().map(|(_, _, c)| c.clone()).collect();
    let plan = s.source.plan_after(&ok, &albums, &changes).map_err(text)?;
    let Matched { apply, unchanged, blocked } = match_plan(&ready, &plan);
    let out = WritePlan {
        status: s.source.write_status(),
        compatibility: s.source.info().compatibility,
        apply,
        unchanged,
        conflicts,
        blocked,
        remaps: remaps.iter().map(|(seq, r)| (*seq, r.label.clone())).collect(),
        blocked_remaps,
        collections: collections.iter().map(|(seq, label, _)| (*seq, label.clone())).collect(),
        blocked_collections,
    };
    let carried = Carried {
        remaps: remaps.iter().map(|(seq, _)| *seq).collect(),
        collections: collections.iter().map(|(seq, _, _)| *seq).collect(),
    };
    Ok((out, plan, carried))
}

/// The queued edits a plan was made from, sorted the way the plan sorted their changes.
struct Matched {
    apply: Vec<PendingEdit>,
    unchanged: Vec<PendingEdit>,
    /// With why each cannot be written.
    blocked: Vec<(PendingEdit, String)>,
}

/// Finds the queued edit behind each change of `plan`. The queue is indexed by photo once
/// and a change is compared only with its own photo's few edits: with an edit queued for
/// every photo of a large catalog, scanning the queue for each change took minutes.
/// (Not by the queue key: a keyword op naming several keywords has none.)
fn match_plan(ready: &[PendingEdit], plan: &c1model::ApplyPlan) -> Matched {
    let mut by_photo: HashMap<&PhotoId, Vec<usize>> = HashMap::new();
    for (i, p) in ready.iter().enumerate() {
        by_photo.entry(&p.pending.change.photo).or_default().push(i);
    }
    // The queued edits holding exactly `change`.
    let queued = |change: &Change| -> Vec<usize> {
        let edits = by_photo.get(&change.photo).map(Vec::as_slice).unwrap_or_default();
        edits.iter().copied().filter(|&i| ready[i].pending.change == *change).collect()
    };
    // Queue order, as the dialog lists them.
    let pick = |list: &[Change]| {
        let mut taken = vec![false; ready.len()];
        for i in list.iter().flat_map(queued) {
            taken[i] = true;
        }
        ready.iter().zip(taken).filter(|(_, t)| *t).map(|(p, _)| p.clone()).collect()
    };
    Matched {
        apply: pick(&plan.apply),
        unchanged: pick(&plan.no_ops),
        blocked: plan
            .conflicts
            .iter()
            .filter_map(|c| Some((ready[*queued(&c.change).first()?].clone(), c.current.clone())))
            .collect(),
    }
}

#[tauri::command]
async fn write_plan(app: AppHandle) -> Result<WritePlan, String> {
    tauri::async_runtime::spawn_blocking(move || {
        run_sync(&app)?;
        let s = app.state::<App>().session()?;
        let _one = s.syncing.lock().unwrap_or_else(|e| e.into_inner());
        Ok(plan_writes(&s)?.0)
    })
    .await
    .map_err(text)?
}

#[derive(Serialize)]
struct WriteReport {
    written: usize,
    backup: Option<String>,
    /// What went wrong without undoing the write (an XMP export that failed).
    warnings: Vec<String>,
}

enum Outcome {
    Written(WriteReport),
    /// Nothing written: these need the user first.
    Attention {
        conflicts: usize,
        blocked: usize,
    },
}

/// Writes the queue to the source (refused while Capture One runs), unless some edit
/// conflicts with a change made there. The source's state is pulled in before and after.
fn write_queue(app: &AppHandle) -> Result<Outcome, String> {
    run_sync(app)?;
    let s = app.state::<App>().session()?;
    // Held until the write is read back, so no refresh comes in between.
    let _one = s.syncing.lock().unwrap_or_else(|e| e.into_inner());
    let report = {
        let (summary, plan, carried) = plan_writes(&s)?;
        if !summary.conflicts.is_empty() {
            return Ok(Outcome::Attention { conflicts: summary.conflicts.len(), blocked: summary.blocked.len() });
        }
        let report = s.source.apply(&plan).map_err(|e| {
            s.log.event(&format!("Writing to {} failed: {e:#}", s.source.info().name), &[]);
            text(e)
        })?;
        s.log.event(
            &format!("Wrote {} edit(s) to {}", report.applied, s.source.info().name),
            &report.backup.iter().map(|b| format!("backup first: {b}")).collect::<Vec<_>>(),
        );
        for warning in &report.warnings {
            s.log.event(&format!("Warning: {warning}"), &[]);
        }
        let done: Vec<Change> = plan.apply.iter().chain(&plan.no_ops).cloned().collect();
        s.library.settle_remaps(&carried.remaps).map_err(|e| format!("{e:#}"))?;
        s.library.settle_collections(&carried.collections).map_err(|e| format!("{e:#}"))?;
        s.library.settle(&done).map_err(|e| format!("{e:#}"))?;
        s.library
            .log_written(&plan.apply, carried.collections.len(), carried.remaps.len())
            .map_err(|e| format!("{e:#}"))?;
        let blocked = summary.blocked.len() + summary.blocked_remaps.len() + summary.blocked_collections.len();
        if report.applied == 0 && blocked > 0 {
            return Ok(Outcome::Attention { conflicts: 0, blocked });
        }
        WriteReport { written: report.applied, backup: report.backup, warnings: report.warnings }
    };
    sync_held(app, &s, true, Origin::Source)?;
    Ok(Outcome::Written(report))
}

#[tauri::command]
async fn write_apply(app: AppHandle) -> Result<WriteReport, String> {
    app.state::<App>().session()?.touched();
    tauri::async_runtime::spawn_blocking(move || match write_queue(&app)? {
        Outcome::Written(report) => Ok(report),
        Outcome::Attention { conflicts, .. } => {
            Err(format!("{conflicts} edit(s) conflict with changes in the source; choose a side first"))
        }
    })
    .await
    .map_err(text)?
}

/// The backups made before writes, and whether the source can be written now (a
/// restore needs that as much as a write does).
#[derive(Serialize)]
struct Backups {
    list: Vec<BackupInfo>,
    status: WriteStatus,
    /// Whether the source keeps its backups in a folder that can be opened.
    folder: bool,
}

#[tauri::command]
async fn backups(app: State<'_, App>) -> Result<Backups, String> {
    let s = app.session()?;
    Ok(Backups {
        list: s.source.backups().map_err(text)?,
        status: s.source.write_status(),
        folder: s.source.backup_folder().is_some(),
    })
}

/// Deletes a backup for good. The catalog is not touched, so this needs no lock on it.
#[tauri::command]
async fn delete_backup(app: AppHandle, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = app.state::<App>().session()?;
        s.source.delete_backup(&id).map_err(text)?;
        s.log.event(&format!("Deleted the backup {id}"), &[]);
        Ok(())
    })
    .await
    .map_err(text)?
}

/// Opens the folder the backups are kept in, in the system's file manager.
#[tauri::command]
async fn open_backups_folder(app: State<'_, App>) -> Result<(), String> {
    let s = app.session()?;
    let dir = s.source.backup_folder().ok_or("This source keeps no backups.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    events::open_in_system(&dir).map_err(|e| format!("Could not open {}: {e}", dir.display()))
}

/// Puts a backup back as the catalog, then reads it in. Queued edits stay queued.
/// Returns the backup of the catalog it replaced.
#[tauri::command]
async fn restore_backup(app: AppHandle, id: String) -> Result<BackupInfo, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let s = app.state::<App>().session()?;
        // The source's own changes read first, and the restored catalog read back before
        // anything else reads it: what the restore put back is logged as such.
        let _one = s.syncing.lock().unwrap_or_else(|e| e.into_inner());
        // A catalog that cannot be read is no reason not to restore one: the failure is
        // logged, and the restore goes ahead.
        let _ = sync_held(&app, &s, false, Origin::Source);
        let before = s.source.restore(&id).map_err(text)?;
        sync_held(&app, &s, true, Origin::Restore)?;
        Ok(before)
    })
    .await
    .map_err(text)?
}

/// What autosave is doing, for the footer.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum AutosaveState {
    Off,
    /// The queue is empty.
    Idle,
    /// Edits are queued; it writes once the user pauses.
    Pending,
    /// Another program has the source open; it writes once that program lets go.
    Waiting {
        by: String,
    },
    /// Some edits need a choice in the Write dialog first.
    Attention {
        conflicts: usize,
        blocked: usize,
    },
    Saved {
        written: usize,
        at: i64,
    },
    Failed {
        error: String,
    },
}

/// Edits wait this long after the last change before autosave writes them.
const AUTOSAVE_QUIET: Duration = Duration::from_secs(8);
const AUTOSAVE_TICK: Duration = Duration::from_secs(4);

fn report_autosave(app: &AppHandle, s: &Session, state: AutosaveState) {
    let mut last = s.autosave_state.lock().unwrap();
    // A save stays on show until there is something new to say.
    let keep_saved = matches!(*last, AutosaveState::Saved { .. }) && state == AutosaveState::Idle;
    if *last != state && !keep_saved {
        *last = state.clone();
        let _ = app.emit("autosave", &state);
    }
}

/// Runs for the life of the app: when autosave is on, writes the queue once the user
/// has paused and Capture One is closed.
fn autosave_loop(app: AppHandle) {
    loop {
        std::thread::sleep(AUTOSAVE_TICK);
        // Nothing open (yet): another source may be opened at any time.
        let Ok(s) = app.state::<App>().session() else { continue };
        if !s.autosave.load(Ordering::Relaxed) {
            report_autosave(&app, &s, AutosaveState::Off);
            continue;
        }
        let queued = s.library.pending().map(|p| p.len()).unwrap_or(0)
            + s.library.remaps().map(|r| r.len()).unwrap_or(0)
            + s.library.collection_changes().map(|c| c.len()).unwrap_or(0);
        if queued == 0 {
            report_autosave(&app, &s, AutosaveState::Idle);
            continue;
        }
        if s.last_edit.lock().unwrap().elapsed() < AUTOSAVE_QUIET {
            report_autosave(&app, &s, AutosaveState::Pending);
            continue;
        }
        match s.source.write_status() {
            WriteStatus::Ready => {}
            WriteStatus::Locked { by } => {
                report_autosave(&app, &s, AutosaveState::Waiting { by });
                continue;
            }
            WriteStatus::ReadOnly => {
                let compat = s.source.info().compatibility;
                let error =
                    format!("not written to this catalog ({}): {}", compat.format, compat.note.unwrap_or_default());
                report_autosave(&app, &s, AutosaveState::Failed { error });
                continue;
            }
        }
        let state = match write_queue(&app) {
            Ok(Outcome::Written(r)) => {
                let _ = app.emit("queue-written", &r);
                AutosaveState::Saved { written: r.written, at: c1index::edits::now_ms() }
            }
            Ok(Outcome::Attention { conflicts, blocked }) => AutosaveState::Attention { conflicts, blocked },
            Err(error) => AutosaveState::Failed { error },
        };
        // A failure is not retried until the queue changes, so it is not repeated every tick.
        if matches!(state, AutosaveState::Failed { .. } | AutosaveState::Attention { .. }) {
            report_autosave(&app, &s, state);
            let since = *s.last_edit.lock().unwrap();
            while *s.last_edit.lock().unwrap() == since && s.autosave.load(Ordering::Relaxed) {
                std::thread::sleep(AUTOSAVE_TICK);
            }
        } else {
            report_autosave(&app, &s, state);
        }
    }
}

#[tauri::command]
async fn autosave(app: State<'_, App>) -> Result<(bool, AutosaveState), String> {
    let s = app.session()?;
    Ok((s.autosave.load(Ordering::Relaxed), s.autosave_state.lock().unwrap().clone()))
}

#[tauri::command]
async fn set_autosave(app: State<'_, App>, on: bool) -> Result<(), String> {
    let s = app.session()?;
    // Saved first: a setting that could not be saved is not taken up either.
    s.save_settings(on)?;
    s.autosave.store(on, Ordering::Relaxed);
    // Turning it on waits for the usual pause, so the first write is never a surprise.
    s.touched();
    Ok(())
}

/// Why the open catalog's `settings.json` could not be read, if it could not.
#[tauri::command]
async fn settings_problem(app: State<'_, App>) -> Result<Option<String>, String> {
    Ok(app.session()?.settings_problem.clone())
}

/// Whether the History tab is on for the open catalog.
#[tauri::command]
async fn history_enabled(app: State<'_, App>) -> Result<bool, String> {
    Ok(app.session()?.library.history_on())
}

/// Turns the History tab on or off for the open catalog. Off, the change log goes on as
/// 0.5 kept it (without what changes replaced), and nothing reads it as history. Kept in
/// the library, so `c1cat` follows it too; nothing changes when it cannot be saved.
#[tauri::command]
async fn set_history(app: State<'_, App>, on: bool) -> Result<(), String> {
    app.session()?.library.set_history(on).map_err(text)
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
fn serve(app: &AppHandle, path: &str, make: bool) -> anyhow::Result<Option<Served>> {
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
struct Served {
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
fn large_image(
    source: &dyn PhotoSource,
    id: &PhotoId,
    or_original: bool,
) -> anyhow::Result<Option<(Vec<u8>, ImageTier)>> {
    Ok(c1index::previews::large_image(source, id, or_original)?.map(|l| (l.jpeg, l.tier)))
}

/// What the protocol sends for `path`. A large preview not kept from before waits for its
/// turn to be made as a future, holding no thread, the viewer's (`/large/`) before the
/// book's and the grid's (`/preview/`): see [`turns`].
async fn image_response(app: AppHandle, path: String) -> Response<Vec<u8>> {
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
fn response(served: anyhow::Result<Option<Served>>) -> Response<Vec<u8>> {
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

/// Opens the source the app was started with, then [`finish_opening`]. Stopped meanwhile
/// (Abort), it leaves what the window was told.
fn open_in_background(app: &AppHandle, spec: SourceSpec, remember: bool, run: OpenRun) {
    let app = app.clone();
    std::thread::spawn(move || {
        let OpenRun { ticket, ctl, before, done: _done } = run;
        let session = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let_go(&before, &ctl).and_then(|()| open(&spec, &ctl)).map(Arc::new).map_err(|e| format!("{e:#}"))
        }))
        .unwrap_or_else(|_| Err("opening the library crashed".into()));
        let ready = session.is_ok();
        {
            let state = app.state::<App>();
            let mut current = state.0.write().unwrap();
            if !app.state::<Boot>().current(ticket) {
                return;
            }
            *current = Current { spec: Some(spec.clone()), session };
        }
        if ready && remember {
            let _ = Recent::remember(&spec);
        }
        if ready {
            finish_opening(&app, ticket);
        } else {
            app.state::<Boot>().finish(&app, ticket);
        }
    });
}

/// Reads the source just opened (the open `ticket`). A library with no photos has nothing
/// to use until its first fill is in, so that is waited for under the start-up dialog
/// (Abort stops it); any other is usable at once, and reads in the background.
fn finish_opening(app: &AppHandle, ticket: u64) {
    let boot = app.state::<Boot>();
    if !boot.current(ticket) {
        return;
    }
    if app.state::<App>().session().is_ok_and(|s| s.library.is_empty()) {
        if let Err(e) = run_sync(app)
            && boot.current(ticket)
        {
            let _ = app.emit("sync-failed", e);
        }
        boot.finish(app, ticket);
    } else {
        boot.finish(app, ticket);
        sync_in_background(app);
    }
}

/// The build: the version from git (`0.13.0`, or `0.13.0-5-gabc1234` past that tag) and
/// the commit, empty in a build made without git.
#[derive(Clone, Debug, Serialize)]
struct AppVersion {
    version: &'static str,
    commit: &'static str,
}

const APP_VERSION: AppVersion = AppVersion { version: env!("C1_VERSION"), commit: env!("C1_COMMIT") };

/// Which build this is, for Settings › About and the start-up dialog.
#[tauri::command]
fn app_version() -> AppVersion {
    APP_VERSION
}

/// Abort in the start-up dialog: stops the open under way. When that leaves nothing to use
/// (the source the app started with, or a library whose first read was stopped), the
/// window offers to open another; otherwise the source open before stays.
#[tauri::command]
async fn abort_open(app: AppHandle) -> Result<(), String> {
    let boot = app.state::<Boot>();
    if !boot.abort() {
        return Ok(());
    }
    {
        let state = app.state::<App>();
        let mut current = state.0.write().unwrap();
        let usable = match &current.session {
            Ok(s) => !s.library.stopped(),
            Err(_) => false,
        };
        if !usable {
            current.session = Err(STOPPED.into());
        }
    }
    boot.set(&app, None, true);
    Ok(())
}

fn sync_in_background(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = run_sync(&handle) {
            let _ = handle.emit("sync-failed", e);
        }
    });
}

/// A flag that a thread can sleep on until it is set.
#[derive(Default)]
struct Finish {
    set: Mutex<bool>,
    changed: Condvar,
}

impl Finish {
    fn set(&self) {
        *self.set.lock().unwrap_or_else(|e| e.into_inner()) = true;
        self.changed.notify_all();
    }

    /// Waits up to `time` for the flag; whether it is set.
    fn wait(&self, time: Duration) -> bool {
        let set = self.set.lock().unwrap_or_else(|e| e.into_inner());
        let (set, _) = self.changed.wait_timeout_while(set, time, |set| !*set).unwrap_or_else(|e| e.into_inner());
        *set
    }
}

/// One open of a source, from [`Boot::begin`] until its thread is done with the library.
struct OpenRun {
    /// Tells this open from a newer one.
    ticket: u64,
    ctl: OpenControl,
    /// Earlier opens of the same source still under way: see [`let_go`].
    before: Vec<Arc<Finish>>,
    done: FinishesOnDrop,
}

/// The opens whose threads are not done yet, by source.
#[derive(Default)]
struct OpenRuns(Mutex<Vec<(SourceSpec, Arc<Finish>)>>);

impl OpenRuns {
    /// A new open of `spec`: the earlier ones of it still under way, and what says this one is done.
    fn begin(&self, spec: &SourceSpec) -> (Vec<Arc<Finish>>, FinishesOnDrop) {
        let mut runs = self.0.lock().unwrap();
        runs.retain(|(_, run)| !run.wait(Duration::ZERO));
        let before = runs.iter().filter(|(of, _)| of == spec).map(|(_, run)| run.clone()).collect();
        let done = Arc::new(Finish::default());
        runs.push((spec.clone(), done.clone()));
        (before, FinishesOnDrop(done))
    }
}

/// Waits for earlier opens of the source to let go of its files: one stopped by Abort may
/// be in a step that takes a while, and its files can be opened only once. Opening another
/// source does not wait for it. Stopped meanwhile, this open ends too.
fn let_go(before: &[Arc<Finish>], ctl: &OpenControl) -> anyhow::Result<()> {
    for run in before {
        while !run.wait(Duration::from_millis(100)) {
            if ctl.stopped() {
                return Err(c1index::Stopped.into());
            }
        }
    }
    Ok(())
}

/// Sets the flag when dropped, which the thread holding it does last.
struct FinishesOnDrop(Arc<Finish>);

impl Drop for FinishesOnDrop {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// Sets the flag when dropped.
struct FinishOnDrop<'a>(&'a Finish);

impl Drop for FinishOnDrop<'_> {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// How often a running sync is asked how far the source has got.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// Until `done`, tells the window how far the source's work has got (`source-progress`,
/// and the start-up dialog while it shows), then that there is none.
fn report_progress(app: &AppHandle, s: &Session, done: &Finish) {
    let boot = app.state::<Boot>();
    let mut last = None;
    loop {
        let now = s.source.progress();
        if now != last {
            let _ = app.emit("source-progress", &now);
            boot.source_progress(app, &now);
            last = now;
        }
        if done.wait(PROGRESS_EVERY) {
            break;
        }
    }
    if last.is_some() {
        let _ = app.emit("source-progress", None::<SourceProgress>);
    }
}

/// Asks the source to look at its files again, and reads it.
#[tauri::command]
async fn rescan(app: AppHandle) -> Result<(), String> {
    let s = app.state::<App>().session()?;
    s.source.rescan().map_err(text)?;
    s.log.event("Rescan asked for", &[]);
    sync_in_background(&app);
    Ok(())
}

/// Asks for a folder with the system's dialog.
#[tauri::command]
async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_title("Photo folder").blocking_pick_folder();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// A source as the window lists it.
#[derive(Serialize)]
struct SourceEntry {
    #[serde(flatten)]
    spec: SourceSpec,
    /// The provider's name for its kind: "Capture One catalog".
    kind: &'static str,
    /// The file or folder name, for lists.
    name: String,
    /// Still there to be opened.
    available: bool,
}

fn entry(spec: &SourceSpec) -> Option<SourceEntry> {
    let provider = sources::provider(&spec.provider).ok()?;
    let path = std::path::Path::new(&spec.location);
    // Photo folders are named in their definition; its file is named for the app.
    let named = (spec.provider == source_folders::PROVIDER_ID)
        .then(|| source_folders::Definition::load(path).ok())
        .flatten()
        .map(|d| d.name.trim().to_owned())
        .filter(|n| !n.is_empty());
    let name = named.unwrap_or_else(|| {
        path.file_stem().or(path.file_name()).map_or(spec.location.clone(), |n| n.to_string_lossy().into())
    });
    Some(SourceEntry {
        spec: spec.clone(),
        kind: provider.name(),
        name,
        available: provider.recognise(&spec.location).is_some(),
    })
}

#[derive(Serialize)]
struct ProviderView {
    id: &'static str,
    name: &'static str,
    pick: Pick,
}

/// A kind of source, and whether the app offers it.
#[derive(Serialize)]
struct KindView {
    id: &'static str,
    name: &'static str,
    offered: bool,
}

#[derive(Serialize)]
struct SourcesView {
    current: Option<SourceEntry>,
    /// The open source's, when one is open.
    compatibility: Option<Compatibility>,
    /// Why nothing is open, when nothing is.
    error: Option<String>,
    recent: Vec<SourceEntry>,
    /// The kinds offered, to open.
    providers: Vec<ProviderView>,
    /// Every kind there is, to turn on or off.
    kinds: Vec<KindView>,
}

/// What is open, what was open before, and what kinds of source can be opened.
#[tauri::command]
async fn sources(app: State<'_, App>) -> Result<SourcesView, String> {
    let current = app.0.read().unwrap();
    let offered = Offered::load();
    Ok(SourcesView {
        current: current.spec.as_ref().and_then(entry),
        compatibility: current.session.as_ref().ok().map(|s| s.source.info().compatibility),
        error: current.session.as_ref().err().cloned(),
        recent: Recent::load()
            .list
            .iter()
            .filter(|s| Some(*s) != current.spec.as_ref() && offered.allows(&s.provider))
            .filter_map(entry)
            .collect(),
        providers: sources::providers()
            .iter()
            .filter(|p| offered.allows(p.id()))
            .map(|p| ProviderView { id: p.id(), name: p.name(), pick: p.pick() })
            .collect(),
        kinds: sources::providers()
            .iter()
            .map(|p| KindView { id: p.id(), name: p.name(), offered: offered.allows(p.id()) })
            .collect(),
    })
}

/// Offers these kinds of source from now on (at least one); the source open stays open.
#[tauri::command]
async fn set_providers(ids: Vec<String>) -> Result<(), String> {
    Offered::save(&ids)
}

/// Asks for a source of a provider's kind with the system's file or folder dialog.
#[tauri::command]
async fn pick_source(app: AppHandle, provider: String) -> Result<Option<String>, String> {
    let provider = sources::offered_providers()
        .into_iter()
        .find(|p| p.id() == provider)
        .ok_or_else(|| format!("{provider:?} sources are turned off"))?;
    let pick = provider.pick();
    tauri::async_runtime::spawn_blocking(move || {
        let dialog = app.dialog().file().set_title(provider.name());
        let picked = match pick {
            Pick::File { label, extensions } => dialog.add_filter(label, extensions).blocking_pick_file(),
            Pick::Folder => dialog.blocking_pick_folder(),
        };
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// Opens another source in place of the current one: the window reloads after.
#[tauri::command]
async fn open_source(app: AppHandle, spec: SourceSpec) -> Result<(), String> {
    let named = Some(spec.provider.as_str()).filter(|p| !p.is_empty());
    // The source that is open (or failed to) opens again whatever kinds are offered: Try
    // again after a lock, say. Another one must be of a kind offered.
    let again = app.state::<App>().0.read().unwrap().spec.as_ref() == Some(&spec);
    let among = if again { sources::providers() } else { sources::offered_providers() };
    let spec = sources::spec_among(&among, &spec.location, named)?;
    {
        let state = app.state::<App>();
        let current = state.0.read().unwrap();
        if current.spec.as_ref() == Some(&spec) && current.session.is_ok() {
            return Ok(());
        }
    }
    let boot = app.state::<Boot>();
    let OpenRun { ticket, ctl, before, done } = boot.begin(&app, &spec);
    let opened = {
        let spec = spec.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let_go(&before, &ctl).and_then(|()| open(&spec, &ctl)).map_err(|e| format!("{e:#}"))
        })
        .await
        .map_err(text)
        .and_then(|r| r)
    };
    let opened = match opened {
        // Stopped (Abort): what was open stays.
        _ if !boot.current(ticket) => return Err(STOPPED.into()),
        Ok(opened) => opened,
        Err(e) => {
            boot.finish(&app, ticket);
            return Err(e);
        }
    };
    {
        let state = app.state::<App>();
        let mut current = state.0.write().unwrap();
        if !boot.current(ticket) {
            return Err(STOPPED.into());
        }
        // The old session closes once the last task using it is done with it; its analysis
        // stops after the batch it is on, and a read under way ends without saving.
        if let Ok(old) = &current.session {
            old.analysis_stop.store(true, Ordering::SeqCst);
            old.fill_stop.store(true, Ordering::SeqCst);
            old.learn_stop.store(true, Ordering::SeqCst);
            old.library.stop();
        }
        *current = Current { spec: Some(spec.clone()), session: Ok(Arc::new(opened)) };
    }
    let remembered = Recent::remember(&spec);
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let _done = done;
        finish_opening(&handle, ticket);
    });
    remembered
}

/// Takes a source off the recent list.
#[tauri::command]
async fn forget_source(spec: SourceSpec) -> Result<(), String> {
    Recent::forget(&spec)
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let args: Vec<String> = std::env::args().skip(1).collect();
            app.manage(Boot::default());
            // Opening can take a while (an index to rebuild, a first fill to read): the
            // window is up meanwhile, and says how far it is.
            match sources::startup(&args) {
                Ok((spec, remember)) => {
                    app.manage(App(RwLock::new(Current { spec: Some(spec.clone()), session: Err(STARTING.into()) })));
                    let run = app.state::<Boot>().begin(app.handle(), &spec);
                    open_in_background(app.handle(), spec, remember, run);
                }
                Err(e) => {
                    app.manage(App(RwLock::new(Current { spec: None, session: Err(e) })));
                }
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || autosave_loop(handle));
            let handle = app.handle().clone();
            std::thread::spawn(move || refresh_loop(handle));
            Ok(())
        })
        // Back from another program (Capture One): show what changed there.
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Focused(true) = event {
                let app = window.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || refresh(&app));
            }
        })
        .register_asynchronous_uri_scheme_protocol("c1img", |ctx, request, responder| {
            let app = ctx.app_handle().clone();
            let path = request.uri().path().to_owned();
            tauri::async_runtime::spawn(async move { responder.respond(image_response(app, path).await) });
        })
        .invoke_handler(tauri::generate_handler![
            sources,
            pick_source,
            pick_folder,
            folders::folders_new,
            folders::folders_load,
            folders::folders_save,
            folders::folders_check_store,
            rescan,
            open_source,
            abort_open,
            app_version,
            forget_source,
            set_providers,
            status,
            startup_progress,
            query,
            position,
            positions,
            smart_counts,
            trips,
            timeline,
            session_around,
            route,
            unresolved_places,
            set_place_points,
            promote_places,
            promote_rows,
            fill_plan,
            fill_places,
            neighbour_plan,
            neighbour_apply,
            set_trip_settings,
            class_settings,
            default_class_settings,
            set_class_settings,
            preview_classes,
            edit_trips,
            map,
            area,
            place_point,
            pick_gpx,
            gpx_plan,
            gpx_apply,
            groups,
            cull::cull_group,
            cull::cull_groups,
            cull::cull_apply,
            cull::cull_revert,
            cull::rank_group,
            cull::start_ranking,
            cull::stop_ranking,
            cull::ranking_state,
            cull::cull_done,
            cull::ask_group,
            cull::ask_estimate,
            projects::project_list,
            projects::project_create,
            projects::project_update,
            projects::project_delete,
            projects::project_get,
            projects::project_doc,
            projects::project_edit,
            projects::project_undo,
            projects::project_redo,
            projects::project_photos,
            projects::project_add_rows,
            projects::project_pool_edit,
            projects::project_fork,
            projects::project_usage,
            projects::project_album_plan,
            projects::project_album_queue,
            projects::project_editions,
            projects::project_edition_create,
            projects::project_edition_duplicate,
            projects::project_edition_rename,
            projects::project_edition_delete,
            projects::project_edition_layout,
            edition_export::project_edition_export_plan,
            edition_export::project_edition_export_pick,
            edition_export::project_edition_export_folder,
            edition_export::project_edition_export_file,
            edition_export::project_edition_export,
            edition_export::project_edition_export_stop,
            edition_export::project_edition_export_pick_zine,
            edition_export::project_edition_export_zine,
            edition_export::project_edition_export_show,
            projects::project_edition_act,
            library::library_get,
            library::library_save_frame,
            library::library_remove_frame,
            projects::project_edition_apply_to_story,
            projects::project_edition_undo,
            projects::project_edition_redo,
            projects::project_book_photos,
            projects::project_edition_caption_to_source,
            projects::album_order,
            projects::project_promote,
            projects::project_delete_version,
            projects::project_history,
            projects::project_restore,
            projects::project_timeline,
            projects::project_session_revisions,
            projects::project_glances,
            projects::project_compare_at,
            projects::project_version_cards,
            projects::project_doc_at,
            projects::project_name_revision,
            projects::project_compare,
            projects::project_cherry_pick,
            set_hidden,
            set_album_grades,
            album_grades,
            album_grade_counts,
            hidden_rows,
            no_preview_count,
            rows_without_preview,
            preview_kind,
            hidden_of,
            set_binned,
            empty_bin,
            photo,
            collections,
            sync,
            edit,
            edit_ops,
            paste,
            missing_country_codes,
            move_place,
            set_country_codes,
            keywords,
            remap_keywords,
            undo_remap,
            remaps,
            keyword_users,
            change_collection,
            undo_collection,
            collection_changes,
            backups,
            restore_backup,
            delete_backup,
            open_backups_folder,
            look,
            analysis_state,
            fill_thumbnails,
            thumbs_state,
            open_log,
            pending,
            discard,
            resolve,
            write_plan,
            write_apply,
            autosave,
            set_autosave,
            history_enabled,
            set_history,
            settings_problem,
            selection_summary,
            photo_history,
            change_log,
            change_log_page,
            history_compare,
            growth,
            log_days,
            ai::ai_settings,
            ai::ai_thresholds,
            ai::set_ai_settings,
            ai::set_ai_key,
            ai::ai_model_download,
            ai::ai_model_download_stop,
            ai::ai_learn,
            ai::ai_learn_stop,
            ai::ai_learn_state,
            ai::ai_prompt,
            ai::ai_estimate,
            ai::start_describe,
            ai::stop_describe,
            ai::describe_state,
            ai::suggestions,
            ai::suggestion,
            ai::accept_suggestions,
            ai::set_suggestion_status,
            ai::ai_reviews,
            ai::delete_ai_reviews,
            ai::refine_lessons
        ])
        .build(tauri::generate_context!())
        .expect("C1 Studio failed to start")
        .run(|app, event| {
            // The process ends without dropping the session: what the source writes lazily
            // (a folder source's image records) is made durable here, or it is lost and its
            // thumbnails made again at the next start.
            if let tauri::RunEvent::Exit = event
                && let Ok(s) = app.state::<App>().session()
            {
                let _ = s.source.flush();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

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
    use c1index::group_places;
    use c1model::{AssetId, EditInfo, Exif, FileInfo, ImageRef, PhotoId, SourceId};

    #[test]
    fn an_open_waits_only_for_earlier_opens_of_its_source() {
        let spec = |location: &str| SourceSpec { provider: "capture-one".into(), location: location.into() };
        let runs = OpenRuns::default();
        let (none, first) = runs.begin(&spec("a"));
        assert!(none.is_empty());
        // Another source need not wait.
        let (none, _other) = runs.begin(&spec("b"));
        assert!(none.is_empty());
        let (before, _second) = runs.begin(&spec("a"));
        assert_eq!(before.len(), 1);
        // Asked to stop, it stops waiting.
        let ctl = OpenControl::default();
        ctl.stop();
        assert!(let_go(&before, &ctl).unwrap_err().is::<c1index::Stopped>());
        // Once the first is done, there is nothing to wait for, and it is forgotten.
        drop(first);
        assert!(let_go(&before, &OpenControl::default()).is_ok());
        let (before, _third) = runs.begin(&spec("a"));
        assert_eq!(before.len(), 1, "only the second is still under way");
    }

    #[test]
    fn settings_read_whatever_build_wrote_them() {
        let old: Settings = serde_json::from_str(r#"{"autosave":true}"#).unwrap();
        assert!(old.autosave && old.history.is_none());
        let none: Settings = serde_json::from_str("{}").unwrap();
        assert!(!none.autosave && none.history.is_none());
        let off: Settings = serde_json::from_str(r#"{"autosave":false,"history":false}"#).unwrap();
        assert_eq!(off.history, Some(false));
        // History is no longer written: the library keeps it.
        let json = serde_json::to_string(&Settings { autosave: true, history: None }).unwrap();
        assert_eq!(json, r#"{"autosave":true}"#);
    }

    #[test]
    fn settings_are_written_whole_and_an_unreadable_file_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert!(read_settings(&path).1.is_none(), "none yet is no problem");
        write_settings(&path, &Settings { autosave: true, history: None }).unwrap();
        assert!(!dir.path().join("settings.json.tmp").exists());
        let (read, problem) = read_settings(&path);
        assert!(read.autosave && problem.is_none());

        std::fs::write(&path, br#"{"autosave": tr"#).unwrap();
        let (read, problem) = read_settings(&path);
        assert!(!read.autosave);
        assert!(problem.is_some_and(|p| p.contains("unreadable")));
        assert_eq!(std::fs::read(dir.path().join("settings.json.bad")).unwrap(), br#"{"autosave": tr"#);
        assert!(!path.exists());
    }

    fn photo(n: u32, keywords: &[&str], city: Option<&str>) -> Photo {
        Photo {
            id: PhotoId::new(&SourceId("t".into()), n.to_string()),
            asset: AssetId(n.to_string()),
            variant_index: 0,
            file: FileInfo::default(),
            captured_at: None,
            imported_at: None,
            exif: Exif::default(),
            rating: Some(n as u8),
            color: None,
            keywords: keywords.iter().map(|k| KeywordPath::from_pipe(k)).collect(),
            iptc: Iptc::default(),
            place: Place { city: city.map(str::to_owned), country: Some("Poland".into()), ..Place::default() },
            geo: None,
            collections: vec![],
            edit: EditInfo::default(),
            trashed: false,
        }
    }

    fn fields(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn pasting_takes_only_the_chosen_fields() {
        let from = photo(4, &["street"], Some("Kraków"));
        let to = Photo { place: Place { country: Some("Japan".into()), ..Place::default() }, ..photo(1, &[], None) };
        let ops = paste_ops(&from, &fields(&["rating", "city"]), &to, false).unwrap();
        assert_eq!(ops.len(), 2);
        assert!(matches!(ops[0], Op::SetRating { value: Some(4), .. }));
        let Op::SetPlace { value, .. } = &ops[1] else { panic!("{ops:?}") };
        // The city comes over; their country stays.
        assert_eq!((value.city.as_deref(), value.country.as_deref()), (Some("Kraków"), Some("Japan")));
        // Copying an empty field clears it.
        let ops = paste_ops(&photo(4, &[], None), &fields(&["city"]), &photo(1, &[], Some("Oslo")), false).unwrap();
        let Op::SetPlace { value, .. } = &ops[0] else { panic!("{ops:?}") };
        assert_eq!(value.city, None);
    }

    #[test]
    fn pasting_a_location_onto_its_own_source_changes_nothing() {
        let all = ["country", "country_code", "state", "city", "location", "geo"];
        let from = Photo { geo: Some(geo_point(50.06, 19.94).unwrap()), ..photo(1, &[], Some("Kraków")) };
        // The source among the targets: no place change (the library skips the same GPS).
        let own = paste_ops(&from, &fields(&all), &from, false).unwrap();
        assert!(own.iter().all(|op| matches!(op, Op::SetGeo { base, value } if base == value)));
        // Another photo gets the place and the GPS.
        let ops = paste_ops(&from, &fields(&all), &photo(2, &[], None), false).unwrap();
        assert!(ops.iter().any(|op| matches!(op, Op::SetGeo { value: Some(_), .. })));
        assert!(
            ops.iter().any(|op| matches!(op, Op::SetPlace { value, .. } if value.city.as_deref() == Some("Kraków")))
        );
    }

    #[test]
    fn places_group_whole_and_most_used_first() {
        let city = |c: Option<&str>| photo(1, &[], c).place;
        let groups = group_places(vec![
            (1, city(Some("Kraków"))),
            (2, Place::default()),
            (3, city(Some("Kraków"))),
            (4, city(None)),
            // Only spaces: no location, as the index has it.
            (5, Place { city: Some("  ".into()), ..Place::default() }),
            (6, city(Some("Kraków"))),
        ]);
        let shape: Vec<_> =
            groups.iter().map(|(p, rows)| (p.city.as_deref(), p.country.as_deref(), rows.clone())).collect();
        assert_eq!(shape[0], (Some("Kraków"), Some("Poland"), vec![1, 3, 6]));
        assert_eq!(groups.len(), 3);
        assert!(groups.iter().any(|(p, rows)| *p == Place::default() && rows == &[2, 5]));
    }

    #[test]
    fn keywords_are_added_or_made_the_same() {
        let from = photo(1, &["street", "city|night"], None);
        let to = photo(2, &["street", "b&w"], None);
        let add = paste_ops(&from, &fields(&["keywords"]), &to, false).unwrap();
        assert!(matches!(&add[..], [Op::AddKeywords { .. }]));
        let exact = paste_ops(&from, &fields(&["keywords_exact"]), &to, false).unwrap();
        // The removal first: the adds after it put back anything it takes under it.
        let [Op::RemoveKeywords { paths: gone }, Op::AddKeywords { paths: added }] = &exact[..] else {
            panic!("{exact:?}")
        };
        assert_eq!(gone, &[KeywordPath::from_pipe("b&w")]);
        assert_eq!(added.len(), 2);
        assert!(paste_ops(&from, &fields(&["albums"]), &to, false).is_err());
    }

    #[test]
    fn filling_keeps_what_the_target_has() {
        let from =
            Photo { geo: Some(geo_point(50.0, 19.9).unwrap()), ..photo(4, &["street", "night"], Some("Kraków")) };
        let to =
            Photo { place: Place { city: Some("Oslo".into()), ..Place::default() }, ..photo(1, &["street"], None) };
        let all = fields(&["rating", "color", "keywords_exact", "city", "country", "geo"]);
        let ops = paste_ops(&from, &all, &to, true).unwrap();
        // Their rating stays; the colour is empty on both; keywords only gain.
        let [Op::AddKeywords { paths }, Op::SetGeo { value: Some(_), .. }, Op::SetPlace { value, .. }] = &ops[..]
        else {
            panic!("{ops:?}")
        };
        assert_eq!(paths, &[KeywordPath::from_pipe("night")]);
        assert_eq!((value.city.as_deref(), value.country.as_deref()), (Some("Oslo"), Some("Poland")));
        // An unrated target takes the rating; an empty source never clears.
        let unrated = Photo { rating: None, ..to.clone() };
        assert!(matches!(
            paste_ops(&from, &fields(&["rating"]), &unrated, true).unwrap()[..],
            [Op::SetRating { value: Some(4), .. }]
        ));
        assert!(paste_ops(&photo(4, &[], None), &fields(&["city", "geo"]), &to, true).unwrap().is_empty());
    }

    #[test]
    fn a_moved_place_takes_the_new_levels_and_keeps_the_ones_below() {
        let krakow = Place {
            country: Some("Poland".into()),
            city: Some("Krakow".into()),
            location: Some("Rynek".into()),
            country_code: Some("PL".into()),
            ..Place::default()
        };
        // Poland|—|Krakow joins Poland|Malopolska|Kraków: the state is set, Rynek stays.
        let moved = moved_place(&krakow, &place_levels("Poland|Malopolska|Kraków"), None);
        assert_eq!(moved.state.as_deref(), Some("Malopolska"));
        assert_eq!(moved.city.as_deref(), Some("Kraków"));
        assert_eq!(moved.location.as_deref(), Some("Rynek"));
        assert_eq!(moved.country_code.as_deref(), Some("PL"));
        // A country renamed with its code.
        let usa = Place { country: Some("USA".into()), city: Some("New York".into()), ..Place::default() };
        let renamed = moved_place(&usa, &place_levels("United States"), Some("us"));
        assert_eq!((renamed.country.as_deref(), renamed.country_code.as_deref()), (Some("United States"), Some("US")));
        assert_eq!(renamed.city.as_deref(), Some("New York"));
        // Into a place with no state: the state goes.
        let into = moved_place(&moved, &place_levels("Poland|—|Kraków"), None);
        assert_eq!(into.state, None);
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

    #[test]
    fn a_flag_is_lowered_even_when_its_work_panics() {
        let flag = AtomicBool::new(true);
        let result = std::panic::catch_unwind(|| {
            let _done = Lowers(&flag);
            panic!("work fell over");
        });
        assert!(result.is_err());
        assert!(!flag.load(Ordering::SeqCst));
    }

    #[test]
    fn typed_place_fields_are_cleaned() {
        let edit = Edit::Place(BTreeMap::from([("country_code".into(), " pl ".into()), ("city".into(), "  ".into())]));
        let Op::SetPlace { value, .. } = op_for(&edit, &photo(1, &[], Some("Oslo"))).unwrap() else { panic!() };
        assert_eq!((value.country_code.as_deref(), value.city), (Some("PL"), None));
        assert!(op_for(&Edit::Geo(Some([91.0, 0.0])), &photo(1, &[], None)).is_err());
    }

    fn queued(photo: &str, op: Op) -> PendingEdit {
        let change = Change { photo: PhotoId::new(&SourceId("t".into()), photo), op };
        PendingEdit {
            key: format!("{photo}/{:?}", change.op),
            row: None,
            name: None,
            pending: c1index::Pending { change, at: 0, theirs: None },
        }
    }

    fn rating(value: u8) -> Op {
        Op::SetRating { base: None, value: Some(value) }
    }

    fn keys(edits: &[PendingEdit]) -> Vec<&str> {
        edits.iter().map(|p| p.key.as_str()).collect()
    }

    #[test]
    fn match_plan_keeps_queue_order_and_matches_whole_changes() {
        let ready = vec![
            queued("1", rating(1)),
            queued("2", rating(2)),
            queued("2", Op::SetColor { base: None, value: None }),
            queued("3", rating(3)),
        ];
        let change = |i: usize| ready[i].pending.change.clone();
        let plan = c1model::ApplyPlan {
            // Out of queue order, and one change the queue does not hold: same photo, other value.
            apply: vec![change(2), change(0), queued("2", rating(5)).pending.change],
            no_ops: vec![change(1)],
            conflicts: vec![
                c1model::Conflict { change: change(3), current: "deleted".into() },
                c1model::Conflict { change: queued("4", rating(4)).pending.change, current: "gone".into() },
            ],
            ..Default::default()
        };
        let m = match_plan(&ready, &plan);
        assert_eq!(keys(&m.apply), [&ready[0].key, &ready[2].key]);
        assert_eq!(keys(&m.unchanged), [&ready[1].key]);
        assert_eq!(m.blocked.len(), 1);
        assert_eq!((m.blocked[0].0.key.as_str(), m.blocked[0].1.as_str()), (ready[3].key.as_str(), "deleted"));
    }

    /// Three edits on each of 40,000 photos (the author, a rating and a colour on all of
    /// them), planned in reverse: scanning the queue for each change took minutes, this
    /// must take a moment. The bound is loose enough for a slow debug build.
    #[test]
    fn match_plan_handles_edits_on_every_photo() {
        let ops = |i: usize| {
            let author = Iptc { creator: Some(format!("author {i}")), ..Default::default() };
            [
                rating(1),
                Op::SetColor { base: None, value: Some(ColorLabel::Red) },
                Op::SetIptc { base: Iptc::default(), value: author },
            ]
        };
        let ready: Vec<_> = (0..40_000).flat_map(|i| ops(i).map(|op| queued(&i.to_string(), op))).collect();
        let mut changes: Vec<_> = ready.iter().map(|p| p.pending.change.clone()).collect();
        changes.reverse();
        let mut plan = c1model::ApplyPlan::default();
        for (i, change) in changes.into_iter().enumerate() {
            match i % 3 {
                0 => plan.apply.push(change),
                1 => plan.no_ops.push(change),
                _ => plan.conflicts.push(c1model::Conflict { change, current: "x".into() }),
            }
        }
        let started = Instant::now();
        let m = match_plan(&ready, &plan);
        assert!(started.elapsed() < Duration::from_secs(20), "took {:?}", started.elapsed());
        assert_eq!((m.apply.len(), m.unchanged.len(), m.blocked.len()), (40_000, 40_000, 40_000));
        // In queue order, though planned in reverse.
        let at: HashMap<&str, usize> = ready.iter().enumerate().map(|(i, p)| (p.key.as_str(), i)).collect();
        assert!(m.apply.windows(2).all(|w| at[w[0].key.as_str()] < at[w[1].key.as_str()]));
    }
}
