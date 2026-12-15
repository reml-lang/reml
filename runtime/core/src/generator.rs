//! Generators backed by `FnMut` closures.
//!
//! Provides the generator behavior required by the Reml runtime so callers
//! can retrieve successive values from a step function returning `Option<T>`.

use std::fmt;

/// The three public outcomes from `Generator::resume_state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GeneratorState<T> {
    /// Produced a new value.
    Yielded(T),
    /// Finished normally.
    Complete,
    /// Stopped after an invalid resume or runtime failure.
    Failed(GeneratorError),
}

/// Public generator failure information.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratorError {
    /// Stable failure classification.
    pub kind: GeneratorErrorKind,
    /// User-facing description.
    pub message: String,
}

impl GeneratorError {
    fn new(kind: GeneratorErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Public generator failure kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeneratorErrorKind {
    /// The generator cannot resume in its current state.
    InvalidResume,
    /// The generator was resumed after completion.
    AlreadyCompleted,
    /// The runtime provider reported a contract violation.
    RuntimeViolation,
    /// The internal state cannot be resumed safely.
    UnsafeGeneratorState,
}

/// Minimal implementation of Reml's `Generator<T>`.
pub struct Generator<T> {
    /// Slot containing the step function that produces the next element.
    resume_slot: Option<GeneratorResumeSlot<T>>,
    /// Whether generation has completed.
    done: bool,
    /// Slot for temporarily holding a yielded value.
    last_value: Option<T>,
}

/// Internal slot containing the step function.
struct GeneratorResumeSlot<T> {
    /// Stepper that returns the next value on each call.
    stepper: Box<dyn FnMut() -> Option<T> + Send + 'static>,
}

impl<T> Generator<T> {
    /// Builds a `Generator` from a `FnMut` closure.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::generator::Generator;
    ///
    /// let mut n = 0;
    /// let mut gen = Generator::from_fn(move || {
    ///     n += 1;
    ///     if n <= 3 {
    ///         Some(n)
    ///     } else {
    ///         None
    ///     }
    /// });
    ///
    /// assert_eq!(gen.resume(), Some(1));
    /// ```
    ///
    /// # Notes
    ///
    /// - Takes ownership of `generator` and calls it mutably.
    /// - Values borrowed by `generator` must outlive the generator.
    /// - State stays inside the `Generator`; shared references alone provide no concurrent access guarantee.
    pub fn from_fn<F>(generator: F) -> Self
    where
        F: FnMut() -> Option<T> + Send + 'static,
    {
        Self {
            resume_slot: Some(GeneratorResumeSlot {
                stepper: Box::new(generator),
            }),
            done: false,
            last_value: None,
        }
    }

    /// Retrieves the next element.
    ///
    /// Returns `None` after the generator has completed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::generator::Generator;
    ///
    /// let mut n = 0;
    /// let mut gen = Generator::from_fn(move || {
    ///     n += 1;
    ///     if n <= 2 { Some(n) } else { None }
    /// });
    ///
    /// assert_eq!(gen.next(), Some(1));
    /// assert_eq!(gen.next(), Some(2));
    /// assert_eq!(gen.next(), None);
    /// assert_eq!(gen.next(), None);
    /// ```
    ///
    /// # Notes
    ///
    /// - Transfers ownership of the returned value to the caller.
    /// - The internal step function is never called again after completion.
    /// - Calls require `&mut self` and cannot run concurrently on the same generator.
    pub fn resume(&mut self) -> Option<T> {
        if self.done {
            return None;
        }
        let Some(slot) = self.resume_slot.as_mut() else {
            self.done = true;
            return None;
        };
        match (slot.stepper)() {
            Some(value) => {
                self.last_value = Some(value);
                self.last_value.take()
            }
            None => {
                self.done = true;
                None
            }
        }
    }

    /// Public resume API that distinguishes a yielded value, normal completion, and failure.
    ///
    /// [`Generator::resume`] still returns `Option<T>` for compatibility. It conflates
    /// normal completion with attempts to resume afterward, so use this method to verify the canonical API.
    pub fn resume_state(&mut self) -> GeneratorState<T> {
        if self.done {
            return GeneratorState::Failed(GeneratorError::new(
                GeneratorErrorKind::AlreadyCompleted,
                "generator has already completed",
            ));
        }
        let Some(slot) = self.resume_slot.as_mut() else {
            self.done = true;
            return GeneratorState::Failed(GeneratorError::new(
                GeneratorErrorKind::UnsafeGeneratorState,
                "generator resume slot is unavailable",
            ));
        };
        match (slot.stepper)() {
            Some(value) => GeneratorState::Yielded(value),
            None => {
                self.done = true;
                self.resume_slot = None;
                GeneratorState::Complete
            }
        }
    }

    /// Returns whether generation has completed.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::generator::Generator;
    ///
    /// let mut gen = Generator::from_fn(|| None::<u8>);
    /// assert!(!gen.is_done());
    /// let _ = gen.resume();
    /// assert!(gen.is_done());
    /// ```
    ///
    /// # Notes
    /// - Completion is recorded when `resume` returns `None`.
    pub fn is_done(&self) -> bool {
        self.done
    }
}

impl<T> Iterator for Generator<T> {
    type Item = T;

    fn next(&mut self) -> Option<Self::Item> {
        self.resume()
    }
}

impl<T> fmt::Debug for Generator<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Generator")
            .field("done", &self.done)
            .field("has_last_value", &self.last_value.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_state_distinguishes_yield_complete_and_invalid_reuse() {
        let mut yielded = false;
        let mut generator = Generator::from_fn(move || {
            if yielded {
                None
            } else {
                yielded = true;
                Some(7)
            }
        });

        assert_eq!(generator.resume_state(), GeneratorState::Yielded(7));
        assert_eq!(generator.resume_state(), GeneratorState::Complete);
        assert_eq!(
            generator.resume_state(),
            GeneratorState::Failed(GeneratorError {
                kind: GeneratorErrorKind::AlreadyCompleted,
                message: "generator has already completed".into(),
            })
        );
    }
}
