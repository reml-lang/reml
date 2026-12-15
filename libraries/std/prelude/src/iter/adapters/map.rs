use super::super::{Iter, IterDriver, IterStep, StageRequirement};
use super::AdapterPlan;

impl<T> Iter<T> {
    /// Applies a transformation to each element and returns a new `Iter`.
    ///
    /// Applies `transform` only to values from `IterStep::Ready`. Passes
    /// `Pending`, `Finished`, and `Error` through unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3]);
    /// let iter = iter.map(|value| value * 2);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[2, 4, 6]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter` owns the transformed elements.
    /// - Input elements move into `transform`, and no input element borrow is retained.
    /// - The adapter retains `transform` and calls it as the `Iter` advances.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    ///
    /// See also: [Iter::filter], [Iter::collect_vec]
    pub fn map<U, F>(self, mut transform: F) -> Iter<U>
    where
        F: FnMut(T) -> U + Send + 'static,
        T: Send + 'static,
        U: Send + 'static,
    {
        self.map_while(move |value| Some(transform(value)))
    }

    /// Transforms each ready value and stops scanning the input when the transformation returns `None`.
    #[doc(hidden)]
    pub fn map_while<U, F>(self, mut transform: F) -> Iter<U>
    where
        F: FnMut(T) -> Option<U> + Send + 'static,
        T: Send + 'static,
        U: Send + 'static,
    {
        let (stage_profile, effects) = self.metadata_for_adapter();
        let stage_profile = stage_profile
            .with_requirement(StageRequirement::Exact("stable"))
            .with_actual("stable");
        let source = self;
        let mut stopped = false;
        let driver = IterDriver::stepper(move |effects_state| {
            if stopped {
                return IterStep::Finished;
            }
            match source.next_step() {
                IterStep::Ready(value) => match transform(value) {
                    Some(value) => IterStep::Ready(value),
                    None => {
                        stopped = true;
                        IterStep::Finished
                    }
                },
                IterStep::Pending => {
                    effects_state.mark_pending();
                    IterStep::Pending
                }
                IterStep::Finished => IterStep::Finished,
                IterStep::Error(err) => IterStep::Error(err),
            }
        });
        AdapterPlan::new("Iter::map", stage_profile, effects, driver).build()
    }
}
