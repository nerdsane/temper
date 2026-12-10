//! Maps and sets from what code that builds an IR holds, each by the types it holds. Over a type parameter a `From`
//! is a call any `u64::from` could reach as `checks/45-app-input` reads a call, and a map's order reads each key's form.

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::kinds::Sentence;
use crate::kinds::expr::Expr;
use crate::sorted::{SortedMap, SortedSet};
use crate::values::{Name, Type, Value};

macro_rules! map_from {
    ($key:ty, $value:ty, $collect:expr) => {
        impl From<BTreeMap<$key, $value>> for SortedMap<$key, $value> {
            fn from(entries: BTreeMap<$key, $value>) -> Self {
                entries.into_iter().collect()
            }
        }

        impl<const N: usize> From<[($key, $value); N]> for SortedMap<$key, $value> {
            fn from(entries: [($key, $value); N]) -> Self {
                entries.into_iter().collect()
            }
        }

        impl FromIterator<($key, $value)> for SortedMap<$key, $value> {
            /// As with any map, a later entry at a key takes the place of an earlier one.
            fn from_iter<I: IntoIterator<Item = ($key, $value)>>(entries: I) -> Self {
                $collect(entries.into_iter().collect())
            }
        }
    };
}

/// A name's form is its length and then its bytes, so this is the order of its form, and takes no form to know.
fn in_form_order<V>(one: &(Name, V), other: &(Name, V)) -> Ordering {
    let (one, other) = (one.0.as_str().as_bytes(), other.0.as_str().as_bytes());
    one.len().cmp(&other.len()).then_with(|| one.cmp(other))
}

macro_rules! by_name {
    ($value:ty) => {
        |mut entries: Vec<(Name, $value)>| -> SortedMap<Name, $value> {
            // A name that is not ASCII has no form, so it goes where a map puts what has none.
            if !entries.iter().all(|entry| entry.0.as_str().is_ascii()) {
                let mut map = SortedMap::new();
                for (key, value) in entries {
                    map.insert(key, value);
                }
                return map;
            }
            // In the order they came among equals, so that the last of a key is the one kept.
            entries.sort_by(in_form_order);
            entries.dedup_by(|later, earlier| {
                let same = later.0 == earlier.0;
                if same {
                    core::mem::swap(later, earlier);
                }
                same
            });
            SortedMap {
                entries: Arc::new(entries),
            }
        }
    };
}

map_from!(Name, Expr, by_name!(Expr));
map_from!(Name, Option<Type>, by_name!(Option<Type>));
map_from!(Name, Sentence, by_name!(Sentence));
map_from!(Name, Type, by_name!(Type));
map_from!(Name, Value, by_name!(Value));
map_from!(Value, Value, |entries: Vec<(Value, Value)>| {
    let mut map = SortedMap::new();
    for (key, value) in entries {
        map.insert(key, value);
    }
    map
});

impl FromIterator<Value> for SortedSet<Value> {
    fn from_iter<I: IntoIterator<Item = Value>>(items: I) -> Self {
        let mut set = Self::new();
        for item in items {
            set.insert(item);
        }
        set
    }
}

impl From<BTreeSet<Value>> for SortedSet<Value> {
    fn from(items: BTreeSet<Value>) -> Self {
        items.into_iter().collect()
    }
}

impl<const N: usize> From<[Value; N]> for SortedSet<Value> {
    fn from(items: [Value; N]) -> Self {
        items.into_iter().collect()
    }
}
