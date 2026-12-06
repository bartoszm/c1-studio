//! Made-up documents and random ops, for the tests of ops and history.

use rand::RngExt;
use rand::rngs::SmallRng;

use crate::{Doc, Op, PhotoRef, PlaceholderKind, SectionId, Slot, SlotId, SlotKind, apply};

/// A document of `slots` photo slots spread over `sections` sections, every photo pooled.
pub fn doc_with(rng: &mut SmallRng, slots: usize, sections: usize) -> Doc {
    let ids: Vec<SectionId> = (0..sections).map(|_| SectionId::new()).collect();
    let mut doc = Doc::new(ids[0]);
    let photos = (0..slots).map(|n| PhotoRef { key: format!("k{n}"), name: format!("DSCF{n:04}.RAF") }).collect();
    let mut ops = vec![Op::AddPhotos { photos }];
    for pair in ids.windows(2) {
        ops.push(Op::AddSection { id: pair[1], title: String::new(), after: Some(pair[0]) });
    }
    for n in 0..slots {
        let section = ids[rng.random_range(0..sections)];
        let slot = Slot { id: SlotId::new(), kind: SlotKind::photo(format!("k{n}")), note: String::new() };
        ops.push(Op::InsertSlots { section, after: None, slots: vec![slot] });
    }
    apply(&mut doc, &ops).unwrap();
    doc
}

/// Every slot's id, in order.
pub fn slot_ids(doc: &Doc) -> Vec<SlotId> {
    doc.sequence.slots().map(|s| s.id).collect()
}

/// A move of one to five slots, picked at random, to a random place in a random section.
pub fn random_move(rng: &mut SmallRng, doc: &Doc) -> Op {
    let all = slot_ids(doc);
    let count = rng.random_range(1..=5.min(all.len()));
    let mut ids = Vec::new();
    while ids.len() < count {
        let id = all[rng.random_range(0..all.len())];
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    let section = &doc.sequence.sections[rng.random_range(0..doc.sequence.sections.len())];
    let rest: Vec<SlotId> = section.slots.iter().map(|s| s.id).filter(|id| !ids.contains(id)).collect();
    let after =
        if rest.is_empty() || rng.random_bool(0.1) { None } else { Some(rest[rng.random_range(0..rest.len())]) };
    Op::MoveSlots { ids, section: section.id, after }
}

/// How many kinds of op [`random_ops`] makes: every variant of [`Op`] but `Unknown`.
pub const KINDS: usize = 18;

/// A random change that applies to `doc`, as the ops of one batch: any op there is, the
/// kind picked at random among those that can apply (a new photo comes with its pool op).
pub fn random_ops(rng: &mut SmallRng, doc: &Doc) -> Vec<Op> {
    loop {
        let kind = if rng.random_bool(0.3) { 9 } else { rng.random_range(0..KINDS) };
        if let Some(ops) = candidate(rng, doc, kind)
            && apply(&mut doc.clone(), &ops).is_ok()
        {
            return ops;
        }
    }
}

/// A batch of the kind `kind` (a variant of [`Op`], in its order) for `doc`; none when
/// the document has nothing it could act on.
fn candidate(rng: &mut SmallRng, doc: &Doc, kind: usize) -> Option<Vec<Op>> {
    let photos: Vec<(SlotId, Vec<String>)> = doc
        .sequence
        .slots()
        .filter_map(|s| match &s.kind {
            SlotKind::Photo { stack, .. } => Some((s.id, stack.clone())),
            _ => None,
        })
        .collect();
    let slots: Vec<SlotId> = slot_ids(doc);
    let pooled: Vec<String> = doc.pool.iter().map(|e| e.photo.key.clone()).collect();
    let unused: Vec<String> = pooled.iter().filter(|k| !doc.sequence.uses(k)).cloned().collect();
    let sections = &doc.sequence.sections;
    let pick = |rng: &mut SmallRng, n: usize| (n > 0).then(|| rng.random_range(0..n));
    let section = pick(rng, sections.len()).map(|i| &sections[i]);
    let new_key = |rng: &mut SmallRng| format!("new{}", rng.random_range(0..1_000_000_000u32));
    let text = |rng: &mut SmallRng| format!("text {}", rng.random_range(0..100));
    Some(match kind {
        0 => {
            let photos =
                (0..rng.random_range(1..=3)).map(|_| new_key(rng)).map(|key| PhotoRef { name: key.clone(), key });
            vec![Op::AddPhotos { photos: photos.collect() }]
        }
        1 => vec![Op::RemovePhotos { keys: vec![unused[pick(rng, unused.len())?].clone()] }],
        2 => vec![Op::NotePhoto { key: pooled[pick(rng, pooled.len())?].clone(), note: text(rng) }],
        3 => {
            let after = section.filter(|_| rng.random_bool(0.8)).map(|s| s.id);
            vec![Op::AddSection { id: SectionId::new(), title: text(rng), after }]
        }
        4 => vec![Op::RenameSection { id: section?.id, title: text(rng) }],
        5 => vec![Op::NoteSection { id: section?.id, note: text(rng) }],
        6 => {
            let id = section?.id;
            let after = pick(rng, sections.len()).map(|i| sections[i].id).filter(|a| *a != id);
            vec![Op::MoveSection { id, after }]
        }
        7 if sections.len() > 1 => vec![Op::RemoveSection { id: section?.id }],
        8 => {
            let section = section?;
            let after = pick(rng, section.slots.len()).map(|i| section.slots[i].id);
            let mut ops = Vec::new();
            let mut new = Vec::new();
            for _ in 0..rng.random_range(1..=3) {
                let kind = match rng.random_range(0..4) {
                    0 => SlotKind::Text { text: text(rng) },
                    1 => {
                        let kind = [PlaceholderKind::Wanted, PlaceholderKind::BlankPage, PlaceholderKind::Pause];
                        SlotKind::Placeholder { kind: kind[rng.random_range(0..3)], label: text(rng) }
                    }
                    _ => {
                        let key = new_key(rng);
                        ops.push(Op::AddPhotos { photos: vec![PhotoRef { name: key.clone(), key: key.clone() }] });
                        SlotKind::photo(key)
                    }
                };
                new.push(Slot { id: SlotId::new(), kind, note: String::new() });
            }
            ops.push(Op::InsertSlots { section: section.id, after, slots: new });
            ops
        }
        9 if !slots.is_empty() => vec![random_move(rng, doc)],
        10 => vec![Op::RemoveSlots { ids: vec![slots[pick(rng, slots.len())?]] }],
        11 => vec![Op::NoteSlot { id: slots[pick(rng, slots.len())?], note: text(rng) }],
        12 => {
            let id = slots[pick(rng, slots.len())?];
            let kind = match unused.get(pick(rng, unused.len() + 1)?) {
                Some(key) => SlotKind::photo(key.clone()),
                None => SlotKind::Text { text: text(rng) },
            };
            vec![Op::SetKind { id, kind }]
        }
        13 => {
            let into = photos[pick(rng, photos.len())?].0;
            let from: Vec<SlotId> =
                photos.iter().map(|p| p.0).filter(|id| *id != into && rng.random_bool(0.3)).take(3).collect();
            (!from.is_empty()).then_some(vec![Op::Stack { into, from }])?
        }
        14 => {
            let stacked: Vec<&(SlotId, Vec<String>)> = photos.iter().filter(|p| p.1.len() > 1).collect();
            let (id, stack) = stacked[pick(rng, stacked.len())?];
            vec![Op::Unstack { id: *id, new: (1..stack.len()).map(|_| SlotId::new()).collect() }]
        }
        15 => {
            let (id, stack) = &photos[pick(rng, photos.len())?];
            let free: Vec<&String> = pooled.iter().filter(|k| !stack.contains(k)).collect();
            vec![Op::AddAlternate { id: *id, key: free[pick(rng, free.len())?].clone() }]
        }
        16 => {
            let stacked: Vec<&(SlotId, Vec<String>)> = photos.iter().filter(|p| p.1.len() > 1).collect();
            let (id, stack) = stacked[pick(rng, stacked.len())?];
            vec![Op::RemoveAlternate { id: *id, key: stack[rng.random_range(0..stack.len())].clone() }]
        }
        17 => {
            let (id, stack) = &photos[pick(rng, photos.len())?];
            vec![Op::Choose { id: *id, key: stack[rng.random_range(0..stack.len())].clone() }]
        }
        _ => return None,
    })
}

/// Panics unless `doc` holds together: ids are not repeated, every photo of a slot is
/// pooled once, and every stack is whole (not empty, no photo twice, its choice in it).
pub fn check(doc: &Doc) {
    let mut keys = std::collections::HashSet::new();
    assert!(doc.pool.iter().all(|e| keys.insert(e.photo.key.as_str())), "a photo pooled twice");
    let mut sections = std::collections::HashSet::new();
    assert!(doc.sequence.sections.iter().all(|s| sections.insert(s.id)), "a section id twice");
    let mut ids = std::collections::HashSet::new();
    for slot in doc.sequence.slots() {
        assert!(ids.insert(slot.id), "a slot id twice");
        if let SlotKind::Photo { stack, chosen } = &slot.kind {
            let unique: std::collections::HashSet<&String> = stack.iter().collect();
            assert!(!stack.is_empty() && unique.len() == stack.len() && stack.contains(chosen), "{stack:?} {chosen}");
            assert!(stack.iter().all(|k| keys.contains(k.as_str())), "a slot's photo not pooled");
        }
    }
}
