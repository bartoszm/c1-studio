//! An edition's own changes to its story (its version's sequence), on top of it: the order
//! it lays the story's slots out in ([`effective`]), what differs from the story
//! ([`changes`]), and those changes made in the story instead ([`apply_to_story`]).
//!
//! An edition never copies the story. It keeps only what it does differently, each change
//! anchored to slot ids as pinned spreads are (`flow`), so it holds whatever the story
//! does: a move or a page whose anchor the story no longer has is passed over, and comes
//! back if the slot does (an undo). Slots taken out of the story take the pages anchored to
//! them along to a neighbour ([`reanchor`]).
//!
//! A version written before editions had pages and breaks of their own kept them in its
//! sequence, as blank page and pause slots: [`layout_moved`] makes them each book's own.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::book::Pairs;
use crate::edition::{
    Edition, EditionOp, Insert, InsertId, InsertKind, LocalMove, PageLayout, Place, Spread, Template,
};
use crate::{Doc, Error, Op, PlaceholderKind, SectionId, SlotId, SlotKind};

/// A slot as an edition orders it, with the index (in the story) of the section it is in
/// there.
pub type Placed = (SlotId, usize);

/// Every slot of the story, in its order, with its section's index.
pub fn story_order(doc: &Doc) -> Vec<Placed> {
    doc.sequence
        .sections
        .iter()
        .enumerate()
        .flat_map(|(s, section)| section.slots.iter().map(move |x| (x.id, s)))
        .collect()
}

/// The edition's order of the story's slots: the story's, with the edition's moves made
/// in turn. A slot moved goes into the section of its anchor. Slots left out keep their
/// places (pages anchored to them stay where they are). A book that took the story's blank
/// pages and pauses over has none of them (one an undo brought back to the story).
pub fn effective(edition: &Edition, doc: &Doc) -> Vec<Placed> {
    let mut order = order_with(story_order(doc), edition.moves.iter());
    if edition.as_book().is_some_and(|b| b.layout_taken) {
        let legacy: HashSet<SlotId> = legacy_layout(doc).into_iter().collect();
        if !legacy.is_empty() {
            order.retain(|p| !legacy.contains(&p.0));
        }
    }
    order
}

fn order_with<'a>(mut order: Vec<Placed>, moves: impl Iterator<Item = &'a LocalMove>) -> Vec<Placed> {
    for m in moves {
        move_in(&mut order, m);
    }
    order
}

/// Makes the move `m` in `order`, when it has both its slots.
fn move_in(order: &mut Vec<Placed>, m: &LocalMove) {
    if m.slot == m.anchor || !order.iter().any(|p| p.0 == m.anchor) {
        return;
    }
    let Some(from) = order.iter().position(|p| p.0 == m.slot) else { return };
    let (slot, _) = order.remove(from);
    let at = order.iter().position(|p| p.0 == m.anchor).expect("the anchor is there, checked above");
    let section = order[at].1;
    order.insert(if m.place == Place::After { at + 1 } else { at }, (slot, section));
}

/// The moves of `edition` that change its order: one the story caught up with, or that
/// another undoes, does not.
fn moves_that_count(edition: &Edition, story: &[Placed]) -> Vec<LocalMove> {
    let has: HashSet<SlotId> = story.iter().map(|p| p.0).collect();
    let mut moves: Vec<LocalMove> = edition
        .moves
        .iter()
        .filter(|m| m.slot != m.anchor && has.contains(&m.slot) && has.contains(&m.anchor))
        .copied()
        .collect();
    let base = order_with(story.to_vec(), moves.iter());
    // From the last, as the prototype prunes: one whose order is the same without it goes.
    for i in (0..moves.len()).rev() {
        let without = moves.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, m)| m);
        if order_with(story.to_vec(), without) == base {
            moves.remove(i);
        }
    }
    moves
}

/// The moves of `edition` that no longer change its order, though the story has both their
/// slots (for the window's actions to drop along). One whose slot the story lost is kept:
/// an undo there brings it back.
pub fn idle_moves(edition: &Edition, doc: &Doc) -> Vec<SlotId> {
    let story = story_order(doc);
    let has: HashSet<SlotId> = story.iter().map(|p| p.0).collect();
    let counting: HashSet<SlotId> = moves_that_count(edition, &story).iter().map(|m| m.slot).collect();
    edition
        .moves
        .iter()
        .filter(|m| has.contains(&m.slot) && has.contains(&m.anchor) && !counting.contains(&m.slot))
        .map(|m| m.slot)
        .collect()
}

/// A way an edition differs from its story.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Change {
    /// The edition puts `slot` right before or after `anchor`.
    Moved { slot: SlotId, anchor: SlotId, place: Place },
    /// The edition leaves `slot` out.
    LeftOut { slot: SlotId },
    /// A page or break of the book's own.
    Insert { insert: InsertId, kind: InsertKind, anchor: SlotId, place: Place },
    /// A chapter's title page taken out of the book.
    ChapterPage { section: SectionId },
    /// A layout of its own of a page that holds no photo (by the number it is kept by), in place of the book's
    /// default.
    PageLayout { page: u32, template: Template },
    /// The layout of its own of the photo page `slot` leads, in place of the book's default.
    SlotLayout { slot: SlotId, template: Template },
}

impl Change {
    /// Whether it can be made in the story: an order, or a slot left out (taken out of
    /// the story). Pages, breaks and chapter pages are a book's alone.
    pub fn applies(&self) -> bool {
        matches!(self, Change::Moved { .. } | Change::LeftOut { .. })
    }
}

/// How `edition` differs from the story of `doc`: its moves that count, its slots left out
/// (in its order), its pages and breaks whose anchors the story has (in its order), the
/// chapters whose title pages it took out, and its pages' own layouts (by page, or by the photo that leads it).
pub fn changes(edition: &Edition, doc: &Doc, pairs: Pairs) -> Vec<Change> {
    let story = story_order(doc);
    let mut out: Vec<Change> = moves_that_count(edition, &story)
        .into_iter()
        .map(|m| Change::Moved { slot: m.slot, anchor: m.anchor, place: m.place })
        .collect();
    let order = effective(edition, doc);
    out.extend(
        order
            .iter()
            .filter(|(slot, _)| edition.left_out.contains(slot))
            .map(|(slot, _)| Change::LeftOut { slot: *slot }),
    );
    let at: std::collections::HashMap<SlotId, usize> = order.iter().enumerate().map(|(i, p)| (p.0, i)).collect();
    let mut inserts: Vec<&Insert> = edition.inserts().iter().filter(|i| at.contains_key(&i.anchor)).collect();
    inserts.sort_by_key(|i| at[&i.anchor]);
    out.extend(inserts.into_iter().map(|i| Change::Insert {
        insert: i.id,
        kind: i.kind,
        anchor: i.anchor,
        place: i.place,
    }));
    if let Some(book) = edition.as_book() {
        out.extend(
            doc.sequence
                .sections
                .iter()
                .filter(|s| book.untitled.contains(&s.id))
                .map(|s| Change::ChapterPage { section: s.id }),
        );
        out.extend(book.pages.iter().map(|(page, l)| Change::PageLayout { page: *page, template: l.template }));
        // Those of slots that lead a page now, in the book's order: one of a slot out of the
        // story or covered by another page's layout is kept, but is on no page to see.
        let leads = if book.slots.is_empty() { HashSet::new() } else { crate::book::leads(edition, doc, pairs) };
        let mut own: Vec<(&SlotId, &PageLayout)> =
            book.slots.iter().filter(|(slot, _)| at.contains_key(slot) && leads.contains(slot)).collect();
        own.sort_by_key(|(slot, _)| at[slot]);
        out.extend(own.into_iter().map(|(slot, l)| Change::SlotLayout { slot: *slot, template: l.template }));
    }
    out
}

/// The ops that make `change` of `edition` in the story of `doc` instead, and those that
/// drop it from the edition: an order becomes the story's (`Op::MoveSlots`), a slot left
/// out leaves the story (`Op::RemoveSlots`). The edition's order stays as it was (but for a
/// slot gone from the story): its other moves are made again against the new story when
/// they would give another order, and a change they cannot keep the order of is refused.
pub fn apply_to_story(edition: &Edition, doc: &Doc, change: &Change) -> Result<(Vec<Op>, Vec<EditionOp>), Error> {
    let (story, mut own) = story_ops(edition, doc, change)?;
    let (slot, gone) = match change {
        Change::Moved { slot, .. } => (*slot, false),
        Change::LeftOut { slot } => (*slot, true),
        _ => unreachable!("story_ops refuses the others"),
    };
    let mut after = doc.clone();
    crate::apply(&mut after, &story)?;
    let target: Vec<Placed> = effective(edition, doc).into_iter().filter(|p| !gone || p.0 != slot).collect();
    let mut rest = edition.clone();
    crate::edition::apply(&mut rest, &own)?;
    const DEPENDS: Error = Error::Invalid("the book's other moves depend on this one: apply those to the story first");
    let keep = keep_order(&rest, &after, &target).ok_or(DEPENDS)?;
    // The book's order kept only by making the same move again: the story cannot take it alone.
    crate::edition::apply(&mut rest, &keep)?;
    // (Only orders and slots left out are asked for here: the pages' layouts need no pairs.)
    if changes(&rest, &after, Pairs::default()).contains(change) {
        return Err(DEPENDS);
    }
    own.extend(keep);
    Ok((story, own))
}

/// The ops that make the moves of `edition` give the order `target` on the story of `doc`:
/// none when they do already, else its moves made again (each slot after the one before it
/// in its section, or before the next one there), or none at all when that cannot give it.
fn keep_order(edition: &Edition, doc: &Doc, target: &[Placed]) -> Option<Vec<EditionOp>> {
    let story = story_order(doc);
    if effective(edition, doc) == target {
        return Some(Vec::new());
    }
    let mut now: Vec<Placed> = story.iter().copied().filter(|p| target.iter().any(|t| t.0 == p.0)).collect();
    let mut made = Vec::new();
    for i in 0..target.len() {
        if now.get(i) == Some(&target[i]) {
            continue;
        }
        let (slot, section) = target[i];
        let m = if i > 0 && target[i - 1].1 == section {
            LocalMove { slot, anchor: target[i - 1].0, place: Place::After }
        } else {
            let next = target[i + 1..].iter().find(|p| p.1 == section)?;
            LocalMove { slot, anchor: next.0, place: Place::Before }
        };
        move_in(&mut now, &m);
        made.push(m);
    }
    let has: HashSet<SlotId> = story.iter().map(|p| p.0).collect();
    let mut ops: Vec<EditionOp> = edition
        .moves
        .iter()
        .filter(|m| has.contains(&m.slot))
        .map(|m| EditionOp::FollowOrder { slot: m.slot })
        .collect();
    ops.extend(made.iter().map(|m| EditionOp::MoveLocal { slot: m.slot, anchor: m.anchor, place: m.place }));
    let mut check = edition.clone();
    crate::edition::apply(&mut check, &ops).ok()?;
    (effective(&check, doc) == target).then_some(ops)
}

/// [`apply_to_story`]'s change alone: the story's ops, and those that drop it from the
/// edition.
fn story_ops(edition: &Edition, doc: &Doc, change: &Change) -> Result<(Vec<Op>, Vec<EditionOp>), Error> {
    match change {
        Change::Moved { slot, .. } => {
            let m = edition
                .moves
                .iter()
                .find(|m| m.slot == *slot)
                .ok_or(Error::Invalid("this edition does not put that slot elsewhere"))?;
            doc.sequence.find(m.slot).ok_or(Error::NoSlot(m.slot))?;
            let (s, i) = doc.sequence.find(m.anchor).ok_or(Error::NoSlot(m.anchor))?;
            let section = &doc.sequence.sections[s];
            let after = match m.place {
                Place::After => Some(m.anchor),
                Place::Before => section.slots[..i].iter().rev().map(|x| x.id).find(|id| id != slot),
            };
            let op = Op::MoveSlots { ids: vec![*slot], section: section.id, after };
            Ok((vec![op], vec![EditionOp::FollowOrder { slot: *slot }]))
        }
        Change::LeftOut { slot } => {
            if !edition.left_out.contains(slot) {
                return Err(Error::Invalid("this edition does not leave that slot out"));
            }
            doc.sequence.find(*slot).ok_or(Error::NoSlot(*slot))?;
            Ok((vec![Op::RemoveSlots { ids: vec![*slot] }], vec![EditionOp::BringBack { slots: vec![*slot] }]))
        }
        Change::Insert { .. } | Change::ChapterPage { .. } | Change::PageLayout { .. } | Change::SlotLayout { .. } => {
            Err(Error::Invalid(
                "a page, a break, a chapter page or a page's layout is the book's alone: it cannot go to the story",
            ))
        }
    }
}

/// The nearest slot to `slot` in `order` that `keeps` says stays, to anchor what was
/// anchored to `slot` (on its `place` side) to, keeping its place: in its section first,
/// on the same side first.
fn nearest(order: &[Placed], slot: SlotId, place: Place, keeps: impl Fn(SlotId) -> bool) -> Option<(SlotId, Place)> {
    let at = order.iter().position(|p| p.0 == slot)?;
    let section = order[at].1;
    let prev = |same: bool| {
        order[..at].iter().rev().find(|p| (!same || p.1 == section) && keeps(p.0)).map(|p| (p.0, Place::After))
    };
    let next = |same: bool| {
        order[at + 1..].iter().find(|p| (!same || p.1 == section) && keeps(p.0)).map(|p| (p.0, Place::Before))
    };
    match place {
        Place::After => prev(true).or_else(|| next(true)).or_else(|| prev(false)).or_else(|| next(false)),
        Place::Before => next(true).or_else(|| prev(true)).or_else(|| next(false)).or_else(|| prev(false)),
    }
}

/// Where an insert anchored `place` `anchor` goes among the inserts of `edition`, not
/// counting those of `skip`: after those anchored there already, or before them when
/// before the slot (so it stays nearest where it was).
fn slot_in(edition: &Edition, anchor: SlotId, place: Place, skip: &HashSet<InsertId>) -> Option<InsertId> {
    match place {
        Place::After => None,
        Place::Before => edition
            .inserts()
            .iter()
            .find(|i| i.anchor == anchor && i.place == Place::Before && !skip.contains(&i.id))
            .map(|i| i.id),
    }
}

/// The ops that anchor the pages and breaks of `edition` whose slots the story lost (from
/// `before` to `after`) to their nearest neighbour that stayed, in the order the edition
/// laid them out, so they keep their places.
pub fn reanchor(edition: &Edition, before: &Doc, after: &Doc) -> Vec<EditionOp> {
    let now: HashSet<SlotId> = after.sequence.slots().map(|s| s.id).collect();
    let lost: Vec<&Insert> = edition.inserts().iter().filter(|i| !now.contains(&i.anchor)).collect();
    if lost.is_empty() {
        return Vec::new();
    }
    let old = effective(edition, before);
    let moving: HashSet<InsertId> = lost.iter().map(|i| i.id).collect();
    let mut ops = Vec::new();
    for insert in lost {
        let Some((anchor, place)) = nearest(&old, insert.anchor, insert.place, |s| now.contains(&s)) else { continue };
        let before = slot_in(edition, anchor, place, &moving);
        ops.push(EditionOp::Reanchor { insert: insert.id, anchor, place, before });
    }
    ops
}

/// The ops that put `slots` right before or after `anchor` in `edition`, one after the
/// other, and drop the moves that no longer change its order.
pub fn move_local(
    edition: &Edition,
    doc: &Doc,
    slots: &[SlotId],
    anchor: SlotId,
    place: Place,
) -> Result<Vec<EditionOp>, Error> {
    if slots.is_empty() {
        return Err(Error::Invalid("nothing to move"));
    }
    if slots.contains(&anchor) {
        return Err(Error::Invalid("a slot cannot be put next to itself"));
    }
    let mut seen = HashSet::new();
    for slot in slots.iter().chain([&anchor]) {
        doc.sequence.find(*slot).ok_or(Error::NoSlot(*slot))?;
        if !seen.insert(*slot) {
            return Err(Error::Taken(slot.to_string()));
        }
    }
    let mut ops: Vec<EditionOp> = slots
        .iter()
        .enumerate()
        .map(|(i, slot)| {
            let (anchor, place) = if i == 0 { (anchor, place) } else { (slots[i - 1], Place::After) };
            EditionOp::MoveLocal { slot: *slot, anchor, place }
        })
        .collect();
    let mut next = edition.clone();
    crate::edition::apply(&mut next, &ops)?;
    ops.extend(idle_moves(&next, doc).into_iter().map(|slot| EditionOp::FollowOrder { slot }));
    Ok(ops)
}

/// The op that leaves `slots` out of `edition` (those not out of it yet); with none,
/// `already` is the error.
pub(crate) fn leave_out(
    edition: &Edition,
    doc: &Doc,
    slots: &[SlotId],
    already: &'static str,
) -> Result<Vec<EditionOp>, Error> {
    let mut out = Vec::new();
    for slot in slots {
        doc.sequence.find(*slot).ok_or(Error::NoSlot(*slot))?;
        if !edition.left_out.contains(slot) && !out.contains(slot) {
            out.push(*slot);
        }
    }
    if out.is_empty() {
        return Err(Error::Invalid(already));
    }
    Ok(vec![EditionOp::LeaveOut { slots: out }])
}

/// The op that brings back those of `slots` that `edition` leaves out; with none, `not_out`
/// is the error.
pub(crate) fn bring_back(edition: &Edition, slots: &[SlotId], not_out: &'static str) -> Result<Vec<EditionOp>, Error> {
    let back: Vec<SlotId> = slots.iter().copied().filter(|s| edition.left_out.contains(s)).collect();
    if back.is_empty() {
        return Err(Error::Invalid(not_out));
    }
    Ok(vec![EditionOp::BringBack { slots: back }])
}

/// The op that puts `slot` back where the story has it; `not_moved` is the error when the
/// edition does not move it.
pub(crate) fn follow_order(edition: &Edition, slot: SlotId, not_moved: &'static str) -> Result<Vec<EditionOp>, Error> {
    if !edition.moves.iter().any(|m| m.slot == slot) {
        return Err(Error::Invalid(not_moved));
    }
    Ok(vec![EditionOp::FollowOrder { slot }])
}

/// Whether `kind` is a blank page or a pause: what a book lays out now, not the story.
fn legacy(kind: &SlotKind) -> bool {
    matches!(kind, SlotKind::Placeholder { kind: PlaceholderKind::BlankPage | PlaceholderKind::Pause, .. })
}

/// The story's blank pages and pauses (slots written before editions had pages of their
/// own), in its order.
pub fn legacy_layout(doc: &Doc) -> Vec<SlotId> {
    doc.sequence.slots().filter(|s| legacy(&s.kind)).map(|s| s.id).collect()
}

/// The ops that give `edition` the blank pages and pauses of the story of `doc` as pages
/// and breaks of its own, where they were: a blank page as a blank page (its label as its
/// words, kept), a pause as a break and a blank spread (two blank pages). Each is anchored
/// to its nearest slot that stays in the story. A pinned spread that held one holds its
/// pages instead, and one laid out after one follows the slot before it. The book then lays
/// out no blank page or pause of the story ([`EditionOp::TakeLayout`]). None when one has
/// no slot to anchor to (a story of nothing else): the story keeps them.
pub fn layout_moved(edition: &Edition, doc: &Doc) -> Option<Vec<EditionOp>> {
    let Some(book) = edition.as_book() else { return Some(Vec::new()) };
    let order = story_order(doc);
    let content: HashSet<SlotId> = doc.sequence.slots().filter(|s| !legacy(&s.kind)).map(|s| s.id).collect();
    let mut ops = vec![EditionOp::TakeLayout];
    let mut made: HashSet<InsertId> = HashSet::new();
    let mut became: Vec<(SlotId, Vec<InsertId>)> = Vec::new();
    for slot in doc.sequence.slots().filter(|s| legacy(&s.kind)) {
        let (anchor, place) = nearest(&order, slot.id, Place::After, |s| content.contains(&s))?;
        let kinds: &[InsertKind] = match slot.kind {
            SlotKind::Placeholder { kind: PlaceholderKind::Pause, .. } => {
                &[InsertKind::Break, InsertKind::Blank, InsertKind::Blank]
            }
            _ => &[InsertKind::Blank],
        };
        let label = match &slot.kind {
            SlotKind::Placeholder { label, .. } => label.clone(),
            _ => String::new(),
        };
        let mut ids = Vec::new();
        for kind in kinds {
            let insert = Insert {
                id: InsertId::new(),
                kind: *kind,
                anchor,
                place,
                text: if *kind == InsertKind::Blank { label.clone() } else { String::new() },
            };
            let before = slot_in(edition, anchor, place, &made);
            made.insert(insert.id);
            ids.push(insert.id);
            ops.push(EditionOp::Insert { insert, before });
        }
        became.push((slot.id, ids));
    }
    // The content slot at or before a legacy one in the story: what a spread laid out
    // after it follows now (none: the start).
    let before = |slot: SlotId| -> Option<SlotId> {
        let at = order.iter().position(|p| p.0 == slot)?;
        order[..at].iter().rev().find(|p| content.contains(&p.0)).map(|p| p.0)
    };
    for spread in &book.spreads {
        let mine: Vec<&(SlotId, Vec<InsertId>)> =
            became.iter().filter(|(slot, _)| spread.slots.contains(slot)).collect();
        let after_legacy = spread.after.filter(|a| became.iter().any(|(slot, _)| slot == a));
        if mine.is_empty() && after_legacy.is_none() {
            continue;
        }
        let gone: HashSet<SlotId> = mine.iter().map(|(slot, _)| *slot).collect();
        let mut inserts = spread.inserts.clone();
        inserts.extend(mine.iter().flat_map(|(_, ids)| ids.iter().copied()));
        let slots = spread.slots.iter().copied().filter(|s| !gone.contains(s)).collect();
        let after = match after_legacy {
            Some(a) => before(a),
            None => spread.after,
        };
        ops.push(EditionOp::SetSpread { spread: Spread { slots, inserts, after, ..spread.clone() } });
    }
    Some(ops)
}

#[cfg(test)]
#[path = "overlay_tests.rs"]
mod tests;
