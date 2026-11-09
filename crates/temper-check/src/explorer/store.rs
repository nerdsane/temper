//! Where the search keeps what it has seen: the full canonical bytes of every state, end to end, and a
//! table that finds them. Two states count as one only if all of their bytes match, so a hash collision
//! costs a comparison and never hides a state. States go in in the order the search found them, so this
//! is its queue as well: a level is a range of indexes here.

use alloc::vec::Vec;
use core::mem::size_of;

use super::report::Defect;

/*@ verus! { @*/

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

/*@ } @*/

/*@ data { @*/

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

/*@ } @*/

/*@ verus! { @*/

/// Where an index sits in a list. One a `usize` can't hold misses whatever it is used on.
pub(super) fn place_of(index: u32) -> usize /*@ named place @*/
/*@ ensures index as int == place as int, @*/
{
    usize::try_from(index).ok().unwrap_or(usize::MAX)
}

/*@ } @*/

/*@ verus! { @*/

/// `count` copies of a value, or the store's defect when memory can't hold them.
pub(super) fn filled<T: Clone>(value: T, count: usize) -> Result<Vec<T>, Defect> {
    let mut made = Vec::new();
    if made.try_reserve_exact(count).is_err() {
        return Err(Defect::StoreFull);
    }
    made.resize(count, value);
    Ok(made)
}

/// A copy of these.
pub(super) fn copied(these: &[bool]) -> Vec<bool> /*@ named copy @*/
/*@ ensures copy@ == these@, @*/
{
    let mut copy = Vec::new();
    for one in /*@ it: @*/ these.iter()
    /*@ invariant copy@ == these@.take(it.index@ as int), @*/
    {
        /*@ proof { assert(these@[it.index@ as int] == *one); } @*/
        /*@ let ghost at = it.index@ as int; @*/
        copy.push(*one);
        /*@ proof { assert(copy@ =~= these@.take(at + 1)); } @*/
    }
    /*@ proof { assert(these@.take(these@.len() as int) =~= these@); } @*/
    copy
}

/*@ } @*/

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

/*@ verus! { @*/

/// A state's table tag, which rules out most states without reading them and decides nothing: a state is compared
/// in full.
trait Tags {
    fn tag_of(&self, bytes: &[u8]) -> u32;
    /// The table with twice the room, every state in it, or nothing if memory can't hold it.
    fn twice_as_big(&self, table: &[Slot]) -> Option<Vec<Slot>>;
}

/*@
/// What a store holds that says where its states are: each ends at or after the last, in what it has read.
spec fn ends_in_order(entries: Seq<Entry>, bytes: Seq<u8>) -> bool {
    &&& forall|at: int, later: int| 0 <= at <= later < entries.len() ==> entries[at].end <= entries[later].end
    &&& start_at(entries, entries.len() as int) == bytes.len()
}

/// Where a state starts.
spec fn start_at(entries: Seq<Entry>, at: int) -> int {
    if at == 0 { 0 } else { entries[at - 1].end as int }
}

/// The bytes of a state.
spec fn bytes_at(entries: Seq<Entry>, bytes: Seq<u8>, at: int) -> Seq<u8> {
    bytes.subrange(start_at(entries, at), entries[at].end as int)
}

impl StateStore {
    /// How many states it holds, as a proof reads it.
    pub closed spec fn held(&self) -> nat {
        self.entries@.len()
    }

    /// The bytes of one state, as a proof reads it.
    pub closed spec fn state_at(&self, at: int) -> Seq<u8> {
        bytes_at(self.entries@, self.bytes@, at)
    }

    /// Where its states are is in order, and an index can name each.
    pub closed spec fn well(&self) -> bool {
        &&& ends_in_order(self.entries@, self.bytes@)
        &&& self.entries@.len() <= u32::MAX
    }

    /// It holds what that one held, and maybe more after it.
    pub open spec fn keeps(&self, before: StateStore) -> bool {
        &&& self.held() >= before.held()
        &&& forall|at: int| 0 <= at < before.held() ==> #[trigger] self.state_at(at) == before.state_at(at)
    }

    /// An index can name each state.
    pub proof fn index_names_each(&self)
        requires
            self.well(),
        ensures
            self.held() <= u32::MAX,
    {
    }
}
@*/

impl StateStore {
    /// How many states it holds.
    /// A store with nothing in it.
    pub(super) fn empty() -> Self /*@ named store @*/
    /*@
        ensures
            store.held() == 0,
            store.well(),
    @*/ {
        Self {
            bytes: Vec::new(),
            entries: Vec::new(),
            table: Vec::new(),
        }
    }

    pub fn len(&self) -> u32 /*@ named count @*/
    /*@ ensures count == (if self.held() <= u32::MAX { self.held() as int } else { u32::MAX as int }), @*/ {
        u32::try_from(self.entries.len()).ok().unwrap_or(u32::MAX)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The bytes of one state.
    pub fn state(&self, index: u32) -> Option<&[u8]> /*@ named state @*/
    /*@
        ensures
            state matches Some(state) ==> index < self.held() && state@ == self.state_at(index as int),
            self.well() && index < self.held() ==> state is Some,
    @*/ {
        let place = place_of(index);
        if place >= self.entries.len() {
            return None;
        }
        let start = match place.checked_sub(1) {
            Some(before) => self.entries.get(before)?.end,
            None => 0,
        };
        let end = self.entries.get(place)?.end;
        self.bytes.as_slice().get(start..end)
    }

    /// The state this one was first found from, and which offered move led here. A start state names
    /// itself, with which start state it is.
    pub fn came_from(&self, index: u32) -> Option<(u32, u32)> {
        let entry = self.entries.get(place_of(index))?;
        Some((entry.parent, entry.ordinal))
    }

    /// The state with these exact bytes, if it is here. A table of 1 or 2 slots can be full, with no empty
    /// slot to end on, so this reads each slot once at most.
    fn find(&self, tag: u32, bytes: &[u8]) -> Option<u32> /*@ named found @*/
    /*@
        ensures
            found matches Some(found) ==> found < self.held() && self.state_at(found as int) == bytes@,
    @*/ {
        let mask = self.table.len().saturating_sub(1);
        let mut place = place_of(tag) & mask;
        for _ in 0..self.table.len() {
            let slot = self.table.get(place)?;
            if slot.index_plus_one == 0 {
                return None;
            }
            let found = slot.index_plus_one.saturating_sub(1);
            if slot.tag == tag {
                let held = match self.state(found) {
                    Some(held) => same_bytes(held, bytes),
                    None => false,
                };
                if held {
                    return Some(found);
                }
            }
            place = place.wrapping_add(1) & mask;
        }
        None
    }

    /// Puts in a state unless a state with these exact bytes is here already. It looks first, so seeing a
    /// state again spends nothing here: what `stored_bytes` says depends only on what is stored. Two states are
    /// one only if all of their bytes match, so no collision hides a state.
    fn insert_tagged<T: Tags>(&mut self, tags: &T, bytes: &[u8], parent: Option<u32>, ordinal: u32) -> Inserted /*@ named inserted @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            final(self).keeps(*old(self)),
            match inserted {
                Inserted::New(index) => {
                    &&& index == old(self).held()
                    &&& final(self).held() == old(self).held() + 1
                    &&& final(self).state_at(index as int) == bytes@
                },
                Inserted::Seen(index) => {
                    &&& index < old(self).held()
                    &&& final(self).held() == old(self).held()
                    &&& final(self).state_at(index as int) == bytes@
                },
                Inserted::Full => final(self).held() == old(self).held(),
            },
    @*/ {
        let tag = tags.tag_of(bytes);
        if let Some(found) = self.find(tag, bytes) {
            return Inserted::Seen(found);
        }
        let index = self.len();
        let Some(index_plus_one) = index.checked_add(1) else {
            return Inserted::Full;
        };
        if self.entries.len() != place_of(index) {
            return Inserted::Full;
        }
        if (self.entries.len().saturating_add(1)).saturating_mul(4) > self.table.len().saturating_mul(3) {
            let Some(table) = tags.twice_as_big(self.table.as_slice()) else {
                return Inserted::Full;
            };
            self.table = table;
        }
        let mask = self.table.len().saturating_sub(1);
        let mut place = place_of(tag) & mask;
        let mut placed = false;
        for _ in 0..self.table.len()
        /*@
            invariant
                old(self).well(),
                self.bytes@ == old(self).bytes@,
                self.entries@ == old(self).entries@,
        @*/
        {
            let Some(slot) = self.table.get_mut(place) else {
                return Inserted::Full;
            };
            if slot.index_plus_one == 0 {
                *slot = Slot { tag, index_plus_one };
                placed = true;
                break;
            }
            place = place.wrapping_add(1) & mask;
        }
        if !placed {
            return Inserted::Full;
        }
        /*@ let ghost before = self.bytes@; @*/
        self.bytes.extend_from_slice(bytes);
        let end = self.bytes.len();
        self.entries.push(Entry {
            end,
            parent: match parent {
                Some(parent) => parent,
                None => index,
            },
            ordinal,
        });
        /*@
        proof {
            let held = old(self).entries@.len() as int;
            assert(self.bytes@ == before + bytes@);
            assert(start_at(self.entries@, held) == before.len());
            assert(self.entries@[held].end == before.len() + bytes@.len());
            assert(self.state_at(held) =~= bytes@);
            assert forall|at: int| 0 <= at < held implies #[trigger] self.state_at(at) == old(self).state_at(at) by {
                assert(self.entries@[at] == old(self).entries@[at]);
                assert(old(self).entries@[at].end <= before.len()) by {
                    assert(old(self).entries@[at].end <= old(self).entries@[held - 1].end);
                }
                assert(start_at(self.entries@, at) == start_at(old(self).entries@, at));
                assert(start_at(old(self).entries@, at) <= old(self).entries@[at].end) by {
                    if at > 0 {
                        assert(old(self).entries@[at - 1].end <= old(self).entries@[at].end);
                    }
                }
                assert(self.state_at(at) =~= old(self).state_at(at));
            }
            assert(ends_in_order(self.entries@, self.bytes@)) by {
                assert forall|at: int, later: int| 0 <= at <= later < self.entries@.len()
                    implies self.entries@[at].end <= self.entries@[later].end by {
                    if later == held && at < held {
                        assert(old(self).entries@[at].end <= old(self).entries@[held - 1].end);
                    }
                }
            }
        }
        @*/
        Inserted::New(index)
    }
}

impl StateStore {
    /// Puts in a state unless a state with these exact bytes is here already.
    pub fn insert(&mut self, bytes: &[u8], parent: Option<u32>, ordinal: u32) -> Inserted /*@ named inserted @*/
    /*@
        requires
            old(self).well(),
        ensures
            final(self).well(),
            final(self).keeps(*old(self)),
            match inserted {
                Inserted::New(index) => {
                    &&& index == old(self).held()
                    &&& final(self).held() == old(self).held() + 1
                    &&& final(self).state_at(index as int) == bytes@
                },
                Inserted::Seen(index) => {
                    &&& index < old(self).held()
                    &&& final(self).held() == old(self).held()
                    &&& final(self).state_at(index as int) == bytes@
                },
                Inserted::Full => final(self).held() == old(self).held(),
            },
    @*/ {
        self.insert_tagged(&ByHash, bytes, parent, ordinal)
    }

    /// What this store holds, in bytes: the states, where each ends, and the table. The budget counts this,
    /// and `Walk::stored_bytes` adds what else a search keeps.
    pub fn stored_bytes(&self) -> u64 {
        let entries = self.entries.len().saturating_mul(size_of::<Entry>());
        let table = self.table.len().saturating_mul(size_of::<Slot>());
        let bytes = self.bytes.len().saturating_add(entries).saturating_add(table);
        u64::try_from(bytes).ok().unwrap_or(u64::MAX)
    }
}

/// Do these hold the same bytes?
pub(super) fn same_bytes(one: &[u8], other: &[u8]) -> bool /*@ named same @*/
/*@ ensures same ==> one@ == other@, @*/
{
    if one.len() != other.len() {
        return false;
    }
    for at in 0..one.len()
    /*@
        invariant
            one@.len() == other@.len(),
            forall|earlier: int| 0 <= earlier < at ==> one@[earlier] == other@[earlier],
    @*/
    {
        let (Some(ours), Some(theirs)) = (one.get(at), other.get(at)) else {
            return false;
        };
        if *ours != *theirs {
            return false;
        }
    }
    /*@ proof { assert(one@ =~= other@); } @*/
    true
}

/// What a store tags its states with: a hash, and where it goes in the table.
struct ByHash;

/*@ } @*/

impl Tags for ByHash {
    fn tag_of(&self, bytes: &[u8]) -> u32 {
        hash_of(bytes)
    }

    fn twice_as_big(&self, table: &[Slot]) -> Option<Vec<Slot>> {
        let size = table.len().saturating_mul(2).max(1);
        let mask = size.saturating_sub(1);
        let mut bigger = filled(Slot::default(), size).ok()?;
        for slot in table.iter().filter(|slot| slot.index_plus_one != 0) {
            let mut place = place_of(slot.tag) & mask;
            while let Some(taken) = bigger.get_mut(place) {
                if taken.index_plus_one == 0 {
                    *taken = *slot;
                    break;
                }
                place = place.wrapping_add(1) & mask;
            }
        }
        Some(bigger)
    }
}
