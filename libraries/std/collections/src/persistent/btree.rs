//! Persistent `Map` and `Set` implemented with a left-leaning red-black tree.
//! Nodes are shared through a `PersistentArena`.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet, HashSet},
    fmt,
    iter::FromIterator,
    mem,
    sync::Arc,
};

use serde::Serialize;

use crate::prelude::iter::{Iter, IterIntoIterator};

use crate::collections::audit_bridge::{self, AuditBridgeError, ChangeSet};

use super::arena::{ArenaPtr, PersistentArena};

/// Persistent map (`@pure`).
///
/// Updates to the left-leaning red-black tree share unchanged structure.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::btree::PersistentMap;
///
/// let map = PersistentMap::new().insert("a", 1).insert("b", 2);
/// assert_eq!(map.get(&"a"), Some(&1));
/// ```
///
/// # Notes
///
/// - Returns a new map and leaves the existing map unchanged.
///
/// See also [PersistentSet].
#[derive(Clone)]
pub struct PersistentMap<K, V> {
    arena: PersistentArena<Node<K, V>>,
    root: Option<ArenaPtr<Node<K, V>>>,
    len: usize,
}

impl<K: Ord, V> Default for PersistentMap<K, V> {
    fn default() -> Self {
        Self {
            arena: PersistentArena::new(),
            root: None,
            len: 0,
        }
    }
}

impl<K: Ord, V> PersistentMap<K, V> {
    /// Creates an empty map.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::<i32, &str>::new();
    /// assert!(map.is_empty());
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert(1, "a");
    /// assert_eq!(map.len(), 1);
    /// ```
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the collection is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::<i32, &str>::new();
    /// assert!(map.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the value for a key.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert("a", 10);
    /// assert_eq!(map.get(&"a"), Some(&10));
    /// ```
    pub fn get(&self, key: &K) -> Option<&V> {
        let mut cursor = self.root.as_ref();
        while let Some(ptr) = cursor {
            let node = &**ptr;
            match key.cmp(node.key()) {
                Ordering::Less => {
                    cursor = node.left.as_ref();
                }
                Ordering::Greater => {
                    cursor = node.right.as_ref();
                }
                Ordering::Equal => return Some(node.value()),
            }
        }
        None
    }

    /// Checks whether a key is present.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert("a", 10);
    /// assert!(map.contains_key(&"a"));
    /// ```
    pub fn contains_key(&self, key: &K) -> bool {
        self.get(key).is_some()
    }

    /// Inserts a value, replacing the value of an existing key.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert("a", 1).insert("a", 2);
    /// assert_eq!(map.get(&"a"), Some(&2));
    /// ```
    pub fn insert(&self, key: K, value: V) -> Self {
        let arena = self.arena.clone();
        let (root, _) = insert_node(&arena, self.root.clone(), key, value);
        let root = make_black(&arena, root);
        let len = subtree_size(Some(&root));
        Self {
            arena,
            root: Some(root),
            len,
        }
    }

    /// Builds a persistent map from an existing `BTreeMap`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeMap;
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let mut base = BTreeMap::new();
    /// base.insert("a", 1);
    /// let map = PersistentMap::from_map(base);
    /// assert_eq!(map.len(), 1);
    /// ```
    pub fn from_map(map: BTreeMap<K, V>) -> Self {
        map.into_iter()
            .fold(Self::new(), |acc, (k, v)| acc.insert(k, v))
    }

    /// Copies the entries into a `BTreeMap`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert("a", 1);
    /// let copied = map.into_map();
    /// assert_eq!(copied.get("a"), Some(&1));
    /// ```
    pub fn into_map(self) -> BTreeMap<K, V>
    where
        K: Ord + Clone,
        V: Clone,
    {
        let mut map = BTreeMap::new();
        self.for_each_entry(|k, v| {
            map.insert(k.clone(), v.clone());
        });
        map
    }

    /// Returns the keys.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert(2, "b").insert(1, "a");
    /// let keys = map.keys();
    /// assert_eq!(keys, vec![1, 2]);
    /// ```
    pub fn keys(&self) -> Vec<K>
    where
        K: Clone,
    {
        let mut keys = Vec::with_capacity(self.len());
        self.for_each_entry(|key, _| keys.push(key.clone()));
        keys
    }

    /// Traverses internal nodes in ascending order.
    fn for_each_entry<'a, F>(&'a self, mut visit: F)
    where
        F: FnMut(&'a K, &'a V),
    {
        fn traverse<'a, K: Ord, V, F: FnMut(&'a K, &'a V)>(
            node: Option<&'a ArenaPtr<Node<K, V>>>,
            visit: &mut F,
        ) {
            if let Some(ptr) = node {
                let node_ref = &**ptr;
                traverse(node_ref.left.as_ref(), visit);
                visit(node_ref.key(), node_ref.value());
                traverse(node_ref.right.as_ref(), visit);
            }
        }

        traverse(self.root.as_ref(), &mut visit);
    }

    /// Returns the diff between `self` and `other` as a `ChangeSet`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let left = PersistentMap::new().insert(1, "a");
    /// let right = PersistentMap::new().insert(1, "b");
    /// let _changes = left.diff_change_set(&right).expect("diff");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the diff cannot be serialized.
    pub fn diff_change_set(&self, other: &Self) -> Result<ChangeSet, AuditBridgeError>
    where
        K: Ord + Clone + Serialize,
        V: Clone + Serialize,
    {
        audit_bridge::map_diff_to_changes(self, other)
    }

    /// Incorporates entries from `delta`, using `resolver` to resolve conflicts.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let base = PersistentMap::new().insert("a", 1);
    /// let delta = PersistentMap::new().insert("a", 2).insert("b", 3);
    /// let merged = base.merge_with(&delta, |_key, left, right| left + right);
    /// assert_eq!(merged.get(&"a"), Some(&3));
    /// assert_eq!(merged.get(&"b"), Some(&3));
    /// ```
    pub fn merge_with<F>(&self, delta: &Self, mut resolver: F) -> Self
    where
        K: Ord + Clone,
        V: Clone,
        F: FnMut(&K, &V, &V) -> V,
    {
        let mut result = self.clone();
        delta.for_each_entry(|key, value| {
            if let Some(existing) = result.get(key) {
                let merged = resolver(key, existing, value);
                result = result.insert(key.clone(), merged);
            } else {
                result = result.insert(key.clone(), value.clone());
            }
        });
        result
    }

    /// Returns the result of `merge_with` and its diff.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let base = PersistentMap::new().insert("a", 1);
    /// let delta = PersistentMap::new().insert("a", 2);
    /// let (merged, _changes) =
    ///     base.merge_with_change_set(&delta, |_key, left, right| left + right)
    ///         .expect("merge");
    /// assert_eq!(merged.get(&"a"), Some(&3));
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the diff cannot be serialized.
    pub fn merge_with_change_set<F>(
        &self,
        delta: &Self,
        mut resolver: F,
    ) -> Result<(Self, ChangeSet), AuditBridgeError>
    where
        K: Ord + Clone + Serialize,
        V: Clone + Serialize,
        F: FnMut(&K, &V, &V) -> V,
    {
        let merged = self.merge_with(delta, |key, left, right| resolver(key, left, right));
        let change_set = self.diff_change_set(&merged)?;
        Ok((merged, change_set))
    }
}

impl<K: Ord + Clone, V: Clone> IntoIterator for PersistentMap<K, V> {
    type Item = (K, V);
    type IntoIter = IterIntoIterator<(K, V)>;

    fn into_iter(self) -> Self::IntoIter {
        let entries = self.into_map().into_iter().collect();
        Iter::from_persistent("PersistentMap::into_iter", entries).into_iter()
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for PersistentMap<K, V> {
    fn from_iter<T: IntoIterator<Item = (K, V)>>(iter: T) -> Self {
        iter.into_iter()
            .fold(Self::new(), |acc, (k, v)| acc.insert(k, v))
    }
}

impl<K: Ord + fmt::Debug, V: fmt::Debug> fmt::Debug for PersistentMap<K, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut entries = Vec::new();
        self.for_each_entry(|k, v| entries.push((k, v)));
        f.debug_map().entries(entries).finish()
    }
}

impl<K: Ord, V> PersistentMap<K, V> {
    /// Reports structural sharing of red-black tree nodes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert(1, "a");
    /// let stats = map.sharing_stats_with(|_k, _v| 0);
    /// assert_eq!(stats.len, 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The return value of `payload_size` contributes to the estimate.
    pub fn sharing_stats_with<F>(&self, mut payload_size: F) -> PersistentMapSharingStats
    where
        F: FnMut(&K, &V) -> usize,
    {
        const NODE_SHELL_BYTES: usize = mem::size_of::<Node<(), ()>>();
        if self.root.is_none() {
            return PersistentMapSharingStats::empty(self.len);
        }

        let mut visited = HashSet::new();
        let mut stack = Vec::new();
        if let Some(root) = self.root.clone() {
            stack.push(root);
        }

        let mut total_nodes = 0usize;
        let mut shared_nodes = 0usize;
        let mut payload_bytes = 0usize;

        while let Some(node_ptr) = stack.pop() {
            if !visited.insert(node_ptr.ptr_id()) {
                continue;
            }
            total_nodes += 1;
            if node_ptr.strong_count() > 1 {
                shared_nodes += 1;
            }
            let node_ref = node_ptr.as_ref();
            payload_bytes += payload_size(node_ref.key(), node_ref.value());
            if let Some(left) = node_ref.left.clone() {
                stack.push(left);
            }
            if let Some(right) = node_ref.right.clone() {
                stack.push(right);
            }
        }

        let shared_adjusted = (shared_nodes * NODE_SHELL_BYTES) / 2;
        let unique_nodes = total_nodes.saturating_sub(shared_nodes);
        let estimated_heap_bytes =
            unique_nodes * NODE_SHELL_BYTES + shared_adjusted + payload_bytes;
        PersistentMapSharingStats {
            len: self.len,
            total_nodes,
            shared_nodes,
            payload_bytes,
            estimated_heap_bytes,
        }
    }
}

/// Sharing metrics for a `PersistentMap`.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::btree::PersistentMap;
///
/// let map = PersistentMap::new().insert(1, "a");
/// let stats = map.sharing_stats_with(|_k, _v| 0);
/// assert_eq!(stats.total_nodes, 1);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct PersistentMapSharingStats {
    /// Number of entries in the map.
    pub len: usize,
    /// Number of nodes in the entire tree.
    pub total_nodes: usize,
    /// Number of shared nodes.
    pub shared_nodes: usize,
    /// Total payload size reported by `payload_size`.
    pub payload_bytes: usize,
    /// Estimated heap usage.
    pub estimated_heap_bytes: usize,
}

impl PersistentMapSharingStats {
    /// Creates empty metrics.
    fn empty(len: usize) -> Self {
        Self {
            len,
            total_nodes: 0,
            shared_nodes: 0,
            payload_bytes: 0,
            estimated_heap_bytes: 0,
        }
    }

    /// Returns the fraction of shared nodes, between 0.0 and 1.0.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentMap;
    ///
    /// let map = PersistentMap::new().insert(1, "a");
    /// let stats = map.sharing_stats_with(|_k, _v| 0);
    /// assert!(stats.reuse_ratio() <= 1.0);
    /// ```
    pub fn reuse_ratio(&self) -> f64 {
        if self.total_nodes == 0 {
            return 0.0;
        }
        self.shared_nodes as f64 / self.total_nodes as f64
    }
}

/// Persistent set.
///
/// Uses a `PersistentMap<T, ()>` internally.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::btree::PersistentSet;
///
/// let set = PersistentSet::new().insert(1).insert(2);
/// assert!(set.contains(&2));
/// ```
///
/// # Notes
///
/// - Returns a new set and leaves the existing set unchanged.
///
/// See also [PersistentMap].
#[derive(Clone)]
pub struct PersistentSet<T> {
    map: PersistentMap<T, ()>,
}

impl<T: Ord> Default for PersistentSet<T> {
    fn default() -> Self {
        Self {
            map: PersistentMap::new(),
        }
    }
}

impl<T: Ord> PersistentSet<T> {
    /// Creates an empty set.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::<i32>::new();
    /// assert!(set.is_empty());
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the number of elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::new().insert(1);
    /// assert_eq!(set.len(), 1);
    /// ```
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Whether the collection is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::<i32>::new();
    /// assert!(set.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// Checks whether an element is present.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::new().insert(1);
    /// assert!(set.contains(&1));
    /// ```
    pub fn contains(&self, value: &T) -> bool {
        self.map.contains_key(value)
    }

    /// Adds an element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::new().insert(1).insert(2);
    /// assert!(set.contains(&2));
    /// ```
    pub fn insert(&self, value: T) -> Self {
        Self {
            map: self.map.insert(value, ()),
        }
    }

    /// Builds a persistent set from a `BTreeSet`.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::BTreeSet;
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let mut base = BTreeSet::new();
    /// base.insert(1);
    /// let set = PersistentSet::from_set(base);
    /// assert!(set.contains(&1));
    /// ```
    pub fn from_set(set: BTreeSet<T>) -> Self {
        set.into_iter().fold(Self::new(), |acc, v| acc.insert(v))
    }

    /// Copies the elements into a `BTreeSet`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::new().insert(1);
    /// let copied = set.into_set();
    /// assert!(copied.contains(&1));
    /// ```
    pub fn into_set(self) -> BTreeSet<T>
    where
        T: Ord + Clone,
    {
        let mut set = BTreeSet::new();
        self.map.for_each_entry(|key, _| {
            set.insert(key.clone());
        });
        set
    }

    /// Returns the set difference `self - other`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let left = PersistentSet::new().insert(1).insert(2);
    /// let right = PersistentSet::new().insert(2);
    /// let diff = left.diff(&right);
    /// assert!(diff.contains(&1));
    /// assert!(!diff.contains(&2));
    /// ```
    pub fn diff(&self, other: &Self) -> Self
    where
        T: Ord + Clone,
    {
        let mut result = Self::new();
        self.map.for_each_entry(|key, _| {
            if !other.contains(key) {
                result = result.insert(key.clone());
            }
        });
        result
    }

    /// Partitions the set into two sets using a predicate.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let set = PersistentSet::new().insert(1).insert(2).insert(3);
    /// let (odd, even) = set.partition(|value| value % 2 == 1);
    /// assert!(odd.contains(&1));
    /// assert!(even.contains(&2));
    /// ```
    pub fn partition<F>(&self, mut pred: F) -> (Self, Self)
    where
        T: Ord + Clone,
        F: FnMut(&T) -> bool,
    {
        let mut left = Self::new();
        let mut right = Self::new();
        self.map.for_each_entry(|key, _| {
            if pred(key) {
                left = left.insert(key.clone());
            } else {
                right = right.insert(key.clone());
            }
        });
        (left, right)
    }

    /// Returns the diff as a `ChangeSet`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::btree::PersistentSet;
    ///
    /// let left = PersistentSet::new().insert(1);
    /// let right = PersistentSet::new().insert(2);
    /// let _changes = left.diff_change_set(&right).expect("diff");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if the diff cannot be serialized.
    pub fn diff_change_set(&self, other: &Self) -> Result<ChangeSet, AuditBridgeError>
    where
        T: Ord + Clone + Serialize,
    {
        audit_bridge::set_diff_to_changes(self, other)
    }
}

impl<T: Ord + Clone> IntoIterator for PersistentSet<T> {
    type Item = T;
    type IntoIter = IterIntoIterator<T>;

    fn into_iter(self) -> Self::IntoIter {
        let entries = self.into_set().into_iter().collect();
        Iter::from_persistent("PersistentSet::into_iter", entries).into_iter()
    }
}

impl<T: Ord + fmt::Debug> fmt::Debug for PersistentSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut entries = Vec::new();
        self.map.for_each_entry(|key, _| entries.push(key));
        f.debug_set().entries(entries).finish()
    }
}

/// Color of a left-leaning red-black tree node.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Color {
    Red,
    Black,
}

impl Color {
    /// Checks whether the color is red.
    fn is_red(self) -> bool {
        matches!(self, Color::Red)
    }

    /// Flips red to black or black to red.
    fn flip(self) -> Self {
        match self {
            Color::Red => Color::Black,
            Color::Black => Color::Red,
        }
    }
}

/// Entry containing a key and value.
#[derive(Clone)]
struct Entry<K, V> {
    /// Stored key.
    key: K,
    /// Stored value.
    value: V,
}

/// Tree node sharing its `entry` through an `Arc`.
#[derive(Clone)]
struct Node<K, V> {
    /// Entry holding the key and value.
    entry: Arc<Entry<K, V>>,
    /// Left subtree.
    left: Option<ArenaPtr<Node<K, V>>>,
    /// Right subtree.
    right: Option<ArenaPtr<Node<K, V>>>,
    /// Node color.
    color: Color,
    /// Subtree size including this node.
    size: usize,
}

impl<K, V> Node<K, V> {
    /// Borrows the key without taking ownership.
    fn key(&self) -> &K {
        &self.entry.key
    }

    /// Borrows the value without taking ownership.
    fn value(&self) -> &V {
        &self.entry.value
    }
}

/// Inserts an element and returns the updated subtree and whether a new entry was inserted.
fn insert_node<K: Ord, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: Option<ArenaPtr<Node<K, V>>>,
    key: K,
    value: V,
) -> (ArenaPtr<Node<K, V>>, bool) {
    match node {
        None => {
            let entry = Arc::new(Entry { key, value });
            let new_node = build_node(arena, entry, None, None, Color::Red);
            (new_node, true)
        }
        Some(ptr) => {
            let node_ref = &*ptr;
            let (next_ptr, inserted) = match key.cmp(node_ref.key()) {
                Ordering::Less => {
                    let (left, inserted) = insert_node(arena, node_ref.left.clone(), key, value);
                    (
                        build_node(
                            arena,
                            Arc::clone(&node_ref.entry),
                            Some(left),
                            node_ref.right.clone(),
                            node_ref.color,
                        ),
                        inserted,
                    )
                }
                Ordering::Greater => {
                    let (right, inserted) = insert_node(arena, node_ref.right.clone(), key, value);
                    (
                        build_node(
                            arena,
                            Arc::clone(&node_ref.entry),
                            node_ref.left.clone(),
                            Some(right),
                            node_ref.color,
                        ),
                        inserted,
                    )
                }
                Ordering::Equal => {
                    let entry = Arc::new(Entry { key, value });
                    (
                        build_node(
                            arena,
                            entry,
                            node_ref.left.clone(),
                            node_ref.right.clone(),
                            node_ref.color,
                        ),
                        false,
                    )
                }
            };
            (fix_up(arena, next_ptr), inserted)
        }
    }
}

/// Applies rotations and color flips to restore left-leaning red-black tree invariants.
fn fix_up<K: Ord, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: ArenaPtr<Node<K, V>>,
) -> ArenaPtr<Node<K, V>> {
    let mut current = node;

    if is_red(current.right.as_ref()) && !is_red(current.left.as_ref()) {
        current = rotate_left(arena, current);
    }
    if is_red(current.left.as_ref())
        && current
            .left
            .as_ref()
            .map(|left| is_red(left.left.as_ref()))
            .unwrap_or(false)
    {
        current = rotate_right(arena, current);
    }
    if is_red(current.left.as_ref()) && is_red(current.right.as_ref()) {
        current = flip_colors(arena, current);
    }
    current
}

/// Rotates a red right link to a left link.
fn rotate_left<K: Ord, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: ArenaPtr<Node<K, V>>,
) -> ArenaPtr<Node<K, V>> {
    let node_ref = &*node;
    let right = node_ref
        .right
        .clone()
        .expect("rotate_left requires right child");
    let right_ref = &*right;

    let left_child = build_node(
        arena,
        Arc::clone(&node_ref.entry),
        node_ref.left.clone(),
        right_ref.left.clone(),
        Color::Red,
    );
    build_node(
        arena,
        Arc::clone(&right_ref.entry),
        Some(left_child),
        right_ref.right.clone(),
        node_ref.color,
    )
}

/// Uses a right rotation to remove consecutive red left links.
fn rotate_right<K: Ord, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: ArenaPtr<Node<K, V>>,
) -> ArenaPtr<Node<K, V>> {
    let node_ref = &*node;
    let left = node_ref
        .left
        .clone()
        .expect("rotate_right requires left child");
    let left_ref = &*left;

    let right_child = build_node(
        arena,
        Arc::clone(&node_ref.entry),
        left_ref.right.clone(),
        node_ref.right.clone(),
        Color::Red,
    );

    build_node(
        arena,
        Arc::clone(&left_ref.entry),
        left_ref.left.clone(),
        Some(right_child),
        node_ref.color,
    )
}

/// Flips the colors of the parent and children to split a 4-node.
fn flip_colors<K: Ord, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: ArenaPtr<Node<K, V>>,
) -> ArenaPtr<Node<K, V>> {
    let node_ref = &*node;
    let left = node_ref.left.clone().map(|left| {
        let color = left.color;
        set_color(arena, left, color.flip())
    });
    let right = node_ref.right.clone().map(|right| {
        let color = right.color;
        set_color(arena, right, color.flip())
    });
    build_node(
        arena,
        Arc::clone(&node_ref.entry),
        left,
        right,
        node_ref.color.flip(),
    )
}

/// Creates a node with only its color changed.
fn set_color<K, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: ArenaPtr<Node<K, V>>,
    color: Color,
) -> ArenaPtr<Node<K, V>> {
    let node_ref = &*node;
    build_node(
        arena,
        Arc::clone(&node_ref.entry),
        node_ref.left.clone(),
        node_ref.right.clone(),
        color,
    )
}

/// Ensures that the root is black.
fn make_black<K, V>(
    arena: &PersistentArena<Node<K, V>>,
    node: ArenaPtr<Node<K, V>>,
) -> ArenaPtr<Node<K, V>> {
    set_color(arena, node, Color::Black)
}

/// Computes the subtree size and allocates a new node.
fn build_node<K, V>(
    arena: &PersistentArena<Node<K, V>>,
    entry: Arc<Entry<K, V>>,
    left: Option<ArenaPtr<Node<K, V>>>,
    right: Option<ArenaPtr<Node<K, V>>>,
    color: Color,
) -> ArenaPtr<Node<K, V>> {
    let size = 1 + subtree_size(left.as_ref()) + subtree_size(right.as_ref());
    arena.alloc(Node {
        entry,
        left,
        right,
        color,
        size,
    })
}

/// Returns the subtree size from a child reference.
fn subtree_size<K, V>(node: Option<&ArenaPtr<Node<K, V>>>) -> usize {
    node.map(|ptr| ptr.size).unwrap_or(0)
}

/// Checks whether the child reference points to a red node.
fn is_red<K, V>(node: Option<&ArenaPtr<Node<K, V>>>) -> bool {
    node.map(|ptr| ptr.color.is_red()).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::PersistentMap;

    #[test]
    fn from_iterator_uses_last_write_wins() {
        let map: PersistentMap<String, i32> = vec![
            ("dup".to_string(), 1),
            ("stable".to_string(), 10),
            ("dup".to_string(), 2),
        ]
        .into_iter()
        .collect();
        assert_eq!(map.get(&"dup".to_string()), Some(&2));
        assert_eq!(map.get(&"stable".to_string()), Some(&10));
        assert_eq!(map.len(), 2);
    }

    #[test]
    fn keys_are_sorted() {
        let map = PersistentMap::new()
            .insert("beta".to_string(), 2)
            .insert("alpha".to_string(), 1)
            .insert("gamma".to_string(), 3);
        assert_eq!(
            map.keys(),
            vec!["alpha".to_string(), "beta".to_string(), "gamma".to_string()]
        );
    }
}
