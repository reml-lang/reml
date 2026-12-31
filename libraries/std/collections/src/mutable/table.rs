//! Mutable insertion-ordered tables and an effect-tracking wrapper.
//!
//! `Table` preserves key insertion order and uses hashing for lookups.
//! `EffectfulTable` records effect labels for its operations.

use std::{
    cell::Cell as EffectCell,
    collections::{BTreeMap, VecDeque},
    hash::{BuildHasher, Hasher},
    mem,
};

use indexmap::IndexMap;

use crate::csv::{CsvOptions, CsvPosition, CsvReader};

#[cfg(feature = "prelude")]
use crate::prelude::iter::{EffectLabels, EffectSet};
#[cfg(not(feature = "prelude"))]
use crate::prelude::iter::{EffectLabels, EffectSet};
/// Fixed seed for deterministic iteration order.
const DETERMINISTIC_SEED: u64 = 0x9E37_79B9_7F4A_7C15;

/// Internal entry identifier for tracking insertion order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct EntryId(u64);

/// Stored entry containing a value and its insertion order identifier.
#[derive(Clone, Debug)]
struct TableEntry<V> {
    /// Identifier used to track insertion order.
    id: EntryId,
    /// Value supplied by the caller.
    value: V,
}

/// Internal state combining the `IndexMap` with the order queue.
#[derive(Clone, Debug)]
struct TableInner<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Storage for fast lookups by key.
    storage: TableMap<K, V>,
    /// Queue preserving insertion order.
    order: VecDeque<(EntryId, K)>,
    /// Next identifier to issue.
    next_id: EntryId,
}

impl<K, V> TableInner<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Creates empty internal state.
    fn new() -> Self {
        Self {
            storage: IndexMap::with_hasher(DeterministicHasherBuilder),
            order: VecDeque::new(),
            next_id: EntryId(0),
        }
    }

    /// Issues the next identifier.
    fn allocate(&mut self) -> EntryId {
        let id = self.next_id;
        self.next_id = EntryId(id.0.wrapping_add(1));
        id
    }

    /// Registers a new key in the insertion queue.
    fn push_order(&mut self, id: EntryId, key: K) {
        self.order.push_back((id, key));
    }

    /// Removes the order entry matching the specified key and identifier.
    fn remove_order(&mut self, key: &K, id: EntryId) {
        self.order
            .retain(|(entry_id, stored_key)| !(entry_id == &id && stored_key == key));
    }
}

/// `IndexMap` alias used to preserve insertion order.
type TableMap<K, V> = IndexMap<K, TableEntry<V>, DeterministicHasherBuilder>;

/// Simple hash implementation with stable iteration order.
#[derive(Clone, Debug)]
struct DeterministicHasher(u64);

impl DeterministicHasher {
    /// Mixes bytes into the internal state.
    fn mix(&mut self, bytes: &[u8]) {
        let mut state = self.0;
        for &byte in bytes {
            state = state
                .wrapping_mul(0x9E37_79B9_7F4A_7C15)
                .wrapping_add(byte as u64);
        }
        self.0 = state;
    }
}

impl Default for DeterministicHasher {
    /// Initializes with a fixed seed.
    fn default() -> Self {
        Self(DETERMINISTIC_SEED)
    }
}

impl Hasher for DeterministicHasher {
    /// Returns the current hash value.
    fn finish(&self) -> u64 {
        self.0
    }

    /// Updates the hash value with the given bytes.
    fn write(&mut self, bytes: &[u8]) {
        self.mix(bytes);
    }
}

/// Builder for `DeterministicHasher`.
#[derive(Clone, Default)]
struct DeterministicHasherBuilder;

impl BuildHasher for DeterministicHasherBuilder {
    type Hasher = DeterministicHasher;

    /// Creates a hasher with the fixed seed.
    fn build_hasher(&self) -> Self::Hasher {
        DeterministicHasher::default()
    }
}

/// Mutable table preserving insertion order.
///
/// The `IndexMap` and order queue ensure iteration follows insertion order.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::mutable::Table;
///
/// let mut table = Table::new();
/// table.insert("a", 10);
/// table.insert("b", 20);
/// let keys: Vec<_> = table.iter().map(|(k, _)| *k).collect();
/// assert_eq!(keys, vec!["a", "b"]);
/// ```
///
/// # Notes
///
/// - Returned references borrow from `self`.
/// - Reads through shared references do not mutate internal state.
#[derive(Clone, Debug)]
pub struct Table<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Internal storage and insertion order state.
    inner: TableInner<K, V>,
}

impl<K, V> Table<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Creates an empty table.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let table: Table<&str, i32> = Table::new();
    /// assert!(table.is_empty());
    /// ```
    pub fn new() -> Self {
        Self {
            inner: TableInner::new(),
        }
    }

    /// Returns the number of elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// assert_eq!(table.len(), 1);
    /// ```
    pub fn len(&self) -> usize {
        self.inner.storage.len()
    }

    /// Returns whether the table is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let table: Table<&str, i32> = Table::new();
    /// assert!(table.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.inner.storage.is_empty()
    }

    /// Returns whether the given key exists.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// assert!(table.contains_key(&"a"));
    /// ```
    pub fn contains_key(&self, key: &K) -> bool {
        self.inner.storage.contains_key(key)
    }

    /// Borrows the value for the given key.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 10);
    /// assert_eq!(table.get(&"a"), Some(&10));
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned reference borrows from `self`.
    pub fn get(&self, key: &K) -> Option<&V> {
        self.inner.storage.get(key).map(|entry| &entry.value)
    }

    /// Returns an iterator in insertion order.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// table.insert("b", 2);
    /// let keys: Vec<_> = table.iter().map(|(k, _)| *k).collect();
    /// assert_eq!(keys, vec!["a", "b"]);
    /// ```
    pub fn iter(&self) -> TableIter<'_, K, V> {
        TableIter::new(&self.inner.order, &self.inner.storage)
    }

    /// Inserts a value and replaces the previous value if the key exists.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// assert_eq!(table.insert("a", 1), None);
    /// assert_eq!(table.insert("a", 2), Some(1));
    /// ```
    ///
    /// # Notes
    ///
    /// - A new key is appended to the insertion order.
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if let Some(entry) = self.inner.storage.get_mut(&key) {
            return Some(mem::replace(&mut entry.value, value));
        }
        let id = self.inner.allocate();
        self.inner.push_order(id, key.clone());
        self.inner.storage.insert(key, TableEntry { id, value });
        None
    }

    /// Removes an entry and returns its value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// assert_eq!(table.remove(&"a"), Some(1));
    /// assert!(table.is_empty());
    /// ```
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let entry = self.inner.storage.remove(key)?;
        self.inner.remove_order(key, entry.id);
        Some(entry.value)
    }

    /// Removes all entries.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// table.clear();
    /// assert!(table.is_empty());
    /// ```
    pub fn clear(&mut self) {
        if self.is_empty() {
            return;
        }
        self.inner.storage.clear();
        self.inner.order.clear();
    }

    /// Returns owned entries in insertion order.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// table.insert("b", 2);
    /// let entries = table.into_entries();
    /// assert_eq!(entries, vec![("a", 1), ("b", 2)]);
    /// ```
    pub fn into_entries(self) -> Vec<(K, V)> {
        let TableInner {
            mut storage,
            mut order,
            ..
        } = self.inner;
        let mut result = Vec::with_capacity(storage.len());
        while let Some((_, key)) = order.pop_front() {
            if let Some(entry) = storage.remove(&key) {
                result.push((key, entry.value));
            }
        }
        result
    }

    /// Returns the entries cloned into a `Vec`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("a", 1);
    /// let entries = table.entries();
    /// assert_eq!(entries, vec![("a", 1)]);
    /// ```
    ///
    /// # Notes
    ///
    /// - Keys and values are copied with `Clone`.
    pub fn entries(&self) -> Vec<(K, V)>
    where
        K: Clone,
        V: Clone,
    {
        self.iter().map(|(k, v)| (k.clone(), v.clone())).collect()
    }

    /// Converts to a `BTreeMap` in ascending key order.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Table;
    ///
    /// let mut table = Table::new();
    /// table.insert("b", 2);
    /// table.insert("a", 1);
    /// let map = table.to_map();
    /// assert_eq!(map.keys().cloned().collect::<Vec<_>>(), vec!["a", "b"]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The converted entries are sorted by key.
    pub fn to_map(&self) -> BTreeMap<K, V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        let mut map = BTreeMap::new();
        for (key, value) in self.iter() {
            map.insert(key.clone(), value.clone());
        }
        map
    }
}

impl<K, V> Default for Table<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Creates an empty table.
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> PartialEq for Table<K, V>
where
    K: Eq + std::hash::Hash + Clone + PartialEq,
    V: PartialEq,
{
    fn eq(&self, other: &Self) -> bool {
        if self.len() != other.len() {
            return false;
        }
        self.iter()
            .zip(other.iter())
            .all(|((left_key, left_val), (right_key, right_val))| {
                left_key == right_key && left_val == right_val
            })
    }
}

impl<K, V> Eq for Table<K, V>
where
    K: Eq + std::hash::Hash + Clone + PartialEq,
    V: Eq,
{
}

impl<K, V> FromIterator<(K, V)> for Table<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Builds a table from an iterator in insertion order.
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iterable: I) -> Self {
        let mut table = Self::new();
        for (key, value) in iterable {
            table.insert(key, value);
        }
        table
    }
}

/// Iterator traversing entries in insertion order.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::mutable::Table;
///
/// let mut table = Table::new();
/// table.insert("a", 1);
/// table.insert("b", 2);
/// let collected: Vec<_> = table.iter().map(|(k, v)| (*k, *v)).collect();
/// assert_eq!(collected, vec![("a", 1), ("b", 2)]);
/// ```
pub struct TableIter<'a, K, V> {
    /// Iterator over the insertion order queue.
    order_iter: std::collections::vec_deque::Iter<'a, (EntryId, K)>,
    /// Reference to the storage.
    storage: &'a TableMap<K, V>,
}

impl<'a, K, V> TableIter<'a, K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Creates an iterator from the given order queue and storage.
    fn new(order: &'a VecDeque<(EntryId, K)>, storage: &'a TableMap<K, V>) -> Self {
        Self {
            order_iter: order.iter(),
            storage,
        }
    }
}

impl<'a, K, V> Iterator for TableIter<'a, K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    type Item = (&'a K, &'a V);

    /// Returns the next element in insertion order.
    fn next(&mut self) -> Option<Self::Item> {
        for (_, key) in self.order_iter.by_ref() {
            if let Some(entry) = self.storage.get(key) {
                return Some((key, &entry.value));
            }
        }
        None
    }
}

/// Mutable table with effect tracking.
///
/// Updates effect labels for allocation and I/O as the `Table` performs operations.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::mutable::EffectfulTable;
///
/// let mut table = EffectfulTable::new();
/// table.insert("a", 1);
/// let labels = table.effect_labels();
/// assert!(labels.mutating);
/// ```
pub struct EffectfulTable<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Inner table.
    table: Table<K, V>,
    /// Cell holding effect labels.
    effects: EffectCell<EffectSet>,
}

impl<K, V> EffectfulTable<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    /// Creates an empty table with effect tracking.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let table: EffectfulTable<&str, i32> = EffectfulTable::new();
    /// assert!(table.iter().next().is_none());
    /// ```
    pub fn new() -> Self {
        let mut effects = EffectSet::PURE;
        effects.mark_mut();
        Self {
            table: Table::new(),
            effects: EffectCell::new(effects),
        }
    }

    /// Records a mutation effect.
    fn record_mut(&self) {
        let mut effects = self.effects.get();
        effects.mark_mut();
        self.effects.set(effects);
    }

    /// Records a memory usage effect.
    fn record_mem_bytes(&self, bytes: usize) {
        if bytes == 0 {
            return;
        }
        let mut effects = self.effects.get();
        effects.mark_mem();
        effects.record_mem_bytes(bytes);
        self.effects.set(effects);
    }

    /// Inserts a value and replaces the previous value if the key exists.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// assert_eq!(table.insert("a", 1), None);
    /// assert_eq!(table.insert("a", 2), Some(1));
    /// ```
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        self.record_mut();
        self.table.insert(key, value)
    }

    /// Removes an entry and returns its value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// table.insert("a", 1);
    /// assert_eq!(table.remove(&"a"), Some(1));
    /// ```
    pub fn remove(&mut self, key: &K) -> Option<V> {
        let removed = self.table.remove(key);
        if removed.is_some() {
            self.record_mut();
        }
        removed
    }

    /// Removes all entries.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// table.insert("a", 1);
    /// table.clear();
    /// assert!(table.iter().next().is_none());
    /// ```
    pub fn clear(&mut self) {
        if self.table.is_empty() {
            return;
        }
        self.table.clear();
        self.record_mut();
    }

    /// Returns the current effect labels.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// table.insert("a", 1);
    /// let labels = table.effect_labels();
    /// assert!(labels.mutating);
    /// ```
    pub fn effect_labels(&self) -> EffectLabels {
        self.effects.get().to_labels()
    }

    /// Borrows the inner table.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let table = EffectfulTable::<&str, i32>::new();
    /// assert!(table.as_table().is_empty());
    /// ```
    pub fn as_table(&self) -> &Table<K, V> {
        &self.table
    }

    /// Extracts the owned table and effect set.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// table.insert("a", 1);
    /// let (table, effects) = table.into_parts();
    /// assert_eq!(table.entries(), vec![("a", 1)]);
    /// assert!(effects.to_labels().mutating);
    /// ```
    pub fn into_parts(self) -> (Table<K, V>, EffectSet) {
        (self.table, self.effects.into_inner())
    }

    /// Returns an iterator in insertion order.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// table.insert("a", 1);
    /// let keys: Vec<_> = table.iter().map(|(k, _)| *k).collect();
    /// assert_eq!(keys, vec!["a"]);
    /// ```
    pub fn iter(&self) -> TableIter<'_, K, V> {
        self.table.iter()
    }

    /// Converts to a `BTreeMap`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulTable;
    ///
    /// let mut table = EffectfulTable::new();
    /// table.insert("b", 2);
    /// table.insert("a", 1);
    /// let map = table.to_map();
    /// assert_eq!(map.keys().cloned().collect::<Vec<_>>(), vec!["a", "b"]);
    /// ```
    ///
    /// # Notes
    ///
    /// - Records the estimated memory usage of the conversion as an effect.
    pub fn to_map(&self) -> BTreeMap<K, V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        let map = self.table.to_map();
        let key_bytes = mem::size_of::<K>();
        let value_bytes = mem::size_of::<V>();
        let total = self.table.len() * (key_bytes + value_bytes);
        self.record_mem_bytes(total);
        map
    }
}

impl<K, V> Default for EffectfulTable<K, V>
where
    K: Eq + std::hash::Hash + Clone,
{
    fn default() -> Self {
        Self::new()
    }
}

/// A CSV record that cannot become a table entry.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct TableCsvError {
    pub(crate) code: &'static str,
    pub(crate) message: String,
    pub(crate) location: CsvRecordLocation,
    pub(crate) duplicate: Option<(String, CsvRecordLocation)>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct CsvRecordLocation {
    /// Header records have no data index.
    pub(crate) data_record: Option<usize>,
    pub(crate) position: CsvPosition,
}

impl std::fmt::Display for CsvRecordLocation {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.data_record {
            Some(index) => write!(formatter, "data record {index}")?,
            None => write!(formatter, "header record")?,
        }
        write!(
            formatter,
            " (line {}, byte {})",
            self.position.line, self.position.byte_offset
        )
    }
}

impl Table<String, String> {
    /// Reads each CSV record as one key and value, preserving insertion order.
    ///
    /// With `has_header`, the first record is parsed and skipped.
    ///
    /// # Errors
    ///
    /// Returns the first malformed record, incorrect field count, empty key or duplicate.
    pub fn from_csv(text: &str, has_header: bool) -> Result<Self, TableCsvError> {
        let mut reader = CsvReader::new(text.as_bytes(), CsvOptions::default())
            .expect("the default CSV options are valid");
        let mut table = Table::new();
        let mut first_locations = BTreeMap::new();
        let mut data_record = 1;
        let mut skip_header = has_header;
        loop {
            let location = CsvRecordLocation {
                data_record: (!skip_header).then_some(data_record),
                position: reader.position(),
            };
            let invalid = |code, message, duplicate| TableCsvError {
                code,
                message,
                location,
                duplicate,
            };
            let Some(fields) = reader.read_record().map_err(|error| {
                invalid(error.code, format!("{} at {location}", error.message), None)
            })?
            else {
                return Ok(table);
            };
            if skip_header {
                skip_header = false;
                continue;
            }

            let [key, value]: [String; 2] = fields.try_into().map_err(|fields: Vec<String>| {
                let found = fields.len();
                invalid(
                    "collections.table.csv.column_count",
                    format!("expected 2 CSV fields, found {found} at {location}"),
                    None,
                )
            })?;
            if key.is_empty() {
                return Err(invalid(
                    "collections.table.csv.empty_key",
                    format!("empty CSV key at {location}"),
                    None,
                ));
            }
            if let Some(first) = first_locations.get(&key).copied() {
                return Err(invalid(
                    "collections.table.csv.duplicate_key",
                    format!("duplicate CSV key {key:?} at {location}, first seen at {first}"),
                    Some((key, first)),
                ));
            }
            first_locations.insert(key.clone(), location);
            table.insert(key, value);
            data_record += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EffectfulTable, Table};
    #[test]
    fn table_to_map_sorts_keys() {
        let mut table = Table::new();
        table.insert("b".to_string(), 20);
        table.insert("a".to_string(), 10);
        table.insert("c".to_string(), 30);

        let map = table.to_map();
        let entries = map.into_iter().collect::<Vec<_>>();
        assert_eq!(
            entries,
            vec![
                ("a".to_string(), 10),
                ("b".to_string(), 20),
                ("c".to_string(), 30)
            ]
        );
    }

    #[test]
    fn from_csv_reads_key_value_rows() {
        let input = "key,value\r\nz,\"a,b\r\nc\"\"d\"\r\n  a  ,  3  \r\ne,";
        let expected = [
            ("key", "value"),
            ("z", "a,b\r\nc\"d"),
            ("  a  ", "  3  "),
            ("e", ""),
        ];
        for (header, expected) in [(false, &expected[..]), (true, &expected[1..])] {
            let table = Table::from_csv(input, header).unwrap();
            let entries: Vec<_> = table
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            assert_eq!(entries, expected);
        }

        assert!(Table::from_csv("header\n", true).unwrap().is_empty());
    }

    #[test]
    fn from_csv_reports_record_positions_without_returning_partial_data() {
        let invalid_data: &[(&str, &str, usize, usize)] = &[
            ("a,1\n\n", "collections.table.csv.column_count", 2, 4),
            ("a,1\nb,2,3", "collections.table.csv.column_count", 2, 4),
            ("a,1\n,", "collections.table.csv.empty_key", 2, 4),
            (
                "a,1\nb,\"unclosed\nmore",
                "std.encode.csv.unclosed_quote",
                2,
                4,
            ),
            (
                "a,1\nb,\"closed\"x",
                "std.encode.csv.trailing_after_quote",
                2,
                4,
            ),
            ("a,1\nb,in\"valid", "std.encode.csv.unexpected_quote", 2, 4),
        ];
        for (input, code, line, offset) in invalid_data {
            let error = Table::from_csv(input, false).unwrap_err();
            assert_eq!(error.code, *code);
            assert_eq!(error.location.data_record, Some(2));
            assert_eq!(error.location.position.line, *line);
            assert_eq!(error.location.position.byte_offset, *offset);
        }

        let error = Table::from_csv("key,value\na,1\nb,\"one\ntwo\"\na,3", true).unwrap_err();
        assert_eq!(error.code, "collections.table.csv.duplicate_key");
        assert_eq!(error.location.data_record, Some(3));
        assert_eq!(error.location.position.line, 5);
        let (key, first) = error.duplicate.as_ref().unwrap();
        assert_eq!(key, "a");
        assert_eq!(first.data_record, Some(1));
        assert_eq!(first.position.line, 2);

        let error = Table::from_csv("\"unclosed", true).unwrap_err();
        assert_eq!(error.location.data_record, None);
        assert_eq!(error.location.position.line, 1);
    }

    #[test]
    fn effectful_table_new_marks_mut_only() {
        let table: EffectfulTable<&str, i32> = EffectfulTable::new();
        let labels = table.effect_labels();
        assert!(
            labels.mutating,
            "Table.new_table は effect {{write}} を記録する"
        );
        assert!(
            !labels.mem,
            "Table.new_table は effect {{mem}} を記録しない"
        );
    }

    #[test]
    fn effectful_table_insert_marks_mut_only() {
        let mut table = EffectfulTable::new();
        let _ = table.insert("a", 1);
        let labels = table.effect_labels();
        assert!(
            labels.mutating,
            "Table.insert は effect {{write}} を記録する"
        );
        assert!(!labels.mem, "Table.insert は effect {{mem}} を記録しない");
    }

    #[test]
    fn effectful_table_to_map_marks_mem() {
        let mut table = EffectfulTable::new();
        let _ = table.insert("a", 1);
        let _ = table.to_map();
        let labels = table.effect_labels();
        assert!(
            labels.mutating,
            "Table.to_map 後も effect {{write}} は維持される"
        );
        assert!(labels.mem, "Table.to_map は effect {{mem}} を記録する");
    }

    #[test]
    fn std_collections_extension_lane_table_root() {
        let mut table = Table::new();
        table.insert("alpha".to_string(), 1_i64);
        table.insert("beta".to_string(), 2_i64);

        assert_eq!(table.get(&"alpha".to_string()), Some(&1_i64));
        assert!(table.contains_key(&"beta".to_string()));

        let entries = table.entries();
        assert_eq!(
            entries,
            vec![("alpha".to_string(), 1_i64), ("beta".to_string(), 2_i64)]
        );

        let map = table.to_map();
        assert_eq!(
            map.into_iter().collect::<Vec<_>>(),
            vec![("alpha".to_string(), 1_i64), ("beta".to_string(), 2_i64)]
        );
    }
}
