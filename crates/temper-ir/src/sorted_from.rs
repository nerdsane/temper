//! Maps and sets from what code that builds an IR holds, each by the types it holds. Over a type parameter a `From`
//! is a call any `u64::from` could reach as `checks/45-app-input` reads a call, and a map's order reads each key's form.

use alloc::collections::{BTreeMap, BTreeSet};

use crate::kinds::Sentence;
use crate::kinds::expr::Expr;
use crate::sorted::{SortedMap, SortedSet};
use crate::values::{Name, Type, Value};

macro_rules! map_from {
    ($key:ty, $value:ty) => {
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
                let mut map = Self::new();
                for (key, value) in entries {
                    map.insert(key, value);
                }
                map
            }
        }
    };
}

map_from!(Name, Expr);
map_from!(Name, Option<Type>);
map_from!(Name, Sentence);
map_from!(Name, Type);
map_from!(Name, Value);
map_from!(Value, Value);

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
