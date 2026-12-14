//! `c1cat book`: a project's books listed, and one exported, as the app's Export window
//! does it.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, bail};
use c1export::Level;
use c1export::impose::{Flip, Imposition, PrintRun};
use c1index::library::ExportPreset;
use c1index::previews;
use c1projects::edition::{EditionId, EditionKind};

use crate::source::Session;

/// Prints every book and exhibition, project by project, with the id `book export` takes.
pub fn list(session: &Session) -> anyhow::Result<()> {
    let projects = session.library.projects();
    for project in projects.list()? {
        println!("{}", if project.meta.name.is_empty() { "(untitled project)" } else { &project.meta.name });
        for edition in projects.editions(project.id, None)? {
            let kind = match edition.kind {
                EditionKind::Book => "book",
                EditionKind::Walls => "walls",
                EditionKind::Unknown => "unknown",
            };
            println!("  {}  {kind:<7}  {}", edition.id, edition.meta.name);
        }
    }
    Ok(())
}

/// The book named by `book`: an edition's id, or a name only one book has.
fn find(session: &Session, book: &str) -> anyhow::Result<EditionId> {
    let projects = session.library.projects();
    let mut all = Vec::new();
    for project in projects.list()? {
        all.extend(projects.editions(project.id, None)?);
    }
    if let Some(edition) = all.iter().find(|e| e.id.to_string() == book) {
        return Ok(edition.id);
    }
    let named: Vec<_> = all.iter().filter(|e| e.kind == EditionKind::Book && e.meta.name == book).collect();
    match named.as_slice() {
        [one] => Ok(one.id),
        [] => bail!("no book has the id or the name {book:?} (see `c1cat book list`)"),
        many => bail!("{} books are called {book:?}: give one's id (see `c1cat book list`)", many.len()),
    }
}

/// How to print it: "24 sheets of A4: print on both sides…".
fn paper(run: &PrintRun) -> String {
    let edge = if run.flip == Flip::Long { "long" } else { "short" };
    let mut out = format!(
        "{} of A4: print on both sides, flip on the {edge} edge, at actual size (100%). Pages at {:.0}% of the book's size.",
        if run.papers == 1 { "1 sheet".to_owned() } else { format!("{} sheets", run.papers) },
        run.scale * 100.0
    );
    let blanks = run.blanks_first + run.blanks_last;
    if blanks > 0 {
        out += &format!(" Blank pages added: {blanks}.");
    }
    if run.spare_half {
        out += " Once cut, the last lower half is empty and spare.";
    }
    out
}

/// Exports the book `book` to `out`, saying what is wrong with it.
pub fn export(session: &Session, book: &str, out: &Path, preset: &ExportPreset) -> anyhow::Result<()> {
    let edition = find(session, book)?;
    let plan = session.library.edition_export_plan(edition, preset)?;
    let how = match preset.layout {
        Imposition::Singles => "one page a PDF page",
        Imposition::Spreads => "facing pages side by side",
        Imposition::OneUp => "one page on each side of the paper",
        Imposition::Booklet => "a booklet, two pages on a side",
        Imposition::BookletFour => "a booklet, four pages on a side, to cut in half",
    };
    println!(
        "{}: {} pages of {} × {} mm, {} photos, {how}{}",
        plan.name,
        plan.pages,
        plan.format.width,
        plan.format.height,
        plan.photos,
        if preset.bleed { format!(", {} mm bleed", plan.format.bleed) } else { String::new() },
    );
    if let Some(run) = &plan.run {
        println!("{}", paper(run));
    }
    let mut picture = |row: u64| {
        let Some(id) = session.library.photo_id(row) else { return Ok(None) };
        Ok(previews::large_image(session.source.as_ref(), &id, true)?.map(|large| large.jpeg))
    };
    let mut progress = |done: usize, of: usize| {
        eprint!("\r{done} of {of}");
        let _ = std::io::stderr().flush();
        true
    };
    let written = session.library.edition_export(edition, preset, &mut picture, &mut progress)?;
    eprintln!();
    let Some(written) = written else { bail!("the export was stopped") };
    std::fs::write(out, &written.pdf).with_context(|| format!("writing {}", out.display()))?;
    for problem in &written.problems {
        let level = if problem.level == Level::Warning { "warning" } else { "note" };
        let page = problem.page.map(|p| format!("page {p}: ")).unwrap_or_default();
        println!("{level}: {page}{}", problem.what);
    }
    println!("Wrote {} ({:.1} MB)", out.display(), written.pdf.len() as f64 / 1e6);
    Ok(())
}
