//! Shared mutable references provided by `Ref` and its effect-tracking wrapper, `EffectfulRef`.
//!
//! Provides a common `RwLock`-based borrowing API for runtime use.
//! `EffectfulRef` tracks the `mem`, `write`, and `rc` effects for reference operations.

use std::{
    cell::Cell as EffectCell,
    error::Error,
    fmt,
    mem::ManuallyDrop,
    ops::{Deref, DerefMut},
    ptr,
    sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard, TryLockError},
};

use once_cell::sync::OnceCell;

#[cfg(feature = "prelude")]
use crate::prelude::iter::{EffectLabels, EffectSet};
#[cfg(not(feature = "prelude"))]
use crate::prelude::iter::{EffectLabels, EffectSet};
use crate::{
    capability::registry::{CapabilityError, CapabilityRegistry},
    stage::{StageId, StageRequirement},
};

/// Capability name required by `EffectfulRef`.
const CORE_COLLECTIONS_REF_CAPABILITY: &str = "collections.ref";
/// Stage requirement for `collections.ref`.
const REF_STAGE_REQUIREMENT: StageRequirement = StageRequirement::Exact(StageId::Stable);
/// Effect tags required by `collections.ref`.
const REF_REQUIRED_EFFECTS: [&str; 3] = ["mem", "write", "rc"];
/// Cell caching the capability validation result for reuse.
static REF_CAPABILITY_STAGE: OnceCell<Result<StageId, CapabilityError>> = OnceCell::new();

/// Checks the stage requirement for `collections.ref` and caches the result.
fn ensure_ref_capability_stage() -> Result<StageId, CapabilityError> {
    REF_CAPABILITY_STAGE
        .get_or_init(|| {
            let registry = CapabilityRegistry::registry();
            let required_effects = REF_REQUIRED_EFFECTS
                .iter()
                .map(|tag| tag.to_string())
                .collect::<Vec<_>>();
            registry.verify_capability_stage(
                CORE_COLLECTIONS_REF_CAPABILITY,
                REF_STAGE_REQUIREMENT,
                &required_effects,
            )
        })
        .clone()
}

/// Checks the capability required to create an `EffectfulRef`.
fn ensure_ref_capability() -> Result<(), BorrowError> {
    ensure_ref_capability_stage()
        .map(|_| ())
        .map_err(Into::into)
}

/// Internal container for the value held by `Ref`.
struct RefInner<T> {
    /// Read-write lock protecting the stored value.
    value: RwLock<T>,
}

impl<T> RefInner<T> {
    /// Creates the internal container from an initial value.
    fn new(value: T) -> Self {
        Self {
            value: RwLock::new(value),
        }
    }
}

/// Handle to a shared reference.
pub struct Ref<T> {
    /// Internal container under shared ownership.
    inner: Arc<RefInner<T>>,
}

impl<T> Clone for Ref<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<T> Ref<T> {
    /// Creates a `Ref`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::collections::mutable::r#ref::Ref;
    ///
    /// let handle = Ref::new(10);
    /// assert_eq!(*handle.borrow().expect("borrow failed"), 10);
    /// ```
    pub fn new(value: T) -> Self {
        Self {
            inner: Arc::new(RefInner::new(value)),
        }
    }

    /// Acquires a shared read borrow.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError::Poisoned`] if the lock is poisoned.
    ///
    /// # Notes
    ///
    /// - The returned [`RefGuard`] provides read-only access while the borrow is held.
    /// - Access to the value is tied to the guard; dropping it releases the borrow.
    pub fn borrow(&self) -> Result<RefGuard<'_, T>, BorrowError> {
        match self.inner.value.read() {
            Ok(guard) => Ok(RefGuard { guard }),
            Err(_) => Err(BorrowError::Poisoned("Ref::borrow")),
        }
    }

    /// Acquires an exclusive borrow.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError::Poisoned`] if the lock is poisoned.
    ///
    /// # Notes
    ///
    /// - The returned [`RefMutGuard`] provides exclusive write access while the borrow is held.
    /// - Other read and write borrows wait while the guard is held.
    pub fn borrow_mut(&self) -> Result<RefMutGuard<'_, T>, BorrowError> {
        match self.inner.value.write() {
            Ok(guard) => Ok(RefMutGuard { guard }),
            Err(_) => Err(BorrowError::Poisoned("Ref::borrow_mut")),
        }
    }

    /// Attempts to acquire an exclusive borrow without waiting.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError::Poisoned`] if the lock is poisoned.
    ///
    /// # Notes
    ///
    /// - Returns `Ok(Some(_))` if it acquires the lock.
    /// - Returns `Ok(None)` if another borrow holds the lock.
    pub fn try_borrow_mut(&self) -> Result<Option<RefMutGuard<'_, T>>, BorrowError> {
        match self.inner.value.try_write() {
            Ok(guard) => Ok(Some(RefMutGuard { guard })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Poisoned(_)) => Err(BorrowError::Poisoned("Ref::try_borrow_mut")),
        }
    }

    /// Returns the reference count.
    ///
    /// Exposes `Arc::strong_count` for audits and tests.
    pub fn strong_count(&self) -> usize {
        Arc::strong_count(&self.inner)
    }

    /// Consumes the reference and extracts the value if uniquely owned.
    ///
    /// # Errors
    ///
    /// - Returns [`BorrowError::BorrowConflict`] if another reference remains.
    /// - Returns [`BorrowError::Poisoned`] if the lock is poisoned.
    pub fn into_inner(self) -> Result<T, BorrowError> {
        match Arc::try_unwrap(self.inner) {
            Ok(inner) => match inner.value.into_inner() {
                Ok(value) => Ok(value),
                Err(_) => Err(BorrowError::Poisoned("Ref::into_inner")),
            },
            Err(_) => Err(BorrowError::BorrowConflict("Ref::into_inner")),
        }
    }
}

impl<T> fmt::Debug for Ref<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Ref")
            .field("strong_count", &self.strong_count())
            .finish()
    }
}

/// Read guard.
pub struct RefGuard<'a, T> {
    /// `RwLock` guard holding a shared read borrow.
    guard: RwLockReadGuard<'a, T>,
}

impl<'a, T> Deref for RefGuard<'a, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

/// Exclusive guard.
pub struct RefMutGuard<'a, T> {
    /// `RwLock` guard holding an exclusive write borrow.
    guard: RwLockWriteGuard<'a, T>,
}

impl<'a, T> Deref for RefMutGuard<'a, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<'a, T> DerefMut for RefMutGuard<'a, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

/// Error from a failed borrow.
#[derive(Debug)]
pub enum BorrowError {
    /// The lock was poisoned.
    Poisoned(&'static str),
    /// The borrow could not acquire exclusive access.
    BorrowConflict(&'static str),
    /// Capability validation failed.
    CapabilityDenied(CapabilityError),
}

impl fmt::Display for BorrowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Poisoned(op) => write!(f, "{op} lock poisoned"),
            Self::BorrowConflict(op) => write!(f, "{op} borrow conflict"),
            Self::CapabilityDenied(err) => write!(f, "{err}"),
        }
    }
}

impl Error for BorrowError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::CapabilityDenied(err) => Some(err),
            _ => None,
        }
    }
}

impl From<CapabilityError> for BorrowError {
    fn from(value: CapabilityError) -> Self {
        BorrowError::CapabilityDenied(value)
    }
}

/// Shared reference with effect tracking.
pub struct EffectfulRef<T> {
    /// Shared handle for accessing the value.
    handle: Ref<T>,
    /// Cell recording the effects of reference operations.
    effects: EffectCell<EffectSet>,
}

impl<T> EffectfulRef<T> {
    /// Creates a handle.
    ///
    /// Panics if capability validation fails. Use [`EffectfulRef::try_new`]
    /// to handle validation errors as values.
    ///
    /// # Panics
    ///
    /// Panics if validation of the `collections.ref` capability fails.
    pub fn new(value: T) -> Self {
        Self::try_new(value).expect("collections.ref capability verification failed")
    }

    /// Validates the capability and creates a handle.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError::CapabilityDenied`] when the
    /// `collections.ref` capability requirements are unmet.
    pub fn try_new(value: T) -> Result<Self, BorrowError> {
        ensure_ref_capability()?;
        Ok(Self {
            handle: Ref::new(value),
            effects: EffectCell::new(EffectSet::PURE),
        })
    }

    /// Shared helper for updating the effect set.
    fn with_effects(&self, update: impl FnOnce(&mut EffectSet)) {
        let mut effects = self.effects.get();
        update(&mut effects);
        self.effects.set(effects);
    }

    /// Records effects of a clone operation.
    fn record_clone(&self) {
        self.with_effects(|effects| {
            effects.mark_mem();
            effects.mark_rc();
        });
    }

    /// Records reference-counting effects.
    fn record_rc(&self) {
        self.with_effects(|effects| {
            effects.mark_rc();
        });
    }

    /// Records effects of a mutable borrow.
    fn record_mut(&self) {
        self.with_effects(|effects| {
            effects.mark_mut();
            effects.mark_rc();
        });
    }

    /// Acquires a read guard.
    ///
    /// # Errors
    ///
    /// Returns the same [`BorrowError`] as [`Ref::borrow`] if borrowing fails.
    pub fn borrow(&self) -> Result<RefGuard<'_, T>, BorrowError> {
        let guard = self.handle.borrow()?;
        self.record_rc();
        Ok(guard)
    }

    /// Acquires an exclusive guard and records the effects.
    ///
    /// # Errors
    ///
    /// Returns the same [`BorrowError`] as [`Ref::borrow_mut`] if borrowing fails.
    pub fn borrow_mut(&self) -> Result<RefMutGuard<'_, T>, BorrowError> {
        let guard = self.handle.borrow_mut()?;
        self.record_mut();
        Ok(guard)
    }

    /// Attempts to acquire an exclusive borrow without waiting.
    ///
    /// # Errors
    ///
    /// Returns the same [`BorrowError`] as [`Ref::try_borrow_mut`] if borrowing fails.
    pub fn try_borrow_mut(&self) -> Result<Option<RefMutGuard<'_, T>>, BorrowError> {
        match self.handle.try_borrow_mut()? {
            Some(guard) => {
                self.record_mut();
                Ok(Some(guard))
            }
            None => Ok(None),
        }
    }

    /// Returns the effect labels.
    ///
    /// The result is a snapshot of the effects recorded so far.
    pub fn effect_labels(&self) -> EffectLabels {
        self.effects.get().to_labels()
    }

    /// Extracts the inner `Ref`.
    ///
    /// Consumes the `EffectfulRef` and returns its shared handle and accumulated effects.
    pub fn into_parts(self) -> (Ref<T>, EffectSet) {
        let this = ManuallyDrop::new(self);
        let handle = unsafe { ptr::read(&this.handle) };
        let effects = unsafe { ptr::read(&this.effects) };
        (handle, effects.into_inner())
    }

    /// Extracts the value if uniquely owned.
    ///
    /// # Errors
    ///
    /// Returns the same [`BorrowError`] as [`Ref::into_inner`] if the value cannot be extracted.
    pub fn into_inner(self) -> Result<T, BorrowError> {
        let this = ManuallyDrop::new(self);
        let handle = unsafe { ptr::read(&this.handle) };
        handle.into_inner()
    }
}

impl<T> Clone for EffectfulRef<T> {
    /// Clones the shared handle and carries over the effect state at the time of cloning.
    fn clone(&self) -> Self {
        self.record_clone();
        Self {
            handle: self.handle.clone(),
            effects: EffectCell::new(self.effects.get()),
        }
    }
}

impl<T> Drop for EffectfulRef<T> {
    /// Records a reference-count release effect on drop.
    fn drop(&mut self) {
        self.with_effects(|effects| effects.release_rc());
    }
}

#[cfg(test)]
mod tests {
    use std::panic::{self, AssertUnwindSafe};

    use super::{BorrowError, EffectfulRef, Ref};

    fn poison_ref<T: Send + 'static>(handle: &Ref<T>) {
        let previous_hook = panic::take_hook();
        panic::set_hook(Box::new(|_| {}));
        let result = panic::catch_unwind(AssertUnwindSafe(|| {
            let _guard = handle
                .inner
                .value
                .write()
                .expect("write lock should be available before poison");
            panic!("poison std.collections.ref test lock");
        }));
        panic::set_hook(previous_hook);
        assert!(result.is_err(), "poison helper should catch the panic");
    }

    #[test]
    fn std_collections_extension_lane_ref_root() {
        let handle = Ref::new(20_i64);
        assert_eq!(handle.strong_count(), 1);

        let shared = handle.clone();
        assert_eq!(shared.strong_count(), 2);
        assert_eq!(*shared.borrow().expect("borrow should succeed"), 20_i64);

        {
            let mut guard = shared.borrow_mut().expect("borrow_mut should succeed");
            *guard = 22_i64;
        }

        assert_eq!(*handle.borrow().expect("borrow should succeed"), 22_i64);
        assert!(handle
            .try_borrow_mut()
            .expect("try_borrow_mut should succeed")
            .is_some());
    }

    #[test]
    fn effectful_ref_records_rc_and_mut_effects() {
        let handle = EffectfulRef::try_new(30_i64).expect("capability should be available");
        let clone = handle.clone();

        assert_eq!(*clone.borrow().expect("borrow should succeed"), 30_i64);
        {
            let mut guard = clone.borrow_mut().expect("borrow_mut should succeed");
            *guard = 33_i64;
        }

        let labels = clone.effect_labels();
        assert!(labels.rc, "Ref.clone / borrow は effect {{rc}} を記録する");
        assert!(
            labels.mutating,
            "Ref.borrow_mut は effect {{write}} を記録する"
        );
    }

    #[test]
    fn collections_ref_borrow_conflict_diagnostics_are_classified() {
        let handle = Ref::new(41_i64);
        let shared = handle.clone();

        let err = match handle.into_inner() {
            Ok(value) => panic!("into_inner should fail while another owner exists: {value}"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "Ref::into_inner borrow conflict");
        match err {
            BorrowError::BorrowConflict(op) => assert_eq!(op, "Ref::into_inner"),
            other => panic!("expected BorrowConflict, got {other:?}"),
        }

        let err = match shared.clone().into_inner() {
            Ok(value) => {
                panic!("into_inner should keep reporting conflict while shared exists: {value}")
            }
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "Ref::into_inner borrow conflict");
    }

    #[test]
    fn collections_ref_poisoned_diagnostics_are_classified() {
        let borrow_handle = Ref::new(51_i64);
        poison_ref(&borrow_handle);
        let err = match borrow_handle.borrow() {
            Ok(_) => panic!("borrow should report poisoned lock"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "Ref::borrow lock poisoned");
        match err {
            BorrowError::Poisoned(op) => assert_eq!(op, "Ref::borrow"),
            other => panic!("expected Poisoned from borrow, got {other:?}"),
        }

        let borrow_mut_handle = Ref::new(52_i64);
        poison_ref(&borrow_mut_handle);
        let err = match borrow_mut_handle.borrow_mut() {
            Ok(_) => panic!("borrow_mut should report poisoned lock"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "Ref::borrow_mut lock poisoned");
        match err {
            BorrowError::Poisoned(op) => assert_eq!(op, "Ref::borrow_mut"),
            other => panic!("expected Poisoned from borrow_mut, got {other:?}"),
        }

        let try_borrow_mut_handle = Ref::new(53_i64);
        poison_ref(&try_borrow_mut_handle);
        let err = match try_borrow_mut_handle.try_borrow_mut() {
            Ok(_) => panic!("try_borrow_mut should report poisoned lock"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "Ref::try_borrow_mut lock poisoned");
        match err {
            BorrowError::Poisoned(op) => assert_eq!(op, "Ref::try_borrow_mut"),
            other => panic!("expected Poisoned from try_borrow_mut, got {other:?}"),
        }

        let into_inner_handle = Ref::new(54_i64);
        poison_ref(&into_inner_handle);
        let err = match into_inner_handle.into_inner() {
            Ok(value) => panic!("into_inner should report poisoned lock: {value}"),
            Err(err) => err,
        };
        assert_eq!(err.to_string(), "Ref::into_inner lock poisoned");
        match err {
            BorrowError::Poisoned(op) => assert_eq!(op, "Ref::into_inner"),
            other => panic!("expected Poisoned from into_inner, got {other:?}"),
        }
    }
}
