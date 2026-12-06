//! Made-up documents and random ops, for the tests of ops and history.

use rand::RngExt;
use rand::rngs::SmallRng;

use crate::{Doc, Op, PhotoRef, SectionId, Slot, SlotId, SlotKind, apply};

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

/// A random change that applies to `doc`, as the ops of one batch: moves mostly, and
/// notes, choices, stacks and unstacks, new photos, removals, new sections.
pub fn random_ops(rng: &mut SmallRng, doc: &Doc) -> Vec<Op> {
    let photos: Vec<(SlotId, Vec<String>)> = doc
        .sequence
        .slots()
        .filter_map(|s| match &s.kind {
            SlotKind::Photo { stack, .. } => Some((s.id, stack.clone())),
            _ => None,
        })
        .collect();
    let section = &doc.sequence.sections[rng.random_range(0..doc.sequence.sections.len())];
    let any = |rng: &mut SmallRng| photos[rng.random_range(0..photos.len())].clone();
    match rng.random_range(0..10) {
        0..=3 if photos.len() > 1 => vec![random_move(rng, doc)],
        4 if !photos.is_empty() => {
            vec![Op::NoteSlot { id: any(rng).0, note: format!("note {}", rng.random_range(0..100)) }]
        }
        5 if photos.len() > 2 => {
            let ((into, _), (from, _)) = (any(rng), any(rng));
            if into == from { vec![] } else { vec![Op::Stack { into, from: vec![from] }] }
        }
        6 if !photos.is_empty() => {
            let (id, stack) = any(rng);
            match stack.len() {
                1 => vec![Op::Choose { id, key: stack[0].clone() }],
                n => vec![
                    Op::Choose { id, key: stack[rng.random_range(0..n)].clone() },
                    Op::Unstack { id, new: (1..n).map(|_| SlotId::new()).collect() },
                ],
            }
        }
        7 => {
            let key = format!("new{}", rng.random_range(0..1_000_000_000u32));
            let slot = Slot { id: SlotId::new(), kind: SlotKind::photo(key.clone()), note: String::new() };
            let after = section.slots.last().map(|s| s.id);
            vec![
                Op::AddPhotos { photos: vec![PhotoRef { name: key.clone(), key }] },
                Op::InsertSlots { section: section.id, after, slots: vec![slot] },
            ]
        }
        8 if photos.len() > 1 => vec![Op::RemoveSlots { ids: vec![any(rng).0] }],
        _ => vec![Op::AddSection { id: SectionId::new(), title: "added".into(), after: Some(section.id) }],
    }
}
