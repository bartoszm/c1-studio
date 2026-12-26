//! `c1cat book`: a project's books listed, and one exported, as the app's Export window
//! does it.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::bail;
use c1export::Level;
use c1export::impose::{Blanks, Flip, Imposition, PrintRun};
use c1export_html::{Form, Sharing};
use c1index::library::{ExportFormat, ExportPreset, FinalMatch, FinalState, Finals};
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
        "{} of {}: print on both sides, flip on the {edge} edge, at actual size (100%). Pages at {:.0}% of the book's size.",
        if run.papers == 1 { "1 sheet".to_owned() } else { format!("{} sheets", run.papers) },
        run.paper.name(),
        run.scale * 100.0
    );
    let blanks = run.blanks_first + run.blanks_before_last + run.blanks_last;
    if blanks > 0 {
        out += &format!(" Blank pages added: {blanks}.");
    }
    if let Some(flip) = run.cover {
        let edge = if flip == Flip::Long { "long" } else { "short" };
        out += &format!(" The cover is 1 more sheet, in its own file: flip on the {edge} edge.");
    }
    if run.marks == Some(true) {
        out += " Trim to the marks at the corners at the end.";
    }
    if run.creep > 0.0 {
        out += &format!(" Pages are moved up to {:.1} mm towards the fold.", run.creep);
    }
    if run.spare_half {
        out += " Once cut, the last lower half is empty and spare.";
    }
    out
}

/// The photos' final files in `folder`, with those `picks` give by their originals' names
/// (`DSCF2731=file`, the name with or without its extension).
fn finals_of(
    session: &Session,
    edition: EditionId,
    preset: &ExportPreset,
    folder: PathBuf,
    picks: &[String],
) -> anyhow::Result<Finals> {
    let mut finals = Finals { folder, picked: BTreeMap::new() };
    if picks.is_empty() {
        return Ok(finals);
    }
    let plan = session.library.edition_export_plan(edition, preset, Some(&finals))?;
    let photos = plan.finals.map(|f| f.photos).unwrap_or_default();
    for pick in picks {
        let Some((name, file)) = pick.split_once('=') else { bail!("--pick {pick:?}: give it as NAME=FILE") };
        let name = name.trim().to_lowercase();
        let stem = |n: &str| Path::new(n).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
        let keys: Vec<&str> = photos
            .iter()
            .filter(|p| p.name.to_lowercase() == name || stem(&p.name) == name)
            .map(|p| p.key.as_str())
            .collect();
        if keys.is_empty() {
            bail!("--pick {pick:?}: no photo of the book is called {name:?}");
        }
        for key in keys {
            finals.picked.insert(key.to_owned(), PathBuf::from(file.trim()));
        }
    }
    Ok(finals)
}

/// What the folder has for each photo, and what to do where it has none or several.
fn say_finals(found: &FinalMatch) {
    let (ok, choose, missing) = found.counts();
    println!("Final files from {}: {ok} of {} found", found.folder, found.photos.len());
    for photo in found.photos.iter().filter(|p| p.state != FinalState::Found) {
        let page = photo.pages.first().map(|p| format!("page {p}: ")).unwrap_or_default();
        println!("  {page}{}: {}", photo.name, photo.why.as_deref().unwrap_or(""));
        for c in &photo.candidates {
            let alike = c.likeness.map(|l| format!(", {l}% alike")).unwrap_or_default();
            println!("    {} ({} × {}{alike})", c.name, c.size.0, c.size.1);
        }
    }
    if choose + missing > 0 {
        println!("Give each of them its file with --pick NAME=FILE.");
    }
}

/// Exports the book `book` to `out`, saying what is wrong with it. With `finals` (a folder
/// and the files picked by hand), the photos go in from their final files.
pub fn export(
    session: &Session,
    book: &str,
    out: &Path,
    preset: &ExportPreset,
    finals: Option<(PathBuf, Vec<String>)>,
    sharing: &Sharing,
) -> anyhow::Result<()> {
    let edition = find(session, book)?;
    let finals = finals.map(|(folder, picks)| finals_of(session, edition, preset, folder, &picks)).transpose()?;
    let plan = session.library.edition_export_plan(edition, preset, finals.as_ref())?;
    let zine = preset.format == ExportFormat::Zine;
    if preset.cover_apart {
        if !plan.has_cover {
            bail!("--cover-apart: the book has no cover");
        }
        c1export_pdf::check_cover(out)?;
    }
    if preset.blanks == Blanks::Last && plan.has_cover {
        bail!("--blanks last: the book has a cover, which is the booklet's back");
    }
    let how = match preset.layout {
        _ if zine && preset.form == Form::OneFile => "an online zine in one file",
        _ if zine => "an online zine in a folder",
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
    if let Some(found) = &plan.finals {
        say_finals(found);
        let (_, choose, missing) = found.counts();
        if choose + missing > 0 {
            bail!("nothing is written until every photo has its final file");
        }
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
    let mut cover = None;
    let (problems, bytes) = if zine {
        if preset.form == Form::Folder {
            c1export_html::check_folder(out, &edition.to_string())?;
        }
        let written = session.library.edition_export_zine(
            edition,
            preset,
            finals.as_ref(),
            sharing,
            &mut picture,
            &mut progress,
        )?;
        eprintln!();
        let Some(written) = written else { bail!("the export was stopped") };
        match preset.form {
            Form::Folder => written.save_folder(out, &edition.to_string(), sharing.title.trim())?,
            Form::OneFile => written.save_file(out)?,
        }
        (written.problems.clone(), written.bytes())
    } else {
        let written = session.library.edition_export(edition, preset, finals.as_ref(), &mut picture, &mut progress)?;
        eprintln!();
        let Some(written) = written else { bail!("the export was stopped") };
        written.save(out)?;
        cover = written.cover.is_some().then(|| c1export_pdf::cover_path(out));
        (written.problems, (written.pdf.len() + written.cover.map_or(0, |c| c.len())) as u64)
    };
    for problem in &problems {
        let level = if problem.level == Level::Warning { "warning" } else { "note" };
        let page = problem.page.map(|p| format!("page {p}: ")).unwrap_or_default();
        println!("{level}: {page}{}", problem.what);
    }
    let and = cover.map(|c| format!(" and {}", c.display())).unwrap_or_default();
    println!("Wrote {}{and} ({:.1} MB)", out.display(), bytes as f64 / 1e6);
    Ok(())
}
