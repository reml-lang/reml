//! Helpers for converting vector collector reservation failures to standard collection errors.

#[cfg(feature = "prelude")]
use crate::prelude::collectors::{CollectError, CollectErrorKind, CollectorAuditTrail};
#[cfg(not(feature = "prelude"))]
use crate::prelude::collectors::{CollectError, CollectErrorKind, CollectorAuditTrail};
use std::collections::TryReserveError;

/// Converts a [`TryReserveError`] to a [`CollectError`] with [`CollectErrorKind::MemoryError`].
///
/// Puts reservation failures from mutable collectors such as `VecCollector`
/// into a shared error representation with audit information.
///
/// # Examples
///
/// ```
/// use reml_runtime::collections::mutable::vec::error::map_try_reserve_error;
/// use reml_runtime::prelude::collectors::{CollectErrorKind, Collector, VecCollector};
///
/// let collector = VecCollector::<u8>::create();
/// let (_, audit) = collector.finish().into_parts();
/// let reserve_error = Vec::<u8>::new()
///     .try_reserve(usize::MAX)
///     .expect_err("reserving usize::MAX elements should fail");
///
/// let mapped = map_try_reserve_error(audit, "VecCollector::reserve", reserve_error);
/// assert!(matches!(mapped.kind(), CollectErrorKind::MemoryError));
/// ```
///
/// # Notes
///
/// - The returned [`CollectError`] takes ownership of `audit`.
/// - The `source` is a `'static` string and remains valid after the call.
/// - Concurrent calls require no extra synchronization because the function holds no shared state.
///
/// Stores the `Debug` representation of the original [`TryReserveError`] in `detail`.
pub fn map_try_reserve_error(
    audit: CollectorAuditTrail,
    source: &'static str,
    err: TryReserveError,
) -> CollectError {
    let detail = format!("{err:?}");
    let kind = CollectErrorKind::MemoryError;
    CollectError::new(
        kind,
        format!("{source} failed during memory reservation"),
        audit,
    )
    .with_detail(detail)
}
