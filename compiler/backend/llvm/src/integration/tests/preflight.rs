//! Tests preflight output, rejected inputs, and boundaries.
use super::*;

#[test]
fn effect_preflight_preserves_errors_priorities_and_resume_owners() {
    let base: Value = serde_json::from_str(include_str!(
        "../../../tests/fixtures/mir/mir-effect-handler-canonical.json"
    ))
    .unwrap();
    let mut cases = vec![("valid", base.clone())];
    for (label, pointer, value) in [
        ("kind", "/functions/0/exprs/0/kind", serde_json::json!(null)),
        (
            "perform_call",
            "/functions/0/exprs/1/kind/call",
            serde_json::json!(null),
        ),
        (
            "effect_name",
            "/functions/0/exprs/1/kind/call/effect/name",
            serde_json::json!(null),
        ),
        (
            "effect_span",
            "/functions/0/exprs/1/kind/call/effect/span",
            serde_json::json!(null),
        ),
        (
            "argument",
            "/functions/0/exprs/1/kind/call/argument",
            serde_json::json!(99),
        ),
        (
            "effect_body",
            "/functions/0/exprs/7/kind/body",
            serde_json::json!(99),
        ),
        (
            "resume_reference",
            "/functions/0/exprs/3/kind/value",
            serde_json::json!(99),
        ),
        (
            "target",
            "/functions/0/exprs/6/kind/target",
            serde_json::json!(99),
        ),
        (
            "handler",
            "/functions/0/exprs/6/kind/handler",
            serde_json::json!(null),
        ),
        (
            "handler_name",
            "/functions/0/exprs/6/kind/handler/name",
            serde_json::json!(null),
        ),
        (
            "handler_span",
            "/functions/0/exprs/6/kind/handler/span",
            serde_json::json!(null),
        ),
        (
            "entries",
            "/functions/0/exprs/6/kind/handler/entries",
            serde_json::json!(null),
        ),
        (
            "entries_empty",
            "/functions/0/exprs/6/kind/handler/entries",
            serde_json::json!([]),
        ),
        (
            "entry_kind",
            "/functions/0/exprs/6/kind/handler/entries/0/kind",
            serde_json::json!(null),
        ),
        (
            "entry_body",
            "/functions/0/exprs/6/kind/handler/entries/0/body",
            serde_json::json!(99),
        ),
        (
            "entry_span",
            "/functions/0/exprs/6/kind/handler/entries/0/span",
            serde_json::json!(null),
        ),
        (
            "entry_name",
            "/functions/0/exprs/6/kind/handler/entries/0/name",
            serde_json::json!(null),
        ),
        (
            "params",
            "/functions/0/exprs/6/kind/handler/entries/0/params",
            serde_json::json!(null),
        ),
        (
            "param_type",
            "/functions/0/exprs/6/kind/handler/entries/0/params/0/ty",
            serde_json::json!(null),
        ),
        (
            "return_ident",
            "/functions/0/exprs/6/kind/handler/entries/1/value_ident",
            serde_json::json!(null),
        ),
        (
            "unknown_entry",
            "/functions/0/exprs/6/kind/handler/entries/0/kind",
            serde_json::json!("unknown"),
        ),
    ] {
        let mut value_case = base.clone();
        *value_case.pointer_mut(pointer).unwrap() = value;
        cases.push((label, value_case));
    }
    let mut missing = base.clone();
    missing
        .pointer_mut("/functions/0/exprs/3/kind")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("value");
    cases.push(("resume_missing", missing));
    for (label, index) in [("operation_duplicate", 0), ("return_duplicate", 1)] {
        let mut value_case = base.clone();
        let entry = value_case
            .pointer(&format!(
                "/functions/0/exprs/6/kind/handler/entries/{index}"
            ))
            .unwrap()
            .clone();
        value_case
            .pointer_mut("/functions/0/exprs/6/kind/handler/entries")
            .unwrap()
            .as_array_mut()
            .unwrap()
            .push(entry);
        cases.push((label, value_case));
    }
    let mut missing_owner = base.clone();
    missing_owner["functions"][0]["body"] = serde_json::json!(3);
    missing_owner["functions"][0]["exprs"][6]["kind"]["handler"]["entries"][0]["body"] =
        serde_json::json!(2);
    cases.push(("owner_missing", missing_owner));
    let mut ambiguous = base.clone();
    let mut entry = ambiguous["functions"][0]["exprs"][6]["kind"]["handler"]["entries"][0].clone();
    entry["name"] = serde_json::json!("again");
    ambiguous["functions"][0]["exprs"][6]["kind"]["handler"]["entries"]
        .as_array_mut()
        .unwrap()
        .push(entry);
    cases.push(("owner_ambiguous", ambiguous));
    let mut cycle = base.clone();
    cycle["functions"][0]["exprs"][4]["kind"]["tail"] = serde_json::json!(4);
    cases.push(("unreachable_cycle", cycle));
    let mut priority = base.clone();
    priority["functions"][0]["exprs"][6]["kind"]["target"] = serde_json::json!(99);
    priority["functions"][0]["exprs"][6]["kind"]["handler"] = serde_json::json!(null);
    cases.push(("target_priority", priority));
    let actual=cases.into_iter().map(|(label,value)| match validate_effect_handler_envelopes(&value) {
        Ok(())=>serde_json::json!({"case":label,"accepted":true}),
        Err(error)=>serde_json::json!({"case":label,"code":error.code(),"context":error.to_string()})
    }).collect::<Vec<_>>();
    let expected: Vec<Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/effect_envelope_rejections.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn function_envelope_preserves_rejection_codes_context_and_priority() {
    let base = serde_json::json!({"name":"f", "return_type":"Int", "body":0,
        "exprs":[{"id":0,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}}]});
    let mut cases = vec![("valid", base.clone())];
    for (label, key, value) in [
        ("calling_conv", "calling_conv", serde_json::json!("ccc")),
        ("return_alias", "return", serde_json::json!("Int")),
        ("body_unresolved", "body", serde_json::json!(9)),
        ("parameter_bare", "params", serde_json::json!(["x"])),
        ("parameter_name", "params", serde_json::json!([{}])),
        (
            "parameter_span",
            "params",
            serde_json::json!([{"name":"x"}]),
        ),
        (
            "parameter_type",
            "params",
            serde_json::json!([{"name":"x","span":{"start":0,"end":1}}]),
        ),
        (
            "allocation_schema_missing",
            "allocation_summary",
            serde_json::json!("no_alloc"),
        ),
        (
            "allocation_schema_unsupported",
            "allocation_summary_schema",
            serde_json::json!("bad/2"),
        ),
        (
            "allocation_digest_missing",
            "allocation_summary_schema",
            serde_json::json!("reml.allocation-summary/1"),
        ),
    ] {
        let mut value_case = base.clone();
        value_case[key] = value;
        cases.push((label, value_case));
    }
    for key in ["return_type", "body", "exprs"] {
        let mut value_case = base.clone();
        value_case.as_object_mut().unwrap().remove(key);
        cases.push((key, value_case));
    }
    let mut duplicate = base.clone();
    duplicate["exprs"]
        .as_array_mut()
        .unwrap()
        .push(base["exprs"][0].clone());
    cases.push(("duplicate", duplicate));
    let mut no_alloc = base.clone();
    no_alloc["attributes"] = serde_json::json!(["no_alloc"]);
    no_alloc["allocation_summary_schema"] = serde_json::json!("reml.allocation-summary/1");
    cases.push(("allocation_unproven", no_alloc.clone()));
    no_alloc["allocation_summary"] = serde_json::json!("no_alloc");
    no_alloc["allocation_body_sha256"] = serde_json::json!("wrong");
    cases.push(("allocation_digest_mismatch", no_alloc.clone()));
    no_alloc["allocation_body_sha256"] =
        serde_json::json!(mir_function_allocation_body_sha256(&no_alloc).unwrap());
    cases.push(("allocation_valid", no_alloc.clone()));
    no_alloc["allocation_evidence"] = serde_json::json!([{"schema_version":"bad/2"}]);
    no_alloc["allocation_body_sha256"] =
        serde_json::json!(mir_function_allocation_body_sha256(&no_alloc).unwrap());
    cases.push(("allocation_evidence", no_alloc));
    let mut priority = base.clone();
    priority["calling_conv"] = serde_json::json!("ccc");
    priority["return"] = serde_json::json!("Int");
    priority.as_object_mut().unwrap().remove("return_type");
    priority.as_object_mut().unwrap().remove("body");
    cases.push(("header_priority", priority));
    let mut missing = base.clone();
    missing.as_object_mut().unwrap().remove("body");
    missing.as_object_mut().unwrap().remove("exprs");
    missing["params"] = serde_json::json!([{}]);
    cases.push(("body_priority", missing));
    let actual=cases.into_iter().map(|(label,function)| {
        let outcome=validate_function_envelopes(&serde_json::json!({"functions":[function]}));
        match outcome { Ok(())=>serde_json::json!({"case":label,"accepted":true}),
            Err(error)=>serde_json::json!({"case":label,"code":error.code(),"context":error.to_string()}) }
    }).collect::<Vec<_>>();
    let expected: Vec<Value> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/function_envelope_rejections.json"
    ))
    .unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn backend_reader_rejects_retired_proof_mir() {
    let mut wire = serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[]
    });
    let path = env::temp_dir().join(format!(
        "reml-invariant-enforcement-{}.json",
        std::process::id()
    ));
    for field in ["invariant_enforcements", "loop_contracts"] {
        wire[field] = serde_json::json!([{}]);
        fs::write(&path, serde_json::to_vec(&wire).unwrap()).unwrap();
        let error = MirModuleSpec::from_file(&path).unwrap_err();
        assert_eq!(error.code(), "backend.mir.retired_field", "{field}");
        wire.as_object_mut().unwrap().remove(field);
    }
    fs::remove_file(path).unwrap();
}

#[test]
fn mir_schema_version_current_is_accepted() -> Result<(), MirSnapshotError> {
    let tmp = env::temp_dir().join("reml_mir_schema_current.json");
    fs::write(
        &tmp,
        format!(
            r#"{{"schema_version":"{}","functions":[]}}"#,
            reml_mir::MIR_SCHEMA_VERSION
        ),
    )?;
    let functions = load_mir_functions_from_json(&tmp)?;
    assert!(functions.is_empty());
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn current_schema_rejects_a_retired_target_contract() {
    let path = env::temp_dir().join(format!("reml-old-mir-target-{}.json", std::process::id()));
    let wire = serde_json::json!({
        "schema_version": reml_mir::MIR_SCHEMA_VERSION,
        "target_contract": {"name": reml_mir::MIR_TARGET_CONTRACT_NAME, "version": "0.2"},
        "functions": [],
    });
    fs::write(&path, serde_json::to_vec(&wire).unwrap()).unwrap();
    let result = MirModuleSpec::from_file(&path);
    fs::remove_file(path).unwrap();
    let error = result.unwrap_err();
    assert_eq!(error.code(), "backend.mir.target_contract.unsupported");
}

#[test]
fn mir_schema_version_unsupported_and_invalid_are_rejected() -> Result<(), io::Error> {
    for (version, expected_code) in [
        (None, "backend.mir.schema_version.invalid"),
        (
            Some("frontend-mir/0.2"),
            "backend.mir.schema_version.unsupported",
        ),
        (
            Some("frontend-mir/0.3"),
            "backend.mir.schema_version.unsupported",
        ),
        (
            Some("frontend-mir/0.2.1"),
            "backend.mir.schema_version.invalid",
        ),
        (
            Some("backend-mir/0.2"),
            "backend.mir.schema_version.unsupported",
        ),
    ] {
        let tmp = env::temp_dir().join(format!(
            "reml_mir_schema_rejected_{}.json",
            version.unwrap_or("missing").replace(['/', '.'], "_")
        ));
        let schema_field = version
            .map(|version| format!(r#""schema_version":"{version}","#))
            .unwrap_or_default();
        fs::write(&tmp, format!(r#"{{{schema_field}"functions":[]}}"#))?;
        let error = load_mir_functions_from_json(&tmp).expect_err("version should be rejected");
        assert_eq!(error.code(), expected_code);
        fs::remove_file(tmp)?;
    }
    Ok(())
}

#[test]
fn shared_envelope_scalar_literal_and_call_cross_try_from_boundary() -> Result<(), MirSnapshotError>
{
    let tmp = env::temp_dir().join("reml_mir_shared_subset.json");
    fs::write(
        &tmp,
        r#"{
  "schema_version":"frontend-mir/0.8",
  "producer":{"name":"reml-frontend","version":"0.0.0"},
  "target_contract":{"name":"reml-backend-mir","version":"0.4"},
  "module":"shared_subset",
  "diagnostics_metadata":{"lane":"phase3-track-a"},
  "functions":[{
"name":"pilot",
"span":{"start":0,"end":12},
"attributes":[],
"params":[{"name":"value","span":{"start":1,"end":6},"ty":"i64"}],
"return_type":"i64",
"body":2,
"exprs":[
  {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":40,"raw":"40","base":"base10"}}},
  {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}}},
  {"id":2,"ty":"i64","kind":{"kind":"call","callee":0,"args":[1]}}
],
"dict_ref_ids":[]
  }]
}"#,
    )?;

    let spec = MirModuleSpec::from_file(&tmp)?;
    assert_eq!(
        spec.envelope_header
            .producer
            .as_ref()
            .map(|producer| producer.name.as_str()),
        Some(reml_mir::MIR_PRODUCER_NAME)
    );
    assert_eq!(
        spec.envelope_header.diagnostics_metadata.get("lane"),
        Some(&"phase3-track-a".to_string())
    );
    let functions = spec.into_functions()?;
    assert_eq!(functions[0].span, Some(MirSourceSpan { start: 0, end: 12 }));
    assert_eq!(functions[0].param_names, vec![Some("value".to_string())]);
    assert!(matches!(
        functions[0].exprs[0].kind,
        MirExprKind::Literal { .. }
    ));
    assert!(matches!(
        functions[0].exprs[2].kind,
        MirExprKind::Call {
            callee: 0,
            ref args
        } if args == &[1]
    ));
    fs::remove_file(tmp)?;
    Ok(())
}

#[test]
fn plugin_debug_preflight_reports_all_stable_codes() {
    fn base() -> Value {
        serde_json::from_str(include_str!(
            "../../../tests/fixtures/mir/mir-plugin-debug-canonical.json"
        ))
        .unwrap()
    }
    fn expect(value: Value, code: &str) {
        let error = validate_metadata_envelopes(&value).expect_err(code);
        assert_eq!(error.code(), code);
    }
    fn remove(value: &mut Value, pointer: &str, field: &str) {
        value
            .pointer_mut(pointer)
            .unwrap()
            .as_object_mut()
            .unwrap()
            .remove(field);
    }

    let mut value = base();
    *value
        .pointer_mut("/plugin_bootstrap/0/schema_version")
        .unwrap() = serde_json::json!("future");
    expect(value, "backend.mir.plugin_bootstrap.schema.invalid");
    let mut value = base();
    remove(&mut value, "/plugin_bootstrap/0", "plugin_version");
    expect(value, "backend.mir.plugin_bootstrap.field.missing");
    let mut value = base();
    *value
        .pointer_mut("/plugin_bootstrap/0/manifest_path")
        .unwrap() = serde_json::json!("");
    expect(value, "backend.mir.plugin_bootstrap.value.invalid");
    let mut value = base();
    let duplicate = value.pointer("/plugin_bootstrap/0").unwrap().clone();
    value
        .pointer_mut("/plugin_bootstrap")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    expect(value, "backend.mir.plugin_bootstrap.plugin.duplicate");
    let mut value = base();
    *value
        .pointer_mut("/plugin_bootstrap/0/capabilities")
        .unwrap() = serde_json::json!([]);
    expect(value, "backend.mir.plugin_bootstrap.capability.empty");
    let mut value = base();
    let duplicate = value
        .pointer("/plugin_bootstrap/0/capabilities/0")
        .unwrap()
        .clone();
    value
        .pointer_mut("/plugin_bootstrap/0/capabilities")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    expect(value, "backend.mir.plugin_bootstrap.capability.duplicate");
    let mut value = base();
    *value
        .pointer_mut("/plugin_bootstrap/0/capabilities/0/declared_effects")
        .unwrap() = serde_json::json!(["audit", "audit"]);
    expect(value, "backend.mir.plugin_bootstrap.effect.invalid");

    let mut value = base();
    *value.pointer_mut("/debug/schemaVersion").unwrap() = serde_json::json!("future");
    expect(value, "backend.mir.debug.schema.invalid");
    let mut value = base();
    remove(&mut value, "/debug", "locations");
    expect(value, "backend.mir.debug.field.missing");
    let mut value = base();
    *value.pointer_mut("/debug/sources/0/lineStarts").unwrap() = serde_json::json!([1]);
    expect(value, "backend.mir.debug.source.invalid");
    let mut value = base();
    let duplicate = value.pointer("/debug/sources/0").unwrap().clone();
    value
        .pointer_mut("/debug/sources")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    expect(value, "backend.mir.debug.source.duplicate");
    let mut value = base();
    *value.pointer_mut("/debug/functions/0/name").unwrap() = serde_json::json!("missing");
    expect(value, "backend.mir.debug.function.invalid");
    let mut value = base();
    let duplicate = value.pointer("/debug/functions/0").unwrap().clone();
    value
        .pointer_mut("/debug/functions")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    expect(value, "backend.mir.debug.function.duplicate");
    let mut value = base();
    *value.pointer_mut("/debug/locations/0/kind").unwrap() = serde_json::json!("future");
    expect(value, "backend.mir.debug.location.invalid");
    let mut value = base();
    let duplicate = value.pointer("/debug/locations/0").unwrap().clone();
    value
        .pointer_mut("/debug/locations")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    expect(value, "backend.mir.debug.location.duplicate");
    let mut value = base();
    *value.pointer_mut("/debug/locations/0/mirId").unwrap() = serde_json::json!(99);
    expect(value, "backend.mir.debug.reference.unresolved");
}

#[test]
fn extern_native_preflight_reports_all_stable_codes() {
    fn base() -> Value {
        serde_json::from_str(include_str!(
            "../../../tests/fixtures/mir/mir-extern-native-canonical.json"
        ))
        .unwrap()
    }
    fn expect(value: Value, code: &str) {
        let error = validate_extern_native_envelopes(&value).expect_err(code);
        assert_eq!(error.code(), code);
    }

    let mut value = base();
    value
        .pointer_mut("/externs/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("name");
    expect(value, "backend.mir.extern.name.missing");
    let mut value = base();
    value
        .pointer_mut("/externs/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("span");
    expect(value, "backend.mir.extern.span.missing");
    let mut value = base();
    *value.pointer_mut("/externs/0/abi").unwrap() = serde_json::json!("Rust");
    expect(value, "backend.mir.extern.abi.unsupported");
    let mut value = base();
    value
        .pointer_mut("/externs/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("symbol");
    expect(value, "backend.mir.extern.symbol.missing");
    let mut value = base();
    let duplicate = value.pointer("/externs/0").unwrap().clone();
    value
        .pointer_mut("/externs")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(duplicate);
    expect(value, "backend.mir.extern.duplicate");
    let mut value = base();
    value
        .pointer_mut("/functions/0")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .insert("ffi_calls".into(), serde_json::json!([]));
    expect(value, "backend.mir.ffi_calls.legacy_unsupported");
    let mut value = base();
    *value.pointer_mut("/functions/0/exprs/1/kind/body").unwrap() = serde_json::json!(99);
    expect(value, "backend.mir.native.reference.unresolved");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/2/kind/template")
        .unwrap() = serde_json::json!("");
    expect(value, "backend.mir.native.template.missing");
    let mut value = base();
    value
        .pointer_mut("/functions/0/exprs/3/kind")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("result_type");
    expect(value, "backend.mir.native.result_type.missing");
    let mut value = base();
    value
        .pointer_mut("/functions/0/exprs/2/kind")
        .unwrap()
        .as_object_mut()
        .unwrap()
        .remove("outputs");
    expect(value, "backend.mir.native.field.missing");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/2/kind/inputs/0/constraint")
        .unwrap() = serde_json::json!("");
    expect(value, "backend.mir.inline_asm.constraint.invalid");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/2/kind/outputs")
        .unwrap() = serde_json::json!([{
        "constraint":"=r","target":0,
        "operand_type":{"kind":"integer","bits":64,"signedness":"signed"},
        "writeback":"scalar"
    }]);
    expect(value, "native.inline_asm.output_invalid");
    let mut value = base();
    *value.pointer_mut("/functions/0/exprs/0/kind").unwrap() = serde_json::json!({
        "kind":"identifier","ident":{"name":"lo","span":{"start":20,"end":21}}
    });
    *value
        .pointer_mut("/functions/0/exprs/2/kind/outputs")
        .unwrap() = serde_json::json!([
        {"constraint":"=r","target":0,"operand_type":{"kind":"integer","bits":64,"signedness":"signed"},"writeback":"scalar"},
        {"constraint":"=r","target":0,"operand_type":{"kind":"integer","bits":64,"signedness":"signed"},"writeback":"scalar"}
    ]);
    expect(value, "backend.mir.inline_asm.output.duplicate");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/2/kind/clobbers")
        .unwrap() = serde_json::json!(["memory", "memory"]);
    expect(value, "backend.mir.inline_asm.clobber.invalid");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/2/kind/options/0")
        .unwrap() = serde_json::json!("future");
    expect(value, "backend.mir.inline_asm.option.unsupported");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/2/kind/options")
        .unwrap() = serde_json::json!(["volatile", "volatile"]);
    expect(value, "backend.mir.inline_asm.option.duplicate");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("%0 = add i64 $1, 1");
    expect(value, "backend.mir.llvm_ir.placeholder.invalid");
    let mut value = base();
    *value
        .pointer_mut("/functions/0/exprs/3/kind/template")
        .unwrap() = serde_json::json!("add i64 $0, 1");
    expect(value, "native.llvm_ir.control_flow_forbidden");
    for (template, code) in [
        (
            "target triple = \"x86_64-unknown-linux-gnu\"",
            "native.llvm_ir.module_directive_forbidden",
        ),
        (
            "%0 = ptrtoint ptr @global to i64",
            "native.llvm_ir.symbol_escape_forbidden",
        ),
        ("%0 = freeze i64 $0", "native.llvm_ir.opcode_unsupported"),
        ("%0 = add i64 %missing, 1", "native.llvm_ir.ssa_undefined"),
        (
            "%0 = add i64 $0, 1\n%0 = sub i64 %0, 1",
            "native.llvm_ir.ssa_definition_duplicate",
        ),
    ] {
        let mut value = base();
        *value
            .pointer_mut("/functions/0/exprs/3/kind/template")
            .unwrap() = serde_json::json!(template);
        expect(value, code);
    }
    let mut value = base();
    *value.pointer_mut("/functions/0/exprs/2/kind/kind").unwrap() =
        serde_json::json!("inline_asm_future");
    expect(value, "backend.mir.native.kind.unsupported");
}

#[test]
fn active_pattern_scalar_shorthand_is_rejected_after_dual_read_close() {
    let value = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "functions": [],
        "active_patterns": [{
            "name": "Legacy",
            "body": 0,
            "exprs": [{
                "id": 0,
                "ty": "i64",
                "kind": {"kind": "literal", "value": 1}
            }]
        }]
    });
    let error = validate_pilot_subset_variants(&value)
        .expect_err("active pattern shorthand should fail closed");
    assert!(matches!(
        error,
        MirPilotSubsetError::UnsupportedVariant { .. }
    ));
}

#[test]
fn residual_wire_preflight_rejects_arbitrary_payloads_and_duplicate_bindings() {
    let cases = [
        (
            serde_json::json!({"functions":[{"name":"f","exprs":[{"id":0,"kind":{"kind":"identifier","ident":{"name":"x"}}}]}]}),
            "backend.mir.identifier.invalid",
        ),
        (
            serde_json::json!({"functions":[{"name":"f","exprs":[{"id":0,"kind":{"kind":"literal","value":{"kind":"array","elements":[{"kind":"future"}]}}}]}]}),
            "backend.mir.literal.invalid",
        ),
        (
            serde_json::json!({"functions":[{"name":"f","exprs":[{"id":0,"kind":{"kind":"literal","value":{"kind":"bytes","value":[0,256]}}}]}]}),
            "backend.mir.literal.invalid",
        ),
        (
            serde_json::json!({"module_bindings":[{"name":"x","span":{"start":0,"end":1},"ty":"i64"}]}),
            "backend.mir.module_binding.invalid",
        ),
        (
            serde_json::json!({"module_bindings":[
                {"name":"x","span":{"start":0,"end":1},"ty":"i64","function":"f"},
                {"name":"x","span":{"start":2,"end":3},"ty":"i64","function":"g"}
            ]}),
            "backend.mir.module_binding.duplicate",
        ),
    ];
    for (value, code) in cases {
        let error = validate_residual_wire_payloads(&value).expect_err("must fail closed");
        assert_eq!(error.code(), code);
    }
}

#[test]
fn residual_wire_preflight_accepts_binary_expression_in_tuple_literal() {
    let value = serde_json::json!({
        "functions": [{
            "name": "pair",
            "exprs": [{
                "id": 0,
                "kind": {
                    "kind": "literal",
                    "value": {
                        "kind": "tuple",
                        "elements": [
                            {"kind": {"kind": "identifier", "ident": {"name": "value", "span": {"start": 0, "end": 5}}}},
                            {"kind": {"kind": "binary", "operator": "Add",
                                "left": {"kind": {"kind": "identifier", "ident": {"name": "index", "span": {"start": 6, "end": 11}}}},
                                "right": {"kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}
                            }}
                        ]
                    }
                }
            }]
        }]
    });
    validate_residual_wire_payloads(&value).expect("dynamic tuple elements are valid MIR");
}

#[test]
fn residual_wire_preflight_accepts_record_identifier_fields() {
    let value = serde_json::json!({"functions":[{"name":"f","exprs":[{
        "id":0,
        "kind":{"kind":"literal","value":{
            "kind":"record",
            "type_name":{"name":"DaemonOptions"},
            "fields":[{
                "key":{"name":"pid_file"},
                "value":{"kind":{"kind":"identifier","name":"None","span":{"start":0,"end":4}},"span":{"start":0,"end":4}}
            }]
        }}
    }]}]});
    validate_residual_wire_payloads(&value)
        .expect("record fields may contain validated inline identifiers");
}

#[test]
fn residual_wire_preflight_accepts_record_cast_fields() {
    let value = serde_json::json!({"functions":[{"name":"f","exprs":[{
        "id":0,
        "kind":{"kind":"literal","value":{
            "kind":"record",
            "fields":[{
                "key":{"name":"max_active_borrows"},
                "value":{"kind":{"kind":"as_cast",
                    "expr":{"kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
                    "target":{"kind":{"kind":"ident","name":{"name":"UInt"}}}
                }}
            }]
        }}
    }]}]});
    validate_residual_wire_payloads(&value)
        .expect("record fields may contain validated inline casts");
}

#[test]
fn residual_wire_preflight_accepts_frontend_composite_literal_shapes() {
    let value = serde_json::json!({"functions":[{"name":"f","exprs":[
        {
            "id":0,
            "kind":{"kind":"literal","value":{
                "kind":"record",
                "fields":[{
                    "key":{"name":"enabled"},
                    "value":{"kind":{"kind":"literal","value":{"kind":"bool","value":true}},"span":{"start":0,"end":4}}
                },{
                    "key":{"name":"status"},
                    "value":{"kind":{"kind":"field_access","target":{"kind":{"kind":"identifier","name":"Status","span":{"start":5,"end":11}},"span":{"start":5,"end":11}},"field":{"name":"Ready"}},"span":{"start":5,"end":17}}
                }]
            }}
        },
        {
            "id":1,
            "kind":{"kind":"literal","value":{
                "kind":"tuple",
                "elements":[{
                    "kind":{"kind":"call","callee":{"kind":{"kind":"identifier","name":"Some","span":{"start":0,"end":4}},"span":{"start":0,"end":4}},"args":[{"kind":{"kind":"identifier","name":"value","span":{"start":5,"end":10}},"span":{"start":5,"end":10}}]},
                    "span":{"start":0,"end":11}
                }]
            }}
        }
    ]}]});
    validate_residual_wire_payloads(&value)
        .expect("frontend composite literals may contain structural records and calls");
}

#[test]
fn pattern_match_preflight_reports_all_stable_codes() {
    fn base_match() -> serde_json::Value {
        serde_json::json!({"functions":[{"name":"f","exprs":[
            {"id":0,"kind":{"kind":"literal"}}, {"id":1,"kind":{"kind":"literal"}},
            {"id":2,"kind":{"kind":"match","target":0,"arms":[{"pattern":{"span":{"start":0,"end":1},"kind":{"kind":"wildcard"}},"body":1}],
            "lowering":{"owner":"f","span":{"start":0,"end":1},"target_type":"i64","arm_count":1,"arms":[{"pattern":{"label":"_"},"has_guard":false}]}}}
        ]}],"active_patterns":[]})
    }
    fn base_active() -> serde_json::Value {
        serde_json::json!({"functions":[],"active_patterns":[{"name":"A","span":{"start":0,"end":1},"kind":{"kind":"partial"},
            "return_carrier":{"carrier":"option_like"},"has_miss_path":true,"params":[],"body":0,
            "exprs":[{"id":0,"kind":{"kind":"literal"}}],"dict_ref_ids":[]}]})
    }
    fn expect(
        mut value: serde_json::Value,
        pointer: &str,
        replacement: Option<serde_json::Value>,
        code: &str,
    ) {
        if let Some(replacement) = replacement {
            *value.pointer_mut(pointer).expect("mutation pointer") = replacement;
        } else {
            let (parent, field) = pointer.rsplit_once('/').expect("parent pointer");
            value
                .pointer_mut(parent)
                .and_then(serde_json::Value::as_object_mut)
                .expect("object parent")
                .remove(field);
        }
        let error = validate_pattern_match_envelopes(&value).expect_err("shape should fail");
        assert_eq!(error.code(), code, "pointer={pointer} error={error}");
    }

    expect(
        base_active(),
        "/active_patterns/0/kind",
        None,
        "backend.mir.active_pattern.kind.unsupported",
    );
    expect(
        base_active(),
        "/active_patterns/0/return_carrier",
        None,
        "backend.mir.active_pattern.return_carrier.unsupported",
    );
    expect(
        base_active(),
        "/active_patterns/0/has_miss_path",
        Some(serde_json::json!(false)),
        "backend.mir.active_pattern.invariant.invalid",
    );
    expect(
        base_active(),
        "/active_patterns/0/body",
        None,
        "backend.mir.active_pattern.body.missing",
    );
    expect(
        base_active(),
        "/active_patterns/0/exprs",
        None,
        "backend.mir.active_pattern.exprs.missing",
    );
    expect(
        base_active(),
        "/active_patterns/0/body",
        Some(serde_json::json!(9)),
        "backend.mir.active_pattern.body.unresolved",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/target",
        None,
        "backend.mir.match.target.missing",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/target",
        Some(serde_json::json!(9)),
        "backend.mir.match.reference.unresolved",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms",
        None,
        "backend.mir.match.arms.missing",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms",
        Some(serde_json::json!([])),
        "backend.mir.match.arms.empty",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/lowering",
        None,
        "backend.mir.match.lowering.missing",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/lowering/arm_count",
        Some(serde_json::json!(2)),
        "backend.mir.match.lowering.inconsistent",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms/0/pattern/span",
        None,
        "backend.mir.pattern.span.missing",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms/0/pattern/kind/kind",
        Some(serde_json::json!("future")),
        "backend.mir.pattern.kind.unsupported",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms/0/pattern/kind",
        Some(serde_json::json!({"kind":"var"})),
        "backend.mir.pattern.field.missing",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms/0/pattern/kind",
        Some(serde_json::json!({"kind":{"kind":"future"},"name":"A","miss_target":"next_arm"})),
        "backend.mir.pattern.active_kind.unsupported",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms/0/pattern/kind",
        Some(serde_json::json!({"kind":{"kind":"partial"},"name":"A","miss_target":"future"})),
        "backend.mir.pattern.jump_target.unsupported",
    );
    expect(
        base_match(),
        "/functions/0/exprs/2/kind/arms/0/pattern/kind",
        Some(serde_json::json!({"kind":{"kind":"partial"},"name":"A"})),
        "backend.mir.pattern.active_invariant.invalid",
    );
}

#[test]
fn no_alloc_artifact_requires_v1_schema_and_proven_summary() {
    for (label, schema, summary, expected) in [
        (
            "missing",
            "",
            "no_alloc",
            "backend.mir.allocation_summary.schema_missing",
        ),
        (
            "unknown_schema",
            "reml.allocation-summary/99",
            "no_alloc",
            "backend.mir.allocation_summary.schema_unsupported",
        ),
        (
            "unproven",
            "reml.allocation-summary/1",
            "unknown",
            "backend.mir.allocation_summary.contract_unproven",
        ),
    ] {
        let schema_field = if schema.is_empty() {
            String::new()
        } else {
            format!(r#", "allocation_summary_schema": "{schema}""#)
        };
        let spec = format!(
            r#"{{
              "schema_version": "frontend-mir/0.8",
              "producer": {{"name": "reml-frontend", "version": "0.0.0"}},
              "target_contract": {{"name": "reml-backend-mir", "version": "0.4"}},
              "module": "no_alloc_{label}",
              "functions": [{{
                "name": "guarded",
                "span": {{"start": 0, "end": 1}},
                "attributes": ["no_alloc"]{schema_field},
                "allocation_summary": "{summary}",
                "params": [],
                "return_type": "Int",
                "exprs": [{{"id": 0, "span": {{"start": 0, "end": 1}}, "ty": "Int", "kind": {{"kind": "literal", "value": {{"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}}}}],
                "body": 0
              }}]
            }}"#
        );
        let tmp = env::temp_dir().join(format!("reml_mir_no_alloc_{label}.json"));
        fs::write(&tmp, spec).expect("fixture write");
        let error = MirModuleSpec::from_file(&tmp).expect_err("invalid summary must fail");
        assert_eq!(error.code(), expected, "unexpected error: {error}");
        fs::remove_file(tmp).expect("fixture cleanup");
    }
}

#[test]
fn no_alloc_artifact_body_digest_is_required_and_verified() {
    let mut function = serde_json::json!({
        "name": "guarded",
        "span": {"start": 0, "end": 1},
        "attributes": ["no_alloc"],
        "allocation_summary_schema": "reml.allocation-summary/1",
        "allocation_summary": "no_alloc",
        "params": [],
        "return_type": "Int",
        "exprs": [{"id": 0, "span": {"start": 0, "end": 1}, "ty": "Int", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}}],
        "body": 0
    });
    let mut root = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name": "reml-frontend", "version": "0.0.0"},
        "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
        "module": "no_alloc_digest",
        "functions": [function.clone()]
    });
    let missing = validate_function_envelopes(&root).expect_err("digest is mandatory");
    assert_eq!(
        missing.code(),
        "backend.mir.allocation_summary.body_digest_missing"
    );

    let digest = mir_function_allocation_body_sha256(&function).expect("digest");
    function["allocation_body_sha256"] = Value::String(digest);
    root["functions"][0] = function.clone();
    validate_function_envelopes(&root).expect("matching digest");

    for disposition in ["may_alloc", "unknown"] {
        root["functions"][0]["allocation_evidence"] = serde_json::json!([{
            "schema_version": "reml.allocation-source/1",
            "disposition": disposition
        }]);
        let error = validate_function_envelopes(&root).expect_err("inconsistent evidence");
        assert_eq!(
            error.code(),
            "backend.mir.allocation_summary.evidence_mismatch"
        );
    }
    root["functions"][0] = function;
    root["functions"][0]["exprs"][0]["kind"]["value"]["value"] = Value::Number(2.into());
    let mismatch = validate_function_envelopes(&root).expect_err("tamper must fail");
    assert_eq!(
        mismatch.code(),
        "backend.mir.allocation_summary.body_digest_mismatch"
    );
}

#[test]
fn unknown_pattern_is_rejected_before_lowering() -> Result<(), io::Error> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "unknown_pattern_module",
  "functions": [{
    "name": "@unknown_pattern",
    "return_type": "i64",
    "exprs": [
      {"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}},
      {"id": 1, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 2, "raw": "2", "base": "base10"}}},
      {"id": 2, "ty": "i64", "kind": {
        "kind": "match",
        "target": 0,
        "arms": [{"pattern": {"span": {"start": 10, "end": 20}, "kind": {"kind": "future_pattern"}}, "body": 1}]
      }}
    ],
    "body": 2
  }]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_unknown_pattern.json");
    fs::write(&tmp, spec)?;
    let error = MirModuleSpec::from_file(&tmp).expect_err("unknown pattern should fail closed");
    fs::remove_file(tmp)?;
    assert_eq!(error.code(), "backend.mir.pattern.kind.unsupported");
    Ok(())
}

#[test]
fn unknown_active_pattern_kind_is_rejected_before_lowering() -> Result<(), io::Error> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "module": "unknown_active_pattern_module",
  "functions": [{
    "name": "@unknown_active_pattern",
    "return_type": "i64",
    "exprs": [
      {"id": 0, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 1, "raw": "1", "base": "base10"}}},
      {"id": 1, "ty": "i64", "kind": {"kind": "literal", "value": {"kind": "int", "value": 2, "raw": "2", "base": "base10"}}},
      {"id": 2, "span": {"start": 10, "end": 20}, "ty": "i64", "kind": {
        "kind": "match",
        "target": 0,
        "arms": [{
          "pattern": {"span": {"start": 10, "end": 20}, "kind": {
            "kind": {"kind": "future_active_kind"},
            "name": "@FutureActive",
            "miss_target": "next_arm"
          }},
          "body": 1
        }]
      }}
    ],
    "body": 2
  }]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_unknown_active_pattern.json");
    fs::write(&tmp, spec)?;
    let error = MirModuleSpec::from_file(&tmp).expect_err("unknown active kind should fail");
    fs::remove_file(tmp)?;
    assert_eq!(error.code(), "backend.mir.pattern.active_kind.unsupported");
    Ok(())
}

#[test]
/// Checks that legacy FFI JSON from outside the frontend is rejected.
fn legacy_ffi_calls_are_rejected_before_deserialize() -> Result<(), io::Error> {
    let spec = r#"
{
  "schema_version": "frontend-mir/0.8",
  "producer": {"name": "reml-frontend", "version": "0.0.0"},
  "target_contract": {"name": "reml-backend-mir", "version": "0.4"},
  "functions": [
    {
      "name": "@json_main",
      "return_type": "unit",
      "ffi_calls": [
        {
          "name": "printf",
          "calling_conv": "ccc",
          "args": ["i32"],
          "return": "i32",
          "variadic": true
        }
      ],
      "exprs": [{"id": 0, "ty": "unit", "kind": {"kind": "block"}}],
      "body": 0
    }
  ]
}
"#;
    let tmp = env::temp_dir().join("reml_mir_variadic_test.json");
    fs::write(&tmp, spec)?;
    let error = MirModuleSpec::from_file(&tmp).expect_err("legacy ffi_calls should fail");
    assert_eq!(error.code(), "backend.mir.ffi_calls.legacy_unsupported");
    fs::remove_file(tmp)?;
    Ok(())
}
