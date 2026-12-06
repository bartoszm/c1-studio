//! Changes to the pool made for several versions at once.
//!
//! Each version keeps a pool of its own. A photo added, taken out or noted in one version
//! can be made in others too, and each of them takes it by these rules, so nothing the
//! user did in another version is undone or overwritten without being asked:
//! - a photo added is added where it is not pooled yet;
//! - a photo taken out stays in a version whose sequence holds it (chosen or as an
//!   alternate), and is reported as kept there;
//! - a note reaches a version whose note on the photo is still what the version the change
//!   was made in had before it; one that differs is reported as a conflict, and is
//!   overwritten only when the caller says so.
//!
//! [`spread`] works these out for one version: what is left of the ops to apply to it,
//! and what was kept from it.

use std::collections::HashMap;

use serde::Serialize;

use crate::{Doc, Error, Op};

/// The ops one version takes, and what it was spared.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Spread {
    /// What is left to apply to it; empty when nothing changes there.
    pub ops: Vec<Op>,
    /// Photos it was asked to take out of its pool and keeps, as its sequence holds them.
    pub kept: Vec<String>,
    /// Photos whose note it keeps, as the note differs from what the version the change
    /// was made in had before it.
    pub conflicts: Vec<String>,
}

/// Whether `op` is a change to the pool alone: the only ops that reach other versions.
pub fn is_pool_op(op: &Op) -> bool {
    matches!(op, Op::AddPhotos { .. } | Op::RemovePhotos { .. } | Op::NotePhoto { .. })
}

/// The notes `doc`'s pool has on the photos `ops` note: what another version's note must
/// still be for a note to reach it.
pub fn notes_before(doc: &Doc, ops: &[Op]) -> HashMap<String, String> {
    ops.iter()
        .filter_map(|op| match op {
            Op::NotePhoto { key, .. } => {
                Some((key.clone(), doc.pooled(key).map(|e| e.note.clone()).unwrap_or_default()))
            }
            _ => None,
        })
        .collect()
}

/// What of the pool ops `ops` the version `doc` takes, by the module's rules, read against
/// the version as it is before them. `before` is the notes of the version the change was
/// made in ([`notes_before`]); none for that version itself, whose notes are the user's to
/// change. With `overwrite`, a note reaches a version whatever its own was.
pub fn spread(
    doc: &Doc,
    ops: &[Op],
    before: Option<&HashMap<String, String>>,
    overwrite: bool,
) -> Result<Spread, Error> {
    let mut out = Spread::default();
    for op in ops {
        match op {
            Op::AddPhotos { .. } => out.ops.push(op.clone()),
            Op::RemovePhotos { keys } => {
                let mut gone = Vec::new();
                for key in keys {
                    if doc.pooled(key).is_none() || gone.contains(key) || out.kept.contains(key) {
                        continue;
                    }
                    if doc.sequence.uses(key) {
                        out.kept.push(key.clone());
                    } else {
                        gone.push(key.clone());
                    }
                }
                if !gone.is_empty() {
                    out.ops.push(Op::RemovePhotos { keys: gone });
                }
            }
            Op::NotePhoto { key, note } => {
                let Some(entry) = doc.pooled(key) else { continue };
                if entry.note == *note {
                    continue;
                }
                let theirs = before.map(|notes| notes.get(key).map(String::as_str).unwrap_or_default());
                if theirs.is_some_and(|was| was != entry.note) && !overwrite {
                    out.conflicts.push(key.clone());
                } else {
                    out.ops.push(op.clone());
                }
            }
            _ => return Err(Error::Invalid("only changes to the pool reach other versions")),
        }
    }
    Ok(out)
}

/// How each version's sequence uses a photo.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Use {
    /// A slot shows it.
    Chosen,
    /// A slot holds it as an alternate, and shows another.
    Alternate,
}

/// How `doc`'s sequence uses each photo it holds: chosen wins over alternate.
pub fn uses(doc: &Doc) -> HashMap<&str, Use> {
    let mut out: HashMap<&str, Use> = HashMap::new();
    for slot in doc.sequence.slots() {
        if let crate::SlotKind::Photo { stack, chosen } = &slot.kind {
            for key in stack {
                let how = if key == chosen { Use::Chosen } else { Use::Alternate };
                let at = out.entry(key).or_insert(how);
                if how == Use::Chosen {
                    *at = Use::Chosen;
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{PhotoRef, SectionId, Slot, SlotId, SlotKind, apply};

    /// A version with `pooled` in its pool, `used` in slots of its own, and the notes given.
    fn version(pooled: &[&str], used: &[&str], notes: &[(&str, &str)]) -> Doc {
        let section = SectionId::new();
        let mut doc = Doc::new(section);
        let photos = pooled.iter().map(|k| PhotoRef { key: (*k).into(), name: format!("{k}.raf") }).collect();
        let mut ops = vec![Op::AddPhotos { photos }];
        let slots = used.iter().map(|k| Slot { id: SlotId::new(), kind: SlotKind::photo(*k), note: String::new() });
        ops.push(Op::InsertSlots { section, after: None, slots: slots.collect() });
        ops.extend(notes.iter().map(|(k, n)| Op::NotePhoto { key: (*k).into(), note: (*n).into() }));
        apply(&mut doc, &ops).unwrap();
        doc
    }

    fn remove(keys: &[&str]) -> Op {
        Op::RemovePhotos { keys: keys.iter().map(|k| (*k).to_string()).collect() }
    }

    #[test]
    fn a_photo_a_version_uses_stays_in_its_pool() {
        let doc = version(&["a", "b", "c"], &["b"], &[]);
        let out = spread(&doc, &[remove(&["a", "b", "x"])], None, false).unwrap();
        assert_eq!(out.ops, [remove(&["a"])], "x is not pooled there: nothing to do");
        assert_eq!(out.kept, ["b"]);
        let mut after = doc.clone();
        apply(&mut after, &out.ops).unwrap();
        assert!(after.pooled("b").is_some() && after.pooled("a").is_none());
        // Nothing left to take out: no op at all, so no revision.
        assert!(spread(&after, &[remove(&["a"])], None, false).unwrap().ops.is_empty());
    }

    #[test]
    fn an_alternate_counts_as_used() {
        let mut doc = version(&["a", "b"], &["a"], &[]);
        let slot = doc.sequence.slots().next().unwrap().id;
        apply(&mut doc, &[Op::AddAlternate { id: slot, key: "b".into() }]).unwrap();
        assert_eq!(spread(&doc, &[remove(&["b"])], None, false).unwrap().kept, ["b"]);
        assert_eq!(uses(&doc).get("b"), Some(&Use::Alternate));
        assert_eq!(uses(&doc).get("a"), Some(&Use::Chosen));
    }

    #[test]
    fn a_note_that_differs_is_a_conflict_unless_overwritten() {
        let source = version(&["a"], &[], &[("a", "dusk")]);
        let note = Op::NotePhoto { key: "a".into(), note: "dawn".into() };
        let before = notes_before(&source, std::slice::from_ref(&note));
        assert_eq!(before["a"], "dusk");

        let same = version(&["a"], &[], &[("a", "dusk")]);
        assert_eq!(
            spread(&same, std::slice::from_ref(&note), Some(&before), false).unwrap().ops,
            std::slice::from_ref(&note)
        );
        let own = version(&["a"], &[], &[("a", "the user's own")]);
        let out = spread(&own, std::slice::from_ref(&note), Some(&before), false).unwrap();
        assert!(out.ops.is_empty());
        assert_eq!(out.conflicts, ["a"]);
        let forced = spread(&own, std::slice::from_ref(&note), Some(&before), true).unwrap();
        assert_eq!((forced.ops.len(), forced.conflicts.len()), (1, 0));
        // Already says it: nothing to do, and no conflict.
        let done = version(&["a"], &[], &[("a", "dawn")]);
        assert_eq!(spread(&done, std::slice::from_ref(&note), Some(&before), false).unwrap(), Spread::default());
        // The source's own note always changes.
        assert_eq!(spread(&own, std::slice::from_ref(&note), None, false).unwrap().ops.len(), 1);
    }

    #[test]
    fn only_pool_ops_spread() {
        let doc = version(&["a"], &["a"], &[]);
        let slot = doc.sequence.slots().next().unwrap().id;
        let move_it = Op::RemoveSlots { ids: vec![slot] };
        assert!(!is_pool_op(&move_it));
        assert!(spread(&doc, &[move_it], None, false).is_err());
    }
}
