//! `c1cat bench projects`: the speed gate of projects, on a made-up version of 1000 slots.
//!
//! What the app does on every change in the Projects tab is timed as it does it: apply a
//! batch of ops at the head and keep it as a revision (`ProjectBook::edit`, one redb
//! transaction), and read a version at its head (`ProjectBook::doc`: the nearest snapshot
//! and the ops after it). Then thousands of random moves, of one slot or several, within
//! a section and across sections, are kept one by one; the book is opened again and must
//! hold every slot once.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{bail, ensure};
use c1index::OpenControl;
use c1index::projects::{DocView, ProjectBook};
use c1projects::history::Batch;
use c1projects::{Doc, Op, PhotoRef, SectionId, Slot, SlotId, SlotKind, VersionId};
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
    let version = book.create("bench", 0)?.current;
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

    println!("history   {} revisions, {:.1} MB on disk", reopened.rev, size as f64 / 1e6);
    println!();
    println!("{:<12} {:>6} {:>8} {:>8} {:>8}  gate", "", "count", "p50", "p95", "max");
    let edit_ok = percentile(&edits, 95.0) < EDIT_P95_MAX;
    let open_ok = percentile(&opens, 100.0) < OPEN_MAX;
    row("edit", &edits, &format!("p95 < {EDIT_P95_MAX:.0} ms {}", verdict(edit_ok)));
    row("open", &opens, &format!("max < {OPEN_MAX:.0} ms {}", verdict(open_ok)));
    row("open, cold", &[cold], "(the book opened again)");
    println!(
        "\n{} random moves in {:.1} s ({:.2} ms each): {} slots after opening again, {}",
        c.moves,
        moves.as_secs_f64(),
        moves.as_secs_f64() * 1000.0 / c.moves.max(1) as f64,
        found.len(),
        if kept { "none lost or repeated PASS" } else { "FAIL" }
    );
    println!("times in ms");
    if !edit_ok || !open_ok || !kept {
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
