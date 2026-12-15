//! Persistent list implementation used by the runtime.
//!
//! Finger-tree-style nodes are shared through an arena. Updates return a new list.
//! Useful for keeping stable snapshots or processing diffs concurrently.

use std::collections::HashSet;
use std::fmt;
use std::iter::FromIterator;
use std::mem;

use super::arena::{ArenaPtr, PersistentArena};
use crate::prelude::collectors::CollectError;
use crate::prelude::iter::{Iter, IterIntoIterator};

/// Kinds of index and range validation errors for persistent lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundsErrorKind {
    NegativeIndex,
    IndexOutOfBounds,
    InvalidRange,
}

/// Public read-only error returned by persistent list operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundsError {
    pub kind: BoundsErrorKind,
    pub index: i64,
    pub length: i64,
    pub message: String,
}

impl BoundsError {
    fn insert(index: i64, length: usize) -> Self {
        let kind = if index < 0 {
            BoundsErrorKind::NegativeIndex
        } else {
            BoundsErrorKind::IndexOutOfBounds
        };
        Self {
            kind,
            index,
            length: i64::try_from(length).unwrap_or(i64::MAX),
            message: format!("List.insert index {index} is outside 0..={length}"),
        }
    }
}

/// Persistent list using finger-tree-style nodes.
///
/// An internal arena shares nodes, and updates produce new lists.
/// Existing lists remain stable while references to them are held.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::list::List;
///
/// let list = List::from_vec(vec![1, 2, 3]);
/// let next = list.push_back(4);
/// assert_eq!(list.to_vec(), vec![1, 2, 3]);
/// assert_eq!(next.to_vec(), vec![1, 2, 3, 4]);
/// ```
///
/// # Notes
///
/// - Cloning is cheap because it shares the arena reference.
/// - Reading an element requires `T: Clone` and clones the element.
pub struct List<T> {
    /// Arena holding shared nodes.
    arena: PersistentArena<FingerTreeNode<T>>,
    /// Reference to the root node, or `None` for an empty list.
    root: Option<ArenaPtr<FingerTreeNode<T>>>,
    /// Cached element count.
    len: usize,
}

impl<T> Default for List<T> {
    fn default() -> Self {
        Self {
            arena: PersistentArena::new(),
            root: None,
            len: 0,
        }
    }
}

impl<T> Clone for List<T> {
    fn clone(&self) -> Self {
        Self {
            arena: self.arena.clone(),
            root: self.root.clone(),
            len: self.len,
        }
    }
}

impl<T> List<T> {
    /// Returns an empty list.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list: List<i32> = List::new();
    /// assert!(list.is_empty());
    /// ```
    pub fn new() -> Self {
        Self::default()
    }

    /// Alias corresponding to `List.empty` in the specification.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list: List<i32> = List::empty();
    /// assert!(list.is_empty());
    /// ```
    pub fn empty() -> Self {
        Self::new()
    }

    /// Creates a one-element list.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::singleton(42);
    /// assert_eq!(list.to_vec(), vec![42]);
    /// ```
    pub fn singleton(value: T) -> Self {
        Self::from_vec(vec![value])
    }

    /// Builds a list from an arbitrary Rust iterator.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::of_iter(0..3);
    /// assert_eq!(list.to_vec(), vec![0, 1, 2]);
    /// ```
    pub fn of_iter<I>(iter: I) -> Self
    where
        I: IntoIterator<Item = T>,
    {
        Self::from_vec(iter.into_iter().collect())
    }

    /// Consumes an `Iter` and returns a persistent list, as Reml `list.from_iter` does.
    #[allow(clippy::should_implement_trait)] // Keep the public Reml name with input and error types distinct from Rust's generic `FromIterator`.
    pub fn from_iter(iter: Iter<T>) -> Result<Self, CollectError> {
        iter.collect_list().map(|outcome| outcome.into_parts().0)
    }

    /// Builds a persistent list from a vector.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec!["a", "b"]);
    /// assert_eq!(list.len(), 2);
    /// ```
    pub fn from_vec(values: Vec<T>) -> Self {
        let arena = PersistentArena::new();
        let len = values.len();
        let root = build_balanced(&arena, values);
        Self { arena, root, len }
    }

    /// Returns the number of elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// assert_eq!(list.len(), 3);
    /// ```
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether the collection is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list: List<i32> = List::new();
    /// assert!(list.is_empty());
    /// ```
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns a new list with a value prepended.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![2, 3]);
    /// let next = list.push_front(1);
    /// assert_eq!(next.to_vec(), vec![1, 2, 3]);
    /// ```
    pub fn push_front(&self, value: T) -> Self {
        let arena = self.arena.clone();
        let leaf = arena.alloc(FingerTreeNode::leaf(value));
        let root = match &self.root {
            Some(existing) => Some(arena.alloc(FingerTreeNode::branch(leaf, existing.clone()))),
            None => Some(leaf),
        };
        Self {
            arena,
            root,
            len: self.len + 1,
        }
    }

    /// Returns a new list with a value appended.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2]);
    /// let next = list.push_back(3);
    /// assert_eq!(next.to_vec(), vec![1, 2, 3]);
    /// ```
    pub fn push_back(&self, value: T) -> Self {
        let arena = self.arena.clone();
        let leaf = arena.alloc(FingerTreeNode::leaf(value));
        let root = match &self.root {
            Some(existing) => Some(arena.alloc(FingerTreeNode::branch(existing.clone(), leaf))),
            None => Some(leaf),
        };
        Self {
            arena,
            root,
            len: self.len + 1,
        }
    }

    /// Concatenates two lists.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let left = List::from_vec(vec![1, 2]);
    /// let right = List::from_vec(vec![3]);
    /// let merged = left.concat(&right);
    /// assert_eq!(merged.to_vec(), vec![1, 2, 3]);
    /// ```
    pub fn concat(&self, other: &Self) -> Self {
        match (&self.root, &other.root) {
            (None, None) => Self::new(),
            (None, Some(_)) => other.clone(),
            (Some(_), None) => self.clone(),
            (Some(left), Some(right)) => {
                let arena = self.arena.clone();
                let root = arena.alloc(FingerTreeNode::branch(left.clone(), right.clone()));
                Self {
                    arena,
                    root: Some(root),
                    len: self.len + other.len,
                }
            }
        }
    }

    /// Returns an iterator that clones each element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// let values: Vec<_> = list.iter().collect();
    /// assert_eq!(values, vec![1, 2, 3]);
    /// ```
    pub fn iter(&self) -> ListIter<T> {
        ListIter::new(self.root.clone())
    }

    /// Alias for `List.iter()` through the `Iter`-compatible interface.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![10, 20]);
    /// let values: Vec<_> = list.to_iter().collect();
    /// assert_eq!(values, vec![10, 20]);
    /// ```
    pub fn to_iter(&self) -> ListIter<T> {
        self.iter()
    }

    /// Converts to a `Vec` by cloning the elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// assert_eq!(list.to_vec(), vec![1, 2, 3]);
    /// ```
    pub fn to_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.iter().collect()
    }

    /// Alias corresponding to the specified name `List.as_vec`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2]);
    /// assert_eq!(list.as_vec(), vec![1, 2]);
    /// ```
    pub fn as_vec(&self) -> Vec<T>
    where
        T: Clone,
    {
        self.to_vec()
    }

    /// Consumes the list to produce a `Vec`, cloning elements when needed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// let values = list.into_vec();
    /// assert_eq!(values, vec![1, 2, 3]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The persistent structure shares its nodes, so values are cloned.
    pub fn into_vec(self) -> Vec<T>
    where
        T: Clone,
    {
        self.to_vec()
    }

    /// Collects metrics on sharing of finger-tree nodes.
    ///
    /// The `payload_size` callback returns the byte size of an element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1u32, 2, 3]);
    /// let stats = list.sharing_stats_with(|value| std::mem::size_of_val(value));
    /// assert_eq!(stats.len, 3);
    /// ```
    ///
    /// # Notes
    ///
    /// - Uses `Arc::strong_count` to estimate which nodes are shared.
    pub fn sharing_stats_with<F>(&self, mut payload_size: F) -> ListSharingStats
    where
        F: FnMut(&T) -> usize,
    {
        const NODE_SHELL_BYTES: usize = mem::size_of::<FingerTreeNode<()>>();
        if self.root.is_none() {
            return ListSharingStats::empty();
        }
        let mut visited = HashSet::new();
        let mut stack = Vec::new();
        if let Some(root) = self.root.clone() {
            stack.push(root);
        }

        let mut payload_bytes = 0usize;
        let mut branch_nodes = 0usize;
        let mut leaf_nodes = 0usize;
        let mut shared_nodes = 0usize;
        let mut total_nodes = 0usize;

        while let Some(node_ptr) = stack.pop() {
            if !visited.insert(node_ptr.ptr_id()) {
                continue;
            }
            total_nodes += 1;
            if node_ptr.strong_count() > 1 {
                shared_nodes += 1;
            }
            match node_ptr.as_ref() {
                FingerTreeNode::Leaf(value) => {
                    leaf_nodes += 1;
                    payload_bytes += payload_size(value);
                }
                FingerTreeNode::Branch { left, right, .. } => {
                    branch_nodes += 1;
                    stack.push(left.clone());
                    stack.push(right.clone());
                }
            }
        }

        let shared_adjusted = (shared_nodes * NODE_SHELL_BYTES) / 2;
        let unique_nodes = total_nodes.saturating_sub(shared_nodes);
        let estimated_heap_bytes =
            unique_nodes * NODE_SHELL_BYTES + shared_adjusted + payload_bytes;
        ListSharingStats {
            len: self.len,
            total_nodes,
            branch_nodes,
            leaf_nodes,
            shared_nodes,
            payload_bytes,
            estimated_heap_bytes,
        }
    }
}

impl<T: Clone> List<T> {
    /// Returns a new persistent list with a value inserted at the given index.
    pub fn insert(&self, index: i64, value: T) -> Result<Self, BoundsError> {
        let index = usize::try_from(index).map_err(|_| BoundsError::insert(index, self.len))?;
        if index > self.len {
            return Err(BoundsError::insert(
                i64::try_from(index).unwrap_or(i64::MAX),
                self.len,
            ));
        }
        let mut values = self.to_vec();
        values.insert(index, value);
        Ok(Self::from_vec(values))
    }

    /// Maps each element into a new list.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// let doubled = list.map(|value| value * 2);
    /// assert_eq!(doubled.to_vec(), vec![2, 4, 6]);
    /// ```
    pub fn map<U, F>(&self, f: F) -> List<U>
    where
        F: FnMut(T) -> U,
    {
        let mapped: Vec<U> = self.iter().map(f).collect();
        List::from_vec(mapped)
    }

    /// Performs a left fold.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// let sum = list.fold(0, |acc, value| acc + value);
    /// assert_eq!(sum, 6);
    /// ```
    pub fn fold<U, F>(&self, init: U, mut f: F) -> U
    where
        F: FnMut(U, T) -> U,
    {
        let mut acc = init;
        for value in self.iter() {
            acc = f(acc, value);
        }
        acc
    }
}

impl<T: Clone> IntoIterator for List<T> {
    type Item = T;
    type IntoIter = IterIntoIterator<T>;

    fn into_iter(self) -> Self::IntoIter {
        Iter::from_persistent("List::into_iter", self.into_vec()).into_iter()
    }
}

impl<T> FromIterator<T> for List<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        List::of_iter(iter)
    }
}

impl<T: fmt::Debug + Clone> fmt::Debug for List<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl<T: PartialEq + Clone> PartialEq for List<T> {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl<T: Eq + Clone> Eq for List<T> {}

/// Structural sharing metrics for a `List`.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::list::List;
///
/// let list = List::from_vec(vec![1, 2, 3]);
/// let stats = list.sharing_stats_with(|value| std::mem::size_of_val(value));
/// assert!(stats.total_nodes >= stats.leaf_nodes);
/// ```
#[derive(Debug, Clone, Copy)]
pub struct ListSharingStats {
    /// Number of elements in the list.
    pub len: usize,
    /// Total nodes visited.
    pub total_nodes: usize,
    /// Number of branch nodes.
    pub branch_nodes: usize,
    /// Number of leaf nodes.
    pub leaf_nodes: usize,
    /// Estimated number of shared nodes.
    pub shared_nodes: usize,
    /// Estimated total bytes of element data.
    pub payload_bytes: usize,
    /// Estimated heap usage after accounting for shared nodes.
    pub estimated_heap_bytes: usize,
}

impl ListSharingStats {
    /// Returns zero-valued metrics for an empty list.
    fn empty() -> Self {
        Self {
            len: 0,
            total_nodes: 0,
            branch_nodes: 0,
            leaf_nodes: 0,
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
    /// use reml_runtime::collections::persistent::list::List;
    ///
    /// let list = List::from_vec(vec![1, 2, 3]);
    /// let stats = list.sharing_stats_with(|value| std::mem::size_of_val(value));
    /// let _ratio = stats.reuse_ratio();
    /// ```
    pub fn reuse_ratio(&self) -> f64 {
        if self.total_nodes == 0 {
            return 0.0;
        }
        self.shared_nodes as f64 / self.total_nodes as f64
    }
}

/// Finger-tree node.
enum FingerTreeNode<T> {
    /// Leaf node that holds an element directly.
    Leaf(T),
    /// Branch node with left and right children.
    Branch {
        /// Combined element count of the left and right subtrees.
        len: usize,
        /// Left subtree.
        left: ArenaPtr<FingerTreeNode<T>>,
        /// Right subtree.
        right: ArenaPtr<FingerTreeNode<T>>,
    },
}

impl<T> FingerTreeNode<T> {
    /// Builds a leaf node.
    fn leaf(value: T) -> Self {
        FingerTreeNode::Leaf(value)
    }

    /// Builds a branch node and sums the element counts.
    fn branch(left: ArenaPtr<FingerTreeNode<T>>, right: ArenaPtr<FingerTreeNode<T>>) -> Self {
        let len = left.len() + right.len();
        FingerTreeNode::Branch { len, left, right }
    }

    /// Returns the number of elements below the node.
    fn len(&self) -> usize {
        match self {
            FingerTreeNode::Leaf(_) => 1,
            FingerTreeNode::Branch { len, .. } => *len,
        }
    }
}

/// Helper trait for querying node length through an `ArenaPtr`.
trait FingerTreeNodeExt<T> {
    /// Returns the element count of the referenced node.
    fn len(&self) -> usize;
}

impl<T> FingerTreeNodeExt<T> for ArenaPtr<FingerTreeNode<T>> {
    fn len(&self) -> usize {
        self.as_ref().len()
    }
}

/// Builds a balanced tree from a vector, returning `None` if it is empty.
fn build_balanced<T>(
    arena: &PersistentArena<FingerTreeNode<T>>,
    values: Vec<T>,
) -> Option<ArenaPtr<FingerTreeNode<T>>> {
    if values.is_empty() {
        return None;
    }
    Some(build_subtree(arena, values))
}

/// Builds subtrees by splitting the vector recursively.
fn build_subtree<T>(
    arena: &PersistentArena<FingerTreeNode<T>>,
    mut values: Vec<T>,
) -> ArenaPtr<FingerTreeNode<T>> {
    match values.len() {
        0 => unreachable!("caller guarantees non-empty vector"),
        1 => {
            let value = values.pop().expect("length checked");
            arena.alloc(FingerTreeNode::leaf(value))
        }
        _ => {
            let mid = values.len() / 2;
            let right_values = values.split_off(mid);
            let left_node = build_subtree(arena, values);
            let right_node = build_subtree(arena, right_values);
            arena.alloc(FingerTreeNode::branch(left_node, right_node))
        }
    }
}

/// Iterator that traverses the finger tree to its leaves.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::list::List;
///
/// let list = List::from_vec(vec![1, 2, 3]);
/// let values: Vec<_> = list.iter().collect();
/// assert_eq!(values, vec![1, 2, 3]);
/// ```
pub struct ListIter<T> {
    /// Node stack for depth-first traversal.
    stack: Vec<ArenaPtr<FingerTreeNode<T>>>,
}

impl<T> ListIter<T> {
    /// Builds the depth-first traversal stack starting at the root.
    fn new(root: Option<ArenaPtr<FingerTreeNode<T>>>) -> Self {
        let mut stack = Vec::new();
        if let Some(node) = root {
            stack.push(node);
        }
        Self { stack }
    }
}

impl<T: Clone> Iterator for ListIter<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        while let Some(node) = self.stack.pop() {
            match node.as_ref() {
                FingerTreeNode::Leaf(value) => return Some(value.clone()),
                FingerTreeNode::Branch { left, right, .. } => {
                    self.stack.push(right.clone());
                    self.stack.push(left.clone());
                }
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{BoundsErrorKind, List};
    use crate::prelude::iter::Iter;

    #[test]
    fn list_map_and_fold() {
        let list = List::from_vec(vec![1, 2, 3, 4]);
        let doubled = list.map(|value| value * 2);
        assert_eq!(doubled.to_vec(), vec![2, 4, 6, 8]);
        let sum = doubled.fold(0, |acc, value| acc + value);
        assert_eq!(sum, 20);
    }

    #[test]
    fn list_from_iter_and_concat() {
        let list_a: List<_> = (0..3).collect();
        let list_b = List::singleton(99);
        let joined = list_a.concat(&list_b);
        assert_eq!(joined.len(), 4);
        assert_eq!(joined.to_vec(), vec![0, 1, 2, 99]);
    }

    #[test]
    fn reml_from_iter_and_insert_are_persistent_and_checked() {
        let list = List::from_iter(Iter::from_list(vec![1, 3])).expect("from_iter");
        let inserted = list.insert(1, 2).expect("insert");
        assert_eq!(list.to_vec(), vec![1, 3]);
        assert_eq!(inserted.to_vec(), vec![1, 2, 3]);
        assert_eq!(
            list.insert(-1, 0).expect_err("negative").kind,
            BoundsErrorKind::NegativeIndex
        );
        assert_eq!(
            list.insert(3, 4).expect_err("out of bounds").kind,
            BoundsErrorKind::IndexOutOfBounds
        );
    }
}
