//! The user's library (frames for exhibitions; later walls, book setups and page layouts):
//! one file for the user, `library.json` in the config folder, shared by every catalog and
//! kept across reinstalls. It is written whole or not at all; one that does not read is set
//! aside as `library.json.bad` and the library starts again from its first frames, which
//! the window is told. Changes to it are not a show's: shows keep copies of what they use.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use c1model::provider::config_root;
use c1projects::frames::{FrameType, FrameTypeId, LIBRARY_SCHEMA, Library};
use serde::Serialize;

/// One change to the library at a time: read, change, write.
static LOCK: Mutex<()> = Mutex::new(());

fn path() -> PathBuf {
    config_root().join("library.json")
}

/// The library as the window gets it, and what went wrong reading it (said once).
#[derive(Serialize)]
pub struct LibraryView {
    #[serde(flatten)]
    library: Library,
    problem: Option<String>,
}

/// The library in `path`: none there yet is the first frames (written). One of a newer
/// schema is read as far as it goes, and not written over.
fn read(path: &Path) -> (Library, Option<String>, bool) {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Library::seeded(), None, true),
        Err(e) => return (Library::seeded(), Some(format!("could not read {}: {e}", path.display())), false),
    };
    match serde_json::from_slice::<Library>(&bytes) {
        Ok(lib) if lib.schema > LIBRARY_SCHEMA => {
            (lib, Some("the library was written by a newer C1 Studio: it is shown, not changed".into()), false)
        }
        Ok(lib) => (lib, None, false),
        Err(e) => {
            let bad = path.with_extension("json.bad");
            let kept = match std::fs::rename(path, &bad) {
                Ok(()) => format!("set aside as {}", bad.display()),
                Err(e) => format!("could not set it aside: {e}"),
            };
            (
                Library::seeded(),
                Some(format!("{} is unreadable ({e}); {kept}. The library starts again.", path.display())),
                true,
            )
        }
    }
}

/// Writes the library whole or not at all: into a file beside it, then over it.
fn write(path: &Path, library: &Library) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = serde_json::to_vec_pretty(library)?;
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

/// The library at `path`, written first when it starts anew.
fn load(path: &Path) -> LibraryView {
    let (library, mut problem, fresh) = read(path);
    if fresh && let Err(e) = write(path, &library) {
        problem.get_or_insert(format!("could not write {}: {e}", path.display()));
    }
    LibraryView { library, problem }
}

/// `change` made to the library at `path`, and written.
fn change(
    path: &Path,
    change: impl FnOnce(&mut Library) -> Result<(), c1projects::Error>,
) -> Result<LibraryView, String> {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut library, problem, _) = read(path);
    if library.schema > LIBRARY_SCHEMA {
        return Err(problem.unwrap_or_default());
    }
    change(&mut library).map_err(|e| e.to_string())?;
    write(path, &library).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(LibraryView { library, problem: None })
}

#[tauri::command]
pub fn library_get() -> LibraryView {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load(&path())
}

/// Keeps a frame: in place of the one with its id, else added at the end.
#[tauri::command]
pub fn library_save_frame(frame: FrameType) -> Result<LibraryView, String> {
    change(&path(), |lib| lib.save_frame(frame))
}

/// Takes a frame out of the library; shows keep their copies.
#[tauri::command]
pub fn library_remove_frame(id: FrameTypeId) -> Result<LibraryView, String> {
    change(&path(), |lib| lib.remove_frame(id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use c1projects::frames::{Fit, FrameSize};

    fn dir() -> PathBuf {
        let d = std::env::temp_dir().join(format!("c1lib-{}", FrameTypeId::new()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_library_starts_with_its_frames_and_keeps_what_is_saved() {
        let p = dir().join("library.json");
        let first = load(&p);
        assert!(first.problem.is_none() && first.library.frames.len() == 8);
        assert!(p.exists(), "written on first use");
        let frame = FrameType {
            id: FrameTypeId::new(),
            name: "Square".into(),
            size: FrameSize::Exact { w_mm: 400, h_mm: 400, turns: false },
            mat_mm: 40,
            face_mm: 15,
            fit: Fit::Fill,
        };
        let saved = change(&p, |lib| lib.save_frame(frame.clone())).unwrap();
        assert_eq!(saved.library.frames.len(), 9);
        assert_eq!(load(&p).library.frames.last(), Some(&frame));
        assert!(change(&p, |lib| lib.save_frame(FrameType { mat_mm: 250, ..frame.clone() })).is_err());
        change(&p, |lib| lib.remove_frame(frame.id)).unwrap();
        assert_eq!(load(&p).library.frames.len(), 8);
        assert!(!p.with_extension("json.tmp").exists());
    }

    #[test]
    fn an_unreadable_library_is_set_aside_and_one_of_a_newer_build_is_not_written_over() {
        let d = dir();
        let p = d.join("library.json");
        std::fs::write(&p, b"{ not json").unwrap();
        let got = load(&p);
        assert!(got.problem.as_deref().is_some_and(|s| s.contains("set aside")));
        assert!(d.join("library.json.bad").exists() && got.library.frames.len() == 8);
        std::fs::write(&p, br#"{"schema":99,"frames":[]}"#).unwrap();
        assert!(load(&p).problem.is_some());
        assert!(change(&p, |lib| lib.remove_frame(FrameTypeId::new())).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), r#"{"schema":99,"frames":[]}"#);
    }
}
