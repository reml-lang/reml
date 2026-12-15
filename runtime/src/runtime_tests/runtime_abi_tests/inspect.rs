//! Tests inspection results, rejection behavior, and ownership.
use super::*;

pub(super) fn inspect_abi_runtime_inspect_shims_return_semantic_handles() {
    let info = reml_runtime_platform_info();
    let caps = reml_runtime_runtime_capabilities();
    let nested =
        reml_runtime_execution_metrics_sub_scope(std::ptr::null_mut(), std::ptr::null_mut());
    let registry = reml_runtime_execution_metrics_registry(nested);
    let limits = reml_runtime_execution_metrics_resolved_limits(nested);

    assert!(!info.is_null());
    assert!(!caps.is_null());
    assert!(!nested.is_null());
    assert!(!registry.is_null());
    assert!(!limits.is_null());

    let info_ref = unsafe { &*(info as *const InspectAbiPlatformInfoHandle) };
    let nested = unsafe { Box::from_raw(nested as *mut InspectAbiExecutionMetricsScopeHandle) };
    assert_eq!(
        unsafe { super::super::reml_get_type_tag(registry) },
        super::super::REML_TAG_FOREIGN_OWNER
    );
    let registry_ref = unsafe {
        &*(super::super::reml_foreign_owner_payload(registry)
            as *const InspectAbiMetricsRegistryHandle)
    };
    let limits = unsafe { Box::from_raw(limits as *mut InspectAbiResolvedLimitsHandle) };

    assert!(info_ref.value.os.is_some());
    assert!(info_ref.value.arch.is_some());
    let caps_values =
        unsafe { super::super::runtime_set_values(caps) }.expect("live capability Set");
    assert!(!caps_values.is_empty());
    assert!(caps_values.iter().any(|entry| {
        crate::capability_abi_decode::capability_abi_string_from_ptr(*entry).as_deref()
            == Some("runtime.async")
    }));
    assert_eq!(nested.value.depth, 1);
    assert!(nested.value.runtime_capability_count > 0);
    assert!(nested.value.platform.os.is_some());
    unsafe {
        reml_runtime_platform_info_release(info);
        reml_std_collections_set_release(caps);
    }
    assert!(registry_ref.value.descriptor_count >= registry_ref.value.runtime_capability_count);
    assert_eq!(limits.value.scope_depth, 1);
    assert!(limits.value.runtime_capability_count > 0);
    assert!(limits
        .value
        .digest
        .starts_with("inspect_abi:depth=1;runtime_caps="));
    unsafe { crate::reml_runtime_metrics_registry_release(registry) };
}

pub(super) fn p50_system_inspect_record_adapter_preserves_identity_and_path() {
    unsafe {
        let registry = reml_runtime_execution_metrics_registry(std::ptr::null_mut());
        let execution = runtime_box_string("execution-a");
        let pipeline = runtime_box_string("pipeline-a");
        let root_segment = runtime_box_string("root");
        let root_path =
            super::super::List_u002Epush_back(super::super::List_u002Eempty(), root_segment);
        dec_ref(root_segment);
        let mut limit_fields = [
            super::super::reml_box_i64(1),
            super::super::reml_box_i64(2),
            super::super::reml_box_i64(3),
        ];
        let limits =
            super::super::reml_record_from(limit_fields.len() as i64, limit_fields.as_mut_ptr());
        for field in limit_fields {
            dec_ref(field);
        }
        let mut scope_fields = [
            registry,
            execution,
            pipeline,
            root_path,
            limits,
            std::ptr::null_mut(),
        ];
        let scope =
            super::super::reml_record_from(scope_fields.len() as i64, scope_fields.as_mut_ptr());
        for value in [registry, execution, pipeline, root_path, limits] {
            dec_ref(value);
        }

        let child_segment = runtime_box_string("child");
        let child_path =
            super::super::List_u002Epush_back(super::super::List_u002Eempty(), child_segment);
        dec_ref(child_segment);
        let nested = reml_runtime_execution_metrics_sub_scope(scope, child_path);
        dec_ref(child_path);
        assert_eq!(
            super::super::reml_get_type_tag(nested),
            super::super::REML_TAG_RECORD
        );
        let nested_fields =
            super::super::p50_errors_record_fields(nested, 6).expect("public scope record");
        assert_eq!(super::super::reml_runtime_list_length(nested_fields[3]), 2);

        let nested_registry = reml_runtime_execution_metrics_registry(nested);
        let nested_limits = reml_runtime_execution_metrics_resolved_limits(nested);
        assert_eq!(nested_registry, nested_fields[0]);
        assert_eq!(nested_limits, nested_fields[4]);
        assert_ne!(nested_fields[3], scope_fields[3]);
        assert_eq!(super::super::reml_runtime_list_length(scope_fields[3]), 1);

        dec_ref(nested_registry);
        dec_ref(nested_limits);
        dec_ref(nested);
        dec_ref(scope);
    }
}

pub(super) fn p50_system_runtime_capability_name_returns_an_owned_string_alias() {
    unsafe {
        let text = "target.wasi";
        let capability = RuntimeAbiString {
            data: text.as_ptr().cast(),
            length: text.len() as i64,
        };
        let name = super::super::reml_runtime_capability_name(capability);
        assert_ne!(name.data, capability.data);
        assert_eq!(name.length, capability.length);
        assert_eq!(
            std::str::from_utf8(std::slice::from_raw_parts(
                name.data.cast::<u8>(),
                name.length as usize,
            ))
            .unwrap(),
            text
        );
        super::super::reml_string_release(crate::parse::ffi::reml_string_t {
            data: name.data.cast(),
            length: name.length,
        });
        let invalid = super::super::reml_runtime_capability_name(RuntimeAbiString {
            data: std::ptr::null(),
            length: 1,
        });
        assert!(invalid.data.is_null());
        assert_eq!(invalid.length, 0);
    }
}

pub(super) fn runtime_scope_execution_scope_shim_reflects_input_presence() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope = reml_runtime_execution_scope(
        marker,
        marker,
        marker,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    assert!(!scope.is_null());
    let scope = unsafe { Box::from_raw(scope as *mut InspectAbiExecutionMetricsScopeHandle) };
    assert_eq!(scope.value.depth, 1);
    assert!(scope.value.runtime_capability_count > 0);
    assert!(scope.value.platform.os.is_some());
    assert!(scope.value.has_execution_id);
    assert!(scope.value.has_pipeline_id);
    assert!(scope.value.has_node_path);
    assert!(!scope.value.has_plan);
    assert!(!scope.value.has_limits);
}

pub(super) fn inspect_scope_scope_sample_returns_nested_metrics_scope() {
    let scope = reml_rt_test_inspect_scope_sample_v1(0b00111, 4);
    assert!(!scope.is_null());
    let scope = unsafe { Box::from_raw(scope as *mut InspectAbiExecutionMetricsScopeHandle) };
    assert_eq!(scope.value.depth, 3);
    assert!(scope.value.runtime_capability_count > 0);
    assert!(scope.value.has_execution_id);
    assert!(scope.value.has_pipeline_id);
    assert!(scope.value.has_node_path);
    assert!(!scope.value.has_plan);
    assert!(!scope.value.has_limits);
}

pub(super) fn inspect_payload_helpers_reflect_scope_metrics_in_payload_strings() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result = reml_runtime_execution_scope(
        marker,
        marker,
        marker,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    assert!(!adapted.is_null());

    let code = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_rt_test_inspect_registry_code_v1(adapted),
    )
    .expect("inspect_payload registry code should box a string");
    let hint = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_rt_test_inspect_limits_hint_v1(adapted),
    )
    .expect("inspect_payload limits hint should box a string");
    let event = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_rt_test_inspect_audit_event_v1(adapted),
    )
    .expect("inspect_payload audit event should box a string");

    assert!(code.starts_with("inspect_payload.inspect.registry.d1-"));
    assert!(hint.contains("inspect digest=inspect_abi:depth=1;"));
    assert!(event.starts_with("inspect_payload.inspect.audit.depth1."));

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn inspect_capability_helpers_decode_capability_and_requirement_from_scope() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result =
        reml_runtime_execution_scope(marker, marker, marker, std::ptr::null_mut(), marker);
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    let nested = reml_runtime_execution_metrics_sub_scope(adapted, marker);

    let capability = crate::capability_abi_decode::capability_abi_string_from_ptr(
        reml_runtime_inspect_capability_id(nested),
    )
    .expect("inspect_capability capability helper should box a string");
    let requirement = crate::capability_abi_decode::capability_abi_requirement_from_ptr(
        reml_runtime_inspect_stage_requirement(nested),
    );

    assert_eq!(capability, "memory.buffered_io");
    assert_eq!(
        requirement,
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Stable)
    );

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(nested as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn inspect_contract_inspect_contract_seed_reflects_scope_view() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result =
        reml_runtime_execution_scope(marker, marker, marker, std::ptr::null_mut(), marker);
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    let nested = reml_runtime_execution_metrics_sub_scope(adapted, marker);

    assert_eq!(reml_runtime_inspect_contract_seed(nested), 20);

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(nested as *mut InspectAbiExecutionMetricsScopeHandle) };
}

pub(super) fn inspect_bridge_contract_inspect_bridge_and_contract_helpers_reflect_scope_view() {
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result =
        reml_runtime_execution_scope(marker, marker, marker, std::ptr::null_mut(), marker);
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);
    let nested = reml_runtime_execution_metrics_sub_scope(adapted, marker);

    let descriptor_ptr = reml_runtime_inspect_bridge_descriptor(nested);
    let descriptor = crate::capability_abi_decode::capability_abi_string_from_ptr(descriptor_ptr)
        .expect("bridge descriptor string should exist");
    assert!(descriptor.starts_with("inspect.registry."));

    let bridge_id_ptr = reml_runtime_inspect_bridge_id(nested);
    let bridge_id = crate::capability_abi_decode::capability_abi_string_from_ptr(bridge_id_ptr)
        .expect("bridge id string should exist");
    assert!(bridge_id.starts_with("inspect.registry."));

    let contract_ptr = reml_runtime_inspect_requirement_set(nested);
    assert!(!contract_ptr.is_null());
    let contract = unsafe { &*(contract_ptr as *const ContractAbiRequirementSetHandle) }
        .contract
        .clone();
    assert_eq!(contract.requirements.len(), 1);
    assert_eq!(contract.requirements[0].id, "memory.buffered_io");
    assert_eq!(
        contract.requirements[0].stage,
        crate::stage::StageRequirement::AtLeast(crate::stage::StageId::Stable)
    );
    assert!(contract.requirements[0]
        .declared_effects
        .iter()
        .any(|effect| effect == "inspect.limits"));
    assert!(contract.manifest_path.is_some());

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(nested as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(contract_ptr as *mut ContractAbiRequirementSetHandle) };
}

pub(super) fn inspect_payload_runtime_helpers_build_payloads_from_scope() {
    let _ = take_runtime_abi_diagnostics();
    let marker = &mut 0_i32 as *mut i32 as *mut c_void;
    let scope_result = reml_runtime_execution_scope(
        marker,
        marker,
        marker,
        std::ptr::null_mut(),
        std::ptr::null_mut(),
    );
    let adapted = reml_runtime_inspect_scope_from_execution_scope(scope_result);

    let diagnostic_count_before = take_runtime_abi_diagnostics().len();
    let _ = reml_rt_test_emit_inspect_diagnostic_v1(adapted);
    let diagnostics = take_runtime_abi_diagnostics();
    assert!(diagnostics.len() >= diagnostic_count_before.saturating_add(1));
    let diagnostic = diagnostics
        .last()
        .expect("inspect_payload diagnostic should be captured");
    assert!(diagnostic
        .code
        .starts_with("inspect_payload.inspect.registry.d1-"));
    assert_eq!(
        diagnostic
            .audit_metadata
            .get("gate")
            .and_then(Value::as_str),
        Some("runtime_abi")
    );
    assert_eq!(diagnostic.notes.len(), 1);

    let before = crate::audit::take_runtime_abi_audit_events().len();
    let _ = reml_rt_test_emit_inspect_audit_v1(adapted);
    let after_events = crate::audit::take_runtime_abi_audit_events();
    assert!(after_events.len() >= before.saturating_add(1));
    assert!(after_events
            .iter()
            .any(|event| matches!(event.event_kind(), Some(kind) if kind.starts_with("inspect_payload.inspect.audit.depth1."))));

    let _ = unsafe { Box::from_raw(scope_result as *mut InspectAbiExecutionMetricsScopeHandle) };
    let _ = unsafe { Box::from_raw(adapted as *mut InspectAbiExecutionMetricsScopeHandle) };
}
