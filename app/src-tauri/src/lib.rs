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

use opening::{APP_VERSION, Finish, FinishOnDrop, FinishesOnDrop, OpenRuns, open_in_background, report_progress};
use thumbs::{count_missing, count_no_preview, image_response, start_fill};
use writes::{AutosaveState, autosave_loop};

mod ai;
mod cull;
mod edition_export;
mod edits;
mod events;
mod folders;
mod geo;
mod library;
mod opening;
mod projects;
mod sources;
mod thumbs;
mod turns;
mod writes;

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

/// One open of a source, from [`Boot::begin`] until its thread is done with the library.
struct OpenRun {
    /// Tells this open from a newer one.
    ticket: u64,
    ctl: OpenControl,
    /// Earlier opens of the same source still under way: see [`opening::let_go`].
    before: Vec<Arc<Finish>>,
    done: FinishesOnDrop,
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

/// Opens the events log in the system's text viewer.
#[tauri::command]
async fn open_log(app: State<'_, App>) -> Result<(), String> {
    let s = app.session()?;
    s.log.open().map_err(|e| format!("Could not open {}: {e}", s.log.path().display()))
}

/// An error the window showed (the footer, a window's own place, or one uncaught), for the
/// events log: `place` is the tab or window, `action` the call that failed when known.
/// The only way the window's errors reach the log. The same error again within a few
/// seconds is counted rather than written; with no source open there is no log to write to.
#[tauri::command]
async fn log_error(
    app: State<'_, App>,
    place: String,
    action: Option<String>,
    text: String,
    details: Option<Vec<String>>,
) -> Result<(), String> {
    let Ok(s) = app.session() else { return Ok(()) };
    let mut lines = text.lines().map(str::trim_end).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("(no message)");
    let line = match action.as_deref().filter(|a| !a.is_empty()) {
        Some(action) => format!("Error in {place}, {action}: {first}"),
        None => format!("Error in {place}: {first}"),
    };
    let more: Vec<String> = lines.map(str::to_owned).chain(details.unwrap_or_default()).collect();
    if s.log.error(&line, &more) == events::Logged::CountedFirst {
        // The count is written once the repeats stop.
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(events::REPEAT_WITHIN);
                if s.log.settle() {
                    break;
                }
            }
        });
    }
    Ok(())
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
    blocking(app, move |s| s.library.set_class_settings(&settings)).await
}

/// How many photos these settings would put in each class, without applying them.
#[tauri::command]
async fn preview_classes(
    app: State<'_, App>,
    settings: c1analysis::ClassSettings,
) -> Result<c1index::ClassPreview, String> {
    blocking(app, move |s| s.library.preview_classes(&settings)).await
}

fn text_of(e: anyhow::Error) -> String {
    format!("{e:#}")
}

/// Runs `work` on the open session off the async runtime: a change waits for the disk.
pub(crate) async fn blocking<T: Send + 'static>(
    app: State<'_, App>,
    work: impl FnOnce(&Session) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let s: Arc<Session> = app.session()?;
    tauri::async_runtime::spawn_blocking(move || work(&s).map_err(text_of)).await.map_err(|e| e.to_string())?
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
    app.session()?.library.query(&filter, &options).map_err(text_of)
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
    app.session()?.library.position(&filter, &options, row).map_err(text_of)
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
    app.session()?.library.positions(&filter, &options, &rows).map_err(text_of)
}

/// Smart album id → how many photos it holds under `filter` (its album pick aside).
#[tauri::command]
async fn smart_counts(app: State<'_, App>, filter: Filter) -> Result<Vec<(String, u64)>, String> {
    app.session()?.library.smart_counts(&filter).map_err(text_of)
}

/// The trips, each counted under `filter` (its own trip aside), and the trip settings.
#[tauri::command]
async fn trips(app: State<'_, App>, filter: Filter) -> Result<c1index::TripList, String> {
    app.session()?.library.trips(&filter).map_err(text_of)
}

/// Photos per day under `filter`: (local midnight in ms, count), in date order.
#[tauri::command]
async fn timeline(app: State<'_, App>, filter: Filter) -> Result<Vec<(i64, usize)>, String> {
    app.session()?.library.timeline(&filter).map_err(text_of)
}

/// The span of the shoot the photo at `row` is part of: no two photos more than `gap_ms` apart.
#[tauri::command]
async fn session_around(app: State<'_, App>, row: u64, gap_ms: i64) -> Result<Option<c1index::TimeRange>, String> {
    app.session()?.library.session_around(row, gap_ms).map_err(text_of)
}

/// The photos `filter` selects that have a position, in the order they were taken.
#[tauri::command]
async fn route(app: State<'_, App>, filter: Filter) -> Result<Vec<c1index::RoutePoint>, String> {
    app.session()?.library.route(&filter).map_err(text_of)
}

#[tauri::command]
async fn set_trip_settings(app: State<'_, App>, settings: c1index::trips::TripSettings) -> Result<(), String> {
    app.session()?.library.set_trip_settings(&settings).map_err(text_of)
}

/// Renames, keeps, merges, splits, dismisses or makes a trip; returns the trip to select.
#[tauri::command]
async fn edit_trips(app: State<'_, App>, edit: c1index::trips::TripEdit) -> Result<Option<u64>, String> {
    app.session()?.library.edit_trips(edit).map_err(text_of)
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
    blocking(app, move |s| s.library.set_hidden(&rows, hidden)).await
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
    blocking(app, move |s| s.library.set_album_grades(&album, &grades)).await
}

/// How many of the photos `filter` selects are not graded in `album`, and how many have
/// each grade there: `[none, 1, 2, 3, 4, 5]`, for the Grade row's counts.
#[tauri::command]
async fn album_grade_counts(app: State<'_, App>, filter: Filter, album: String) -> Result<[u64; 6], String> {
    blocking(app, move |s| s.library.album_grade_counts(&filter, &album)).await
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
    .map_err(|e: anyhow::Error| text_of(e))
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
    let mut going = s.library.bin_photos().map_err(text_of)?;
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
    s.library.emptied(&report.removed).map_err(text_of)?;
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
        s.library.sync_with(s.source.as_ref(), origin, &mut |step| boot.sync_step(app, step)).map_err(text_of)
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
            opening::sources,
            opening::pick_source,
            opening::pick_folder,
            folders::folders_new,
            folders::folders_load,
            folders::folders_save,
            folders::folders_check_store,
            opening::rescan,
            opening::open_source,
            opening::abort_open,
            opening::app_version,
            opening::forget_source,
            opening::set_providers,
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
            geo::unresolved_places,
            geo::set_place_points,
            geo::promote_places,
            geo::promote_rows,
            geo::fill_plan,
            geo::fill_places,
            geo::neighbour_plan,
            geo::neighbour_apply,
            set_trip_settings,
            class_settings,
            default_class_settings,
            set_class_settings,
            preview_classes,
            edit_trips,
            geo::map,
            geo::area,
            geo::place_point,
            geo::pick_gpx,
            geo::gpx_plan,
            geo::gpx_apply,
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
            edition_export::fonts,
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
            projects::project_name_revision,
            projects::project_compare,
            projects::project_cherry_pick,
            set_hidden,
            set_album_grades,
            album_grades,
            album_grade_counts,
            hidden_rows,
            thumbs::no_preview_count,
            thumbs::rows_without_preview,
            thumbs::preview_kind,
            hidden_of,
            set_binned,
            empty_bin,
            photo,
            collections,
            sync,
            edits::edit,
            edits::edit_ops,
            edits::paste,
            geo::missing_country_codes,
            geo::move_place,
            geo::set_country_codes,
            edits::keywords,
            edits::remap_keywords,
            edits::undo_remap,
            edits::remaps,
            edits::keyword_users,
            edits::change_collection,
            edits::undo_collection,
            edits::collection_changes,
            writes::backups,
            writes::restore_backup,
            writes::delete_backup,
            writes::open_backups_folder,
            look,
            analysis_state,
            thumbs::fill_thumbnails,
            thumbs::thumbs_state,
            open_log,
            log_error,
            writes::pending,
            writes::discard,
            writes::resolve,
            writes::write_plan,
            writes::write_apply,
            writes::autosave,
            writes::set_autosave,
            writes::history_enabled,
            writes::set_history,
            writes::settings_problem,
            edits::selection_summary,
            photo_history,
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
}
