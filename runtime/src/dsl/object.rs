//! Minimal implementation of `std.dsl.object`.
//!
//! Provides object dispatch tables, method lookup, and a small cache.
//! Exposes the API used by the `std.dsl` facades and records audit events.

use std::collections::{HashMap, HashSet};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::Arc;

use serde_json::{Map as JsonMap, Value as JsonValue};

use crate::dsl::{emit_audit, AuditPayload, AUDIT_DSL_OBJECT_DISPATCH};
use crate::prelude::ensure::{DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic};

/// Method name.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::MethodId;
/// let name: MethodId = "to_string".to_string();
/// assert_eq!(name, "to_string");
/// ```
///
/// # Notes
///
/// - The caller owns the `String`.
pub type MethodId = String;

/// Method dispatch strategy.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::DispatchKind;
/// let kind = DispatchKind::ClassBased;
/// assert!(matches!(kind, DispatchKind::ClassBased));
/// ```
///
/// # Notes
///
/// - `ClassBased` and `PrototypeBased` define the method resolution rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchKind {
    /// Searches inherited methods through parent classes.
    ClassBased,
    /// Searches delegated methods through the prototype chain.
    PrototypeBased,
}

/// Callable method body.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{DispatchError, MethodEntry, ObjectHandle};
/// fn echo(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
///     Ok(obj.payload)
/// }
/// let _entry: MethodEntry<i32> = echo;
/// ```
///
/// # Notes
///
/// - Ownership of the `ObjectHandle` and argument vector transfers to the method.
pub type MethodEntry<Payload> = fn(ObjectHandle<Payload>, Vec<Payload>) -> DispatchResult<Payload>;

/// Dispatch table used for method lookup.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle};
/// use std::collections::HashMap;
/// use std::sync::Arc;
///
/// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
///     Ok(obj.payload)
/// }
///
/// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
/// methods.insert("id".to_string(), id);
/// let table = DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods);
/// let _table = Arc::new(table);
/// ```
///
/// # Notes
///
/// - `parent` is the next table in the inheritance or delegation chain.
#[derive(Clone)]
pub struct DispatchTable<Payload> {
    /// Dispatch strategy.
    pub kind: DispatchKind,
    /// Table name for identification and audit logs.
    pub name: String,
    /// Parent table for inheritance or delegation.
    pub parent: Option<Arc<DispatchTable<Payload>>>,
    /// Registered methods.
    pub methods: HashMap<MethodId, MethodEntry<Payload>>,
}

impl<Payload> DispatchTable<Payload> {
    /// Creates a dispatch table.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle};
    /// use std::collections::HashMap;
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let table = DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods);
    /// assert_eq!(table.name, "Example");
    /// ```
    ///
    /// # Notes
    ///
    /// - Audit events use the table's `name`.
    pub fn new(
        kind: DispatchKind,
        name: impl Into<String>,
        parent: Option<Arc<DispatchTable<Payload>>>,
        methods: HashMap<MethodId, MethodEntry<Payload>>,
    ) -> Self {
        Self {
            kind,
            name: name.into(),
            parent,
            methods,
        }
    }
}

/// Handle for an object that supports method dispatch.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle};
/// use std::collections::HashMap;
/// use std::sync::Arc;
///
/// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
///     Ok(obj.payload)
/// }
///
/// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
/// methods.insert("id".to_string(), id);
/// let table = Arc::new(DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods));
/// let handle = ObjectHandle::new(table, 10, 1);
/// assert_eq!(handle.shape_id, 1);
/// ```
///
/// # Notes
///
/// - The cache uses `shape_id` as part of the key.
#[derive(Clone)]
pub struct ObjectHandle<Value> {
    /// Table used for dispatch.
    pub table: Arc<DispatchTable<Value>>,
    /// Payload associated with the object.
    pub payload: Value,
    /// Shape identifier for the method cache.
    pub shape_id: u64,
}

impl<Payload> ObjectHandle<Payload> {
    /// For GC integration, store a `GcRef<T>` in `payload` and keep its `RootScope` alive.
    /// Creates an object handle.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle};
    /// use std::collections::HashMap;
    /// use std::sync::Arc;
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let table = Arc::new(DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods));
    /// let handle = ObjectHandle::new(table, 42, 7);
    /// assert_eq!(handle.shape_id, 7);
    /// ```
    ///
    /// # Notes
    ///
    /// - The handle takes ownership of the `payload`.
    pub fn new(table: Arc<DispatchTable<Payload>>, payload: Payload, shape_id: u64) -> Self {
        Self {
            table,
            payload,
            shape_id,
        }
    }

    /// Returns a handle with a transformed payload.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle};
    /// use std::collections::HashMap;
    /// use std::sync::Arc;
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let table = Arc::new(DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods));
    /// let handle = ObjectHandle::new(table, 10, 1).map_payload(|value| value + 1);
    /// assert_eq!(handle.payload, 11);
    /// ```
    ///
    /// # Notes
    ///
    /// - The transformed handle shares the same `table` and `shape_id`.
    pub fn map_payload(self, f: impl FnOnce(Payload) -> Payload) -> Self {
        Self {
            table: self.table,
            payload: f(self.payload),
            shape_id: self.shape_id,
        }
    }
}

/// Method cache key.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{MethodCacheKey, MethodId};
/// let key = MethodCacheKey {
///     shape_id: 10,
///     name: MethodId::from("id"),
/// };
/// assert_eq!(key.shape_id, 10);
/// ```
///
/// # Notes
///
/// - The pair of `shape_id` and `name` uniquely identifies an entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MethodCacheKey {
    /// Shape identifier.
    pub shape_id: u64,
    /// The method name.
    pub name: MethodId,
}

/// Minimal method cache.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::MethodCache;
/// let cache: MethodCache<i32> = MethodCache::default();
/// let _ = cache;
/// ```
///
/// # Notes
///
/// - Invalidate the cache explicitly when the table changes.
#[derive(Default)]
pub struct MethodCache<Payload> {
    /// Cached method entry.
    entries: HashMap<MethodCacheKey, MethodEntry<Payload>>,
}

impl<Payload> MethodCache<Payload> {
    /// Looks up a method in the cache.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{MethodCache, MethodCacheKey};
    /// let cache: MethodCache<i32> = MethodCache::default();
    /// let key = MethodCacheKey {
    ///     shape_id: 1,
    ///     name: "id".to_string(),
    /// };
    /// assert!(cache.lookup(&key).is_none());
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns `None` if the cache has no entry for the method.
    pub fn lookup(&self, key: &MethodCacheKey) -> Option<MethodEntry<Payload>> {
        self.entries.get(key).cloned()
    }

    /// Caches a method.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchError, MethodCache, MethodCacheKey, MethodEntry, ObjectHandle};
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    /// let mut cache: MethodCache<i32> = MethodCache::default();
    /// let key = MethodCacheKey {
    ///     shape_id: 1,
    ///     name: "id".to_string(),
    /// };
    /// let entry: MethodEntry<i32> = id;
    /// cache.record(key, entry);
    /// ```
    ///
    /// # Notes
    ///
    /// - Replaces the existing entry for the same key.
    pub fn record(&mut self, key: MethodCacheKey, entry: MethodEntry<Payload>) {
        self.entries.insert(key, entry);
    }

    /// Invalidates the cache.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchKind, DispatchTable, MethodCache};
    /// use std::collections::HashMap;
    /// let mut cache: MethodCache<i32> = MethodCache::default();
    /// let table = DispatchTable::new(DispatchKind::ClassBased, "Example", None, HashMap::new());
    /// cache.invalidate(&table);
    /// ```
    ///
    /// # Notes
    ///
    /// - Currently clears all entries.
    pub fn invalidate(&mut self, _table: &DispatchTable<Payload>) {
        self.entries.clear();
    }
}

/// Method dispatch error.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{DispatchError, DispatchErrorKind};
/// let error = DispatchError::new(DispatchErrorKind::MethodNotFound, "missing");
/// assert!(matches!(error.kind, DispatchErrorKind::MethodNotFound));
/// ```
///
/// # Notes
///
/// - The diagnostic uses the original error message.
#[derive(Debug, Clone)]
pub struct DispatchError {
    /// Failure kind.
    pub kind: DispatchErrorKind,
    /// Error message.
    pub message: String,
}

impl DispatchError {
    /// Creates a dispatch error from a kind and message.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchError, DispatchErrorKind};
    /// let error = DispatchError::new(DispatchErrorKind::RuntimeFailure, "panic");
    /// assert_eq!(error.message, "panic");
    /// ```
    ///
    /// # Notes
    ///
    /// - Accepts any `message` that implements `Into<String>`.
    pub fn new(kind: DispatchErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

/// Dispatch error kind.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::DispatchErrorKind;
/// let kind = DispatchErrorKind::ArityMismatch;
/// assert!(matches!(kind, DispatchErrorKind::ArityMismatch));
/// ```
///
/// # Notes
///
/// - `RuntimeFailure` represents an internal execution failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchErrorKind {
    /// The method was not found.
    MethodNotFound,
    /// The number of arguments did not match.
    ArityMismatch,
    /// An execution error occurred.
    RuntimeFailure,
    /// Parent lookup encountered a cycle or exceeded its depth limit.
    ResolutionLimit,
}

/// Method dispatch result.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::object::DispatchResult;
/// let result: DispatchResult<i32> = Ok(1);
/// assert_eq!(result.unwrap(), 1);
/// ```
///
/// # Notes
///
/// - Returns a [`DispatchError`] on failure.
pub type DispatchResult<T> = Result<T, DispatchError>;

/// Namespace for the `std.dsl.object` facade.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::Object;
/// let _ = Object;
/// ```
///
/// # Notes
///
/// - Exposes operations as associated functions.
pub struct Object;

impl Object {
    /// Resolves and invokes the specified method.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{
    ///     DispatchError, DispatchKind, DispatchTable, MethodEntry, Object, ObjectHandle,
    /// };
    /// use std::collections::HashMap;
    /// use std::sync::Arc;
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let table = Arc::new(DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods));
    /// let obj = ObjectHandle::new(table, 7, 1);
    /// let result = Object::call(obj, "id", vec![], None).unwrap();
    /// assert_eq!(result, 7);
    /// ```
    ///
    /// # Errors
    ///
    /// - Returns `MethodNotFound` if no method matches `name`.
    /// - Catches a panic during execution and returns `RuntimeFailure`.
    ///
    /// # Notes
    ///
    /// - Emits a `dsl.object.dispatch` audit event on every call.
    /// - If a cache is supplied, reuses lookup results by `shape_id` and `name`.
    pub fn call<Payload>(
        obj: ObjectHandle<Payload>,
        name: &str,
        args: Vec<Payload>,
        cache: Option<&mut MethodCache<Payload>>,
    ) -> DispatchResult<Payload> {
        let mut payload = AuditPayload::new(AUDIT_DSL_OBJECT_DISPATCH);
        payload.insert("dsl.object.method", JsonValue::String(name.to_string()));
        payload.insert("dsl.object.shape_id", JsonValue::from(obj.shape_id));
        payload.insert(
            "dsl.object.table",
            JsonValue::String(obj.table.name.clone()),
        );
        payload.insert(
            "dsl.object.kind",
            JsonValue::String(format!("{:?}", obj.table.kind)),
        );
        emit_audit(payload).map_err(|error| {
            DispatchError::new(
                DispatchErrorKind::RuntimeFailure,
                format!("object audit callback failed: {}", error.message),
            )
        })?;

        let key = MethodCacheKey {
            shape_id: obj.shape_id,
            name: name.to_string(),
        };
        if let Some(cache) = cache.as_ref() {
            if let Some(entry) = cache.lookup(&key) {
                return invoke_entry(entry, obj, args);
            }
        }
        let entry = try_lookup(obj.table.as_ref(), name)?.ok_or_else(|| {
            DispatchError::new(
                DispatchErrorKind::MethodNotFound,
                format!("method not found: {name}"),
            )
        })?;
        if let Some(cache) = cache {
            cache.record(key, entry);
        }
        invoke_entry(entry, obj, args)
    }

    /// Gets a reference to the method.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, Object};
    /// use std::collections::HashMap;
    ///
    /// fn id(obj: reml_runtime::dsl::ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let table = DispatchTable::new(DispatchKind::ClassBased, "Example", None, methods);
    /// let entry = Object::lookup(&table, "id");
    /// assert!(entry.is_some());
    /// ```
    ///
    /// # Notes
    ///
    /// - Retrieves the method without executing it.
    pub fn lookup<Payload>(
        table: &DispatchTable<Payload>,
        name: &str,
    ) -> Option<MethodEntry<Payload>> {
        try_lookup(table, name).ok().flatten()
    }

    /// Resolves a method and reports cycles or exhausted depth in parent lookup.
    pub fn try_lookup<Payload>(
        table: &DispatchTable<Payload>,
        name: &str,
    ) -> DispatchResult<Option<MethodEntry<Payload>>> {
        try_lookup(table, name)
    }

    /// Creates a class-based builder.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::Object;
    /// let builder = Object::class_builder::<i32>("Example");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a [`ClassBuilder`].
    pub fn class_builder<Payload>(name: impl Into<String>) -> ClassBuilder<Payload> {
        ClassBuilder::new(name)
    }

    /// Creates a prototype-based builder.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::Object;
    /// let builder = Object::prototype_builder::<i32>("Example");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Returns a [`PrototypeBuilder`].
    pub fn prototype_builder<Payload>(name: impl Into<String>) -> PrototypeBuilder<Payload> {
        PrototypeBuilder::new(name)
    }
}

/// Resolves a method by walking up the dispatch table's parent chain.
fn try_lookup<Payload>(
    table: &DispatchTable<Payload>,
    name: &str,
) -> DispatchResult<Option<MethodEntry<Payload>>> {
    const MAX_DISPATCH_DEPTH: usize = 1024;
    let mut current = table;
    let mut visited = HashSet::new();
    for _ in 0..MAX_DISPATCH_DEPTH {
        let identity = current as *const DispatchTable<Payload> as usize;
        if !visited.insert(identity) {
            return Err(DispatchError::new(
                DispatchErrorKind::ResolutionLimit,
                "dispatch parent cycle detected",
            ));
        }
        if let Some(entry) = current.methods.get(name) {
            return Ok(Some(*entry));
        }
        let Some(parent) = current.parent.as_deref() else {
            return Ok(None);
        };
        current = parent;
    }
    Err(DispatchError::new(
        DispatchErrorKind::ResolutionLimit,
        format!("dispatch parent depth exceeds {MAX_DISPATCH_DEPTH}"),
    ))
}

/// Executes the method entry and maps a panic to `RuntimeFailure`.
fn invoke_entry<Payload>(
    entry: MethodEntry<Payload>,
    obj: ObjectHandle<Payload>,
    args: Vec<Payload>,
) -> DispatchResult<Payload> {
    catch_unwind(AssertUnwindSafe(|| entry(obj, args))).unwrap_or_else(|_| {
        Err(DispatchError::new(
            DispatchErrorKind::RuntimeFailure,
            "method dispatch panicked",
        ))
    })
}

/// Builder for a class-based dispatch table.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{ClassBuilder, DispatchError, MethodEntry, ObjectHandle};
///
/// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
///     Ok(obj.payload)
/// }
///
/// let table = ClassBuilder::new("Example")
///     .method("id", id as MethodEntry<i32>)
///     .build();
/// assert_eq!(table.name, "Example");
/// ```
///
/// # Notes
///
/// - `build` creates a [`DispatchTable`].
#[derive(Clone)]
pub struct ClassBuilder<Value> {
    /// Class name.
    name: String,
    /// Parent table.
    parent: Option<Arc<DispatchTable<Value>>>,
    /// Methods to register.
    methods: HashMap<MethodId, MethodEntry<Value>>,
}

impl<Payload> ClassBuilder<Payload> {
    /// Creates a builder with the specified class name.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::ClassBuilder;
    /// let builder = ClassBuilder::<i32>::new("Example");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Starts with no parent table.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            parent: None,
            methods: HashMap::new(),
        }
    }

    /// Adds a method.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{ClassBuilder, DispatchError, MethodEntry, ObjectHandle};
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let builder = ClassBuilder::new("Example").method("id", id as MethodEntry<i32>);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Replaces an existing method with the same name.
    pub fn method(mut self, name: impl Into<String>, entry: MethodEntry<Payload>) -> Self {
        self.methods.insert(name.into(), entry);
        self
    }

    /// Sets the parent table.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{ClassBuilder, DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle};
    /// use std::collections::HashMap;
    /// use std::sync::Arc;
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let parent = Arc::new(DispatchTable::new(DispatchKind::ClassBased, "Parent", None, methods));
    /// let builder = ClassBuilder::new("Child").extend(parent);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Replaces the existing `parent`.
    pub fn extend(mut self, parent: Arc<DispatchTable<Payload>>) -> Self {
        self.parent = Some(parent);
        self
    }

    /// Builds the dispatch table.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{ClassBuilder, DispatchError, MethodEntry, ObjectHandle};
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let table = ClassBuilder::new("Example")
    ///     .method("id", id as MethodEntry<i32>)
    ///     .build();
    /// assert_eq!(table.name, "Example");
    /// ```
    ///
    /// # Notes
    ///
    /// - The resulting `DispatchTable` uses `ClassBased` dispatch.
    pub fn build(self) -> DispatchTable<Payload> {
        DispatchTable::new(
            DispatchKind::ClassBased,
            self.name,
            self.parent,
            self.methods,
        )
    }
}

/// Builder for a prototype-based dispatch table.
///
/// # Examples
///
/// ```rust
/// use reml_runtime::dsl::{DispatchError, MethodEntry, ObjectHandle, PrototypeBuilder};
///
/// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
///     Ok(obj.payload)
/// }
///
/// let table = PrototypeBuilder::new("Example")
///     .method("id", id as MethodEntry<i32>)
///     .build();
/// assert_eq!(table.name, "Example");
/// ```
///
/// # Notes
///
/// - `build` creates a [`DispatchTable`].
#[derive(Clone)]
pub struct PrototypeBuilder<Payload> {
    /// Prototype name.
    name: String,
    /// Table to delegate to.
    parent: Option<Arc<DispatchTable<Payload>>>,
    /// Methods to register.
    methods: HashMap<MethodId, MethodEntry<Payload>>,
}

impl<Payload> PrototypeBuilder<Payload> {
    /// Creates a builder with the specified prototype name.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::PrototypeBuilder;
    /// let builder = PrototypeBuilder::<i32>::new("Example");
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Starts with no parent table.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            parent: None,
            methods: HashMap::new(),
        }
    }

    /// Adds a method.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchError, MethodEntry, ObjectHandle, PrototypeBuilder};
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let builder = PrototypeBuilder::new("Example").method("id", id as MethodEntry<i32>);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Replaces an existing method with the same name.
    pub fn method(mut self, name: impl Into<String>, entry: MethodEntry<Payload>) -> Self {
        self.methods.insert(name.into(), entry);
        self
    }

    /// Sets the delegation table.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchKind, DispatchTable, DispatchError, MethodEntry, ObjectHandle, PrototypeBuilder};
    /// use std::collections::HashMap;
    /// use std::sync::Arc;
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let mut methods: HashMap<String, MethodEntry<i32>> = HashMap::new();
    /// methods.insert("id".to_string(), id);
    /// let parent = Arc::new(DispatchTable::new(DispatchKind::PrototypeBased, "Proto", None, methods));
    /// let builder = PrototypeBuilder::new("Child").delegate(parent);
    /// let _ = builder;
    /// ```
    ///
    /// # Notes
    ///
    /// - Replaces the existing `parent`.
    pub fn delegate(mut self, parent: Arc<DispatchTable<Payload>>) -> Self {
        self.parent = Some(parent);
        self
    }

    /// Builds the dispatch table.
    ///
    /// # Examples
    ///
    /// ```rust
    /// use reml_runtime::dsl::{DispatchError, MethodEntry, ObjectHandle, PrototypeBuilder};
    ///
    /// fn id(obj: ObjectHandle<i32>, _args: Vec<i32>) -> Result<i32, DispatchError> {
    ///     Ok(obj.payload)
    /// }
    ///
    /// let table = PrototypeBuilder::new("Example")
    ///     .method("id", id as MethodEntry<i32>)
    ///     .build();
    /// assert_eq!(table.name, "Example");
    /// ```
    ///
    /// # Notes
    ///
    /// - The resulting `DispatchTable` uses `PrototypeBased` dispatch.
    pub fn build(self) -> DispatchTable<Payload> {
        DispatchTable::new(
            DispatchKind::PrototypeBased,
            self.name,
            self.parent,
            self.methods,
        )
    }
}

impl IntoDiagnostic for DispatchError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let code = match self.kind {
            DispatchErrorKind::MethodNotFound | DispatchErrorKind::ArityMismatch => {
                "dsl.object.dispatch_failed"
            }
            DispatchErrorKind::RuntimeFailure => "dsl.object.runtime_failure",
            DispatchErrorKind::ResolutionLimit => "dsl.object.resolution_limit",
        };
        GuardDiagnostic {
            code,
            domain: "dsl",
            severity: DiagnosticSeverity::Error,
            message: self.message,
            notes: Vec::new(),
            extensions: JsonMap::new(),
            audit_metadata: JsonMap::new(),
        }
    }
}

#[cfg(test)]
mod cycle4_resolution_tests {
    use super::*;

    #[test]
    fn parent_lookup_rejects_paths_beyond_the_depth_limit() {
        let mut table = Arc::new(DispatchTable::<i32>::new(
            DispatchKind::ClassBased,
            "root",
            None,
            HashMap::new(),
        ));
        for index in 0..1024 {
            table = Arc::new(DispatchTable::new(
                DispatchKind::ClassBased,
                format!("child-{index}"),
                Some(table),
                HashMap::new(),
            ));
        }
        let error = Object::try_lookup(table.as_ref(), "missing").unwrap_err();
        assert_eq!(error.kind, DispatchErrorKind::ResolutionLimit);
    }
}
