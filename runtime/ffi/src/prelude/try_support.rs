//! Foundation of the Reml `Try` trait.
//!
//! The Reml contract is independent of `core::ops::Try`. WBS 2.1b covers
//! integration with `Option` and `Result`.
//! Implementations use [`Try::branch`] to signal short-circuiting, and callers use
//! [`ControlFlow`] to decide whether to continue or break.
//! The canonical access path is `reml_runtime_ffi::prelude`.

/// Contract for Reml's `try` notation.
///
/// `from_output` wraps a successful value and `branch` determines whether to short-circuit.
pub trait Try {
    /// Value produced on success.
    type Output;
    /// Residual retained on error.
    type Residual;

    /// Constructs a `Try` value from a successful output.
    fn from_output(output: Self::Output) -> Self;

    /// Branches from `Self` into either a residual or a successful output.
    fn branch(self) -> ControlFlow<Self::Residual, Self::Output>;
}

/// Branch outcome similar to `std::ops::ControlFlow`.
///
/// `B` is the residual when breaking, and `C` is the value when continuing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlFlow<B, C> {
    /// Breaks with a failure.
    Break(B),
    /// Continues with a successful value.
    Continue(C),
}

/// Additional metadata attached when running `Try`.
///
/// The `provenance` field primarily stores audit and diagnostic correlation keys.
#[derive(Default, Debug)]
pub struct TryContext {
    /// Holds specification references or diagnostic keys.
    pub provenance: Option<&'static str>,
}
