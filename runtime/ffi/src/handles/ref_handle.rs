#![cfg(feature = "prelude")]
//! Connects the `collections.ref` capability to the `Ref` handle.

use std::sync::Once;

use crate::{
    capability_handle::CapabilityHandle,
    collections::mutable::{BorrowError, EffectfulRef, Ref, RefGuard, RefMutGuard},
    prelude::iter::{EffectLabels, EffectSet},
    registry::CapabilityRegistry,
    CapabilityDescriptor, CapabilityProvider, StageId,
};

/// Fixed capability ID for Ref operations.
const REF_CAPABILITY_ID: &str = "collections.ref";

/// FFI handle for a `Ref`.
pub struct RefHandle<T> {
    /// Internal `Ref` with effect tracking.
    inner: EffectfulRef<T>,
}

impl<T> RefHandle<T> {
    /// Creates a `Ref` with interior mutability.
    ///
    /// # Panics
    ///
    /// Panics if capability validation fails.
    pub fn new(value: T) -> Self {
        Self::try_new(value).expect("collections.ref capability verification failed")
    }

    /// Creates a `Ref` after validating the capability.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError`] if `EffectfulRef::try_new` fails.
    pub fn try_new(value: T) -> Result<Self, BorrowError> {
        register_ref_capability();
        EffectfulRef::try_new(value).map(|inner| Self { inner })
    }

    /// Acquires a shared borrow.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError`] if the borrowing rules are violated.
    pub fn borrow(&self) -> Result<RefGuard<'_, T>, BorrowError> {
        self.inner.borrow()
    }

    /// Acquires an exclusive borrow.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError`] if an existing borrow conflicts with the request.
    pub fn borrow_mut(&self) -> Result<RefMutGuard<'_, T>, BorrowError> {
        self.inner.borrow_mut()
    }

    /// Attempts to acquire an exclusive borrow.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError`] if validation of the borrow state fails.
    pub fn try_borrow_mut(&self) -> Result<Option<RefMutGuard<'_, T>>, BorrowError> {
        self.inner.try_borrow_mut()
    }

    /// Returns the effect labels.
    pub fn effect_labels(&self) -> EffectLabels {
        self.inner.effect_labels()
    }

    /// Extracts the enclosed `Ref` and `EffectSet`.
    ///
    /// Consumes `self` and returns the owned components.
    pub fn into_parts(self) -> (Ref<T>, EffectSet) {
        self.inner.into_parts()
    }

    /// Takes exclusive ownership of the enclosed value.
    ///
    /// # Errors
    ///
    /// Returns [`BorrowError`] if an existing borrow remains.
    pub fn into_inner(self) -> Result<T, BorrowError> {
        self.inner.into_inner()
    }
}

/// Ensures capability registration when cloning a `RefHandle`.
impl<T> Clone for RefHandle<T> {
    fn clone(&self) -> Self {
        register_ref_capability();
        Self {
            inner: self.inner.clone(),
        }
    }
}

/// Registers the `collections.ref` capability.
///
/// # Notes
///
/// - [`Once`] ensures registration runs only once per process.
/// - Ignores `register` errors such as an existing registration.
pub fn register_ref_capability() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let descriptor = CapabilityDescriptor::new(
            REF_CAPABILITY_ID,
            StageId::Stable,
            vec![String::from("write"), String::from("rc"), String::from("mem")],
            CapabilityProvider::RuntimeComponent {
                name: REF_CAPABILITY_ID.into(),
            },
        );
        let handle = CapabilityHandle::reference(descriptor);
        let _ = CapabilityRegistry::registry().register(handle);
    });
}
