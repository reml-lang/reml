//! Initial `std.collections` API group.
//!
//! Provides the shared helpers for `List`, `Map`, and `Set`.

use super::{CollectError, Collector};
use serde::Serialize;
use std::fmt::Debug;

pub use super::list::{List, ListCollector};
pub use super::map::{Map, MapCollector};
pub use super::set::{Set, SetCollector};

/// Builds a `Map` from an iterator, rejecting duplicate keys.
pub fn map_from_iter<K, V, I>(iter: I) -> Result<Map<K, V>, CollectError>
where
    K: Ord + Clone + Debug + Serialize,
    V: Clone + Serialize,
    I: IntoIterator<Item = (K, V)>,
{
    let mut collector = MapCollector::create();
    for pair in iter {
        collector.push(pair)?;
    }
    let (map, _) = collector.finish().into_parts();
    Ok(map)
}

/// Builds a `Map` from a persistent `List<(K, V)>`, rejecting duplicate keys.
pub fn map_from_pairs<K, V>(pairs: List<(K, V)>) -> Result<Map<K, V>, CollectError>
where
    K: Ord + Clone + Debug + Serialize,
    V: Clone + Serialize,
{
    map_from_iter(pairs)
}

/// Converts a `RuntimeVec<T>` to a persistent `List<T>`.
pub fn vec_to_list<T>(vec: crate::collections::mutable::RuntimeVec<T>) -> List<T> {
    vec.to_list()
}

/// Extracts the set of keys from a `Map<K, V>`.
pub fn map_keys<K, V>(map: &Map<K, V>) -> Set<K>
where
    K: Ord + Clone,
{
    let mut set = Set::new();
    for key in map.keys() {
        set = set.insert(key);
    }
    set
}
