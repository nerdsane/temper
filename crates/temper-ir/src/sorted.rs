//! Maps and sets of IR values, held as sorted lists (S-IR-03).
//!
//! A map or a set has one canonical form, so its keys or items keep one order: ascending by their own
//! canonical forms, each once. That order needs nothing of the type, which a recursive value's `Ord`
//! could not prove, so the decoder can check it and the proof can read it. A value's own nesting limit
//! can stop a key's form being taken: such a key sorts first, and encoding the whole refuses it. Lookups
//! compare keys one by one, since a map in an IR value is short. A copy shares its list, and a change to a
//! shared list copies it first, so copying a value is one count however much it holds.

use alloc::sync::Arc;
use alloc::vec::Vec;
use core::slice;

//@ use crate::encoding::{form_less, highest_first, holds_at, joined, lemma_holds_at_both, lemma_joined_step, lemma_part_holds, lemma_subrange_join};
use crate::encoding::{Canonical, forms_ascend, read_u64, spent, write_count};
use crate::errors::InputError;
use crate::limits::{Below, DepthLeft, FORM_DEPTH};
//@ use vstd::prelude::*;

//@ verus! {

/*~ data { ~*/

/// A map, sorted by the forms of its keys.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SortedMap<K, V> {
    pub(crate) entries: Arc<Vec<(K, V)>>,
}

/// A set, sorted by the forms of its items.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SortedSet<T> {
    pub(crate) items: Arc<Vec<T>>,
}

/*~ } ~*/

/*~ verus! { ~*/

impl<K, V> SortedMap<K, V> {
    /// A map with no entries.
    pub fn new() -> Self {
        Self {
            entries: Arc::new(Vec::new()),
        }
    }

    /// Its entries, in order.
    pub fn entries(&self) -> &[(K, V)] /*~ named entries ~*/
    /*~ ensures entries@ == self@, ~*/ {
        self.entries.as_slice()
    }
}

impl<T> SortedSet<T> {
    /// Its items, in order.
    pub fn items(&self) -> &[T] /*~ named items ~*/
    /*~ ensures items@ == self@, ~*/ {
        self.items.as_slice()
    }
}

/*~
impl<T> View for SortedSet<T> {
    type V = Seq<T>;

    closed spec fn view(&self) -> Seq<T> {
        self.items@
    }
}

impl<K, V> View for SortedMap<K, V> {
    type V = Seq<(K, V)>;

    closed spec fn view(&self) -> Seq<(K, V)> {
        self.entries@
    }
}
~*/

/*~ } ~*/

impl<K, V> SortedMap<K, V> {
    //@ pub open(crate) spec fn view(&self) -> Seq<(K, V)> { self.entries@ }
    //@ /// The list it shares, for a proof that reads it whole: a proof can't move it out of its `Arc`.
    //@ pub open(crate) spec fn list(&self) -> Vec<(K, V)> { *self.entries }
}

impl<T> SortedSet<T> {
    //@ /// The list it shares, for a proof that reads it whole: a proof can't move it out of its `Arc`.
    //@ pub open(crate) spec fn list(&self) -> Vec<T> { *self.items }
}

//@ /// The forms of a map's entries.
//@ pub open spec fn entry_forms<K: Canonical, V: Canonical>(entries: Seq<(K, V)>) -> Seq<Seq<u8>> {
//@     Seq::new(entries.len(), |i: int| entries[i].0.encoded() + entries[i].1.encoded())
//@ }

//@ /// One entry is the same as another: its key and its value are.
//@ pub open spec fn entry_same<K: Canonical, V: Canonical>(one: (K, V), two: (K, V)) -> bool {
//@     one.0.same_as(&two.0) && one.1.same_as(&two.1)
//@ }

//@ /// Both parts of an entry are values.
//@ pub open spec fn entry_is_value<K: Canonical, V: Canonical>(entry: (K, V), levels: nat) -> bool {
//@     entry.0.is_value(levels) && entry.1.is_value(levels)
//@ }

//@ /// Each key's form comes before the next key's.
//@ pub open spec fn keys_ascend<K: Canonical, V: Canonical>(entries: Seq<(K, V)>) -> bool {
//@     forall|i: int| #![trigger entries[i]] 0 < i < entries.len() ==> form_less(entries[i - 1].0.encoded(), entries[i].0.encoded())
//@ }

impl<K: Canonical, V: Canonical> Canonical for SortedMap<K, V> {
    //@ open spec fn encoded(&self) -> Seq<u8> { highest_first(self@.len() as u64) + joined(entry_forms(self@)) }
    //@ open spec fn is_value(&self, levels: nat) -> bool {
    //@     levels > 0 && keys_ascend(self@)
    //@         && forall|i: int| #![trigger self@[i]] 0 <= i < self@.len() ==> entry_is_value(self@[i], (levels - 1) as nat)
    //@ }
    //@ open spec fn same_as(&self, other: &Self) -> bool {
    //@     self@.len() == other@.len()
    //@         && forall|i: int| #![trigger self@[i]] 0 <= i < self@.len() ==> entry_same(self@[i], other@[i])
    //@ }

    fn encode(&self, out: &mut Vec<u8>, depth: DepthLeft) -> Result<(), InputError> {
        //@ let ghost levels = depth.left();
        let below = spent(depth.deeper())?;
        write_count(self.entries.len(), out);
        //@ let ghost head = out@;
        let mut done: usize = 0;
        while done < self.entries.len()
        //@ invariant
        //@     done <= self@.len(),
        //@     levels == depth.left(),
        //@     levels == below.left() + 1,
        //@     self.is_value(levels) ==> forall|i: int| 0 <= i < self@.len() ==> #[trigger] entry_is_value(self@[i], (levels - 1) as nat),
        //@     out@ == head + joined(entry_forms(self@.take(done as int))),
        //@     head == old(out)@ + highest_first(self@.len() as u64),
        //@ decreases self@.len() - done,
        {
            //@ proof {
            //@     if self.is_value(levels) {
            //@         assert(entry_is_value(self@[done as int], (levels - 1) as nat));
            //@     }
            //@ }
            match self.entries.as_slice().get(done) {
                Some(entry) => {
                    entry.0.encode(out, below.child())?;
                    entry.1.encode(out, below.child())?;
                }
                None => return Err(InputError::Malformed { reading: "a map" }),
            }
            //@ proof {
            //@     assert(entry_forms(self@.take(done + 1)).drop_last() =~= entry_forms(self@.take(done as int)));
            //@     assert(entry_forms(self@.take(done + 1)).last() == self@[done as int].0.encoded() + self@[done as int].1.encoded());
            //@ }
            done = done.saturating_add(1);
        }
        //@ assert(self@.take(done as int) =~= self@);
        //@ assert(final(out)@ =~= old(out)@ + self.encoded());
        Ok(())
    }

    fn decode(input: &[u8], at: usize, depth: DepthLeft) -> Result<(Self, usize), InputError> {
        //@ let ghost levels = depth.left();
        let below = spent(depth.deeper())?;
        //@ proof {
        //@     assert forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies holds_at(input@, at as int, highest_first(value@.len() as u64))
        //@             && holds_at(input@, at + 8, joined(entry_forms(value@))) by {
        //@         lemma_holds_at_both(input@, at as int, highest_first(value@.len() as u64), joined(entry_forms(value@)));
        //@     }
        //@ }
        let (count, mut next) = read_u64(input, at)?;
        //@ let ghost start = next;
        let mut entries: Vec<(K, V)> = Vec::new();
        let mut done: u64 = 0;
        let (mut key_from, mut key_to) = (next, next);
        //@ proof {
        //@     assert(input@.subrange(start as int, next as int) =~= seq![]);
        //@     assert(entry_forms(entries@) =~= Seq::<Seq<u8>>::empty());
        //@     assert forall|value: Self| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
        //@         implies value@.len() == count && next == start + joined(entry_forms(value@).take(done as int)).len() by {
        //@         assert(value.entries.len() <= usize::MAX);
        //@         assert(entry_forms(value@).take(0) =~= Seq::<Seq<u8>>::empty());
        //@     }
        //@ }
        while done < count
        //@ invariant
        //@     at + 8 == start,
        //@     input@.len() <= usize::MAX,
        //@     done <= count,
        //@     levels == depth.left(),
        //@     levels == below.left() + 1,
        //@     entries@.len() == done,
        //@     start <= next <= input@.len(),
        //@     key_from <= key_to <= next,
        //@     keys_ascend(entries@),
        //@     done > 0 ==> input@.subrange(key_from as int, key_to as int) == entries@[done - 1].0.encoded(),
        //@     forall|i: int| 0 <= i < entries@.len() ==> #[trigger] entry_is_value(entries@[i], below.left()),
        //@     input@.subrange(at as int, start as int) == highest_first(count),
        //@     input@.subrange(start as int, next as int) == joined(entry_forms(entries@)),
        //@     forall|value: Self| #[trigger] holds_at(input@, at as int, value.encoded())
        //@         ==> holds_at(input@, at + 8, joined(entry_forms(value@))),
        //@     forall|value: Self| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
        //@         ==> value@.len() == count
        //@             && next == start + joined(entry_forms(value@).take(done as int)).len()
        //@             && (done > 0 ==> input@.subrange(key_from as int, key_to as int) == value@[done - 1].0.encoded())
        //@             && forall|i: int| 0 <= i < done ==> #[trigger] entry_same(entries@[i], value@[i]),
        //@ decreases count - done,
        {
            //@ proof {
            //@     assert forall|value: Self| value.is_value(levels) && #[trigger] holds_at(input@, at as int, value.encoded())
            //@         implies holds_at(input@, next as int, value@[done as int].0.encoded())
            //@             && holds_at(input@, next + value@[done as int].0.encoded().len(), value@[done as int].1.encoded())
            //@             && value@[done as int].0.is_value(below.left()) && value@[done as int].1.is_value(below.left())
            //@             && (done > 0 ==> form_less(value@[done - 1].0.encoded(), value@[done as int].0.encoded())) by {
            //@         lemma_part_holds(input@, start as int, entry_forms(value@), done as int);
            //@         assert(entry_forms(value@)[done as int] == value@[done as int].0.encoded() + value@[done as int].1.encoded());
            //@         lemma_holds_at_both(input@, next as int, value@[done as int].0.encoded(), value@[done as int].1.encoded());
            //@         assert(entry_is_value(value@[done as int], (levels - 1) as nat));
            //@         assert(((levels - 1) as nat) == below.left());
            //@     }
            //@ }
            let (key, after_key) = K::decode(input, next, below.child())?;
            if done > 0 && !forms_ascend(input, key_from, key_to, next, after_key) {
                return Err(InputError::Malformed {
                    reading: "a map's order",
                });
            }
            let (value, after) = V::decode(input, after_key, below.child())?;
            //@ proof {
            //@     lemma_subrange_join(input@, next as int, after_key as int, after as int);
            //@     lemma_subrange_join(input@, start as int, next as int, after as int);
            //@     assert(entry_forms(entries@.push((key, value))).drop_last() =~= entry_forms(entries@));
            //@     assert(entry_forms(entries@.push((key, value))).last() == key.encoded() + value.encoded());
            //@     assert forall|other: Self| other.is_value(levels) && #[trigger] holds_at(input@, at as int, other.encoded())
            //@         implies after == start + joined(entry_forms(other@).take(done + 1)).len()
            //@             && input@.subrange(next as int, after_key as int) == other@[done as int].0.encoded()
            //@             && key.same_as(&other@[done as int].0) && value.same_as(&other@[done as int].1) by {
            //@         lemma_joined_step(entry_forms(other@), done as int);
            //@         assert(entry_forms(other@)[done as int] == other@[done as int].0.encoded() + other@[done as int].1.encoded());
            //@     }
            //@ }
            //@ let ghost before = entries@;
            //@ let ghost pushed = (key, value);
            //@ let ghost was_at = done as int;
            entries.push((key, value));
            key_from = next;
            key_to = after_key;
            next = after;
            done = done.saturating_add(1);
            //@ proof {
            //@     assert(entries@ == before.push(pushed));
            //@     assert forall|i: int| #![trigger entries@[i]] 0 < i < entries@.len()
            //@         implies form_less(entries@[i - 1].0.encoded(), entries@[i].0.encoded()) by {
            //@         if i < done - 1 {
            //@             assert(entries@[i] == before[i] && entries@[i - 1] == before[i - 1]);
            //@         }
            //@     }
            //@     assert forall|i: int| 0 <= i < entries@.len() implies #[trigger] entry_is_value(entries@[i], below.left()) by {
            //@         if i < was_at {
            //@             assert(entries@[i] == before[i]);
            //@         } else {
            //@             assert(entries@[i] == pushed);
            //@         }
            //@     }
            //@     assert forall|other: Self, i: int| other.is_value(levels) && #[trigger] holds_at(input@, at as int, other.encoded()) && 0 <= i < done
            //@         implies #[trigger] entry_same(entries@[i], other@[i]) by {
            //@         if i < was_at {
            //@             assert(entries@[i] == before[i]);
            //@         } else {
            //@             assert(i == was_at);
            //@             assert(entries@[i] == pushed);
            //@         }
            //@     }
            //@ }
        }
        //@ proof {
        //@     lemma_subrange_join(input@, at as int, start as int, next as int);
        //@     assert forall|other: Self| other.is_value(levels) && #[trigger] holds_at(input@, at as int, other.encoded())
        //@         implies next == at + other.encoded().len() by {
        //@         assert(entry_forms(other@).take(done as int) =~= entry_forms(other@));
        //@     }
        //@ }
        Ok((
            Self {
                entries: Arc::new(entries),
            },
            next,
        ))
    }
}

//@ } // verus!

/// A key's form, which says where it goes in its map or set. A key nested too deep to have one goes first,
/// and encoding the whole refuses it.
fn form_of<K: Canonical>(key: &K) -> Vec<u8> {
    form_within(key, DepthLeft::of(FORM_DEPTH))
}

/// A key's form within these levels, for what is already spending a depth.
fn form_within<K: Canonical>(key: &K, depth: DepthLeft) -> Vec<u8> {
    let mut form = Vec::new();
    if key.encode(&mut form, depth).is_err() {
        form.clear();
    }
    form
}

impl<K, V> SortedMap<K, V> {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn clear(&mut self) {
        self.entries = Arc::new(Vec::new());
    }

    pub fn iter(&self) -> impl Iterator<Item = (&K, &V)> {
        self.entries.iter().map(|entry| (&entry.0, &entry.1))
    }

    pub fn keys(&self) -> impl Iterator<Item = &K> {
        self.entries.iter().map(|entry| &entry.0)
    }

    pub fn values(&self) -> impl Iterator<Item = &V> {
        self.entries.iter().map(|entry| &entry.1)
    }
}

impl<K: Clone, V: Clone> SortedMap<K, V> {
    /// Its entries, in the map's own order.
    pub fn into_entries(self) -> Vec<(K, V)> {
        Arc::unwrap_or_clone(self.entries)
    }
}

impl<K: PartialEq, V> SortedMap<K, V> {
    pub fn get(&self, key: &K) -> Option<&V> {
        self.iter().find(|(held, _)| *held == key).map(|(_, value)| value)
    }

    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }
}

impl<K: Canonical + Clone, V> SortedMap<K, V> {
    /// Its keys, as the set inserting them in turn leaves ([`SortedSet::insert`]), from the map's own order, in which they
    /// already ascend by form, each once, so no key but those at its front is formed again: the keys with no form, which
    /// go first in both, each the later first, so that a set holds those of a map the other way round.
    pub fn key_set(&self) -> SortedSet<K> {
        let formless = self.keys().take_while(|key| form_of(*key).is_empty()).count();
        let (front, rest) = self.entries.split_at(formless);
        let keys = front.iter().rev().chain(rest).map(|entry| entry.0.clone()).collect();
        SortedSet { items: Arc::new(keys) }
    }
}

impl<K: PartialEq + Clone, V: Clone> SortedMap<K, V> {
    /// Takes a key out, and gives back its value.
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let at = self.entries.iter().position(|entry| entry.0 == *key)?;
        Some(Arc::make_mut(&mut self.entries).remove(at).1)
    }
}

impl<K: Canonical + PartialEq + Clone, V: Clone> SortedMap<K, V> {
    /// Puts a value at its key, and gives back the value that was there.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        let entries = Arc::make_mut(&mut self.entries);
        if let Some(entry) = entries.iter_mut().find(|entry| entry.0 == key) {
            return Some(core::mem::replace(&mut entry.1, value));
        }
        // With nothing to go before or after, its form says nothing, and most maps of rows here hold one.
        if entries.is_empty() {
            entries.push((key, value));
            return None;
        }
        let form = form_of(&key);
        let at = entries.partition_point(|entry| form_of(&entry.0) < form);
        entries.insert(at, (key, value));
        None
    }
}

impl<K: Canonical + PartialEq, V> SortedMap<K, V> {
    /// A map of these entries, for a function that is spending a depth: it starts no limit of its own. As with any
    /// map, a later entry at a key takes the place of an earlier one.
    pub(crate) fn of_within<I: IntoIterator<Item = (K, V)>>(entries: I, below: &Below) -> Self {
        let mut map: Vec<(K, V)> = Vec::new();
        for (key, value) in entries {
            if let Some(held) = map.iter_mut().find(|held| held.0 == key) {
                held.1 = value;
            } else {
                let form = form_within(&key, below.child());
                let at = map.partition_point(|held| form_within(&held.0, below.child()) < form);
                map.insert(at, (key, value));
            }
        }
        Self { entries: Arc::new(map) }
    }
}

impl<K, V> Default for SortedMap<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, K, V> IntoIterator for &'a SortedMap<K, V> {
    type Item = &'a (K, V);
    type IntoIter = slice::Iter<'a, (K, V)>;

    fn into_iter(self) -> Self::IntoIter {
        self.entries.iter()
    }
}

impl<T> SortedSet<T> {
    pub fn new() -> Self {
        Self {
            items: Arc::new(Vec::new()),
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> slice::Iter<'_, T> {
        self.items.iter()
    }
}

impl<T: PartialEq> SortedSet<T> {
    pub fn contains(&self, item: &T) -> bool {
        self.items.contains(item)
    }

    /// What is in either.
    pub fn union<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a T> {
        self.iter().chain(other.iter().filter(|item| !self.contains(item)))
    }

    /// What is in both.
    pub fn intersection<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a T> {
        self.iter().filter(|item| other.contains(item))
    }

    /// What is in this one and not the other.
    pub fn difference<'a>(&'a self, other: &'a Self) -> impl Iterator<Item = &'a T> {
        self.iter().filter(|item| !other.contains(item))
    }

    pub fn is_subset(&self, other: &Self) -> bool {
        self.iter().all(|item| other.contains(item))
    }
}

impl<T: Canonical + PartialEq + Clone> SortedSet<T> {
    /// Adds an item, and says whether it was new.
    pub fn insert(&mut self, item: T) -> bool {
        if self.items.contains(&item) {
            return false;
        }
        let form = form_of(&item);
        let at = self.items.partition_point(|held| form_of(held) < form);
        Arc::make_mut(&mut self.items).insert(at, item);
        true
    }
}

impl<T> Default for SortedSet<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Canonical + PartialEq> SortedSet<T> {
    /// A set of these items, for a function that is spending a depth: it starts no limit of its own.
    pub(crate) fn of_within<I: IntoIterator<Item = T>>(items: I, below: &Below) -> Self {
        let mut set: Vec<T> = Vec::new();
        for item in items {
            if !set.contains(&item) {
                let form = form_within(&item, below.child());
                let at = set.partition_point(|held| form_within(held, below.child()) < form);
                set.insert(at, item);
            }
        }
        Self { items: Arc::new(set) }
    }

    /// The set [`Self::insert`] leaves of these items inserted in turn: ascending by form, the later first among items of
    /// one form (only items with none share one, and they go first), and an item equal to one before it left out. Each
    /// item's form is taken once and an item is compared only with those of its own form, where inserting one at a time
    /// takes forms at every step of its search and compares each item with every one before it: a step that read a
    /// table's ids (`keys`) took that in its rows squared, every time it read them (t-v2-authorize-held-fold).
    pub(crate) fn of_inserted(items: Vec<T>) -> Self {
        let mut formed: Vec<(Vec<u8>, T)> = items.into_iter().rev().map(|item| (form_of(&item), item)).collect();
        // A stable sort, so among items of one form the later stays first, as an insertion puts it before those of its
        // form.
        formed.sort_by(|one, other| one.0.cmp(&other.0));
        let mut set: Vec<T> = Vec::with_capacity(formed.len());
        let mut formed = formed.into_iter().peekable();
        while let Some((form, item)) = formed.next() {
            if formed.peek().is_none_or(|(next, _)| *next != form) {
                set.push(item);
                continue;
            }
            let mut run = alloc::vec![item];
            while let Some((_, item)) = formed.next_if(|(next, _)| *next == form) {
                run.push(item);
            }
            // Equal items have one form, so they are in one run, and of them an insertion keeps the first to come, which
            // is last here.
            let mut kept: Vec<T> = Vec::with_capacity(run.len());
            for item in run.into_iter().rev() {
                if !kept.contains(&item) {
                    kept.push(item);
                }
            }
            set.extend(kept.into_iter().rev());
        }
        Self { items: Arc::new(set) }
    }
}

impl<'a, T> IntoIterator for &'a SortedSet<T> {
    type Item = &'a T;
    type IntoIter = slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
