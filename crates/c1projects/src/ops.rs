//! The changes a document takes, and applying them.
//!
//! [`Op`] is only ever added to: a variant, once stored in a history, keeps its name and
//! meaning, and one this build does not know reads as [`Op::Unknown`], which opens the
//! document read-only. Every position is given relative to an id (`after: None` is the
//! start), so ops replay the same way whatever else moved in between.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Doc, PhotoRef, PlaceholderKind, SectionId, Sequence, Slot, SlotId, SlotKind};

/// One change to a document.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// Adds photos to the end of the pool; those already in it stay where they are.
    AddPhotos {
        photos: Vec<PhotoRef>,
    },
    /// Takes photos out of the pool. None of them may be in a slot.
    RemovePhotos {
        keys: Vec<String>,
    },
    /// Sets the note on a photo of the pool.
    NotePhoto {
        key: String,
        note: String,
    },

    /// Adds an empty section after `after` (at the start for none).
    AddSection {
        id: SectionId,
        title: String,
        after: Option<SectionId>,
    },
    RenameSection {
        id: SectionId,
        title: String,
    },
    NoteSection {
        id: SectionId,
        note: String,
    },
    /// Moves a section after `after` (to the start for none).
    MoveSection {
        id: SectionId,
        after: Option<SectionId>,
    },
    /// Removes a section and its slots.
    RemoveSection {
        id: SectionId,
    },

    /// Puts new slots, in order, into `section` after the slot `after` (at its start for
    /// none). Their photos must be in the pool.
    InsertSlots {
        section: SectionId,
        after: Option<SlotId>,
        slots: Vec<Slot>,
    },
    /// Moves slots, from wherever they are, into `section` after the slot `after` (at its
    /// start for none), in the order of `ids`. An `after` that is one of them (a drop
    /// next to a slot that moves along) stands for the nearest slot before it in the
    /// section that stays, or the start.
    MoveSlots {
        ids: Vec<SlotId>,
        section: SectionId,
        after: Option<SlotId>,
    },
    RemoveSlots {
        ids: Vec<SlotId>,
    },
    NoteSlot {
        id: SlotId,
        note: String,
    },
    /// Replaces what fills a slot; it keeps its id, place and note.
    SetKind {
        id: SlotId,
        kind: SlotKind,
    },

    /// Stacks the photos of the slots `from` onto the photo slot `into`, as alternates:
    /// `into` keeps its place and its chosen photo, and `from` are removed. Their notes
    /// are added to its own.
    Stack {
        into: SlotId,
        from: Vec<SlotId>,
    },
    /// Gives each alternate of the photo slot `id` a slot of its own, right after it, in
    /// the order of its stack: `new` are their ids, one per alternate. `id` keeps its
    /// chosen photo.
    Unstack {
        id: SlotId,
        new: Vec<SlotId>,
    },
    /// Adds a photo of the pool to the end of a photo slot's stack.
    AddAlternate {
        id: SlotId,
        key: String,
    },
    /// Takes a photo out of a photo slot's stack (not its last). Taking the chosen one
    /// chooses the first left.
    RemoveAlternate {
        id: SlotId,
        key: String,
    },
    /// Chooses which photo of its stack a slot shows.
    Choose {
        id: SlotId,
        key: String,
    },

    /// An op a newer build wrote: applying it fails, and the document opens read-only.
    #[serde(other)]
    Unknown,
}

impl Op {
    /// Whether this build knows the op and every slot kind in it: one that does not was
    /// written by a newer build, or misspelt.
    pub fn is_known(&self) -> bool {
        let known = |kind: &SlotKind| {
            !matches!(kind, SlotKind::Unknown | SlotKind::Placeholder { kind: PlaceholderKind::Unknown, .. })
        };
        match self {
            Op::Unknown => false,
            Op::InsertSlots { slots, .. } => slots.iter().all(|s| known(&s.kind)),
            Op::SetKind { kind, .. } => known(kind),
            _ => true,
        }
    }

    /// What the op acts on, by id or key: two batches join into one revision only when
    /// they act on the same (see `history`), so notes typed on two slots stay two steps.
    pub(crate) fn target(&self) -> String {
        let ids = |ids: &[SlotId]| ids.iter().map(SlotId::to_string).collect::<Vec<_>>().join(",");
        match self {
            Op::AddPhotos { .. } => "pool".to_owned(),
            Op::RemovePhotos { keys } => keys.join(","),
            Op::NotePhoto { key, .. } => key.clone(),
            Op::AddSection { id, .. }
            | Op::RenameSection { id, .. }
            | Op::NoteSection { id, .. }
            | Op::MoveSection { id, .. }
            | Op::RemoveSection { id } => id.to_string(),
            Op::InsertSlots { section, .. } => section.to_string(),
            Op::MoveSlots { ids: moved, .. } | Op::RemoveSlots { ids: moved } => ids(moved),
            Op::NoteSlot { id, .. }
            | Op::SetKind { id, .. }
            | Op::Unstack { id, .. }
            | Op::AddAlternate { id, .. }
            | Op::RemoveAlternate { id, .. }
            | Op::Choose { id, .. }
            | Op::Stack { into: id, .. } => id.to_string(),
            Op::Unknown => String::new(),
        }
    }
}

/// Why a batch of ops was not applied. The document is as it was.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// An op a newer build wrote.
    Unknown,
    /// The document cannot be changed by this build; why.
    ReadOnly(String),
    NoSection(SectionId),
    NoSlot(SlotId),
    NotInPool(String),
    /// A photo of the pool that a slot holds: it cannot leave the pool.
    InUse(String),
    /// A new section or slot with an id the document already has (or a batch repeats).
    Taken(String),
    /// The op does not make sense for what it names; why.
    Invalid(&'static str),
    /// The history the document is read from is broken; how.
    Broken(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unknown => write!(f, "a change only a newer C1 Studio knows"),
            Error::ReadOnly(why) => write!(f, "this version cannot be changed here: it {why}"),
            Error::NoSection(id) => write!(f, "no section {id}"),
            Error::NoSlot(id) => write!(f, "no slot {id}"),
            Error::NotInPool(key) => write!(f, "photo {key} is not among the project's photos"),
            Error::InUse(key) => write!(f, "photo {key} is in the sequence"),
            Error::Taken(id) => write!(f, "{id} is there already"),
            Error::Invalid(why) => f.write_str(why),
            Error::Broken(how) => write!(f, "the project's history is broken: {how}"),
        }
    }
}

impl std::error::Error for Error {}

/// Applies `ops` to `doc`, in order, as one change: if one of them fails, `doc` is left as
/// it was and the error says why.
pub fn apply(doc: &mut Doc, ops: &[Op]) -> Result<(), Error> {
    let mut next = doc.clone();
    apply_in_place(&mut next, ops)?;
    *doc = next;
    Ok(())
}

/// [`apply`] with no copy made first: on an error `doc` may be half changed, and is the
/// caller's to drop. Replaying a history, where copying the document for every batch
/// would cost more than the batches, goes this way.
pub(crate) fn apply_in_place(doc: &mut Doc, ops: &[Op]) -> Result<(), Error> {
    ops.iter().try_for_each(|op| apply_one(doc, op))
}

/// Applies one op. On an error `doc` may be half changed: [`apply`] drops it.
fn apply_one(doc: &mut Doc, op: &Op) -> Result<(), Error> {
    match op {
        Op::AddPhotos { photos } => add_photos(doc, photos),
        Op::RemovePhotos { keys } => remove_photos(doc, keys),
        Op::NotePhoto { key, note } => {
            let entry =
                doc.pool.iter_mut().find(|e| e.photo.key == *key).ok_or_else(|| Error::NotInPool(key.clone()))?;
            entry.note.clone_from(note);
            Ok(())
        }
        Op::AddSection { id, title, after } => {
            if id.0.is_nil() {
                return Err(Error::Invalid("a new section needs an id"));
            }
            if doc.sequence.section(*id).is_some() {
                return Err(Error::Taken(id.to_string()));
            }
            let at = section_after(&doc.sequence, *after)?;
            let section = crate::Section { id: *id, title: title.clone(), ..crate::Section::default() };
            doc.sequence.sections.insert(at, section);
            Ok(())
        }
        Op::RenameSection { id, title } => {
            section_mut(&mut doc.sequence, *id)?.title.clone_from(title);
            Ok(())
        }
        Op::NoteSection { id, note } => {
            section_mut(&mut doc.sequence, *id)?.note.clone_from(note);
            Ok(())
        }
        Op::MoveSection { id, after } => {
            if *after == Some(*id) {
                return Err(Error::Invalid("a section cannot be moved after itself"));
            }
            let from = doc.sequence.section(*id).ok_or(Error::NoSection(*id))?;
            let section = doc.sequence.sections.remove(from);
            let at = section_after(&doc.sequence, *after)?;
            doc.sequence.sections.insert(at, section);
            Ok(())
        }
        Op::RemoveSection { id } => {
            let at = doc.sequence.section(*id).ok_or(Error::NoSection(*id))?;
            doc.sequence.sections.remove(at);
            Ok(())
        }
        Op::InsertSlots { section, after, slots } => insert_slots(doc, *section, *after, slots),
        Op::MoveSlots { ids, section, after } => move_slots(&mut doc.sequence, ids, *section, *after),
        Op::RemoveSlots { ids } => {
            distinct(ids)?;
            for id in ids {
                take_slot(&mut doc.sequence, *id)?;
            }
            Ok(())
        }
        Op::NoteSlot { id, note } => {
            slot_mut(&mut doc.sequence, *id)?.note.clone_from(note);
            Ok(())
        }
        Op::SetKind { id, kind } => {
            check_kind(doc, kind)?;
            slot_mut(&mut doc.sequence, *id)?.kind = kind.clone();
            Ok(())
        }
        Op::Stack { into, from } => stack(&mut doc.sequence, *into, from),
        Op::Unstack { id, new } => unstack(&mut doc.sequence, *id, new),
        Op::AddAlternate { id, key } => {
            if doc.pooled(key).is_none() {
                return Err(Error::NotInPool(key.clone()));
            }
            let (stack, _) = photo_mut(&mut doc.sequence, *id)?;
            if stack.contains(key) {
                return Err(Error::Taken(key.clone()));
            }
            stack.push(key.clone());
            Ok(())
        }
        Op::RemoveAlternate { id, key } => {
            let (stack, chosen) = photo_mut(&mut doc.sequence, *id)?;
            let at = stack.iter().position(|k| k == key).ok_or(Error::Invalid("that photo is not in the stack"))?;
            if stack.len() == 1 {
                return Err(Error::Invalid("a slot's last photo goes with the slot"));
            }
            stack.remove(at);
            if chosen == key {
                chosen.clone_from(&stack[0]);
            }
            Ok(())
        }
        Op::Choose { id, key } => {
            let (stack, chosen) = photo_mut(&mut doc.sequence, *id)?;
            if !stack.contains(key) {
                return Err(Error::Invalid("that photo is not in the stack"));
            }
            chosen.clone_from(key);
            Ok(())
        }
        Op::Unknown => Err(Error::Unknown),
    }
}

fn add_photos(doc: &mut Doc, photos: &[PhotoRef]) -> Result<(), Error> {
    let mut known: HashSet<String> = doc.pool.iter().map(|e| e.photo.key.clone()).collect();
    for photo in photos {
        if photo.key.is_empty() {
            return Err(Error::Invalid("a photo with no key"));
        }
        if known.insert(photo.key.clone()) {
            doc.pool.push(crate::PoolEntry { photo: photo.clone(), note: String::new() });
        }
    }
    Ok(())
}

fn remove_photos(doc: &mut Doc, keys: &[String]) -> Result<(), Error> {
    let gone: HashSet<&str> = keys.iter().map(String::as_str).collect();
    for key in &gone {
        if doc.pooled(key).is_none() {
            return Err(Error::NotInPool((*key).to_owned()));
        }
        if doc.sequence.uses(key) {
            return Err(Error::InUse((*key).to_owned()));
        }
    }
    doc.pool.retain(|e| !gone.contains(e.photo.key.as_str()));
    Ok(())
}

/// The index a section goes to when it is put after `after` (the start for none).
fn section_after(sequence: &Sequence, after: Option<SectionId>) -> Result<usize, Error> {
    match after {
        None => Ok(0),
        Some(id) => sequence.section(id).map(|i| i + 1).ok_or(Error::NoSection(id)),
    }
}

/// The index a slot goes to in `slots` when it is put after `after` (the start for none).
fn slot_after(slots: &[Slot], after: Option<SlotId>) -> Result<usize, Error> {
    match after {
        None => Ok(0),
        Some(id) => slots.iter().position(|s| s.id == id).map(|i| i + 1).ok_or(Error::NoSlot(id)),
    }
}

fn section_mut(sequence: &mut Sequence, id: SectionId) -> Result<&mut crate::Section, Error> {
    sequence.sections.iter_mut().find(|s| s.id == id).ok_or(Error::NoSection(id))
}

fn slot_mut(sequence: &mut Sequence, id: SlotId) -> Result<&mut Slot, Error> {
    let (s, i) = sequence.find(id).ok_or(Error::NoSlot(id))?;
    Ok(&mut sequence.sections[s].slots[i])
}

/// The stack and the chosen photo of the photo slot `id`.
fn photo_mut(sequence: &mut Sequence, id: SlotId) -> Result<(&mut Vec<String>, &mut String), Error> {
    match &mut slot_mut(sequence, id)?.kind {
        SlotKind::Photo { stack, chosen } => Ok((stack, chosen)),
        _ => Err(Error::Invalid("that slot holds no photo")),
    }
}

/// Removes the slot `id` from wherever it is, and gives it back.
fn take_slot(sequence: &mut Sequence, id: SlotId) -> Result<Slot, Error> {
    let (s, i) = sequence.find(id).ok_or(Error::NoSlot(id))?;
    Ok(sequence.sections[s].slots.remove(i))
}

/// An error if `ids` names one twice.
fn distinct(ids: &[SlotId]) -> Result<(), Error> {
    let mut seen = HashSet::new();
    match ids.iter().find(|id| !seen.insert(**id)) {
        Some(id) => Err(Error::Taken(id.to_string())),
        None => Ok(()),
    }
}

/// Whether a slot may be filled with `kind`: a photo's stack is not empty, repeats no
/// photo, holds the chosen one, and every photo of it is in the pool.
fn check_kind(doc: &Doc, kind: &SlotKind) -> Result<(), Error> {
    match kind {
        SlotKind::Photo { stack, chosen } => {
            if stack.is_empty() {
                return Err(Error::Invalid("a photo slot with no photo"));
            }
            if !stack.contains(chosen) {
                return Err(Error::Invalid("the chosen photo is not in the stack"));
            }
            let mut seen = HashSet::new();
            for key in stack {
                if !seen.insert(key) {
                    return Err(Error::Invalid("a stack holds a photo twice"));
                }
                if doc.pooled(key).is_none() {
                    return Err(Error::NotInPool(key.clone()));
                }
            }
            Ok(())
        }
        SlotKind::Placeholder { kind: PlaceholderKind::Unknown, .. } | SlotKind::Unknown => Err(Error::Unknown),
        SlotKind::Placeholder { .. } | SlotKind::Text { .. } => Ok(()),
    }
}

fn insert_slots(doc: &mut Doc, section: SectionId, after: Option<SlotId>, slots: &[Slot]) -> Result<(), Error> {
    let ids: Vec<SlotId> = slots.iter().map(|s| s.id).collect();
    fresh(&ids)?;
    for slot in slots {
        if doc.sequence.find(slot.id).is_some() {
            return Err(Error::Taken(slot.id.to_string()));
        }
        check_kind(doc, &slot.kind)?;
    }
    let target = section_mut(&mut doc.sequence, section)?;
    let at = slot_after(&target.slots, after)?;
    target.slots.splice(at..at, slots.iter().cloned());
    Ok(())
}

fn move_slots(sequence: &mut Sequence, ids: &[SlotId], section: SectionId, after: Option<SlotId>) -> Result<(), Error> {
    distinct(ids)?;
    let after = staying_before(section_mut(sequence, section)?, ids, after)?;
    let mut moved = Vec::with_capacity(ids.len());
    for id in ids {
        moved.push(take_slot(sequence, *id)?);
    }
    let target = section_mut(sequence, section)?;
    let at = slot_after(&target.slots, after)?;
    target.slots.splice(at..at, moved);
    Ok(())
}

/// `after` as a slot of `section` that does not move: itself, or when it is one of the
/// slots `moving`, the nearest slot before it that is not (none: the start).
fn staying_before(section: &crate::Section, moving: &[SlotId], after: Option<SlotId>) -> Result<Option<SlotId>, Error> {
    let Some(after) = after else { return Ok(None) };
    let at = section.slots.iter().position(|s| s.id == after).ok_or(Error::NoSlot(after))?;
    Ok(section.slots[..=at].iter().rev().map(|s| s.id).find(|id| !moving.contains(id)))
}

/// An error unless `ids`, for new slots, are all set and none is named twice.
fn fresh(ids: &[SlotId]) -> Result<(), Error> {
    if ids.iter().any(|id| id.0.is_nil()) {
        return Err(Error::Invalid("a new slot needs an id"));
    }
    distinct(ids)
}

fn stack(sequence: &mut Sequence, into: SlotId, from: &[SlotId]) -> Result<(), Error> {
    distinct(from)?;
    if from.contains(&into) {
        return Err(Error::Invalid("a slot cannot be stacked onto itself"));
    }
    photo_mut(sequence, into)?;
    let mut keys = Vec::new();
    let mut notes = Vec::new();
    for id in from {
        let slot = take_slot(sequence, *id)?;
        match slot.kind {
            SlotKind::Photo { stack, .. } => keys.extend(stack),
            _ => return Err(Error::Invalid("only photos stack")),
        }
        notes.push(slot.note);
    }
    let target = slot_mut(sequence, into)?;
    for note in notes.into_iter().filter(|n| !n.is_empty()) {
        if !target.note.is_empty() {
            target.note.push('\n');
        }
        target.note.push_str(&note);
    }
    let SlotKind::Photo { stack, .. } = &mut target.kind else { unreachable!("checked to be a photo above") };
    for key in keys {
        if !stack.contains(&key) {
            stack.push(key);
        }
    }
    Ok(())
}

fn unstack(sequence: &mut Sequence, id: SlotId, new: &[SlotId]) -> Result<(), Error> {
    fresh(new)?;
    if let Some(taken) = new.iter().find(|n| **n == id || sequence.find(**n).is_some()) {
        return Err(Error::Taken(taken.to_string()));
    }
    let (stack, chosen) = photo_mut(sequence, id)?;
    if new.len() + 1 != stack.len() {
        return Err(Error::Invalid("unstacking takes one new slot per alternate"));
    }
    let chosen = chosen.clone();
    let rest: Vec<String> = stack.drain(..).filter(|k| *k != chosen).collect();
    stack.push(chosen);
    let (s, i) = sequence.find(id).expect("found above");
    let split =
        rest.into_iter().zip(new).map(|(key, id)| Slot { id: *id, kind: SlotKind::photo(key), note: String::new() });
    sequence.sections[s].slots.splice(i + 1..i + 1, split);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{KINDS, check, doc_with, random_move, random_ops, slot_ids};
    use crate::{PoolEntry, Section};
    use rand::SeedableRng;
    use rand::rngs::SmallRng;

    fn photo(key: &str) -> PhotoRef {
        PhotoRef { key: key.into(), name: format!("{key}.raf") }
    }

    fn photo_slot(key: &str) -> Slot {
        Slot { id: SlotId::new(), kind: SlotKind::photo(key), note: String::new() }
    }

    /// A document with photos a, b, c, d pooled and two sections: [a, b] and [c].
    fn small() -> (Doc, SectionId, SectionId, Vec<SlotId>) {
        let (one, two) = (SectionId::new(), SectionId::new());
        let mut doc = Doc::new(one);
        let slots = [photo_slot("a"), photo_slot("b"), photo_slot("c")];
        let ids = slots.iter().map(|s| s.id).collect();
        let ops = [
            Op::AddPhotos { photos: ["a", "b", "c", "d"].map(photo).to_vec() },
            Op::AddSection { id: two, title: "Two".into(), after: Some(one) },
            Op::InsertSlots { section: one, after: None, slots: slots[..2].to_vec() },
            Op::InsertSlots { section: two, after: None, slots: slots[2..].to_vec() },
        ];
        apply(&mut doc, &ops).unwrap();
        (doc, one, two, ids)
    }

    fn order(doc: &Doc) -> Vec<Vec<String>> {
        let name = |slot: &Slot| match &slot.kind {
            SlotKind::Photo { stack, chosen } => format!("{chosen}{}", if stack.len() > 1 { "+" } else { "" }),
            SlotKind::Text { text } => text.clone(),
            _ => "?".into(),
        };
        doc.sequence.sections.iter().map(|s| s.slots.iter().map(name).collect()).collect()
    }

    #[test]
    fn every_op_reads_back_as_it_was_written() {
        let (one, slot) = (SectionId::new(), SlotId::new());
        let ops = vec![
            Op::AddPhotos { photos: vec![photo("a")] },
            Op::RemovePhotos { keys: vec!["a".into()] },
            Op::NotePhoto { key: "a".into(), note: "sharp".into() },
            Op::AddSection { id: one, title: "Morning".into(), after: None },
            Op::RenameSection { id: one, title: "Dawn".into() },
            Op::NoteSection { id: one, note: "short".into() },
            Op::MoveSection { id: one, after: Some(SectionId::new()) },
            Op::RemoveSection { id: one },
            Op::InsertSlots {
                section: one,
                after: Some(slot),
                slots: vec![
                    photo_slot("a"),
                    Slot { id: SlotId::new(), kind: SlotKind::Text { text: "Title".into() }, note: "n".into() },
                    Slot {
                        id: SlotId::new(),
                        kind: SlotKind::Placeholder { kind: PlaceholderKind::BlankPage, label: "verso".into() },
                        note: String::new(),
                    },
                ],
            },
            Op::MoveSlots { ids: vec![slot, SlotId::new()], section: one, after: None },
            Op::RemoveSlots { ids: vec![slot] },
            Op::NoteSlot { id: slot, note: "why".into() },
            Op::SetKind {
                id: slot,
                kind: SlotKind::Placeholder { kind: PlaceholderKind::Pause, label: String::new() },
            },
            Op::Stack { into: slot, from: vec![SlotId::new()] },
            Op::Unstack { id: slot, new: vec![SlotId::new()] },
            Op::AddAlternate { id: slot, key: "b".into() },
            Op::RemoveAlternate { id: slot, key: "b".into() },
            Op::Choose { id: slot, key: "a".into() },
        ];
        let json = serde_json::to_string(&ops).unwrap();
        let back: Vec<Op> = serde_json::from_str(&json).unwrap();
        assert_eq!(back, ops);
    }

    #[test]
    fn an_op_of_a_newer_build_reads_as_unknown_and_does_not_apply() {
        let json = r#"[{"op":"set_crop","slot":"x","crop":[0,0,1,1]},{"op":"note_photo","key":"a","note":"n"}]"#;
        let ops: Vec<Op> = serde_json::from_str(json).unwrap();
        assert_eq!(ops[0], Op::Unknown);
        assert!(!ops[0].is_known() && ops[1].is_known());
        let video = r#"{"op":"set_kind","id":"5b0e1f1e-8d6c-4a43-9a0c-7d1b2a3c4d5e","kind":{"type":"video"}}"#;
        assert!(!serde_json::from_str::<Op>(video).unwrap().is_known());
        // A newer build's status still reads: the project lists and opens.
        let meta: crate::VersionMeta = serde_json::from_str(r#"{"name":"v","status":"archived"}"#).unwrap();
        assert_eq!(meta.status, crate::Status::Unknown);
        let (mut doc, ..) = small();
        let before = doc.clone();
        assert_eq!(apply(&mut doc, &ops), Err(Error::Unknown));
        assert_eq!(doc, before);
    }

    #[test]
    fn a_slot_of_a_newer_kind_reads_and_makes_the_document_unreadable() {
        let json = r#"{"schema":1,"sequence":{"sections":[{"slots":[{"kind":{"type":"video","clip":"x"}},
            {"kind":{"type":"placeholder","kind":"map"}}]}]},"later":true}"#;
        let doc: Doc = serde_json::from_str(json).unwrap();
        let kinds: Vec<&SlotKind> = doc.sequence.slots().map(|s| &s.kind).collect();
        assert_eq!(kinds[0], &SlotKind::Unknown);
        assert!(matches!(kinds[1], SlotKind::Placeholder { kind: PlaceholderKind::Unknown, .. }));
        assert!(doc.unreadable().is_some());
        let newer: Doc = serde_json::from_str(r#"{"schema":2}"#).unwrap();
        assert!(newer.unreadable().unwrap().contains("newer"));
        assert_eq!(Doc::new(SectionId::new()).unreadable(), None);
    }

    #[test]
    fn missing_fields_read_as_their_defaults() {
        let doc: Doc =
            serde_json::from_str(r#"{"pool":[{"photo":{"key":"a"}}],"sequence":{"sections":[{}]}}"#).unwrap();
        assert_eq!(doc.schema, crate::SCHEMA);
        assert_eq!(
            doc.pool,
            [PoolEntry { photo: PhotoRef { key: "a".into(), name: String::new() }, note: String::new() }]
        );
        assert_eq!(doc.sequence.sections, [Section::default()]);
    }

    #[test]
    fn a_batch_that_fails_part_way_changes_nothing() {
        let (mut doc, one, _, ids) = small();
        let before = doc.clone();
        let batch = [
            Op::NoteSlot { id: ids[0], note: "kept?".into() },
            Op::MoveSlots { ids: vec![ids[0]], section: one, after: Some(ids[1]) },
            Op::Choose { id: ids[1], key: "zzz".into() },
        ];
        assert!(matches!(apply(&mut doc, &batch), Err(Error::Invalid(_))));
        assert_eq!(doc, before);
        // Each kind of failure, alone, leaves the document as it was.
        let failing = [
            Op::NotePhoto { key: "zzz".into(), note: String::new() },
            Op::RemovePhotos { keys: vec!["a".into()] },
            Op::AddSection { id: one, title: String::new(), after: None },
            Op::MoveSection { id: one, after: Some(one) },
            Op::InsertSlots { section: one, after: None, slots: vec![photo_slot("not pooled")] },
            Op::InsertSlots { section: one, after: Some(SlotId::new()), slots: vec![photo_slot("a")] },
            Op::MoveSlots { ids: vec![ids[0], ids[0]], section: one, after: None },
            Op::AddSection { id: SectionId::default(), title: String::new(), after: None },
            Op::InsertSlots {
                section: one,
                after: None,
                slots: vec![Slot { id: SlotId::default(), ..photo_slot("a") }],
            },
            Op::Unstack { id: ids[0], new: vec![SlotId::default()] },
            Op::MoveSlots { ids: vec![ids[0]], section: one, after: Some(ids[2]) },
            Op::MoveSlots { ids: vec![ids[0]], section: SectionId::new(), after: None },
            Op::RemoveSlots { ids: vec![SlotId::new()] },
            Op::RemoveAlternate { id: ids[0], key: "a".into() },
            Op::Stack { into: ids[0], from: vec![ids[0]] },
            Op::Unstack { id: ids[0], new: vec![SlotId::new()] },
            Op::SetKind { id: ids[0], kind: SlotKind::Photo { stack: vec!["a".into()], chosen: "b".into() } },
        ];
        for op in failing {
            assert!(apply(&mut doc, std::slice::from_ref(&op)).is_err(), "{op:?}");
            assert_eq!(doc, before, "{op:?}");
        }
    }

    #[test]
    fn slots_move_after_an_id_within_and_across_sections() {
        let (mut doc, one, two, ids) = small();
        apply(&mut doc, &[Op::MoveSlots { ids: vec![ids[0]], section: one, after: Some(ids[1]) }]).unwrap();
        assert_eq!(order(&doc), [vec!["b", "a"], vec!["c"]]);
        apply(&mut doc, &[Op::MoveSlots { ids: vec![ids[2], ids[1]], section: one, after: None }]).unwrap();
        assert_eq!(order(&doc), [vec!["c", "b", "a"], vec![]]);
        apply(&mut doc, &[Op::MoveSlots { ids: vec![ids[0], ids[2]], section: two, after: None }]).unwrap();
        assert_eq!(order(&doc), [vec!["b"], vec!["a", "c"]]);
    }

    #[test]
    fn a_move_after_a_slot_that_moves_along_goes_after_the_nearest_that_stays() {
        let (mut doc, one, _, ids) = small();
        let (a, b, c) = (ids[0], ids[1], ids[2]);
        // [a b] [c]: b and c dropped "after b" land after a.
        apply(&mut doc, &[Op::MoveSlots { ids: vec![c, b], section: one, after: Some(b) }]).unwrap();
        assert_eq!(order(&doc), [vec!["a", "c", "b"], vec![]]);
        // Nothing before it stays: the start.
        apply(&mut doc, &[Op::MoveSlots { ids: vec![b, a], section: one, after: Some(a) }]).unwrap();
        assert_eq!(order(&doc), [vec!["b", "a", "c"], vec![]]);
        // A slot alone, "after itself", stays where it is.
        let before = doc.clone();
        apply(&mut doc, &[Op::MoveSlots { ids: vec![c], section: one, after: Some(c) }]).unwrap();
        assert_eq!(doc, before);
    }

    #[test]
    fn sections_are_added_moved_and_removed_with_their_slots() {
        let (mut doc, one, two, _) = small();
        let three = SectionId::new();
        apply(&mut doc, &[Op::AddSection { id: three, title: "Three".into(), after: None }]).unwrap();
        apply(&mut doc, &[Op::MoveSection { id: one, after: Some(two) }]).unwrap();
        let ids: Vec<SectionId> = doc.sequence.sections.iter().map(|s| s.id).collect();
        assert_eq!(ids, [three, two, one]);
        apply(&mut doc, &[Op::RemoveSection { id: one }]).unwrap();
        assert_eq!(order(&doc), [vec![], vec!["c"]]);
        // The photos of a removed section stay in the pool, and can leave it now.
        apply(&mut doc, &[Op::RemovePhotos { keys: vec!["a".into(), "b".into()] }]).unwrap();
        assert_eq!(doc.pool.len(), 2);
    }

    #[test]
    fn photos_stack_unstack_and_choose() {
        let (mut doc, _, _, ids) = small();
        apply(&mut doc, &[Op::NoteSlot { id: ids[2], note: "night".into() }]).unwrap();
        apply(&mut doc, &[Op::Stack { into: ids[0], from: vec![ids[2], ids[1]] }]).unwrap();
        assert_eq!(order(&doc), [vec!["a+"], vec![]]);
        let slot = doc.sequence.slot(ids[0]).unwrap();
        assert_eq!(slot.kind, SlotKind::Photo { stack: vec!["a".into(), "c".into(), "b".into()], chosen: "a".into() });
        assert_eq!(slot.note, "night");
        apply(
            &mut doc,
            &[Op::AddAlternate { id: ids[0], key: "d".into() }, Op::Choose { id: ids[0], key: "c".into() }],
        )
        .unwrap();
        apply(&mut doc, &[Op::RemoveAlternate { id: ids[0], key: "c".into() }]).unwrap();
        assert_eq!(order(&doc), [vec!["a+"], vec![]], "taking the chosen photo chooses the first left");
        let new = [SlotId::new(), SlotId::new()];
        apply(&mut doc, &[Op::Choose { id: ids[0], key: "b".into() }]).unwrap();
        apply(&mut doc, &[Op::Unstack { id: ids[0], new: new.to_vec() }]).unwrap();
        assert_eq!(order(&doc), [vec!["b", "a", "d"], vec![]]);
        assert_eq!(slot_ids(&doc), [ids[0], new[0], new[1]]);
        assert!(apply(&mut doc, &[Op::RemovePhotos { keys: vec!["d".into()] }]).is_err(), "d is in a slot");
    }

    #[test]
    fn random_changes_cover_every_op_and_keep_the_document_whole() {
        let mut rng = SmallRng::seed_from_u64(17);
        let mut doc = doc_with(&mut rng, 30, 3);
        let mut seen = HashSet::new();
        for _ in 0..3000 {
            let ops = random_ops(&mut rng, &doc);
            for op in &ops {
                seen.insert(serde_json::to_value(op).unwrap()["op"].as_str().unwrap().to_owned());
            }
            apply(&mut doc, &ops).unwrap();
            check(&doc);
        }
        assert_eq!(seen.len(), KINDS, "{seen:?}");
    }

    #[test]
    fn five_thousand_random_moves_lose_and_repeat_no_slot() {
        let mut rng = SmallRng::seed_from_u64(52);
        let mut doc = doc_with(&mut rng, 200, 6);
        let mut before = slot_ids(&doc);
        before.sort();
        for _ in 0..5000 {
            let op = random_move(&mut rng, &doc);
            apply(&mut doc, &[op]).unwrap();
        }
        let mut after = slot_ids(&doc);
        after.sort();
        assert_eq!(after, before);
    }
}
