#![allow(dead_code)]

//! Shared audit, stage, and error types for the `std.collections` collector facade.
//!
//! Provides the audit, diagnostic, stage profile, and error conversion behavior
//! used by individual collectors and re-exported by the facade.

use std::{fmt::Debug, io};

use super::super::{
    ensure::{DiagnosticNote, DiagnosticSeverity, GuardDiagnostic, IntoDiagnostic},
    iter::{
        EffectLabels, IterError, StageRequirement as IteratorStageRequirement,
        StageRequirementDescriptor,
    },
};
use crate::{
    audit::AuditEnvelope,
    capability::registry::{CapabilityError, CapabilityRegistry},
    collections::{
        audit_bridge::ChangeSet,
        mutable::table::{CsvRecordLocation, TableCsvError},
    },
    StageId, StageRequirement as RegistryStageRequirement,
};
use serde_json::{Map as JsonObject, Number, Value};

/// Effect marker for `Collector::with_capacity`.
pub const EFFECT_MARKER_WITH_CAPACITY: &str = "collector.effect.mem_reservation";
/// Effect marker for `Collector::reserve`.
pub const EFFECT_MARKER_RESERVE: &str = "collector.effect.reserve";
/// Effect marker for `Collector::finish`.
pub const EFFECT_MARKER_FINISH: &str = "collector.effect.finish";

/// Top-level key for audit extension metadata.
const COLLECTOR_EXTENSION_KEY: &str = "prelude.collector";
/// Key prefix for audit metadata.
const COLLECTOR_AUDIT_PREFIX: &str = "collector.";
/// Diagnostic code for a collection failure.
const COLLECTOR_DIAGNOSTIC_CODE: &str = "prelude.collector_failed";
/// Collector diagnostic domain.
const COLLECTOR_DIAGNOSTIC_DOMAIN: &str = "runtime";
/// Diagnostic code for an I/O failure in `Table.load_csv`.
const TABLE_LOAD_CSV_DIAGNOSTIC_CODE: &str = "collections.table.load_csv_failed";
/// ID of the audit capability.
const CORE_COLLECTIONS_AUDIT_CAPABILITY: &str = "collections.audit";
/// Effects required by the audit capability.
const CORE_COLLECTIONS_AUDIT_EFFECTS: [&str; 2] = ["audit", "mem"];

/// Result of a collection operation with audit information.
#[derive(Debug, Clone)]
pub struct CollectOutcome<C> {
    /// Collected value.
    value: C,
    /// Additional audit information.
    audit: CollectorAuditTrail,
}

/// A failed collection and the audit available when it stopped.
#[derive(Debug, Clone)]
pub struct CollectFailure<E> {
    pub error: E,
    pub audit: AuditEnvelope,
}

impl<C> CollectOutcome<C> {
    /// Creates a collection outcome.
    pub fn new(value: C, audit: CollectorAuditTrail) -> Self {
        Self { value, audit }
    }

    /// Borrows the result.
    pub fn value(&self) -> &C {
        &self.value
    }

    /// Returns the audit information.
    pub fn audit(&self) -> &CollectorAuditTrail {
        &self.audit
    }

    /// Extracts the value together with its audit information.
    pub fn into_parts(self) -> (C, CollectorAuditTrail) {
        (self.value, self.audit)
    }

    /// Projects to the public Reml shape and keeps internal audit types private.
    pub fn into_canonical_parts(self) -> (C, AuditEnvelope) {
        (self.value, self.audit.into_audit_envelope())
    }

    /// Maps the value while preserving audit information.
    pub fn map<U>(self, f: impl FnOnce(C) -> U) -> CollectOutcome<U> {
        let CollectOutcome { value, audit } = self;
        CollectOutcome {
            value: f(value),
            audit,
        }
    }

    /// Mutably borrows the audit information.
    pub fn audit_mut(&mut self) -> &mut CollectorAuditTrail {
        &mut self.audit
    }

    /// Records a change set and updates effect information.
    pub fn record_change_set(mut self, change_set: &ChangeSet) -> Self {
        self.audit.record_change_set(change_set);
        self
    }

    /// Validates the audit capability.
    pub fn ensure_audit_capability(self) -> Result<Self, CollectError> {
        if self.audit.effects.audit {
            ensure_collections_audit(&self.audit)?;
        }
        Ok(self)
    }
}

/// Stage information retained by a collector.
#[derive(Debug, Clone)]
pub struct CollectorStageProfile {
    /// Stage required by the collector.
    requirement: IteratorStageRequirement,
    /// Actual stage label.
    actual: &'static str,
    /// Required capability, if any.
    capability: Option<&'static str>,
    /// Collector kind.
    kind: CollectorKind,
}

impl CollectorStageProfile {
    /// Creates the default profile for a collector kind.
    pub fn for_kind(kind: CollectorKind) -> Self {
        let requirement = kind.default_requirement();
        let actual = kind.default_actual();
        let capability = kind.capability_id();
        Self {
            requirement,
            actual,
            capability,
            kind,
        }
    }

    /// Builds a snapshot for the audit log.
    pub fn snapshot(&self, source: impl Into<String>) -> CollectorStageSnapshot {
        CollectorStageSnapshot {
            required: self.requirement.descriptor(),
            actual: self.actual,
            capability: self.capability,
            kind: self.kind.as_str(),
            source: source.into(),
        }
    }

    /// Returns the stage requirement.
    pub fn requirement(&self) -> IteratorStageRequirement {
        self.requirement
    }

    /// Returns the collector kind.
    pub fn kind(&self) -> CollectorKind {
        self.kind
    }
}

/// Audit snapshot.
#[derive(Debug, Clone)]
pub struct CollectorStageSnapshot {
    /// Expected stage requirement.
    pub required: StageRequirementDescriptor,
    /// Actual stage label reported.
    pub actual: &'static str,
    /// Capability in use, if any.
    pub capability: Option<&'static str>,
    /// Label of the collector kind.
    pub kind: &'static str,
    /// Optional label identifying the snapshot's origin.
    pub source: String,
}

impl CollectorStageSnapshot {
    /// Checks for a stage mismatch.
    fn stage_mismatch(&self) -> bool {
        match self.required.mode {
            "exact" => self.actual != self.required.stage,
            "at_least" => stage_rank(self.actual) < stage_rank(self.required.stage),
            _ => false,
        }
    }
}

/// Converts a stage label to a rank for comparison.
fn stage_rank(stage: &str) -> u8 {
    match stage {
        "stable" => 3,
        "beta" => 2,
        "alpha" => 1,
        "experimental" => 0,
        _ => 0,
    }
}

/// Recorded collector effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CollectorEffectMarkers {
    /// Bytes reserved through `with_capacity` or `reserve`.
    pub mem_reservation: usize,
    /// Bytes allocated by `reserve` calls.
    pub reserve: usize,
    /// Number of `finish` calls.
    pub finish: usize,
    /// Number of interior mutations through `Cell`.
    pub cell_mutations: usize,
    /// Number of calls to clock APIs.
    pub time_calls: usize,
    /// Number of occurrences of `effect {io.blocking}`.
    pub io_blocking_ops: usize,
    /// Number of occurrences of `effect {io.async}`.
    pub io_async_ops: usize,
    /// Number of occurrences of `effect {security}`.
    pub security_checks: usize,
}

impl CollectorEffectMarkers {
    /// Records bytes added by `with_capacity` or `reserve`.
    pub fn record_mem_reservation(&mut self, amount: usize) {
        self.mem_reservation = self.mem_reservation.saturating_add(amount);
    }

    /// Records bytes added by `reserve`.
    pub fn record_reserve(&mut self, amount: usize) {
        self.reserve = self.reserve.saturating_add(amount);
    }

    /// Records a call to `finish`.
    pub fn record_finish(&mut self) {
        self.finish = self.finish.saturating_add(1);
    }

    /// Records an interior mutation through `Cell`.
    pub fn record_cell_op(&mut self) {
        self.cell_mutations = self.cell_mutations.saturating_add(1);
    }

    /// Records calls to clock APIs.
    pub fn record_time_call(&mut self, calls: usize) {
        if calls == 0 {
            return;
        }
        self.time_calls = self.time_calls.saturating_add(calls);
    }

    /// Records occurrences of `effect {io.blocking}`.
    pub fn record_io_blocking(&mut self) {
        self.io_blocking_ops = self.io_blocking_ops.saturating_add(1);
    }

    /// Records occurrences of `effect {io.async}`.
    pub fn record_io_async(&mut self) {
        self.io_async_ops = self.io_async_ops.saturating_add(1);
    }

    /// Records occurrences of `effect {security}`.
    pub fn record_security_check(&mut self) {
        self.security_checks = self.security_checks.saturating_add(1);
    }
}

/// Information retained for collector audits.
#[derive(Debug, Clone)]
pub struct CollectorAuditTrail {
    /// Collector kind.
    pub kind: CollectorKind,
    /// Snapshot of the stage requirement.
    pub stage: CollectorStageSnapshot,
    /// Effect labels observed during collection.
    pub effects: EffectLabels,
    /// Additional counters for individual effects.
    pub markers: CollectorEffectMarkers,
    pub(crate) items_accepted: Option<u64>,
}

impl CollectorAuditTrail {
    /// Creates collector audit information.
    pub fn new(
        kind: CollectorKind,
        stage: CollectorStageSnapshot,
        effects: EffectLabels,
        markers: CollectorEffectMarkers,
    ) -> Self {
        Self {
            kind,
            stage,
            effects,
            markers,
            items_accepted: None,
        }
    }

    /// Builds a JSON payload for diagnostic extensions.
    fn extension_payload(&self) -> JsonObject<String, Value> {
        let mut obj = JsonObject::new();
        obj.insert("kind".into(), Value::String(self.kind.as_str().into()));
        obj.insert(
            "stage_required".into(),
            Value::String(self.stage.required.stage.into()),
        );
        obj.insert(
            "stage_mode".into(),
            Value::String(self.stage.required.mode.into()),
        );
        obj.insert(
            "stage_actual".into(),
            Value::String(self.stage.actual.into()),
        );
        obj.insert(
            "stage_mismatch".into(),
            Value::Bool(self.stage.stage_mismatch()),
        );
        obj.insert(
            "capability".into(),
            self.stage
                .capability
                .map(|cap| Value::String(cap.into()))
                .unwrap_or(Value::Null),
        );
        obj.insert("source".into(), Value::String(self.stage.source.clone()));

        let mut effects = JsonObject::new();
        effects.insert("mem".into(), Value::Bool(self.effects.mem));
        effects.insert("write".into(), Value::Bool(self.effects.mutating));
        effects.insert("debug".into(), Value::Bool(self.effects.debug));
        effects.insert(
            "async_pending".into(),
            Value::Bool(self.effects.async_pending),
        );
        effects.insert("audit".into(), Value::Bool(self.effects.audit));
        effects.insert("cell".into(), Value::Bool(self.effects.cell));
        effects.insert("rc".into(), Value::Bool(self.effects.rc));
        effects.insert(
            "rc_ops".into(),
            Value::Number(Number::from(self.effects.rc_ops as u64)),
        );
        effects.insert("unicode".into(), Value::Bool(self.effects.unicode));
        effects.insert("transfer".into(), Value::Bool(self.effects.transfer));
        effects.insert("time".into(), Value::Bool(self.effects.time));
        effects.insert(
            "predicate_calls".into(),
            Value::Number(Number::from(self.effects.predicate_calls as u64)),
        );
        effects.insert(
            "mem_bytes".into(),
            Value::Number(Number::from(self.effects.mem_bytes as u64)),
        );
        effects.insert("io".into(), Value::Bool(self.effects.io));
        effects.insert("io_blocking".into(), Value::Bool(self.effects.io_blocking));
        effects.insert("io_async".into(), Value::Bool(self.effects.io_async));
        effects.insert("security".into(), Value::Bool(self.effects.security));
        effects.insert(
            "time_calls".into(),
            Value::Number(Number::from(self.effects.time_calls as u64)),
        );
        effects.insert(
            "io_blocking_calls".into(),
            Value::Number(Number::from(self.effects.io_blocking_calls as u64)),
        );
        effects.insert(
            "io_async_calls".into(),
            Value::Number(Number::from(self.effects.io_async_calls as u64)),
        );
        effects.insert(
            "security_events".into(),
            Value::Number(Number::from(self.effects.security_events as u64)),
        );
        obj.insert("effects".into(), Value::Object(effects));

        let mut markers = JsonObject::new();
        markers.insert(
            "mem_reservation".into(),
            Value::Number(Number::from(self.markers.mem_reservation as u64)),
        );
        markers.insert(
            "reserve".into(),
            Value::Number(Number::from(self.markers.reserve as u64)),
        );
        markers.insert(
            "finish".into(),
            Value::Number(Number::from(self.markers.finish as u64)),
        );
        markers.insert(
            "time_calls".into(),
            Value::Number(Number::from(self.effects.time_calls as u64)),
        );
        markers.insert(
            "io_blocking_ops".into(),
            Value::Number(Number::from(self.markers.io_blocking_ops as u64)),
        );
        markers.insert(
            "io_async_ops".into(),
            Value::Number(Number::from(self.markers.io_async_ops as u64)),
        );
        markers.insert(
            "security_checks".into(),
            Value::Number(Number::from(self.markers.security_checks as u64)),
        );
        obj.insert("markers".into(), Value::Object(markers));
        obj
    }

    /// Builds audit log metadata.
    fn audit_metadata(&self) -> JsonObject<String, Value> {
        let mut metadata = JsonObject::new();
        if let Some(count) = self.items_accepted {
            metadata.insert("collector.items_accepted".into(), Value::from(count));
        }
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}kind"),
            Value::String(self.kind.as_str().into()),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}stage.required"),
            Value::String(self.stage.required.stage.into()),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}stage.mode"),
            Value::String(self.stage.required.mode.into()),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}stage.actual"),
            Value::String(self.stage.actual.into()),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}stage.mismatch"),
            Value::Bool(self.stage.stage_mismatch()),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}stage.source"),
            Value::String(self.stage.source.clone()),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}capability"),
            self.stage
                .capability
                .map(|cap| Value::String(cap.into()))
                .unwrap_or(Value::Null),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.mem"),
            Value::Bool(self.effects.mem),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.mut"),
            Value::Bool(self.effects.mutating),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.debug"),
            Value::Bool(self.effects.debug),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.async_pending"),
            Value::Bool(self.effects.async_pending),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.audit"),
            Value::Bool(self.effects.audit),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.cell"),
            Value::Bool(self.effects.cell),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.rc"),
            Value::Bool(self.effects.rc),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.rc_ops"),
            Value::Number(Number::from(self.effects.rc_ops as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.transfer"),
            Value::Bool(self.effects.transfer),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.predicate_calls"),
            Value::Number(Number::from(self.effects.predicate_calls as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.mem_bytes"),
            Value::Number(Number::from(self.effects.mem_bytes as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io"),
            Value::Bool(self.effects.io),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io_blocking"),
            Value::Bool(self.effects.io_blocking),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io_async"),
            Value::Bool(self.effects.io_async),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.security"),
            Value::Bool(self.effects.security),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.time"),
            Value::Bool(self.effects.time),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.mem_reservation"),
            Value::Number(Number::from(self.markers.mem_reservation as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.reserve"),
            Value::Number(Number::from(self.markers.reserve as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.finish"),
            Value::Number(Number::from(self.markers.finish as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.cell_mutations"),
            Value::Number(Number::from(self.markers.cell_mutations as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.time_calls"),
            Value::Number(Number::from(self.effects.time_calls as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io_blocking_calls"),
            Value::Number(Number::from(self.effects.io_blocking_calls as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io_async_calls"),
            Value::Number(Number::from(self.effects.io_async_calls as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.security_events"),
            Value::Number(Number::from(self.effects.security_events as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io_blocking_ops"),
            Value::Number(Number::from(self.markers.io_blocking_ops as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.io_async_ops"),
            Value::Number(Number::from(self.markers.io_async_ops as u64)),
        );
        metadata.insert(
            format!("{COLLECTOR_AUDIT_PREFIX}effect.security_checks"),
            Value::Number(Number::from(self.markers.security_checks as u64)),
        );
        append_text_metadata(&mut metadata);
        metadata
    }

    /// Projects internal collector audit details to the public `AuditEnvelope` without losing information.
    pub fn into_audit_envelope(self) -> AuditEnvelope {
        let capability = self.stage.capability.map(str::to_string);
        let mut metadata = self.audit_metadata();
        metadata.insert(
            "collector.extensions".into(),
            Value::Object(self.extension_payload()),
        );
        AuditEnvelope::from_parts(metadata, None, None, capability)
    }

    /// Includes a diff in the effect metadata.
    pub fn record_change_set(&mut self, change_set: &ChangeSet) {
        let total = change_set.summary().total();
        if total > 0 {
            self.effects.audit = true;
        }
        self.effects.mem_bytes = self.effects.mem_bytes.saturating_add(total);
    }
}

/// Checks whether the audit capability requirements are satisfied.
fn ensure_collections_audit(audit: &CollectorAuditTrail) -> Result<(), CollectError> {
    let required_effects: Vec<String> = CORE_COLLECTIONS_AUDIT_EFFECTS
        .iter()
        .map(|value| value.to_string())
        .collect();
    CapabilityRegistry::registry()
        .verify_capability_stage(
            CORE_COLLECTIONS_AUDIT_CAPABILITY,
            RegistryStageRequirement::Exact(StageId::Stable),
            &required_effects,
        )
        .map(|_| ())
        .map_err(|err| {
            CollectError::capability_denied(CORE_COLLECTIONS_AUDIT_CAPABILITY, audit.clone(), err)
        })
}

/// Collector kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CollectorKind {
    /// Kind for `ListCollector`.
    List,
    /// Kind for `VecCollector`.
    Vec,
    /// Kind for `MapCollector`.
    Map,
    /// Kind for `SetCollector`.
    Set,
    /// Kind for `StringCollector`.
    String,
    /// Kind for `TableCollector`.
    Table,
    /// Kind for a histogram collector.
    Histogram,
    /// Kind for a numeric sequence collector.
    Numeric,
    /// Arbitrary label for a custom collector.
    Custom(&'static str),
}

impl CollectorKind {
    /// Returns the stage requirement.
    pub fn default_requirement(&self) -> IteratorStageRequirement {
        match self {
            CollectorKind::List | CollectorKind::Set => IteratorStageRequirement::Exact("stable"),
            CollectorKind::Numeric => IteratorStageRequirement::AtLeast("beta"),
            CollectorKind::Custom(_) => IteratorStageRequirement::AtLeast("beta"),
            _ => IteratorStageRequirement::AtLeast("beta"),
        }
    }

    /// Returns the actual stage label for auditing.
    pub fn default_actual(&self) -> &'static str {
        match self {
            CollectorKind::List | CollectorKind::Set => "stable",
            CollectorKind::Histogram => "experimental",
            CollectorKind::Numeric => "beta",
            CollectorKind::Custom(_) => "unknown",
            _ => "beta",
        }
    }

    /// Returns the capability ID, if any.
    pub fn capability_id(&self) -> Option<&'static str> {
        match self {
            CollectorKind::List => Some("collector.list"),
            CollectorKind::Vec => Some("collector.vec"),
            CollectorKind::Map => Some("collector.map"),
            CollectorKind::Set => Some("collector.set"),
            CollectorKind::String => Some("collector.string"),
            CollectorKind::Table => Some("collector.table"),
            CollectorKind::Histogram => Some("collector.histogram"),
            CollectorKind::Numeric => Some("math.collector"),
            CollectorKind::Custom(_) => None,
        }
    }

    /// Returns the label.
    pub fn as_str(&self) -> &'static str {
        match self {
            CollectorKind::List => "list",
            CollectorKind::Vec => "vec",
            CollectorKind::Map => "map",
            CollectorKind::Set => "set",
            CollectorKind::String => "string",
            CollectorKind::Table => "table",
            CollectorKind::Histogram => "histogram",
            CollectorKind::Numeric => "numeric",
            CollectorKind::Custom(_) => "custom",
        }
    }

    /// Display name.
    pub fn display_name(&self) -> &'static str {
        match self {
            CollectorKind::List => "ListCollector",
            CollectorKind::Vec => "VecCollector",
            CollectorKind::Map => "MapCollector",
            CollectorKind::Set => "SetCollector",
            CollectorKind::String => "StringCollector",
            CollectorKind::Table => "TableCollector",
            CollectorKind::Histogram => "HistogramCollector",
            CollectorKind::Numeric => "NumericCollector",
            CollectorKind::Custom(name) => name,
        }
    }
}

/// Contract for collector implementations.
pub trait Collector<T, C> {
    /// Collection error type.
    type Error: IntoDiagnostic;

    /// `@pure` initialization.
    fn create() -> Self
    where
        Self: Sized;

    /// `effect {mem}`: reserves initial capacity and records [`EFFECT_MARKER_WITH_CAPACITY`].
    fn with_capacity(capacity: usize) -> Self
    where
        Self: Sized,
    {
        let _ = capacity;
        Self::create()
    }

    /// `effect {mut}`: pushes a value into the collector.
    fn push(&mut self, value: T) -> Result<(), Self::Error>;

    /// `effect {mut, mem}`: reserves more capacity and records [`EFFECT_MARKER_RESERVE`].
    fn reserve(&mut self, additional: usize) -> Result<(), Self::Error> {
        let _ = additional;
        Ok(())
    }

    /// `effect {mem}`: finishes collection and records [`EFFECT_MARKER_FINISH`].
    fn finish(self) -> C
    where
        Self: Sized;

    /// `@pure`: transfers ownership directly as a lightweight alternative to `finish`.
    fn into_inner(self) -> C
    where
        Self: Sized,
    {
        self.finish()
    }

    /// Maps an iterator error to the collector's error type.
    fn iter_error(self, error: IterError) -> Self::Error
    where
        Self: Sized;
}

/// Converts a low-level CSV loader I/O error to a `GuardDiagnostic`.
pub fn table_load_csv_io_to_diagnostic(error: io::Error) -> GuardDiagnostic {
    let mut extensions = JsonObject::new();
    extensions.insert("source".into(), Value::String("Table::load_csv".into()));
    let format_location = |location: &CsvRecordLocation| {
        serde_json::json!({
            "data_record": location.data_record,
            "line": location.position.line,
            "byte_offset": location.position.byte_offset,
        })
    };
    let (code, message, notes) = match error
        .get_ref()
        .and_then(|cause| cause.downcast_ref::<TableCsvError>())
    {
        Some(details) => {
            extensions.insert("location".into(), format_location(&details.location));
            if let Some((key, first)) = &details.duplicate {
                extensions.insert("key".into(), Value::String(key.clone()));
                extensions.insert("first_location".into(), format_location(first));
            }
            (details.code, details.message.clone(), Vec::new())
        }
        None => {
            extensions.insert(
                "io_error_kind".into(),
                Value::String(format!("{:?}", error.kind())),
            );
            extensions.insert("io_error".into(), Value::String(error.to_string()));
            (
                TABLE_LOAD_CSV_DIAGNOSTIC_CODE,
                "Table.load_csv failed".into(),
                vec![DiagnosticNote::plain(format!("I/O error: {error}"))],
            )
        }
    };

    let mut audit_metadata = JsonObject::new();
    audit_metadata.insert(
        "collector.kind".into(),
        Value::String(CollectorKind::Table.as_str().into()),
    );
    audit_metadata.insert(
        "collector.stage.actual".into(),
        Value::String("beta".into()),
    );
    audit_metadata.insert(
        "collector.stage.source".into(),
        Value::String("Table::load_csv".into()),
    );

    GuardDiagnostic {
        code,
        domain: COLLECTOR_DIAGNOSTIC_DOMAIN,
        severity: DiagnosticSeverity::Error,
        message,
        notes,
        extensions: {
            let mut root = JsonObject::new();
            root.insert(COLLECTOR_EXTENSION_KEY.into(), Value::Object(extensions));
            root
        },
        audit_metadata,
    }
}

/// Kind of collection error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CollectErrorKind {
    /// Memory allocation failed.
    MemoryError,
    /// The collection exceeded its capacity limit.
    CapacityOverflow,
    /// A duplicate key was detected.
    DuplicateKey,
    /// The string encoding was invalid.
    InvalidEncoding,
    /// The iterator returned an error.
    IteratorFailure,
    /// The expected order was violated.
    UnstableOrder,
    /// Capability validation failed.
    CapabilityDenied,
    /// Collector-specific error kind.
    Custom(&'static str),
}

/// Collection failure kinds normalized to the public Reml constructor names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalCollectErrorKind {
    OutOfMemory,
    CapacityOverflow,
    DuplicateKey,
    InvalidEncoding,
    IteratorFailure,
    UnstableOrder,
    CapabilityDenied,
    Custom,
}

impl CanonicalCollectErrorKind {
    fn from_internal(kind: &CollectErrorKind) -> Self {
        match kind {
            CollectErrorKind::MemoryError => Self::OutOfMemory,
            CollectErrorKind::CapacityOverflow => Self::CapacityOverflow,
            CollectErrorKind::DuplicateKey => Self::DuplicateKey,
            CollectErrorKind::InvalidEncoding => Self::InvalidEncoding,
            CollectErrorKind::IteratorFailure => Self::IteratorFailure,
            CollectErrorKind::UnstableOrder => Self::UnstableOrder,
            CollectErrorKind::CapabilityDenied => Self::CapabilityDenied,
            CollectErrorKind::Custom(_) => Self::Custom,
        }
    }
}

/// Public read-only representation of `CollectError` used at the provider boundary.
#[derive(Debug, Clone)]
pub struct CanonicalCollectError {
    pub kind: CanonicalCollectErrorKind,
    pub message: String,
    pub detail: Option<String>,
    pub audit: AuditEnvelope,
    pub key: Option<String>,
    pub capability: Option<String>,
}

impl CollectErrorKind {
    /// Returns the label.
    pub fn as_str(&self) -> &'static str {
        match self {
            CollectErrorKind::MemoryError => "memory_error",
            CollectErrorKind::CapacityOverflow => "capacity_overflow",
            CollectErrorKind::DuplicateKey => "duplicate_key",
            CollectErrorKind::InvalidEncoding => "invalid_encoding",
            CollectErrorKind::IteratorFailure => "iterator_failure",
            CollectErrorKind::UnstableOrder => "unstable_order",
            CollectErrorKind::CapabilityDenied => "capability_denied",
            CollectErrorKind::Custom(label) => label,
        }
    }
}

/// Standard error returned by a collector.
#[derive(Debug, Clone)]
pub struct CollectError {
    kind: CollectErrorKind,
    message: Box<str>,
    detail: Option<Box<str>>,
    audit: Box<CollectorAuditTrail>,
    error_key: Option<Box<str>>,
    capability: Option<Box<str>>,
}

impl CollectError {
    /// Creates a collection error.
    pub fn new(
        kind: CollectErrorKind,
        message: impl Into<String>,
        audit: CollectorAuditTrail,
    ) -> Self {
        Self {
            kind,
            message: message.into().into_boxed_str(),
            detail: None,
            audit: Box::new(audit),
            error_key: None,
            capability: None,
        }
    }

    /// Attaches additional detail.
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into().into_boxed_str());
        self
    }

    /// Adds the key associated with the error, such as a duplicate key.
    pub fn with_error_key(mut self, key: impl Into<String>) -> Self {
        self.error_key = Some(key.into().into_boxed_str());
        self
    }

    /// Attaches a capability name.
    pub fn with_capability(mut self, capability: impl Into<String>) -> Self {
        self.capability = Some(capability.into().into_boxed_str());
        self
    }

    /// Builds an error for a denied capability.
    pub fn capability_denied(
        capability: impl Into<String>,
        audit: CollectorAuditTrail,
        source: CapabilityError,
    ) -> Self {
        let capability = capability.into();
        CollectError {
            kind: CollectErrorKind::CapabilityDenied,
            message: format!("Capability '{capability}' denied: {source}").into_boxed_str(),
            detail: Some(source.to_string().into_boxed_str()),
            audit: Box::new(audit),
            error_key: None,
            capability: Some(capability.into_boxed_str()),
        }
    }

    /// Returns the error kind.
    pub fn kind(&self) -> &CollectErrorKind {
        &self.kind
    }

    /// Returns the audit information.
    pub fn audit(&self) -> &CollectorAuditTrail {
        &self.audit
    }

    /// Projects the internal runtime representation to the public Reml read-only record without losing information.
    pub fn into_canonical(self) -> CanonicalCollectError {
        let CollectError {
            kind,
            message,
            detail,
            audit,
            error_key,
            capability,
        } = self;
        let canonical_kind = CanonicalCollectErrorKind::from_internal(&kind);
        let internal_kind = kind.as_str().to_string();
        let mut audit = audit.into_audit_envelope();
        audit.insert_metadata(
            "collector.error.internal_kind",
            Value::String(internal_kind.clone()),
        );
        let detail = match (detail, kind) {
            (Some(detail), CollectErrorKind::Custom(label)) => {
                Some(format!("{detail}; internal custom kind: {label}"))
            }
            (None, CollectErrorKind::Custom(label)) => {
                Some(format!("internal custom kind: {label}"))
            }
            (detail, _) => detail.map(Into::into),
        };
        CanonicalCollectError {
            kind: canonical_kind,
            message: message.into(),
            detail,
            audit,
            key: error_key.map(Into::into),
            capability: capability.map(Into::into),
        }
    }

    /// Converts an internal runtime `IterError` to a public `CollectError`.
    pub fn from_iter_error(
        audit: CollectorAuditTrail,
        message: impl Into<String>,
        error: IterError,
    ) -> Self {
        Self::new(CollectErrorKind::IteratorFailure, message, audit)
            .with_detail(format!("{error:?}"))
    }
}

impl IntoDiagnostic for CollectError {
    fn into_diagnostic(self) -> GuardDiagnostic {
        let CollectError {
            kind,
            message,
            detail,
            audit,
            error_key,
            capability,
        } = self;

        let mut extensions = audit.extension_payload();
        if let Some(key) = error_key.as_ref() {
            extensions.insert("error_key".into(), Value::String(key.to_string()));
        }
        if let Some(cap) = capability.as_ref() {
            extensions.insert(
                "collector.capability".into(),
                Value::String(cap.to_string()),
            );
        }
        extensions.insert("error_kind".into(), Value::String(kind.as_str().into()));
        extensions.insert("message".into(), Value::String(message.to_string()));
        if let Some(detail) = detail.as_ref() {
            extensions.insert("detail".into(), Value::String(detail.to_string()));
        }

        let mut metadata = audit.audit_metadata();
        if let Some(key) = error_key {
            metadata.insert(
                format!("{COLLECTOR_AUDIT_PREFIX}error.key"),
                Value::String(key.into()),
            );
        }
        if let Some(cap) = capability {
            metadata.insert(
                format!("{COLLECTOR_AUDIT_PREFIX}capability"),
                Value::String(cap.into()),
            );
        }

        GuardDiagnostic {
            code: COLLECTOR_DIAGNOSTIC_CODE,
            domain: COLLECTOR_DIAGNOSTIC_DOMAIN,
            severity: DiagnosticSeverity::Error,
            message: format!("{} failed: {}", audit.kind.display_name(), message),
            notes: Vec::new(),
            extensions: {
                let mut root = JsonObject::new();
                root.insert(COLLECTOR_EXTENSION_KEY.into(), Value::Object(extensions));
                root
            },
            audit_metadata: metadata,
        }
    }
}

/// Incorporates additional string audit metadata.
fn append_text_metadata(metadata: &mut JsonObject<String, Value>) {
    if let Some(extra) = crate::text_audit::take() {
        for (key, value) in extra {
            metadata.insert(key, value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collections::mutable::RuntimeVec;
    use crate::prelude::collectors::{
        map_from_iter, map_from_pairs, map_keys, table_load_csv, table_to_map, vec_to_list, List,
        ListCollector, Set, Table,
    };

    fn list_audit() -> CollectorAuditTrail {
        ListCollector::<i32>::create().finish().into_parts().1
    }

    #[test]
    fn canonical_outcome_projects_collector_audit_without_information_loss() {
        let (value, envelope) = CollectOutcome::new(42, list_audit()).into_canonical_parts();
        assert_eq!(value, 42);
        assert_eq!(
            envelope.metadata.get("collector.kind"),
            Some(&Value::String("list".into()))
        );
        assert!(envelope.metadata.contains_key("collector.extensions"));
        assert_eq!(envelope.capability.as_deref(), Some("collector.list"));
        envelope.validate().expect("canonical audit envelope");
        envelope.round_trip_json().expect("audit JSON round trip");
    }

    #[test]
    fn canonical_collect_error_normalizes_kind_and_preserves_unknown_detail() {
        let memory = CollectError::new(CollectErrorKind::MemoryError, "allocation", list_audit())
            .into_canonical();
        assert_eq!(memory.kind, CanonicalCollectErrorKind::OutOfMemory);
        assert_eq!(
            memory.audit.metadata.get("collector.error.internal_kind"),
            Some(&Value::String("memory_error".into()))
        );

        let custom = CollectError::new(
            CollectErrorKind::Custom("vendor-limit"),
            "custom failure",
            list_audit(),
        )
        .with_detail("opaque payload")
        .with_error_key("key-7")
        .with_capability("collector.custom")
        .into_canonical();
        assert_eq!(custom.kind, CanonicalCollectErrorKind::Custom);
        assert!(custom
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("vendor-limit")));
        assert_eq!(custom.key.as_deref(), Some("key-7"));
        assert_eq!(custom.capability.as_deref(), Some("collector.custom"));
    }

    #[test]
    fn iter_error_projects_to_public_iterator_failure_with_payload() {
        let error = CollectError::from_iter_error(
            list_audit(),
            "iterator failed",
            IterError::invalid_range_step(0),
        )
        .into_canonical();
        assert_eq!(error.kind, CanonicalCollectErrorKind::IteratorFailure);
        assert!(error
            .detail
            .as_deref()
            .is_some_and(|detail| detail.contains("InvalidRangeStep") && detail.contains('0')));
    }

    #[test]
    fn map_from_pairs_detects_duplicate_key() {
        let pairs = List::from_vec(vec![("dup".to_string(), 1), ("dup".to_string(), 2)]);
        let err = map_from_pairs(pairs).expect_err("duplicate key should fail");
        assert_eq!(err.kind(), &CollectErrorKind::DuplicateKey);
    }

    #[test]
    fn map_from_iter_detects_duplicate_key() {
        let pairs = vec![("dup".to_string(), 1), ("dup".to_string(), 2)];
        let err = map_from_iter(pairs).expect_err("duplicate key should fail");
        assert_eq!(err.kind(), &CollectErrorKind::DuplicateKey);
    }

    #[test]
    fn conversion_helpers_round_trip() {
        let list = vec_to_list(RuntimeVec::from(vec![1, 2, 3]));
        assert_eq!(list.to_vec(), vec![1, 2, 3]);

        let map = map_from_iter(vec![("beta".to_string(), 2), ("alpha".to_string(), 1)])
            .expect("map_from_iter should succeed");
        let keys = map_keys(&map).into_set().into_iter().collect::<Vec<_>>();
        assert_eq!(keys, vec!["alpha".to_string(), "beta".to_string()]);

        let mut table = Table::new();
        table.insert("b".to_string(), 20);
        table.insert("a".to_string(), 10);
        let converted = table_to_map(&table).into_map();
        assert_eq!(
            converted.into_iter().collect::<Vec<_>>(),
            vec![("a".to_string(), 10), ("b".to_string(), 20)]
        );
    }

    #[test]
    fn std_collections_first_gate_container_root() {
        let list = List::empty()
            .push_back(1_i64)
            .push_back(2_i64)
            .push_back(3_i64)
            .push_back(4_i64);
        let appended = list.concat(&List::singleton(5_i64));
        assert_eq!(appended.to_vec(), vec![1, 2, 3, 4, 5]);

        let map = map_from_pairs(List::from_vec(vec![
            ("alpha".to_string(), 1_i64),
            ("beta".to_string(), 2_i64),
        ]))
        .expect("map_from_pairs should succeed");
        assert_eq!(map.get(&"alpha".to_string()), Some(&1));
        assert_eq!(
            map.clone().into_iter().collect::<Vec<_>>(),
            vec![("alpha".to_string(), 1), ("beta".to_string(), 2)]
        );

        let lhs = Set::new()
            .insert(1_i64)
            .insert(2_i64)
            .insert(3_i64)
            .insert(4_i64);
        let rhs = Set::new().insert(2_i64);
        let diff = lhs.diff(&rhs);
        assert_eq!(diff.into_iter().collect::<Vec<_>>(), vec![1, 3, 4]);
    }

    #[test]
    fn table_load_csv_converts_io_error_to_guard_diagnostic() {
        let missing =
            std::path::PathBuf::from("/tmp/reml-collections-missing-table-load-csv-fixture.csv");
        let err = table_load_csv(&missing).expect_err("missing file should fail");
        assert_eq!(err.code, TABLE_LOAD_CSV_DIAGNOSTIC_CODE);
        assert_eq!(err.domain, COLLECTOR_DIAGNOSTIC_DOMAIN);
        assert_eq!(err.severity, DiagnosticSeverity::Error);
    }
}
