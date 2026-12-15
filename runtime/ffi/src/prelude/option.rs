//! Implementation of the Reml `Option` type.
//!
//! Specification `docs/spec/3-1-core-prelude-iteration.md`, section 2.1.
//! Provides operations like `std::option::Option` and implements the Reml [`Try`] contract.
//! The canonical access path is `reml_runtime_ffi::prelude`.

use super::{
    never::Never,
    result::Result,
    try_support::{ControlFlow, Try},
};

/// Option-compatible type for the Reml core prelude.
#[must_use = "Option の戻り値を無視すると失敗を見逃します"]
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Option<T> {
    /// Contains a value.
    Some(T),
    /// No value is present.
    None,
}

impl<T> Option<T> {
    /// Returns whether this is `Some`.
    #[inline]
    pub const fn is_some(&self) -> bool {
        matches!(self, Self::Some(_))
    }

    /// Returns whether this is `None`.
    #[inline]
    pub const fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    /// Maps the value and returns a new `Option`.
    #[inline]
    #[must_use = "map の結果を無視すると計算が消失します"]
    pub fn map<U, F>(self, f: F) -> Option<U>
    where
        F: FnOnce(T) -> U,
    {
        match self {
            Self::Some(value) => Option::Some(f(value)),
            Self::None => Option::None,
        }
    }

    /// Chains an `Option` computation (flat map).
    ///
    /// # Notes
    ///
    /// Evaluates `f` once for `Some` and propagates `None` unchanged.
    #[inline]
    #[must_use = "and_then の結果を無視すると副作用が起きません"]
    pub fn and_then<U, F>(self, f: F) -> Option<U>
    where
        F: FnOnce(T) -> Option<U>,
    {
        match self {
            Self::Some(value) => f(value),
            Self::None => Option::None,
        }
    }

    /// Converts an `Option` to a `Result`.
    ///
    /// # Notes
    ///
    /// Evaluates `err` lazily, only for `None`.
    #[inline]
    #[must_use = "ok_or の結果を使わない場合は失敗理由が捨てられます"]
    pub fn ok_or<E, F>(self, err: F) -> Result<T, E>
    where
        F: FnOnce() -> E,
    {
        match self {
            Self::Some(value) => Result::Ok(value),
            Self::None => Result::Err(err()),
        }
    }

    /// Returns the default for `None`.
    #[inline]
    pub fn unwrap_or(self, default: T) -> T {
        match self {
            Self::Some(value) => value,
            Self::None => default,
        }
    }

    /// Evaluates and returns the default lazily for `None`.
    #[inline]
    pub fn unwrap_or_else<F>(self, default: F) -> T
    where
        F: FnOnce() -> T,
    {
        match self {
            Self::Some(value) => value,
            Self::None => default(),
        }
    }

    /// Evaluates exactly one function, according to whether this is `Some` or `None`.
    ///
    /// # Notes
    ///
    /// Returns the selected branch's result without running the other branch.
    #[inline]
    pub fn r#match<R, FS, FN>(self, some: FS, none: FN) -> R
    where
        FS: FnOnce(T) -> R,
        FN: FnOnce() -> R,
    {
        match self {
            Self::Some(value) => some(value),
            Self::None => none(),
        }
    }

    /// Observes the `Some` value and returns the original `Option` unchanged.
    ///
    /// # Notes
    ///
    /// Passes the value by reference and skips `f` for `None`.
    #[inline]
    #[must_use = "tap_some の戻り値を無視すると後続パイプが失われます"]
    pub fn tap_some<F>(self, f: F) -> Self
    where
        F: FnOnce(&T),
    {
        if let Self::Some(ref value) = self {
            f(value);
        }
        self
    }

    /// Returns the `Some` value or panics with a build-specific diagnostic for `None`.
    ///
    /// # Panics
    ///
    /// Panics if `self` is `None`.
    #[inline]
    #[track_caller]
    pub fn expect(self, message: &str) -> T {
        match self {
            Self::Some(value) => value,
            Self::None => panic_option_expect(message),
        }
    }
}

#[cold]
#[inline(never)]
/// Builds the panic message for `Option::expect` and panics.
fn panic_option_expect(message: &str) -> ! {
    #[cfg(debug_assertions)]
    panic!("Reml Option.expect が None を検出: {message}");
    #[cfg(not(debug_assertions))]
    panic!("Reml Option.expect (release) が None を検出: {message}");
}

impl<T> Try for Option<T> {
    type Output = T;
    type Residual = Option<Never>;

    #[inline]
    /// Wraps the successful value in `Some`.
    fn from_output(output: Self::Output) -> Self {
        Self::Some(output)
    }

    #[inline]
    /// Continues with the `Some` value or breaks with `None` as the residual.
    fn branch(self) -> ControlFlow<Self::Residual, Self::Output> {
        match self {
            Self::Some(value) => ControlFlow::Continue(value),
            Self::None => ControlFlow::Break(Option::None),
        }
    }
}
