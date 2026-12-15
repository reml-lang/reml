//! Arena for nodes shared by persistent data structures.
//!
//! Registers nodes as `Arc` values and exposes lightweight shared pointers.
//! Cloned pointers keep the same nodes alive, which makes them suitable for snapshots.

use std::fmt;
use std::ops::Deref;
use std::sync::{Arc, Mutex};

/// Simple allocation arena for nodes shared by persistent data structures.
///
/// Stores values as `Arc` pointers and exposes them through [`ArenaPtr`].
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::arena::PersistentArena;
///
/// let arena = PersistentArena::new();
/// let ptr = arena.alloc(10);
/// assert_eq!(*ptr, 10);
/// ```
///
/// # Notes
///
/// - The arena retains an owner for each allocated node, and `ArenaPtr` shares ownership.
/// - A node remains live while the arena or a pointer to the node still owns it.
/// - The arena uses `Arc` and `Mutex` to support access from multiple threads.
pub struct PersistentArena<T> {
    /// Shared storage for allocated nodes.
    storage: Arc<ArenaStorage<T>>,
}

impl<T> PersistentArena<T> {
    /// Creates an arena.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::arena::PersistentArena;
    ///
    /// let arena: PersistentArena<i32> = PersistentArena::new();
    /// let _ = arena;
    /// ```
    pub fn new() -> Self {
        Self {
            storage: Arc::new(ArenaStorage {
                nodes: Mutex::new(Vec::new()),
            }),
        }
    }

    /// Allocates a value and returns a shareable pointer.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::arena::PersistentArena;
    ///
    /// let arena = PersistentArena::new();
    /// let ptr = arena.alloc("node");
    /// assert_eq!(ptr.as_ref(), &"node");
    /// ```
    ///
    /// # Notes
    ///
    /// - Cloning the returned [`ArenaPtr`] refers to the same node.
    /// - The arena retains the node independently of the returned pointer.
    pub fn alloc(&self, value: T) -> ArenaPtr<T> {
        let ptr = ArenaPtr {
            inner: Arc::new(value),
        };
        // Retain an arena-owned reference to the allocated node.
        self.storage
            .nodes
            .lock()
            .expect("arena poisoned")
            .push(ptr.inner.clone());
        ptr
    }
}

#[derive(Default)]
/// Storage for the arena's nodes.
struct ArenaStorage<T> {
    /// References to all nodes retained by the arena.
    nodes: Mutex<Vec<Arc<T>>>,
}

/// Shared pointer to a node managed by the arena.
///
/// Wraps an `Arc` to expose the node and report how it is shared.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::persistent::arena::PersistentArena;
///
/// let arena = PersistentArena::new();
/// let ptr = arena.alloc(1);
/// let cloned = ptr.clone();
/// assert_eq!(ptr.ptr_id(), cloned.ptr_id());
/// ```
///
/// # Notes
///
/// - The arena retains its own reference, and `ArenaPtr` gives shared access to the value.
/// - Cloning only increments the `Arc` reference count.
/// - Reads borrow the node as a shared `T` reference.
pub struct ArenaPtr<T> {
    /// Shared node.
    inner: Arc<T>,
}

impl<T> ArenaPtr<T> {
    /// Exposes `Arc::strong_count` for audits and tests.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::arena::PersistentArena;
    ///
    /// let arena = PersistentArena::new();
    /// let ptr = arena.alloc(5);
    /// let _cloned = ptr.clone();
    /// assert!(ptr.strong_count() >= 2);
    /// ```
    pub fn strong_count(&self) -> usize {
        Arc::strong_count(&self.inner)
    }

    /// Returns an ID derived from the `Arc` pointer for metrics.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::persistent::arena::PersistentArena;
    ///
    /// let arena = PersistentArena::new();
    /// let ptr = arena.alloc(5);
    /// let cloned = ptr.clone();
    /// assert_eq!(ptr.ptr_id(), cloned.ptr_id());
    /// ```
    pub fn ptr_id(&self) -> usize {
        Arc::as_ptr(&self.inner) as usize
    }
}

impl<T> Deref for ArenaPtr<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl<T: fmt::Debug> fmt::Debug for ArenaPtr<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.inner.fmt(f)
    }
}

impl<T> AsRef<T> for ArenaPtr<T> {
    fn as_ref(&self) -> &T {
        &self.inner
    }
}

impl<T> Clone for PersistentArena<T> {
    fn clone(&self) -> Self {
        Self {
            storage: Arc::clone(&self.storage),
        }
    }
}

impl<T> Default for PersistentArena<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for ArenaPtr<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}
