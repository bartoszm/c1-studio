//! `c1cat book`: a project's books listed, and one written as a PDF, as the app's Export
//! window writes it.

use std::io::Write;
use std::path::Path;

use anyhow::{Context, bail};
use c1export::Level;
use c1export::impose::Imposition;
use c1index::library::PdfPreset;
use c1index::previews;
use c1projects::edition::{EditionId, EditionKind};

use crate::source::Session;

/// Prints every book and exhibition, project by project, with the id `book pdf` takes.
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

/// Writes the book `book` as a PDF to `out`, saying what is wrong with it.
pub fn pdf(session: &Session, book: &str, out: &Path, preset: &PdfPreset) -> anyhow::Result<()> {
    let edition = find(session, book)?;
    let plan = session.library.edition_pdf_plan(edition, preset)?;
    let how = match preset.imposition {
        Imposition::Singles => "one page a PDF page",
        Imposition::Spreads => "facing pages side by side",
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
    let mut picture = |row: u64| {
        let Some(id) = session.library.photo_id(row) else { return Ok(None) };
        Ok(previews::large_image(session.source.as_ref(), &id, true)?.map(|large| large.jpeg))
    };
    let mut progress = |done: usize, of: usize| {
        eprint!("\r{done} of {of}");
        let _ = std::io::stderr().flush();
        true
    };
    let written = session.library.edition_pdf(edition, preset, &mut picture, &mut progress)?;
    eprintln!();
    let Some(written) = written else { bail!("the export was stopped") };
    save(out, &written.pdf)?;
    for problem in &written.problems {
        let level = if problem.level == Level::Warning { "warning" } else { "note" };
        let page = problem.page.map(|p| format!("page {p}: ")).unwrap_or_default();
        println!("{level}: {page}{}", problem.what);
    }
    println!("Wrote {} ({:.1} MB)", out.display(), written.pdf.len() as f64 / 1e6);
    Ok(())
}

/// Writes `bytes` to `path` whole or not at all: to a new file beside it first, then moved
/// over it, so a PDF that was there is replaced only by a whole one.
fn save(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    let Some(name) = path.file_name() else { bail!("{} is no file", path.display()) };
    let mut beside = name.to_os_string();
    beside.push(format!(".{}.part", std::process::id()));
    let part = path.with_file_name(beside);
    let named = || format!("writing {}", path.display());
    let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&part).with_context(named)?;
    let done = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    let done = done.and_then(|()| std::fs::rename(&part, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    done.with_context(named)
}
