use super::super::{Iter, IterDriver, IterStep, StageRequirement};
use super::AdapterPlan;

impl<T> Iter<T> {
    /// Yields only elements that match the predicate.
    ///
    /// The predicate borrows each element. Elements that pass are yielded unchanged.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_runtime::prelude::iter::Iter;
    ///
    /// let iter = Iter::from_list(vec![1, 2, 3, 4]).filter(|value| value % 2 == 0);
    /// let outcome = iter.collect_vec().expect("collect ok");
    /// assert_eq!(outcome.value().as_slice(), &[2, 4]);
    /// ```
    ///
    /// # Notes
    ///
    /// - The returned `Iter<T>` owns the upstream `Iter<T>` and predicate closure.
    /// - The predicate borrows the element without consuming it.
    /// - Thread safety follows the auto trait implementations of `Iter<T>`.
    ///
    /// Preserves input order and propagates upstream `Pending`, `Finished`, and `Error` unchanged.
    ///
    /// # See also
    ///
    /// - [`Iter::filter_map`]
    pub fn filter<F>(self, mut predicate: F) -> Iter<T>
    where
        F: FnMut(&T) -> bool + Send + 'static,
        T: Send + 'static,
    {
        self.filter_while(|| (), move |value, ()| Some(predicate(value)))
    }

    /// Creates the scope before fetching a candidate and stops when the predicate returns `None`.
    #[doc(hidden)]
    pub fn filter_while<S, F, Scope>(self, mut scope: Scope, mut predicate: F) -> Iter<T>
    where
        Scope: FnMut() -> S + Send + 'static,
        F: FnMut(&T, S) -> Option<bool> + Send + 'static,
        T: Send + 'static,
    {
        let (stage_profile, mut effects) = self.metadata_for_adapter();
        let stage_profile = stage_profile
            .with_requirement(StageRequirement::Exact("stable"))
            .with_actual("stable");
        effects.mark_mut();
        let source = self;
        let mut stopped = false;
        let driver = IterDriver::stepper(move |effects_state| loop {
            if stopped {
                return IterStep::Finished;
            }
            let scope = scope();
            match source.next_step() {
                IterStep::Ready(value) => {
                    effects_state.mark_mut();
                    effects_state.record_predicate_call();
                    match predicate(&value, scope) {
                        Some(true) => return IterStep::Ready(value),
                        Some(false) => {}
                        None => {
                            stopped = true;
                            return IterStep::Finished;
                        }
                    }
                }
                IterStep::Pending => {
                    effects_state.mark_pending();
                    return IterStep::Pending;
                }
                IterStep::Finished => return IterStep::Finished,
                IterStep::Error(err) => return IterStep::Error(err),
            }
        });
        AdapterPlan::new("Iter::filter", stage_profile, effects, driver).build()
    }
}
