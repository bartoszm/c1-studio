//! Projects: books, exhibitions and photo stories put together from a catalog's photos.
//!
//! A project holds versions. Each version is a document ([`Doc`]): a pool of candidate
//! photos, and a sequence of sections whose slots hold a photo (with its alternates), a
//! placeholder or a text. A document changes only through [`Op`]s, applied as a batch
//! that either applies whole or not at all ([`apply`]), and each batch is a revision in the
//! document's history ([`history`]). Two versions are compared, and changes carried from
//! one into the other, by [`diff`].
//!
//! Everything here is plain data and pure functions: storing it is `c1index`'s job. Photos
//! are named by key (`PhotoId::key`), as the library's other books name them, and every
//! part a user can point at (section, slot) has an id of its own that never changes, so a
//! position is always "after this id", never an index.
//!
//! Every struct reads with its missing fields left at their defaults, and a document
//! carries the [`SCHEMA`] it was written with: a newer build's document opens read-only
//! instead of failing.

use serde::{Deserialize, Serialize};

pub mod crop;
pub mod diff;
pub mod flow;
pub mod history;
mod ops;
pub mod pool;

pub use ops::{Error, Op, apply};

/// The version of the document's shape. A document written with a newer one opens
/// read-only.
pub const SCHEMA: u32 = 1;

macro_rules! id {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub ::uuid::Uuid);

        impl $name {
            /// A new id, unlike any other.
            pub fn new() -> Self {
                Self(::uuid::Uuid::new_v4())
            }
        }

        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                self.0.fmt(f)
            }
        }
    };
}

id!(
    /// A project.
    ProjectId
);
id!(
    /// A version of a project: one document with a history of its own.
    VersionId
);
id!(
    /// A section of a sequence (a chapter, a wall's worth).
    SectionId
);
id!(
    /// A slot of a sequence. Kept by forks, so versions of one project can be compared
    /// slot by slot.
    SlotId
);

// After the `id!` macro, which they use too.
pub mod book;
pub mod cover;
pub mod edition;
pub mod frames;
pub mod overlay;
pub mod text;
pub mod walls;

/// A photo, by key, with the name it had when it was added: what is shown when the
/// library no longer has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PhotoRef {
    pub key: String,
    pub name: String,
}

/// A candidate photo in the pool, with the user's note on it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PoolEntry {
    pub photo: PhotoRef,
    pub note: String,
}

/// One version of a project: its candidate photos and their order. Every photo a slot
/// holds is in the pool ([`apply`] keeps it so), which is where its name is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Doc {
    /// The [`SCHEMA`] it was written with.
    pub schema: u32,
    /// The candidates, in the order they were added.
    pub pool: Vec<PoolEntry>,
    pub sequence: Sequence,
}

impl Default for Doc {
    fn default() -> Self {
        Self { schema: SCHEMA, pool: Vec::new(), sequence: Sequence::default() }
    }
}

impl Doc {
    /// A new document: an empty pool, and one untitled section, `section`, to put slots in.
    pub fn new(section: SectionId) -> Self {
        let first = Section { id: section, ..Section::default() };
        Self { sequence: Sequence { sections: vec![first] }, ..Self::default() }
    }

    /// Why this build cannot change the document, if it cannot: it was written with a
    /// newer schema, or holds a slot of a kind this build does not know.
    pub fn unreadable(&self) -> Option<String> {
        if self.schema > SCHEMA {
            return Some(format!("written by a newer C1 Studio (schema {}, this build reads {SCHEMA})", self.schema));
        }
        let unknown = self.sequence.slots().any(|slot| {
            matches!(slot.kind, SlotKind::Unknown)
                || matches!(slot.kind, SlotKind::Placeholder { kind: PlaceholderKind::Unknown, .. })
        });
        unknown.then(|| "holds a slot of a kind only a newer C1 Studio knows".to_owned())
    }

    /// The pool's entry for the photo `key`.
    pub fn pooled(&self, key: &str) -> Option<&PoolEntry> {
        self.pool.iter().find(|entry| entry.photo.key == key)
    }
}

/// The order of a version: sections, each with its slots.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sequence {
    pub sections: Vec<Section>,
}

impl Sequence {
    /// Every slot, section by section.
    pub fn slots(&self) -> impl Iterator<Item = &Slot> {
        self.sections.iter().flat_map(|section| &section.slots)
    }

    /// Where the slot `id` is: its section's index and its own within it.
    pub fn find(&self, id: SlotId) -> Option<(usize, usize)> {
        self.sections
            .iter()
            .enumerate()
            .find_map(|(s, section)| section.slots.iter().position(|slot| slot.id == id).map(|i| (s, i)))
    }

    pub fn slot(&self, id: SlotId) -> Option<&Slot> {
        self.find(id).map(|(s, i)| &self.sections[s].slots[i])
    }

    /// The index of the section `id`.
    pub fn section(&self, id: SectionId) -> Option<usize> {
        self.sections.iter().position(|section| section.id == id)
    }

    /// Whether a slot holds the photo `key`, chosen or as an alternate.
    pub fn uses(&self, key: &str) -> bool {
        self.slots().any(|slot| slot.kind.keys().any(|k| k == key))
    }
}

/// A part of a sequence: a chapter of a book, a room of an exhibition.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Section {
    pub id: SectionId,
    pub title: String,
    pub note: String,
    pub slots: Vec<Slot>,
}

/// A place in a sequence, and what fills it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slot {
    pub id: SlotId,
    pub kind: SlotKind,
    pub note: String,
}

/// What fills a slot.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SlotKind {
    /// A photo, with the alternates it was stacked with: `stack` holds them all (never
    /// empty, no key twice) and `chosen` is the one shown.
    Photo {
        #[serde(default)]
        stack: Vec<String>,
        #[serde(default)]
        chosen: String,
    },
    /// Room kept for something that is not a photo yet.
    Placeholder {
        #[serde(default)]
        kind: PlaceholderKind,
        #[serde(default)]
        label: String,
    },
    /// Words in the sequence: a title page, a caption on its own.
    Text {
        #[serde(default)]
        text: String,
    },
    /// A kind a newer build wrote: the document opens read-only.
    #[serde(other)]
    Unknown,
}

impl Default for SlotKind {
    fn default() -> Self {
        SlotKind::Placeholder { kind: PlaceholderKind::Wanted, label: String::new() }
    }
}

impl SlotKind {
    /// A photo with no alternates.
    pub fn photo(key: impl Into<String>) -> Self {
        let key = key.into();
        SlotKind::Photo { stack: vec![key.clone()], chosen: key }
    }

    /// The photos it holds: the whole stack of a photo, none otherwise.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        let stack = match self {
            SlotKind::Photo { stack, .. } => stack.as_slice(),
            _ => &[],
        };
        stack.iter().map(String::as_str)
    }
}

/// What a placeholder keeps room for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceholderKind {
    /// A photo still to be found or taken.
    #[default]
    Wanted,
    /// A page left blank on purpose.
    BlankPage,
    /// A breath between photos: a gap on a wall, an empty spread.
    Pause,
    /// A kind a newer build wrote: the document opens read-only.
    #[serde(other)]
    Unknown,
}

/// How far a version has got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    #[default]
    Draft,
    Review,
    Final,
    /// A status a newer build wrote: the project still lists, opens and deletes.
    #[serde(other)]
    Unknown,
}

/// Which versions a photo added to one version's pool goes to as well, unless the user
/// says otherwise when adding it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PoolScope {
    /// Only the version it is added in.
    This,
    /// Every version that takes pool updates ([`VersionMeta::receives_pool_updates`]). A
    /// scope a newer build wrote reads as this.
    #[default]
    #[serde(other)]
    All,
}

/// Where a chapter starts when the sequence is laid out as facing pages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterStart {
    /// Right after the chapter before, on the same spread if there is room.
    Continuous,
    /// On a spread of its own: a chapter of an odd number of pages leaves the last page of
    /// its last spread blank. A way a newer build wrote (such as a right-hand page) reads
    /// as this.
    #[default]
    #[serde(other)]
    NewSpread,
}

/// Which page of the first spread the first slot is on, when the sequence is laid out as
/// facing pages. A book opens on a right-hand page, the inside cover facing it. P4's book
/// layout reads this setting; it must not add a `first_page_right` of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstPage {
    /// The first spread is two pages of the sequence.
    Left,
    /// The first spread has a blank left page. A way a newer build wrote reads as this.
    #[default]
    #[serde(other)]
    Right,
}

/// What the user calls a project and says of it, and how it is laid out. Not part of any
/// history.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectMeta {
    pub name: String,
    pub note: String,
    /// Where new candidates go by default.
    pub pool_scope: PoolScope,
    /// Where chapters start in pairs (facing pages).
    pub chapter_start: ChapterStart,
    /// Which page of the first spread the sequence starts on, in pairs.
    pub first_page: FirstPage,
}

/// What the user calls a version and says of it, and where it came from. Not part of any
/// history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VersionMeta {
    pub name: String,
    pub status: Status,
    pub note: String,
    /// The version and revision it was forked from; none for a project's first version.
    pub from: Option<(VersionId, history::Rev)>,
    /// The name of the version it was forked from, kept once that version is deleted (the
    /// name is read from the version itself while it is there).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub from_name: Option<String>,
    /// Whether changes to another version's pool made for every version reach this one's
    /// too. Each version keeps a pool of its own; this only says whether it follows the
    /// others'. On unless the user turns it off, for a version kept as it was.
    pub receives_pool_updates: bool,
    /// Where the version was last exported to as an album, one per source (catalog). A
    /// copy of the version starts with none.
    pub exports: Vec<AlbumExport>,
}

/// The album a version was exported to, to export it there again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AlbumExport {
    /// The source the album is in (`SourceId`).
    pub source: String,
    /// The album's id. One the app made keeps the id the app gave it (`new:…`) until it is
    /// found under the source's own by its path.
    pub album: String,
    /// The album's path when exported ("Trips / Japan"), for showing and for finding one
    /// made by the app once written.
    pub path: String,
    /// When, epoch ms.
    pub at: i64,
}

impl VersionMeta {
    /// Where this version was last exported to in `source`.
    pub fn export_to(&self, source: &str) -> Option<&AlbumExport> {
        self.exports.iter().find(|e| e.source == source)
    }

    /// Remembers `export` as the album of its source, in place of any other.
    pub fn remember(&mut self, export: AlbumExport) {
        self.exports.retain(|e| e.source != export.source);
        self.exports.push(export);
    }
}

impl Default for VersionMeta {
    fn default() -> Self {
        Self {
            name: String::new(),
            status: Status::default(),
            note: String::new(),
            from: None,
            from_name: None,
            receives_pool_updates: true,
            exports: Vec::new(),
        }
    }
}

/// A version of a project, as listed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Version {
    pub id: VersionId,
    pub meta: VersionMeta,
}

/// A project, as listed: its documents are kept apart, one per version.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    /// The [`SCHEMA`] it was written with.
    pub schema: u32,
    pub id: ProjectId,
    pub meta: ProjectMeta,
    /// When it was made, and last changed (its meta, or any of its versions), epoch ms.
    pub created: i64,
    pub modified: i64,
    /// Never empty.
    pub versions: Vec<Version>,
    /// The version shown when the project is opened.
    pub current: VersionId,
}

#[cfg(test)]
mod testing;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_from_before_pool_updates_takes_them() {
        let meta: VersionMeta = serde_json::from_str(r#"{"name":"v","status":"draft"}"#).unwrap();
        assert!(meta.receives_pool_updates, "on unless turned off");
        assert!(VersionMeta::default().receives_pool_updates);
        let off: VersionMeta = serde_json::from_str(r#"{"receives_pool_updates":false}"#).unwrap();
        assert!(!off.receives_pool_updates);
    }

    #[test]
    fn a_version_remembers_one_album_per_source() {
        let mut meta: VersionMeta = serde_json::from_str(r#"{"name":"v"}"#).unwrap();
        assert!(meta.exports.is_empty(), "a version from before exports");
        let to = |source: &str, album: &str| AlbumExport {
            source: source.into(),
            album: album.into(),
            path: format!("Story {album}"),
            at: 1,
        };
        meta.remember(to("c1:a", "new:x"));
        meta.remember(to("c1:b", "7"));
        meta.remember(to("c1:a", "12"));
        assert_eq!(meta.exports.len(), 2);
        assert_eq!(meta.export_to("c1:a").map(|e| e.album.as_str()), Some("12"));
        assert_eq!(meta.export_to("c1:c"), None);
    }

    #[test]
    fn new_candidates_go_to_every_version_unless_set_otherwise() {
        let meta: ProjectMeta = serde_json::from_str(r#"{"name":"p"}"#).unwrap();
        assert_eq!(meta.pool_scope, PoolScope::All);
        let this: ProjectMeta = serde_json::from_str(r#"{"pool_scope":"this"}"#).unwrap();
        assert_eq!(this.pool_scope, PoolScope::This);
        let newer: ProjectMeta = serde_json::from_str(r#"{"pool_scope":"picked"}"#).unwrap();
        assert_eq!(newer.pool_scope, PoolScope::All, "a scope a newer build wrote");
    }

    #[test]
    fn chapters_start_on_a_new_spread_unless_set_otherwise() {
        let meta: ProjectMeta = serde_json::from_str(r#"{"name":"p"}"#).unwrap();
        assert_eq!(meta.chapter_start, ChapterStart::NewSpread, "a project from before the setting");
        let on: ProjectMeta = serde_json::from_str(r#"{"chapter_start":"continuous"}"#).unwrap();
        assert_eq!(on.chapter_start, ChapterStart::Continuous);
        let newer: ProjectMeta = serde_json::from_str(r#"{"chapter_start":"right_page"}"#).unwrap();
        assert_eq!(newer.chapter_start, ChapterStart::NewSpread, "a way a newer build wrote");
    }

    #[test]
    fn the_first_page_is_on_the_right_unless_set_otherwise() {
        let meta: ProjectMeta = serde_json::from_str(r#"{"name":"p"}"#).unwrap();
        assert_eq!(meta.first_page, FirstPage::Right, "a project from before the setting");
        let left: ProjectMeta = serde_json::from_str(r#"{"first_page":"left"}"#).unwrap();
        assert_eq!(left.first_page, FirstPage::Left);
        assert_eq!(serde_json::to_string(&FirstPage::Left).unwrap(), r#""left""#);
        let newer: ProjectMeta = serde_json::from_str(r#"{"first_page":"cover"}"#).unwrap();
        assert_eq!(newer.first_page, FirstPage::Right, "a page a newer build wrote");
    }
}
