//! Mutable cells implemented by `Cell` and `EffectfulCell`.
//!
//! Provides low-cost reads and writes for `Copy` values. `EffectfulCell`
//! tracks effect labels for mutations so they can be audited.

use std::cell::{Cell as EffectCell, UnsafeCell};
use std::fmt;

#[cfg(feature = "prelude")]
use crate::prelude::collectors::CollectorEffectMarkers;
#[cfg(not(feature = "prelude"))]
use crate::prelude::collectors::CollectorEffectMarkers;
#[cfg(feature = "prelude")]
use crate::prelude::iter::{EffectLabels, EffectSet};
#[cfg(not(feature = "prelude"))]
use crate::prelude::iter::{EffectLabels, EffectSet};

/// Lightweight container providing interior mutability.
pub struct Cell<T: Copy> {
    /// Value stored in an `UnsafeCell`.
    inner: UnsafeCell<T>,
}

impl<T: Copy> Cell<T> {
    /// Creates a `Cell`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Cell;
    ///
    /// let cell = Cell::new(1_u32);
    /// assert_eq!(cell.get(), 1);
    /// ```
    pub fn new(value: T) -> Self {
        Self {
            inner: UnsafeCell::new(value),
        }
    }

    /// Reads the stored value.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned copy.
    /// - The copy can be used independently of `self`.
    /// - A `Cell<T>` can be sent to another thread when `T` is `Send`.
    ///   Concurrent access through shared references is unsynchronized, so it is not `Sync`.
    pub fn get(&self) -> T {
        // The `Copy` bound allows the value to be read safely.
        unsafe { *self.inner.get() }
    }

    /// Replaces the stored value.
    ///
    /// # Notes
    ///
    /// - The `Cell` stores a copy of `value`.
    /// - There is no borrow of the input after the call.
    /// - The same instance must not be shared across threads.
    pub fn set(&self, value: T) {
        unsafe {
            *self.inner.get() = value;
        }
    }

    /// Replaces the value and returns the previous value.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::Cell;
    ///
    /// let cell = Cell::new(10_i32);
    /// let old = cell.replace(20);
    /// assert_eq!(old, 10);
    /// assert_eq!(cell.get(), 20);
    /// ```
    pub fn replace(&self, value: T) -> T {
        let old = self.get();
        self.set(value);
        old
    }

    /// Extracts the stored value.
    ///
    /// Consumes `self` and returns its value.
    pub fn into_inner(self) -> T {
        self.inner.into_inner()
    }
}

impl<T: Copy + Default> Default for Cell<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: Copy> fmt::Debug for Cell<T>
where
    T: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cell").field("value", &self.get()).finish()
    }
}

unsafe impl<T: Copy + Send> Send for Cell<T> {}

/// `Cell` with effect tracking.
pub struct EffectfulCell<T: Copy> {
    /// Mutable cell containing the value.
    cell: Cell<T>,
    /// Effects recorded for cell operations.
    effects: EffectCell<EffectSet>,
}

impl<T: Copy> EffectfulCell<T> {
    /// Creates an `EffectfulCell`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::EffectfulCell;
    ///
    /// let cell = EffectfulCell::new(7_u8);
    /// assert_eq!(cell.get(), 7);
    /// ```
    pub fn new(value: T) -> Self {
        Self {
            cell: Cell::new(value),
            effects: EffectCell::new(EffectSet::PURE),
        }
    }

    /// Reads the stored value.
    ///
    /// Reads leave the effect set unchanged.
    pub fn get(&self) -> T {
        self.cell.get()
    }

    /// Records a cell mutation in the effect set.
    fn record_cell_effect(&self) {
        let mut effects = self.effects.get();
        effects.mark_mut();
        effects.mark_cell();
        self.effects.set(effects);
    }

    /// Sets the value and records the effects.
    ///
    /// # Notes
    ///
    /// - The inner `Cell` stores a copy of `value`.
    /// - There is no borrow of the input after the call.
    /// - Adds the `write` and `cell` effect tags.
    pub fn set(&self, value: T) {
        self.record_cell_effect();
        self.cell.set(value);
    }

    /// Replaces the value and records the effects.
    ///
    /// # Notes
    ///
    /// - Returns a copy of the previous value.
    /// - Adds the `write` and `cell` effect tags, as `set` does.
    pub fn replace(&self, value: T) -> T {
        self.record_cell_effect();
        self.cell.replace(value)
    }

    /// Returns the effect labels.
    ///
    /// Returns the accumulated effects as labels.
    pub fn effect_labels(&self) -> EffectLabels {
        self.effects.get().to_labels()
    }

    /// Records a cell operation for collector auditing.
    ///
    /// Updates both the effects in `EffectfulCell` and the audit markers in `markers`.
    pub fn record_cell_op(&self, markers: &mut CollectorEffectMarkers) {
        self.record_cell_effect();
        markers.record_cell_op();
    }

    /// Extracts the inner `Cell`.
    ///
    /// # Notes
    ///
    /// - Consumes `self` and returns `(Cell<T>, EffectSet)`.
    /// - The returned `EffectSet` is a snapshot and will no longer be updated by the cell.
    pub fn into_parts(self) -> (Cell<T>, EffectSet) {
        (self.cell, self.effects.into_inner())
    }
}

impl<T: Copy + Default> Default for EffectfulCell<T> {
    fn default() -> Self {
        Self::new(T::default())
    }
}

impl<T: Copy> fmt::Debug for EffectfulCell<T>
where
    T: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("EffectfulCell")
            .field("value", &self.get())
            .field("effects", &self.effects.get())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::{Cell, EffectfulCell};
    use crate::prelude::collectors::CollectorEffectMarkers;

    #[test]
    fn std_collections_extension_lane_cell_root() {
        let cell = Cell::new(10_i64);
        assert_eq!(cell.get(), 10_i64);
        assert_eq!(cell.replace(11_i64), 10_i64);
        assert_eq!(cell.get(), 11_i64);

        cell.set(12_i64);
        assert_eq!(cell.get(), 12_i64);
    }

    #[test]
    fn effectful_cell_records_cell_and_mut_effects() {
        let cell = EffectfulCell::new(1_i64);
        let _ = cell.get();
        cell.set(2_i64);
        let _ = cell.replace(3_i64);

        let labels = cell.effect_labels();
        assert!(
            labels.mutating,
            "Cell.set / replace は effect {{write}} を記録する"
        );
        assert!(
            labels.cell,
            "Cell.set / replace は effect {{cell}} を記録する"
        );
        assert!(!labels.mem, "Cell 操作だけでは effect {{mem}} は不要");
    }

    #[test]
    fn effectful_cell_records_collector_markers() {
        let cell = EffectfulCell::new(5_i64);
        let mut markers = CollectorEffectMarkers::default();
        cell.record_cell_op(&mut markers);

        assert_eq!(markers.cell_mutations, 1);
        let labels = cell.effect_labels();
        assert!(labels.mutating);
        assert!(labels.cell);
    }
}
