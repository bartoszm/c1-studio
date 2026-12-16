//! Writing the queued edits to the source: the plan, the write, backups, autosave and
//! the History setting.

use super::*;

#[tauri::command]
pub(crate) async fn pending(app: State<'_, App>) -> Result<Vec<PendingEdit>, String> {
    app.session()?.library.pending().map_err(text_of)
}

#[tauri::command]
pub(crate) async fn discard(app: State<'_, App>, keys: Vec<String>) -> Result<(), String> {
    let s = app.session()?;
    s.touched();
    s.library.discard(&keys).map_err(text_of)
}

#[tauri::command]
pub(crate) async fn resolve(app: State<'_, App>, keys: Vec<String>, keep_mine: bool) -> Result<(), String> {
    let s = app.session()?;
    s.touched();
    s.library.resolve(&keys, keep_mine).map_err(text_of)
}

/// What writing the queue to the source would do, after pulling its latest state.
#[derive(Serialize)]
pub(crate) struct WritePlan {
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
pub(crate) struct Carried {
    remaps: Vec<u64>,
    collections: Vec<u64>,
}

/// The plan, what it shows, and the queued keyword tree and album changes it carries.
pub(crate) fn plan_writes(s: &Session) -> Result<(WritePlan, c1model::ApplyPlan, Carried), String> {
    let pending = s.library.pending().map_err(text_of)?;
    let (conflicts, ready): (Vec<_>, Vec<_>) = pending.into_iter().partition(|p| p.pending.theirs.is_some());
    let changes: Vec<Change> = ready.iter().map(|p| p.pending.change.clone()).collect();
    let mut remaps = Vec::new();
    let mut blocked_remaps = Vec::new();
    let queued = s.library.remaps().map_err(text_of)?;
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
    for (seq, queued) in s.library.collection_changes().map_err(text_of)? {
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
pub(crate) struct Matched {
    apply: Vec<PendingEdit>,
    unchanged: Vec<PendingEdit>,
    /// With why each cannot be written.
    blocked: Vec<(PendingEdit, String)>,
}

/// Finds the queued edit behind each change of `plan`. The queue is indexed by photo once
/// and a change is compared only with its own photo's few edits: with an edit queued for
/// every photo of a large catalog, scanning the queue for each change took minutes.
/// (Not by the queue key: a keyword op naming several keywords has none.)
pub(crate) fn match_plan(ready: &[PendingEdit], plan: &c1model::ApplyPlan) -> Matched {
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
pub(crate) async fn write_plan(app: AppHandle) -> Result<WritePlan, String> {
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
pub(crate) struct WriteReport {
    written: usize,
    backup: Option<String>,
    /// What went wrong without undoing the write (an XMP export that failed).
    warnings: Vec<String>,
}

pub(crate) enum Outcome {
    Written(WriteReport),
    /// Nothing written: these need the user first.
    Attention {
        conflicts: usize,
        blocked: usize,
    },
}

/// Writes the queue to the source (refused while Capture One runs), unless some edit
/// conflicts with a change made there. The source's state is pulled in before and after.
pub(crate) fn write_queue(app: &AppHandle) -> Result<Outcome, String> {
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
        s.library.settle_remaps(&carried.remaps).map_err(text_of)?;
        s.library.settle_collections(&carried.collections).map_err(text_of)?;
        s.library.settle(&done).map_err(text_of)?;
        s.library.log_written(&plan.apply, carried.collections.len(), carried.remaps.len()).map_err(text_of)?;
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
pub(crate) async fn write_apply(app: AppHandle) -> Result<WriteReport, String> {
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
pub(crate) struct Backups {
    list: Vec<BackupInfo>,
    status: WriteStatus,
    /// Whether the source keeps its backups in a folder that can be opened.
    folder: bool,
}

#[tauri::command]
pub(crate) async fn backups(app: State<'_, App>) -> Result<Backups, String> {
    let s = app.session()?;
    Ok(Backups {
        list: s.source.backups().map_err(text)?,
        status: s.source.write_status(),
        folder: s.source.backup_folder().is_some(),
    })
}

/// Deletes a backup for good. The catalog is not touched, so this needs no lock on it.
#[tauri::command]
pub(crate) async fn delete_backup(app: AppHandle, id: String) -> Result<(), String> {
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
pub(crate) async fn open_backups_folder(app: State<'_, App>) -> Result<(), String> {
    let s = app.session()?;
    let dir = s.source.backup_folder().ok_or("This source keeps no backups.")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make {}: {e}", dir.display()))?;
    events::open_in_system(&dir).map_err(|e| format!("Could not open {}: {e}", dir.display()))
}

/// Puts a backup back as the catalog, then reads it in. Queued edits stay queued.
/// Returns the backup of the catalog it replaced.
#[tauri::command]
pub(crate) async fn restore_backup(app: AppHandle, id: String) -> Result<BackupInfo, String> {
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
pub(crate) enum AutosaveState {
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
pub(crate) const AUTOSAVE_QUIET: Duration = Duration::from_secs(8);

pub(crate) const AUTOSAVE_TICK: Duration = Duration::from_secs(4);

pub(crate) fn report_autosave(app: &AppHandle, s: &Session, state: AutosaveState) {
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
pub(crate) fn autosave_loop(app: AppHandle) {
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
pub(crate) async fn autosave(app: State<'_, App>) -> Result<(bool, AutosaveState), String> {
    let s = app.session()?;
    Ok((s.autosave.load(Ordering::Relaxed), s.autosave_state.lock().unwrap().clone()))
}

#[tauri::command]
pub(crate) async fn set_autosave(app: State<'_, App>, on: bool) -> Result<(), String> {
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
pub(crate) async fn settings_problem(app: State<'_, App>) -> Result<Option<String>, String> {
    Ok(app.session()?.settings_problem.clone())
}

/// Whether the History tab is on for the open catalog.
#[tauri::command]
pub(crate) async fn history_enabled(app: State<'_, App>) -> Result<bool, String> {
    Ok(app.session()?.library.history_on())
}

/// Turns the History tab on or off for the open catalog. Off, the change log goes on as
/// 0.5 kept it (without what changes replaced), and nothing reads it as history. Kept in
/// the library, so `c1cat` follows it too; nothing changes when it cannot be saved.
#[tauri::command]
pub(crate) async fn set_history(app: State<'_, App>, on: bool) -> Result<(), String> {
    app.session()?.library.set_history(on).map_err(text)
}

#[cfg(test)]
mod tests {
    use super::*;
    use c1model::SourceId;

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
