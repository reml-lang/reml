//! `Iter` adapters and their internal construction utilities.
//!
//! These adapters transform and combine input sequences, preserving the stage,
//! effect, and driver information required to construct each adapter.

use std::collections::VecDeque;

/// Adapters that select elements using a predicate.
mod filter;
/// Adapters that transform elements.
mod map;

use super::{
    BufferStrategy, EffectSet, Iter, IterDriver, IterError, IterSource, IterStep,
    IteratorStageProfile,
};

/// Internal plan containing the metadata and driver needed to build an adapter.
pub(super) struct AdapterPlan<T> {
    /// Label for audit logs and snapshots.
    label: &'static str,
    /// Stage and capability profile.
    stage: IteratorStageProfile,
    /// Effect tags to collect.
    effects: EffectSet,
    /// Driver responsible for execution steps.
    driver: IterDriver<T>,
}

impl<T> AdapterPlan<T> {
    /// Packages the components used to build an adapter.
    pub(crate) fn new(
        label: &'static str,
        stage: IteratorStageProfile,
        effects: EffectSet,
        driver: IterDriver<T>,
    ) -> Self {
        Self {
            label,
            stage,
            effects,
            driver,
        }
    }

    /// Creates an `IterSource::Adapter` and wraps it as an `Iter`.
    pub(crate) fn build(self) -> Iter<T> {
        let AdapterPlan {
            label,
            stage,
            effects,
            driver,
        } = self;
        let source = IterSource::Adapter {
            label,
            stage: stage.clone(),
            _marker: std::marker::PhantomData,
        };
        Iter::with_source(source, stage, effects, driver)
    }
}

impl<T> Iter<T> {
    /// Transforms each value into an `Option` and yields only the contents of `Some`.
    ///
    /// Discards results of `None` and passes upstream errors through unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3])
    ///     .filter_map(|value| if value % 2 == 1 { Some(value * 10) } else { None });
    ///
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[10, 30]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<U>` owns the upstream `Iter<T>` and the closure.
    /// - Values borrowed by the closure must outlive the returned `Iter<U>`.
    /// - Thread safety follows the auto trait implementations of `Iter<U>`.
    ///
    /// # See also
    ///
    /// - [`Iter::filter`]
    /// - [`Iter::map`]
    pub fn filter_map<U, F>(self, mut f: F) -> Iter<U>
    where
        F: FnMut(T) -> Option<U> + Send + 'static,
        T: Send + 'static,
        U: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let effects = effects.with_mut().with_predicate_calls(1);
        let source = self;
        let driver = IterDriver::stepper(move |_effects| loop {
            match source.next_step() {
                IterStep::Ready(value) => {
                    if let Some(mapped) = f(value) {
                        return IterStep::Ready(mapped);
                    }
                }
                IterStep::Pending => return IterStep::Pending,
                IterStep::Finished => return IterStep::Finished,
                IterStep::Error(err) => return IterStep::Error(err),
            }
        });
        AdapterPlan::new("Iter::filter_map", stage_profile, effects, driver).build()
    }

    /// Expands each element into an `Iter` and concatenates the results.
    ///
    /// Consumes the iterators produced by upstream elements in order.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2])
    ///     .flat_map(|value| Iter::from_list(vec![value, value * 10]));
    ///
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[1, 10, 2, 20]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<U>` owns the upstream `Iter<T>` and the closure.
    /// - Values borrowed by the closure must outlive the returned `Iter<U>`.
    /// - Thread safety follows the auto trait implementations of `Iter<U>`.
    ///
    /// Holds and consumes one generated `Iter<U>` at a time.
    ///
    /// # See also
    ///
    /// - [`Iter::map`]
    /// - [`Iter::filter_map`]
    pub fn flat_map<U, F>(self, mut f: F) -> Iter<U>
    where
        F: FnMut(T) -> Iter<U> + Send + 'static,
        T: Send + 'static,
        U: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let effects = effects.with_mem();
        let source = self;
        let mut current: Option<Iter<U>> = None;
        let driver = IterDriver::stepper(move |_effects| loop {
            if let Some(inner) = current.as_mut() {
                match inner.next_step() {
                    IterStep::Ready(value) => return IterStep::Ready(value),
                    IterStep::Pending => return IterStep::Pending,
                    IterStep::Finished => {
                        current = None;
                        continue;
                    }
                    IterStep::Error(err) => {
                        current = None;
                        return IterStep::Error(err);
                    }
                }
            }

            match source.next_step() {
                IterStep::Ready(value) => {
                    current = Some(f(value));
                }
                IterStep::Pending => return IterStep::Pending,
                IterStep::Finished => return IterStep::Finished,
                IterStep::Error(err) => return IterStep::Error(err),
            }
        });
        AdapterPlan::new("Iter::flat_map", stage_profile, effects, driver).build()
    }

    /// Scans the input while maintaining state.
    ///
    /// Updates `state` while yielding values from `Some` results and skipping `None`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3])
    ///     .scan(0, |state, value| {
    ///         *state += value;
    ///         Some(*state)
    ///     });
    ///
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[1, 3, 6]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<U>` owns the upstream `Iter<T>` and `state`.
    /// - Values borrowed by `state` or the closure must outlive the returned `Iter<U>`.
    /// - Thread safety follows the auto trait implementations of `Iter<U>`.
    ///
    /// The adapter updates `state` sequentially.
    ///
    /// # See also
    ///
    /// - [`Iter::fold`]
    /// - [`Iter::map`]
    pub fn scan<S, U, F>(self, state: S, mut f: F) -> Iter<U>
    where
        F: FnMut(&mut S, T) -> Option<U> + Send + 'static,
        S: Send + 'static,
        T: Send + 'static,
        U: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let source = self;
        let mut state = state;
        let driver = IterDriver::stepper(move |_effects| loop {
            match source.next_step() {
                IterStep::Ready(value) => {
                    if let Some(mapped) = f(&mut state, value) {
                        return IterStep::Ready(mapped);
                    }
                }
                IterStep::Pending => return IterStep::Pending,
                IterStep::Finished => return IterStep::Finished,
                IterStep::Error(err) => return IterStep::Error(err),
            }
        });
        AdapterPlan::new("Iter::scan", stage_profile, effects, driver).build()
    }

    /// Takes the first specified number of elements.
    ///
    /// Yields at most `count` elements and propagates upstream errors.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3]).take(2);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[1, 2]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<T>` owns the upstream `Iter<T>`.
    /// - Values live as long as their owners and retain no reference to the upstream `Iter<T>`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    ///
    /// Decrements `count` internally and finishes as soon as it reaches zero.
    ///
    /// # See also
    ///
    /// - [`Iter::drop`]
    pub fn take(self, count: usize) -> Iter<T>
    where
        T: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let source = self;
        let mut remaining = count;
        let driver = IterDriver::stepper(move |_effects| {
            if remaining == 0 {
                return IterStep::Finished;
            }
            match source.next_step() {
                IterStep::Ready(value) => {
                    remaining = remaining.saturating_sub(1);
                    IterStep::Ready(value)
                }
                IterStep::Pending => IterStep::Pending,
                IterStep::Finished => IterStep::Finished,
                IterStep::Error(err) => IterStep::Error(err),
            }
        });
        AdapterPlan::new("Iter::take", stage_profile, effects, driver).build()
    }

    /// Skips the first specified number of elements.
    ///
    /// Discards the first `count` elements and yields the rest in order.
    ///
    /// Propagates `Pending` while skipping and passes through `Finished` or `Error`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3]).drop(1);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[2, 3]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<T>` owns the upstream `Iter<T>`.
    /// - Values live as long as their owners and retain no reference to the upstream `Iter<T>`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    ///
    /// # See also
    ///
    /// - [`Iter::take`]
    pub fn drop(self, count: usize) -> Iter<T>
    where
        T: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let source = self;
        let mut to_skip = count;
        let driver = IterDriver::stepper(move |_effects| loop {
            if to_skip > 0 {
                match source.next_step() {
                    IterStep::Ready(_) => {
                        to_skip = to_skip.saturating_sub(1);
                        continue;
                    }
                    IterStep::Pending => return IterStep::Pending,
                    IterStep::Finished => return IterStep::Finished,
                    IterStep::Error(err) => return IterStep::Error(err),
                }
            } else {
                return source.next_step();
            }
        });
        AdapterPlan::new("Iter::drop", stage_profile, effects, driver).build()
    }

    /// Yields each element with its index.
    ///
    /// The index starts at zero and wraps within the range of `usize`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec!["a", "b"]).enumerate();
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[(0, "a"), (1, "b")]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<(usize, T)>` owns the upstream `Iter<T>`.
    /// - Values live as long as their owners and retain no reference to the upstream `Iter<T>`.
    /// - Thread safety follows the auto trait implementations of `Iter<(usize, T)>`.
    ///
    /// # See also
    ///
    /// - [`Iter::zip`]
    pub fn enumerate(self) -> Iter<(usize, T)>
    where
        T: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let source = self;
        let mut index: usize = 0;
        let driver = IterDriver::stepper(move |_effects| match source.next_step() {
            IterStep::Ready(value) => {
                let current = index;
                index = index.wrapping_add(1);
                IterStep::Ready((current, value))
            }
            IterStep::Pending => IterStep::Pending,
            IterStep::Finished => IterStep::Finished,
            IterStep::Error(err) => IterStep::Error(err),
        });
        AdapterPlan::new("Iter::enumerate", stage_profile, effects, driver).build()
    }

    /// Zips two iterators.
    ///
    /// Stops as soon as either iterator finishes, even if the other has elements left.
    ///
    /// Propagates an error immediately when either iterator returns `Error`.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let left = Iter::from_list(vec![1, 2]);
    /// let right = Iter::from_list(vec![10, 20, 30]);
    /// let iter = left.zip(right);
    ///
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[(1, 10), (2, 20)]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<(T, U)>` owns both input iterators.
    /// - It retains no borrows of either iterator. Values live as long as their owners.
    /// - Thread safety follows the auto trait implementations of `Iter<(T, U)>`.
    ///
    /// # See also
    ///
    /// - [`Iter::enumerate`]
    pub fn zip<U>(self, other: Iter<U>) -> Iter<(T, U)>
    where
        T: Send + 'static,
        U: Send + 'static,
    {
        let (stage_profile, left_effects) = self.metadata_for_adapter();
        let (_, right_effects) = other.metadata_for_adapter();
        let combined_effects = left_effects.union(right_effects).with_mut();

        let left_iter = self;
        let right_iter = other;
        let mut left_cache: Option<T> = None;
        let mut right_cache: Option<U> = None;
        let driver = IterDriver::stepper(move |_effects| loop {
            if left_cache.is_none() {
                match left_iter.next_step() {
                    IterStep::Ready(value) => {
                        left_cache = Some(value);
                    }
                    IterStep::Pending => return IterStep::Pending,
                    IterStep::Finished => return IterStep::Finished,
                    IterStep::Error(err) => return IterStep::Error(err),
                }
            }

            if right_cache.is_none() {
                match right_iter.next_step() {
                    IterStep::Ready(value) => {
                        right_cache = Some(value);
                    }
                    IterStep::Pending => return IterStep::Pending,
                    IterStep::Finished => return IterStep::Finished,
                    IterStep::Error(err) => return IterStep::Error(err),
                }
            }

            if let (Some(left), Some(right)) = (left_cache.take(), right_cache.take()) {
                return IterStep::Ready((left, right));
            }
        });

        AdapterPlan::new("Iter::zip", stage_profile, combined_effects, driver).build()
    }

    /// Runs an `Iter` with buffering.
    ///
    /// Treats a `capacity` of zero as one and uses the given `strategy` when
    /// the buffer fills.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::{BufferStrategy, Iter};
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3]).buffered(1, BufferStrategy::DropOldest);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[1, 2, 3]);
    /// ```
    ///
    /// # Errors
    ///
    /// Propagates `IterError::buffer_overflow` if the buffer keeps overflowing under
    /// `BufferStrategy::DropOldest`.
    ///
    /// # Notes
    ///
    /// - The returned `Iter<T>` owns the upstream `Iter<T>`.
    /// - Values live as long as their owners and retain no reference to the upstream `Iter<T>`.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    ///
    /// The buffer can grow internally, so effective capacity can change.
    ///
    /// # See also
    ///
    /// - [`BufferStrategy`]
    pub fn buffered(self, capacity: usize, strategy: BufferStrategy) -> Iter<T>
    where
        T: Send + 'static,
    {
        let requested_capacity = capacity.max(1);
        let (stage_profile, base_effects) = self.metadata_for_adapter();
        let effects = base_effects.with_mem().with_mem_bytes(requested_capacity);
        let source = self;
        let mut buffer = VecDeque::with_capacity(requested_capacity);
        let mut current_capacity = requested_capacity;
        let driver = IterDriver::stepper(move |_effects| loop {
            if let Some(value) = buffer.pop_front() {
                return IterStep::Ready(value);
            }

            match source.next_step() {
                IterStep::Ready(value) => {
                    if buffer.len() >= current_capacity {
                        match strategy {
                            BufferStrategy::DropOldest => {
                                buffer.pop_front();
                                if buffer.len() >= current_capacity {
                                    return IterStep::Error(IterError::buffer_overflow(
                                        current_capacity,
                                        strategy,
                                    ));
                                }
                                buffer.push_back(value);
                            }
                            BufferStrategy::Grow => {
                                current_capacity =
                                    current_capacity.saturating_mul(2).max(current_capacity + 1);
                                buffer.push_back(value);
                            }
                        }
                    } else {
                        buffer.push_back(value);
                    }
                    continue;
                }
                IterStep::Pending => return IterStep::Pending,
                IterStep::Finished => return IterStep::Finished,
                IterStep::Error(err) => return IterStep::Error(err),
            }
        });

        AdapterPlan::new("Iter::buffered", stage_profile, effects, driver).build()
    }
}
