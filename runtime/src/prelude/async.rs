//! Opaque types used by the `std.concurrency.*` facades.
//!
//! Represents results of Reml task, future, and stream APIs
//! at the Rust type level.
//! The runtime creates and executes the values behind these types.

use std::marker::PhantomData;

/// Opaque Reml `Future<T>`.
///
/// Represents the result type of an asynchronous Reml operation.
/// The runtime APIs construct and execute futures. Rust uses this as a type marker.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::r#async::Future;
///
/// let _value: Option<Future<u32>> = None;
/// ```
///
/// # Notes
///
/// - `Future<T>` carries type information without owning a `T`.
/// - Its `Send` and `Sync` implementations depend on `T`.
/// - The runtime constructs future values.
#[derive(Debug)]
pub struct Future<T> {
    /// Marker for the type parameter `T`.
    _marker: PhantomData<T>,
}

/// Opaque Reml `AsyncStream<T>`.
///
/// Represents the element type of an asynchronous Reml stream in Rust.
/// Runtime APIs create and consume stream values.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::r#async::AsyncStream;
///
/// let _value: Option<AsyncStream<String>> = None;
/// ```
///
/// # Notes
///
/// - `AsyncStream<T>` carries type information without owning a `T`.
/// - Its `Send` and `Sync` implementations depend on `T`.
/// - The runtime constructs stream values.
#[derive(Debug)]
pub struct AsyncStream<T> {
    /// Marker for the type parameter `T`.
    _marker: PhantomData<T>,
}

/// Opaque Reml `Task<T>`.
///
/// Represents the result type of a Reml task in Rust.
/// The runtime creates tasks and manages their lifetime.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::r#async::Task;
///
/// let _value: Option<Task<&'static str>> = None;
/// ```
///
/// # Notes
///
/// - `Task<T>` carries type information without owning a `T`.
/// - Its `Send` and `Sync` implementations depend on `T`.
/// - The runtime constructs task values.
#[derive(Debug)]
pub struct Task<T> {
    /// Marker for the type parameter `T`.
    _marker: PhantomData<T>,
}

/// Opaque Reml `TaskScope`.
///
/// Identifies a runtime-managed task scope in Rust.
///
/// # Examples
///
/// ```
/// use reml_runtime::prelude::r#async::TaskScope;
///
/// let _scope: Option<TaskScope> = None;
/// ```
///
/// # Notes
///
/// - `TaskScope` is a stateless type marker.
/// - Runtime APIs create and destroy task scopes.
#[derive(Debug)]
pub struct TaskScope;
