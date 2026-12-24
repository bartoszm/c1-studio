//! `c1cat bench projects`: the speed gate of projects, on a made-up version of 1000 slots.
//!
//! What the app does on every change in the Projects tab is timed as it does it: apply a
//! batch of ops at the head and keep it as a revision (`ProjectBook::edit`, one redb
//! transaction), and read a version at its head (`ProjectBook::doc`: the nearest snapshot
//! and the ops after it). Then thousands of random moves, of one slot or several, within
//! a section and across sections, are kept one by one; the book is opened again and must
//! hold every slot once. Last, the history of those thousands of revisions is listed, as
//! the history panel does, and the version is compared with a copy of it changed hundreds
//! of times (`c1projects::diff`: two versions of 1000 slots), every change carried over;
//! the same two with no id in common (matched by photo); every change cherry-picked as one
//! revision; the history panel's page reads; and a restore back over the whole history
//! and forward again. Then a book of the version (an edition): laid out from the sequence
//! (`c1projects::book::layout`, and `ProjectBook::book_layout` as the window reads it), and
//! changed as the book window changes it (`ProjectBook::act`: frames moved, templates set,
//! layouts of pages, one or several at once, the default layout, crops), every slot laid
//! out once after. Last, the History: a version of 5000 revisions made as people work (sessions
//! of 14 to 37 edits, one to three a day, some undone, some closed by a checkpoint) opened
//! (`ProjectBook::timeline`, the newest sessions and what each changed), an older page,
//! the thumbnails of 8 states (`glances`), and the cards of 10 versions (`version_cards`).

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure};
use c1index::OpenControl;
use c1index::projects::{DocView, EditionLayout, GLANCES_MAX, HistoryPage, ProjectBook, TimelineQuery};
use c1projects::book::{self, Action, BookLayout, Near, Pairs, Side};
use c1projects::crop::Crop;
use c1projects::edition::{Content, EditionId, EditionKind, InsertKind, PageDefault, Place, Rect, Template};
use c1projects::frames::Fit;
use c1projects::history::Batch;
use c1projects::walls::{self, Arrange, ArrangeKind, WallsLayout};
use c1projects::{Doc, Op, PhotoRef, SectionId, Slot, SlotId, SlotKind, VersionId, diff};
use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};

pub struct Config {
    pub slots: usize,
    pub sections: usize,
    pub edits: usize,
    pub moves: usize,
    pub seed: u64,
    /// Where the bench's own file ([`FILE`]) goes; a new temporary folder for none.
    pub dir: Option<PathBuf>,
}

/// The gate from the plan, in milliseconds.
const EDIT_P95_MAX: f64 = 20.0;
const OPEN_MAX: f64 = 50.0;
/// Two versions of 1000 slots each compared.
const DIFF_MAX: f64 = 50.0;
/// The history panel's read after an edit: a page of the newest revisions.
const PAGE_MAX: f64 = 20.0;
/// A change made in the book window (`project_edition_act`), as an edit.
const ACT_P95_MAX: f64 = 20.0;
/// The book read as the window opens it: the edition and the version at their heads, laid out.
const LAYOUT_MAX: f64 = 50.0;
/// The History opened on a version of [`HISTORY_REVS`] revisions: its newest sessions.
const TIMELINE_MAX: f64 = 150.0;
/// The thumbnails of [`GLANCES_MAX`] states of it.
const GLANCES_TIME_MAX: f64 = 80.0;
/// The versions popover: the cards of [`CARDS`] versions.
const CARDS_MAX: f64 = 100.0;
const HISTORY_REVS: usize = 5000;
const CARDS: usize = 10;
/// The photos a card or a glance shows.
const TILES: usize = 8;
/// Changes made in the book window, timed.
const ACTS: usize = 300;
/// The revisions the panel reads at first.
const HISTORY_PAGE: usize = 100;
/// Times the history, the diff and the comparison are timed.
const TIMES: usize = 30;
/// Edits made to the copy compared with the version.
const COPY_EDITS: usize = 300;
/// An exhibition's walls: as many, each this wide (mm), hung in two rows.
const WALLS: usize = 20;
const WALL_W: u32 = 25_000;
/// The bench's own file: never `projects.redb`, so a library folder given as `--dir`
/// keeps its projects.
const FILE: &str = "bench-projects.redb";
/// Every so many slots is a stack of this many photos.
const STACK_EVERY: usize = 5;
const STACK: usize = 3;

pub fn run(c: &Config) -> anyhow::Result<()> {
    if cfg!(debug_assertions) {
        eprintln!("warning: debug build; the gate is meant for `cargo run --release -p c1cat -- bench projects`");
    }
    ensure!(c.slots >= 10 && c.sections >= 1, "need at least 10 slots and a section");
    let temp = tempfile::tempdir()?;
    let dir = c.dir.clone().unwrap_or_else(|| temp.path().to_owned());
    std::fs::create_dir_all(&dir)?;
    let path = dir.join(FILE);
    if path.exists() {
        bail!("{} is there already: remove it, or give another --dir", path.display());
    }
    let mut rng = SmallRng::seed_from_u64(c.seed);
    let book = ProjectBook::open(&path, &OpenControl::default())?;
    let project = book.create("bench", 0)?;
    let version = project.current;
    let started = Instant::now();
    let mut doc = book.edit(version, batch(fill(&book, version, c)?, 1))?.doc;
    println!(
        "project   {} slots in {} sections, {} photos pooled, made in {:.0} ms",
        doc.sequence.slots().count(),
        doc.sequence.sections.len(),
        doc.pool.len(),
        started.elapsed().as_secs_f64() * 1000.0
    );

    // Edits as the tab makes them, each read back at its head as a window opening it would.
    let (mut edits, mut opens) = (Vec::with_capacity(c.edits), Vec::with_capacity(c.edits));
    for n in 0..c.edits {
        let ops = random_edit(&mut rng, &doc);
        let started = Instant::now();
        let view = book.edit(version, batch(ops, 10_000 * (n as i64 + 2)))?;
        edits.push(started.elapsed());
        let started = Instant::now();
        let opened = book.doc(version)?;
        opens.push(started.elapsed());
        ensure!(opened.doc == view.doc, "the version read back differs from the one edited");
        doc = view.doc;
    }

    // Moves, kept one by one; then the book opened again must hold every slot once.
    let mut expected: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    expected.sort();
    let started = Instant::now();
    for n in 0..c.moves {
        let op = random_move(&mut rng, &doc);
        doc = book.edit(version, batch(vec![op], 10_000 * (n as i64 + c.edits as i64 + 2)))?.doc;
    }
    let moves = started.elapsed();
    drop(book);
    let started = Instant::now();
    let book = ProjectBook::open(&path, &OpenControl::default())?;
    let reopened: DocView = book.doc(version)?;
    let cold = started.elapsed();
    let mut found: Vec<SlotId> = reopened.doc.sequence.slots().map(|s| s.id).collect();
    found.sort();
    let kept = found == expected && reopened.doc == doc;
    let size = path.metadata().map_or(0, |m| m.len());

    // The history panel opened on the version of thousands of revisions.
    let mut histories = Vec::with_capacity(TIMES);
    for _ in 0..TIMES {
        let started = Instant::now();
        let listed = book.history(version)?;
        histories.push(started.elapsed());
        ensure!(listed.revisions.len() as u64 == reopened.rev + 1, "the history lists every revision");
    }

    // Two versions of 1000 slots compared: a copy of the version, changed as the tab
    // changes it, against the version itself; then every change carried over.
    let (_, copy) = book.fork(version, None, "bench copy", 0)?;
    let mut theirs = book.doc(copy)?.doc;
    for n in 0..COPY_EDITS {
        let ops = random_edit(&mut rng, &theirs);
        theirs = book.edit(copy, batch(ops, 10_000 * n as i64))?.doc;
    }
    let (mut diffs, mut compares, mut carries) = (Vec::new(), Vec::new(), Vec::new());
    let mut changes = 0;
    for _ in 0..TIMES {
        let started = Instant::now();
        let d = diff::diff(&doc, &theirs);
        diffs.push(started.elapsed());
        changes = d.changes.len();
        let started = Instant::now();
        let ops = d.to_ops(&doc, &theirs, |_| true)?;
        carries.push(started.elapsed());
        let mut carried = doc.clone();
        c1projects::apply(&mut carried, &ops)?;
        ensure!(diff::diff(&carried, &theirs).is_empty(), "every change carried makes the two the same");
        let started = Instant::now();
        book.compare(version, copy)?;
        compares.push(started.elapsed());
    }

    // The same two, as versions made apart (no slot id in common): matched by photo.
    let mut apart = theirs.clone();
    for section in &mut apart.sequence.sections {
        section.id = SectionId::new();
        for slot in &mut section.slots {
            slot.id = SlotId::new();
        }
    }
    let mut by_photo = Vec::with_capacity(TIMES);
    let mut photo_changes = 0;
    for _ in 0..TIMES {
        let started = Instant::now();
        let d = diff::diff(&doc, &apart);
        by_photo.push(started.elapsed());
        ensure!(d.matching == diff::Matching::Photos, "versions with no id in common are matched by photo");
        photo_changes = d.changes.len();
    }

    // Every change of the copy brought into the version, as one revision, then undone.
    let mut picks = Vec::with_capacity(TIMES);
    for n in 0..TIMES {
        let seen = book.compare(version, copy)?;
        let keys: Vec<String> = seen.changes.iter().map(|e| e.key.clone()).collect();
        let started = Instant::now();
        let picked = book.cherry_pick(version, copy, &seen.heads, &keys, "bench".into(), 20_000 + n as i64)?;
        picks.push(started.elapsed());
        ensure!(diff::diff(&picked.doc, &theirs).is_empty(), "every change picked makes the two the same");
        book.undo(version)?;
    }

    // The history panel after an edit: the newest page, and what is new since.
    let (mut pages, mut since) = (Vec::with_capacity(TIMES), Vec::with_capacity(TIMES));
    let last = book.doc(version)?.rev;
    for _ in 0..TIMES {
        let started = Instant::now();
        let page = book.history_page(version, &HistoryPage { newest: Some(HISTORY_PAGE), ..HistoryPage::default() })?;
        pages.push(started.elapsed());
        ensure!(page.revisions.len() == HISTORY_PAGE, "a page of the newest");
        let started = Instant::now();
        book.history_page(
            version,
            &HistoryPage { after: Some(last - 1), newest: Some(HISTORY_PAGE), ..HistoryPage::default() },
        )?;
        since.push(started.elapsed());
    }

    // Restore back to the first revisions of the long history and forward to the head
    // again: the head's path walked revision by revision, then the version read there.
    let head = book.doc(version)?.rev;
    let (mut backs, mut forwards) = (Vec::with_capacity(TIMES), Vec::with_capacity(TIMES));
    for _ in 0..TIMES {
        let started = Instant::now();
        book.restore(version, 1)?;
        backs.push(started.elapsed());
        let started = Instant::now();
        let at = book.restore(version, head)?;
        forwards.push(started.elapsed());
        ensure!(at.doc == doc, "restored forward, the version as it was");
    }

    // A book of the version: laid out, then changed as the book window changes it.
    let edition = book.create_edition(project.id, "bench book", Some(version), 0)?.edition;
    let pairs = Pairs::of(&book.project(project.id)?.meta);
    let (mut lays, mut reads) = (Vec::with_capacity(TIMES), Vec::with_capacity(TIMES));
    let mut laid = book.book_layout(edition)?;
    for _ in 0..TIMES {
        let started = Instant::now();
        book::layout(&laid.view.doc, &doc, pairs);
        lays.push(started.elapsed());
        let started = Instant::now();
        laid = book.book_layout(edition)?;
        reads.push(started.elapsed());
    }
    let spreads = laid.book.spreads.len();
    // Changes as the window makes them: half go on dragging the frame moved last (0.4 s
    // later, joined to its step), the others come 30 s on. Only those the book takes are
    // timed; one it refuses (a template the inside cover cannot take) is counted apart.
    let mut at = 0;
    let mut acts = Acts::default();
    acts.run(&book, edition, &mut laid, &mut rng, &mut at)?;
    let mut held: Vec<SlotId> = laid.book.spreads.iter().flat_map(|s| s.slots.iter().copied()).collect();
    held.sort();
    let whole = held == expected;
    let pinned = laid.book.spreads.iter().filter(|s| s.pinned).count();
    // Every spread pinned, as a book worked through: the most the layout keeps.
    // Pinned one by one, laid out again after each: pinning one can send photos on, so
    // the spreads after it are laid out anew.
    while let Some(spread) = laid.book.spreads.iter().find(|s| !s.pinned).cloned() {
        at += 30_000;
        let pin = match spread.frames.first() {
            Some(f) => Action::MoveFrame { spread: spread.id, frame: f.id, rect: f.rect },
            None => Action::SetTemplate { spread: spread.id, side: Side::Right, template: spread.template[1] },
        };
        let before = laid.book.spreads.iter().filter(|s| s.pinned).count();
        book.act(edition, &[pin], "pin".into(), at)?;
        laid = book.book_layout(edition)?;
        ensure!(laid.book.spreads.iter().filter(|s| s.pinned).count() > before, "a spread pinned");
    }
    let all_pinned = laid.book.spreads.iter().filter(|s| s.pinned).count();
    let mut pinned_reads = Vec::with_capacity(TIMES);
    for _ in 0..TIMES {
        let started = Instant::now();
        laid = book.book_layout(edition)?;
        pinned_reads.push(started.elapsed());
    }
    let mut pinned_acts = Acts::default();
    pinned_acts.run(&book, edition, &mut laid, &mut rng, &mut at)?;

    // An exhibition of the version on twenty walls, hung and then changed as its window
    // changes it: a print dragged (and nudged on, joined to its step), traded, stepped, a
    // break, a frame of its own; every wall pinned in the end.
    let shapes = |keys: &[String]| -> anyhow::Result<HashMap<String, (u32, u32)>> {
        Ok(keys.iter().map(|k| (k.clone(), if k.len() % 3 == 0 { (2000, 3000) } else { (3000, 2000) })).collect())
    };
    let show = book
        .create_edition_of(
            project.id,
            "bench walls",
            Some(version),
            EditionKind::Walls,
            &walls::NewWall::default(),
            at,
        )?
        .edition;
    let mut hung = book.edition_layout(show, &shapes)?;
    let mut setup = Vec::new();
    for (i, w) in hung.walls.as_ref().into_iter().flat_map(|w| &w.walls).enumerate() {
        let arrange = Arrange { kind: ArrangeKind::Rows { n: 2 }, ..Arrange::default() };
        let name = format!("Wall {}", i + 1);
        setup.push(walls::Action::SetWall { wall: w.id, name, width_mm: WALL_W, height_mm: 3000, arrange });
    }
    for i in setup.len()..WALLS {
        setup.push(walls::Action::AddWall {
            before: None,
            name: format!("Wall {}", i + 1),
            like: walls::NewWall { width_mm: WALL_W, ..Default::default() },
        });
    }
    book.act_walls(show, &setup, "walls".into(), at, &shapes)?;
    hung = book.edition_layout(show, &shapes)?;
    let added: Vec<_> = hung.walls.as_ref().into_iter().flat_map(|w| &w.walls).skip(2).map(|w| w.id).collect();
    let rows = Arrange { kind: ArrangeKind::Rows { n: 2 }, ..Arrange::default() };
    let rows: Vec<_> = added
        .iter()
        .enumerate()
        .map(|(i, &wall)| walls::Action::SetWall {
            wall,
            name: format!("Wall {}", i + 3),
            width_mm: WALL_W,
            height_mm: 3000,
            arrange: rows,
        })
        .collect();
    book.act_walls(show, &rows, "rows".into(), at, &shapes)?;
    let (mut wall_lays, mut wall_reads) = (Vec::with_capacity(TIMES), Vec::with_capacity(TIMES));
    for _ in 0..TIMES {
        let started = Instant::now();
        hung = book.edition_layout(show, &shapes)?;
        wall_reads.push(started.elapsed());
        let story = book.doc(hung.version)?.doc;
        let started = Instant::now();
        walls::layout(&hung.view.doc, &story, &shapes(&walls::keys(&hung.view.doc, &story))?);
        wall_lays.push(started.elapsed());
    }
    let w = hung.walls.as_ref().ok_or_else(|| anyhow::anyhow!("walls laid out"))?;
    let (hung_walls, prints, unplaced) =
        (w.walls.len(), w.walls.iter().map(|w| w.prints.len()).sum::<usize>(), w.unplaced.len());
    let mut wall_acts = Acts::default();
    for n in 0..ACTS * 2 {
        let Some(w) = hung.walls.as_ref() else { break };
        let action = random_wall_action(&mut rng, w, n);
        at += if matches!(action, walls::Action::MovePrint { .. }) && n % 2 == 1 { 400 } else { 30_000 };
        let started = Instant::now();
        match book.act_walls(show, std::slice::from_ref(&action), "bench".into(), at, &shapes) {
            Ok(_) => wall_acts.taken.push(started.elapsed()),
            Err(_) => wall_acts.refused += 1,
        }
        hung = book.edition_layout(show, &shapes)?;
    }
    let walls_pinned = hung.walls.as_ref().map_or(0, |w| w.walls.iter().filter(|w| w.pinned).count());
    let mut pinned_wall_reads = Vec::with_capacity(TIMES);
    let pins: Vec<walls::Action> = hung
        .walls
        .iter()
        .flat_map(|w| &w.walls)
        .filter_map(|w| w.prints.first().map(|p| walls::Action::MovePrint { wall: w.id, slot: p.slot, offset: [1, 0] }))
        .collect();
    book.act_walls(show, &pins, "pin all".into(), at + 30_000, &shapes)?;
    for _ in 0..TIMES {
        let started = Instant::now();
        hung = book.edition_layout(show, &shapes)?;
        pinned_wall_reads.push(started.elapsed());
    }
    let all_walls_pinned = hung.walls.as_ref().is_some_and(|w| w.walls.iter().all(|w| w.pinned || w.prints.is_empty()));
    ensure!(all_walls_pinned, "every wall with prints pinned");

    // Story edits with books laying out the version: the one above, one with no layouts of
    // its pages' own (passed over unread), and one with some (laid out to drop those whose
    // page goes).
    book.create_edition(project.id, "bench plain", Some(version), at)?;
    let own = book.create_edition(project.id, "bench own", Some(version), at)?.edition;
    let keys: Vec<u32> =
        book.book_layout(own)?.book.spreads.iter().flat_map(|s| s.sides.iter().filter_map(|p| p.key)).collect();
    let some: Vec<u32> = keys.iter().copied().step_by(37).collect();
    book.act(own, &[Action::SetLayout { pages: some, template: Some(Template::Window) }], "bench".into(), at)?;
    let mut book_edits = Vec::with_capacity(TIMES * 4);
    doc = book.doc(version)?.doc;
    for n in 0..TIMES * 4 {
        let ops = random_edit(&mut rng, &doc);
        let started = Instant::now();
        doc = book.edit(version, batch(ops, at + 10_000 * (n as i64 + 1)))?.doc;
        book_edits.push(started.elapsed());
    }

    // The History of a version worked on as people do: sessions of 14 to 37 edits a minute
    // or so apart, one to three a day; one edit in 12 undone (the next one branches); one
    // session in 4 closed by a checkpoint.
    let (_, worked) = book.fork(version, None, "bench history", 0)?;
    let mut wdoc = book.doc(worked)?.doc;
    let (mut made, mut sessions, mut day) = (0, 0, 0i64);
    const DAY: i64 = 86_400_000;
    const HOUR: i64 = 3_600_000;
    let day0 = 1_767_600_000_000; // early January 2026
    while made < HISTORY_REVS {
        for s in 0..rng.random_range(1..=3i64) {
            let start = day0 + day * DAY + (8 + 4 * s) * HOUR;
            for e in 0..rng.random_range(14..=37i64) {
                let ops = random_edit(&mut rng, &wdoc);
                wdoc = book.edit(worked, batch(ops, start + e * 70_000))?.doc;
                if rng.random_range(0..12) == 0 {
                    wdoc = book.undo(worked)?.doc;
                }
            }
            sessions += 1;
            if rng.random_range(0..4) == 0 {
                let rev = book.doc(worked)?.rev;
                book.name_revision(worked, rev, Some(format!("checkpoint {sessions}")))?;
            }
        }
        day += 1;
        // Counted by the head: an edit that changes nothing makes no revision.
        made = book.doc(worked)?.rev as usize;
    }
    let query = TimelineQuery::default();
    let (mut timelines, mut olders, mut glances, mut cards) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut page = book.timeline(worked, &query)?;
    for _ in 0..TIMES {
        let started = Instant::now();
        page = book.timeline(worked, &query)?;
        timelines.push(started.elapsed());
    }
    ensure!(page.sessions.len() == query.sessions, "a page of the newest sessions");
    let more = page.more.ok_or_else(|| anyhow::anyhow!("older sessions"))?;
    let older = TimelineQuery { before: Some(more.before), path: more.path, ..TimelineQuery::default() };
    for _ in 0..TIMES {
        let started = Instant::now();
        book.timeline(worked, &older)?;
        olders.push(started.elapsed());
    }
    let ends: Vec<u64> = page.sessions.iter().filter_map(|s| s.end).take(GLANCES_MAX).collect();
    ensure!(ends.len() == GLANCES_MAX, "a state at the end of each session");
    for _ in 0..TIMES {
        let started = Instant::now();
        book.glances(worked, &ends, TILES)?;
        glances.push(started.elapsed());
    }
    while book.project(project.id)?.versions.len() < CARDS {
        book.fork(version, None, "bench card", 0)?;
    }
    let versions = book.project(project.id)?.versions.len();
    for _ in 0..TIMES {
        let started = Instant::now();
        let read = book.version_cards(project.id, TILES)?;
        cards.push(started.elapsed());
        ensure!(read.len() == versions, "a card for each version");
    }
    let worked_head = book.doc(worked)?.rev;

    println!("history   {} revisions, {:.1} MB on disk", reopened.rev, size as f64 / 1e6);
    println!("timeline  {worked_head} revisions in {sessions} sessions over {day} days; {versions} version cards",);
    println!(
        "book      {spreads} spreads laid out of {} slots; after {ACTS} changes {pinned} pinned; then all {all_pinned} pinned",
        doc.sequence.slots().count(),
    );
    for (name, a) in [("some pinned", &acts), ("all pinned", &pinned_acts)] {
        println!(
            "book acts {name}: {} taken ({} joined to the step before, or changing nothing), {} refused",
            a.taken.len(),
            a.joined,
            a.refused
        );
    }
    println!(
        "walls     {prints} prints on {hung_walls} walls of {:.0} m, {unplaced} without room; after {} changes {walls_pinned} pinned ({} refused)",
        WALL_W as f64 / 1000.0,
        ACTS * 2,
        wall_acts.refused
    );
    println!(
        "compare   {} slots against a copy changed {COPY_EDITS} times: {changes} changes ({photo_changes} by photo)",
        doc.sequence.slots().count()
    );
    println!();
    println!("{:<12} {:>6} {:>8} {:>8} {:>8}  gate", "", "count", "p50", "p95", "max");
    let edit_ok = percentile(&edits, 95.0) < EDIT_P95_MAX && percentile(&book_edits, 95.0) < EDIT_P95_MAX;
    let open_ok = percentile(&opens, 100.0) < OPEN_MAX;
    let diff_ok = percentile(&diffs, 100.0) < DIFF_MAX && percentile(&by_photo, 100.0) < DIFF_MAX;
    let page_ok = percentile(&pages, 100.0) < PAGE_MAX && percentile(&since, 100.0) < PAGE_MAX;
    let act_ok = percentile(&acts.taken, 95.0) < ACT_P95_MAX && percentile(&pinned_acts.taken, 95.0) < ACT_P95_MAX;
    let layout_ok = percentile(&reads, 100.0) < LAYOUT_MAX && percentile(&pinned_reads, 100.0) < LAYOUT_MAX;
    let walls_ok = percentile(&wall_reads, 100.0) < LAYOUT_MAX
        && percentile(&pinned_wall_reads, 100.0) < LAYOUT_MAX
        && percentile(&wall_acts.taken, 95.0) < ACT_P95_MAX;
    let timeline_ok = percentile(&timelines, 100.0) < TIMELINE_MAX && percentile(&olders, 100.0) < TIMELINE_MAX;
    let glances_ok = percentile(&glances, 100.0) < GLANCES_TIME_MAX;
    let cards_ok = percentile(&cards, 100.0) < CARDS_MAX;
    row("edit", &edits, &format!("p95 < {EDIT_P95_MAX:.0} ms {}", verdict(edit_ok)));
    row("edit, books", &book_edits, "(three books lay it out, one with pages' own layouts)");
    row("open", &opens, &format!("max < {OPEN_MAX:.0} ms {}", verdict(open_ok)));
    row("open, cold", &[cold], "(the book opened again)");
    row("history", &histories, "(every revision listed)");
    row("hist page", &pages, &format!("max < {PAGE_MAX:.0} ms {}", verdict(page_ok)));
    row("hist since", &since, "(the panel after an edit)");
    row("diff", &diffs, &format!("max < {DIFF_MAX:.0} ms {}", verdict(diff_ok)));
    row("diff photo", &by_photo, "(no id in common: matched by photo)");
    row("carry all", &carries, "(to_ops of every change)");
    row("compare", &compares, "(both read at their heads, and the diff)");
    row("cherry-pick", &picks, "(every change, one revision)");
    row("restore back", &backs, &format!("(to revision 1 over {head} revisions)"));
    row("restore fwd", &forwards, "(to the head again)");
    row("book layout", &lays, "(c1projects::book::layout, in memory)");
    row("book read", &reads, &format!("max < {LAYOUT_MAX:.0} ms {}", verdict(layout_ok)));
    row("book read *", &pinned_reads, "(* every spread pinned)");
    row("book act", &acts.taken, &format!("p95 < {ACT_P95_MAX:.0} ms {}", verdict(act_ok)));
    row("book act *", &pinned_acts.taken, "(* every spread pinned)");
    row("walls lay", &wall_lays, "(c1projects::walls::layout, in memory)");
    row("walls read", &wall_reads, &format!("max < {LAYOUT_MAX:.0} ms {}", verdict(walls_ok)));
    row("walls read *", &pinned_wall_reads, "(* every wall pinned)");
    row("walls act", &wall_acts.taken, &format!("p95 < {ACT_P95_MAX:.0} ms {}", verdict(walls_ok)));
    row("timeline", &timelines, &format!("max < {TIMELINE_MAX:.0} ms {}", verdict(timeline_ok)));
    row("tl older", &olders, "(Show older sessions)");
    row("glances", &glances, &format!("max < {GLANCES_TIME_MAX:.0} ms {}", verdict(glances_ok)));
    row("cards", &cards, &format!("max < {CARDS_MAX:.0} ms {}", verdict(cards_ok)));
    println!(
        "\n{} random moves in {:.1} s ({:.2} ms each): {} slots after opening again, {}",
        c.moves,
        moves.as_secs_f64(),
        moves.as_secs_f64() * 1000.0 / c.moves.max(1) as f64,
        found.len(),
        if kept { "none lost or repeated PASS" } else { "FAIL" }
    );
    println!("{ACTS} book changes: every slot laid out once {}", if whole { "PASS" } else { "FAIL" });
    println!("times in ms");
    if !edit_ok
        || !open_ok
        || !diff_ok
        || !page_ok
        || !kept
        || !act_ok
        || !layout_ok
        || !walls_ok
        || !whole
        || !timeline_ok
        || !glances_ok
        || !cards_ok
    {
        bail!("the projects gate failed");
    }
    Ok(())
}

fn batch(ops: Vec<Op>, at: i64) -> Batch {
    Batch { ops, label: "bench".into(), coalesce: None, at }
}

/// The ops that fill the version: its photos, its sections, and `c.slots` slots dealt out
/// among them in turn, every [`STACK_EVERY`]th a stack of [`STACK`] photos.
fn fill(book: &ProjectBook, version: VersionId, c: &Config) -> anyhow::Result<Vec<Op>> {
    let first = book.doc(version)?.doc.sequence.sections[0].id;
    let mut sections = vec![first];
    let mut ops = Vec::new();
    for _ in 1..c.sections {
        let id = SectionId::new();
        ops.push(Op::AddSection { id, title: format!("Part {}", sections.len() + 1), after: sections.last().copied() });
        sections.push(id);
    }
    let mut photos = Vec::new();
    let mut slots: Vec<Vec<Slot>> = vec![Vec::new(); sections.len()];
    for n in 0..c.slots {
        let size = if n % STACK_EVERY == 0 { STACK } else { 1 };
        let stack: Vec<String> = (0..size).map(|i| format!("bench:{n}-{i}")).collect();
        photos.extend(stack.iter().map(|key| PhotoRef { key: key.clone(), name: format!("DSCF{n:04}-{key}.RAF") }));
        let kind = SlotKind::Photo { chosen: stack[0].clone(), stack };
        slots[n % sections.len()].push(Slot { id: SlotId::new(), kind, note: String::new() });
    }
    ops.insert(0, Op::AddPhotos { photos });
    for (section, slots) in sections.into_iter().zip(slots) {
        ops.push(Op::InsertSlots { section, after: None, slots });
    }
    Ok(ops)
}

/// A move of one to five slots to a random place in a random section.
fn random_move(rng: &mut SmallRng, doc: &Doc) -> Op {
    let all: Vec<SlotId> = doc.sequence.slots().map(|s| s.id).collect();
    let count = if rng.random_bool(0.5) { 1 } else { rng.random_range(2..=5) };
    let mut ids = Vec::new();
    while ids.len() < count {
        let id = all[rng.random_range(0..all.len())];
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let section = &doc.sequence.sections[rng.random_range(0..doc.sequence.sections.len())];
    let rest: Vec<SlotId> = section.slots.iter().map(|s| s.id).filter(|id| !ids.contains(id)).collect();
    let after = if rest.is_empty() { None } else { Some(rest[rng.random_range(0..rest.len())]) };
    Op::MoveSlots { ids, section: section.id, after }
}

/// A change as the tab makes them: mostly moves, then notes and choosing an alternate.
fn random_edit(rng: &mut SmallRng, doc: &Doc) -> Vec<Op> {
    let slots: Vec<&Slot> = doc.sequence.slots().collect();
    let slot = slots[rng.random_range(0..slots.len())];
    match (rng.random_range(0..10), &slot.kind) {
        (0..=5, _) => vec![random_move(rng, doc)],
        (6..=7, _) => vec![Op::NoteSlot { id: slot.id, note: format!("note {}", rng.random_range(0..1_000_000)) }],
        (_, SlotKind::Photo { stack, chosen }) => {
            let other = stack.iter().find(|k| *k != chosen).unwrap_or(chosen);
            vec![Op::Choose { id: slot.id, key: other.clone() }]
        }
        _ => vec![Op::NoteSlot { id: slot.id, note: String::new() }],
    }
}

/// Book changes timed: those the book took, how many of them joined the step before, and
/// how many it refused.
#[derive(Default)]
struct Acts {
    taken: Vec<Duration>,
    joined: usize,
    refused: usize,
}

impl Acts {
    /// [`ACTS`] changes to `edition`, half of them dragging on the frame moved last.
    fn run(
        &mut self,
        book: &ProjectBook,
        edition: EditionId,
        laid: &mut EditionLayout,
        rng: &mut SmallRng,
        at: &mut i64,
    ) -> anyhow::Result<()> {
        let mut last: Option<Action> = None;
        for _ in 0..ACTS {
            let dragging = match &last {
                Some(Action::MoveFrame { spread, frame, rect }) if rng.random_bool(0.5) => {
                    let rect = Rect { x: rect.x + rng.random_range(-0.01..0.01), ..*rect };
                    Some(Action::MoveFrame { spread: *spread, frame: *frame, rect })
                }
                _ => None,
            };
            let joins = dragging.is_some();
            *at += if joins { 400 } else { 30_000 };
            let action = dragging.unwrap_or_else(|| random_action(rng, &laid.book));
            let before = book.edition(edition)?.rev;
            let started = Instant::now();
            let done = book.act(edition, std::slice::from_ref(&action), "bench".into(), *at);
            let took = started.elapsed();
            match done {
                Ok(view) => {
                    self.taken.push(took);
                    if view.rev == before {
                        self.joined += 1;
                    }
                    *laid = book.book_layout(edition)?;
                    last = Some(action);
                }
                Err(_) => {
                    self.refused += 1;
                    last = None;
                }
            }
        }
        Ok(())
    }
}

/// A change as the book window makes them: frames moved (most), templates set, layouts of
/// pages (one, or several at once), the book's default layout, crops.
fn random_action(rng: &mut SmallRng, laid: &BookLayout) -> Action {
    let spread = &laid.spreads[rng.random_range(0..laid.spreads.len())];
    let photos: Vec<_> = spread.frames.iter().filter(|f| matches!(f.content, Content::Slot { .. })).collect();
    let slots: Vec<SlotId> = laid.spreads.iter().flat_map(|s| s.slots.iter().copied()).collect();
    let any = |rng: &mut SmallRng| slots[rng.random_range(0..slots.len())];
    let place = |rng: &mut SmallRng| if rng.random_bool(0.5) { Place::Before } else { Place::After };
    let keys: Vec<u32> =
        laid.spreads.iter().filter(|s| !s.pinned).flat_map(|s| s.sides.iter()).filter_map(|p| p.key).collect();
    let layouts =
        [Template::Full, Template::Margin, Template::Window, Template::TwoTall, Template::Four, Template::Text];
    match rng.random_range(0..16) {
        // A page's layout, or several pages' at once (a chapter's worth).
        13 | 14 if !keys.is_empty() => {
            let start = rng.random_range(0..keys.len());
            let n = if rng.random_bool(0.5) { 1 } else { rng.random_range(2..=12) };
            let pages = keys[start..(start + n).min(keys.len())].to_vec();
            let template = rng.random_bool(0.85).then(|| layouts[rng.random_range(0..layouts.len())]);
            Action::SetLayout { pages, template }
        }
        15 => {
            let all = [
                PageDefault::Whole,
                PageDefault::Margin,
                PageDefault::Full,
                PageDefault::Window,
                PageDefault::VariedByShape,
            ];
            Action::SetDefaultLayout { layout: all[rng.random_range(0..all.len())] }
        }
        // The book's own changes against the story: a page, a break, a slot elsewhere.
        10 if !slots.is_empty() => {
            let kind = if rng.random_bool(0.5) { InsertKind::Blank } else { InsertKind::Text };
            Action::InsertPage { near: Near::Slot { slot: any(rng) }, place: place(rng), kind, text: String::new() }
        }
        11 if !slots.is_empty() => Action::BreakAfter { near: Near::Slot { slot: any(rng) } },
        12 if slots.len() > 1 => {
            let (slot, anchor) = (any(rng), any(rng));
            if slot == anchor {
                return Action::Reviewed { spread: spread.id };
            }
            Action::MoveLocal { slots: vec![slot], anchor, place: place(rng) }
        }
        0..=5 if !photos.is_empty() => {
            let f = photos[rng.random_range(0..photos.len())];
            let rect = Rect {
                x: f.rect.x + rng.random_range(-0.02..0.02),
                y: f.rect.y + rng.random_range(-0.02..0.02),
                ..f.rect
            };
            Action::MoveFrame { spread: spread.id, frame: f.id, rect }
        }
        6..=7 => {
            let templates = [Template::Full, Template::Margin, Template::Window, Template::TwoTall, Template::Four];
            let side = if rng.random_bool(0.5) { Side::Left } else { Side::Right };
            Action::SetTemplate { spread: spread.id, side, template: templates[rng.random_range(0..templates.len())] }
        }
        _ => match photos.first().map(|f| &f.content) {
            Some(Content::Slot { slot }) => {
                let crop = Crop { zoom: rng.random_range(1.0..2.0), cx: 0.5, cy: 0.5 };
                Action::SetCrop { slot: *slot, crop: Some(crop) }
            }
            _ => Action::Reviewed { spread: spread.id },
        },
    }
}

/// A change as an exhibition's window makes one, on the walls as hung: every other one drags
/// on the print moved before it (`n` odd), as a run of nudges does.
fn random_wall_action(rng: &mut SmallRng, hung: &WallsLayout, n: usize) -> walls::Action {
    let on: Vec<(c1projects::walls::WallId, SlotId)> =
        hung.walls.iter().flat_map(|w| w.prints.iter().map(move |p| (w.id, p.slot))).collect();
    let pick = |rng: &mut SmallRng| on[rng.random_range(0..on.len())];
    let (wall, slot) = pick(rng);
    match rng.random_range(0..10) {
        _ if n % 2 == 1 => {
            walls::Action::MovePrint { wall, slot, offset: [rng.random_range(-300..300), rng.random_range(-200..200)] }
        }
        0..=3 => walls::Action::MovePrint { wall, slot, offset: [rng.random_range(-300..300), 0] },
        4 | 5 => walls::Action::SwapPrints { a: slot, b: pick(rng).1 },
        6 => walls::Action::Step { slot, by: if rng.random_bool(0.5) { 1 } else { -1 } },
        7 => walls::Action::BreakAfter { slot },
        8 => walls::Action::SetPrintOwn {
            slots: vec![slot],
            own: walls::Own::Fit(Some(if rng.random_bool(0.5) { Fit::Fill } else { Fit::Fit })),
        },
        _ => walls::Action::ResetWall { wall },
    }
}

fn percentile(times: &[Duration], p: f64) -> f64 {
    let mut ms: Vec<f64> = times.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    ms.sort_by(f64::total_cmp);
    ms[((p / 100.0) * (ms.len() - 1) as f64).round() as usize]
}

fn row(name: &str, times: &[Duration], gate: &str) {
    let (p50, p95, max) = (percentile(times, 50.0), percentile(times, 95.0), percentile(times, 100.0));
    println!("{name:<12} {:>6} {p50:>8.2} {p95:>8.2} {max:>8.2}  {gate}", times.len());
}

fn verdict(ok: bool) -> &'static str {
    if ok { "PASS" } else { "FAIL" }
}
