//! Opening a source: in the background, one at a time per source, with its progress;
//! and the sources offered to open.

use super::*;

/// Opens the source the app was started with, then [`finish_opening`]. Stopped meanwhile
/// (Abort), it leaves what the window was told.
pub(crate) fn open_in_background(app: &AppHandle, spec: SourceSpec, remember: bool, run: OpenRun) {
    let app = app.clone();
    std::thread::spawn(move || {
        let OpenRun { ticket, ctl, before, done: _done } = run;
        let session = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let_go(&before, &ctl).and_then(|()| open(&spec, &ctl)).map(Arc::new).map_err(text_of)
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
pub(crate) fn finish_opening(app: &AppHandle, ticket: u64) {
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
pub(crate) struct AppVersion {
    pub(crate) version: &'static str,
    commit: &'static str,
}

pub(crate) const APP_VERSION: AppVersion = AppVersion { version: env!("C1_VERSION"), commit: env!("C1_COMMIT") };

/// Which build this is, for Settings › About and the start-up dialog.
#[tauri::command]
pub(crate) fn app_version() -> AppVersion {
    APP_VERSION
}

/// Abort in the start-up dialog: stops the open under way. When that leaves nothing to use
/// (the source the app started with, or a library whose first read was stopped), the
/// window offers to open another; otherwise the source open before stays.
#[tauri::command]
pub(crate) async fn abort_open(app: AppHandle) -> Result<(), String> {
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

pub(crate) fn sync_in_background(app: &AppHandle) {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        if let Err(e) = run_sync(&handle) {
            let _ = handle.emit("sync-failed", e);
        }
    });
}

/// A flag that a thread can sleep on until it is set.
#[derive(Default)]
pub(crate) struct Finish {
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

/// The opens whose threads are not done yet, by source.
#[derive(Default)]
pub(crate) struct OpenRuns(Mutex<Vec<(SourceSpec, Arc<Finish>)>>);

impl OpenRuns {
    /// A new open of `spec`: the earlier ones of it still under way, and what says this one is done.
    pub(crate) fn begin(&self, spec: &SourceSpec) -> (Vec<Arc<Finish>>, FinishesOnDrop) {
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
pub(crate) fn let_go(before: &[Arc<Finish>], ctl: &OpenControl) -> anyhow::Result<()> {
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
pub(crate) struct FinishesOnDrop(Arc<Finish>);

impl Drop for FinishesOnDrop {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// Sets the flag when dropped.
pub(crate) struct FinishOnDrop<'a>(pub(crate) &'a Finish);

impl Drop for FinishOnDrop<'_> {
    fn drop(&mut self) {
        self.0.set();
    }
}

/// How often a running sync is asked how far the source has got.
pub(crate) const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// Until `done`, tells the window how far the source's work has got (`source-progress`,
/// and the start-up dialog while it shows), then that there is none.
pub(crate) fn report_progress(app: &AppHandle, s: &Session, done: &Finish) {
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
pub(crate) async fn rescan(app: AppHandle) -> Result<(), String> {
    let s = app.state::<App>().session()?;
    s.source.rescan().map_err(text)?;
    s.log.event("Rescan asked for", &[]);
    sync_in_background(&app);
    Ok(())
}

/// Asks for a folder with the system's dialog.
#[tauri::command]
pub(crate) async fn pick_folder(app: AppHandle) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let picked = app.dialog().file().set_title("Photo folder").blocking_pick_folder();
        picked.map(|p| p.into_path().map(|p| p.display().to_string())).transpose().map_err(text)
    })
    .await
    .map_err(text)?
}

/// A source as the window lists it.
#[derive(Serialize)]
pub(crate) struct SourceEntry {
    #[serde(flatten)]
    spec: SourceSpec,
    /// The provider's name for its kind: "Capture One catalog".
    kind: &'static str,
    /// The file or folder name, for lists.
    name: String,
    /// Still there to be opened.
    available: bool,
}

pub(crate) fn entry(spec: &SourceSpec) -> Option<SourceEntry> {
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
pub(crate) struct ProviderView {
    id: &'static str,
    name: &'static str,
    pick: Pick,
}

/// A kind of source, and whether the app offers it.
#[derive(Serialize)]
pub(crate) struct KindView {
    id: &'static str,
    name: &'static str,
    offered: bool,
}

#[derive(Serialize)]
pub(crate) struct SourcesView {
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
pub(crate) async fn sources(app: State<'_, App>) -> Result<SourcesView, String> {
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
pub(crate) async fn set_providers(ids: Vec<String>) -> Result<(), String> {
    Offered::save(&ids)
}

/// Asks for a source of a provider's kind with the system's file or folder dialog.
#[tauri::command]
pub(crate) async fn pick_source(app: AppHandle, provider: String) -> Result<Option<String>, String> {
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
pub(crate) async fn open_source(app: AppHandle, spec: SourceSpec) -> Result<(), String> {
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
            let_go(&before, &ctl).and_then(|()| open(&spec, &ctl)).map_err(text_of)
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
pub(crate) async fn forget_source(spec: SourceSpec) -> Result<(), String> {
    Recent::forget(&spec)
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
