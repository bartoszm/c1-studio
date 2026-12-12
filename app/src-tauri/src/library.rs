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
use serde_json::Value;

use crate::projects::unknown_field;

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

/// The library as read: `fresh` when it starts anew (to be written), `kept` when the file
/// there must not be written over (a newer build's, or one that could not be read).
struct Read {
    library: Library,
    problem: Option<String>,
    fresh: bool,
    kept: bool,
}

/// The library in `path`: none there yet is the first frames (written). One of a newer
/// build is read as far as it goes, and not written over; nor is one that cannot be read
/// now (locked, no access): the first frames are shown meanwhile.
fn read(path: &Path) -> Read {
    let seeded = |problem: Option<String>, fresh, kept| Read { library: Library::seeded(), problem, fresh, kept };
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return seeded(None, true, false),
        Err(e) => {
            return seeded(Some(format!("could not read {}: {e}; it is left as it is", path.display())), false, true);
        }
    };
    let newer = "the library was written by a newer C1 Studio: it is shown, not changed";
    let value = serde_json::from_slice::<Value>(&bytes);
    let by_schema = value.as_ref().is_ok_and(|v| v["schema"].as_u64().is_some_and(|n| n > LIBRARY_SCHEMA as u64));
    match value.and_then(|v| Ok((serde_json::from_value::<Library>(v.clone())?, v))) {
        // Written over, what only a newer build knows would be lost.
        Ok((library, sent)) if by_schema || !reads_whole(&library, &sent) => {
            Read { library, problem: Some(newer.into()), fresh: false, kept: true }
        }
        Ok((library, _)) => Read { library, problem: None, fresh: false, kept: false },
        // A newer build's that this one cannot read at all: left as it is.
        Err(_) if by_schema => seeded(Some(newer.into()), false, true),
        Err(e) => {
            let bad = free_name(path);
            match std::fs::rename(path, &bad) {
                Ok(()) => seeded(
                    Some(format!(
                        "{} is unreadable ({e}); set aside as {}. The library starts again.",
                        path.display(),
                        bad.display()
                    )),
                    true,
                    false,
                ),
                Err(r) => seeded(
                    Some(format!("{} is unreadable ({e}) and could not be set aside: {r}", path.display())),
                    false,
                    true,
                ),
            }
        }
    }
}

/// Whether `library` holds everything the file (`sent`) does: no frame or field this build
/// does not know.
fn reads_whole(library: &Library, sent: &Value) -> bool {
    library.frames.iter().all(FrameType::is_known)
        && serde_json::to_value(library).is_ok_and(|read| unknown_field(sent, &read).is_none())
}

/// Where a library that does not read is set aside: `library.json.bad`, or the first of
/// `.bad2`, `.bad3`... that is free, so none set aside before is lost.
fn free_name(path: &Path) -> PathBuf {
    let first = path.with_extension("json.bad");
    if !first.exists() {
        return first;
    }
    (2..).map(|n| path.with_extension(format!("json.bad{n}"))).find(|p| !p.exists()).expect("some name is free")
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
    let Read { library, mut problem, fresh, .. } = read(path);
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
    let Read { mut library, problem, kept, .. } = read(path);
    if kept {
        return Err(problem.unwrap_or_else(|| "the library cannot be changed now".into()));
    }
    change(&mut library).map_err(|e| e.to_string())?;
    write(path, &library).map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(LibraryView { library, problem: None })
}

#[tauri::command(async)]
pub fn library_get() -> LibraryView {
    let _held = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    load(&path())
}

/// Keeps a frame: in place of the one with its id, else added at the end.
#[tauri::command(async)]
pub fn library_save_frame(frame: FrameType) -> Result<LibraryView, String> {
    change(&path(), |lib| lib.save_frame(frame))
}

/// Takes a frame out of the library; shows keep their copies.
#[tauri::command(async)]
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
            outer: false,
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
        // A second one does not take the first one's place.
        std::fs::write(&p, b"[ nor this").unwrap();
        load(&p);
        assert_eq!(std::fs::read(d.join("library.json.bad")).unwrap(), b"{ not json");
        assert_eq!(std::fs::read(d.join("library.json.bad2")).unwrap(), b"[ nor this");
        let frame = |size: &str, more: &str| {
            let id = FrameTypeId::new();
            format!(
                r#"{{"schema":1,"frames":[{{"id":"{id}","name":"o","size":{size},"mat_mm":0,"face_mm":0{more}}}]}}"#
            )
        };
        let exact = r#"{"type":"exact","w_mm":500,"h_mm":700,"turns":true}"#;
        for newer in [
            r#"{"schema":99,"frames":[]}"#.to_owned(),
            r#"{"schema":99,"frames":{"by_id":{}}}"#.to_owned(),
            // The same schema, with a frame or a field this build does not know.
            frame(r#"{"type":"oval"}"#, ""),
            frame(exact, r#","glazing":"museum""#),
        ] {
            std::fs::write(&p, &newer).unwrap();
            assert!(load(&p).problem.is_some());
            assert!(change(&p, |lib| lib.remove_frame(FrameTypeId::new())).is_err());
            assert_eq!(std::fs::read_to_string(&p).unwrap(), newer, "a newer build's library is left as it is");
        }
        // One without a field added since is this build's to change.
        std::fs::write(&p, frame(exact, "")).unwrap();
        assert!(load(&p).problem.is_none() && change(&p, |_| Ok(())).is_ok());
    }
}
