//! Mutable vector wrappers for the runtime.
//!
//! `RuntimeVec` exposes a small vector API. `EffectfulVec` additionally
//! records mutations and allocations as effects.

use std::{cmp, collections::TryReserveError, iter::FromIterator, mem, slice};

use crate::collections::persistent::list::List;
#[cfg(feature = "prelude")]
use crate::prelude::collectors::{CollectError, Collector, VecCollector};
#[cfg(not(feature = "prelude"))]
use crate::prelude::collectors::{CollectError, Collector, VecCollector};
#[cfg(feature = "prelude")]
use crate::prelude::iter::{EffectLabels, EffectSet};
#[cfg(not(feature = "prelude"))]
use crate::prelude::iter::{EffectLabels, EffectSet};

/// Collection errors used by `RuntimeVec` and `EffectfulVec`.
pub mod error;

/// Standard runtime vector type.
///
/// Thin wrapper exposing the `std::vec::Vec` operations needed by Reml.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::mutable::RuntimeVec;
/// let mut vec = RuntimeVec::new();
/// vec.push(1);
/// assert_eq!(vec.len(), 1);
/// ```
///
/// # Notes
///
/// - The caller owns the returned `RuntimeVec`.
/// - The borrow is tied to the lifetime of the `RuntimeVec`.
/// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeVec<T> {
    /// Inner `Vec`.
    inner: Vec<T>,
}

impl<T> RuntimeVec<T> {
    /// Creates an empty `RuntimeVec`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let vec: RuntimeVec<i32> = RuntimeVec::new();
    /// assert!(vec.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `RuntimeVec`.
    /// - The borrow is tied to the lifetime of the `RuntimeVec`.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn new() -> Self {
        Self { inner: Vec::new() }
    }

    /// Creates a vector with the requested initial capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let vec: RuntimeVec<i32> = RuntimeVec::with_capacity(8);
    /// assert!(vec.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `RuntimeVec`.
    /// - The borrow is tied to the lifetime of the `RuntimeVec`.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            inner: Vec::with_capacity(capacity),
        }
    }

    /// Estimates the byte size for a given number of elements.
    pub(crate) fn bytes_for(len: usize) -> usize {
        let single = cmp::max(mem::size_of::<T>(), 1);
        single.saturating_mul(len)
    }

    /// Attempts to reserve more capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec: RuntimeVec<i32> = RuntimeVec::new();
    /// vec.try_reserve(4).expect("reserve failed");
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `Err` if allocation fails.
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn try_reserve(&mut self, additional: usize) -> Result<(), TryReserveError> {
        self.inner.try_reserve(additional)
    }

    /// Returns the number of elements.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the value remains with its source.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn len(&self) -> usize {
        self.inner.len()
    }

    /// Whether the collection is empty.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let vec: RuntimeVec<i32> = RuntimeVec::new();
    /// assert!(vec.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the value remains with its source.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    /// Adds an element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn push(&mut self, value: T) {
        self.inner.push(value);
    }

    /// Removes and returns the last element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.pop(), Some(1));
    /// assert!(vec.is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller takes ownership of the returned element.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn pop(&mut self) -> Option<T> {
        self.inner.pop()
    }

    /// Reserves additional capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec: RuntimeVec<i32> = RuntimeVec::new();
    /// vec.reserve(4);
    /// ```
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn reserve(&mut self, additional: usize) {
        self.inner.reserve(additional);
    }

    /// Shrinks the inner buffer.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::with_capacity(16);
    /// vec.push(1);
    /// vec.shrink_to_fit();
    /// ```
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn shrink_to_fit(&mut self) {
        self.inner.shrink_to_fit();
    }

    /// Borrows the contents as a slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.as_slice(), &[1]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned slice borrows the existing buffer.
    /// - The returned reference borrows from `self`.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn as_slice(&self) -> &[T] {
        &self.inner
    }

    /// Borrows the contents as a mutable slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// vec.as_mut_slice()[0] = 2;
    /// assert_eq!(vec.as_slice(), &[2]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned reference borrows the existing buffer.
    /// - The returned reference borrows from `self`.
    /// - The mutable borrow is exclusive for its lifetime.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        &mut self.inner
    }

    /// Returns an iterator.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// let sum: i32 = vec.iter().copied().sum();
    /// assert_eq!(sum, 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned iterator borrows the vector.
    /// - The returned reference borrows from `self`.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn iter(&self) -> slice::Iter<'_, T> {
        self.inner.iter()
    }

    /// Converts the vector to a persistent `List`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// use reml_runtime::collections::persistent::list::List;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// let list: List<i32> = vec.to_list();
    /// assert_eq!(list.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `List` takes ownership of the elements.
    /// - The elements are retained by the `List`.
    /// - Thread safety for `List<T>` depends on `T: Send + Sync`.
    pub fn to_list(self) -> List<T> {
        List::from_vec(self.inner)
    }

    /// Extracts the inner vector.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let mut vec = RuntimeVec::new();
    /// vec.push(1);
    /// let inner = vec.into_inner();
    /// assert_eq!(inner, vec![1]);
    /// ```
    ///
    /// # Notes
    ///
    /// - Consumes `self` and transfers ownership to the returned `Vec`.
    /// - The elements are retained by the returned `Vec`.
    /// - Thread safety for `Vec<T>` depends on `T: Send + Sync`.
    pub fn into_inner(self) -> Vec<T> {
        self.inner
    }

    /// Builds a vector from any iterator. An out-of-memory error from
    /// `VecCollector::reserve` is propagated through the `Result`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::RuntimeVec;
    /// let vec = RuntimeVec::collect_from([1, 2, 3]).expect("collect failed");
    /// assert_eq!(vec.len(), 3);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `CollectError::OutOfMemory` if allocation fails.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `RuntimeVec`.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `RuntimeVec<T>` depends on `T: Send + Sync`.
    pub fn collect_from<I>(iter: I) -> Result<Self, Box<CollectError>>
    where
        I: IntoIterator<Item = T>,
    {
        let mut collector = VecCollector::create();
        for value in iter {
            collector.push(value).map_err(Box::new)?;
        }
        let (runtime_vec, _) = collector.finish().into_parts();
        Ok(runtime_vec)
    }
}

impl<T> From<Vec<T>> for RuntimeVec<T> {
    fn from(value: Vec<T>) -> Self {
        Self { inner: value }
    }
}

impl<T> From<RuntimeVec<T>> for Vec<T> {
    fn from(value: RuntimeVec<T>) -> Self {
        value.inner
    }
}

impl<T> FromIterator<T> for RuntimeVec<T> {
    fn from_iter<I: IntoIterator<Item = T>>(iter: I) -> Self {
        Self::collect_from(iter)
            .unwrap_or_else(|err| panic!("RuntimeVec::collect_from unexpectedly failed: {err:?}"))
    }
}

/// Vector wrapper with effect tracking.
///
/// Records mutations and allocations in an `EffectSet` for use in audit
/// metrics.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::mutable::EffectfulVec;
/// let mut vec = EffectfulVec::new();
/// vec.push(1);
/// assert!(vec.effects().mutating);
/// ```
///
/// # Notes
///
/// - The caller owns the returned `EffectfulVec`.
/// - The borrow is tied to the lifetime of the `EffectfulVec`.
/// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
#[derive(Clone, Debug)]
pub struct EffectfulVec<T> {
    /// Inner vector.
    core: RuntimeVec<T>,
    /// Recorded effects.
    effects: EffectSet,
}

impl<T> EffectfulVec<T> {
    /// Creates an instance.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let vec: EffectfulVec<i32> = EffectfulVec::new();
    /// assert!(vec.as_slice().is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `EffectfulVec`.
    /// - The borrow is tied to the lifetime of the `EffectfulVec`.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn new() -> Self {
        let mut effects = EffectSet::PURE;
        effects.mark_mut();
        Self {
            core: RuntimeVec::new(),
            effects,
        }
    }

    /// Creates a vector with the requested capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let vec: EffectfulVec<i32> = EffectfulVec::with_capacity(4);
    /// assert!(vec.as_slice().is_empty());
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `EffectfulVec`.
    /// - The borrow is tied to the lifetime of the `EffectfulVec`.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn with_capacity(capacity: usize) -> Self {
        let mut effects = EffectSet::PURE;
        if capacity > 0 {
            effects.mark_mut();
            effects.mark_mem();
            effects.record_mem_bytes(RuntimeVec::<T>::bytes_for(capacity));
        }
        Self {
            core: RuntimeVec::with_capacity(capacity),
            effects,
        }
    }

    /// Wraps a `RuntimeVec`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::{RuntimeVec, EffectfulVec};
    /// let mut core = RuntimeVec::new();
    /// core.push(1);
    /// let vec = EffectfulVec::from_runtime(core);
    /// assert_eq!(vec.as_slice(), &[1]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `EffectfulVec` takes ownership of `core`.
    /// - The elements are retained by the `EffectfulVec`.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn from_runtime(core: RuntimeVec<T>) -> Self {
        let mut effects = EffectSet::PURE;
        if !core.is_empty() {
            effects.mark_mut();
            effects.mark_mem();
            effects.record_mem_bytes(RuntimeVec::<T>::bytes_for(core.len()));
        }
        Self { core, effects }
    }

    /// Builds a vector by collecting an iterator.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let vec = EffectfulVec::collect_from([1, 2]).expect("collect failed");
    /// assert_eq!(vec.as_slice(), &[1, 2]);
    /// ```
    ///
    /// # Errors
    ///
    /// Returns `CollectError::OutOfMemory` if allocation fails.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `EffectfulVec`.
    /// - The borrow is tied to the lifetime of the `EffectfulVec`.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn collect_from<I>(iter: I) -> Result<Self, Box<CollectError>>
    where
        I: IntoIterator<Item = T>,
    {
        Ok(Self::from_runtime(RuntimeVec::collect_from(iter)?))
    }

    /// Returns the current effect labels.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// assert!(vec.effects().mutating);
    /// assert!(!vec.effects().mem);
    /// vec.push(1);
    /// assert!(vec.effects().mutating);
    /// ```
    ///
    /// # Notes
    ///
    /// - Ownership of the value remains with its source.
    /// - The borrow lasts for the duration of the call.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn effects(&self) -> EffectLabels {
        self.effects.to_labels()
    }

    /// Adds an element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.as_slice(), &[1]);
    /// ```
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Records a mutation effect.
    pub fn push(&mut self, value: T) {
        self.core.push(value);
        self.effects.mark_mut();
    }

    /// Removes and returns an element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.pop(), Some(1));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller takes ownership of the returned element.
    /// - The borrow lasts for the duration of the call.
    /// - Records a mutation effect only when an element is removed.
    pub fn pop(&mut self) -> Option<T> {
        let popped = self.core.pop();
        if popped.is_some() {
            self.effects.mark_mut();
        }
        popped
    }

    /// Reserves additional capacity.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec: EffectfulVec<i32> = EffectfulVec::new();
    /// vec.reserve(4);
    /// ```
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Records mutation and memory effects.
    pub fn reserve(&mut self, additional: usize) {
        if additional == 0 {
            return;
        }
        self.core.reserve(additional);
        self.effects.mark_mut();
        self.effects.mark_mem();
        self.effects
            .record_mem_bytes(RuntimeVec::<T>::bytes_for(additional));
    }

    /// Shrinks the buffer.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::with_capacity(8);
    /// vec.push(1);
    /// vec.shrink_to_fit();
    /// ```
    ///
    /// # Notes
    ///
    /// - Mutably borrows `self` for the call.
    /// - The borrow lasts for the duration of the call.
    /// - Records mutation and memory effects.
    pub fn shrink_to_fit(&mut self) {
        self.core.shrink_to_fit();
        self.effects.mark_mut();
        self.effects.mark_mem();
    }

    /// Borrows the buffer as a read-only slice.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// vec.push(1);
    /// assert_eq!(vec.as_slice(), &[1]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The slice borrows the existing buffer.
    /// - The returned reference borrows from `self`.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn as_slice(&self) -> &[T] {
        self.core.as_slice()
    }

    /// Returns an iterator.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// vec.push(1);
    /// let sum: i32 = vec.iter().copied().sum();
    /// assert_eq!(sum, 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned iterator borrows the vector.
    /// - The returned reference borrows from `self`.
    /// - Thread safety for `EffectfulVec<T>` depends on `T: Send + Sync`.
    pub fn iter(&self) -> slice::Iter<'_, T> {
        self.core.iter()
    }

    /// Copies the elements into a persistent list.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// vec.push(1);
    /// let list = vec.to_list();
    /// assert_eq!(list.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - The new list receives its own elements through `Clone`.
    /// - The elements are retained by the returned `List`.
    /// - Records a memory effect.
    pub fn to_list(&mut self) -> List<T>
    where
        T: Clone,
    {
        self.effects.mark_mem();
        self.effects
            .record_mem_bytes(RuntimeVec::<T>::bytes_for(self.core.len()));
        List::of_iter(self.core.iter().cloned())
    }

    /// Extracts the inner `RuntimeVec` and effect set.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulVec;
    /// let mut vec = EffectfulVec::new();
    /// vec.push(1);
    /// let (core, effects) = vec.into_parts();
    /// assert_eq!(core.len(), 1);
    /// assert!(effects.to_labels().mutating);
    /// ```
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns owned `RuntimeVec` and `EffectSet` values.
    /// - Each returned value has its own lifetime.
    /// - The `EffectSet` owns its internal state.
    pub fn into_parts(self) -> (RuntimeVec<T>, EffectSet) {
        (self.core, self.effects)
    }
}

impl<T> Default for EffectfulVec<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::{EffectfulVec, RuntimeVec};

    #[test]
    fn effectful_vec_new_marks_mut_only() {
        let vec: EffectfulVec<i32> = EffectfulVec::new();
        let labels = vec.effects();
        assert!(labels.mutating, "Vec.new は effect {{write}} を記録する");
        assert!(!labels.mem, "Vec.new は effect {{mem}} を記録しない");
    }

    #[test]
    fn effectful_vec_push_keeps_mem_off() {
        let mut vec: EffectfulVec<i32> = EffectfulVec::new();
        vec.push(1);
        let labels = vec.effects();
        assert!(labels.mutating, "Vec.push は effect {{write}} を維持する");
        assert!(!labels.mem, "Vec.push は effect {{mem}} を追加しない");
    }

    #[test]
    fn effectful_vec_shrink_to_fit_marks_mem() {
        let mut vec: EffectfulVec<i32> = EffectfulVec::from_runtime(RuntimeVec::new());
        vec.shrink_to_fit();
        let labels = vec.effects();
        assert!(
            labels.mutating,
            "Vec.shrink_to_fit は effect {{write}} を記録する"
        );
        assert!(labels.mem, "Vec.shrink_to_fit は effect {{mem}} を記録する");
    }
}
