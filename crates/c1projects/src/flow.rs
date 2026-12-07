//! What books and walls share: laying out a sequence automatically, around the units
//! (spreads, walls) the user pinned.
//!
//! A pinned unit holds some slots and is kept as it is. [`interleave`] walks the sequence
//! and says, step by step, what to lay out: a slot no pinned unit holds (to lay out
//! automatically, as the layout's rules say), or a pinned unit, in the place of the first
//! of its slots the sequence still has. A unit none of whose slots is left goes where it
//! was pinned: after the slot laid out before it then. The slots of a pinned unit are
//! never laid out again elsewhere.
//!
//! A pinned unit is never rewritten: what the sequence did to it since is reported as
//! [`Why`] it wants looking at. Letting it go (reset) is the layout's: it is simply no
//! longer passed in.

use std::collections::HashMap;

use serde::Serialize;

use crate::SlotId;

/// A pinned unit, as [`interleave`] sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    /// The slots it holds.
    pub slots: Vec<SlotId>,
    /// Where it goes when none of its slots is in the sequence: after this slot (none: at
    /// the start).
    pub after: Option<SlotId>,
    /// Marked for review by the user's own change (a new format, say).
    pub review: bool,
}

/// Why a pinned unit wants looking at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// It was marked (the format changed since it was pinned).
    Marked,
    /// A slot it holds is no longer in the sequence.
    Missing,
    /// Its slots are no longer one after another in the sequence: one was moved away, or
    /// another put between them.
    Moved,
}

/// One step of a layout.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    /// The slot at this index of the order, held by no pinned unit: laid out by the rules.
    Free(usize),
    /// The pinned unit at this index, and why it wants looking at (none: it is as pinned).
    Pinned(usize, Vec<Why>),
}

/// The steps that lay out `order` (every slot of the sequence, in order) around the
/// pinned `units`. Every free slot comes once, in order; every unit comes once.
pub fn interleave(order: &[SlotId], units: &[Unit]) -> Vec<Step> {
    let at: HashMap<SlotId, usize> = order.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    let mut owner: HashMap<SlotId, usize> = HashMap::new();
    for (u, unit) in units.iter().enumerate() {
        for slot in &unit.slots {
            owner.entry(*slot).or_insert(u);
        }
    }
    // Where each unit goes: in place of its first slot, after its anchor, or at the start
    // or the end.
    enum Place {
        At(usize),
        After(usize),
        Start,
        End,
    }
    let mut whys: Vec<Vec<Why>> = Vec::with_capacity(units.len());
    let mut places = Vec::with_capacity(units.len());
    for (u, unit) in units.iter().enumerate() {
        let mut why = Vec::new();
        if unit.review {
            why.push(Why::Marked);
        }
        let mut live: Vec<usize> = unit.slots.iter().filter_map(|s| at.get(s).copied()).collect();
        // A slot listed by two units counts for the first only.
        let mine = |s: &SlotId| owner.get(s) == Some(&u);
        if unit.slots.iter().any(|s| !at.contains_key(s)) {
            why.push(Why::Missing);
        }
        live.sort_unstable();
        let place = match (live.first(), live.last()) {
            (Some(&first), Some(&last)) => {
                if (first..=last).any(|i| !mine(&order[i])) {
                    why.push(Why::Moved);
                }
                Place::At(first)
            }
            _ => match unit.after {
                None => Place::Start,
                Some(after) => match at.get(&after) {
                    Some(&i) => Place::After(i),
                    None => {
                        if !why.contains(&Why::Missing) {
                            why.push(Why::Missing);
                        }
                        Place::End
                    }
                },
            },
        };
        whys.push(why);
        places.push(place);
    }
    let mut at_start = Vec::new();
    let mut at_end = Vec::new();
    let mut first: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut after: HashMap<usize, Vec<usize>> = HashMap::new();
    for (u, place) in places.iter().enumerate() {
        match place {
            Place::At(i) => first.entry(*i).or_default().push(u),
            Place::After(i) => after.entry(*i).or_default().push(u),
            Place::Start => at_start.push(u),
            Place::End => at_end.push(u),
        }
    }
    let mut out = Vec::with_capacity(order.len() + units.len());
    let mut unit = |u: usize, out: &mut Vec<Step>| out.push(Step::Pinned(u, std::mem::take(&mut whys[u])));
    for u in at_start {
        unit(u, &mut out);
    }
    for (i, slot) in order.iter().enumerate() {
        if let Some(us) = first.get(&i) {
            for &u in us {
                unit(u, &mut out);
            }
        }
        if !owner.contains_key(slot) {
            out.push(Step::Free(i));
        }
        if let Some(us) = after.get(&i) {
            for &u in us {
                unit(u, &mut out);
            }
        }
    }
    for u in at_end {
        unit(u, &mut out);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: usize) -> Vec<SlotId> {
        (0..n).map(|_| SlotId::new()).collect()
    }

    fn unit(slots: &[SlotId]) -> Unit {
        Unit { slots: slots.to_vec(), ..Unit::default() }
    }

    #[test]
    fn free_slots_come_in_order_and_a_unit_in_place_of_its_first_slot() {
        let s = ids(6);
        let steps = interleave(&s, &[unit(&[s[3], s[2]])]);
        assert_eq!(
            steps,
            [Step::Free(0), Step::Free(1), Step::Pinned(0, vec![]), Step::Free(4), Step::Free(5)],
            "the unit's own order of its slots does not matter"
        );
    }

    #[test]
    fn a_unit_whose_slots_moved_apart_or_went_is_marked() {
        let s = ids(6);
        let steps = interleave(&s, &[unit(&[s[1], s[3]]), unit(&[s[5], SlotId::new()])]);
        assert_eq!(
            steps,
            [
                Step::Free(0),
                Step::Pinned(0, vec![Why::Moved]),
                Step::Free(2),
                Step::Free(4),
                Step::Pinned(1, vec![Why::Missing])
            ]
        );
        // Two units side by side, each whole: neither is marked.
        let steps = interleave(&s, &[unit(&[s[0], s[1]]), unit(&[s[2], s[3]])]);
        assert_eq!(steps[..2], [Step::Pinned(0, vec![]), Step::Pinned(1, vec![])]);
    }

    #[test]
    fn a_unit_with_no_slot_left_goes_after_its_anchor() {
        let s = ids(3);
        let gone = SlotId::new();
        let units = [
            Unit { slots: vec![], after: Some(s[0]), review: true },
            Unit { slots: vec![gone], after: None, review: false },
            Unit { slots: vec![], after: Some(SlotId::new()), review: false },
        ];
        let steps = interleave(&s, &units);
        assert_eq!(
            steps,
            [
                Step::Pinned(1, vec![Why::Missing]),
                Step::Free(0),
                Step::Pinned(0, vec![Why::Marked]),
                Step::Free(1),
                Step::Free(2),
                Step::Pinned(2, vec![Why::Missing]),
            ]
        );
    }

    #[test]
    fn every_free_slot_and_every_unit_comes_once() {
        let s = ids(40);
        let units: Vec<Unit> = (0..8).map(|u| unit(&[s[u * 5], s[(u * 7 + 3) % 40]])).collect();
        let steps = interleave(&s, &units);
        let free = steps.iter().filter(|st| matches!(st, Step::Free(_))).count();
        let pinned = steps.iter().filter(|st| matches!(st, Step::Pinned(..))).count();
        let held: std::collections::HashSet<SlotId> = units.iter().flat_map(|u| u.slots.clone()).collect();
        assert_eq!((free, pinned), (40 - held.len(), 8));
    }
}
