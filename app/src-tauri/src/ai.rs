//! Describing photos with a vision model (stage 5), or locating them: the run in the
//! background, its cost up front, the API key, and accepting or rejecting what was
//! suggested. A run is for one [`Task`]; describing and locating share the machinery but
//! keep their suggestions apart.

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use c1ai::agy::{self, Agy};
use c1ai::alike::{self, Examples};
use c1ai::claude::{self, Claude};
use c1ai::claude_code::{self, ClaudeCode};
use c1ai::keys::{self, ANTHROPIC};
use c1ai::models::SIGLIP2;
use c1ai::siglip::{self, Embedder, Least, Siglip};
use c1ai::{
    AiError, Brief, Failed, Fields, Language, LeftOut, PhotoRequest, Progress, SheetRequest, Step, Task,
    VisionProvider, Vocabulary,
};
use c1index::ai::{Entry, Status};
use c1index::{Accept, Accepted, Filter, QueryOptions, Sort};
use c1model::{ImageRef, ImageTier, KeywordPath, Photo, PhotoId, Place};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{App, Lowers, Session, is_current, text};

/// How a model is reached: Claude through the API with a key, billed per token; Claude
/// Code signed in with a Claude plan, counted against the plan's limits; or Gemini
/// through agy, counted against the Google account's quota; or a small model run on this
/// computer, which costs nothing and suggests keywords only.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Access {
    #[default]
    Api,
    Plan,
    Gemini,
    Local,
}

/// The image a model is sent of each photo.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum AiImage {
    /// The source's thumbnail: for Capture One its own render of the edits, about 450 by
    /// 300, so the colours are the ones the user sees there.
    #[default]
    Thumb,
    /// The preview, up to [`claude::LONG_EDGE`]: more detail, but for Capture One its
    /// colours are matched here and can be off.
    Preview,
}

/// What the user chose for describing photos, kept per catalog in `ai.json`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AiSettings {
    pub(crate) access: Access,
    pub(crate) model: String,
    language: Language,
    /// `low`, `medium`, `high`.
    pub(crate) effort: String,
    /// Photos described at once.
    parallel: usize,
    /// What a description holds.
    fields: Fields,
    /// The user's own instructions in place of [`c1ai::INSTRUCTIONS`].
    instructions: Option<String>,
    /// Lessons drawn from the user's corrections (Refine in the AI tab), or written by hand:
    /// they follow the instructions.
    lessons: Option<String>,
    /// When the lessons last changed, Unix ms: corrections made before are what they came from.
    lessons_at: Option<i64>,
    /// A place level (or position) guessed at least this likely (%) is ticked in the review
    /// where the photo has none.
    place_tick: u8,
    /// The Gemini model agy is asked for.
    pub(crate) gemini_model: String,
    /// Gemini gets contact sheets of up to 36 photos rather than one photo per call.
    sheets: bool,
    /// The image sent of each photo, alone or on a sheet.
    image: AiImage,
    /// Keywords not offered to the model, nor matched in its answers.
    left_out: LeftOut,
    /// How photos are located.
    locate: LocateSettings,
    /// The local model suggests a keyword it scores at least this (%) by itself,
    local_threshold: f32,
    /// ... or one with at least this share (%) of the say of the photos that look alike
    /// among those keyworded already.
    local_share: f32,
}

impl AiSettings {
    fn least(&self) -> Least {
        Least { score: self.local_threshold, share: self.local_share }
    }
}

/// What the user chose for locating photos.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct LocateSettings {
    /// Photos with a position of their own taken this many minutes either side of one
    /// being located are told of as clues.
    window_minutes: i64,
    /// A position found from a landmark at least this likely (%), within
    /// 0.5 km, is offered as the photo's own rather than approximate.
    precise: u8,
    /// Photos taken one after another at one place go together, a call per scene.
    group: bool,
    /// ... at most this many minutes apart,
    group_gap_minutes: i64,
    /// ... a scene spanning at most this many minutes,
    group_span_minutes: i64,
    /// ... and at most this many of a scene's photos sent, on one sheet.
    group_max: usize,
}

impl Default for LocateSettings {
    fn default() -> Self {
        LocateSettings {
            window_minutes: c1index::library::LOCATE_WINDOW_MINUTES,
            precise: 90,
            group: true,
            group_gap_minutes: 10,
            group_span_minutes: 60,
            group_max: c1image::SCENE_COLUMNS * c1image::SCENE_COLUMNS,
        }
    }
}

impl AiSettings {
    /// How many calls a run makes at once.
    pub(crate) fn workers(&self) -> usize {
        self.parallel.clamp(1, 8)
    }
}

impl Default for AiSettings {
    fn default() -> Self {
        AiSettings {
            access: Access::Api,
            model: claude::DEFAULT_MODEL.into(),
            language: Language::En,
            effort: "low".into(),
            parallel: 4,
            fields: Fields::default(),
            instructions: None,
            lessons: None,
            lessons_at: None,
            place_tick: 80,
            gemini_model: agy::DEFAULT_MODEL.into(),
            sheets: false,
            image: AiImage::Thumb,
            left_out: LeftOut::default(),
            locate: LocateSettings::default(),
            local_threshold: siglip::DEFAULT_THRESHOLD,
            local_share: alike::DEFAULT_SHARE,
        }
    }
}

fn settings_path(s: &Session) -> PathBuf {
    s.settings_path.with_file_name("ai.json")
}

pub(crate) fn load_settings(s: &Session) -> AiSettings {
    std::fs::read(settings_path(s)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// How far a run has got, for the footer and the AI tab.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct DescribeState {
    /// What the run is for: describing or locating.
    task: Task,
    running: bool,
    done: usize,
    total: usize,
    failed: usize,
    /// Of those done, the photos a locating run's answers placed nowhere.
    unplaced: usize,
    /// The photos being described now.
    working: Vec<u64>,
    /// When the run started, Unix ms: with `done`, how long the rest will take.
    started: i64,
    /// US dollars spent by this run.
    cost: f64,
    /// Why the run stopped early (no key, a refused key), or the last photo's failure.
    error: Option<String>,
    /// Photos go as contact sheets, a call each.
    sheets: bool,
    /// Calls made and to make: one per photo, or one per contact sheet.
    calls_done: usize,
    calls_total: usize,
    /// The calls under way, in the order they began.
    units: Vec<UnitView>,
    /// What the run did, oldest first, at most [`LOG_LINES`]; kept after the run ends and
    /// cleared when the next one starts.
    log: Vec<LogLine>,
}

/// A call under way: one photo, or a contact sheet of several.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct UnitView {
    /// From 1, in the run's order: a sheet's number.
    call: usize,
    rows: Vec<u64>,
    sheet: bool,
    /// `preparing` (its image being made), `waiting` (sent, the answer awaited) or
    /// `retrying` (a try failed in a way that may pass; another follows after a pause).
    phase: &'static str,
    /// When it entered the phase, Unix ms.
    since: i64,
    /// When the call began, Unix ms.
    began: i64,
    /// The try under way, from 1; 0 while preparing.
    attempt: u32,
    /// Why it is trying again.
    note: Option<String>,
}

/// A line of what a run did.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct LogLine {
    /// Unix ms.
    at: i64,
    /// The call it is about; 0 for the run as a whole.
    call: usize,
    /// False for a failure, or a try that failed.
    ok: bool,
    text: String,
}

/// Lines a run's log keeps.
const LOG_LINES: usize = 200;

/// Contact sheets kept to look at: those of the calls under way and the last few before.
const SHEETS_KEPT: usize = 8;

impl DescribeState {
    fn note(&mut self, call: usize, ok: bool, text: String) {
        self.log.push(LogLine { at: now(), call, ok, text });
        if self.log.len() > LOG_LINES {
            self.log.drain(..self.log.len() - LOG_LINES);
        }
    }

    fn unit(&mut self, call: usize) -> Option<&mut UnitView> {
        self.units.iter_mut().find(|u| u.call == call)
    }
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// How the log names a call: "Sheet 2", "Photo 7".
fn call_name(call: usize, sheet: bool) -> String {
    format!("{} {call}", if sheet { "Sheet" } else { "Photo" })
}

/// Shows the run's state where it is looked at: the AI tab and the footer. Sent under
/// the lock, so states from the run's threads arrive in the order they were made.
fn publish(app: &AppHandle, s: &Arc<Session>) {
    let state = lock(&s.describe);
    if is_current(app, s) {
        let _ = app.emit("describe", state.clone());
    }
}

/// Hears how call `call` goes and keeps its phase and the log up to date. A photo's call
/// is logged only when it is tried again: one line per photo would bury the rest.
fn progress_for(app: &AppHandle, s: &Arc<Session>, call: usize, sheet: bool) -> Progress {
    let (app, s) = (app.clone(), Arc::clone(s));
    Arc::new(move |step| {
        {
            let mut st = lock(&s.describe);
            let name = call_name(call, sheet);
            match step {
                Step::Sent { attempt } => {
                    if let Some(unit) = st.unit(call) {
                        unit.phase = "waiting";
                        unit.since = now();
                        unit.attempt = attempt;
                    }
                    if attempt > 1 {
                        st.note(call, true, format!("{name}: sent again, try {attempt}"));
                    } else if sheet {
                        st.note(call, true, format!("{name}: sent"));
                    }
                }
                Step::Retrying { attempt, of, why } => {
                    let note = format!("try {attempt} of {of} failed: {why}");
                    if let Some(unit) = st.unit(call) {
                        unit.phase = "retrying";
                        unit.since = now();
                        unit.note = Some(note.clone());
                    }
                    st.note(call, false, format!("{name}: {note}; trying again"));
                }
            }
        }
        publish(&app, &s);
    })
}

#[derive(Serialize)]
pub(crate) struct ModelView {
    id: String,
    name: String,
    input: f64,
    output: f64,
}

/// agy as a Gemini run would use it: whether it is there, and its Gemini models.
struct GeminiView {
    installed: bool,
    models: Vec<(String, String)>,
    /// Why its models could not be listed (offline, not signed in).
    error: Option<String>,
}

/// Claude Code as a plan run would use it.
#[derive(Serialize)]
pub(crate) struct PlanView {
    installed: bool,
    #[serde(flatten)]
    status: claude_code::Status,
    /// Why the status could not be read.
    error: Option<String>,
}

fn plan_view() -> PlanView {
    let Some(program) = claude_code::find() else {
        return PlanView { installed: false, status: Default::default(), error: None };
    };
    match claude_code::status(&program) {
        Ok(status) => PlanView { installed: true, status, error: None },
        Err(e) => PlanView { installed: true, status: Default::default(), error: Some(e.to_string()) },
    }
}

/// The local model's files: there or not, and how a download of them goes.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct LocalView {
    name: &'static str,
    installed: bool,
    /// The whole download, in bytes.
    size: u64,
    /// The folder it is kept in.
    folder: String,
    downloading: bool,
    /// Bytes there so far, while downloading.
    done: u64,
    /// Why the last download ended early.
    error: Option<String>,
}

/// The folder models are kept in, shared by every catalog.
pub(crate) fn models_root() -> PathBuf {
    c1model::provider::data_root().join("models")
}

/// A download under way, or the last one's end. One at a time, whatever the catalog open.
#[derive(Default)]
struct Download {
    running: bool,
    done: u64,
    error: Option<String>,
}

static DOWNLOAD: Mutex<Download> = Mutex::new(Download { running: false, done: 0, error: None });
static DOWNLOAD_STOP: AtomicBool = AtomicBool::new(false);

fn local_view() -> LocalView {
    let root = models_root();
    let download = lock(&DOWNLOAD);
    LocalView {
        name: SIGLIP2.name,
        installed: !download.running && SIGLIP2.installed(&root),
        size: SIGLIP2.size(),
        folder: SIGLIP2.dir(&root).display().to_string(),
        downloading: download.running,
        done: download.done,
        error: download.error.clone(),
    }
}

/// Fetches the local model's files in the background: `model-download` tells how far it
/// has got, and its end. Nothing is fetched unless the user asks here.
#[tauri::command]
pub(crate) async fn ai_model_download(app: AppHandle) -> Result<LocalView, String> {
    {
        let mut download = lock(&DOWNLOAD);
        if download.running {
            return Err("The model is being downloaded already".into());
        }
        *download = Download { running: true, ..Default::default() };
    }
    DOWNLOAD_STOP.store(false, Ordering::SeqCst);
    std::thread::spawn(move || {
        let root = models_root();
        // A megabyte at a time comes in: told a few times a second at most.
        let told = Mutex::new(std::time::Instant::now());
        let outcome = SIGLIP2.download(&root, &DOWNLOAD_STOP, &|done, _| {
            lock(&DOWNLOAD).done = done;
            let mut told = lock(&told);
            if told.elapsed().as_millis() >= 250 {
                *told = std::time::Instant::now();
                let _ = app.emit("model-download", local_view());
            }
        });
        {
            let mut download = lock(&DOWNLOAD);
            download.running = false;
            download.error = match outcome {
                Ok(()) | Err(AiError::Stopped) => None,
                Err(e) => Some(e.to_string()),
            };
        }
        let _ = app.emit("model-download", local_view());
    });
    Ok(local_view())
}

/// Ends the download; the files fetched whole stay, so the next one goes on from there.
#[tauri::command]
pub(crate) fn ai_model_download_stop() -> LocalView {
    DOWNLOAD_STOP.store(true, Ordering::SeqCst);
    local_view()
}

/// How far the local model has got with the photos keyworded by hand, which it learns
/// keywords from.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct LearnState {
    running: bool,
    /// Photos looked at in this pass, of `total` it set out to.
    done: usize,
    total: usize,
    /// Photos with no image to look at.
    failed: usize,
    /// Keyworded photos it has looked at, of `keyworded` in the library.
    examples: usize,
    keyworded: usize,
    /// Why the last pass ended early.
    error: Option<String>,
}

/// The long edge a photo is looked at by: the model takes 224 pixels a side.
const LEARN_EDGE: u32 = 512;

/// Every keyworded photo, with its keywords as pipe paths.
fn keyworded(s: &Session) -> anyhow::Result<Vec<(PhotoId, Vec<String>)>> {
    let options = QueryOptions { sort: Sort::Row, ..QueryOptions::default() };
    let rows = s.library.query(&Filter::default(), &options)?.rows;
    let mut out = Vec::new();
    s.library.photos(&rows, |_, photo| {
        if !photo.keywords.is_empty() {
            out.push((photo.id.clone(), photo.keywords.iter().map(KeywordPath::to_pipe).collect()));
        }
    })?;
    Ok(out)
}

/// The keyworded photos the model has looked at: what it learns keywords from.
fn examples(s: &Session) -> anyhow::Result<Examples> {
    let keywords: HashMap<String, Vec<String>> = keyworded(s)?.into_iter().map(|(id, k)| (id.key(), k)).collect();
    let mut examples = Examples::new(siglip::DIM);
    s.library.embeddings().each(|key, numbers| {
        if let Some(paths) = keywords.get(key) {
            examples.add(key, numbers, paths.iter().map(String::as_str));
        }
    })?;
    Ok(examples)
}

/// Looks at the keyworded photos not looked at yet. `report` hears how far it has got.
fn learn(s: &Session, report: &dyn Fn(LearnState)) -> anyhow::Result<()> {
    let store = s.library.embeddings();
    store.of_model(SIGLIP2.id)?;
    let known = store.keys()?;
    let keyworded = keyworded(s)?;
    let todo: Vec<&PhotoId> = keyworded.iter().map(|(id, _)| id).filter(|id| !known.contains(&id.key())).collect();
    let mut state = LearnState {
        running: true,
        total: todo.len(),
        keyworded: keyworded.len(),
        examples: keyworded.len() - todo.len(),
        ..LearnState::default()
    };
    report(state.clone());
    if todo.is_empty() {
        return Ok(());
    }
    let mut embedder = Embedder::open(&models_root())?;
    let mut batch = Vec::new();
    let mut told = std::time::Instant::now();
    let pass = || -> anyhow::Result<()> {
        for id in todo {
            if s.learn_stop.load(Ordering::SeqCst) {
                break;
            }
            match pixels(s, id, AiImage::Thumb, LEARN_EDGE) {
                Ok(Some(image)) => {
                    batch.push((id.key(), embedder.image(&image)?));
                    state.examples += 1;
                }
                Ok(None) => state.failed += 1,
                Err(e) => {
                    // The first is told of: the rest most likely fail the same way.
                    if state.failed == 0 {
                        s.log.event(&format!("Learning: no image of {} to look at: {e:#}", id.key()), &[]);
                    }
                    state.failed += 1;
                }
            }
            state.done += 1;
            // Kept as it goes: a pass stopped or cut short goes on from where it was.
            if batch.len() >= LEARN_BATCH {
                store.put(&batch)?;
                batch.clear();
            }
            if told.elapsed().as_millis() >= 500 {
                told = std::time::Instant::now();
                report(state.clone());
            }
        }
        Ok(())
    };
    // What a pass that failed had looked at is kept too.
    let outcome = pass();
    let kept = store.put(&batch);
    report(state);
    outcome.and(kept)
}

/// Embeddings written at a time: a write is flushed to disk, which costs.
const LEARN_BATCH: usize = 50;

/// The embeddings of the photos a run describes, written a batch at a time and, the
/// last ones, when the run's provider goes.
struct Kept {
    session: Arc<Session>,
    batch: Mutex<Vec<(String, Vec<f32>)>>,
}

impl Kept {
    fn add(&self, key: &str, numbers: &[f32]) {
        let mut batch = lock(&self.batch);
        batch.push((key.to_string(), numbers.to_vec()));
        if batch.len() >= LEARN_BATCH {
            self.flush(&mut batch);
        }
    }

    fn flush(&self, batch: &mut Vec<(String, Vec<f32>)>) {
        if let Err(e) = self.session.library.embeddings().put(batch) {
            self.session.log.event(&format!("Embeddings could not be kept: {e:#}"), &[]);
        }
        batch.clear();
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        let mut batch = std::mem::take(&mut *lock(&self.batch));
        self.flush(&mut batch);
    }
}

/// Where learning stands: the pass under way, or what a pass would find to do.
fn learn_view(s: &Session) -> anyhow::Result<LearnState> {
    let last = lock(&s.learn).clone();
    if s.learning.load(Ordering::SeqCst) {
        return Ok(last);
    }
    let known = s.library.embeddings().keys()?;
    let keyworded = keyworded(s)?;
    let examples = keyworded.iter().filter(|(id, _)| known.contains(&id.key())).count();
    Ok(LearnState { examples, keyworded: keyworded.len(), error: last.error, ..LearnState::default() })
}

#[tauri::command]
pub(crate) async fn ai_learn_state(app: State<'_, App>) -> Result<LearnState, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || learn_view(&s)).await.map_err(text)?.map_err(|e| format!("{e:#}"))
}

/// Has the local model look at the keyworded photos it has not looked at, in the
/// background: `learn` tells how far it has got, and its end.
#[tauri::command]
pub(crate) async fn ai_learn(app: AppHandle) -> Result<LearnState, String> {
    let s = app.state::<App>().session()?;
    if !SIGLIP2.installed(&models_root()) {
        return Err("Download the model first".into());
    }
    if s.learning.swap(true, Ordering::SeqCst) {
        return Err("The model is learning already".into());
    }
    // Said before asking, as a run does the other way round: the two can refuse each
    // other, never both start.
    if s.describing.load(Ordering::SeqCst) {
        s.learning.store(false, Ordering::SeqCst);
        return Err("An AI run is under way: learn once it is done".into());
    }
    s.learn_stop.store(false, Ordering::SeqCst);
    let starting = LearnState { running: true, ..lock(&s.learn).clone() };
    *lock(&s.learn) = LearnState { error: None, ..starting.clone() };
    let session = s.clone();
    std::thread::spawn(move || {
        let s = session;
        let _done = Lowers(&s.learning);
        let report = |state: LearnState| {
            *lock(&s.learn) = state.clone();
            if is_current(&app, &s) {
                let _ = app.emit("learn", state);
            }
        };
        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| learn(&s, &report)))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("learning from the photos failed unexpectedly")));
        let last = lock(&s.learn).clone();
        if let Err(e) = &outcome {
            s.log.event(&format!("Learning from keyworded photos failed: {e:#}"), &[]);
        }
        report(LearnState { running: false, error: outcome.err().map(|e| format!("{e:#}")), ..last });
    });
    Ok(starting)
}

/// Ends the pass; what it looked at stays, so the next one goes on from there.
#[tauri::command]
pub(crate) async fn ai_learn_stop(app: State<'_, App>) -> Result<(), String> {
    app.session()?.learn_stop.store(true, Ordering::SeqCst);
    Ok(())
}

#[derive(Serialize)]
pub(crate) struct AiView {
    settings: AiSettings,
    models: Vec<ModelView>,
    /// The key in use, masked, and where it comes from (`stored`, `environment`).
    key: Option<(String, &'static str)>,
    /// Claude Code, looked at only when the plan is chosen: it takes a second to ask.
    plan: Option<PlanView>,
    /// With Gemini chosen: whether agy is installed.
    gemini: Option<bool>,
    /// Why agy's models could not be listed.
    gemini_error: Option<String>,
    /// With the local model chosen: its files.
    local: Option<LocalView>,
    /// Whether a run can start: a key, Claude Code signed in, agy there, or the local
    /// model downloaded.
    ready: bool,
    /// Calls made in this library and what they cost in all.
    calls: u64,
    spent: f64,
    /// The instructions a run gives when the user wrote none.
    default_instructions: &'static str,
}

/// Whether Claude Code runs on a Claude plan: signed in through claude.ai. Signed in with
/// an API key or a cloud provider it is billed per token, which plan access would show
/// as free, so it does not count.
fn on_plan(status: &claude_code::Status) -> bool {
    status.logged_in && status.auth_method.as_deref() == Some("claude.ai")
}

fn view(s: &Session) -> Result<AiView, String> {
    let settings = load_settings(s);
    let key = keys::get(&ANTHROPIC).map_err(text)?;
    let plan = (settings.access == Access::Plan).then(plan_view);
    // agy is asked for its models only when Gemini is chosen: it takes a moment.
    let gemini = (settings.access == Access::Gemini).then(|| {
        let program = agy::find();
        let listed = program.as_deref().map(agy::models);
        let error = listed.as_ref().and_then(|l| l.as_ref().err()).map(|e| e.to_string());
        let models = listed.and_then(Result::ok).unwrap_or_default();
        GeminiView { installed: program.is_some(), models, error }
    });
    let local = (settings.access == Access::Local).then(local_view);
    let ready = match (&plan, &gemini, &local) {
        (Some(plan), ..) => on_plan(&plan.status),
        (_, Some(gemini), _) => gemini.installed,
        (.., Some(local)) => local.installed,
        _ => key.is_some(),
    };
    let (calls, spent) = s.library.ai_spent().map_err(text)?;
    let models = match &gemini {
        Some(g) => g
            .models
            .iter()
            .map(|(id, name)| ModelView { id: id.clone(), name: name.clone(), input: 0.0, output: 0.0 })
            .collect(),
        None if local.is_some() => {
            vec![ModelView { id: SIGLIP2.id.into(), name: SIGLIP2.name.into(), input: 0.0, output: 0.0 }]
        }
        None => claude::MODELS
            .iter()
            .map(|m| ModelView { id: m.id.into(), name: m.name.into(), input: m.input, output: m.output })
            .collect(),
    };
    Ok(AiView {
        settings,
        models,
        gemini_error: gemini.as_ref().and_then(|g| g.error.clone()),
        gemini: gemini.map(|g| g.installed),
        key: key.map(|k| (keys::masked(&k), keys::origin(&ANTHROPIC).unwrap_or("stored"))),
        plan,
        local,
        ready,
        calls,
        spent,
        default_instructions: c1ai::INSTRUCTIONS,
    })
}

/// What accepting a guess takes by default, from the settings alone: the map reads it on
/// every edit, so it asks no tool and adds up no spending.
#[derive(Serialize)]
pub(crate) struct AiThresholds {
    /// %: a place level, or position, ticked.
    place_tick: u8,
    /// %: a landmark's position taken as precise.
    precise: u8,
}

#[tauri::command]
pub(crate) async fn ai_thresholds(app: State<'_, App>) -> Result<AiThresholds, String> {
    let settings = load_settings(&*app.session()?);
    Ok(AiThresholds { place_tick: settings.place_tick, precise: settings.locate.precise })
}

#[tauri::command]
pub(crate) async fn ai_settings(app: State<'_, App>) -> Result<AiView, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || view(&s)).await.map_err(text)?
}

#[tauri::command]
pub(crate) async fn set_ai_settings(app: State<'_, App>, settings: AiSettings) -> Result<AiView, String> {
    let s = app.session()?;
    if claude::model(&settings.model).is_none() {
        return Err(format!("unknown model {}", settings.model));
    }
    if settings.gemini_model.trim().is_empty() {
        return Err("Choose a Gemini model".into());
    }
    if !settings.fields.any() {
        return Err("Pick at least one thing to describe".into());
    }
    if !claude::EFFORTS.contains(&settings.effort.as_str()) {
        return Err(format!("unknown effort {}", settings.effort));
    }
    // The default instructions, or none written, are kept as "the default": a later
    // version of them then reaches this catalog too.
    let instructions =
        settings.instructions.map(|i| i.trim().to_string()).filter(|i| !i.is_empty() && i != c1ai::INSTRUCTIONS.trim());
    let lessons = settings.lessons.map(|l| l.trim().to_string()).filter(|l| !l.is_empty());
    if lessons.as_ref().is_some_and(|l| l.chars().count() > MAX_LESSONS_TEXT) {
        return Err(format!("Lessons are limited to {MAX_LESSONS_TEXT} characters: they go into every call"));
    }
    let before = load_settings(&s);
    let lessons_at = if lessons == before.lessons { before.lessons_at } else { lessons.as_ref().map(|_| now()) };
    let locate = LocateSettings {
        window_minutes: settings.locate.window_minutes.clamp(1, 2880),
        precise: settings.locate.precise.clamp(1, 100),
        group_gap_minutes: settings.locate.group_gap_minutes.clamp(1, 240),
        group_span_minutes: settings.locate.group_span_minutes.clamp(1, 1440),
        group_max: settings.locate.group_max.clamp(1, c1image::SCENE_COLUMNS * c1image::SCENE_COLUMNS),
        ..settings.locate
    };
    let settings = AiSettings {
        parallel: settings.parallel.clamp(1, 8),
        place_tick: settings.place_tick.clamp(1, 100),
        local_threshold: settings.local_threshold.clamp(siglip::THRESHOLDS.0, siglip::THRESHOLDS.1),
        local_share: settings.local_share.clamp(alike::SHARES.0, alike::SHARES.1),
        locate,
        instructions,
        lessons,
        lessons_at,
        ..settings
    };
    std::fs::write(settings_path(&s), serde_json::to_vec_pretty(&settings).map_err(text)?).map_err(text)?;
    tauri::async_runtime::spawn_blocking(move || view(&s)).await.map_err(text)?
}

/// Stores the API key in the system keyring; an empty one removes it.
#[tauri::command]
pub(crate) async fn set_ai_key(app: State<'_, App>, key: String) -> Result<AiView, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || {
        keys::set(&ANTHROPIC, &key).map_err(text)?;
        view(&s)
    })
    .await
    .map_err(text)?
}

#[derive(Serialize)]
pub(crate) struct Estimate {
    /// Photos a run would describe.
    photos: usize,
    /// Photos left out: described already with this model and prompt.
    skipped: usize,
    /// Photos a locating run leaves out: they have a position of their own.
    positioned: usize,
    /// Scenes of more than one photo a locating run sends together.
    scenes: usize,
    /// US dollars, roughly; nothing on a plan.
    cost: f64,
    model: String,
    /// Counted against the Claude plan's (or the Google account's) limits instead.
    plan: bool,
    /// The calls it takes: one per photo, or per contact sheet.
    calls: usize,
    /// What the calls go to: "Claude", "Gemini", "Local" (this computer: no call at all).
    via: &'static str,
}

/// The instructions for a run with these settings, and the vocabulary answers are
/// checked against.
fn brief(s: &Session, settings: &AiSettings, task: Task) -> Result<(Brief, Vocabulary), String> {
    // A locating run asks for no keywords: the catalog's are not read for it.
    let keywords = match task {
        Task::Describe => s.library.vocabulary().map_err(text)?,
        Task::Locate => Vec::new(),
    };
    let (paths, withheld): (Vec<_>, Vec<_>) =
        keywords.into_iter().partition(|(path, _)| !settings.left_out.covers(path));
    let brief = Brief {
        task,
        language: settings.language,
        vocabulary: paths.iter().map(|(p, _)| p.rsplit('|').next().unwrap_or(p).to_string()).fold(
            Vec::new(),
            |mut names, n| {
                if !names.contains(&n) {
                    names.push(n);
                }
                names
            },
        ),
        fields: settings.fields,
        instructions: settings.instructions.clone(),
        lessons: settings.lessons.clone(),
    };
    let vocabulary = Vocabulary::new(paths.iter().map(|(p, n)| (p.as_str(), *n)))
        .withholding(withheld.iter().map(|(p, _)| p.as_str()));
    Ok((brief, vocabulary))
}

/// The prompt a run with the current settings would send, for the user to read.
#[derive(Serialize)]
pub(crate) struct PromptView {
    system: String,
    schema: serde_json::Value,
}

#[tauri::command]
pub(crate) async fn ai_prompt(app: State<'_, App>, task: Option<Task>) -> Result<PromptView, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || {
        let settings = load_settings(&s);
        let (brief, _) = brief(&s, &settings, task.unwrap_or_default())?;
        Ok(PromptView { system: c1ai::system_prompt(&brief), schema: c1ai::schema(&brief) })
    })
    .await
    .map_err(text)?
}

/// The provider for a run with these settings: the API with the stored key, Claude
/// Code signed in with a plan, Gemini through agy, or the model run on this computer.
fn provider(s: &Arc<Session>, settings: &AiSettings, task: Task) -> Result<Box<dyn VisionProvider>, String> {
    let (brief, vocabulary) = brief(s, settings, task)?;
    let options = options(settings, s.describe_stop.clone());
    Ok(match settings.access {
        Access::Api => Box::new(Claude::new(api_key()?, options, &brief, vocabulary).map_err(text)?),
        Access::Gemini => {
            let options = claude::Options { model: settings.gemini_model.clone(), ..options };
            Box::new(Agy::new(agy_program()?, options, &brief, vocabulary, settings.sheets))
        }
        Access::Local => {
            if s.learning.load(Ordering::SeqCst) {
                return Err(
                    "The model is learning from the keyworded photos: wait for it, or stop it in Settings > AI".into(),
                );
            }
            s.library.embeddings().of_model(SIGLIP2.id).map_err(text)?;
            let examples = examples(s).map_err(text)?;
            // Each photo's embedding is kept: keyworded later, it teaches without being
            // looked at again.
            let kept = Kept { session: s.clone(), batch: Mutex::new(Vec::new()) };
            let keep: siglip::Keep = Box::new(move |key, numbers| kept.add(key, numbers));
            let (root, least) = (models_root(), settings.least());
            Box::new(Siglip::new(&root, options, &brief, vocabulary, least, examples, Some(keep)).map_err(text)?)
        }
        Access::Plan => Box::new(ClaudeCode::new(plan_program()?, options, &brief, vocabulary).map_err(text)?),
    })
}

/// What a call is made with under these settings; `stop` ends one under way.
fn options(settings: &AiSettings, stop: Arc<AtomicBool>) -> claude::Options {
    claude::Options { model: settings.model.clone(), effort: settings.effort.clone(), attempts: 4, stop }
}

/// The stored API key.
fn api_key() -> Result<String, String> {
    keys::get(&ANTHROPIC).map_err(text)?.ok_or_else(|| AiError::NoKey.to_string())
}

/// agy, where it is installed.
fn agy_program() -> Result<PathBuf, String> {
    agy::find()
        .ok_or_else(|| AiError::Cli("agy is not installed: get the Antigravity CLI and sign in".into()).to_string())
}

/// Claude Code, installed and signed in with a Claude plan.
fn plan_program() -> Result<PathBuf, String> {
    let program = claude_code::find().ok_or_else(|| {
        AiError::Cli("Claude Code is not installed: get it from claude.com/claude-code and sign in".into()).to_string()
    })?;
    let status = claude_code::status(&program).map_err(text)?;
    if on_plan(&status) {
        return Ok(program);
    }
    Err(match status.auth_method {
        Some(method) if status.logged_in => format!(
            "Claude Code is signed in with {method}, billed per token, not a Claude plan: \
             run `claude auth login` with your plan, or choose API key access"
        ),
        _ => "Claude Code is not signed in: run `claude auth login`".into(),
    })
}

/// A model to put one question about pictures to, again and again: the one the AI settings
/// choose, made once for a run (the key read, Claude Code's sign-in checked, its prompt
/// written), not for each call.
pub(crate) enum Asker {
    Claude { claude: Claude, system: String, schema: serde_json::Value },
    Code(ClaudeCode),
    Gemini(Agy),
}

/// The model these settings choose, for questions under `system` answered in the shape
/// `schema` gives: reached the way [`provider`] reaches it, with the same errors when it
/// cannot be. `stop` ends a call under way. The local model answers no question.
pub(crate) fn asker(
    settings: &AiSettings,
    stop: Arc<AtomicBool>,
    system: &str,
    schema: serde_json::Value,
) -> Result<Asker, String> {
    let options = options(settings, stop);
    Ok(match settings.access {
        Access::Local => {
            return Err("The local model cannot compare frames (that is Look): choose Claude or Gemini in \
                        Settings › AI"
                .into());
        }
        Access::Api => {
            let claude = Claude::asking(api_key()?, options).map_err(text)?;
            Asker::Claude { claude, system: system.to_owned(), schema }
        }
        Access::Plan => Asker::Code(ClaudeCode::asking(plan_program()?, options, system, schema).map_err(text)?),
        Access::Gemini => {
            let options = claude::Options { model: settings.gemini_model.clone(), ..options };
            Asker::Gemini(Agy::asking(agy_program()?, options, system, &schema))
        }
    })
}

impl Asker {
    /// The pictures go on one numbered sheet (agy takes one file), not each as an image
    /// of its own.
    pub(crate) fn sheet(&self) -> bool {
        matches!(self, Asker::Gemini(_))
    }

    /// The long edge to load each of `frames` pictures at: what is sent of it, no more.
    pub(crate) fn edge(&self, frames: usize) -> u32 {
        if self.sheet() { c1image::frames_cell(frames) } else { claude::FRAME_EDGE }
    }

    /// Asks `message` about `pictures` (the question about frames, [`c1ai::pick`]). Returns
    /// the answer and the call's record; a call made that gave no answer to use fails with
    /// its record. An answer cut off is refused (`Truncated`), but for Gemini's when its
    /// order is whole ([`c1ai::pick::salvage`]): Claude's are cut at 16,000 tokens, far
    /// beyond an answer about 16 frames.
    pub(crate) fn ask(
        &self,
        message: &str,
        pictures: &[c1image::RgbImage],
    ) -> Result<(serde_json::Value, c1ai::RunRecord), Failed> {
        let jpegs = || pictures.iter().map(|p| c1image::encode_jpeg(p, 88)).collect::<Vec<_>>();
        match self {
            Asker::Claude { claude, system, schema } => claude.ask_images(system, message, &jpegs(), schema),
            Asker::Code(cli) => cli.ask_images(message, &jpegs()),
            Asker::Gemini(agy) => agy.ask_frames(message, &c1image::encode_jpeg(&c1image::frames_sheet(pictures), 88)),
        }
    }
}

/// What a run would do: the photos, the calls (each a photo, a contact sheet or a scene)
/// when they are scenes, and the estimate.
struct Planned {
    todo: Vec<u64>,
    /// A locating run's scenes: photos taken one after another at one place, a call each.
    scenes: Option<Vec<Vec<u64>>>,
    estimate: Estimate,
}

/// Of `rows`, the photos a run would describe (`again` takes those described before
/// too), and what that would cost. A locating run takes only photos with no position of
/// their own, and sends those taken one after another at one place together.
fn plan(s: &Session, rows: &[u64], again: bool, task: Task) -> Result<Planned, String> {
    let settings = load_settings(s);
    let brief = brief(s, &settings, task)?.0;
    let asked = rows.len();
    let rows = match task {
        Task::Describe => rows.to_vec(),
        Task::Locate => s.library.unpositioned(rows).map_err(text)?,
    };
    let rows = rows.as_slice();
    if settings.access == Access::Local && task == Task::Locate {
        return Err("The local model suggests keywords only: choose Claude or Gemini to locate photos".into());
    }
    let (id, name, prompt, price) = match settings.access {
        Access::Local => {
            (SIGLIP2.id.to_string(), SIGLIP2.name.to_string(), siglip::prompt_hash(&settings.least()), None)
        }
        Access::Gemini => {
            let id = settings.gemini_model.clone();
            (id.clone(), id, agy::prompt_hash(&brief, settings.sheets), None)
        }
        // Both ways send the same prompt, so a photo described one way counts for the other.
        _ => {
            let model = claude::model(&settings.model).ok_or("unknown model")?;
            let price = (settings.access == Access::Api).then_some(model);
            (model.id.to_string(), model.name.to_string(), c1ai::prompt_hash(&brief), price)
        }
    };
    let done = if again { Default::default() } else { s.library.described(task, rows, &id, prompt).map_err(text)? };
    let todo: Vec<u64> = rows.iter().copied().filter(|r| !done.contains(r)).collect();
    let l = &settings.locate;
    let scenes = (task == Task::Locate && l.group)
        .then(|| s.library.locate_scenes(&todo, l.group_gap_minutes, l.group_span_minutes))
        .transpose()
        .map_err(text)?;
    let sheets = settings.access == Access::Gemini && settings.sheets;
    let calls = match &scenes {
        Some(scenes) => scenes.len(),
        None if sheets => todo.len().div_ceil(c1image::PER_SHEET),
        None => todo.len(),
    };
    let estimate = Estimate {
        photos: todo.len(),
        skipped: rows.len() - todo.len(),
        positioned: asked - rows.len(),
        scenes: scenes.as_ref().map_or(0, |s| s.iter().filter(|s| s.len() > 1).count()),
        // A scene's sheet costs about what one photo does.
        cost: price.map_or(0.0, |model| {
            claude::estimate(
                &model,
                if scenes.is_some() { calls } else { todo.len() },
                settings.image == AiImage::Preview,
            )
        }),
        model: name,
        plan: price.is_none(),
        calls,
        via: match settings.access {
            Access::Gemini => "Gemini",
            Access::Local => "Local",
            _ => "Claude",
        },
    };
    Ok(Planned { todo, scenes, estimate })
}

#[tauri::command]
pub(crate) async fn ai_estimate(
    app: State<'_, App>,
    rows: Vec<u64>,
    again: bool,
    task: Option<Task>,
) -> Result<Estimate, String> {
    let s = app.session()?;
    let task = task.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || plan(&s, &rows, again, task).map(|p| p.estimate))
        .await
        .map_err(text)?
}

/// One line of what the catalog knows of a photo: context for the model.
fn context(photo: &Photo) -> String {
    let mut parts = vec![photo.file.name.clone()];
    if let Some(at) = photo.captured_at.and_then(chrono::DateTime::from_timestamp_millis) {
        parts.push(at.format("%Y-%m-%d %H:%M").to_string());
    }
    parts.extend(photo.exif.camera_model.clone());
    parts.extend(photo.exif.lens.clone());
    let place: Vec<&str> = [&photo.place.location, &photo.place.city, &photo.place.country]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
    if !place.is_empty() {
        parts.push(format!("place: {}", place.join(", ")));
    }
    // What the photographer wrote: the model builds on it rather than guessing again.
    // Quoted on one line and cut short, so it reads as data and keeps the cost estimated.
    let quoted = |label: &str, value: &Option<String>| {
        value.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(|v| {
            let flat: String = v.split_whitespace().collect::<Vec<_>>().join(" ").replace('"', "'");
            let cut: String = flat.chars().take(CONTEXT_TEXT).collect();
            format!("{label}: \"{cut}{}\"", if cut.len() < flat.len() { "…" } else { "" })
        })
    };
    parts.extend(quoted("title", &photo.iptc.title));
    parts.extend(quoted("headline", &photo.iptc.headline));
    parts.extend(quoted("caption", &photo.iptc.description));
    if let Some(rating) = photo.rating {
        parts.push(format!("rating: {rating}/5"));
    }
    if !photo.keywords.is_empty() {
        let keywords: Vec<String> = photo.keywords.iter().take(CONTEXT_KEYWORDS).map(|k| k.to_pipe()).collect();
        parts.push(format!("keywords already: {}", keywords.join(", ")));
    }
    format!("Catalog data: {}", parts.join(" · "))
}

/// [`context`] with the clues a locating run sends to where the photo was taken.
fn context_with(photo: &Photo, clues: &[String]) -> String {
    match clues {
        [] => context(photo),
        clues => format!("{} · Clues to where it was taken: {}", context(photo), clues.join("; ")),
    }
}

/// What a run sends of each photo besides its catalog data: a locating run's clues, by row.
type Clues = HashMap<u64, Vec<String>>;

/// The most of a caption or headline, in characters, and of a photo's keywords, sent
/// with it as context.
const CONTEXT_TEXT: usize = 600;
const CONTEXT_KEYWORDS: usize = 60;

/// The photo as the model sees it, at most [`claude::LONG_EDGE`] on the long side.
fn request(
    s: &Session,
    image: AiImage,
    row: u64,
    clues: &[String],
    progress: Progress,
) -> anyhow::Result<Option<PhotoRequest>> {
    let (Some(id), Some(photo)) = (s.library.photo_id(row), s.library.photo(row)?) else { return Ok(None) };
    let Some(pixels) = pixels(s, &id, image, claude::LONG_EDGE)? else { return Ok(None) };
    Ok(Some(PhotoRequest {
        key: id.key(),
        jpeg: c1image::encode_jpeg(&pixels, 85),
        context: context_with(&photo, clues),
        progress: Some(progress),
    }))
}

/// A photo's pixels for a model, at most `long_edge` on the long side: the image chosen
/// first, then the other one, then a thumbnail made here. The source's own thumbnail is
/// for Capture One its render of the edits (the colours of a preview read from its cache
/// can be off); a missing preview is made if need be. An image that cannot be found, made
/// or loaded gives way to the next; the first such error is returned if none will do.
pub(crate) fn pixels(
    s: &Session,
    id: &PhotoId,
    image: AiImage,
    long_edge: u32,
) -> anyhow::Result<Option<c1image::RgbImage>> {
    let mut why: Option<anyhow::Error> = None;
    let mut fitted = |image: anyhow::Result<Option<ImageRef>>| match image
        .and_then(|image| image.map(|r| c1image::load_fitted(&r, long_edge)).transpose().map_err(Into::into))
    {
        Ok(pixels) => pixels,
        Err(e) => {
            why.get_or_insert(e);
            None
        }
    };
    let tiers = match image {
        AiImage::Thumb => [ImageTier::Thumb, ImageTier::Preview],
        AiImage::Preview => [ImageTier::Preview, ImageTier::Thumb],
    };
    for tier in tiers {
        // Only a preview is made: a thumbnail made here comes last, below.
        let found = match tier {
            ImageTier::Preview => s.source.image_or_make(id, tier),
            _ => s.source.image(id, tier),
        };
        if let Some(pixels) = fitted(found.map_err(Into::into)) {
            return Ok(Some(pixels));
        }
    }
    if let Some(pixels) = fitted(s.thumbs.get_or_make(s.source.as_ref(), id).map(|made| made.map(|made| made.image))) {
        return Ok(Some(pixels));
    }
    match why {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

/// [`pixels`] from what is there already, nothing made: the photo's thumbnail (the
/// source's, or one made here before), else its preview. For work over a whole catalog,
/// where making what is missing would render the catalog as a side effect.
pub(crate) fn pixels_at_hand(s: &Session, id: &PhotoId, long_edge: u32) -> anyhow::Result<Option<c1image::RgbImage>> {
    let thumb = || s.thumbs.get(s.source.as_ref(), id);
    let preview = || s.source.image(id, ImageTier::Preview).map_err(anyhow::Error::from);
    let places: [&dyn Fn() -> anyhow::Result<Option<ImageRef>>; 2] = [&thumb, &preview];
    let mut why: Option<anyhow::Error> = None;
    for find in places {
        let fitted = find().and_then(|image| Ok(image.map(|r| c1image::load_fitted(&r, long_edge)).transpose()?));
        match fitted {
            Ok(Some(pixels)) => return Ok(Some(pixels)),
            Ok(None) => {}
            Err(e) => {
                why.get_or_insert(e);
            }
        }
    }
    why.map_or(Ok(None), Err)
}

/// Describes (or locates) these photos in the background, a few at a time, unless a run
/// is under way. Each answer is stored as it comes, so a run stopped or crashed keeps
/// what it got.
#[tauri::command]
pub(crate) async fn start_describe(
    app: AppHandle,
    rows: Vec<u64>,
    again: bool,
    task: Option<Task>,
) -> Result<(), String> {
    let task = task.unwrap_or_default();
    let s = app.state::<App>().session()?;
    if s.describing.swap(true, Ordering::SeqCst) {
        return Err("An AI run is under way already".into());
    }
    // Off the async workers: the local model's provider reads every example.
    let session = s.clone();
    let started = tauri::async_runtime::spawn_blocking(move || {
        let s = session;
        let settings = load_settings(&s);
        let Planned { todo, scenes, .. } = plan(&s, &rows, again, task)?;
        Ok::<_, String>((
            Arc::<dyn VisionProvider>::from(provider(&s, &settings, task)?),
            todo,
            scenes,
            settings.parallel.clamp(1, 8),
            settings.image,
            (settings.locate.window_minutes, settings.locate.group_max),
        ))
    })
    .await
    .unwrap_or_else(|e| Err(text(e)));
    let (provider, todo, scenes, parallel, image, (window, scene_max)) = match started {
        Ok(started) => started,
        Err(e) => {
            s.describing.store(false, Ordering::SeqCst);
            return Err(e);
        }
    };
    s.describe_stop.store(false, Ordering::SeqCst);
    let sheets = provider.sheets();
    // A locating run's scenes, a call each; else one photo per call, or a contact sheet
    // of up to 36.
    let grouped = scenes.is_some();
    let units: Vec<Vec<u64>> = match scenes {
        Some(scenes) => scenes,
        None if sheets => todo.chunks(c1image::PER_SHEET).map(<[u64]>::to_vec).collect(),
        None => todo.iter().map(|&row| vec![row]).collect(),
    };
    *lock(&s.describe) = DescribeState {
        task,
        running: true,
        total: todo.len(),
        started: now(),
        sheets: sheets || units.iter().any(|u| u.len() > 1),
        calls_total: units.len(),
        ..Default::default()
    };
    lock(&s.describe_sheets).clear();
    // Shown at once: the first answer can take half a minute, a sheet's a minute or two.
    publish(&app, &s);
    std::thread::spawn(move || {
        let _done = Lowers(&s.describing);
        // A locating run's clues, gathered once the run shows as started: they read every
        // photo with a position.
        let clues = match task {
            Task::Describe => Clues::new(),
            Task::Locate => s.library.locate_context(&todo, window).unwrap_or_else(|e| {
                lock(&s.describe).note(0, false, format!("The clues could not be gathered, sent without them: {e:#}"));
                Clues::new()
            }),
        };
        let next = AtomicUsize::new(0);
        // Photos failed one after another: past FAILING, the rest would fail the same way.
        let failing = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..parallel.min(units.len().max(1)) {
                scope.spawn(|| {
                    while !s.describe_stop.load(Ordering::SeqCst) && is_current(&app, &s) {
                        let index = next.fetch_add(1, Ordering::SeqCst);
                        let Some(unit) = units.get(index) else { break };
                        let call = index + 1;
                        let began = now();
                        // A contact sheet's call, or a scene's of several photos.
                        let sheets = sheets && !grouped || unit.len() > 1;
                        {
                            let mut st = lock(&s.describe);
                            st.working.extend(unit);
                            st.units.push(UnitView {
                                call,
                                rows: unit.clone(),
                                sheet: sheets,
                                phase: "preparing",
                                since: began,
                                began,
                                attempt: 0,
                                note: None,
                            });
                        }
                        publish(&app, &s);
                        let progress = progress_for(&app, &s, call, sheets);
                        // A panic is this photo's failure, not the run's end with the
                        // state left saying it runs.
                        let outcome = std::panic::catch_unwind(AssertUnwindSafe(|| match unit.as_slice() {
                            [row] if !sheets => {
                                describe_one(&s, provider.as_ref(), task, image, *row, &clues, progress)
                            }
                            rows if grouped => {
                                let scene = Scene { rows, max: scene_max, call };
                                locate_scene(&s, provider.as_ref(), image, &scene, &clues, progress)
                            }
                            rows => describe_sheet(&s, provider.as_ref(), task, image, rows, &clues, call, progress),
                        }))
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("describing it crashed")));
                        let name = call_name(call, sheets);
                        let took = (now() - began) / 1000;
                        // The events log's lines, written once the lock is let go: they read
                        // the photos' names and append to a file.
                        let mut events: Vec<(String, Vec<String>, Vec<u64>)> = Vec::new();
                        let mut st = lock(&s.describe);
                        let tried_again = st.unit(call).is_some_and(|u| u.attempt > 1);
                        st.working.retain(|r| !unit.contains(r));
                        st.units.retain(|u| u.call != call);
                        match outcome {
                            Ok(Described { no_image, unanswered, cost, findings }) => {
                                st.done += unit.len();
                                st.failed += no_image + unanswered;
                                st.cost += cost;
                                st.calls_done += 1;
                                failing.store(0, Ordering::SeqCst);
                                let nowhere: usize =
                                    findings.iter().filter(|f| f.nothing_found()).map(|f| f.rows.len()).sum();
                                st.unplaced += nowhere;
                                // A photo or scene placed nowhere, or only in part, says why:
                                // a sheet or scene in one line of the run's log, a photo in
                                // its own; each in the events log.
                                if sheets {
                                    let answered = unit.len() - no_image - unanswered;
                                    let text = sheet_note(&name, took, task, answered, unanswered, &findings);
                                    st.note(call, unanswered == 0 && nowhere == 0, text);
                                } else {
                                    for f in &findings {
                                        st.note(call, !f.nothing_found(), format!("{name}: {}", f.text()));
                                    }
                                }
                                for f in findings {
                                    let what = unit_name(&f.rows, grouped);
                                    events.push((format!("{} {what}: {}", doing(task), f.text()), f.details(), f.rows));
                                }
                            }
                            // Stopped mid-call: neither done nor failed.
                            Err(e) if matches!(failed_with(&e), Some(AiError::Stopped)) => {
                                st.note(call, true, format!("{name}: stopped"));
                            }
                            Err(e) => {
                                st.done += unit.len();
                                st.failed += unit.len();
                                st.calls_done += 1;
                                let mut message = format!("{e:#}");
                                // Its tries are in the log; the error says they were made.
                                if tried_again {
                                    message.push_str(" (tried again, to no avail)");
                                }
                                st.note(call, false, format!("{name}: failed after {took} s: {message}"));
                                let what = unit_name(unit, grouped);
                                events.push((
                                    format!("{} {what} failed: {message}", doing(task)),
                                    Vec::new(),
                                    unit.clone(),
                                ));
                                let in_a_row = failing.fetch_add(1, Ordering::SeqCst) + 1;
                                // Without a working key, Claude Code, credit or what is left
                                // of the plan no photo will do: the run stops.
                                if failed_with(&e).is_some_and(AiError::stops_run) {
                                    s.describe_stop.store(true, Ordering::SeqCst);
                                    st.error = Some(message);
                                } else if in_a_row >= FAILING {
                                    s.describe_stop.store(true, Ordering::SeqCst);
                                    st.error =
                                        Some(format!("stopped after {FAILING} photos failed in a row: {message}"));
                                } else {
                                    st.error = Some(message);
                                }
                            }
                        }
                        drop(st);
                        publish(&app, &s);
                        for (text, mut details, rows) in events {
                            details.push(photo_names(&s, &rows));
                            s.log.event(&text, &details);
                        }
                    }
                });
            }
        });
        let summary = {
            let mut st = lock(&s.describe);
            st.running = false;
            st.working.clear();
            st.units.clear();
            let summary = run_summary(task, st.done, st.unplaced, st.failed);
            let ok = st.failed == 0;
            st.note(0, ok, summary.clone());
            format!("{summary}, ${:.4}", st.cost)
        };
        s.log.event(&summary, &[]);
        publish(&app, &s);
        if is_current(&app, &s) {
            let _ = app.emit("describe-done", ());
        }
    });
    Ok(())
}

/// Photos failing one after another before a run stops.
const FAILING: usize = 5;

/// A run's last line: "Located 40 photos, 3 with no place found, 1 failed".
fn run_summary(task: Task, done: usize, unplaced: usize, failed: usize) -> String {
    match task {
        Task::Locate => format!(
            "Located {} photos, {unplaced} with no place found, {failed} failed",
            done.saturating_sub(failed + unplaced)
        ),
        Task::Describe => format!("Described {} photos, {failed} failed", done.saturating_sub(failed)),
    }
}

/// A lock that outlives a panic elsewhere: the run's state is plain counters.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The provider's error behind a photo's failure, if it was one.
fn failed_with(e: &anyhow::Error) -> Option<&AiError> {
    e.downcast_ref::<Failed>().map(|f| &f.error)
}

/// Describes one photo and stores the suggestion. Returns what the call cost and, when
/// locating, what it left open. A call that was paid for but gave nothing is recorded all
/// the same.
fn describe_one(
    s: &Session,
    provider: &dyn VisionProvider,
    task: Task,
    image: AiImage,
    row: u64,
    clues: &Clues,
    progress: Progress,
) -> anyhow::Result<Described> {
    let clues = clues.get(&row).map(Vec::as_slice).unwrap_or_default();
    let Some(request) = request(s, image, row, clues, progress)? else { anyhow::bail!("no preview or thumbnail") };
    let reply = match provider.describe(&request) {
        Ok(reply) => reply,
        Err(failed) => return Err(paid_for(s, row, failed)),
    };
    let findings = match task {
        Task::Locate => Finding::of(vec![row], &reply.suggestion).into_iter().collect(),
        Task::Describe => Vec::new(),
    };
    let entry = Entry {
        cost: reply.record.cost,
        context: clues.to_vec(),
        ..proposed(provider, reply.suggestion, reply.warnings)
    };
    s.library.put_suggestion(task, row, &entry, &reply.record)?;
    Ok(Described { cost: reply.record.cost, findings, ..Described::default() })
}

/// A suggestion just made, to review, as `provider` gave it: the model asked for is kept,
/// which is what "described already" compares (the call's record keeps the one that
/// answered: a fallback, on a declined photo). No cost, context or group yet.
fn proposed(provider: &dyn VisionProvider, suggestion: c1ai::Suggestion, warnings: Vec<String>) -> Entry {
    Entry {
        at: chrono::Utc::now().timestamp_millis(),
        provider: provider.id().to_string(),
        model: provider.model().to_string(),
        prompt: provider.prompt_hash(),
        suggestion,
        warnings,
        status: Status::Proposed,
        ..Entry::default()
    }
}

/// A call that gave nothing usable, recorded (with `row`'s photo) when it was paid for: a
/// refusal or a cut answer costs all the same. Returns its error.
fn paid_for(s: &Session, row: u64, failed: Failed) -> anyhow::Error {
    if let Some(record) = &failed.record
        && let Err(e) = s.library.record_call(row, record)
    {
        return e.context(failed.error.to_string());
    }
    failed.into()
}

/// Keeps a sheet sent, to be looked at: the last [`SHEETS_KEPT`].
fn keep_sheet(s: &Session, call: usize, jpeg: &[u8]) {
    let mut kept = lock(&s.describe_sheets);
    kept.push_back((call, jpeg.to_vec()));
    while kept.len() > SHEETS_KEPT {
        kept.pop_front();
    }
}

/// What a call gave: photos that got no suggestion, for want of an image or of an answer,
/// what it cost, and what a locating call left open.
#[derive(Default)]
struct Described {
    no_image: usize,
    unanswered: usize,
    cost: f64,
    findings: Vec<Finding>,
}

/// What a locating call left open of a photo, or of a scene: no place at all, or only part
/// of one, with why, as the model told it. Logged, so a photo placed nowhere says why.
#[derive(Debug, PartialEq)]
struct Finding {
    rows: Vec<u64>,
    /// The levels given ("Poland › Kraków"); empty when no place was found.
    placed: String,
    reason: String,
    clues: Vec<String>,
    landmark: Option<String>,
}

impl Finding {
    /// What `suggestion` leaves open, if anything: a place given with nothing said against
    /// it leaves nothing.
    fn of(rows: Vec<u64>, suggestion: &c1ai::Suggestion) -> Option<Finding> {
        match &suggestion.place {
            Some(place) => {
                let reason = place.reason.clone()?;
                let names: Vec<&str> =
                    place.levels().iter().filter_map(|l| l.as_ref()).map(|g| g.name.as_str()).collect();
                let placed = if names.is_empty() { "a position only".to_string() } else { names.join(" › ") };
                Some(Finding { rows, placed, reason, clues: Vec::new(), landmark: None })
            }
            None => {
                let why = suggestion.unplaced.clone().unwrap_or_default();
                Some(Finding {
                    rows,
                    placed: String::new(),
                    reason: why.reason,
                    clues: why.clues,
                    landmark: why.landmark,
                })
            }
        }
    }

    fn nothing_found(&self) -> bool {
        self.placed.is_empty()
    }

    /// "no place found: …", or the levels found and what kept the rest open.
    fn text(&self) -> String {
        let reason = if self.reason.is_empty() { "the model gave no reason" } else { &self.reason };
        if self.nothing_found() { format!("no place found: {reason}") } else { format!("{}; {reason}", self.placed) }
    }

    /// The lines the events log gives under it: the evidence the model saw.
    fn details(&self) -> Vec<String> {
        let mut lines = Vec::new();
        if !self.clues.is_empty() {
            lines.push(format!("clues: {}", self.clues.join("; ")));
        }
        if let Some(landmark) = &self.landmark {
            lines.push(format!("landmark: {landmark}"));
        }
        lines
    }
}

/// How the events log names what a call was about: "photo 7", "a scene of 5 photos", "a
/// sheet of 36 photos".
fn unit_name(rows: &[u64], scene: bool) -> String {
    match rows {
        [row] => format!("photo {row}"),
        rows if scene => format!("a scene of {} photos", rows.len()),
        rows => format!("a sheet of {} photos", rows.len()),
    }
}

/// What a run does, for the events log: "Locating", "Describing".
fn doing(task: Task) -> &'static str {
    match task {
        Task::Locate => "Locating",
        Task::Describe => "Describing",
    }
}

/// File names an events log line gives at most; the rest are counted.
const NAMES_SHOWN: usize = 20;

/// The photos' file names, for the events log: the first [`NAMES_SHOWN`] and how many more.
fn photo_names(s: &Session, rows: &[u64]) -> String {
    let names: Vec<String> = rows
        .iter()
        .take(NAMES_SHOWN)
        .map(|&row| match s.library.photo(row) {
            Ok(Some(photo)) => format!("{} (row {row})", photo.file.name),
            _ => format!("row {row}"),
        })
        .collect();
    photos_line(&names, rows.len())
}

/// "photos: a, b and 3 more": the names given, of `total` photos.
fn photos_line(names: &[String], total: usize) -> String {
    let more = total.saturating_sub(names.len());
    let more = if more > 0 { format!(" and {more} more") } else { String::new() };
    format!("photos: {}{more}", names.join(", "))
}

/// A sheet's (or a scene's) one line in the run's log, however many of its photos were
/// placed nowhere or in part: how many, with the first one's reason; each photo's own is in
/// the events log. A big sheet's lines would push the rest of the run out of the AI tab.
fn sheet_note(name: &str, took: i64, task: Task, answered: usize, unanswered: usize, findings: &[Finding]) -> String {
    let left_out = if unanswered > 0 { format!(", {unanswered} missing from the answer") } else { String::new() };
    if task == Task::Describe {
        return format!("{name}: answered in {took} s, {answered} described{left_out}");
    }
    let nowhere: usize = findings.iter().filter(|f| f.nothing_found()).map(|f| f.rows.len()).sum();
    let in_part: usize = findings.iter().filter(|f| !f.nothing_found()).map(|f| f.rows.len()).sum();
    let located = answered.saturating_sub(nowhere);
    let in_part = if in_part > 0 { format!(" ({in_part} of them in part)") } else { String::new() };
    let nowhere = if nowhere > 0 { format!(", {nowhere} with no place found") } else { String::new() };
    // The first placed nowhere says why; else the first placed in part.
    let first = findings.iter().find(|f| f.nothing_found()).or(findings.first());
    let why = match first {
        Some(f) => {
            let reason = if f.reason.is_empty() { "the model gave no reason" } else { &f.reason };
            let more = if findings.len() > 1 { "…" } else { "" };
            format!(": {reason}{more}")
        }
        None => String::new(),
    };
    // The reason last, after the count it belongs to.
    format!("{name}: answered in {took} s{left_out}, {located} located{in_part}{nowhere}{why}")
}

/// Describes a contact sheet of `rows` in one call (number `call`) and stores each photo's
/// suggestion.
#[allow(clippy::too_many_arguments)]
fn describe_sheet(
    s: &Session,
    provider: &dyn VisionProvider,
    task: Task,
    image: AiImage,
    rows: &[u64],
    clues: &Clues,
    call: usize,
    progress: Progress,
) -> anyhow::Result<Described> {
    let mut cells = Vec::new();
    let mut contexts = Vec::new();
    let mut on_sheet = Vec::new();
    for &row in rows {
        let (Some(id), Some(photo)) = (s.library.photo_id(row), s.library.photo(row)?) else { continue };
        let Some(cell) = pixels(s, &id, image, c1image::SHEET_CELL)? else { continue };
        cells.push(cell);
        contexts.push(context_with(&photo, clues.get(&row).map(Vec::as_slice).unwrap_or_default()));
        on_sheet.push(row);
    }
    if on_sheet.is_empty() {
        anyhow::bail!("no preview or thumbnail");
    }
    let jpeg = c1image::encode_jpeg(&c1image::contact_sheet(&cells), 85);
    let no_image = rows.len() - on_sheet.len();
    {
        let left_off = match no_image {
            0 => String::new(),
            1 => "; 1 photo has no image and is left off".into(),
            n => format!("; {n} photos have no image and are left off"),
        };
        lock(&s.describe).note(call, no_image == 0, format!("Sheet {call}: made, {} photos{left_off}", on_sheet.len()));
        keep_sheet(s, call, &jpeg);
    }
    let request = SheetRequest { jpeg, contexts, progress: Some(progress) };
    let reply = match provider.describe_sheet(&request) {
        Ok(reply) => reply,
        Err(failed) => return Err(paid_for(s, on_sheet[0], failed)),
    };
    if !reply.warnings.is_empty() {
        s.log.event(&format!("A sheet of {} photos: {}", on_sheet.len(), reply.warnings.join("; ")), &[]);
    }
    let mut unanswered = 0;
    let mut findings = Vec::new();
    let mut first = Some(());
    for (&row, answer) in on_sheet.iter().zip(reply.replies) {
        let Some((suggestion, warnings)) = answer else {
            unanswered += 1;
            continue;
        };
        if task == Task::Locate {
            findings.extend(Finding::of(vec![row], &suggestion));
        }
        let entry =
            Entry { context: clues.get(&row).cloned().unwrap_or_default(), ..proposed(provider, suggestion, warnings) };
        // The call is recorded once, with the first photo it gave a suggestion for.
        match first.take() {
            Some(()) => s.library.put_suggestion(task, row, &entry, &reply.record)?,
            None => s.library.put_suggestion_only(task, row, &entry)?,
        }
    }
    if first.is_some() {
        s.library.record_call(on_sheet[0], &reply.record)?;
    }
    Ok(Described { no_image, unanswered, cost: reply.record.cost, findings })
}

/// A scene to locate: photos taken one after another at one place (in that order), the
/// most of them sent, and the call's number.
struct Scene<'a> {
    rows: &'a [u64],
    max: usize,
    call: usize,
}

/// The long edge a scene's photos are loaded at: a sheet of a few fills [`claude::LONG_EDGE`].
const SCENE_PHOTO_EDGE: u32 = 800;

/// Locates a scene in one call: a few of its photos, spread over it, on one numbered
/// sheet, with what the catalog knows of where they were. The place found is stored for
/// every photo of the scene, sent or not, marked as the scene's.
fn locate_scene(
    s: &Session,
    provider: &dyn VisionProvider,
    image: AiImage,
    scene: &Scene,
    clues: &Clues,
    progress: Progress,
) -> anyhow::Result<Described> {
    let (rows, call) = (scene.rows, scene.call);
    let mut cells = Vec::new();
    let mut first: Option<Photo> = None;
    let mut times = Vec::new();
    // The photos spread over the scene first; one with no image gives way to the rest.
    let spread = c1index::library::scene_sample(rows.len(), scene.max);
    let rest = (0..rows.len()).filter(|i| !spread.contains(i));
    for i in spread.iter().copied().chain(rest) {
        if cells.len() >= scene.max {
            break;
        }
        let row = rows[i];
        let (Some(id), Some(photo)) = (s.library.photo_id(row), s.library.photo(row)?) else { continue };
        let Some(cell) = pixels(s, &id, image, SCENE_PHOTO_EDGE)? else { continue };
        cells.push(cell);
        times.extend(photo.captured_at);
        first.get_or_insert(photo);
    }
    let Some(first) = first else { anyhow::bail!("no preview or thumbnail") };
    let jpeg = c1image::encode_jpeg(&c1image::scene_sheet(&cells), 85);
    {
        let sent = if cells.len() < rows.len() {
            format!("{} of its {} photos", cells.len(), rows.len())
        } else {
            format!("{} photos", rows.len())
        };
        lock(&s.describe).note(call, true, format!("Sheet {call}: a scene, {sent}"));
        keep_sheet(s, call, &jpeg);
    }
    // The scene's clues: each photo's, in the order taken, once; a line telling of the
    // same photo or place as one before ("11 min before it, …", "12 min before it, …") is
    // told by the first photo's.
    let mut lines: Vec<String> = Vec::new();
    let mut said = std::collections::HashSet::new();
    for row in rows {
        for line in clues.get(row).into_iter().flatten() {
            if said.insert(clue_key(line)) {
                lines.push(line.clone());
            }
        }
    }
    let lines: Vec<String> = lines.into_iter().take(SCENE_CLUES).collect();
    let minutes = match (times.iter().min(), times.iter().max()) {
        (Some(a), Some(b)) => (b - a) / 60_000,
        _ => 0,
    };
    let within = if minutes < 1 { "a minute".to_string() } else { format!("{minutes} min") };
    let scene = format!(
        "The image is a sheet of {} photos of one scene, numbered, from {} taken one after another within {within} \
         at one place: locate the scene, where most of them were taken",
        cells.len(),
        rows.len()
    );
    let context = format!("{scene}. {}", context_with(&first, &lines));
    let request = PhotoRequest { key: String::new(), jpeg, context, progress: Some(progress) };
    let reply = match provider.describe(&request) {
        Ok(reply) => reply,
        Err(failed) => return Err(paid_for(s, rows[0], failed)),
    };
    let findings = Finding::of(rows.to_vec(), &reply.suggestion).into_iter().collect();
    let mut told = vec![scene];
    told.extend(lines);
    let entry = Entry {
        cost: reply.record.cost,
        context: told,
        group: Some(rows[0]),
        ..proposed(provider, reply.suggestion, reply.warnings)
    };
    // Checked once, written together, the call recorded with the scene's first photo.
    s.library.put_scene(Task::Locate, rows, &entry, &reply.record)?;
    Ok(Described { cost: reply.record.cost, findings, ..Described::default() })
}

/// What a clue line tells of, its time aside: "12 min before it, the photographer was at
/// X" and "11 min before it, …" tell of the same photo.
fn clue_key(line: &str) -> String {
    // The point between the photos either side, worked out for each photo: the first's.
    if line.starts_with("On a straight line between") {
        return "between".into();
    }
    let timed =
        line.starts_with(|c: char| c.is_ascii_digit()) && (line.contains(" before it") || line.contains(" after it"));
    match line.split_once(", ") {
        Some((_, rest)) if timed => rest.to_string(),
        _ => line.to_string(),
    }
}

/// The most clue lines a scene sends: its photos' together, the rest are much the same.
const SCENE_CLUES: usize = 10;

/// Stops the run: calls under way end as soon as they can.
#[tauri::command]
pub(crate) async fn stop_describe(app: State<'_, App>) -> Result<(), String> {
    app.session()?.describe_stop.store(true, Ordering::SeqCst);
    Ok(())
}

#[tauri::command]
pub(crate) async fn describe_state(app: State<'_, App>) -> Result<DescribeState, String> {
    Ok(lock(&app.session()?.describe).clone())
}

/// What a photo has now of what a suggestion would set: the review shows the two side
/// by side, so nothing the photographer wrote is replaced by mistake.
#[derive(Serialize)]
pub(crate) struct Current {
    caption: Option<String>,
    headline: Option<String>,
    rating: Option<u8>,
    /// Pipe paths.
    keywords: Vec<String>,
    place: Place,
    /// It has a position: a guessed one is never given.
    placed: bool,
    /// ... only an approximate one, its place's (≈), which a located one may replace.
    approx: bool,
}

impl Current {
    fn of(photo: &Photo, approx: bool) -> Current {
        let text = |v: &Option<String>| v.as_deref().map(str::trim).filter(|v| !v.is_empty()).map(str::to_string);
        Current {
            caption: text(&photo.iptc.description),
            headline: text(&photo.iptc.headline),
            rating: photo.rating,
            keywords: photo.keywords.iter().map(|k| k.to_pipe()).collect(),
            place: photo.place.clone(),
            placed: photo.geo.is_some(),
            approx: approx && photo.geo.is_some(),
        }
    }
}

#[derive(Serialize)]
pub(crate) struct SuggestionRow {
    row: u64,
    #[serde(flatten)]
    entry: Entry,
    current: Option<Current>,
}

/// Stored suggestions, newest first: `proposed`, `accepted`, `rejected`, or all; each
/// with what its photo has now (edits queued included).
#[tauri::command]
pub(crate) async fn suggestions(
    app: State<'_, App>,
    status: Option<Status>,
    task: Option<Task>,
) -> Result<Vec<SuggestionRow>, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || {
        let list = s.library.suggestions(task.unwrap_or_default(), status).map_err(text)?;
        let rows: Vec<u64> = list.iter().map(|(row, _)| *row).collect();
        // The photos read together, once.
        let mut current = HashMap::with_capacity(rows.len());
        s.library
            .photos(&rows, |row, photo| {
                current.insert(row, Current::of(&photo, !s.library.own_position(&photo)));
            })
            .map_err(text)?;
        Ok(list.into_iter().map(|(row, entry)| SuggestionRow { row, entry, current: current.remove(&row) }).collect())
    })
    .await
    .map_err(text)?
}

#[tauri::command]
pub(crate) async fn suggestion(app: State<'_, App>, row: u64, task: Option<Task>) -> Result<Option<Entry>, String> {
    app.session()?.library.suggestion(task.unwrap_or_default(), row).map_err(text)
}

/// Queues what the user took from suggestions. Returns the ops that undo it.
#[tauri::command]
pub(crate) async fn accept_suggestions(
    app: State<'_, App>,
    picks: Vec<Accept>,
    task: Option<Task>,
) -> Result<Accepted, String> {
    let s = app.session()?;
    s.touched();
    let task = task.unwrap_or_default();
    tauri::async_runtime::spawn_blocking(move || {
        s.library.accept_suggestions(task, &picks).map_err(|e| format!("{e:#}"))
    })
    .await
    .map_err(text)?
}

/// The suggestions reviewed, newest first, and how many could not be read.
#[derive(Serialize)]
pub(crate) struct Reviews {
    reviews: Vec<c1index::ReviewRow>,
    unreadable: usize,
}

/// The suggestions reviewed, newest first: what lessons are drawn from.
#[tauri::command]
pub(crate) async fn ai_reviews(app: State<'_, App>) -> Result<Reviews, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || {
        let (reviews, unreadable) = s.library.reviews().map_err(text)?;
        Ok(Reviews { reviews, unreadable })
    })
    .await
    .map_err(text)?
}

#[tauri::command]
pub(crate) async fn delete_ai_reviews(app: State<'_, App>, seqs: Vec<u64>) -> Result<(), String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || s.library.delete_reviews(&seqs).map_err(text)).await.map_err(text)?
}

/// How long the lessons may be, in characters: they go into every call.
const MAX_LESSONS_TEXT: usize = 4000;

/// Lessons proposed by Claude from the corrections given (one line each: those made since
/// the lessons in use were saved, and those before) and the count of suggestions accepted
/// without one. Through the API key with API access, or with Gemini access when a key is
/// stored, else Claude Code on a plan: the AI tab says which before asking. The call is
/// recorded, so what it cost counts with the rest. Not kept: the user reads the lessons
/// and saves them in the settings.
#[tauri::command]
pub(crate) async fn refine_lessons(
    app: State<'_, App>,
    reviews: Vec<String>,
    earlier: Vec<String>,
    unchanged: usize,
) -> Result<c1ai::refine::Refined, String> {
    let s = app.session()?;
    tauri::async_runtime::spawn_blocking(move || {
        let settings = load_settings(&s);
        let ask = c1ai::refine::RefineAsk {
            instructions: settings.instructions.clone().unwrap_or_else(|| c1ai::INSTRUCTIONS.to_string()),
            lessons: settings.lessons.clone(),
            reviews,
            earlier,
            unchanged,
        };
        let (system, message, schema) = (c1ai::refine::system(), c1ai::refine::message(&ask), c1ai::refine::schema());
        let options = claude::Options {
            model: settings.model.clone(),
            effort: settings.effort.clone(),
            attempts: 3,
            stop: Default::default(),
        };
        // Gemini describes, but refining is Claude's: the key if there is one, else the plan.
        let key = keys::get(&ANTHROPIC).map_err(text)?;
        let asked = match (settings.access, key) {
            // The local model reads no instructions: there is nothing for lessons to change.
            (Access::Local, _) => return Err("The local model follows no prompt: there is nothing to refine".into()),
            (Access::Api, None) => return Err(AiError::NoKey.to_string()),
            (Access::Api | Access::Gemini, Some(key)) => {
                Claude::asking(key, options).map_err(text)?.ask(&system, &message, &schema)
            }
            (Access::Plan | Access::Gemini, _) => {
                let program = claude_code::find().ok_or_else(|| {
                    "Refining the prompt asks Claude: add an API key in Settings > AI, or install Claude Code and sign in"
                        .to_string()
                })?;
                if !on_plan(&claude_code::status(&program).map_err(text)?) {
                    return Err("Refining the prompt asks Claude: Claude Code is not signed in with a Claude plan".into());
                }
                ClaudeCode::asking(program, options, &system, schema).map_err(text)?.ask(&message)
            }
        };
        // An answer that could not be used was paid for all the same.
        let (answer, record) = match asked {
            Ok(answered) => answered,
            Err(failed) => {
                if let Some(record) = &failed.record {
                    s.library.record_refine(record).map_err(text)?;
                }
                return Err(failed.to_string());
            }
        };
        s.library.record_refine(&record).map_err(text)?;
        c1ai::refine::read(&answer).map_err(text)
    })
    .await
    .map_err(text)?
}

/// Sets suggestions aside (`rejected`), or back to `proposed`.
#[tauri::command]
pub(crate) async fn set_suggestion_status(
    app: State<'_, App>,
    rows: Vec<u64>,
    status: Status,
    task: Option<Task>,
) -> Result<(), String> {
    app.session()?.library.set_suggestion_status(task.unwrap_or_default(), &rows, status).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_local_model_is_asked_no_question() {
        let settings = AiSettings { access: Access::Local, ..AiSettings::default() };
        let refused = asker(&settings, Arc::default(), "Compare.", serde_json::json!({})).err().expect("refused");
        assert!(refused.contains("Look") && refused.contains("Claude or Gemini"), "{refused}");
    }

    #[test]
    fn a_scene_tells_of_a_photo_once_whatever_the_minutes() {
        let a = "12 min before it, the photographer was at 50.3181, 19.4611 (Bolesław, Poland)";
        let b = "11 min before it, the photographer was at 50.3181, 19.4611 (Bolesław, Poland)";
        let c = "11 min after it, at 50.3181, 19.4611 (Bolesław, Poland)";
        assert_eq!(clue_key(a), clue_key(b));
        assert_ne!(clue_key(a), clue_key(c));
        let home = "The photographer lives in Kraków, Poland";
        assert_eq!(clue_key(home), home);
        assert_eq!(
            clue_key("On a straight line between the two, by time: about 50.3200, 19.4600"),
            clue_key("On a straight line between the two, by time: about 50.3210, 19.4630")
        );
    }

    #[test]
    fn a_photo_placed_nowhere_says_why() {
        let nowhere = c1ai::Suggestion {
            unplaced: Some(c1ai::Unplaced {
                reason: "A generic hotel room.".into(),
                clues: vec!["white walls".into(), "no window".into()],
                landmark: None,
            }),
            ..Default::default()
        };
        let f = Finding::of(vec![3, 4], &nowhere).unwrap();
        assert!(f.nothing_found());
        assert_eq!(f.text(), "no place found: A generic hotel room.");
        assert_eq!(f.details(), ["clues: white walls; no window"]);
        // An answer with nothing at all: still told, as nothing found.
        let silent = Finding::of(vec![5], &c1ai::Suggestion::default()).unwrap();
        assert_eq!(silent.text(), "no place found: the model gave no reason");
        assert!(silent.details().is_empty());

        let guess = |name: &str| Some(c1ai::Guess { name: name.into(), p: 0.9 });
        let mut place =
            c1ai::PlaceGuess { country: guess("Poland"), city: guess("Kraków"), ..c1ai::PlaceGuess::default() };
        let placed = c1ai::Suggestion { place: Some(place.clone()), ..Default::default() };
        assert_eq!(Finding::of(vec![1], &placed), None, "placed, nothing said against it");
        place.reason = Some("No sign of the district.".into());
        let part = Finding::of(vec![1], &c1ai::Suggestion { place: Some(place), ..Default::default() }).unwrap();
        assert!(!part.nothing_found());
        assert_eq!(part.text(), "Poland › Kraków; No sign of the district.");
    }

    #[test]
    fn the_log_names_what_a_call_was_about() {
        assert_eq!(unit_name(&[7], false), "photo 7");
        assert_eq!(unit_name(&[7], true), "photo 7");
        assert_eq!(unit_name(&[1, 2, 3], true), "a scene of 3 photos");
        assert_eq!(unit_name(&[1, 2], false), "a sheet of 2 photos");
        assert_eq!(doing(Task::Locate), "Locating");
        assert_eq!(run_summary(Task::Locate, 10, 3, 1), "Located 6 photos, 3 with no place found, 1 failed");
        assert_eq!(run_summary(Task::Describe, 10, 0, 1), "Described 9 photos, 1 failed");
    }

    #[test]
    fn a_sheet_says_in_one_line_how_many_it_placed_nowhere_and_the_first_reason() {
        let finding = |rows: Vec<u64>, placed: &str, reason: &str| Finding {
            rows,
            placed: placed.into(),
            reason: reason.into(),
            clues: Vec::new(),
            landmark: None,
        };
        let findings = [
            finding(vec![4], "Poland", "No sign of the city."),
            finding(vec![5], "", "A generic hotel room."),
            finding(vec![6], "", ""),
        ];
        assert_eq!(
            sheet_note("Sheet 3", 41, Task::Locate, 14, 0, &findings),
            "Sheet 3: answered in 41 s, 12 located (1 of them in part), 2 with no place found: A generic hotel room.…"
        );
        // Only in part: the reason goes with that.
        assert_eq!(
            sheet_note("Sheet 1", 9, Task::Locate, 3, 1, &findings[..1]),
            "Sheet 1: answered in 9 s, 1 missing from the answer, 3 located (1 of them in part): No sign of the city."
        );
        // A scene placed nowhere: one finding for all its photos.
        assert_eq!(
            sheet_note("Sheet 2", 20, Task::Locate, 7, 0, &[finding(vec![1, 2, 3, 4, 5, 6, 7], "", "")]),
            "Sheet 2: answered in 20 s, 0 located, 7 with no place found: the model gave no reason"
        );
        assert_eq!(sheet_note("Sheet 4", 30, Task::Locate, 36, 0, &[]), "Sheet 4: answered in 30 s, 36 located");
        assert_eq!(
            sheet_note("Sheet 5", 30, Task::Describe, 35, 1, &[]),
            "Sheet 5: answered in 30 s, 35 described, 1 missing from the answer"
        );
    }

    #[test]
    fn the_events_log_names_the_first_photos_and_counts_the_rest() {
        let names: Vec<String> = (1..=NAMES_SHOWN).map(|n| format!("DSCF{n}.RAF")).collect();
        let line = photos_line(&names, 45);
        assert!(line.starts_with("photos: DSCF1.RAF, DSCF2.RAF,"), "{line}");
        assert!(line.ends_with("DSCF20.RAF and 25 more"), "{line}");
        assert_eq!(photos_line(&names[..2], 2), "photos: DSCF1.RAF, DSCF2.RAF");
    }
}
