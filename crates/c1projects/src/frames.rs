//! Frames: how a print is framed on a wall, and the user's library of them.
//!
//! A frame ([`FrameType`]) is a size rule, a mat and a face:
//! - **Exact** W × H: the frame's glass is that size (turned with the photo when it
//!   `turns`). A photo of another shape is either **fitted** inside the mat's opening (the
//!   mat, or the bare paper, wider on one side) or **fills** an opening of the frame's own
//!   shape (the photo cropped).
//! - **Long edge** L: the glass's long side is L; the short side follows the photo, plus the
//!   mat, rounded up to a whole centimetre (the mat takes up what rounding adds). It always
//!   matches the photo.
//!
//! The user keeps frames in a [`Library`] (one per user, shared by every catalog). An
//! exhibition keeps copies of the frames it uses ([`ShowFrame`]): a library frame used in a
//! show is copied into it, so the show stands on its own and a change to the library never
//! reflows it unasked; the copy remembers where it came from, to be brought up to date on
//! request. Sizes are whole millimetres.

use serde::{Deserialize, Serialize};

use crate::walls::PrintSize;

id!(
    /// A frame: of the library, or an exhibition's copy (which keeps its own id).
    FrameTypeId
);

/// How a frame's size is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FrameSize {
    /// The glass is `w_mm` × `h_mm`; turned to the photo's way (upright or wide) when `turns`.
    Exact { w_mm: u32, h_mm: u32, turns: bool },
    /// The glass's long side is `long_mm`; the short side follows the photo.
    LongEdge { long_mm: u32 },
    /// A way a newer build wrote: such a frame is shown, not changed.
    #[serde(other)]
    Unknown,
}

/// What an exact frame does with a photo of another shape.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    /// The whole photo, the mat (or the paper) wider on one side.
    #[default]
    Fit,
    /// The opening keeps the frame's shape; the photo is cropped to fill it.
    Fill,
    /// A way a newer build wrote.
    #[serde(other)]
    Unknown,
}

/// A frame: its size rule, mat, face and what it does with a photo of another shape.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrameType {
    pub id: FrameTypeId,
    pub name: String,
    pub size: FrameSize,
    /// The narrowest the mat is around the photo; 0: no mat.
    #[serde(default)]
    pub mat_mm: u32,
    /// The width of the frame's face (its moulding), around the glass.
    #[serde(default)]
    pub face_mm: u32,
    #[serde(default)]
    pub fit: Fit,
    /// Whether its size is its outer edge, the face included (else the glass's). Frames of
    /// an earlier build are the glass's.
    #[serde(default)]
    pub outer: bool,
}

/// A side of a frame, in mm.
const SIDE_MM: std::ops::RangeInclusive<u32> = 50..=5000;

impl FrameType {
    /// Whether this build knows everything in it.
    pub fn is_known(&self) -> bool {
        self.size != FrameSize::Unknown && self.fit != Fit::Unknown
    }

    /// What is wrong with it, if anything.
    pub fn problem(&self) -> Option<&'static str> {
        if !self.is_known() {
            return Some("a frame only a newer C1 Studio knows");
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 80 {
            return Some("a frame has a name of up to 80 letters");
        }
        if self.mat_mm > 300 || self.face_mm > 200 {
            return Some("a mat is at most 30 cm, a frame's face at most 20 cm");
        }
        let shortest = match self.size {
            FrameSize::Exact { w_mm, h_mm, .. } => {
                if !SIDE_MM.contains(&w_mm) || !SIDE_MM.contains(&h_mm) {
                    return Some("a frame is from 5 cm to 5 m a side");
                }
                w_mm.min(h_mm)
            }
            FrameSize::LongEdge { long_mm } => {
                if !SIDE_MM.contains(&long_mm) {
                    return Some("a frame's long edge is from 5 cm to 5 m");
                }
                long_mm
            }
            FrameSize::Unknown => return Some("a frame only a newer C1 Studio knows"),
        };
        let face = if self.outer { 2 * self.face_mm } else { 0 };
        (2 * self.mat_mm + face + 10 > shortest).then_some(if self.outer {
            "the face and the mat leave no room for the photo"
        } else {
            "the mat leaves no room for the photo"
        })
    }

    /// The frame round a photo `aspect` wide to high, `fit` in place of its own (a print's
    /// choice).
    pub fn framing(&self, aspect: f64, fit: Option<Fit>) -> Framing {
        let mat = self.mat_mm as f64;
        let face = self.face_mm as f64;
        // How much of the size the face takes (an outer size has it inside).
        let inside = if self.outer { face } else { 0.0 };
        let wide = aspect >= 1.0;
        match self.size {
            FrameSize::LongEdge { long_mm } => {
                let long = long_mm as f64 - 2.0 * inside;
                let photo_long = long - 2.0 * mat;
                if photo_long <= 0.0 {
                    return Framing::empty(long.max(0.0), long.max(0.0), face);
                }
                let photo_short = if wide { photo_long / aspect } else { photo_long * aspect };
                // The size given up to a whole centimetre (the outer edge's, when that is the
                // size): the mat takes what rounding adds.
                let short = ((photo_short + 2.0 * mat + 2.0 * inside) / 10.0 - 1e-9).ceil() * 10.0 - 2.0 * inside;
                let (glass, photo) = if wide {
                    ((long, short), (photo_long, photo_short))
                } else {
                    ((short, long), (photo_short, photo_long))
                };
                Framing { glass, opening: photo, face, fitted: false, crop: 0.0, too_small: false }
            }
            FrameSize::Exact { w_mm, h_mm, turns } => {
                let (w, h) = (w_mm as f64, h_mm as f64);
                let size = if turns && w != h {
                    let (small, large) = (w.min(h), w.max(h));
                    if aspect > 1.0 {
                        (large, small)
                    } else if aspect < 1.0 {
                        (small, large)
                    } else {
                        (w, h)
                    }
                } else {
                    (w, h)
                };
                let glass = ((size.0 - 2.0 * inside).max(0.0), (size.1 - 2.0 * inside).max(0.0));
                let inner = (glass.0 - 2.0 * mat, glass.1 - 2.0 * mat);
                if inner.0 <= 0.0 || inner.1 <= 0.0 {
                    return Framing::empty(glass.0, glass.1, face);
                }
                match fit.unwrap_or(self.fit) {
                    Fit::Fill => {
                        // The photo scaled to cover the opening; what falls outside is cut.
                        let cover = if inner.0 / inner.1 > aspect {
                            (inner.0, inner.0 / aspect)
                        } else {
                            (inner.1 * aspect, inner.1)
                        };
                        let crop = 1.0 - (inner.0 * inner.1) / (cover.0 * cover.1);
                        Framing { glass, opening: inner, face, fitted: false, crop: crop.max(0.0), too_small: false }
                    }
                    Fit::Fit | Fit::Unknown => {
                        let pw = inner.0.min(inner.1 * aspect);
                        let photo = (pw, pw / aspect);
                        let fitted = inner.0 - photo.0 > 2.0 || inner.1 - photo.1 > 2.0;
                        Framing { glass, opening: photo, face, fitted, crop: 0.0, too_small: false }
                    }
                }
            }
            FrameSize::Unknown => Framing::empty(500.0, 700.0, face),
        }
    }

    /// The frame an exhibition of an earlier build had (a size, and the show's mat and
    /// face): the same each time it is read, so a history written then replays the same.
    pub fn legacy(size: PrintSize, mat_mm: u32, face_mm: u32) -> FrameType {
        let (kind, w_mm, h_mm, turns) = match size {
            PrintSize::Standard { w_mm, h_mm } => (1u128, w_mm, h_mm, true),
            PrintSize::Custom { w_mm, h_mm } => (2u128, w_mm, h_mm, false),
            PrintSize::Unknown => (3u128, 500, 700, true),
        };
        let id = (0xC1F2u128 << 112)
            | (kind << 104)
            | ((w_mm as u128 & 0xFFFFF) << 72)
            | ((h_mm as u128 & 0xFFFFF) << 44)
            | ((mat_mm as u128 & 0xFFFF) << 20)
            | (face_mm as u128 & 0xFFFF);
        let cm = |mm: u32| {
            if mm.is_multiple_of(10) { format!("{}", mm / 10) } else { format!("{:.1}", mm as f64 / 10.0) }
        };
        let mat = if mat_mm == 0 { ", no mat".to_owned() } else { format!(", mat {}", cm(mat_mm)) };
        FrameType {
            id: FrameTypeId(uuid::Uuid::from_u128(id)),
            name: format!("{}×{}{}{mat}", cm(w_mm), cm(h_mm), if turns { "" } else { " as given" }),
            size: FrameSize::Exact { w_mm, h_mm, turns },
            mat_mm,
            face_mm,
            fit: Fit::Fit,
            outer: false,
        }
    }
}

/// A frame as it frames one photo: its glass, the mat's opening (the photo as it shows),
/// both width by height, and whether the photo was fitted or cropped.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub glass: (f64, f64),
    /// The mat's opening (centred in the glass).
    pub opening: (f64, f64),
    /// The frame's face, around the glass.
    pub face: f64,
    /// The photo fitted: the mat (or the paper) wider on one side.
    pub fitted: bool,
    /// How much of the photo is cut away to fill the opening (0 to 1).
    pub crop: f64,
    /// The mat leaves no room for the photo.
    pub too_small: bool,
}

impl Framing {
    fn empty(w: f64, h: f64, face: f64) -> Framing {
        Framing { glass: (w, h), opening: (0.0, 0.0), face, fitted: false, crop: 0.0, too_small: true }
    }

    /// The frame from the outer edge of its face, width by height.
    pub fn outer(&self) -> (f64, f64) {
        (self.glass.0 + 2.0 * self.face, self.glass.1 + 2.0 * self.face)
    }
}

/// A frame an exhibition keeps: its own copy, and the library frame it was copied from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowFrame {
    pub frame: FrameType,
    /// The library frame it is a copy of, if any.
    #[serde(default)]
    pub from: Option<FrameTypeId>,
}

/// How a print is framed when not as the show frames it: a frame of the show's, and what
/// of that frame is the print's own (its size, mat, face, fit or fill).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrintFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame: Option<FrameTypeId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<Fit>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<FrameSize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mat_mm: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face_mm: Option<u32>,
}

impl PrintFrame {
    /// Whether it changes nothing (the show's frame, as it is).
    pub fn is_empty(&self) -> bool {
        self.frame.is_none() && !self.has_own()
    }

    /// Whether any of its frame's size, mat, face or fit is the print's own.
    pub fn has_own(&self) -> bool {
        self.fit.is_some() || self.size.is_some() || self.mat_mm.is_some() || self.face_mm.is_some()
    }

    /// Whether this build knows everything in it.
    pub fn is_known(&self) -> bool {
        self.fit != Some(Fit::Unknown) && self.size != Some(FrameSize::Unknown)
    }

    /// What is wrong with what is its own, if anything (as [`FrameType::problem`] says).
    pub fn problem(&self) -> Option<&'static str> {
        if self.mat_mm.is_some_and(|m| m > 300) || self.face_mm.is_some_and(|f| f > 200) {
            return Some("a mat is at most 30 cm, a frame's face at most 20 cm");
        }
        match self.size {
            Some(FrameSize::Exact { w_mm, h_mm, .. }) if !SIDE_MM.contains(&w_mm) || !SIDE_MM.contains(&h_mm) => {
                Some("a frame is from 5 cm to 5 m a side")
            }
            Some(FrameSize::LongEdge { long_mm }) if !SIDE_MM.contains(&long_mm) => {
                Some("a frame's long edge is from 5 cm to 5 m")
            }
            _ => None,
        }
    }

    /// What of its framing is its own, in words: "size", "mat", "face", "fit".
    pub fn own(&self) -> Vec<&'static str> {
        [
            (self.size.is_some(), "size"),
            (self.mat_mm.is_some(), "mat"),
            (self.face_mm.is_some(), "face"),
            (self.fit.is_some(), "fit"),
        ]
        .into_iter()
        .filter_map(|(on, w)| on.then_some(w))
        .collect()
    }

    /// `frame` as this print has it: its own size, mat, face and fit in place of the frame's.
    pub fn apply(&self, frame: &FrameType) -> FrameType {
        FrameType {
            size: self.size.unwrap_or(frame.size),
            mat_mm: self.mat_mm.unwrap_or(frame.mat_mm),
            face_mm: self.face_mm.unwrap_or(frame.face_mm),
            fit: self.fit.unwrap_or(frame.fit),
            ..frame.clone()
        }
    }
}

/// The user's library: frames to use in exhibitions (later: walls, book setups and page
/// layouts too).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Library {
    pub schema: u32,
    #[serde(default)]
    pub frames: Vec<FrameType>,
}

/// The library's own schema.
pub const LIBRARY_SCHEMA: u32 = 1;

impl Default for Library {
    fn default() -> Self {
        Library::seeded()
    }
}

impl Library {
    /// The library a user starts with: standard frames with a 5 cm mat, one with none, and
    /// one by its long edge; their sizes the outer edge's.
    pub fn seeded() -> Library {
        let mut frames: Vec<FrameType> = [(240, 300), (300, 400), (400, 500), (500, 700), (600, 800), (700, 1000)]
            .into_iter()
            .map(|(w_mm, h_mm)| FrameType {
                id: FrameTypeId::new(),
                name: format!("{}×{}, mat 5", w_mm / 10, h_mm / 10),
                size: FrameSize::Exact { w_mm, h_mm, turns: true },
                mat_mm: 50,
                face_mm: 20,
                fit: Fit::Fit,
                outer: true,
            })
            .collect();
        frames.push(FrameType {
            id: FrameTypeId::new(),
            name: "50×70, no mat".into(),
            size: FrameSize::Exact { w_mm: 500, h_mm: 700, turns: true },
            mat_mm: 0,
            face_mm: 20,
            fit: Fit::Fill,
            outer: true,
        });
        frames.push(FrameType {
            id: FrameTypeId::new(),
            name: "Long edge 50, mat 5".into(),
            size: FrameSize::LongEdge { long_mm: 500 },
            mat_mm: 50,
            face_mm: 20,
            fit: Fit::Fit,
            outer: true,
        });
        Library { schema: LIBRARY_SCHEMA, frames }
    }

    /// Keeps `frame`: in place of the one with its id, else at the end.
    pub fn save_frame(&mut self, frame: FrameType) -> Result<(), crate::Error> {
        if let Some(why) = frame.problem() {
            return Err(crate::Error::Invalid(why));
        }
        let frame = FrameType { name: frame.name.trim().to_owned(), ..frame };
        match self.frames.iter_mut().find(|f| f.id == frame.id) {
            Some(kept) => {
                if !kept.is_known() {
                    return Err(crate::Error::Invalid("that frame was made by a newer C1 Studio"));
                }
                *kept = frame;
            }
            None => self.frames.push(frame),
        }
        Ok(())
    }

    /// Takes the frame `id` out of the library (shows keep their copies).
    pub fn remove_frame(&mut self, id: FrameTypeId) -> Result<(), crate::Error> {
        let at = self.frames.iter().position(|f| f.id == id).ok_or(crate::Error::Invalid("no such frame"))?;
        self.frames.remove(at);
        Ok(())
    }
}

#[cfg(test)]
#[path = "frames_tests.rs"]
mod tests;
