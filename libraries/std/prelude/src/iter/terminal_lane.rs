//! Terminal and collector operations for `std.collections.iter`.
//!
//! Defines terminal operations on `Iter` and collector integration separately from the shared core.

use super::{try_collect::CollectorBridge, Iter, IterError, IterStep, RuntimeVec, TryCollectError};
use crate::prelude::collectors::{
    CollectError, CollectErrorKind, CollectFailure, CollectOutcome, Collector, List, ListCollector, Map,
    MapCollector, Set, SetCollector, Table, TableCollector,
};
use serde::Serialize;
use std::fmt;

impl<T> Iter<T> {
    /// Splits the sequence into nonoverlapping chunks of the specified size.
    pub fn chunks(self, size: i64) -> Result<Iter<List<T>>, CollectError> {
        if size <= 0 {
            return Err(collection_limit_error(
                "Iter.chunks size must be greater than zero",
            ));
        }
        let size = usize::try_from(size).map_err(|_| {
            collection_limit_error("Iter.chunks size does not fit the runtime index domain")
        })?;
        let iter = self;
        let mut chunks = Vec::new();
        let mut current = Vec::with_capacity(size);
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    current.push(value);
                    if current.len() == size {
                        chunks.push(List::from_vec(std::mem::take(&mut current)));
                        current = Vec::with_capacity(size);
                    }
                }
                IterStep::Pending => continue,
                IterStep::Finished => {
                    if !current.is_empty() {
                        chunks.push(List::from_vec(current));
                    }
                    return Ok(Iter::from_persistent("Iter::chunks", chunks));
                }
                IterStep::Error(error) => return Err(collection_iter_error(error)),
            }
        }
    }

    /// Collects through a public collector up to an item limit, preserving audit information.
    pub fn collect<C, Value>(
        self,
        mut collector: C,
        limit: i64,
    ) -> Result<CollectOutcome<Value>, CollectError>
    where
        C: Collector<T, CollectOutcome<Value>, Error = CollectError>,
    {
        if limit < 0 {
            let (_, audit) = collector.finish().into_parts();
            return Err(CollectError::new(
                CollectErrorKind::CapacityOverflow,
                "Iter.collect limit must not be negative",
                audit,
            ));
        }
        let limit = usize::try_from(limit).map_err(|_| {
            collection_limit_error("Iter.collect limit does not fit the runtime index domain")
        })?;
        let iter = self;
        let mut count = 0usize;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    if count == limit {
                        let (_, audit) = collector.finish().into_parts();
                        return Err(CollectError::new(
                            CollectErrorKind::CapacityOverflow,
                            format!("Iter.collect exceeded limit {limit}"),
                            audit,
                        ));
                    }
                    collector.push(value)?;
                    count += 1;
                }
                IterStep::Pending => continue,
                IterStep::Finished => {
                    let outcome = collector.finish();
                    iter.merge_collector_audit(outcome.audit());
                    return Ok(outcome);
                }
                IterStep::Error(error) => return Err(collector.iter_error(error)),
            }
        }
    }

    /// Collects into a persistent list with `ListCollector`.
    pub fn collect_list(self) -> Result<CollectOutcome<List<T>>, CollectError> {
        self.collect_into_collector(ListCollector::create())
    }

    /// Collects into a mutable vector with `VecCollector`.
    pub fn collect_vec(self) -> Result<CollectOutcome<RuntimeVec<T>>, CollectError> {
        self.collect_into_collector(crate::prelude::collectors::VecCollector::create())
    }

    /// Terminal operation equivalent to `Iterator::fold`.
    pub fn fold<U, F>(self, init: U, mut f: F) -> U
    where
        F: FnMut(U, T) -> U,
    {
        let iter = self;
        let mut acc = init;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    acc = f(acc, value);
                }
                IterStep::Pending => continue,
                IterStep::Finished => return acc,
                IterStep::Error(_err) => return acc,
            }
        }
    }

    /// Terminal operation equivalent to `Iterator::reduce`.
    pub fn reduce<F>(self, mut f: F) -> Option<T>
    where
        F: FnMut(T, T) -> T,
    {
        let iter = self;
        let mut accumulator: Option<T> = None;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    accumulator = Some(match accumulator.take() {
                        Some(current) => f(current, value),
                        None => value,
                    });
                }
                IterStep::Pending => continue,
                IterStep::Finished => return accumulator,
                IterStep::Error(_err) => return accumulator,
            }
        }
    }

    /// Checks whether every element satisfies the predicate.
    pub fn all<F>(self, mut predicate: F) -> bool
    where
        F: FnMut(&T) -> bool,
    {
        let iter = self;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    if !predicate(&value) {
                        return false;
                    }
                }
                IterStep::Pending => continue,
                IterStep::Finished => return true,
                IterStep::Error(_err) => return false,
            }
        }
    }

    /// Checks whether at least one element satisfies the predicate.
    pub fn any<F>(self, mut predicate: F) -> bool
    where
        F: FnMut(&T) -> bool,
    {
        let iter = self;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    if predicate(&value) {
                        return true;
                    }
                }
                IterStep::Pending => continue,
                IterStep::Finished => return false,
                IterStep::Error(_err) => return false,
            }
        }
    }

    /// Returns the first element satisfying the predicate.
    pub fn find<F>(self, mut predicate: F) -> Option<T>
    where
        F: FnMut(&T) -> bool,
    {
        let iter = self;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    if predicate(&value) {
                        return Some(value);
                    }
                }
                IterStep::Pending => continue,
                IterStep::Finished => return None,
                IterStep::Error(_err) => return None,
            }
        }
    }

    /// Fold that short-circuits on an error.
    pub fn try_fold<U, E, F>(self, init: U, mut f: F) -> Result<U, E>
    where
        F: FnMut(U, T) -> Result<U, E>,
    {
        let iter = self;
        let mut acc = init;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => {
                    acc = f(acc, value)?;
                }
                IterStep::Pending => continue,
                IterStep::Finished => return Ok(acc),
                IterStep::Error(_err) => return Ok(acc),
            }
        }
    }
}

impl<K, V> Iter<(K, V)> {
    /// Collects keyed data into a persistent map with `MapCollector`.
    pub fn collect_map(self) -> Result<CollectOutcome<Map<K, V>>, CollectError>
    where
        K: Ord + Clone + fmt::Debug + Serialize,
        V: Clone + Serialize,
    {
        self.collect_into_collector(MapCollector::create())
    }

    /// Collects into an insertion-ordered table with `TableCollector`.
    pub fn collect_table(self) -> Result<CollectOutcome<Table<K, V>>, CollectError>
    where
        K: std::cmp::Eq + std::hash::Hash + Clone + std::fmt::Debug,
    {
        self.collect_into_collector(TableCollector::create())
    }
}

impl<T> Iter<T>
where
    T: Ord + Clone + fmt::Debug + Serialize,
{
    /// Collects into a deduplicated set with `SetCollector`.
    pub fn collect_set(self) -> Result<CollectOutcome<Set<T>>, CollectError> {
        self.collect_into_collector(SetCollector::create())
    }
}

impl<T: Clone> Iter<T> {
    /// Splits the sequence into overlapping windows of the specified size.
    pub fn windows(self, size: i64) -> Result<Iter<List<T>>, CollectError> {
        if size <= 0 {
            return Err(collection_limit_error(
                "Iter.windows size must be greater than zero",
            ));
        }
        let size = usize::try_from(size).map_err(|_| {
            collection_limit_error("Iter.windows size does not fit the runtime index domain")
        })?;
        let mut values = Vec::new();
        let iter = self;
        loop {
            match iter.next_step() {
                IterStep::Ready(value) => values.push(value),
                IterStep::Pending => continue,
                IterStep::Finished => break,
                IterStep::Error(error) => return Err(collection_iter_error(error)),
            }
        }
        let windows = values
            .windows(size)
            .map(|window| List::from_vec(window.to_vec()))
            .collect::<Vec<_>>();
        Ok(Iter::from_persistent("Iter::windows", windows))
    }
}

fn collection_limit_error(message: impl Into<String>) -> CollectError {
    let (_, audit) = ListCollector::<()>::create().finish().into_parts();
    CollectError::new(CollectErrorKind::CapacityOverflow, message, audit)
}

fn collection_iter_error(error: IterError) -> CollectError {
    ListCollector::<()>::create().iter_error(error)
}

#[cfg(test)]
#[expect(
    clippy::items_after_test_module,
    reason = "the result-specialized terminal implementation is kept next to its focused P50 regression tests"
)]
mod p50_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn all_any_and_find_short_circuit_without_extra_predicate_calls() {
        let calls = Cell::new(0);
        assert!(!Iter::from_list(vec![2, 3, 4]).all(|value| {
            calls.set(calls.get() + 1);
            value % 2 == 0
        }));
        assert_eq!(calls.get(), 2);

        calls.set(0);
        assert!(Iter::from_list(vec![1, 2, 4]).any(|value| {
            calls.set(calls.get() + 1);
            value % 2 == 0
        }));
        assert_eq!(calls.get(), 2);

        calls.set(0);
        assert_eq!(
            Iter::from_list(vec![1, 4, 6]).find(|value| {
                calls.set(calls.get() + 1);
                value % 2 == 0
            }),
            Some(4)
        );
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn chunks_and_windows_preserve_order_and_validate_size() {
        let chunks = Iter::from_list(vec![1, 2, 3, 4, 5])
            .chunks(2)
            .expect("chunks")
            .map(|list| list.to_vec())
            .collect_vec()
            .expect("collect chunks");
        assert_eq!(
            chunks.value().as_slice(),
            &[vec![1, 2], vec![3, 4], vec![5]]
        );

        let windows = Iter::from_list(vec![1, 2, 3, 4])
            .windows(3)
            .expect("windows")
            .map(|list| list.to_vec())
            .collect_vec()
            .expect("collect windows");
        assert_eq!(windows.value().as_slice(), &[vec![1, 2, 3], vec![2, 3, 4]]);
        assert!(matches!(
            Iter::<i32>::empty()
                .chunks(0)
                .expect_err("invalid size")
                .kind(),
            CollectErrorKind::CapacityOverflow
        ));
    }

    #[test]
    fn collect_enforces_limit_and_preserves_outcome() {
        let outcome = Iter::from_list(vec![1, 2, 3])
            .collect(ListCollector::create(), 3)
            .expect("within limit");
        assert_eq!(outcome.value().to_vec(), vec![1, 2, 3]);

        let error = Iter::from_list(vec![1, 2, 3])
            .collect(ListCollector::create(), 2)
            .expect_err("over limit");
        assert!(matches!(error.kind(), CollectErrorKind::CapacityOverflow));
    }
}

impl<T, E> Iter<Result<T, E>> {
    /// Collects an iterator of `Result` values through a collector and stops on the first error.
    pub fn try_collect<C, Value>(
        self,
        collector: C,
    ) -> Result<CollectOutcome<Value>, CollectFailure<TryCollectError<E, C::Error>>>
    where
        C: Collector<T, CollectOutcome<Value>, Error = CollectError>,
    {
        let iter = self;
        let mut bridge = CollectorBridge::new(&iter, collector);
        loop {
            match iter.next_step() {
                IterStep::Ready(result) => match result {
                    Ok(value) => {
                        if let Err(err) = bridge.push(value) {
                            return Err(bridge.failure(TryCollectError::Collector(err)));
                        }
                    }
                    Err(err) => return Err(bridge.failure(TryCollectError::Item(err))),
                },
                IterStep::Pending => continue,
                IterStep::Finished => return Ok(bridge.finalize()),
                IterStep::Error(err) => return Err(bridge.failure(TryCollectError::Iter(err))),
            }
        }
    }
}
