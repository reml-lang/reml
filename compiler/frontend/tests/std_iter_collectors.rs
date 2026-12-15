//! Snapshot tests for the effect logs of `ListCollector` and `VecCollector`.

use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};
use uuid::Uuid;

use reml_frontend::pipeline::{AuditEmitter, PipelineDescriptor};
use reml_runtime::collections::persistent::btree::PersistentMap;
use reml_runtime::config::{
    resolve_compat, CompatibilityLayer, ConfigCompatibility, ConfigFormat, ResolveCompatOptions,
};
use reml_runtime_ffi::prelude::{
    collectors::{
        map_from_pairs, table_load_csv, table_to_map, CollectErrorKind, CollectOutcome,
        CollectorAuditTrail, CollectorEffectMarkers, CollectorKind, CollectorStageProfile,
        ListCollector, MapCollector, SetCollector, StringCollector, Table, TableCollector,
        VecCollector,
    },
    iter::{EffectLabels, Iter},
    Collector, GuardDiagnostic, IntoDiagnostic,
};

fn normalize_newlines(value: &str) -> String {
    value.replace("\r\n", "\n")
}

fn render_snapshot<T>(
    outcome: CollectOutcome<T>,
    value_renderer: impl FnOnce(T) -> serde_json::Value,
) -> serde_json::Value {
    let (value, audit) = outcome.into_parts();
    let stage = &audit.stage;
    let stage_kind = stage.kind;
    let stage_source = stage.source.clone();
    json!({
        "kind": audit.kind.as_str(),
        "stage": {
            "required": {
                "mode": stage.required.mode,
                "stage": stage.required.stage,
            },
            "actual": stage.actual,
            "capability": stage.capability,
            "kind": stage_kind,
            "source": stage_source,
        },
        "effects": {
            "mem": audit.effects.mem,
            "mutating": audit.effects.mutating,
            "debug": audit.effects.debug,
            "async_pending": audit.effects.async_pending,
            "audit": audit.effects.audit,
            "cell": audit.effects.cell,
            "rc": audit.effects.rc,
            "rc_ops": audit.effects.rc_ops,
            "unicode": audit.effects.unicode,
            "io": audit.effects.io,
            "io_blocking": audit.effects.io_blocking,
            "io_async": audit.effects.io_async,
            "security": audit.effects.security,
            "transfer": audit.effects.transfer,
            "fs_sync": audit.effects.fs_sync,
            "time": audit.effects.time,
            "time_calls": audit.effects.time_calls,
            "io_blocking_calls": audit.effects.io_blocking_calls,
            "io_async_calls": audit.effects.io_async_calls,
            "fs_sync_calls": audit.effects.fs_sync_calls,
            "security_events": audit.effects.security_events,
            "predicate_calls": audit.effects.predicate_calls,
            "mem_bytes": audit.effects.mem_bytes,
        },
        "markers": {
            "mem_reservation": audit.markers.mem_reservation,
            "reserve": audit.markers.reserve,
            "finish": audit.markers.finish,
            "cell_mutations": audit.markers.cell_mutations,
            "time_calls": audit.effects.time_calls,
            "io_blocking_ops": audit.markers.io_blocking_ops,
            "io_async_ops": audit.markers.io_async_ops,
            "security_checks": audit.markers.security_checks,
        },
        "value": value_renderer(value),
    })
}

fn collect_list_baseline() -> String {
    let mut collector = ListCollector::create();
    collector.push(1).unwrap();
    collector.push(2).unwrap();
    collector.push(3).unwrap();
    let snapshot = render_snapshot(collector.finish(), |list| json!(list.into_vec()));
    serde_json::to_string_pretty(&snapshot).unwrap()
}

fn collect_vec_mem_reservation() -> String {
    let mut collector = VecCollector::with_capacity(4);
    collector.push(10).unwrap();
    collector.push(20).unwrap();
    collector.reserve(2).unwrap();
    collector.push(30).unwrap();
    let snapshot = render_snapshot(collector.finish(), |vec| json!(vec.into_inner()));
    serde_json::to_string_pretty(&snapshot).unwrap()
}

fn render_error_snapshot(diag: GuardDiagnostic) -> serde_json::Value {
    diag.into_json()
}

fn collect_map_duplicate() -> String {
    let mut collector = MapCollector::create();
    collector.push(("dup".to_string(), 1)).unwrap();
    let err = collector.push(("dup".to_string(), 2)).unwrap_err();
    let diag = err.into_diagnostic();
    serde_json::to_string_pretty(&render_error_snapshot(diag)).unwrap()
}

fn collect_set_stage() -> String {
    let mut collector = SetCollector::create();
    collector.push(5).unwrap();
    collector.push(5).unwrap();
    collector.push(1).unwrap();
    collector.push(3).unwrap();
    let snapshot = render_snapshot(collector.finish(), |set| {
        json!(set.into_set().into_iter().collect::<Vec<_>>())
    });
    serde_json::to_string_pretty(&snapshot).unwrap()
}

fn collect_string_invalid() -> String {
    let mut collector = StringCollector::create();
    collector.push(0xC3).unwrap();
    let err = collector.push(0x28).unwrap_err();
    let diag = err.into_diagnostic();
    serde_json::to_string_pretty(&render_error_snapshot(diag)).unwrap()
}

fn collect_table_baseline() -> String {
    let mut collector = TableCollector::create();
    collector.push(("first".to_string(), 10)).unwrap();
    collector.push(("second".to_string(), 20)).unwrap();
    let snapshot = render_snapshot(collector.finish(), |table| json!(table.into_entries()));
    serde_json::to_string_pretty(&snapshot).unwrap()
}

fn collect_table_duplicate() -> String {
    let mut collector = TableCollector::create();
    collector.push(("dup".to_string(), 1)).unwrap();
    let err = collector.push(("dup".to_string(), 2)).unwrap_err();
    let diag = err.into_diagnostic();
    serde_json::to_string_pretty(&render_error_snapshot(diag)).unwrap()
}

fn config_compat_audit_event() -> String {
    let descriptor = PipelineDescriptor::new(
        Path::new("tests/snapshots/config_compat/sample.reml"),
        Uuid::nil(),
        "parse",
        "cli",
        "reml_frontend",
        "reml_frontend --config-compat json-relaxed sample.reml",
        "4.0.0-alpha",
    );
    let resolved = resolve_compat(ResolveCompatOptions {
        format: ConfigFormat::Json,
        cli: Some(CompatibilityLayer::new(
            ConfigCompatibility::relaxed_json(),
            Some("json-relaxed".to_string()),
        )),
        env: None,
        manifest: None,
        stage: reml_runtime_core::stage::StageId::Beta,
    });
    let mut emitter = AuditEmitter::new(Vec::new(), true);
    emitter
        .config_compat_changed(&descriptor, &resolved)
        .expect("emit audit event");
    let buffer = emitter.into_inner().unwrap_or_default();
    let payload = String::from_utf8(buffer).expect("utf-8 payload");
    let event_line = payload.lines().next().unwrap_or_default();
    let mut event: Value = serde_json::from_str(event_line).expect("audit json");
    if let Some(obj) = event.as_object_mut() {
        obj.insert("timestamp".to_string(), json!("2025-01-01T00:00:00Z"));
        if let Some(envelope) = obj.get_mut("envelope").and_then(Value::as_object_mut) {
            envelope.insert(
                "audit_id".to_string(),
                json!("00000000-0000-0000-0000-000000000000"),
            );
            if let Some(metadata) = envelope.get_mut("metadata").and_then(Value::as_object_mut) {
                metadata.insert("timestamp".to_string(), json!("2025-01-01T00:00:00Z"));
            }
        }
    }
    serde_json::to_string_pretty(&event).unwrap()
}

fn flatten_config_tree(value: &Value) -> BTreeMap<String, Value> {
    fn flatten_value(value: &Value, path: &str, out: &mut BTreeMap<String, Value>) {
        match value {
            Value::Object(entries) => {
                if entries.is_empty() {
                    let key = if path.is_empty() { "$" } else { path };
                    out.insert(key.to_string(), Value::Object(serde_json::Map::new()));
                }
                for (key, child) in entries {
                    let next = if path.is_empty() {
                        key.clone()
                    } else {
                        format!("{path}.{key}")
                    };
                    flatten_value(child, &next, out);
                }
            }
            Value::Array(items) => {
                if items.is_empty() {
                    let key = if path.is_empty() { "$" } else { path };
                    out.insert(key.to_string(), Value::Array(vec![]));
                    return;
                }
                for (index, child) in items.iter().enumerate() {
                    let next = if path.is_empty() {
                        format!("[{index}]")
                    } else {
                        format!("{path}[{index}]")
                    };
                    flatten_value(child, &next, out);
                }
            }
            _ => {
                let key = if path.is_empty() { "$" } else { path };
                out.insert(key.to_string(), value.clone());
            }
        }
    }

    let mut flattened = BTreeMap::new();
    flatten_value(value, "", &mut flattened);
    flattened
}

fn config_diff_report() -> String {
    let base: Value = serde_json::from_str(include_str!(
        "../../../libraries/std/config/tests/examples/cli/config_old.json"
    ))
    .expect("config_old fixture");
    let target: Value = serde_json::from_str(include_str!(
        "../../../libraries/std/config/tests/examples/cli/config_new.json"
    ))
    .expect("config_new fixture");
    let base_map = PersistentMap::from_map(flatten_config_tree(&base));
    let target_map = PersistentMap::from_map(flatten_config_tree(&target));
    let change_set = base_map
        .diff_change_set(&target_map)
        .expect("change_set diff");
    let summary = change_set.summary();
    let payload = json!({
        "kind": "config_diff",
        "summary": {
            "added": summary.added,
            "removed": summary.removed,
            "updated": summary.updated,
            "total": summary.total()
        },
        "change_set": change_set.to_value()
    });
    serde_json::to_string_pretty(&payload).unwrap()
}

fn custom_snapshot(
    kind: CollectorKind,
    source: &'static str,
    effects: EffectLabels,
    mut markers: CollectorEffectMarkers,
    value: Value,
) -> Value {
    markers.record_finish();
    let stage = CollectorStageProfile::for_kind(kind);
    debug_assert!(effects.cell || effects.rc || effects.audit || effects.mem || effects.mutating);
    let audit = CollectorAuditTrail::new(kind, stage.snapshot(source), effects, markers);
    debug_assert_eq!(effects.cell, audit.effects.cell, "cell effect mismatch");
    debug_assert_eq!(effects.rc, audit.effects.rc, "rc effect mismatch");
    debug_assert_eq!(effects.rc_ops, audit.effects.rc_ops, "rc ops mismatch");
    debug_assert_eq!(
        markers.cell_mutations, audit.markers.cell_mutations,
        "cell mutation markers mismatch"
    );
    render_snapshot(CollectOutcome::new(value, audit), |val| val)
}

fn collect_cell_ref_effects() -> String {
    let effects = EffectLabels {
        mem: false,
        mutating: true,
        debug: false,
        async_pending: false,
        audit: false,
        cell: true,
        rc: true,
        unicode: false,
        io: false,
        io_blocking: false,
        io_async: false,
        security: false,
        transfer: false,
        fs_sync: false,
        mem_bytes: 0,
        predicate_calls: 0,
        rc_ops: 2,
        time: false,
        time_calls: 0,
        io_blocking_calls: 0,
        io_async_calls: 0,
        fs_sync_calls: 0,
        security_events: 0,
    };
    let mut markers = CollectorEffectMarkers::default();
    markers.record_cell_op();
    markers.record_cell_op();
    let snapshot = custom_snapshot(
        CollectorKind::Custom("cell_ref"),
        "CellRefCollector::finish",
        effects,
        markers,
        json!({
            "cells": [
                {"id": "config", "value": 1},
                {"id": "tunable", "value": 2}
            ],
            "refs": [
                {"id": "shared_config", "state": "borrowed_mut"},
                {"id": "readonly_cache", "state": "borrowed"}
            ]
        }),
    );
    serde_json::to_string_pretty(&snapshot).unwrap()
}

fn table_csv_import() -> String {
    let effects = EffectLabels {
        mem: true,
        mutating: true,
        debug: false,
        async_pending: false,
        audit: true,
        cell: false,
        rc: false,
        unicode: false,
        io: true,
        io_blocking: false,
        io_async: false,
        security: false,
        transfer: false,
        fs_sync: false,
        mem_bytes: 128,
        predicate_calls: 0,
        rc_ops: 0,
        time: false,
        time_calls: 0,
        io_blocking_calls: 0,
        io_async_calls: 0,
        fs_sync_calls: 0,
        security_events: 0,
    };
    let markers = CollectorEffectMarkers::default();
    let mut snapshot = custom_snapshot(
        CollectorKind::Table,
        "TableCollector::csv_import",
        effects,
        markers,
        json!({
            "rows": [
                {"id": "alpha", "columns": ["alpha", 10]},
                {"id": "beta", "columns": ["beta", 20]},
                {"id": "gamma", "columns": ["gamma", 30]}
            ]
        }),
    );
    if let Some(obj) = snapshot.as_object_mut() {
        obj.insert(
            "metrics".into(),
            json!({
                "table": {
                    "insert_per_sec": 2048.0,
                    "insert_total": 2048,
                    "insert_duration_ms": 1000.0
                },
                "csv": {
                    "load_latency_ms": 120.0,
                    "rows": 2048
                }
            }),
        );
    }
    serde_json::to_string_pretty(&snapshot).unwrap()
}

#[test]
fn std_iter_collectors_snapshot() {
    let cases = vec![
        ("collect_list_baseline", collect_list_baseline()),
        ("collect_vec_mem_reservation", collect_vec_mem_reservation()),
        ("collect_map_duplicate", collect_map_duplicate()),
        ("collect_set_stage", collect_set_stage()),
        ("collect_string_invalid", collect_string_invalid()),
        ("collect_table_baseline", collect_table_baseline()),
        ("collect_table_duplicate", collect_table_duplicate()),
        ("collect_cell_ref_effects", collect_cell_ref_effects()),
        ("table_csv_import", table_csv_import()),
        ("config_compat_event", config_compat_audit_event()),
        ("config_diff_report", config_diff_report()),
    ];
    let actual = cases
        .into_iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");

    const SNAPSHOT: &str = include_str!("__snapshots__/std_iter_collectors.snap");
    let expected = normalize_newlines(SNAPSHOT);
    let expected = expected.trim_end_matches('\n');
    assert_eq!(
        actual, expected,
        "std_iter_collectors snap が変更されました"
    );
}

#[test]
fn iter_collect_map_round_trip() {
    let iter = Iter::from_list(vec![("alpha".to_string(), 10), ("beta".to_string(), 20)]);
    let (map, _) = iter.collect_map().unwrap().into_parts();
    let converted: BTreeMap<String, i32> = map.into_map();
    assert_eq!(converted.get("alpha"), Some(&10));
    assert_eq!(converted.get("beta"), Some(&20));
}

#[test]
fn iter_collect_map_duplicate_key() {
    let iter = Iter::from_list(vec![("dup".to_string(), 1), ("dup".to_string(), 2)]);
    let err = iter.collect_map().unwrap_err();
    assert_eq!(err.kind(), &CollectErrorKind::DuplicateKey);
}

#[test]
fn iter_collect_set_round_trip() {
    let iter = Iter::from_list(vec![5, 1, 3]);
    let (set, _) = iter.collect_set().unwrap().into_parts();
    let converted: BTreeSet<i32> = set.into_set();
    assert_eq!(converted.len(), 3);
    assert!(converted.contains(&1));
    assert!(converted.contains(&5));
}

#[test]
fn set_collection_collapses_duplicates_and_continues_to_later_values() {
    let input = vec!["a", "a", "b"];
    let (dedicated, _) = Iter::from_list(input.clone())
        .collect_set()
        .unwrap()
        .into_parts();
    let (generic, audit) =
        Iter::from_list(input.into_iter().map(Ok::<_, &str>).collect::<Vec<_>>())
            .try_collect(SetCollector::create())
            .unwrap()
            .into_canonical_parts();
    assert_eq!(
        dedicated.into_set().into_iter().collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(
        generic.into_set().into_iter().collect::<Vec<_>>(),
        ["a", "b"]
    );
    assert_eq!(audit.metadata["collector.items_accepted"], json!(3));
}

#[test]
fn set_collection_preserves_the_first_float_representative() {
    use std::cmp::Ordering;

    // The Rust API takes Ord values. Supply the equivalence used by Reml Set keys.
    #[derive(Clone, Copy, Debug, serde::Serialize)]
    #[serde(transparent)]
    struct FloatKey(f64);

    impl Ord for FloatKey {
        fn cmp(&self, other: &Self) -> Ordering {
            self.0
                .partial_cmp(&other.0)
                .unwrap_or_else(|| self.0.is_nan().cmp(&other.0.is_nan()))
        }
    }

    impl PartialOrd for FloatKey {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }

    impl PartialEq for FloatKey {
        fn eq(&self, other: &Self) -> bool {
            self.cmp(other).is_eq()
        }
    }

    impl Eq for FloatKey {}

    let nan_a = f64::from_bits(0x7ff8_0000_0000_0001);
    let nan_b = f64::from_bits(0xfff8_0000_0000_0002);
    for (first, second, expected) in [
        (0.0_f64, -0.0_f64, [0.0_f64.to_bits(), 1.0_f64.to_bits()]),
        (-0.0, 0.0, [(-0.0_f64).to_bits(), 1.0_f64.to_bits()]),
        (nan_a, nan_b, [1.0_f64.to_bits(), nan_a.to_bits()]),
        (nan_b, nan_a, [1.0_f64.to_bits(), nan_b.to_bits()]),
    ] {
        let input = vec![FloatKey(first), FloatKey(second), FloatKey(1.0)];
        let (dedicated, _) = Iter::from_list(input.clone())
            .collect_set()
            .unwrap()
            .into_parts();
        let (generic, _) =
            Iter::from_list(input.into_iter().map(Ok::<_, &str>).collect::<Vec<_>>())
                .try_collect(SetCollector::create())
                .unwrap()
                .into_parts();
        for set in [dedicated, generic] {
            let bits = set
                .into_set()
                .into_iter()
                .map(|value| value.0.to_bits())
                .collect::<Vec<_>>();
            assert_eq!(bits, expected);
        }
    }
}

#[test]
fn set_collector_preserves_the_item_failure_after_duplicate_values() {
    use reml_runtime_ffi::prelude::iter::TryCollectError;
    use std::sync::{Arc, Mutex};

    let pulls = Arc::new(Mutex::new(Vec::new()));
    let reported = Arc::clone(&pulls);
    let iter = Iter::try_unfold(0, move |state| {
        reported.lock().unwrap().push(state);
        match state {
            0 | 1 => Ok(Some(("a", state + 1))),
            2 => Ok(Some(("b", state + 1))),
            _ => Err("original item error"),
        }
    });
    let failure = iter.try_collect(SetCollector::create()).unwrap_err();
    assert!(matches!(
        failure.error,
        TryCollectError::Item("original item error")
    ));
    assert_eq!(failure.audit.metadata["collector.items_accepted"], json!(3));
    assert_eq!(*pulls.lock().unwrap(), [0, 1, 2, 3]);
}

#[test]
fn map_from_pairs_duplicate_key_via_collections_contract() {
    let pairs = reml_runtime_ffi::prelude::collectors::List::from_vec(vec![
        ("dup".to_string(), 1),
        ("dup".to_string(), 2),
    ]);
    let err = map_from_pairs(pairs).expect_err("duplicate key should fail");
    assert_eq!(err.kind(), &CollectErrorKind::DuplicateKey);
}

#[test]
fn table_to_map_bridge_keeps_sorted_output() {
    let mut table = Table::new();
    table.insert("b".to_string(), 20);
    table.insert("a".to_string(), 10);
    let map = table_to_map(&table)
        .into_map()
        .into_iter()
        .collect::<Vec<_>>();
    assert_eq!(map, vec![("a".to_string(), 10), ("b".to_string(), 20)]);
}

#[test]
fn table_load_csv_reports_guard_diagnostic_on_missing_file() {
    let path =
        std::path::PathBuf::from("/tmp/reml-core-collections-missing-core-iter-collectors.csv");
    let err = table_load_csv(&path).expect_err("missing file should fail");
    assert_eq!(err.code, "collections.table.load_csv_failed");
    assert_eq!(err.domain, "runtime");
}
