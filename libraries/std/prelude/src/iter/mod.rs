#![allow(dead_code)]

//! `std.collections.iter` facade.
//!
//! Re-exports core iterators, adapters, terminal operations, generators, and FFI witnesses.
//! The private `base_lane` module implements the shared `Iter` behavior.
//! This module declares the implementations and exposes the shared API.

mod base_lane;
mod generators;
#[allow(unused_imports)]
pub use generators::*;
mod adapter_lane;
mod adapters;
mod terminal_lane;
mod try_collect;

pub use base_lane::{
    BufferStrategy, EffectLabels, Iter, IterBufferError, IterError, IterIntoIterator, IterSeed,
    IterState, IterStep, IteratorKind, IteratorStageProfile, IteratorStageSnapshot,
    StageRequirement, StageRequirementDescriptor, TryCollectError,
};

pub(crate) use crate::collections::mutable::RuntimeVec;
#[doc(hidden)]
pub use base_lane::EffectSet;
pub(crate) use base_lane::{IterDriver, IterSource};
