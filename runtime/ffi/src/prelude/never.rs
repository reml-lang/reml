//! The uninhabited `Never` type for diverging computations.
//!
//! Specification `docs/spec/3-1-core-prelude-iteration.md`, section 2.1.
//! Represents unreachable branches in the type system and appears in diverging paths such as `Try` residuals.

/// Zero-sized type with no possible values.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Never {}

impl Never {
    /// Propagates divergence when expanding a `match`.
    ///
    /// The function cannot return because it cannot receive a value of type `Never`.
    pub fn absurd(self) -> ! {
        match self {}
    }
}
