#![allow(dead_code)]

//! `std.collections` collector facade.
//!
//! Re-exports the first-gate collectors, extension collectors, and shared audit types.
//! The private `shared_audit_lane` module implements common audit, stage, and error behavior.
//! This module declares the implementations and exposes the shared API.

mod extension_lane;
mod first_gate_lane;
mod list;
mod map;
mod numeric;
mod set;
mod shared_audit_lane;
mod string;
mod table;
mod vec;

pub use extension_lane::{
    table_load_csv, table_load_csv_with_header, table_to_map, Table, TableCollector,
};
pub use first_gate_lane::{
    map_from_iter, map_from_pairs, map_keys, vec_to_list, List, ListCollector, Map, MapCollector,
    Set, SetCollector,
};
pub use numeric::NumericCollector;
pub use shared_audit_lane::{
    table_load_csv_io_to_diagnostic, CanonicalCollectError, CanonicalCollectErrorKind,
    CollectError, CollectErrorKind, CollectFailure, CollectOutcome, Collector, CollectorAuditTrail,
    CollectorEffectMarkers, CollectorKind, CollectorStageProfile, CollectorStageSnapshot,
    EFFECT_MARKER_FINISH, EFFECT_MARKER_RESERVE, EFFECT_MARKER_WITH_CAPACITY,
};
pub use string::{StringCollector, StringError, StringErrorRecord};
pub use vec::VecCollector;

pub(super) use super::ensure::GuardDiagnostic;
