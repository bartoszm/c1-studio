//! Comparing two versions of a project, and carrying the changes picked from one into
//! the other.
//!
//! [`diff`] says what the sequence of version `b` has that `a`'s has not, change by
//! change. Slots are matched by id, as versions forked from one another keep their slot
//! ids; two versions that share no slot id at all (made apart) are matched by photo
//! instead: a slot showing the same photo (or the same text or placeholder), else one
//! holding one of its photos. Sections
//! are matched by id, and by place when they share none.
//!
//! A slot in both is *moved* when it is in another chapter, or out of the longest run of
//! the slots of its chapter that keep their order in both (a chapter that moved takes its
//! slots along, so they are not moved too). The longest run is their longest common
//! subsequence: as each slot is once in each version, that is the longest increasing run
//! of their places in `a`, found in `n log n`. What fills it may have changed too: the photo chosen, its alternates, its
//! text or placeholder, its note. Chapters are added, removed, moved, renamed and noted.
//!
//! [`Diff::to_ops`] turns the changes picked into ops on `a`, to apply as one batch (one
//! revision, one undo). A slot added or moved goes after the slot before it in its chapter
//! in `b` that `a` has by then ("after the previous common slot"), at the chapter's start
//! for none; a chapter likewise after the chapter before it. Whatever is picked, the ops
//! apply; and picking every change makes `a`'s sequence `b`'s (with the same ids when the
//! slots were matched by id): `apply(a, to_ops(diff(a, b))) ≅ b`. The pool takes the photos
//! the changes bring; nothing is taken out of it.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::Serialize;

use crate::ops::apply_in_place;
use crate::{Doc, Error, Op, PhotoRef, Section, SectionId, Slot, SlotId, SlotKind};

/// How the slots of the two versions were matched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Matching {
    /// By slot id: the versions come from one another.
    Ids,
    /// By photo: the versions share no slot id.
    Photos,
}

/// One thing `b` has that `a` has not. `a` names a slot or section of `a`, `b` one of `b`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// A slot of `b`'s chapter `section` that `a` has not: it would go after the slot `after`
    /// of `a` (the one before it in that chapter that both have), at the start for none.
    Added {
        b: SlotId,
        section: SectionId,
        after: Option<SlotId>,
    },
    /// A slot of `a` that `b` has not.
    Removed {
        a: SlotId,
    },
    /// A slot of both, elsewhere in `b`: in `b`'s chapter `section`, after `after` (as above).
    Moved {
        a: SlotId,
        b: SlotId,
        section: SectionId,
        after: Option<SlotId>,
    },
    /// The same photos, another one shown.
    Chosen {
        a: SlotId,
        b: SlotId,
    },
    /// Other alternates (and maybe another one shown).
    Alternates {
        a: SlotId,
        b: SlotId,
    },
    /// Another note on the slot.
    Note {
        a: SlotId,
        b: SlotId,
    },
    /// What fills the slot otherwise: a text or placeholder changed, or another kind.
    Content {
        a: SlotId,
        b: SlotId,
    },
    /// A chapter of `b` that `a` has not, after `a`'s chapter `after` (start for none).
    SectionAdded {
        b: SectionId,
        after: Option<SectionId>,
    },
    /// A chapter of `a` that `b` has not.
    SectionRemoved {
        a: SectionId,
    },
    /// A chapter of both, elsewhere in `b`: after `a`'s chapter `after`.
    SectionMoved {
        a: SectionId,
        b: SectionId,
        after: Option<SectionId>,
    },
    SectionRenamed {
        a: SectionId,
        b: SectionId,
    },
    SectionNoted {
        a: SectionId,
        b: SectionId,
    },
}

impl Change {
    /// What the change is called when picked: its kind and the id it is of, unique within
    /// a diff, and the same in a diff of the same two versions made again.
    pub fn key(&self) -> String {
        match self {
            Change::Added { b, .. } => format!("added:{b}"),
            Change::Removed { a } => format!("removed:{a}"),
            Change::Moved { a, .. } => format!("moved:{a}"),
            Change::Chosen { a, .. } => format!("chosen:{a}"),
            Change::Alternates { a, .. } => format!("alternates:{a}"),
            Change::Note { a, .. } => format!("note:{a}"),
            Change::Content { a, .. } => format!("content:{a}"),
            Change::SectionAdded { b, .. } => format!("section_added:{b}"),
            Change::SectionRemoved { a } => format!("section_removed:{a}"),
            Change::SectionMoved { a, .. } => format!("section_moved:{a}"),
            Change::SectionRenamed { a, .. } => format!("section_renamed:{a}"),
            Change::SectionNoted { a, .. } => format!("section_noted:{a}"),
        }
    }
}

/// A change with its key, as the window lists it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Entry {
    pub key: String,
    #[serde(flatten)]
    pub change: Change,
}

/// What `b` has that `a` has not ([`diff`]).
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub matching: Matching,
    /// Chapters first, in `b`'s order (those removed after them); then slots, those added,
    /// moved or changed in `b`'s order, those removed in `a`'s.
    pub changes: Vec<Change>,
    /// `b`'s slots matched to `a`'s, by their ids: b → a.
    slots: HashMap<SlotId, SlotId>,
    /// `b`'s chapters matched to `a`'s: b → a.
    sections: HashMap<SectionId, SectionId>,
    /// Whether the chapters were matched by place, sharing no id.
    by_place: bool,
}

/// What `b`'s sequence has that `a`'s has not (see the module's notes).
pub fn diff(a: &Doc, b: &Doc) -> Diff {
    let (sections, by_place) = match_sections(a, b);
    let (matching, slots) = match_slots(a, b);
    let mut changes = Vec::new();

    // Chapters.
    let a_sections: HashMap<SectionId, &Section> = a.sequence.sections.iter().map(|s| (s.id, s)).collect();
    let a_place: HashMap<SectionId, usize> = a.sequence.sections.iter().enumerate().map(|(i, s)| (s.id, i)).collect();
    let order: Vec<usize> =
        b.sequence.sections.iter().filter_map(|s| sections.get(&s.id).map(|a| a_place[a])).collect();
    let kept = in_order(&order);
    let mut before: Option<SectionId> = None;
    for bs in &b.sequence.sections {
        match sections.get(&bs.id) {
            None => changes.push(Change::SectionAdded { b: bs.id, after: before }),
            Some(&id) => {
                let theirs = a_sections[&id];
                if !kept.contains(&a_place[&id]) {
                    changes.push(Change::SectionMoved { a: id, b: bs.id, after: before });
                }
                if theirs.title != bs.title {
                    changes.push(Change::SectionRenamed { a: id, b: bs.id });
                }
                if theirs.note != bs.note {
                    changes.push(Change::SectionNoted { a: id, b: bs.id });
                }
                before = Some(id);
            }
        }
    }
    let matched: HashSet<SectionId> = sections.values().copied().collect();
    changes.extend(
        a.sequence.sections.iter().filter(|s| !matched.contains(&s.id)).map(|s| Change::SectionRemoved { a: s.id }),
    );

    // Slots.
    let mut a_slots: HashMap<SlotId, (usize, SectionId, &Slot)> = HashMap::new();
    for section in &a.sequence.sections {
        for slot in &section.slots {
            a_slots.insert(slot.id, (a_slots.len(), section.id, slot));
        }
    }
    // Which slots kept their order, chapter by chapter: a chapter that moved took its slots with
    // it. Only slots in their matched chapter count, so a slot in another chapter than before is
    // never in `kept` and is moved whatever its place.
    let mut kept: HashSet<usize> = HashSet::new();
    for bs in &b.sequence.sections {
        let home = sections.get(&bs.id);
        let order: Vec<usize> = bs
            .slots
            .iter()
            .filter_map(|s| slots.get(&s.id))
            .map(|a| a_slots[a])
            .filter(|(_, section, _)| home == Some(section))
            .map(|(at, _, _)| at)
            .collect();
        kept.extend(in_order(&order));
    }
    for bs in &b.sequence.sections {
        let mut before: Option<SlotId> = None;
        for slot in &bs.slots {
            let Some(&id) = slots.get(&slot.id) else {
                changes.push(Change::Added { b: slot.id, section: bs.id, after: before });
                continue;
            };
            let (at, _, theirs) = a_slots[&id];
            if !kept.contains(&at) {
                changes.push(Change::Moved { a: id, b: slot.id, section: bs.id, after: before });
            }
            let (a, b) = (id, slot.id);
            match (&theirs.kind, &slot.kind) {
                (SlotKind::Photo { stack: x, chosen: cx }, SlotKind::Photo { stack: y, chosen: cy }) => {
                    if x != y {
                        changes.push(Change::Alternates { a, b });
                    } else if cx != cy {
                        changes.push(Change::Chosen { a, b });
                    }
                }
                (x, y) if x != y => changes.push(Change::Content { a, b }),
                _ => {}
            }
            if theirs.note != slot.note {
                changes.push(Change::Note { a, b });
            }
            before = Some(id);
        }
    }
    let matched: HashSet<SlotId> = slots.values().copied().collect();
    changes.extend(a.sequence.slots().filter(|s| !matched.contains(&s.id)).map(|s| Change::Removed { a: s.id }));
    Diff { matching, changes, slots, sections, by_place }
}

impl Diff {
    /// Whether the two versions' sequences are the same.
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// The changes with their keys, as the window lists them.
    pub fn entries(&self) -> Vec<Entry> {
        self.changes.iter().map(|c| Entry { key: c.key(), change: c.clone() }).collect()
    }

    /// The ops that make the changes `pick` picks in `a`, as one batch: `a` and `b` are
    /// the documents this diff was made of. Empty when nothing is picked.
    pub fn to_ops(&self, a: &Doc, b: &Doc, pick: impl Fn(&Change) -> bool) -> Result<Vec<Op>, Error> {
        let picked: Vec<&Change> = self.changes.iter().filter(|c| pick(c)).collect();
        if picked.is_empty() {
            return Ok(Vec::new());
        }
        let b_slots: HashMap<SlotId, &Slot> = b.sequence.slots().map(|s| (s.id, s)).collect();
        let b_sections: HashMap<SectionId, &Section> = b.sequence.sections.iter().map(|s| (s.id, s)).collect();
        let mut plan = Plan::new(a);

        // The photos the changes bring, into the pool first.
        let mut keys: Vec<&str> = Vec::new();
        for change in &picked {
            if let Change::Added { b, .. }
            | Change::Chosen { b, .. }
            | Change::Alternates { b, .. }
            | Change::Content { b, .. } = change
            {
                keys.extend(b_slots[b].kind.keys());
            }
        }
        let mut seen = HashSet::new();
        let photos: Vec<PhotoRef> = keys
            .into_iter()
            .filter(|k| seen.insert(*k) && plan.doc.pooled(k).is_none())
            .map(|k| {
                b.pooled(k).map_or_else(|| PhotoRef { key: k.to_owned(), name: k.to_owned() }, |e| e.photo.clone())
            })
            .collect();
        if !photos.is_empty() {
            plan.push(Op::AddPhotos { photos })?;
        }

        // Chapters added and moved, in `b`'s order, each after the one before it.
        let added: HashSet<SectionId> = ids(&picked, |c| match c {
            Change::SectionAdded { b, .. } => Some(*b),
            _ => None,
        });
        let moved: HashSet<SectionId> = ids(&picked, |c| match c {
            Change::SectionMoved { b, .. } => Some(*b),
            _ => None,
        });
        let mut new_sections: HashMap<SectionId, SectionId> = HashMap::new();
        for (j, bs) in b.sequence.sections.iter().enumerate() {
            let after =
                b.sequence.sections[..j].iter().rev().find_map(|p| self.section_in(&plan.doc, &new_sections, p.id));
            if added.contains(&bs.id) {
                // Chapters matched by place keep ids of their own, as slots matched by photo do.
                let keep = !self.by_place && plan.doc.sequence.section(bs.id).is_none();
                let id = if keep { bs.id } else { SectionId::new() };
                plan.push(Op::AddSection { id, title: bs.title.clone(), after })?;
                if !bs.note.is_empty() {
                    plan.push(Op::NoteSection { id, note: bs.note.clone() })?;
                }
                new_sections.insert(bs.id, id);
            } else if moved.contains(&bs.id) {
                let id = self.sections[&bs.id];
                if !section_sits(&plan.doc, after, id) {
                    plan.push(Op::MoveSection { id, after })?;
                }
            }
        }
        for change in &picked {
            match change {
                Change::SectionRenamed { a, b } => {
                    plan.push(Op::RenameSection { id: *a, title: b_sections[b].title.clone() })?
                }
                Change::SectionNoted { a, b } => {
                    plan.push(Op::NoteSection { id: *a, note: b_sections[b].note.clone() })?
                }
                _ => {}
            }
        }

        // What fills the slots both have.
        for change in &picked {
            match change {
                Change::Chosen { a, b } => {
                    if let SlotKind::Photo { chosen, .. } = &b_slots[b].kind {
                        plan.push(Op::Choose { id: *a, key: chosen.clone() })?;
                    }
                }
                Change::Alternates { a, b } | Change::Content { a, b } => {
                    plan.push(Op::SetKind { id: *a, kind: b_slots[b].kind.clone() })?
                }
                Change::Note { a, b } => plan.push(Op::NoteSlot { id: *a, note: b_slots[b].note.clone() })?,
                _ => {}
            }
        }

        // Slots added and moved, in `b`'s order: each after the slot before it in its chapter
        // in `b` that is there by now.
        let added: HashSet<SlotId> = ids(&picked, |c| match c {
            Change::Added { b, .. } => Some(*b),
            _ => None,
        });
        let moved: HashSet<SlotId> = ids(&picked, |c| match c {
            Change::Moved { b, .. } => Some(*b),
            _ => None,
        });
        let flat: Vec<(&Section, usize)> =
            b.sequence.sections.iter().flat_map(|s| (0..s.slots.len()).map(move |i| (s, i))).collect();
        let mut new_slots: HashMap<SlotId, SlotId> = HashMap::new();
        for (k, &(bs, i)) in flat.iter().enumerate() {
            let slot = &bs.slots[i];
            if !added.contains(&slot.id) && !moved.contains(&slot.id) {
                continue;
            }
            let resolve = |id: SlotId| self.slots.get(&id).or_else(|| new_slots.get(&id)).copied();
            let (section, after) = match self.section_in(&plan.doc, &new_sections, bs.id) {
                Some(section) => {
                    let after = bs.slots[..i]
                        .iter()
                        .rev()
                        .find_map(|p| resolve(p.id).filter(|id| plan.at.get(id) == Some(&section)));
                    (section, after)
                }
                // Its chapter is not in `a` (its adding was not picked): after the slot before it
                // in the whole sequence that is there, else at the start of the first chapter.
                None => match flat[..k].iter().rev().find_map(|&(s, j)| {
                    resolve(s.slots[j].id).and_then(|id| plan.at.get(&id).map(|section| (*section, Some(id))))
                }) {
                    Some(place) => place,
                    None => {
                        let first =
                            plan.doc.sequence.sections.first().ok_or(Error::Invalid("no chapter to put it in"))?;
                        (first.id, None)
                    }
                },
            };
            if added.contains(&slot.id) {
                // A version matched by photo keeps ids of its own: the next comparison is by photo too.
                let keep = self.matching == Matching::Ids && !plan.at.contains_key(&slot.id);
                let id = if keep { slot.id } else { SlotId::new() };
                let new = Slot { id, kind: slot.kind.clone(), note: slot.note.clone() };
                plan.push(Op::InsertSlots { section, after, slots: vec![new] })?;
                new_slots.insert(slot.id, id);
            } else {
                let id = self.slots[&slot.id];
                if !slot_sits(&plan.doc, section, after, id) {
                    plan.push(Op::MoveSlots { ids: vec![id], section, after })?;
                }
            }
        }

        // Slots removed, then chapters. A slot leaves only by its own `Removed` change: every
        // slot still in a chapter being removed (one `b` keeps elsewhere, its move not picked,
        // or one `b` removed, its removal not picked) goes to the chapter beside it first,
        // so none is lost unasked.
        let gone: Vec<SlotId> = picked
            .iter()
            .filter_map(|c| match c {
                Change::Removed { a } if plan.at.contains_key(a) => Some(*a),
                _ => None,
            })
            .collect();
        if !gone.is_empty() {
            plan.push(Op::RemoveSlots { ids: gone })?;
        }
        for change in &picked {
            let Change::SectionRemoved { a: id } = change else { continue };
            let Some(at) = plan.doc.sequence.section(*id) else { continue };
            let sections = &plan.doc.sequence.sections;
            let kept: Vec<SlotId> = sections[at].slots.iter().map(|s| s.id).collect();
            if !kept.is_empty() {
                let (to, after) = match (at.checked_sub(1).map(|i| &sections[i]), sections.get(at + 1)) {
                    (Some(before), _) => (before.id, before.slots.last().map(|s| s.id)),
                    (None, Some(next)) => (next.id, None),
                    // The only chapter: it stays.
                    (None, None) => continue,
                };
                plan.push(Op::MoveSlots { ids: kept, section: to, after })?;
            }
            plan.push(Op::RemoveSection { id: *id })?;
        }
        Ok(plan.ops)
    }

    /// The chapter of `doc` that `b`'s chapter `id` is: the one it was matched to, or the
    /// one added for it, when `doc` has it.
    fn section_in(&self, doc: &Doc, added: &HashMap<SectionId, SectionId>, id: SectionId) -> Option<SectionId> {
        let mine = self.sections.get(&id).or_else(|| added.get(&id)).copied()?;
        doc.sequence.section(mine).map(|_| mine)
    }
}

/// Whether the slot `id` is in the chapter `section` right after `after` (first for none):
/// moving it there would change nothing.
fn slot_sits(doc: &Doc, section: SectionId, after: Option<SlotId>, id: SlotId) -> bool {
    let Some(s) = doc.sequence.section(section) else { return false };
    let slots = &doc.sequence.sections[s].slots;
    slots.iter().position(|x| x.id == id).is_some_and(|i| i.checked_sub(1).map(|p| slots[p].id) == after)
}

/// Whether the chapter `id` is right after the chapter `after` (first for none).
fn section_sits(doc: &Doc, after: Option<SectionId>, id: SectionId) -> bool {
    let sections = &doc.sequence.sections;
    doc.sequence.section(id).is_some_and(|i| i.checked_sub(1).map(|p| sections[p].id) == after)
}

/// The ids `of` finds among the changes.
fn ids<T: std::hash::Hash + Eq>(changes: &[&Change], of: impl Fn(&Change) -> Option<T>) -> HashSet<T> {
    changes.iter().filter_map(|c| of(c)).collect()
}

/// Ops being worked out: each is applied to the document as it is pushed, so the next is
/// placed against the document as the ones before left it, and where each slot is.
struct Plan {
    doc: Doc,
    ops: Vec<Op>,
    /// Every slot of `doc`, and its chapter.
    at: HashMap<SlotId, SectionId>,
}

impl Plan {
    fn new(a: &Doc) -> Self {
        let at = a.sequence.sections.iter().flat_map(|s| s.slots.iter().map(move |slot| (slot.id, s.id))).collect();
        Plan { doc: a.clone(), ops: Vec::new(), at }
    }

    fn push(&mut self, op: Op) -> Result<(), Error> {
        // On an error the plan is dropped: a half-changed document does not matter.
        apply_in_place(&mut self.doc, std::slice::from_ref(&op))?;
        match &op {
            Op::InsertSlots { section, slots, .. } => self.at.extend(slots.iter().map(|s| (s.id, *section))),
            Op::MoveSlots { ids, section, .. } => self.at.extend(ids.iter().map(|id| (*id, *section))),
            Op::RemoveSlots { ids } => {
                for id in ids {
                    self.at.remove(id);
                }
            }
            Op::RemoveSection { id } => self.at.retain(|_, s| s != id),
            _ => {}
        }
        self.ops.push(op);
        Ok(())
    }
}

/// `b`'s chapters matched to `a`'s: by id, or by place when they share none (true then).
fn match_sections(a: &Doc, b: &Doc) -> (HashMap<SectionId, SectionId>, bool) {
    let mine: HashSet<SectionId> = a.sequence.sections.iter().map(|s| s.id).collect();
    if b.sequence.sections.iter().any(|s| mine.contains(&s.id)) {
        (b.sequence.sections.iter().filter(|s| mine.contains(&s.id)).map(|s| (s.id, s.id)).collect(), false)
    } else {
        (b.sequence.sections.iter().zip(&a.sequence.sections).map(|(y, x)| (y.id, x.id)).collect(), true)
    }
}

/// `b`'s slots matched to `a`'s: by id, or by photo when they share none (see the module's
/// notes). Each slot of `a` is matched once at most.
fn match_slots(a: &Doc, b: &Doc) -> (Matching, HashMap<SlotId, SlotId>) {
    let mine: HashSet<SlotId> = a.sequence.slots().map(|s| s.id).collect();
    if mine.is_empty() || b.sequence.slots().any(|s| mine.contains(&s.id)) || b.sequence.slots().next().is_none() {
        let matched = b.sequence.slots().filter(|s| mine.contains(&s.id)).map(|s| (s.id, s.id)).collect();
        return (Matching::Ids, matched);
    }
    let mut shown: HashMap<String, VecDeque<SlotId>> = HashMap::new();
    let mut held: HashMap<&str, VecDeque<SlotId>> = HashMap::new();
    for slot in a.sequence.slots() {
        if let Some(face) = face(&slot.kind) {
            shown.entry(face).or_default().push_back(slot.id);
        }
        for key in slot.kind.keys() {
            held.entry(key).or_default().push_back(slot.id);
        }
    }
    let mut taken: HashSet<SlotId> = HashSet::new();
    let mut matched = HashMap::new();
    let first_free = |queue: Option<&mut VecDeque<SlotId>>, taken: &HashSet<SlotId>| {
        let queue = queue?;
        while let Some(id) = queue.front().copied() {
            if !taken.contains(&id) {
                return Some(id);
            }
            queue.pop_front();
        }
        None
    };
    let mut rest = Vec::new();
    for slot in b.sequence.slots() {
        let Some(face) = face(&slot.kind) else { continue };
        match first_free(shown.get_mut(&face), &taken) {
            Some(id) => {
                taken.insert(id);
                matched.insert(slot.id, id);
            }
            None => rest.push(slot),
        }
    }
    for slot in rest {
        if let Some(id) = slot.kind.keys().find_map(|k| first_free(held.get_mut(k), &taken)) {
            taken.insert(id);
            matched.insert(slot.id, id);
        }
    }
    (Matching::Photos, matched)
}

/// What a slot shows, to match it by when ids do not: its chosen photo, or its text or
/// placeholder as it is. None for a kind a newer build wrote.
fn face(kind: &SlotKind) -> Option<String> {
    match kind {
        SlotKind::Photo { chosen, .. } => Some(chosen.clone()),
        // Not a key: photo keys never start with a NUL.
        SlotKind::Text { text } => Some(format!("\0text\0{text}")),
        SlotKind::Placeholder { kind, label } => Some(format!("\0hold\0{kind:?}\0{label}")),
        SlotKind::Unknown => None,
    }
}

/// The values of one longest increasing run in `seq` (whose values are all different):
/// the places in `a` of the slots that keep their order in `b`.
fn in_order(seq: &[usize]) -> HashSet<usize> {
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; seq.len()];
    for (i, &v) in seq.iter().enumerate() {
        let at = tails.partition_point(|&t| seq[t] < v);
        if at > 0 {
            before[i] = Some(tails[at - 1]);
        }
        if at == tails.len() {
            tails.push(i);
        } else {
            tails[at] = i;
        }
    }
    let mut out = HashSet::new();
    let mut at = tails.last().copied();
    while let Some(i) = at {
        out.insert(seq[i]);
        at = before[i];
    }
    out
}

#[cfg(test)]
mod tests {
    use rand::rngs::SmallRng;
    use rand::{RngExt, SeedableRng};

    use super::*;
    use crate::apply;
    use crate::testing::{check, doc_with, random_move, random_ops};

    /// A slot as the user sees it: its id (when compared), what fills it, its note.
    type Seen = (Option<SlotId>, SlotKind, String);

    /// A sequence as the user sees it: chapters (title, note) and their slots, with the
    /// slots' ids when `ids`.
    fn shape(doc: &Doc, ids: bool) -> Vec<(String, String, Vec<Seen>)> {
        doc.sequence
            .sections
            .iter()
            .map(|s| {
                let slots = s.slots.iter().map(|x| (ids.then_some(x.id), x.kind.clone(), x.note.clone())).collect();
                (s.title.clone(), s.note.clone(), slots)
            })
            .collect()
    }

    /// Two versions of one start, each changed on its own by `edits` random batches.
    fn apart(seed: u64, slots: usize, edits: usize) -> (Doc, Doc) {
        let mut rng = SmallRng::seed_from_u64(seed);
        let start = doc_with(&mut rng, slots, 3);
        let (mut a, mut b) = (start.clone(), start);
        for _ in 0..edits {
            let ops = random_ops(&mut rng, &a);
            apply(&mut a, &ops).unwrap();
            let ops = random_ops(&mut rng, &b);
            apply(&mut b, &ops).unwrap();
        }
        (a, b)
    }

    fn carried(a: &Doc, b: &Doc, pick: impl Fn(&Change) -> bool) -> Doc {
        let d = diff(a, b);
        let ops = d.to_ops(a, b, pick).unwrap();
        let mut out = a.clone();
        apply(&mut out, &ops).unwrap();
        check(&out);
        out
    }

    #[test]
    fn every_change_carried_makes_a_the_same_as_b() {
        let mut by_id = 0;
        for seed in 0..60 {
            let (a, b) = apart(seed, 40, 25);
            let d = diff(&a, &b);
            // Now and then every slot of the start is gone from one side: by photo then.
            let ids = d.matching == Matching::Ids;
            by_id += usize::from(ids);
            let out = carried(&a, &b, |_| true);
            assert_eq!(shape(&out, ids), shape(&b, ids), "seed {seed}");
            assert!(diff(&out, &b).is_empty(), "seed {seed}: {:?}", diff(&out, &b).changes);
        }
        assert!(by_id > 40, "most pairs share slots: {by_id}");
    }

    #[test]
    fn versions_with_no_slot_id_in_common_are_matched_by_photo() {
        for seed in 0..40 {
            let (a, mut b) = apart(seed + 100, 30, 15);
            for section in &mut b.sequence.sections {
                for slot in &mut section.slots {
                    slot.id = SlotId::new();
                }
            }
            let d = diff(&a, &b);
            assert_eq!(d.matching, Matching::Photos, "seed {seed}");
            let out = carried(&a, &b, |_| true);
            assert_eq!(shape(&out, false), shape(&b, false), "seed {seed}");
            assert_eq!(diff(&out, &b).matching, Matching::Photos, "new slots get ids of their own");
        }
    }

    #[test]
    fn chapters_with_no_id_in_common_are_matched_by_place() {
        let (a, mut b) = apart(7, 20, 10);
        for section in &mut b.sequence.sections {
            section.id = SectionId::new();
        }
        let out = carried(&a, &b, |_| true);
        assert_eq!(shape(&out, true), shape(&b, true));
    }

    /// The slots of `a` that `out` no longer has, and are not among the removals picked.
    fn lost(a: &Doc, out: &Doc, picked: &HashSet<String>) -> Vec<SlotId> {
        a.sequence
            .slots()
            .map(|s| s.id)
            .filter(|id| out.sequence.slot(*id).is_none() && !picked.contains(&format!("removed:{id}")))
            .collect()
    }

    #[test]
    fn any_changes_picked_apply_and_lose_no_slot_unasked() {
        let mut rng = SmallRng::seed_from_u64(99);
        let mut chapters_removed = 0;
        for seed in 0..80 {
            let (a, b) = apart(seed + 1000, 30, 20);
            let d = diff(&a, &b);
            for _ in 0..5 {
                let keep: HashSet<String> =
                    d.changes.iter().filter(|_| rng.random_bool(0.4)).map(Change::key).collect();
                chapters_removed += keep.iter().filter(|k| k.starts_with("section_removed:")).count();
                let out = carried(&a, &b, |c| keep.contains(&c.key()));
                assert_eq!(lost(&a, &out, &keep), [], "seed {seed}: {keep:?}");
            }
            // Each chapter removal alone: its slots all stay, in the chapter beside it.
            for c in d.changes.iter().filter(|c| matches!(c, Change::SectionRemoved { .. })) {
                let keep = HashSet::from([c.key()]);
                let out = carried(&a, &b, |x| keep.contains(&x.key()));
                assert_eq!(lost(&a, &out, &keep), [], "seed {seed}: {c:?} alone");
                assert_eq!(out.sequence.slots().count(), a.sequence.slots().count(), "seed {seed}");
            }
        }
        assert!(chapters_removed > 20, "chapter removals were picked: {chapters_removed}");
    }

    #[test]
    fn a_chapter_removed_alone_keeps_the_slots_b_removed_too() {
        // The reviewer's case: b removes a chapter and the slot in it; only the chapter
        // removal is picked, so the slot stays.
        let (mut a, ids) = version(&["a", "b", "c"]);
        let one = a.sequence.sections[0].id;
        let two = SectionId::new();
        apply(
            &mut a,
            &[
                Op::AddSection { id: two, title: "Two".into(), after: Some(one) },
                Op::MoveSlots { ids: vec![ids[2]], section: two, after: None },
            ],
        )
        .unwrap();
        let mut b = a.clone();
        apply(&mut b, &[Op::RemoveSection { id: two }]).unwrap();
        let d = diff(&a, &b);
        assert_eq!(keys(&d.changes), ["section_removed", "removed"]);
        let out = carried(&a, &b, |c| matches!(c, Change::SectionRemoved { .. }));
        assert_eq!((out.sequence.sections.len(), chosen(&out)), (1, "abc".to_owned()), "c moved to the chapter before");
        assert_eq!(chosen(&carried(&a, &b, |_| true)), "ab", "both picked: c goes");
    }

    #[test]
    fn a_slot_already_in_place_is_not_moved_again() {
        // A move is made only where the slot is not already: no op that changes nothing.
        let (a, ids) = version(&["a", "b", "c", "d"]);
        let section = a.sequence.sections[0].id;
        let mut b = a.clone();
        apply(&mut b, &[Op::MoveSlots { ids: vec![ids[3]], section, after: None }]).unwrap();
        let ops = diff(&a, &b).to_ops(&a, &b, |_| true).unwrap();
        assert_eq!(ops, [Op::MoveSlots { ids: vec![ids[3]], section, after: None }]);
        // Each op of a full carry changes the document.
        for seed in 0..30 {
            let (a, b) = apart(seed + 3000, 25, 15);
            let ops = diff(&a, &b).to_ops(&a, &b, |_| true).unwrap();
            let mut doc = a.clone();
            for op in &ops {
                let before = doc.clone();
                apply(&mut doc, std::slice::from_ref(op)).unwrap();
                if matches!(op, Op::MoveSlots { .. } | Op::MoveSection { .. }) {
                    assert_ne!(doc, before, "seed {seed}: {op:?} moves nothing");
                }
            }
        }
    }

    #[test]
    fn nothing_picked_is_no_op_and_the_same_is_no_change() {
        let (a, b) = apart(3, 20, 10);
        assert!(diff(&a, &b).to_ops(&a, &b, |_| false).unwrap().is_empty());
        assert!(diff(&a, &a).is_empty());
        assert!(diff(&b, &b.clone()).is_empty());
    }

    /// A version of photos `keys` in one chapter, and the ids of its slots.
    fn version(keys: &[&str]) -> (Doc, Vec<SlotId>) {
        let section = SectionId::new();
        let mut doc = Doc::new(section);
        let photos = keys.iter().map(|k| PhotoRef { key: (*k).into(), name: format!("{k}.raf") }).collect();
        let slots: Vec<Slot> =
            keys.iter().map(|k| Slot { id: SlotId::new(), kind: SlotKind::photo(*k), note: String::new() }).collect();
        let ids = slots.iter().map(|s| s.id).collect();
        apply(&mut doc, &[Op::AddPhotos { photos }, Op::InsertSlots { section, after: None, slots }]).unwrap();
        (doc, ids)
    }

    fn keys(changes: &[Change]) -> Vec<&'static str> {
        changes
            .iter()
            .map(|c| match c {
                Change::Added { .. } => "added",
                Change::Removed { .. } => "removed",
                Change::Moved { .. } => "moved",
                Change::Chosen { .. } => "chosen",
                Change::Alternates { .. } => "alternates",
                Change::Note { .. } => "note",
                Change::Content { .. } => "content",
                Change::SectionAdded { .. } => "section_added",
                Change::SectionRemoved { .. } => "section_removed",
                Change::SectionMoved { .. } => "section_moved",
                Change::SectionRenamed { .. } => "section_renamed",
                Change::SectionNoted { .. } => "section_noted",
            })
            .collect()
    }

    fn chosen(doc: &Doc) -> String {
        doc.sequence
            .slots()
            .map(|s| match &s.kind {
                SlotKind::Photo { chosen, .. } => chosen.clone(),
                SlotKind::Text { text } => text.clone(),
                _ => "?".into(),
            })
            .collect()
    }

    #[test]
    fn one_slot_moved_is_one_move_found_by_the_longest_common_run() {
        let (a, ids) = version(&["a", "b", "c", "d", "e"]);
        let mut b = a.clone();
        let section = b.sequence.sections[0].id;
        apply(&mut b, &[Op::MoveSlots { ids: vec![ids[0]], section, after: Some(ids[3]) }]).unwrap();
        assert_eq!(chosen(&b), "bcdae");
        let d = diff(&a, &b);
        assert_eq!(d.changes, [Change::Moved { a: ids[0], b: ids[0], section, after: Some(ids[3]) }]);
        assert_eq!(chosen(&carried(&a, &b, |_| true)), "bcdae");
    }

    /// Chapters of the photos `keys` (one string each, a photo a letter), and the ids of their
    /// slots by chapter.
    fn chapters(keys: &[&str]) -> (Doc, Vec<SectionId>, Vec<Vec<SlotId>>) {
        let (mut doc, _) = version(&[]);
        let mut sections = vec![doc.sequence.sections[0].id];
        let mut ids = Vec::new();
        for (i, part) in keys.iter().enumerate() {
            if i > 0 {
                let id = SectionId::new();
                apply(&mut doc, &[Op::AddSection { id, title: format!("s{i}"), after: sections.last().copied() }])
                    .unwrap();
                sections.push(id);
            }
            let photos = part.chars().map(|k| PhotoRef { key: k.into(), name: format!("{k}.raf") }).collect();
            let slots: Vec<Slot> = part
                .chars()
                .map(|k| Slot { id: SlotId::new(), kind: SlotKind::photo(k.to_string()), note: String::new() })
                .collect();
            ids.push(slots.iter().map(|s| s.id).collect());
            let section = sections[i];
            apply(&mut doc, &[Op::AddPhotos { photos }, Op::InsertSlots { section, after: None, slots }]).unwrap();
        }
        (doc, sections, ids)
    }

    /// Three chapters of photos abc, def, ghi in `a`; in `b` the last first, one photo moved
    /// inside the first, one taken out of the second, one added to the third.
    fn moved_to_the_front() -> (Doc, Doc, Vec<SectionId>, Vec<Vec<SlotId>>) {
        let (a, sections, ids) = chapters(&["abc", "def", "ghi"]);
        let mut b = a.clone();
        apply(
            &mut b,
            &[
                Op::MoveSection { id: sections[2], after: None },
                Op::MoveSlots { ids: vec![ids[0][0]], section: sections[0], after: Some(ids[0][2]) },
                Op::RemoveSlots { ids: vec![ids[1][1]] },
                Op::InsertSlots {
                    section: sections[2],
                    after: Some(ids[2][2]),
                    slots: vec![Slot { id: SlotId::new(), kind: SlotKind::photo("a"), note: String::new() }],
                },
            ],
        )
        .unwrap();
        (a, b, sections, ids)
    }

    /// The photos of each chapter, in order.
    fn by_chapter(doc: &Doc) -> Vec<String> {
        doc.sequence
            .sections
            .iter()
            .map(|s| {
                s.slots
                    .iter()
                    .map(|s| match &s.kind {
                        SlotKind::Photo { chosen, .. } => chosen.clone(),
                        _ => "?".into(),
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn a_chapter_moved_to_the_front_is_one_move_and_its_photos_stay() {
        let (a, b, _, ids) = moved_to_the_front();
        let d = diff(&a, &b);
        assert_eq!(keys(&d.changes), ["section_moved", "added", "moved", "removed"], "{:?}", d.changes);
        assert!(matches!(d.changes[2], Change::Moved { a, .. } if a == ids[0][0]));
        assert!(matches!(d.changes[3], Change::Removed { a } if a == ids[1][1]));
        assert_eq!(shape(&carried(&a, &b, |_| true), true), shape(&b, true));
    }

    #[test]
    fn carrying_only_the_photo_moves_leaves_the_chapters_where_they_were() {
        let (a, b, _, _) = moved_to_the_front();
        let out = carried(&a, &b, |c| matches!(c, Change::Moved { .. }));
        // The chapters in a's order; the photo moved to the end of the first.
        assert_eq!(by_chapter(&out), ["bca", "def", "ghi"]);
    }

    #[test]
    fn carrying_only_the_chapter_move_keeps_the_photos_in_order() {
        let (a, b, sections, _) = moved_to_the_front();
        let out = carried(&a, &b, |c| matches!(c, Change::SectionMoved { .. }));
        let order: Vec<SectionId> = out.sequence.sections.iter().map(|s| s.id).collect();
        assert_eq!(order, [sections[2], sections[0], sections[1]]);
        assert_eq!(by_chapter(&out), ["ghi", "abc", "def"]);
    }

    #[test]
    fn a_photo_moved_to_another_chapter_is_moved_and_the_others_are_not() {
        let (a, sections, ids) = chapters(&["abc", "def"]);
        let mut b = a.clone();
        apply(&mut b, &[Op::MoveSlots { ids: vec![ids[0][1]], section: sections[1], after: Some(ids[1][0]) }]).unwrap();
        let d = diff(&a, &b);
        assert_eq!(
            d.changes,
            [Change::Moved { a: ids[0][1], b: ids[0][1], section: sections[1], after: Some(ids[1][0]) }]
        );
        assert_eq!(shape(&carried(&a, &b, |_| true), true), shape(&b, true));
    }

    #[test]
    fn a_reorder_inside_a_chapter_is_found_there_only() {
        let (a, sections, ids) = chapters(&["abc", "def"]);
        let mut b = a.clone();
        apply(&mut b, &[Op::MoveSlots { ids: vec![ids[1][2]], section: sections[1], after: None }]).unwrap();
        let d = diff(&a, &b);
        assert_eq!(d.changes, [Change::Moved { a: ids[1][2], b: ids[1][2], section: sections[1], after: None }]);
        assert_eq!(shape(&carried(&a, &b, |_| true), true), shape(&b, true));
    }

    #[test]
    fn a_chapter_removed_whose_slots_went_to_another_is_moved_not_kept() {
        let (a, sections, ids) = chapters(&["abc", "def"]);
        let mut b = a.clone();
        // d and e go to the first chapter, f goes with the chapter that is removed.
        apply(
            &mut b,
            &[
                Op::MoveSlots { ids: vec![ids[1][0], ids[1][1]], section: sections[0], after: Some(ids[0][2]) },
                Op::RemoveSlots { ids: vec![ids[1][2]] },
                Op::RemoveSection { id: sections[1] },
            ],
        )
        .unwrap();
        let d = diff(&a, &b);
        assert_eq!(keys(&d.changes), ["section_removed", "moved", "moved", "removed"], "{:?}", d.changes);
        assert_eq!(shape(&carried(&a, &b, |_| true), true), shape(&b, true));
    }

    #[test]
    fn a_chapter_split_is_a_new_chapter_and_a_move_for_each_slot_that_went() {
        let (a, sections, ids) = chapters(&["abcd"]);
        let mut b = a.clone();
        let new = SectionId::new();
        apply(
            &mut b,
            &[
                Op::AddSection { id: new, title: "New".into(), after: Some(sections[0]) },
                Op::MoveSlots { ids: vec![ids[0][2], ids[0][3]], section: new, after: None },
            ],
        )
        .unwrap();
        let d = diff(&a, &b);
        assert_eq!(keys(&d.changes), ["section_added", "moved", "moved"], "{:?}", d.changes);
        assert_eq!(by_chapter(&carried(&a, &b, |_| true)), ["ab", "cd"]);
    }

    #[test]
    fn each_kind_of_change_is_told_apart() {
        let (a, ids) = version(&["a", "b", "c", "d"]);
        let section = a.sequence.sections[0].id;
        let mut b = a.clone();
        let text = Slot { id: SlotId::new(), kind: SlotKind::Text { text: "Title".into() }, note: String::new() };
        let two = SectionId::new();
        apply(
            &mut b,
            &[
                Op::AddPhotos { photos: vec![PhotoRef { key: "x".into(), name: "x.raf".into() }] },
                Op::InsertSlots { section, after: None, slots: vec![text.clone()] },
                Op::RemoveSlots { ids: vec![ids[1]] },
                Op::AddAlternate { id: ids[2], key: "x".into() },
                Op::NoteSlot { id: ids[3], note: "last".into() },
                Op::RenameSection { id: section, title: "One".into() },
                Op::AddSection { id: two, title: "Two".into(), after: Some(section) },
            ],
        )
        .unwrap();
        let d = diff(&a, &b);
        assert_eq!(keys(&d.changes), ["section_renamed", "section_added", "added", "alternates", "note", "removed"]);
        assert_eq!(d.changes[2], Change::Added { b: text.id, section, after: None });

        // Only the text and the removal: the text at the start, b gone, the rest as it was.
        let out = carried(&a, &b, |c| matches!(c, Change::Added { .. } | Change::Removed { .. }));
        assert_eq!(chosen(&out), "Titleacd");
        assert_eq!(out.sequence.sections.len(), 1, "the chapter was not picked");
        assert_eq!(out.sequence.slot(text.id).map(|s| s.id), Some(text.id), "ids kept when matched by id");

        // The photo chosen, alone.
        let mut c = a.clone();
        apply(&mut c, &[Op::AddPhotos { photos: vec![PhotoRef { key: "y".into(), name: "y".into() }] }]).unwrap();
        apply(&mut c, &[Op::AddAlternate { id: ids[0], key: "y".into() }]).unwrap();
        let mut c2 = c.clone();
        apply(&mut c2, &[Op::Choose { id: ids[0], key: "y".into() }]).unwrap();
        let d = diff(&c, &c2);
        assert_eq!(d.changes, [Change::Chosen { a: ids[0], b: ids[0] }]);
        assert_eq!(d.to_ops(&c, &c2, |_| true).unwrap(), [Op::Choose { id: ids[0], key: "y".into() }]);
    }

    #[test]
    fn an_added_slot_goes_after_the_previous_common_slot() {
        let (a, ids) = version(&["a", "b", "c"]);
        let section = a.sequence.sections[0].id;
        let mut b = a.clone();
        let new = |k: &str| Slot { id: SlotId::new(), kind: SlotKind::photo(k), note: String::new() };
        let (x, y) = (new("x"), new("y"));
        let photos = ["x", "y"].map(|k| PhotoRef { key: k.into(), name: k.into() }).to_vec();
        apply(
            &mut b,
            &[
                Op::AddPhotos { photos },
                Op::InsertSlots { section, after: Some(ids[1]), slots: vec![x.clone(), y.clone()] },
            ],
        )
        .unwrap();
        assert_eq!(chosen(&b), "abxyc");
        // y alone: after b, the slot before it that a has (x not being carried).
        let out = carried(&a, &b, |c| c.key() == format!("added:{}", y.id));
        assert_eq!(chosen(&out), "abyc");
        assert!(out.pooled("y").is_some() && out.pooled("x").is_none(), "the pool takes what is carried");
        // Both: in b's order.
        assert_eq!(chosen(&carried(&a, &b, |_| true)), "abxyc");
    }

    #[test]
    fn a_chapter_removed_keeps_the_slots_b_still_has() {
        let (mut a, ids) = version(&["a", "b", "c"]);
        let one = a.sequence.sections[0].id;
        let two = SectionId::new();
        apply(
            &mut a,
            &[
                Op::AddSection { id: two, title: "Two".into(), after: Some(one) },
                Op::MoveSlots { ids: vec![ids[2]], section: two, after: None },
            ],
        )
        .unwrap();
        let mut b = a.clone();
        // b keeps c, in the first chapter, and drops the second.
        apply(&mut b, &[Op::MoveSlots { ids: vec![ids[2]], section: one, after: None }, Op::RemoveSection { id: two }])
            .unwrap();
        let d = diff(&a, &b);
        assert_eq!(keys(&d.changes), ["section_removed", "moved"]);
        let out = carried(&a, &b, |c| matches!(c, Change::SectionRemoved { .. }));
        assert_eq!(out.sequence.sections.len(), 1);
        assert_eq!(chosen(&out), "abc", "c went to the chapter before, not with the chapter");
        assert_eq!(chosen(&carried(&a, &b, |_| true)), "cab");
    }

    #[test]
    fn a_thousand_slots_each_side_compare_quickly() {
        // Moves, with the odd other change: all 1000 slots stay on both sides.
        let mut rng = SmallRng::seed_from_u64(5);
        let a = doc_with(&mut rng, 1000, 10);
        let mut b = a.clone();
        for n in 0..300 {
            let ops = if n % 10 == 0 { random_ops(&mut rng, &b) } else { vec![random_move(&mut rng, &b)] };
            apply(&mut b, &ops).unwrap();
        }
        let started = std::time::Instant::now();
        let d = diff(&a, &b);
        let ops = d.to_ops(&a, &b, |_| true).unwrap();
        let took = started.elapsed();
        let mut out = a.clone();
        apply(&mut out, &ops).unwrap();
        assert_eq!(shape(&out, true), shape(&b, true));
        // The budget is 50 ms on a release build; a debug build is slower, so this only
        // catches something quadratic gone wrong.
        assert!(took.as_millis() < 2_000, "{took:?}");
    }

    #[test]
    fn the_longest_run_in_order_is_kept() {
        assert_eq!(in_order(&[]), HashSet::new());
        let kept = in_order(&[3, 0, 1, 4, 2]);
        assert_eq!(kept.len(), 3);
        assert!(kept == HashSet::from([0, 1, 4]) || kept == HashSet::from([0, 1, 2]));
        assert_eq!(in_order(&[4, 3, 2, 1]).len(), 1);
    }

    #[test]
    fn a_change_reads_out_with_its_key() {
        let id = SlotId::new();
        let entry = Entry { key: Change::Removed { a: id }.key(), change: Change::Removed { a: id } };
        let json = serde_json::to_value(&entry).unwrap();
        assert_eq!(json["kind"], "removed");
        assert_eq!(json["key"], format!("removed:{id}"));
        assert_eq!(json["a"], id.to_string());
    }
}
