#![cfg(all(feature = "runtime_support", feature = "link_runtime"))]

use reml_runtime_ffi::{
    acquire_borrowed_result, acquire_transferred_result, adt_has_tag, adt_new_ptr, array_from_ptrs,
    audited_bridge_call, box_string_bridge, bridge_metrics_snapshot, closure_code_ptr,
    closure_env_ptr, closure_new_ptr, generator_drop_in_place, generator_drop_ptr,
    generator_new_ptr, generator_next_value, generator_sequence_ptr, generator_two_step_ptr,
    perform_effect1, record_from_ptrs, result_is_ok, result_ok_payload, tuple_from_ptrs,
    type_tag_of_ptr, AuditSink, BridgeAuditMetadata, BridgeError, BridgeReturnAuditMetadata,
    BridgeStatus, CallOptions, CapabilityDescriptor, CapabilityError, CapabilityHandle,
    CapabilityProvider, CapabilityRegistry, ForeignPtr, Ownership, SecurityPolicy, Span, StageId,
    StageRequirement, TYPE_TAG_ADT, TYPE_TAG_ARRAY, TYPE_TAG_CLOSURE, TYPE_TAG_GENERATOR,
    TYPE_TAG_RECORD, TYPE_TAG_TUPLE,
};
use serde_json::json;
use std::mem::ManuallyDrop;
use std::os::raw::{c_char, c_void};
use std::time::{SystemTime, UNIX_EPOCH};

static GENERATOR_YIELD_OP: &[u8] = b"Generator.yield\0";

extern "C" fn test_generator_once_closure(
    env: *mut c_void,
    _argc: i64,
    _argv: *mut *mut c_void,
) -> *mut c_void {
    unsafe { perform_effect1(GENERATOR_YIELD_OP.as_ptr() as *const c_char, env) }
}

fn unique_capability_id(label: &str) -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock should be after unix epoch")
        .as_nanos();
    format!("ffi.runtime_support.link_runtime.integration.{label}.{nanos}")
}

fn register_gc_capability(id: &str, stage: StageId, effects: &[&str]) {
    let descriptor = CapabilityDescriptor::new(
        id,
        stage,
        effects
            .iter()
            .copied()
            .map(String::from)
            .collect::<Vec<String>>(),
        CapabilityProvider::Core,
    );
    let handle = CapabilityHandle::gc(descriptor);
    let registry = CapabilityRegistry::registry();
    match registry.register(handle) {
        Ok(()) => {}
        Err(CapabilityError::AlreadyRegistered { .. }) => {}
        Err(error) => panic!("capability registration failed: {error}"),
    }
}

fn bridge_metadata() -> BridgeAuditMetadata<'static> {
    BridgeAuditMetadata {
        status: BridgeStatus::Ok,
        ownership: Ownership::Transferred,
        span: Span::new(0, 8),
        target: "runtime-support-link-runtime-integration",
        arch: "aarch64",
        platform: "macos",
        abi: "sysv",
        expected_abi: "sysv",
        symbol: "ffi.integration.native.symbol",
        extern_symbol: "ffi.integration.native.symbol",
        extern_name: "ffi_integration_native_symbol",
        link_name: "ffi_integration_native_symbol",
        return_info: BridgeReturnAuditMetadata::pending(Ownership::Transferred),
    }
}

#[test]
fn runtime_support_link_runtime_integration_records_audit_around_native_roundtrip() {
    let capability_id = unique_capability_id("native-roundtrip");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.symbol",
        &bridge_metadata(),
        |ctx, descriptor| {
            let source = ForeignPtr::allocate_payload(24);
            let raw = source.as_ptr() as usize;
            let transferred = acquire_transferred_result(source);
            let cloned = transferred.clone();

            ctx.log(
                "ffi.integration.native.roundtrip",
                json!({
                    "capability": descriptor.id.clone(),
                    "raw_ptr": raw,
                    "clone_ptr": cloned.as_ptr() as usize,
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok(transferred.as_ptr() as usize)
        },
    )
    .expect("runtime_support + link_runtime integration should succeed");

    let entries = sink.entries();
    assert!(entries.iter().any(|entry| entry.event == "ffi.call.start"));
    assert!(entries
        .iter()
        .any(|entry| entry.event == "ffi.integration.native.roundtrip"));
    assert!(entries.iter().any(|entry| entry.event == "ffi.call.end"));
    assert!(entries.iter().any(|entry| entry.event == "ffi.call.result"));

    let roundtrip = entries
        .iter()
        .find(|entry| entry.event == "ffi.integration.native.roundtrip")
        .expect("roundtrip audit entry should exist");
    assert_eq!(roundtrip.payload["capability"], capability_id);
    assert_eq!(roundtrip.payload["raw_ptr"], json!(ptr));
    assert_eq!(roundtrip.payload["clone_ptr"], json!(ptr));
}

#[test]
fn runtime_support_link_runtime_integration_increments_native_metrics_during_audited_call() {
    let capability_id = unique_capability_id("native-metrics");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink,
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let before = bridge_metrics_snapshot();

    let _ = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.metrics",
        &bridge_metadata(),
        |_ctx, _descriptor| {
            let source = ForeignPtr::allocate_payload(12);
            let transferred = acquire_transferred_result(source);
            Ok::<usize, BridgeError>(transferred.as_ptr() as usize)
        },
    )
    .expect("audited bridge call with native metrics should succeed");

    let after = bridge_metrics_snapshot();
    assert!(after.total_calls >= before.total_calls + 3);
    assert!(after.success_calls >= before.success_calls + 3);
    assert!(after.transferred_results > before.transferred_results);
}

#[test]
fn runtime_support_link_runtime_integration_tracks_borrowed_and_boxed_string_flow() {
    let capability_id = unique_capability_id("borrowed-boxed");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let before = bridge_metrics_snapshot();

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.borrowed_boxed",
        &bridge_metadata(),
        |ctx, descriptor| {
            let text = reml_runtime_ffi::ReMlString {
                data: b"bridge-box".as_ptr() as *const i8,
                length: 10,
            };
            let span = box_string_bridge(&text);

            let source = ManuallyDrop::new(ForeignPtr::allocate_payload(10));
            let raw = source.as_ptr() as usize;
            let borrowed = acquire_borrowed_result(&source);

            ctx.log(
                "ffi.integration.native.borrowed_boxed",
                json!({
                    "capability": descriptor.id.clone(),
                    "raw_ptr": raw,
                    "borrowed_ptr": borrowed.as_ptr() as usize,
                    "span_length": span.length,
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(borrowed.as_ptr() as usize)
        },
    )
    .expect("audited borrowed/boxed integration should succeed");

    let after = bridge_metrics_snapshot();
    assert!(after.total_calls >= before.total_calls + 3);
    assert!(after.success_calls >= before.success_calls + 3);
    assert!(after.borrowed_results > before.borrowed_results);

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.borrowed_boxed")
        .expect("borrowed/boxed audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["raw_ptr"], json!(ptr));
    assert_eq!(entry.payload["borrowed_ptr"], json!(ptr));
    assert_eq!(entry.payload["span_length"], json!(10));
}

#[test]
fn runtime_support_link_runtime_integration_records_record_payload_tag_inside_audit_flow() {
    let capability_id = unique_capability_id("record-payload");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.record_payload",
        &bridge_metadata(),
        |ctx, descriptor| {
            let left = ForeignPtr::allocate_payload(14);
            let right = ForeignPtr::allocate_payload(22);
            let mut fields = vec![left.as_ptr(), right.as_ptr()];
            let record = record_from_ptrs(&mut fields);
            let tag = unsafe { type_tag_of_ptr(record.as_ptr()) };

            ctx.log(
                "ffi.integration.native.record_payload",
                json!({
                    "capability": descriptor.id.clone(),
                    "record_ptr": record.as_ptr() as usize,
                    "record_tag": tag,
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(record.as_ptr() as usize)
        },
    )
    .expect("audited record payload integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.record_payload")
        .expect("record payload audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["record_ptr"], json!(ptr));
    assert_eq!(entry.payload["record_tag"], json!(TYPE_TAG_RECORD));
}

#[test]
fn runtime_support_link_runtime_integration_records_composite_payload_tags_inside_audit_flow() {
    let capability_id = unique_capability_id("composite-payload");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.composite_payload",
        &bridge_metadata(),
        |ctx, descriptor| {
            let left = ForeignPtr::allocate_payload(18);
            let right = ForeignPtr::allocate_payload(26);
            let mut items = vec![left.as_ptr(), right.as_ptr()];
            let tuple = tuple_from_ptrs(&mut items);
            let adt = adt_new_ptr(9, &tuple);
            let result = result_ok_payload(adt.clone());

            ctx.log(
                "ffi.integration.native.composite_payload",
                json!({
                    "capability": descriptor.id.clone(),
                    "result_ptr": result.as_ptr() as usize,
                    "tuple_tag": unsafe { type_tag_of_ptr(tuple.as_ptr()) },
                    "adt_tag": unsafe { type_tag_of_ptr(adt.as_ptr()) },
                    "result_tag": unsafe { type_tag_of_ptr(result.as_ptr()) },
                    "adt_ctor": adt_has_tag(&adt, 9),
                    "result_ok": result_is_ok(&result),
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(result.as_ptr() as usize)
        },
    )
    .expect("audited composite payload integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.composite_payload")
        .expect("composite payload audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["result_ptr"], json!(ptr));
    assert_eq!(entry.payload["tuple_tag"], json!(TYPE_TAG_TUPLE));
    assert_eq!(entry.payload["adt_tag"], json!(TYPE_TAG_ADT));
    assert_eq!(entry.payload["result_tag"], json!(TYPE_TAG_ADT));
    assert_eq!(entry.payload["adt_ctor"], json!(true));
    assert_eq!(entry.payload["result_ok"], json!(true));
}

#[test]
fn runtime_support_link_runtime_integration_records_array_closure_generator_tags_inside_audit_flow()
{
    let capability_id = unique_capability_id("array-closure-generator");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.array_closure_generator",
        &bridge_metadata(),
        |ctx, descriptor| {
            let first = ForeignPtr::allocate_payload(11);
            let second = ForeignPtr::allocate_payload(19);
            let mut items = vec![first.as_ptr(), second.as_ptr()];
            let array = array_from_ptrs(&mut items);
            let code_ptr = 0x5678usize as *mut std::ffi::c_void;
            let closure = unsafe { closure_new_ptr(Some(&array), code_ptr) };
            let generator = generator_new_ptr(&closure);

            ctx.log(
                "ffi.integration.native.array_closure_generator",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "array_tag": unsafe { type_tag_of_ptr(array.as_ptr()) },
                    "closure_tag": unsafe { type_tag_of_ptr(closure.as_ptr()) },
                    "generator_tag": unsafe { type_tag_of_ptr(generator.as_ptr()) },
                    "closure_env_ptr": unsafe { closure_env_ptr(closure.as_ptr()) as usize },
                    "closure_code_ptr": unsafe { closure_code_ptr(closure.as_ptr()) as usize },
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(generator.as_ptr() as usize)
        },
    )
    .expect("audited array/closure/generator integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.array_closure_generator")
        .expect("array/closure/generator audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["generator_ptr"], json!(ptr));
    assert_eq!(entry.payload["array_tag"], json!(TYPE_TAG_ARRAY));
    assert_eq!(entry.payload["closure_tag"], json!(TYPE_TAG_CLOSURE));
    assert_eq!(entry.payload["generator_tag"], json!(TYPE_TAG_GENERATOR));
}

#[test]
fn runtime_support_link_runtime_integration_records_generator_next_inside_audit_flow() {
    let capability_id = unique_capability_id("generator-next");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let payload = ForeignPtr::allocate_payload(23);
    let closure = unsafe {
        closure_new_ptr(
            Some(&payload),
            test_generator_once_closure as *const () as *mut c_void,
        )
    };
    let generator = generator_new_ptr(&closure);
    drop(closure);

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.generator_next",
        &bridge_metadata(),
        |ctx, descriptor| {
            let first = generator_next_value(&generator);
            let second = generator_next_value(&generator);

            ctx.log(
                "ffi.integration.native.generator_next",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "first_ptr": first as usize,
                    "second_is_null": second.is_null(),
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(first as usize)
        },
    )
    .expect("audited generator_next integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.generator_next")
        .expect("generator_next audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(
        entry.payload["generator_ptr"],
        json!(generator.as_ptr() as usize)
    );
    assert_eq!(entry.payload["first_ptr"], json!(ptr));
    assert_eq!(entry.payload["second_is_null"], json!(true));
    assert_eq!(ptr, payload.as_ptr() as usize);
}

#[test]
fn runtime_support_link_runtime_integration_records_native_two_step_generator_flow() {
    let capability_id = unique_capability_id("generator-next-twice");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let first = ForeignPtr::allocate_payload(41);
    let second = ForeignPtr::allocate_payload(42);
    let generator = generator_two_step_ptr(&first, &second);

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.generator_next_twice",
        &bridge_metadata(),
        |ctx, descriptor| {
            let first_ptr = generator_next_value(&generator);
            let second_ptr = generator_next_value(&generator);
            let third = generator_next_value(&generator);

            ctx.log(
                "ffi.integration.native.generator_next_twice",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "first_ptr": first_ptr as usize,
                    "second_ptr": second_ptr as usize,
                    "third_is_null": third.is_null(),
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(first_ptr as usize)
        },
    )
    .expect("audited native two-step generator integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.generator_next_twice")
        .expect("generator_next_twice audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(
        entry.payload["generator_ptr"],
        json!(generator.as_ptr() as usize)
    );
    assert_eq!(entry.payload["first_ptr"], json!(ptr));
    assert_eq!(entry.payload["second_ptr"], json!(second.as_ptr() as usize));
    assert_eq!(entry.payload["third_is_null"], json!(true));
    assert_eq!(ptr, first.as_ptr() as usize);
}

#[test]
fn runtime_support_link_runtime_integration_records_native_generator_sequence_flow() {
    let capability_id = unique_capability_id("generator-sequence");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let first = ForeignPtr::allocate_payload(51);
    let second = ForeignPtr::allocate_payload(52);
    let third = ForeignPtr::allocate_payload(53);
    let generator = generator_sequence_ptr(&[&first, &second, &third]);

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.generator_sequence",
        &bridge_metadata(),
        |ctx, descriptor| {
            let first_ptr = generator_next_value(&generator);
            let second_ptr = generator_next_value(&generator);
            let third_ptr = generator_next_value(&generator);
            let fourth = generator_next_value(&generator);

            ctx.log(
                "ffi.integration.native.generator_sequence",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "first_ptr": first_ptr as usize,
                    "second_ptr": second_ptr as usize,
                    "third_ptr": third_ptr as usize,
                    "fourth_is_null": fourth.is_null(),
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(third_ptr as usize)
        },
    )
    .expect("audited native generator sequence integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.generator_sequence")
        .expect("generator_sequence audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["first_ptr"], json!(first.as_ptr() as usize));
    assert_eq!(entry.payload["second_ptr"], json!(second.as_ptr() as usize));
    assert_eq!(entry.payload["third_ptr"], json!(third.as_ptr() as usize));
    assert_eq!(entry.payload["fourth_is_null"], json!(true));
    assert_eq!(ptr, third.as_ptr() as usize);
}

#[test]
fn runtime_support_link_runtime_integration_records_generator_next_after_completion() {
    let capability_id = unique_capability_id("generator-next-after-completion");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let first = ForeignPtr::allocate_payload(54);
    let second = ForeignPtr::allocate_payload(55);
    let generator = generator_sequence_ptr(&[&first, &second]);

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.generator_next_after_completion",
        &bridge_metadata(),
        |ctx, descriptor| {
            let first_ptr = generator_next_value(&generator);
            let second_ptr = generator_next_value(&generator);
            let done = generator_next_value(&generator);
            let done_again = generator_next_value(&generator);

            ctx.log(
                "ffi.integration.native.generator_next_after_completion",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "first_ptr": first_ptr as usize,
                    "second_ptr": second_ptr as usize,
                    "done_is_null": done.is_null(),
                    "done_again_is_null": done_again.is_null(),
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(second_ptr as usize)
        },
    )
    .expect("audited generator next-after-completion integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.generator_next_after_completion")
        .expect("generator_next_after_completion audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["first_ptr"], json!(first.as_ptr() as usize));
    assert_eq!(entry.payload["second_ptr"], json!(second.as_ptr() as usize));
    assert_eq!(entry.payload["done_is_null"], json!(true));
    assert_eq!(entry.payload["done_again_is_null"], json!(true));
    assert_eq!(ptr, second.as_ptr() as usize);
}

#[test]
fn runtime_support_link_runtime_integration_drops_incomplete_generator_inside_audit_flow() {
    let capability_id = unique_capability_id("generator-drop");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let first = ForeignPtr::allocate_payload(71);
    let second = ForeignPtr::allocate_payload(72);
    let generator = generator_sequence_ptr(&[&first, &second]);

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.generator_drop",
        &bridge_metadata(),
        |ctx, descriptor| {
            let first_ptr = generator_next_value(&generator);

            ctx.log(
                "ffi.integration.native.generator_drop",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "first_ptr": first_ptr as usize,
                }),
            )
            .map_err(BridgeError::Audit)?;

            generator_drop_ptr(generator);
            Ok::<usize, BridgeError>(first_ptr as usize)
        },
    )
    .expect("audited generator drop integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.generator_drop")
        .expect("generator_drop audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["first_ptr"], json!(first.as_ptr() as usize));
    assert_eq!(ptr, first.as_ptr() as usize);
}

#[test]
fn runtime_support_link_runtime_integration_next_after_drop_returns_null_inside_audit_flow() {
    let capability_id = unique_capability_id("generator-next-after-drop");
    register_gc_capability(&capability_id, StageId::Beta, &["ffi", "audit"]);

    let sink = AuditSink::new();
    let options = CallOptions::new(
        sink.clone(),
        SecurityPolicy::new(
            StageRequirement::Exact(StageId::Beta),
            vec!["ffi".into(), "audit".into()],
        ),
        StageRequirement::Exact(StageId::Beta),
    );

    let first = ForeignPtr::allocate_payload(73);
    let second = ForeignPtr::allocate_payload(74);
    let generator = generator_sequence_ptr(&[&first, &second]);

    let ptr = audited_bridge_call(
        &options,
        &capability_id,
        "ffi.integration.native.generator_next_after_drop",
        &bridge_metadata(),
        |ctx, descriptor| {
            generator_drop_in_place(&generator);
            let resumed = generator_next_value(&generator);

            ctx.log(
                "ffi.integration.native.generator_next_after_drop",
                json!({
                    "capability": descriptor.id.clone(),
                    "generator_ptr": generator.as_ptr() as usize,
                    "resumed_is_null": resumed.is_null(),
                }),
            )
            .map_err(BridgeError::Audit)?;

            Ok::<usize, BridgeError>(generator.as_ptr() as usize)
        },
    )
    .expect("audited generator next-after-drop integration should succeed");

    let entry = sink
        .entries()
        .into_iter()
        .find(|entry| entry.event == "ffi.integration.native.generator_next_after_drop")
        .expect("generator_next_after_drop audit entry should exist");
    assert_eq!(entry.payload["capability"], capability_id);
    assert_eq!(entry.payload["resumed_is_null"], json!(true));
    assert_eq!(ptr, generator.as_ptr() as usize);
}
