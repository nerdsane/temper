//! Where the search keeps what it has seen: the full canonical bytes of every state, end to end, and a
//! table that finds them. Two states count as one only if all of their bytes match, so a hash collision
//! costs a comparison and never hides a state. States go in in the order the search found them, so this
//! is its queue as well: a level is a range of indexes here.

use alloc::vec::Vec;
use core::mem::size_of;

use super::report::Defect;

/// Where one state's bytes end, and how the search first reached it.
#[derive(Clone, Copy, Debug)]
struct Entry {
    end: usize,
    /// The state it was found from. A start state names itself.
    parent: u32,
    /// Which offered move led here, or for a start state, which start state it is.
    ordinal: u32,
}

/// One place in the table: part of the state's hash, to rule out most states without reading them, and
/// its index plus one. Zero means empty.
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    tag: u32,
    index_plus_one: u32,
}

/// The full canonical states of one search.
#[derive(Clone, Debug, Default)]
pub struct StateStore {
    bytes: Vec<u8>,
    entries: Vec<Entry>,
    table: Vec<Slot>,
}

/// What putting a state in did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Inserted {
    New(u32),
    Seen(u32),
    /// There is no index left for it, which no budget should let happen.
    Full,
}

/// Where an index sits in a list. One a `usize` can't hold misses whatever it is used on.
pub(super) fn place_of(index: u32) -> usize {
    usize::try_from(index).unwrap_or(usize::MAX)
}

/// `count` copies of a value, or the store's defect when memory can't hold them.
pub(super) fn filled<T: Clone>(value: T, count: usize) -> Result<Vec<T>, Defect> {
    let mut made = Vec::new();
    made.try_reserve_exact(count).map_err(|_| Defect::StoreFull)?;
    made.resize(count, value);
    Ok(made)
}

/// A word at a time, as a program reads memory: a state is compared in full, so this need not be strong.
fn hash_of(bytes: &[u8]) -> u32 {
    let mut hash = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let mut mix = |word: u64| {
        hash = (hash.rotate_left(5) ^ word).wrapping_mul(0x517c_c1b7_2722_0a95);
    };
    let (words, rest) = bytes.as_chunks::<{ size_of::<u64>() }>();
    for word in words {
        mix(u64::from_le_bytes(*word));
    }
    let mut last = [0; size_of::<u64>()];
    for (place, byte) in last.iter_mut().zip(rest) {
        *place = *byte;
    }
    mix(u64::from_le_bytes(last));
    u32::try_from(hash >> 32).unwrap_or(u32::MAX)
}

impl StateStore {
    /// How many states it holds.
    pub fn len(&self) -> u32 {
        u32::try_from(self.entries.len()).unwrap_or(u32::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The bytes of one state.
    pub fn state(&self, index: u32) -> Option<&[u8]> {
        let index = place_of(index);
        let start = match index.checked_sub(1) {
            Some(before) => self.entries.get(before)?.end,
            None => 0,
        };
        let end = self.entries.get(index)?.end;
        self.bytes.get(start..end)
    }

    /// The state this one was first found from, and which offered move led here. A start state names
    /// itself, with which start state it is.
    pub fn came_from(&self, index: u32) -> Option<(u32, u32)> {
        let entry = self.entries.get(place_of(index))?;
        Some((entry.parent, entry.ordinal))
    }

    /// What this store holds, in bytes: the states, where each ends, and the table. The budget counts this,
    /// and `Walk::stored_bytes` adds what else a search keeps.
    pub fn stored_bytes(&self) -> u64 {
        let entries = self.entries.len().saturating_mul(size_of::<Entry>());
        let table = self.table.len().saturating_mul(size_of::<Slot>());
        let bytes = self.bytes.len().saturating_add(entries).saturating_add(table);
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    /// The state with these exact bytes, if it is here. A table of 1 or 2 slots can be full, with no empty
    /// slot to end on, so this reads each slot once at most.
    fn find(&self, tag: u32, bytes: &[u8]) -> Option<u32> {
        let mask = self.table.len().saturating_sub(1);
        let mut place = place_of(tag) & mask;
        for _ in 0..self.table.len() {
            let slot = self.table.get(place)?;
            if slot.index_plus_one == 0 {
                return None;
            }
            let found = slot.index_plus_one.saturating_sub(1);
            if slot.tag == tag && self.state(found) == Some(bytes) {
                return Some(found);
            }
            place = place.wrapping_add(1) & mask;
        }
        None
    }

    /// Puts in a state unless a state with these exact bytes is here already. It looks first, so seeing a
    /// state again spends nothing here: what `stored_bytes` says depends only on what is stored.
    pub fn insert(&mut self, bytes: &[u8], parent: Option<u32>, ordinal: u32) -> Inserted {
        let tag = hash_of(bytes);
        if let Some(found) = self.find(tag, bytes) {
            return Inserted::Seen(found);
        }
        let index = self.len();
        let Some(index_plus_one) = index.checked_add(1) else {
            return Inserted::Full;
        };
        if (self.entries.len().saturating_add(1)).saturating_mul(4) > self.table.len().saturating_mul(3) {
            let Ok(()) = self.grow() else {
                return Inserted::Full;
            };
        }
        let mask = self.table.len().saturating_sub(1);
        let mut place = place_of(tag) & mask;
        loop {
            let Some(slot) = self.table.get_mut(place) else {
                return Inserted::Full;
            };
            if slot.index_plus_one == 0 {
                *slot = Slot { tag, index_plus_one };
                break;
            }
            place = place.wrapping_add(1) & mask;
        }
        self.bytes.extend_from_slice(bytes);
        self.entries.push(Entry {
            end: self.bytes.len(),
            parent: parent.unwrap_or(index),
            ordinal,
        });
        Inserted::New(index)
    }

    /// Doubles the table. A slot's tag says where it goes, so no state is read.
    fn grow(&mut self) -> Result<(), Defect> {
        let size = self.table.len().saturating_mul(2).max(1);
        let mask = size.saturating_sub(1);
        let mut table = filled(Slot::default(), size)?;
        for slot in self.table.iter().filter(|slot| slot.index_plus_one != 0) {
            let mut place = place_of(slot.tag) & mask;
            while let Some(taken) = table.get_mut(place) {
                if taken.index_plus_one == 0 {
                    *taken = *slot;
                    break;
                }
                place = place.wrapping_add(1) & mask;
            }
        }
        self.table = table;
        Ok(())
    }
}
