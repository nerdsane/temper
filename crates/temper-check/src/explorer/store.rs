//! Where the search keeps what it has seen: the full canonical bytes of every state, end to end, and a
//! table that finds them. Two states count as one only if all of their bytes match, so a hash collision
//! costs a comparison and never hides a state. States go in in the order the search found them, so this
//! is its queue as well: a level is a range of indexes here.

use alloc::vec::Vec;
use core::mem::size_of;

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

/// A word at a time, as a program reads memory: a state is compared in full, so this need not be strong.
fn hash_of(bytes: &[u8]) -> u32 {
    let mut hash = bytes.len() as u64;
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
    (hash >> 32) as u32
}

impl StateStore {
    /// How many states it holds.
    pub fn len(&self) -> u32 {
        self.entries.len() as u32
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The bytes of one state.
    pub fn state(&self, index: u32) -> Option<&[u8]> {
        let index = index as usize;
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
        let entry = self.entries.get(index as usize)?;
        Some((entry.parent, entry.ordinal))
    }

    /// All this search stores for its states, in bytes, which the budget counts.
    pub fn stored_bytes(&self) -> u64 {
        let entries = self.entries.len().saturating_mul(size_of::<Entry>());
        let table = self.table.len().saturating_mul(size_of::<Slot>());
        self.bytes.len().saturating_add(entries).saturating_add(table) as u64
    }

    /// Puts in a state unless a state with these exact bytes is here already.
    pub fn insert(&mut self, bytes: &[u8], parent: Option<u32>, ordinal: u32) -> Inserted {
        let index = self.len();
        let Some(index_plus_one) = index.checked_add(1) else {
            return Inserted::Full;
        };
        if (self.entries.len().saturating_add(1)).saturating_mul(4) > self.table.len().saturating_mul(3) {
            self.grow();
        }
        let tag = hash_of(bytes);
        let mask = self.table.len().saturating_sub(1);
        let mut place = tag as usize & mask;
        loop {
            let Some(slot) = self.table.get(place).copied() else {
                return Inserted::Full;
            };
            if slot.index_plus_one == 0 {
                break;
            }
            let found = slot.index_plus_one - 1;
            if slot.tag == tag && self.state(found) == Some(bytes) {
                return Inserted::Seen(found);
            }
            place = place.wrapping_add(1) & mask;
        }
        if let Some(slot) = self.table.get_mut(place) {
            *slot = Slot { tag, index_plus_one };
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
    fn grow(&mut self) {
        let size = self.table.len().saturating_mul(2).max(1);
        let mask = size.saturating_sub(1);
        let mut table = alloc::vec![Slot::default(); size];
        for slot in self.table.iter().filter(|slot| slot.index_plus_one != 0) {
            let mut place = slot.tag as usize & mask;
            while let Some(taken) = table.get_mut(place) {
                if taken.index_plus_one == 0 {
                    *taken = *slot;
                    break;
                }
                place = place.wrapping_add(1) & mask;
            }
        }
        self.table = table;
    }
}
