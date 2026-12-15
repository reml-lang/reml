//! Constructors for `Iter`.
//!
//! Creates an iterator from sources such as lists, generators, and ranges,
//! with stage and effect information initialized for the source.

use super::super::generator::{Generator, GeneratorState};
use super::{EffectSet, Iter, IterDriver, IterSeed, IterStep, IteratorKind, IteratorStageProfile};

/// Internal helper that builds an `Iter` from a driver and effect tags.
fn build_iter<T>(
    label: &'static str,
    kind: IteratorKind,
    effects: EffectSet,
    driver: IterDriver<T>,
) -> Iter<T> {
    let stage = IteratorStageProfile::for_kind(kind);
    let seed = IterSeed::new(label, stage.clone(), driver, effects);
    Iter::from_seed(seed)
}

impl<T> Iter<T> {
    /// Creates an `Iter` from a list.
    ///
    /// Converts `list` to a `Vec<T>` and uses it as a fixed-sequence driver.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3]);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[1, 2, 3]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter` owns the elements.
    /// - The elements move into a `Vec<T>`, and the result retains no borrow of the list.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn from_list(list: impl Into<Vec<T>>) -> Self {
        build_iter(
            "Iter::from_list",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            IterDriver::from_vec(list.into()),
        )
    }

    /// Creates an `Iter` at the Stable stage from a persistent collection.
    ///
    /// The `label` identifies the iterator in audit logs and stage snapshots.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_persistent("example.list", vec![10, 20]);
    /// assert_eq!(iter.next(), Some(10));
    /// assert_eq!(iter.next(), Some(20));
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter` takes ownership of `values`.
    /// - The `Iter` retains `label` as a `'static` reference.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn from_persistent(label: &'static str, values: Vec<T>) -> Self {
        build_iter(
            label,
            IteratorKind::PersistentCollection,
            EffectSet::PURE,
            IterDriver::from_vec(values),
        )
    }

    /// Builds an `Iter` from a `FnMut` generator.
    ///
    /// The generator returns `Option<T>` and finishes on `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let mut n = 0;
    /// let iter = Iter::from_fn(move || {
    ///     if n < 2 {
    ///         let value = n;
    ///         n += 1;
    ///         Some(value)
    ///     } else {
    ///         None
    ///     }
    /// });
    ///
    /// assert_eq!(iter.next(), Some(0));
    /// assert_eq!(iter.next(), Some(1));
    /// assert_eq!(iter.next(), None);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Iter` takes ownership of the generator.
    /// - Values borrowed by the generator must outlive the `Iter`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn from_fn<F>(generator: F) -> Self
    where
        F: FnMut() -> Option<T> + Send + 'static,
    {
        let mut generator = generator;
        let driver = IterDriver::stepper(move |_effects| match generator() {
            Some(value) => IterStep::Ready(value),
            None => IterStep::Finished,
        });
        build_iter(
            "Iter::from_fn",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            driver,
        )
    }

    /// Builds an `Iter` from a `Generator<T>`.
    ///
    /// The `Iter` finishes when the generator completes.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::generator::Generator;
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let mut n = 0;
    /// let generator = Generator::from_fn(move || {
    ///     n += 1;
    ///     if n <= 2 { Some(n) } else { None }
    /// });
    ///
    /// let iter = Iter::from_generator(generator);
    /// assert_eq!(iter.next(), Some(1));
    /// assert_eq!(iter.next(), Some(2));
    /// assert_eq!(iter.next(), None);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Iter` takes ownership of the generator.
    /// - Values borrowed by the generator must outlive the `Iter`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn from_generator(generator: Generator<T>) -> Self
    where
        T: Send + 'static,
    {
        let mut generator = generator;
        let mut terminated = false;
        let driver = IterDriver::stepper(move |_effects| {
            if terminated {
                return IterStep::Finished;
            }
            match generator.resume_state() {
                GeneratorState::Yielded(value) => IterStep::Ready(value),
                GeneratorState::Complete => {
                    terminated = true;
                    IterStep::Finished
                }
                GeneratorState::Failed(error) => {
                    terminated = true;
                    IterStep::Error(super::IterError::Generator(error))
                }
            }
        });
        build_iter(
            "Iter::from_generator",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            driver,
        )
    }

    /// Iterator that yields one element.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::once("hello");
    /// assert_eq!(iter.next(), Some("hello"));
    /// assert_eq!(iter.next(), None);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Iter` takes ownership of `value`.
    /// - The `Iter` retains `value` until it is yielded or the iterator is dropped.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn once(value: T) -> Self {
        build_iter(
            "Iter::once",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            IterDriver::from_vec(vec![value]),
        )
    }

    /// Iterator that repeats `value` indefinitely.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::repeat(7);
    /// assert_eq!(iter.next(), Some(7));
    /// assert_eq!(iter.next(), Some(7));
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Iter` owns `value` and clones it on each step.
    /// - The original `value` is retained for the lifetime of the `Iter`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn repeat(value: T) -> Self
    where
        T: Clone + Send + 'static,
    {
        let driver = IterDriver::stepper(move |_effects| IterStep::Ready(value.clone()));
        build_iter(
            "Iter::repeat",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            driver,
        )
    }

    /// Iterator equivalent to `Iterator::unfold`.
    ///
    /// Builds an `Iter` that advances `state` by calling `f` on each step.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::unfold(0, |state| {
    ///     if state < 3 {
    ///         Some((state, state + 1))
    ///     } else {
    ///         None
    ///     }
    /// });
    ///
    /// assert_eq!(iter.next(), Some(0));
    /// assert_eq!(iter.next(), Some(1));
    /// assert_eq!(iter.next(), Some(2));
    /// assert_eq!(iter.next(), None);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Iter` takes ownership of `state` and `f`.
    /// - The `Iter` retains the state for its lifetime.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn unfold<S, F>(state: S, mut f: F) -> Self
    where
        S: Send + 'static,
        F: FnMut(S) -> Option<(T, S)> + Send + 'static,
    {
        let mut slot = Some(state);
        let driver = IterDriver::stepper(move |_effects| match slot.take() {
            Some(state) => match f(state) {
                Some((value, next_state)) => {
                    slot = Some(next_state);
                    IterStep::Ready(value)
                }
                None => IterStep::Finished,
            },
            None => IterStep::Finished,
        });
        build_iter(
            "Iter::unfold",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            driver,
        )
    }

    /// Creates an unfold iterator whose step function returns a `Result`.
    ///
    /// Yields an `Err` once and ends. An `Ok(None)` ends without yielding an item.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::try_unfold(0, |state| {
    ///     if state < 2 {
    ///         Ok::<Option<(i32, i32)>, &'static str>(Some((state, state + 1)))
    ///     } else {
    ///         Ok::<Option<(i32, i32)>, &'static str>(None)
    ///     }
    /// });
    ///
    /// assert_eq!(iter.next(), Some(Ok(0)));
    /// assert_eq!(iter.next(), Some(Ok(1)));
    /// assert_eq!(iter.next(), None);
    /// ```
    ///
    /// # Notes
    ///
    /// - The `Iter` takes ownership of `state` and `f`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    pub fn try_unfold<S, E, F>(state: S, mut f: F) -> Iter<Result<T, E>>
    where
        S: Send + 'static,
        E: Send + 'static,
        F: FnMut(S) -> Result<Option<(T, S)>, E> + Send + 'static,
    {
        let mut slot = Some(state);
        let driver = IterDriver::stepper(move |_effects| match slot.take() {
            Some(state) => match f(state) {
                Ok(Some((value, next_state))) => {
                    slot = Some(next_state);
                    IterStep::Ready(Ok(value))
                }
                Ok(None) => IterStep::Finished,
                Err(error) => IterStep::Ready(Err(error)),
            },
            None => IterStep::Finished,
        });
        build_iter(
            "Iter::try_unfold",
            IteratorKind::BuiltinIter,
            EffectSet::PURE.with_debug(),
            driver,
        )
    }
}

impl Iter<i64> {
    /// Iterator over an integer range.
    ///
    /// Advances from `start` to `end` in increments of `step`, with an inclusive end.
    /// Stops with a typed error if `step` is zero or computing the next position overflows.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::range(1, 3, 1);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[1, 2, 3]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter` owns the generated values.
    /// - The `Iter` retains the range information for its lifetime.
    /// - Thread safety follows the auto trait implementations of `Iter<i64>`.
    pub fn range(start: i64, end: i64, step: i64) -> Self {
        let increasing = step > 0;
        let mut current = start;
        let mut reached_end = false;
        let mut terminal_error = (step == 0).then(|| super::IterError::invalid_range_step(step));
        let driver = IterDriver::stepper(move |_effects| {
            if let Some(error) = terminal_error.take() {
                reached_end = true;
                return IterStep::Error(error);
            }
            if reached_end {
                return IterStep::Finished;
            }
            if increasing && current > end {
                return IterStep::Finished;
            }
            if !increasing && current < end {
                return IterStep::Finished;
            }
            let value = current;
            if current == end {
                reached_end = true;
            } else {
                match current.checked_add(step) {
                    Some(next) => current = next,
                    None => {
                        terminal_error = Some(super::IterError::range_overflow(current, step));
                    }
                }
            }
            IterStep::Ready(value)
        });
        build_iter(
            "Iter::range",
            IteratorKind::BuiltinIter,
            EffectSet::PURE,
            driver,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::generator::GeneratorErrorKind;
    use crate::prelude::iter::IterError;

    #[test]
    fn generator_iter_distinguishes_a_source_failure_from_observed_completion() {
        let iter = Iter::from_generator(Generator::from_fn(|| None::<i64>));
        assert!(matches!(iter.next_step(), IterStep::Finished));
        assert!(matches!(iter.next_step(), IterStep::Finished));

        let mut generator = Generator::from_fn(|| None::<i64>);
        assert!(matches!(generator.resume_state(), GeneratorState::Complete));
        let iter = Iter::from_generator(generator);
        assert!(matches!(
            iter.next_step(),
            IterStep::Error(IterError::Generator(error)) if error.kind == GeneratorErrorKind::AlreadyCompleted
        ));
        assert!(matches!(iter.next_step(), IterStep::Finished));
    }

    #[test]
    fn range_rejects_zero_step_without_silent_normalization() {
        let iter = Iter::range(0, 2, 0);
        assert!(matches!(
            iter.next_step(),
            IterStep::Error(IterError::InvalidRangeStep { step: 0 })
        ));
        assert!(matches!(iter.next_step(), IterStep::Finished));
    }

    #[test]
    fn range_reports_overflow_after_last_representable_value() {
        let iter = Iter::range(i64::MAX - 1, i64::MAX, 2);
        assert!(matches!(iter.next_step(), IterStep::Ready(value) if value == i64::MAX - 1));
        assert!(matches!(
            iter.next_step(),
            IterStep::Error(IterError::RangeOverflow {
                current,
                step: 2
            }) if current == i64::MAX - 1
        ));
        assert!(matches!(iter.next_step(), IterStep::Finished));
    }

    #[test]
    fn range_finishes_cleanly_when_endpoint_is_representable() {
        let iter = Iter::range(i64::MAX, i64::MAX, 1);
        assert!(matches!(iter.next_step(), IterStep::Ready(i64::MAX)));
        assert!(matches!(iter.next_step(), IterStep::Finished));
    }
}
