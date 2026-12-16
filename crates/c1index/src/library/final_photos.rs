//! A book's final files: the photos as exported for print (JPEG, TIFF or PNG), found in a
//! folder by their originals' names, to go into an export in place of the previews.
//!
//! A file is a photo's when its name, without the extension, is the original's (`DSCF2731`
//! for `DSCF2731.RAF`), or the original's followed by a space, `_`, `-`, `.` or `(` and
//! anything (`DSCF2731 bw.jpg`, `DSCF2731-2.tif`). Where two originals' names both fit
//! (`DSCF2798` and `DSCF2798_1`), the longer one has it. The folder's subfolders are looked
//! in too.
//!
//! A file whose shape is not the photo's as shown is not it. Of several left, the one that
//! looks like the photo's thumbnail is taken (a hash of the picture, and black and white
//! or colour, as [`c1analysis`] measures them); when none is clearly closest, the user
//! chooses ([`FinalState::Choose`]). A photo can also be given a file by hand
//! ([`Finals::picked`]), named as it may be.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use c1analysis::ClassSettings;
use serde::{Deserialize, Serialize};

/// Where a book's final files are, and the ones chosen by hand, by photo key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Finals {
    pub folder: PathBuf,
    pub picked: BTreeMap<String, PathBuf>,
}

/// What the folder has for a book's photos.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct FinalMatch {
    pub folder: String,
    /// In the book's order.
    pub photos: Vec<FinalPhoto>,
    /// Every file named here, once: a [`FinalFile::id`] is its place.
    pub files: Vec<PathBuf>,
}

impl FinalMatch {
    /// How many photos are in each state: found, to choose, missing.
    pub fn counts(&self) -> (usize, usize, usize) {
        let of = |s: FinalState| self.photos.iter().filter(|p| p.state == s).count();
        (of(FinalState::Found), of(FinalState::Choose), of(FinalState::Missing))
    }

    /// The file each photo that has one goes in with, by key.
    pub fn found(&self) -> HashMap<String, (PathBuf, (u32, u32))> {
        self.photos
            .iter()
            .filter_map(|p| {
                let file = p.file.as_ref()?;
                Some((p.key.clone(), (self.files[file.id].clone(), file.size)))
            })
            .collect()
    }
}

/// A photo of the book, and its file in the folder.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FinalPhoto {
    pub key: String,
    /// For its thumbnail.
    pub row: Option<u64>,
    /// Its original's file name.
    pub name: String,
    /// The book's pages it is on.
    pub pages: Vec<u32>,
    pub state: FinalState,
    /// The file it goes in with: one found, chosen or given.
    pub file: Option<FinalFile>,
    /// How that file was found.
    pub how: Option<FoundBy>,
    /// The files it could be, for the user to choose from or to check, most alike first.
    pub candidates: Vec<FinalFile>,
    /// Why no file is taken, when none is: in words for the user.
    pub why: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FinalState {
    Found,
    /// Several files could be it, and none looks clearly closest.
    Choose,
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FoundBy {
    /// The one file with its name and shape.
    Name,
    /// The one of several that looks clearly most like it.
    Look,
    /// Chosen or given by the user.
    Picked,
}

/// A file a photo could be.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FinalFile {
    /// Its place in [`FinalMatch::files`].
    pub id: usize,
    /// The same for the same file in every plan: what its picture is asked for by.
    pub tag: String,
    /// Its name, and the subfolder it is in.
    pub name: String,
    /// Width and height in pixels, upright.
    pub size: (u32, u32),
    /// How much it looks like the photo, 0 to 100; none where not compared.
    pub likeness: Option<u8>,
    /// Whether it is black and white; none where not measured.
    pub mono: Option<bool>,
}

/// What a photo of the book is, for finding its file.
#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub key: String,
    pub row: Option<u64>,
    /// Its original's file name.
    pub name: String,
    pub pages: Vec<u32>,
    /// Width and height as shown (turned and cropped in the source).
    pub shown: Option<(u32, u32)>,
    /// What its thumbnail measured: its hash, and whether it is black and white.
    pub look: Option<(u64, bool)>,
}

/// The extensions of files that can be final ones.
const KINDS: [&str; 5] = ["jpg", "jpeg", "tif", "tiff", "png"];

/// Follows the name of an original in a file named after it.
const AFTER_NAME: [char; 5] = [' ', '_', '-', '.', '('];

/// How far a file's shape may be from the photo's (as a share) and still be it.
const SHAPE: f64 = 0.02;

/// A file at least this alike (0 to 100) is taken without asking, if no other is close.
/// The thumbnail and a file exported from the same photo come to 70 to 100: a thumbnail is
/// small and may be older than the last edits.
const ALIKE: u8 = 60;
/// How much more alike than the next it must be.
const AHEAD: u8 = 15;

/// The longest edge a file is measured at, and its thumbnail made.
const MEASURE_EDGE: u32 = 512;
const THUMB_EDGE: u32 = 240;

/// What a file is like, kept while it stays as it was.
#[derive(Clone)]
struct Measured {
    stamp: (u64, u64),
    size: (u32, u32),
    /// Kept whole: whether it is black and white follows the library's settings now.
    analysis: Option<c1analysis::Analysis>,
    thumb: Option<Vec<u8>>,
}

static MEASURED: Mutex<Option<HashMap<PathBuf, Measured>>> = Mutex::new(None);

/// How many files are kept measured: past it, all are let go.
const KEPT: usize = 20_000;

fn stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let at = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_nanos() as u64;
    Some((meta.len(), at))
}

/// What is known of the file at `path` still as it is, or none.
fn kept(path: &Path) -> Option<Measured> {
    let now = stamp(path)?;
    let cache = MEASURED.lock().unwrap_or_else(|e| e.into_inner());
    cache.as_ref()?.get(path).filter(|m| m.stamp == now).cloned()
}

fn keep(path: &Path, measured: Measured) {
    let mut cache = MEASURED.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() >= KEPT {
        cache.clear();
    }
    cache.insert(path.to_owned(), measured);
}

/// The size of the file at `path`, upright; none when it cannot be read.
fn size_of(path: &Path) -> Option<(u32, u32)> {
    if let Some(m) = kept(path) {
        return Some(m.size);
    }
    let size = c1image::final_size(path).ok()?;
    keep(path, Measured { stamp: stamp(path)?, size, analysis: None, thumb: None });
    Some(size)
}

/// The file at `path` measured, and its thumbnail made, once while it stays as it is.
fn measured(path: &Path) -> Option<Measured> {
    if let Some(m) = kept(path).filter(|m| m.analysis.is_some()) {
        return Some(m);
    }
    // One at a time: a large final file is read whole, and plans made one after another
    // could read several at once.
    static MEASURING: Mutex<()> = Mutex::new(());
    let _one = MEASURING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(m) = kept(path).filter(|m| m.analysis.is_some()) {
        return Some(m);
    }
    let stamp = stamp(path)?;
    let small = c1image::final_small(path, MEASURE_EDGE).ok()?;
    let analysis = c1analysis::analyse(&small);
    let thumb = c1image::encode_jpeg(&c1image::fit(small, THUMB_EDGE), 85);
    let size = kept(path).map(|m| m.size).or_else(|| c1image::final_size(path).ok())?;
    let m = Measured { stamp, size, analysis: Some(analysis), thumb: Some(thumb) };
    keep(path, m.clone());
    Some(m)
}

/// The look of the file at `path`: its hash, and whether it is black and white.
fn look_of(path: &Path, settings: &ClassSettings) -> Option<(u64, bool)> {
    let analysis = measured(path)?.analysis?;
    Some((analysis.hash, analysis.is_black_and_white(settings)))
}

/// A small JPEG of the file at `path`, for the user to tell it from others.
pub fn final_thumb(path: &Path) -> Option<Vec<u8>> {
    measured(path)?.thumb
}

/// What a file's picture is asked for by: the same for the same path in every plan.
/// A file saved again under its name gets a new one, so its old picture is not shown.
pub fn final_tag(path: &Path) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::hash::DefaultHasher::new();
    path.hash(&mut hasher);
    stamp(path).hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// How deep in subfolders, and how many files, a folder is looked through.
const DEPTH: usize = 12;
const MOST_FILES: usize = 100_000;

/// The files under `folder` that can be final ones.
fn files_in(folder: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    let mut todo = vec![(folder.to_owned(), 0)];
    while let Some((dir, depth)) = todo.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            // The folder itself must be there; a subfolder that cannot be read is passed by.
            Err(e) if dir == folder => return Err(e),
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if depth < DEPTH {
                    todo.push((path, depth + 1));
                }
            } else if out.len() >= MOST_FILES {
                break;
            } else if path.extension().is_some_and(|e| KINDS.contains(&e.to_string_lossy().to_lowercase().as_str())) {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}

/// A file's name without its extension, in lower case.
fn stem(name: &str) -> String {
    Path::new(name).file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Whether a file named `file` (its stem) is named after the original `original` (its stem).
fn named_after(file: &str, original: &str) -> bool {
    !original.is_empty()
        && file.strip_prefix(original).is_some_and(|rest| rest.is_empty() || rest.starts_with(AFTER_NAME))
}

/// How alike two pictures are, 0 to 100, from their hashes and whether each is black and
/// white: one in colour is never much like one that is not.
fn likeness((a, a_mono): (u64, bool), (b, b_mono): (u64, bool)) -> u8 {
    let distance = c1analysis::distance(a, b);
    let alike = 100u32.saturating_sub(distance * 100 / 32) as u8;
    if a_mono == b_mono { alike } else { alike.min(30) }
}

/// The files of `folder` for the photos `wanted`, with those `picked` by hand.
pub fn match_finals(
    folder: &Path,
    wanted: &[Wanted],
    picked: &BTreeMap<String, PathBuf>,
    settings: &ClassSettings,
) -> std::io::Result<FinalMatch> {
    let all = files_in(folder)?;
    let stems: Vec<String> = all.iter().map(|p| stem(&p.to_string_lossy())).collect();
    let originals: Vec<String> = wanted.iter().map(|w| stem(&w.name)).collect();
    // Each file goes to the originals with the longest name it is named after.
    let mut owner: Vec<Option<&str>> = vec![None; all.len()];
    for (at, file) in stems.iter().enumerate() {
        owner[at] = originals.iter().filter(|o| named_after(file, o)).max_by_key(|o| o.len()).map(String::as_str);
    }
    let mut out = FinalMatch { folder: folder.display().to_string(), ..FinalMatch::default() };
    let mut ids: HashMap<PathBuf, usize> = HashMap::new();
    let mut id_of = |path: &Path, out: &mut FinalMatch| {
        *ids.entry(path.to_owned()).or_insert_with(|| {
            out.files.push(path.to_owned());
            out.files.len() - 1
        })
    };
    let shown_name = |path: &Path| path.strip_prefix(folder).unwrap_or(path).display().to_string();
    for (w, original) in wanted.iter().zip(&originals) {
        let mut photo = FinalPhoto {
            key: w.key.clone(),
            row: w.row,
            name: w.name.clone(),
            pages: w.pages.clone(),
            state: FinalState::Missing,
            file: None,
            how: None,
            candidates: Vec::new(),
            why: None,
        };
        let named: Vec<&PathBuf> =
            all.iter().zip(&owner).filter(|(_, o)| **o == Some(original.as_str())).map(|(p, _)| p).collect();
        let shape = w.shown.map(|(sw, sh)| f64::from(sw) / f64::from(sh.max(1)));
        let mut fitting = Vec::new();
        let mut other_shape = 0;
        for path in named {
            let Some(size) = size_of(path) else { continue };
            let fits = shape.is_none_or(|s| (f64::from(size.0) / f64::from(size.1.max(1)) / s - 1.0).abs() <= SHAPE);
            if fits {
                fitting.push((path, size));
            } else {
                other_shape += 1;
            }
        }
        // Another photo of the book from the same original (a variant, or the same name
        // from another card): one file named after it is not surely this one's.
        let shared = originals.iter().filter(|o| *o == original).count() > 1;
        let compare = fitting.len() > 1 || shared;
        let mut candidates: Vec<FinalFile> = fitting
            .iter()
            .map(|(path, size)| {
                let look = if compare { look_of(path, settings) } else { None };
                FinalFile {
                    id: id_of(path, &mut out),
                    tag: final_tag(path),
                    name: shown_name(path),
                    size: *size,
                    likeness: look.zip(w.look).map(|(l, wl)| likeness(l, wl)),
                    mono: look.map(|(_, mono)| mono),
                }
            })
            .collect();
        candidates.sort_by_key(|c| std::cmp::Reverse(c.likeness));
        if let Some(path) = picked.get(&w.key) {
            // A file chosen stays chosen, or says why it cannot be: the others stay to choose from.
            match size_of(path) {
                Some(size) => {
                    let file = match candidates.iter().find(|c| out.files[c.id] == *path) {
                        Some(c) => c.clone(),
                        None => FinalFile {
                            id: id_of(path, &mut out),
                            tag: final_tag(path),
                            name: shown_name(path),
                            size,
                            likeness: None,
                            mono: None,
                        },
                    };
                    let elsewhere = !candidates.iter().any(|c| c.id == file.id);
                    photo.file = Some(file);
                    photo.how = Some(FoundBy::Picked);
                    photo.state = FinalState::Found;
                    if candidates.len() > 1 || (elsewhere && !candidates.is_empty()) {
                        photo.candidates = candidates;
                    }
                }
                None => {
                    photo.why = Some(format!("The file chosen, {}, cannot be read", path.display()));
                    photo.candidates = candidates;
                }
            }
            out.photos.push(photo);
            continue;
        }
        if candidates.is_empty() {
            photo.why = Some(match other_shape {
                0 => format!("No file is named after {}", w.name),
                1 => format!("A file named after {} has another shape", w.name),
                n => format!("{n} files named after {} have another shape", w.name),
            });
            out.photos.push(photo);
            continue;
        }
        let clear = match candidates.as_slice() {
            [_] if !shared => Some(FoundBy::Name),
            [one] => (one.likeness.unwrap_or(0) >= ALIKE).then_some(FoundBy::Look),
            [best, next, ..] => {
                let (b, n) = (best.likeness.unwrap_or(0), next.likeness.unwrap_or(0));
                (b >= ALIKE && b >= n.saturating_add(AHEAD)).then_some(FoundBy::Look)
            }
            [] => None,
        };
        match clear {
            Some(how) => {
                photo.state = FinalState::Found;
                photo.file = Some(candidates[0].clone());
                photo.how = Some(how);
            }
            None => {
                photo.state = FinalState::Choose;
                let files = match candidates.len() {
                    1 => format!("One file is named after {}, also the original of another photo of the book", w.name),
                    n => format!("{n} files are named after {}", w.name),
                };
                photo.why = Some(if w.look.is_none() {
                    format!("{files}, and its look is not measured yet")
                } else if candidates.len() == 1 {
                    format!("{files}, and it does not clearly look like this one")
                } else {
                    format!("{files}, and none looks clearly most like it")
                });
            }
        }
        if candidates.len() > 1 || shared {
            photo.candidates = candidates;
        }
        out.photos.push(photo);
    }
    one_photo_each(&mut out);
    Ok(out)
}

/// A file taken by look for several photos of one original is surely only one's: the
/// photo it looks clearly most like keeps it, and the others are to choose.
fn one_photo_each(out: &mut FinalMatch) {
    let mut takers: HashMap<usize, Vec<usize>> = HashMap::new();
    for (at, p) in out.photos.iter().enumerate() {
        if let (Some(FoundBy::Look), Some(file)) = (p.how, &p.file) {
            takers.entry(file.id).or_default().push(at);
        }
    }
    for ats in takers.into_values().filter(|ats| ats.len() > 1) {
        let like = |at: usize| out.photos[at].file.as_ref().and_then(|f| f.likeness).unwrap_or(0);
        let best = ats.iter().copied().max_by_key(|at| like(*at)).unwrap_or(ats[0]);
        let clear = ats.iter().filter(|at| **at != best).all(|at| like(best) >= like(*at).saturating_add(AHEAD));
        for at in ats {
            if clear && at == best {
                continue;
            }
            let photo = &mut out.photos[at];
            let name = photo.file.take().map(|f| f.name).unwrap_or_default();
            photo.state = FinalState::Choose;
            photo.how = None;
            photo.why = Some(format!("{name} looks as much like another photo of the book from the same original"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::RgbImage;

    /// A picture: a slope of light across a scene, `tone` its colour (none: grey).
    fn scene(w: u32, h: u32, seed: u32, tone: Option<[u8; 3]>) -> RgbImage {
        RgbImage::from_fn(w, h, |x, y| {
            let v = ((x * 7 + y * 3 + seed * 41) % 97 * 2 + (x * 200 / w)) as u8 / 2
                + if (x / 8 + seed).is_multiple_of(3) { 60 } else { 0 };
            match tone {
                Some([r, g, b]) => image::Rgb([v / 2 + r / 2, v / 2 + g / 2, v / 2 + b / 2]),
                None => image::Rgb([v, v, v]),
            }
        })
    }

    fn look(image: &RgbImage) -> (u64, bool) {
        let a = c1analysis::analyse(image);
        (a.hash, a.is_black_and_white(&ClassSettings::default()))
    }

    fn want(key: &str, name: &str, shown: Option<(u32, u32)>, look: Option<(u64, bool)>) -> Wanted {
        Wanted { key: key.into(), row: None, name: name.into(), pages: vec![1], shown, look }
    }

    fn put(dir: &Path, name: &str, image: &RgbImage) -> PathBuf {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        image.save(&path).unwrap();
        path
    }

    fn matched(dir: &Path, wanted: &[Wanted]) -> FinalMatch {
        match_finals(dir, wanted, &BTreeMap::new(), &ClassSettings::default()).unwrap()
    }

    fn file_of(m: &FinalMatch, key: &str) -> Option<String> {
        let p = m.photos.iter().find(|p| p.key == key).unwrap();
        p.file.as_ref().map(|f| f.name.replace('\\', "/"))
    }

    #[test]
    fn a_file_is_found_by_its_originals_name_also_in_a_subfolder_and_with_more_after_it() {
        let dir = tempfile::tempdir().unwrap();
        let colour = scene(120, 80, 1, Some([200, 60, 40]));
        put(dir.path(), "DSCF0001.jpg", &colour);
        put(dir.path(), "print/DSCF0002 final.tif", &colour);
        put(dir.path(), "DSCF0003(1).png", &colour);
        put(dir.path(), "DSCF00031.jpg", &colour);
        put(dir.path(), ".hidden/DSCF0004.jpg", &colour);
        std::fs::write(dir.path().join("DSCF0004.txt"), b"notes").unwrap();
        let wanted = [
            want("a", "DSCF0001.RAF", Some((6000, 4000)), None),
            want("b", "dscf0002.raf", Some((6000, 4000)), None),
            want("c", "DSCF0003.RAF", None, None),
            want("d", "DSCF0004.RAF", None, None),
        ];
        let m = matched(dir.path(), &wanted);
        assert_eq!(file_of(&m, "a").as_deref(), Some("DSCF0001.jpg"));
        assert_eq!(file_of(&m, "b").as_deref(), Some("print/DSCF0002 final.tif"), "case and subfolders aside");
        assert_eq!(file_of(&m, "c").as_deref(), Some("DSCF0003(1).png"), "not DSCF00031: another number");
        assert_eq!(m.photos[3].state, FinalState::Missing, "hidden folders are passed by");
        assert!(m.photos[3].why.as_deref().unwrap().contains("No file"));
        assert_eq!(m.counts(), (3, 0, 1));
        assert_eq!(m.photos[0].how, Some(FoundBy::Name));
    }

    #[test]
    fn of_two_originals_whose_names_both_fit_the_longer_one_has_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let picture = scene(90, 60, 2, None);
        put(dir.path(), "DSCF2798.jpg", &picture);
        put(dir.path(), "DSCF2798_1 bw.jpg", &picture);
        let wanted = [want("a", "DSCF2798.RAF", None, None), want("b", "DSCF2798_1.RAF", None, None)];
        let m = matched(dir.path(), &wanted);
        assert_eq!(file_of(&m, "a").as_deref(), Some("DSCF2798.jpg"));
        assert_eq!(file_of(&m, "b").as_deref(), Some("DSCF2798_1 bw.jpg"));
    }

    #[test]
    fn a_file_of_another_shape_is_not_the_photo() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "DSCF0010.jpg", &scene(80, 80, 3, None));
        let m = matched(dir.path(), &[want("a", "DSCF0010.RAF", Some((6000, 4000)), None)]);
        assert_eq!(m.photos[0].state, FinalState::Missing);
        assert!(m.photos[0].why.as_deref().unwrap().contains("another shape"), "{:?}", m.photos[0].why);
        // Cropped a hair differently on export: still it.
        put(dir.path(), "DSCF0011.jpg", &scene(301, 200, 3, None));
        let m = matched(dir.path(), &[want("b", "DSCF0011.RAF", Some((6000, 4000)), None)]);
        assert_eq!(m.photos[0].state, FinalState::Found);
    }

    #[test]
    fn of_a_colour_and_a_black_and_white_file_the_one_like_the_photo_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let colour = scene(150, 100, 4, Some([210, 80, 30]));
        let grey = scene(150, 100, 4, None);
        put(dir.path(), "DSCF2731 kolor.jpg", &colour);
        put(dir.path(), "DSCF2731 bw.jpg", &grey);
        // The book has both variants of one original.
        let wanted = [
            want("bw", "DSCF2731.RAF", Some((3, 2)), Some(look(&grey))),
            want("c", "DSCF2731.RAF", Some((3, 2)), Some(look(&colour))),
        ];
        let m = matched(dir.path(), &wanted);
        assert_eq!(file_of(&m, "bw").as_deref(), Some("DSCF2731 bw.jpg"), "{:?}", m.photos[0]);
        assert_eq!(file_of(&m, "c").as_deref(), Some("DSCF2731 kolor.jpg"), "{:?}", m.photos[1]);
        assert_eq!(m.photos[0].how, Some(FoundBy::Look));
        assert_eq!(m.photos[0].candidates.len(), 2, "the others are there to check");
        assert_eq!(m.photos[0].candidates[0].mono, Some(true));
        // Each file named once.
        assert_eq!(m.files.len(), 2);
    }

    #[test]
    fn two_files_that_look_alike_are_for_the_user_to_choose_and_a_pick_settles_it() {
        let dir = tempfile::tempdir().unwrap();
        let picture = scene(150, 100, 5, Some([40, 90, 200]));
        put(dir.path(), "DSCF2798 (1).jpg", &picture);
        let second = put(dir.path(), "DSCF2798 (2).jpg", &picture);
        let wanted = [want("a", "DSCF2798.RAF", None, Some(look(&picture)))];
        let m = matched(dir.path(), &wanted);
        assert_eq!(m.photos[0].state, FinalState::Choose);
        assert!(m.photos[0].file.is_none() && m.photos[0].candidates.len() == 2);
        assert_eq!(m.counts(), (0, 1, 0));
        // Chosen, or a file given from elsewhere, named as it may be.
        let elsewhere = tempfile::tempdir().unwrap();
        let given = put(elsewhere.path(), "final for the book.jpg", &picture);
        for path in [second, given] {
            let picked = BTreeMap::from([("a".to_owned(), path.clone())]);
            let m = match_finals(dir.path(), &wanted, &picked, &ClassSettings::default()).unwrap();
            assert_eq!((m.photos[0].state, m.photos[0].how), (FinalState::Found, Some(FoundBy::Picked)));
            assert_eq!(m.found()["a"].0, path);
        }
        // Not measured in the catalog yet: the user chooses.
        let m = matched(dir.path(), &[want("a", "DSCF2798.RAF", None, None)]);
        assert!(m.photos[0].why.as_deref().unwrap().contains("not measured"));
    }

    #[test]
    fn a_thumbnail_is_made_of_a_file_and_a_folder_that_is_not_there_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = put(dir.path(), "DSCF0020.png", &scene(600, 400, 6, None));
        let thumb = final_thumb(&path).unwrap();
        let back = image::load_from_memory(&thumb).unwrap();
        assert_eq!((back.width(), back.height()), (THUMB_EDGE, THUMB_EDGE * 2 / 3));
        assert!(match_finals(&dir.path().join("gone"), &[], &BTreeMap::new(), &ClassSettings::default()).is_err());
    }

    #[test]
    fn a_pick_can_be_changed_and_one_that_cannot_be_read_is_said_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let picture = scene(150, 100, 8, Some([90, 160, 60]));
        let first = put(dir.path(), "DSCF0030 (1).jpg", &picture);
        put(dir.path(), "DSCF0030 (2).jpg", &picture);
        let wanted = [want("a", "DSCF0030.RAF", None, Some(look(&picture)))];
        let settings = ClassSettings::default();
        let picked = BTreeMap::from([("a".to_owned(), first.clone())]);
        let m = match_finals(dir.path(), &wanted, &picked, &settings).unwrap();
        let p = &m.photos[0];
        assert_eq!((p.state, p.how), (FinalState::Found, Some(FoundBy::Picked)));
        assert_eq!(p.candidates.len(), 2, "the others stay to choose from");
        assert!(p.candidates.iter().any(|c| c.id == p.file.as_ref().unwrap().id));
        // The file chosen is gone: said, and no other is taken in its place.
        let gone = BTreeMap::from([("a".to_owned(), dir.path().join("deleted.jpg"))]);
        let m = match_finals(dir.path(), &[want("a", "DSCF0030.RAF", None, None)], &gone, &settings).unwrap();
        assert_eq!(m.photos[0].state, FinalState::Missing);
        assert!(m.photos[0].why.as_deref().unwrap().contains("cannot be read"));
        assert_eq!(m.photos[0].candidates.len(), 2);
        // A tag is the same for the same file in every plan.
        assert_eq!(final_tag(&first), final_tag(&first.clone()));
        assert_ne!(final_tag(&first), final_tag(&dir.path().join("DSCF0030 (2).jpg")));
    }

    #[test]
    fn one_file_for_two_photos_of_one_original_goes_to_the_one_it_looks_like() {
        let dir = tempfile::tempdir().unwrap();
        let colour = scene(150, 100, 9, Some([220, 120, 30]));
        let grey = scene(150, 100, 9, None);
        put(dir.path(), "DSCF0040.jpg", &grey);
        let wanted =
            [want("bw", "DSCF0040.RAF", None, Some(look(&grey))), want("c", "DSCF0040.RAF", None, Some(look(&colour)))];
        let m = matched(dir.path(), &wanted);
        assert_eq!((m.photos[0].state, m.photos[0].how), (FinalState::Found, Some(FoundBy::Look)));
        assert_eq!(m.photos[1].state, FinalState::Choose, "the colour one has no file of its own");
        assert_eq!(m.photos[1].candidates.len(), 1);
        assert!(m.photos[1].why.as_deref().unwrap().contains("another photo"), "{:?}", m.photos[1].why);
    }

    #[test]
    fn one_file_like_two_photos_of_one_original_is_neither_ones_until_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let picture = scene(150, 100, 10, Some([60, 120, 200]));
        put(dir.path(), "DSCF0050.jpg", &picture);
        let wanted = [
            want("a", "DSCF0050.RAF", None, Some(look(&picture))),
            want("b", "DSCF0050.RAF", None, Some(look(&picture))),
        ];
        let m = matched(dir.path(), &wanted);
        for p in &m.photos {
            assert_eq!((p.state, p.how), (FinalState::Choose, None), "{:?}", p.why);
            assert!(p.file.is_none() && p.candidates.len() == 1);
            assert!(p.why.as_deref().unwrap().contains("another photo"), "{:?}", p.why);
        }
    }

    #[test]
    fn likeness_is_high_for_the_same_picture_and_low_across_colour_and_grey() {
        let colour = scene(150, 100, 7, Some([200, 50, 50]));
        assert_eq!(likeness(look(&colour), look(&colour)), 100);
        assert!(likeness(look(&colour), look(&scene(150, 100, 7, None))) <= 30);
        assert!(likeness(look(&colour), look(&scene(150, 100, 99, Some([200, 50, 50])))) < ALIKE);
    }
}
