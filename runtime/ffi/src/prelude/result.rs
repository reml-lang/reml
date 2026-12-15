//! Implementation of the Reml `Result` type.
//!
//! Specification `docs/spec/3-1-core-prelude-iteration.md`, section 2.1.
//! Provides operations like `std::result::Result` and implements the Reml [`Try`] contract.
//! The canonical access path is `reml_runtime_ffi::prelude`.

use super::{
    never::Never,
    option::Option,
    try_support::{ControlFlow, Try},
};
use std::fmt::Display;

/// Result-compatible type for the Reml core prelude.
#[must_use = "Result の戻り値を無視すると失敗を見逃します"]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Result<T, E> {
    /// Successful result.
    Ok(T),
    /// Error result.
    Err(E),
}

impl<T, E> Result<T, E> {
    /// Returns whether this is `Ok`.
    #[inline]
    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }

    /// Returns whether this is `Err`.
    #[inline]
    pub const fn is_err(&self) -> bool {
        matches!(self, Self::Err(_))
    }

    /// Maps the successful value.
    #[inline]
    #[must_use = "map の結果を利用しないと変換が失われます"]
    pub fn map<U, F>(self, f: F) -> Result<U, E>
    where
        F: FnOnce(T) -> U,
    {
        match self {
            Self::Ok(value) => Result::Ok(f(value)),
            Self::Err(err) => Result::Err(err),
        }
    }

    /// Maps the error value.
    #[inline]
    #[must_use = "map_err の結果を利用しないと変換が失われます"]
    pub fn map_err<F, O>(self, f: F) -> Result<T, O>
    where
        F: FnOnce(E) -> O,
    {
        match self {
            Self::Ok(value) => Result::Ok(value),
            Self::Err(err) => Result::Err(f(err)),
        }
    }

    /// Chains a successful value into another `Result` computation.
    ///
    /// # Notes
    ///
    /// Evaluates `f` once for `Ok` and propagates `Err` unchanged.
    #[inline]
    #[must_use = "and_then の結果を利用しないと副作用が起きません"]
    pub fn and_then<U, F>(self, f: F) -> Result<U, E>
    where
        F: FnOnce(T) -> Result<U, E>,
    {
        match self {
            Self::Ok(value) => f(value),
            Self::Err(err) => Result::Err(err),
        }
    }

    /// Runs an alternative computation on error.
    ///
    /// # Notes
    ///
    /// Evaluates `f` once for `Err` and returns `Ok` unchanged.
    #[inline]
    #[must_use = "or_else の結果を利用しないと回復処理が無効になります"]
    pub fn or_else<F, O>(self, f: F) -> Result<T, O>
    where
        F: FnOnce(E) -> Result<T, O>,
    {
        match self {
            Self::Ok(value) => Result::Ok(value),
            Self::Err(err) => f(err),
        }
    }

    /// Returns the default on error.
    #[inline]
    pub fn unwrap_or(self, default: T) -> T {
        match self {
            Self::Ok(value) => value,
            Self::Err(_) => default,
        }
    }

    /// Evaluates and returns a fallback lazily on error.
    #[inline]
    pub fn unwrap_or_else<F>(self, default: F) -> T
    where
        F: FnOnce(E) -> T,
    {
        match self {
            Self::Ok(value) => value,
            Self::Err(err) => default(err),
        }
    }

    /// Evaluates exactly one function, according to whether this is `Ok` or `Err`.
    ///
    /// # Notes
    ///
    /// Returns the selected branch's result without running the other branch.
    #[inline]
    pub fn r#match<R, FO, FE>(self, ok: FO, err: FE) -> R
    where
        FO: FnOnce(T) -> R,
        FE: FnOnce(E) -> R,
    {
        match self {
            Self::Ok(value) => ok(value),
            Self::Err(error) => err(error),
        }
    }

    /// Observes the `Ok` value and returns the original `Result` unchanged.
    ///
    /// # Notes
    ///
    /// Passes the value by reference and skips `f` for `Err`.
    #[inline]
    #[must_use = "tap_ok の戻り値を無視すると後続パイプが失われます"]
    pub fn tap_ok<F>(self, f: F) -> Self
    where
        F: FnOnce(&T),
    {
        if let Self::Ok(ref value) = self {
            f(value);
        }
        self
    }

    /// Observes the `Err` value and returns the original `Result` unchanged.
    ///
    /// # Notes
    ///
    /// Passes the value by reference and skips `f` for `Ok`.
    #[inline]
    #[must_use = "tap_err の戻り値を無視すると後続パイプが失われます"]
    pub fn tap_err<F>(self, f: F) -> Self
    where
        F: FnOnce(&E),
    {
        if let Self::Err(ref error) = self {
            f(error);
        }
        self
    }

    /// Returns the successful value or panics with a build-specific diagnostic on error.
    ///
    /// # Panics
    ///
    /// Panics if `self` is `Err`.
    #[inline]
    #[track_caller]
    pub fn expect(self, message: &str) -> T
    where
        E: Display,
    {
        match self {
            Self::Ok(value) => value,
            Self::Err(err) => panic_result_expect(message, err),
        }
    }

    /// Converts `Result` to `Option`, discarding the error.
    #[inline]
    #[must_use = "to_option の結果を利用しないと値が失われます"]
    pub fn to_option(self) -> Option<T> {
        match self {
            Self::Ok(value) => Option::Some(value),
            Self::Err(_) => Option::None,
        }
    }

    /// Converts `Option` to `Result`.
    #[inline]
    #[must_use = "from_option の結果を利用しないと失敗理由が捨てられます"]
    pub fn from_option(opt: Option<T>, err: E) -> Self {
        match opt {
            Option::Some(value) => Result::Ok(value),
            Option::None => Result::Err(err),
        }
    }
}

#[cold]
#[inline(never)]
/// Builds the panic message for `Result::expect` and panics.
fn panic_result_expect<E: Display>(message: &str, err: E) -> ! {
    #[cfg(debug_assertions)]
    panic!("Reml Result.expect が Err({err}) を検出: {message}");
    #[cfg(not(debug_assertions))]
    panic!("Reml Result.expect (release) が Err({err}) を検出: {message}");
}

impl<T, E> Try for Result<T, E> {
    type Output = T;
    type Residual = Result<Never, E>;

    #[inline]
    /// Wraps the successful value in `Ok`.
    fn from_output(output: Self::Output) -> Self {
        Self::Ok(output)
    }

    #[inline]
    /// Continues with the `Ok` value or breaks with `Err` as the residual.
    fn branch(self) -> ControlFlow<Self::Residual, Self::Output> {
        match self {
            Self::Ok(value) => ControlFlow::Continue(value),
            Self::Err(err) => ControlFlow::Break(Result::Err(err)),
        }
    }
}
