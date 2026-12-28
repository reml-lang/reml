use super::*;

#[test]
fn imported_std_callable_alias_uses_fixed_api_identity() {
    let id = StdApiId::from_canonical_path("std.collections.list.push_back");
    assert_eq!(
        canonical_std_operation_name("push_back", id).as_deref(),
        Some("std.collections.list.push_back")
    );
}

#[test]
fn inline_collection_namespace_alias_is_canonicalized() {
    let field = serde_json::json!({
        "kind": "field_access",
        "target": {"kind": "identifier", "name": "Map"},
        "field": {"name": "get"}
    });
    assert_eq!(
        nested_field_operation_name(&field).as_deref(),
        Some("std.collections.map.get")
    );
}

#[test]
fn fixed_width_numeric_mir_tokens_preserve_range_and_float_format() {
    assert_eq!(checked_signed(Some(127), "i8"), Ok(MirValue::Int(127)));
    assert!(checked_signed(Some(128), "i8").is_err());
    assert_eq!(checked_unsigned(Some(255), "u8"), Ok(MirValue::UInt(255)));
    assert!(checked_unsigned(Some(256), "u8").is_err());
    assert_eq!(
        checked_signed(Some(i32::MAX as i128), "i32"),
        Ok(MirValue::Int(i32::MAX as i128))
    );
    assert!(checked_signed(Some(i32::MAX as i128 + 1), "i32").is_err());

    let value = 1.0_f64 / 10.0;
    assert_eq!(
        float_result(value, "f32"),
        MirValue::Float((value as f32) as f64)
    );
    assert_eq!(float_result(value, "f64"), MirValue::Float(value));
    assert_ne!(float_result(value, "f32"), float_result(value, "f64"));
}

#[test]
fn string_operators_and_collection_keys_use_original_scalar_order() {
    let composed = MirValue::String("é\0".into());
    let decomposed = MirValue::SharedString(Arc::new("e\u{301}\0".into()));
    let ascii = MirValue::String("f\0".into());
    for (operator, left, right, expected) in [
        ("==", &composed, &decomposed, false),
        ("!=", &composed, &decomposed, true),
        ("<", &decomposed, &ascii, true),
        ("<", &ascii, &decomposed, false),
        ("<=", &composed, &decomposed, false),
        (">", &decomposed, &ascii, false),
        (">=", &decomposed, &composed, false),
    ] {
        assert_eq!(
            binary(operator, left.clone(), right.clone(), "Bool"),
            Ok(MirValue::Bool(expected)),
        );
    }
    assert!(!mir_collection_value_eq(&composed, &decomposed));
    assert_eq!(
        mir_collection_value_cmp(&composed, &decomposed),
        CmpOrdering::Greater
    );
    assert_eq!(
        mir_collection_value_cmp(&ascii, &decomposed),
        CmpOrdering::Greater
    );
    assert!(!mir_collection_value_eq(&composed, &ascii));
}

#[test]
fn composite_collection_keys_group_float_equivalents_without_changing_value_equality() {
    let first = MirValue::Tuple(vec![
        MirValue::Float(0.0),
        MirValue::Float(f64::from_bits(0xfff8_0000_0000_0002)),
    ]);
    let second = MirValue::Tuple(vec![
        MirValue::Float(-0.0),
        MirValue::Float(f64::from_bits(0x7ff8_0000_0000_0001)),
    ]);
    assert!(mir_collection_value_eq(&first, &second));
    assert_eq!(
        mir_collection_value_cmp(&first, &second),
        CmpOrdering::Equal
    );
    assert_eq!(
        binary("==", first.clone(), second.clone(), "Bool"),
        Ok(MirValue::Bool(false))
    );
    let set = mir_set_from_values(vec![first, second]);
    let [MirValue::Tuple(fields)] = set.as_slice() else {
        panic!("同値のキーが一件残る");
    };
    assert!(matches!(
        fields.as_slice(),
        [MirValue::Float(zero), MirValue::Float(nan)]
            if zero.is_sign_positive() && nan.to_bits() == 0xfff8_0000_0000_0002
    ));
}

#[test]
fn valid_resource_limit_constructor_returns_ok() {
    assert_eq!(
        mir_resource_limit_ok("@MemoryLimitBytes", MirValue::Int(1)),
        adt("Ok", vec![adt("@MemoryLimitBytes", vec![MirValue::Int(1)])])
    );
    assert_eq!(
        mir_resource_limit_ok("@CpuCores", MirValue::Int(2)),
        adt("Ok", vec![adt("@CpuCores", vec![MirValue::Int(2)])])
    );
}

#[test]
fn stream_v2_result_releases_discarded_source_and_preserves_absolute_spans() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let machine = Machine::new(&program, InterpreterOptions::default());
    let result = machine
        .parser_reply_to_result_with_input_len(
            ParserReplyValue::success(MirValue::String("abc".into()), 3),
            "",
            7,
        )
        .expect("stream result projection");
    let MirValue::Record(result) = result else {
        panic!("ParseResult record");
    };
    assert_eq!(result.get("offset"), Some(&MirValue::Int(3)));
    assert_eq!(result.get("rest"), Some(&MirValue::String(String::new())));
    let Some(MirValue::Constructor { name, args }) = result.get("span") else {
        panic!("ParseResult span option");
    };
    assert_eq!(name, "Some");
    let [MirValue::Record(span)] = args.as_slice() else {
        panic!("ParseResult absolute span");
    };
    let Some(MirValue::Record(end)) = span.get("end") else {
        panic!("ParseResult span end");
    };
    assert_eq!(end.get("byte"), Some(&MirValue::Int(3)));
}

#[test]
fn public_parse_limits_apply_typed_settings_and_builder_extensions_within_engine_ceilings() {
    let config = vec![
        MirValue::Constructor {
            name: "ParseLimits".into(),
            args: vec![
                MirValue::Int(2_000),
                MirValue::Int(300),
                MirValue::Int(400),
                MirValue::Int(500),
                MirValue::Int(600),
            ],
        },
        MirValue::Record(BTreeMap::from([
            ("limits.max_steps".into(), MirValue::Int(700)),
            ("limits.max_diagnostics".into(), MirValue::Int(8)),
        ])),
    ];
    let limits = decode_public_parse_execution_limits(&config, 1_000, 650, 256);
    assert_eq!(limits.max_input_bytes, 1_000);
    assert_eq!(limits.max_steps, 650);
    assert_eq!(limits.max_call_depth, 256);
    assert_eq!(limits.max_ast_nodes, 600);
    assert_eq!(limits.max_backtracks, 400);
    assert_eq!(limits.max_memo_entries, 500);
    assert_eq!(limits.max_diagnostics, 8);

    let zero = decode_public_parse_execution_limits(
        &[MirValue::Constructor {
            name: "ParseLimits".into(),
            args: vec![
                MirValue::Int(0),
                MirValue::Int(-1),
                MirValue::Int(-1),
                MirValue::Int(-1),
                MirValue::Int(-1),
            ],
        }],
        1_000,
        650,
        256,
    );
    assert_eq!(zero.max_input_bytes, 0);
    assert!(zero.configuration_failure().is_some());
    assert_eq!(zero.max_call_depth, 256);
    assert_eq!(zero.max_repeat_items, 1_000_000);
}

#[test]
fn public_parse_run_counts_each_literal_in_fixed_repetition_for_the_builder_node_limit() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let parser = ParserValue::Repeat {
        parser: Box::new(ParserValue::Literal("a".into())),
        min: 3,
        max: Some(3),
    };
    let make_plan = || {
        mir_parser_to_plan(&parser, &mut 0)
            .unwrap()
            .expect("repeat parser has a canonical plan")
    };
    let config = |limit| {
        vec![MirValue::Record(BTreeMap::from([(
            "limits.max_ast_nodes".into(),
            MirValue::Int(limit),
        )]))]
    };
    let limited = machine
        .execute_public_parser_plan(make_plan(), "aaa", &config(3))
        .unwrap();
    assert!(limited.value.is_none());
    assert_eq!(
        limited.structured_diagnostics[0].code,
        "parser.budget.ast_nodes"
    );
    let allowed = machine
        .execute_public_parser_plan(make_plan(), "aaa", &config(4))
        .unwrap();
    assert!(allowed.value.is_some());
    assert_eq!(allowed.offset, 3);
}

#[test]
fn text_unicode_helpers_preserve_profiles_and_boundary_rules() {
    assert_eq!(constructor_leaf("TextPattern::GraphemeSeq"), "GraphemeSeq");
    assert_eq!(constructor_leaf("TextPattern.Literal"), "Literal");
    assert_eq!(
        reml_text_core::unicode_case::to_casefold("Straße"),
        "strasse"
    );
    assert_eq!(
        reml_text_core::unicode_case::to_casefold("ＣＡＦÉ"),
        "ｃａｆé"
    );
    assert_eq!(
        mir_replace_grapheme_sequence("e\u{301}e\u{301}", "e\u{301}", "x"),
        "xx"
    );
    assert_eq!(
        mir_replace_grapheme_sequence("a\u{301}", "\u{301}", "x"),
        "a\u{301}"
    );
    assert_eq!(UnicodeSegmentation::graphemes("👩‍💻", true).count(), 1);
    assert_eq!(UnicodeSegmentation::graphemes("e\u{301}", true).count(), 1);
    assert_eq!(UnicodeWidthStr::width("界"), 2);
    assert_eq!(UnicodeWidthStr::width("·"), 1);
    assert_eq!(UnicodeWidthStr::width("👩‍💻"), 2);
}

#[test]
fn regex_ast_limit_counts_syntax_nodes_instead_of_bytes() {
    let literal = regex_syntax::Parser::new().parse("é").unwrap();
    let repetition = regex_syntax::Parser::new().parse("a+").unwrap();
    assert_eq!(mir_regex_syntax_node_count(&literal), 1);
    assert!(mir_regex_syntax_node_count(&repetition) > 1);
}

#[test]
fn invalid_utf8_reports_the_first_invalid_byte_offset() {
    assert_eq!(
        mir_unicode_error("InvalidUtf8", Some(1), "bytes.decode_utf8", None),
        MirValue::Record(BTreeMap::from([
            (
                "kind".into(),
                MirValue::Constructor {
                    name: "UnicodeErrorKind::InvalidUtf8".into(),
                    args: Vec::new(),
                },
            ),
            (
                "offset".into(),
                MirValue::Constructor {
                    name: "Some".into(),
                    args: vec![MirValue::Int(1)],
                },
            ),
            ("phase".into(), MirValue::String("bytes.decode_utf8".into())),
        ]))
    );
}

#[test]
fn unicode_components_track_separate_version_numbers() {
    assert_eq!(unicode_segmentation::UNICODE_VERSION, (16, 0, 0));
    assert_eq!(unicode_normalization::UNICODE_VERSION, (17, 0, 0));
    assert_eq!(unicode_width::UNICODE_VERSION, (15, 1, 0));
    assert_eq!(reml_text_core::unicode_case::UNICODE_VERSION, "17.0.0");
}

#[test]
fn mir_supported_std_operations_exist_in_the_canonical_manifest() {
    for entry in reml_contracts::stdlib_api::manifest().entries {
        if entry.category == reml_contracts::stdlib_api::StdApiCategory::Value
            && mir_std_operation_availability(entry.identity_path())
                == MirStdOperationAvailability::Supported
        {
            let id = entry.id().expect("value operation ID");
            assert!(
                is_canonical_value_operation(entry.identity_path(), id),
                "MIR supported operation must be canonical: {}",
                entry.source_path
            );
        }
    }
}

/// `std.math` の契約が公開 MIR で使えるとする関数は、評価器にも登録されている。
#[test]
fn math_functions_that_claim_mir_support_are_implemented() {
    use reml_contracts::stdlib::v3::{math_values_catalog_contract, ExecutionRouteV3};
    use reml_contracts::stdlib::{Availability, Engine};

    let missing = math_values_catalog_contract()
        .execution
        .into_iter()
        .filter(|entry| !matches!(entry.route, ExecutionRouteV3::FrontendOnly))
        .filter(|entry| {
            entry.availability.engines.iter().any(|row| {
                row.engine == Engine::PublicMir
                    && row.availability.status == Availability::Supported
            })
        })
        .map(|entry| {
            entry
                .surface_key
                .as_str()
                .trim_start_matches("value:")
                .to_owned()
        })
        .filter(|path| {
            mir_std_operation_availability(path) == MirStdOperationAvailability::Unsupported
        })
        .collect::<std::collections::BTreeSet<_>>();
    assert!(missing.is_empty(), "評価器にない公開操作: {missing:?}");
}

#[test]
fn rtdtih_selected_routes_match_mir_implementations() {
    use reml_contracts::stdlib_route_coverage::{coverage, RouteAvailability};

    for entry in coverage().entries {
        let actual = mir_std_operation_availability(&entry.source_path);
        let expected = match entry.mir {
            RouteAvailability::Supported => MirStdOperationAvailability::Supported,
            RouteAvailability::Unsupported | RouteAvailability::NotAudited => {
                MirStdOperationAvailability::Unsupported
            }
        };
        assert_eq!(
            actual, expected,
            "route coverage drift: {} (owner={}, reopen={})",
            entry.source_path, entry.owner, entry.reopen_condition
        );
    }
}

#[test]
fn rfcpeh_selected_routes_match_v09_mir_implementations() {
    use reml_execution_routes::public_execution_routes::{
        routes, validate_routes, PublicRouteAvailability,
    };

    let routes = routes();
    validate_routes(&routes).expect("RFCPEH route projection valid");
    for entry in routes.entries {
        assert_eq!(entry.mir, PublicRouteAvailability::Supported);
        assert_eq!(
            mir_std_operation_availability(&entry.source_path),
            MirStdOperationAvailability::Supported,
            "RFCPEH MIR route drift: {}",
            entry.source_path
        );
    }
}

#[test]
fn rndpech_availability_matches_network_and_data_mir_implementations() {
    use reml_execution_routes::execution_availability::{rows, validate_rows};

    let rows = rows().expect("RNDPECH availability parse");
    validate_rows(&rows).expect("RNDPECH availability valid");
    for row in rows.into_iter().filter(|row| row.engine == "mir") {
        let expected = if row.status == "supported" {
            MirStdOperationAvailability::Supported
        } else {
            MirStdOperationAvailability::Unsupported
        };
        assert_eq!(
            mir_std_operation_availability(row.operation),
            expected,
            "RNDPECH MIR availability drift: {}",
            row.operation
        );
    }
}

#[test]
fn rndpech_url_round_trips_https_and_rejects_invalid_encoding() {
    let parsed = mir_url_parse("HTTPS://Example.TEST/v1?q=a%20b#top");
    let MirValue::Constructor { name, args } = parsed else {
        panic!("Url.parse result");
    };
    assert_eq!(name, "Ok");
    let [MirValue::Record(url)] = args.as_slice() else {
        panic!("Url.parse success payload");
    };
    assert_eq!(
        mir_url_to_text(url).unwrap(),
        "https://example.test/v1?q=a%20b#top"
    );

    let invalid = mir_url_parse("https://example.test/%zz");
    let MirValue::Constructor { name, args } = invalid else {
        panic!("Url.parse failure result");
    };
    assert_eq!(name, "Err");
    let [MirValue::Record(error)] = args.as_slice() else {
        panic!("Url.parse failure payload");
    };
    assert_eq!(
        error["diagnostic_key"],
        MirValue::String("net.url.invalid_path".into())
    );
}

#[test]
fn url_parse_and_build_use_ascii_authority_hosts() {
    let mut parts = BTreeMap::from([
        ("scheme".into(), MirValue::String("HTTP".into())),
        ("user_info".into(), mir_option(None)),
        ("host".into(), MirValue::String("例え。test".into())),
        ("port".into(), mir_option(None)),
        ("path".into(), MirValue::String("/".into())),
        ("query".into(), mir_option(None)),
        ("fragment".into(), mir_option(None)),
    ]);
    for result in [mir_url_parse("HTTP://例え.test/"), mir_url_build(&parts)] {
        let Some(Some(MirValue::Record(url))) = adt_payload(&result, "Ok") else {
            panic!("URL正規化結果: {result:?}");
        };
        assert_eq!(mir_url_to_text(&url).unwrap(), "http://xn--r8jz45g.test/");
    }

    parts.insert("host".into(), MirValue::String("bad#host.test".into()));
    for result in [
        mir_url_parse("http://a\u{200d}b.test/"),
        mir_url_build(&parts),
    ] {
        let Some(Some(MirValue::Record(error))) = adt_payload(&result, "Err") else {
            panic!("不正なhostの診断: {result:?}");
        };
        assert_eq!(
            error["diagnostic_key"],
            MirValue::String("net.url.invalid_host".into())
        );
        assert_eq!(error["kind"], adt("UrlErrorKind::InvalidHost", Vec::new()));
    }
}

#[test]
fn rndpech_json_stringify_preserves_escaping_and_key_order() {
    let value = mir_json_from_serde(serde_json::json!({"z": 2, "a": "line\n\"q\""}));
    assert_eq!(
        crate::eval::named_operations::json::stringify(&adt("Some", vec![value])).unwrap(),
        r#"{"a":"line\n\"q\"","z":2}"#
    );
    assert_eq!(
        crate::eval::named_operations::json::stringify(&adt("None", Vec::new())).unwrap(),
        "null"
    );
}

#[test]
fn p30_021_string_converts_to_an_owned_diagnostic_with_23_fields() {
    let diagnostic = mir_diagnostic_from_string("message".into());
    let MirValue::Record(fields) = diagnostic else {
        panic!("Diagnostic record");
    };
    assert_eq!(fields.len(), 23);
    assert_eq!(
        fields.get("schema_version"),
        Some(&MirValue::String("4.0.0".into()))
    );
    assert_eq!(
        fields.get("message"),
        Some(&MirValue::String("message".into()))
    );
    assert_eq!(
        fields.get("code"),
        Some(&mir_some(MirValue::String("errors.message".into())))
    );
}

#[test]
fn p30_027_assert_eq_returns_an_owned_diagnostic() {
    assert_eq!(
        mir_assert_eq_result(&MirValue::Int(7), &MirValue::Int(7)),
        MirValue::Constructor {
            name: "Ok".into(),
            args: vec![MirValue::Unit],
        }
    );

    let MirValue::Constructor { name, args } =
        mir_assert_eq_result(&MirValue::Int(7), &MirValue::Int(8))
    else {
        panic!("Result constructor");
    };
    assert_eq!(name, "Err");
    let [MirValue::Record(diagnostic)] = args.as_slice() else {
        panic!("owned Diagnostic payload");
    };
    assert_eq!(diagnostic.len(), 23);
    assert_eq!(
        diagnostic.get("message"),
        Some(&MirValue::String(
            "assert_eq failed: actual=7 expected=8".into()
        ))
    );
    assert_eq!(
        diagnostic.get("code"),
        Some(&mir_some(MirValue::String("test.failed".into())))
    );
    assert_eq!(
        diagnostic.get("extensions"),
        Some(&MirValue::Map(vec![
            (
                MirValue::String("actual".into()),
                mir_json_string("7"),
            ),
            (
                MirValue::String("expected".into()),
                mir_json_string("8"),
            ),
        ]))
    );
}

#[test]
fn rtdtih_unsupported_route_diagnostic_identifies_operation_engine_and_owner() {
    let path = "std.tools.lsp.server";
    let api_id = StdApiId::from_canonical_path(path).0;
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"Result<Unit,TestError>","body":1,"exprs":[
            {"id":0,"ty":"(Int,Int,Int,Int)->Range","std_api_id":api_id,"kind":{"kind":"identifier","ident":{"name":path}}},
            {"id":1,"ty":"Range","std_api_id":api_id,"kind":{"kind":"call","callee":0,"args":[]}}
        ]}]
    }))
    .unwrap();

    let diagnostic = ExecutableMirProgram::load_json(&bytes).unwrap_err();
    assert_eq!(
        diagnostic.code.as_ref(),
        "execution.mir.operation_unsupported"
    );
    assert_eq!(diagnostic.details["operation_path"], path);
    assert_eq!(diagnostic.details["std_api_id"], api_id);
    assert_eq!(diagnostic.details["engine"], "mir");
    assert_eq!(diagnostic.details["stage"], "prelink");
    assert_eq!(diagnostic.details["expected_owner"], "reml_interpreter");
}

#[test]
fn no_alloc_artifact_without_body_digest_is_rejected_before_execution() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{
            "name":"main",
            "attributes":["no_alloc"],
            "allocation_summary_schema":"reml.allocation-summary/1",
            "allocation_summary":"no_alloc",
            "return_type":"Int",
            "body":0,
            "exprs":[{"id":0,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}}]
        }]
    }))
    .unwrap();
    let diagnostic = ExecutableMirProgram::load_json(&bytes).unwrap_err();
    assert_eq!(
        diagnostic.code.as_ref(),
        "execution.mir.allocation_summary.body_digest_missing"
    );
}

#[test]
fn preflight_rejects_unsupported_async_wire_variants() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{
            "name":"main",
            "is_async":true,
            "return_type":"()",
            "body":0,
            "exprs":[
                {"id":0,"ty":"()","kind":{"kind":"async","body":1}},
                {"id":1,"ty":"()","kind":{"kind":"await","expr":2}},
                {"id":2,"ty":"Future<()>","kind":{"kind":"identifier","ident":{"name":"future"}}}
            ]
        }]
    }))
    .unwrap();
    let diagnostic = ExecutableMirProgram::load_json(&bytes).unwrap_err();
    assert_eq!(
        diagnostic.code.as_ref(),
        "execution.mir.variant_unsupported"
    );
}

#[test]
fn preflight_rejects_malformed_lowered_async_in_an_uncalled_function() {
    use reml_api_ids::EffectOpId;
    use serde_json::json;

    let future = json!({"id":1,"ty":"Future<i64>","kind":{"kind":"lambda","params":[{"name":"unexpected","ty":"i64"}],"body":0}});
    let operations = ["await", "spawn", "join"].map(|operation| {
        json!({"id":1,"ty":"i64","kind":{"kind":"perform_call","call":{
            "effect_op_id":EffectOpId::from_manifest_key(&format!("effect.async.{operation}.v1")),
            "effect":{"name":format!("effect.async.{operation}"),"span":{"start":0,"end":0}},
            "argument":0
        }}})
    });
    for unsupported in [future].into_iter().chain(operations) {
        let number = json!({"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}});
        let program = json!({
            "schema_version":"frontend-mir/0.8",
            "producer":{"name":"reml-frontend","version":"0"},
            "target_contract":{"name":"reml-backend-mir","version":"0.4"},
            "functions":[
                {"name":"main","return_type":"i64","body":0,"exprs":[number.clone()]},
                {"name":"unused","return_type":unsupported["ty"],"body":1,"exprs":[number,unsupported]}
            ],
        });
        let bytes = serde_json::to_vec(&program).unwrap();
        let diagnostic = ExecutableMirProgram::load_json(&bytes).unwrap_err();
        assert_eq!(
            diagnostic.code.as_ref(),
            "execution.mir.variant_unsupported",
            "{diagnostic:?}"
        );
        assert_eq!(diagnostic.function.as_deref(), Some("unused"));
    }
}

#[test]
fn snapshot_checks_are_read_only_and_reject_invalid_paths() {
    let root = std::env::temp_dir().canonicalize().unwrap().join(format!(
        "reml-snapshot-check-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&root).unwrap();
    let environment = std::collections::BTreeMap::from([
        (
            "REML_SNAPSHOT_ROOT".to_string(),
            root.to_string_lossy().into_owned(),
        ),
        ("REML_UPDATE_SNAPSHOTS".to_string(), "1".to_string()),
    ]);
    let verify = |name, value| mir_assert_snapshot(name, value, Some(&environment));
    assert_eq!(
        verify("missing", "value").unwrap_err().0,
        "snapshot.missing"
    );
    assert!(!root.join("missing.snap").exists());
    std::fs::write(root.join("same.snap"), "value\r\n").unwrap();
    assert!(verify("same", "value").is_ok());
    assert_eq!(
        verify("same", "different").unwrap_err().0,
        "snapshot.mismatch"
    );
    assert_eq!(
        verify("../escape", "value").unwrap_err().0,
        "snapshot.path_invalid"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("same.snap")).unwrap(),
        "value\r\n"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn fuzz_budget_rejects_out_of_range_values_without_clamping() {
    assert!(mir_fuzz_config_valid(&[1], 1, 1));
    assert!(mir_fuzz_config_valid(&[1], 10_000, 1_048_576));
    assert!(!mir_fuzz_config_valid(&[], 1, 1));
    assert!(!mir_fuzz_config_valid(&[1], 0, 1));
    assert!(!mir_fuzz_config_valid(&[1], 10_001, 1));
    assert!(!mir_fuzz_config_valid(&[1], 1, 0));
    assert!(!mir_fuzz_config_valid(&[1], 1, 1_048_577));
}

fn program(body: JsonValue) -> ExecutableMirProgram {
    load_program(body).unwrap()
}

fn load_program(body: JsonValue) -> Result<ExecutableMirProgram, MirDiagnostic> {
    ExecutableMirProgram::load_json(&program_bytes(body))
}

fn program_bytes(body: JsonValue) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name":"reml-frontend","version":"0.0.0"},
        "target_contract": {"name":"reml-backend-mir","version":"0.4"},
        "functions": [{"name":"main","return_type":"i64","body":body["body"],"exprs":body["exprs"]}]
    }))
    .unwrap()
}

#[test]
fn memory_layout_uses_the_supplied_target_projection() {
    let bytes = program_bytes(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"MemorySize","kind":{"kind":"identifier","ident":{
            "name":"type(MemoryLayout<RawPointer>)::size"
        }}}
    ]}));
    let without_target = ExecutableMirProgram::load_json(&bytes).unwrap();
    let outcome = without_target.run("main", vec![], InterpreterOptions::default());
    assert_eq!(
        outcome.diagnostic.unwrap().code.as_ref(),
        "execution.mir.layout_target_unavailable"
    );

    for width in [8, 4] {
        let loaded = ExecutableMirProgram::load_json_with_memory_layout(&bytes, |query| {
            assert_eq!(query.type_token, "RawPointer");
            query.value(width, width)
        })
        .unwrap();
        let outcome = loaded.run("main", vec![], InterpreterOptions::default());
        assert!(outcome.diagnostic.is_none(), "{:?}", outcome.diagnostic);
        assert_eq!(outcome.exit_status, Some(width as i32));
    }

    let error = ExecutableMirProgram::load_json_with_memory_layout(&bytes, |_| None).unwrap_err();
    assert_eq!(error.code.as_ref(), "execution.mir.layout_type_unsupported");
    assert_eq!(error.expr_id, Some(0));

    let generic = program_bytes(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"MemorySize","kind":{"kind":"identifier","ident":{
            "name":"type(MemoryLayout<'t7>)::size"
        }}}
    ]}));
    let error = ExecutableMirProgram::load_json_with_memory_layout(&generic, |_| None).unwrap_err();
    assert_eq!(error.code.as_ref(), "execution.mir.layout_type_unsupported");
    assert!(error.message.contains("型引数"), "{}", error.message);
}

#[test]
fn capability_requirements_check_the_artifact_and_live_grants() {
    let wire = serde_json::json!({
        "schema_version": "frontend-mir/0.8",
        "producer": {"name":"reml-frontend","version":"0.0.0"},
        "target_contract": {"name":"reml-backend-mir","version":"0.4"},
        "functions": [{
            "name":"main", "return_type":"i64", "body":0,
            "attributes": ["requires_capability:id=test.selected;stage=beta"],
            "capability_requirements": [{
                "schema_version":"reml.capability-requirement/2", "target":"main", "id":"test.selected",
                "stage":"beta", "compile_grant_stage":"stable", "runtime_effective_grants":["test.selected@stable"]
            }],
            "exprs":[{"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}}]
        }]
    });
    let load =
        |wire: &JsonValue| ExecutableMirProgram::load_json(&serde_json::to_vec(wire).unwrap());
    let mut missing = wire.clone();
    missing["functions"][0]["capability_requirements"] = serde_json::json!([]);
    assert_eq!(
        load(&missing).unwrap_err().code.as_ref(),
        "execution.mir.capability_requirement_invalid"
    );
    for (key, value, code) in [
        (
            "schema_version",
            serde_json::json!("reml.capability-requirement/1"),
            "execution.mir.capability_requirement_invalid",
        ),
        (
            "runtime_effective_grants",
            serde_json::json!(["test.other@stable"]),
            "execution.mir.capability_grant_missing",
        ),
        (
            "runtime_effective_grants",
            serde_json::json!(["test.selected@experimental"]),
            "execution.mir.capability_grant_stage_insufficient",
        ),
        (
            "compile_grant_stage",
            serde_json::json!("experimental"),
            "execution.mir.capability_compile_stage_insufficient",
        ),
    ] {
        let mut invalid = wire.clone();
        invalid["functions"][0]["capability_requirements"][0][key] = value;
        assert_eq!(load(&invalid).unwrap_err().code.as_ref(), code);
    }
    let program = load(&wire).unwrap();
    let mut options = InterpreterOptions::default();
    options.capabilities.insert("test.other".into());
    assert_eq!(
        program
            .run("main", Vec::new(), options.clone())
            .diagnostic
            .unwrap()
            .code
            .as_ref(),
        "execution.capability.denied"
    );
    options.grant_capability("test.selected".into(), CapabilityStage::Experimental);
    let rejected = program
        .run("main", Vec::new(), options.clone())
        .diagnostic
        .unwrap();
    assert_eq!(
        rejected.code.as_ref(),
        "execution.capability.stage_insufficient"
    );
    assert_eq!(rejected.details["capability"], "test.selected");
    assert_eq!(rejected.details["required_stage"], "beta");
    assert_eq!(rejected.details["actual_stage"], "experimental");
    options.grant_capability("test.selected".into(), CapabilityStage::Beta);
    assert_eq!(
        program.run("main", Vec::new(), options).exit_status,
        Some(42)
    );
}

#[test]
fn prelink_rejects_control_flow_across_defer_boundaries_including_legacy_forms() {
    for (control, block) in [
        (
            serde_json::json!({"kind":"return","value":0}),
            serde_json::json!({"kind":"block","statements":[{"kind":{"kind":"defer","expr":2}}],"tail":0}),
        ),
        (
            serde_json::json!({"kind":"propagate","expr":0}),
            serde_json::json!({"kind":"block","defers":[2],"tail":0}),
        ),
    ] {
        let result = load_program(serde_json::json!({"body":3,"exprs":[
            {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}},
            {"id":1,"ty":"i64","kind":control},
            {"id":2,"ty":"i64","kind":{"kind":"block","tail":1}},
            {"id":3,"ty":"i64","kind":block}
        ]}));
        let Err(diagnostic) = result else {
            panic!("defer の境界を越える制御が受理されました");
        };
        assert_eq!(
            diagnostic.code.as_ref(),
            "execution.mir.defer_control_escape"
        );
        assert_eq!(diagnostic.expr_id, Some(1));
    }
}

#[test]
fn scoped_io_does_not_register_resources_if_handle_allocation_fails() {
    let to_path = "std.path.from_string";
    let with_writer = "std.io.with_writer";
    let operation = |path: &str| StdApiId::from_canonical_path(path).0;
    let program = program(serde_json::json!({"body":6,"exprs":[
        {"id":0,"ty":"(Str)->Path","std_api_id":operation(to_path),"kind":{"kind":"identifier","ident":{"name":to_path}}},
        {"id":1,"ty":"Str","kind":{"kind":"literal","value":{"kind":"string","value":"unused","string_kind":"normal"}}},
        {"id":2,"ty":"Path","std_api_id":operation(to_path),"kind":{"kind":"call","callee":0,"args":[1]}},
        {"id":3,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}},
        {"id":4,"ty":"(Writer)->i64","kind":{"kind":"lambda","params":[{"name":"writer","ty":"Writer"}],"body":3,"captures":[]}},
        {"id":5,"ty":"(Path,(Writer)->i64)->i64","std_api_id":operation(with_writer),"kind":{"kind":"identifier","ident":{"name":with_writer}}},
        {"id":6,"ty":"i64","std_api_id":operation(with_writer),"kind":{"kind":"call","callee":5,"args":[2,4]}}
    ]}));
    let mut options = InterpreterOptions {
        host: HostMode::deterministic(0),
        ..Default::default()
    };
    options.capabilities.insert("filesystem".into());
    let full = program.run("main", vec![], options.clone());
    assert_eq!(full.exit_status, Some(42), "{:?}", full.diagnostic);
    for limit in 0..full.usage.allocation_bytes {
        options.budget.max_allocation_bytes = limit;
        let outcome = program.run("main", vec![], options.clone());
        assert_eq!(
            outcome.diagnostic.unwrap().code.as_ref(),
            "execution.mir.budget_exhausted",
        );
        assert!(outcome.resource_leaks.is_empty(), "割当上限 {limit}");
    }
}

#[test]
fn rejects_retired_proof_mir() {
    let mut wire = serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"i64","body":0,"exprs":[
            {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
        ]}]
    });
    for field in ["invariant_enforcements", "loop_contracts"] {
        wire[field] = serde_json::json!([{}]);
        let diagnostic = ExecutableMirProgram::load_json(&serde_json::to_vec(&wire).unwrap())
            .expect_err("旧証明情報を含むMIRは実行できない");
        assert_eq!(
            diagnostic.code.as_ref(),
            "execution.mir.retired_field",
            "{field}"
        );
        wire.as_object_mut().unwrap().remove(field);
    }
}

fn execution_graph_base_wire() -> JsonValue {
    serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[
            {"name":"source","params":[],"return_type":"i64","body":0,"exprs":[
                {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":40,"raw":"40","base":"base10"}}}
            ]},
            {"name":"sink","params":[{"name":"value","ty":"i64","span":{"start":0,"end":0}}],"return_type":"i64","body":2,"exprs":[
                {"id":0,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"value"}}},
                {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}}},
                {"id":2,"ty":"i64","kind":{"kind":"binary","operator":"+","left":0,"right":1}}
            ]}
        ]
    })
}

fn execution_graph_wire() -> JsonValue {
    let mut wire = execution_graph_base_wire();
    wire["execution_graphs"] = serde_json::json!([{
        "schema_version":"reml.execution-graph/1",
        "graph_id":"pipeline",
        "generation":1,
        "input_type":"Unit",
        "output_type":"i64",
        "input_port":"pipeline:input",
        "output_port":"sink:out",
        "nodes":[
            {"id":"source","graph_id":"pipeline","generation":1,"callable_id":"workspace::demo::source","input_ports":[],"output_port":"source:out","span":{"start":0,"end":1}},
            {"id":"sink","graph_id":"pipeline","generation":1,"callable_id":"workspace::demo::sink","input_ports":["sink:in"],"output_port":"sink:out","span":{"start":2,"end":3}}
        ],
        "ports":[
            {"id":"pipeline:input","graph_id":"pipeline","generation":1,"direction":"output","type_id":"Unit","span":{"start":0,"end":0}},
            {"id":"source:out","graph_id":"pipeline","generation":1,"node_id":"source","direction":"output","type_id":"i64","span":{"start":0,"end":1}},
            {"id":"sink:in","graph_id":"pipeline","generation":1,"node_id":"sink","direction":"input","type_id":"i64","span":{"start":2,"end":3}},
            {"id":"sink:out","graph_id":"pipeline","generation":1,"node_id":"sink","direction":"output","type_id":"i64","span":{"start":2,"end":3}}
        ],
        "edges":[
            {"source":"source:out","target":"sink:in","kind":"data","capacity":1,"span":{"start":1,"end":2}}
        ],
        "latent_effects":[],
        "required_capabilities":[],
        "capture":"reusable"
    }]);
    wire
}

#[test]
fn typed_execution_graph_runs_in_order_on_a_shared_machine_with_fresh_state_per_run() {
    let bytes = serde_json::to_vec(&execution_graph_wire()).unwrap();
    let program = ExecutableMirProgram::load_json(&bytes).unwrap();
    assert_eq!(
        program.execution_graph_ids().collect::<Vec<_>>(),
        ["pipeline"]
    );
    for _ in 0..2 {
        let outcome =
            program.run_execution_graph("pipeline", MirValue::Unit, InterpreterOptions::default());
        assert_eq!(outcome.value.as_deref(), Some("42"));
        assert!(outcome.diagnostic.is_none());
        assert!(outcome.resource_leaks.is_empty());
        assert_eq!(
            outcome
                .operations
                .iter()
                .map(|event| (event.operation_path.as_str(), event.status))
                .collect::<Vec<_>>(),
            [
                ("execution_graph.pipeline.node.source", "started"),
                ("execution_graph.pipeline.node.source", "success"),
                ("execution_graph.pipeline.node.sink", "started"),
                ("execution_graph.pipeline.node.sink", "success"),
            ]
        );
    }
}

#[test]
fn versioned_execution_graph_abi_registers_and_runs_matching_provider_consumer_versions() {
    let mut wire = execution_graph_wire();
    let graph: ExecutionGraph =
        serde_json::from_value(wire["execution_graphs"][0].clone()).unwrap();
    wire.as_object_mut().unwrap().remove("execution_graphs");
    let mut program = ExecutableMirProgram::load_json(&serde_json::to_vec(&wire).unwrap()).unwrap();
    let envelope =
        reml_contracts::execution_graph_abi::write_execution_graph_abi(graph).expect("ABI writer");
    program
        .register_execution_graph_abi(&serde_json::to_vec(&envelope).unwrap())
        .expect("ABI reader");
    let outcome =
        program.run_execution_graph("pipeline", MirValue::Unit, InterpreterOptions::default());
    assert_eq!(outcome.value.as_deref(), Some("42"));

    let mut unknown = serde_json::to_value(envelope).unwrap();
    unknown["schema_version"] = "reml.execution-graph-abi/2".into();
    let error = program
        .register_execution_graph_abi(&serde_json::to_vec(&unknown).unwrap())
        .expect_err("unknown ABI version");
    assert_eq!(
        error.code.as_ref(),
        "execution.graph.abi.version_unsupported"
    );
}

#[test]
fn typed_execution_graph_releases_resources_on_cancellation_and_budget_failure() {
    let bytes = serde_json::to_vec(&execution_graph_wire()).unwrap();
    let program = ExecutableMirProgram::load_json(&bytes).unwrap();

    let cancelled = InterpreterOptions::default();
    cancelled.cancellation.store(true, Ordering::Relaxed);
    let outcome = program.run_execution_graph("pipeline", MirValue::Unit, cancelled);
    assert_eq!(
        outcome.diagnostic.as_ref().unwrap().message.as_ref(),
        "execution cancelled"
    );
    assert!(outcome.resource_leaks.is_empty());
    assert!(outcome.operations.is_empty());

    let mut constrained = InterpreterOptions::default();
    constrained.budget.max_steps = 1;
    let outcome = program.run_execution_graph("pipeline", MirValue::Unit, constrained);
    assert_eq!(
        outcome.diagnostic.as_ref().unwrap().code.as_ref(),
        "execution.mir.budget_exhausted"
    );
    let details = &outcome.diagnostic.as_ref().unwrap().details;
    assert_eq!(details["graph_id"], "pipeline");
    assert_eq!(details["node_id"], "source");
    assert_eq!(details["resource"], "steps");
    assert_eq!(details["limit"], 1);
    assert_eq!(details["observed"], 2);
    assert!(outcome.resource_leaks.is_empty());
    assert_eq!(
        outcome
            .operations
            .iter()
            .map(|event| event.status)
            .collect::<Vec<_>>(),
        ["started", "failed"]
    );
}

#[test]
fn typed_execution_graph_checks_declared_and_node_capability_stages_before_starting() {
    for requirement_in_graph in [false, true] {
        let mut wire = execution_graph_wire();
        let id = "test.pipeline";
        if requirement_in_graph {
            wire["execution_graphs"][0]["required_capabilities"] =
                serde_json::json!([{ "id": id, "minimum_stage": "stable" }]);
        } else {
            // The last node requires permission, including for older graph artifacts.
            wire["functions"][1]["attributes"] =
                serde_json::json!([format!("requires_capability:id={id};stage=stable")]);
            wire["functions"][1]["capability_requirements"] = serde_json::json!([{
                "schema_version": "reml.capability-requirement/2",
                "target": "sink", "id": id, "stage": "stable",
                "compile_grant_stage": "stable",
                "runtime_effective_grants": [format!("{id}@stable")]
            }]);
        }
        let program = ExecutableMirProgram::load_json(&serde_json::to_vec(&wire).unwrap()).unwrap();
        for (stage, code) in [
            (None, "execution.capability.denied"),
            (
                Some(CapabilityStage::Beta),
                "execution.capability.stage_insufficient",
            ),
        ] {
            let mut options = InterpreterOptions::default();
            if let Some(stage) = stage {
                options.grant_capability(id.to_owned(), stage);
            }
            let outcome = program.run_execution_graph("pipeline", MirValue::Unit, options);
            let diagnostic = outcome.diagnostic.expect("graph preflight diagnostic");
            assert_eq!(diagnostic.code.as_ref(), code);
            assert_eq!(diagnostic.details["graph_id"], "pipeline");
            assert_eq!(diagnostic.details["capability"], id);
            assert_eq!(diagnostic.details["required_stage"], "stable");
            assert_eq!(diagnostic.details["stage"], "preflight");
            if stage.is_some() {
                assert_eq!(diagnostic.details["actual_stage"], "beta");
            }
            if !requirement_in_graph {
                assert_eq!(diagnostic.details["node_id"], "sink");
            }
            assert!(outcome.operations.is_empty());
            assert!(outcome.resource_leaks.is_empty());
            assert_eq!(outcome.resource_audit[0]["code"], code);
            assert_eq!(
                outcome.resource_audit[0]["details"],
                serde_json::json!(diagnostic.details)
            );
        }
        let mut allowed = InterpreterOptions::default();
        allowed.grant_capability(id.to_owned(), CapabilityStage::Stable);
        let outcome = program.run_execution_graph("pipeline", MirValue::Unit, allowed);
        assert_eq!(outcome.value.as_deref(), Some("42"));
        assert!(outcome.diagnostic.is_none());
    }
}

#[test]
fn typed_execution_graph_skips_unstarted_nodes_and_releases_resources_after_failure() {
    let mut wire = execution_graph_wire();
    wire["functions"][1]["exprs"][1]["kind"]["value"]["value"] = serde_json::json!(0);
    wire["functions"][1]["exprs"][1]["kind"]["value"]["raw"] = serde_json::json!("0");
    wire["functions"][1]["exprs"][2]["kind"]["operator"] = serde_json::json!("/");
    let bytes = serde_json::to_vec(&wire).unwrap();
    let program = ExecutableMirProgram::load_json(&bytes).unwrap();
    let outcome =
        program.run_execution_graph("pipeline", MirValue::Unit, InterpreterOptions::default());
    assert_eq!(
        outcome.diagnostic.as_ref().unwrap().code.as_ref(),
        "execution.program.panic"
    );
    assert!(outcome.resource_leaks.is_empty());
    assert_eq!(
        outcome
            .operations
            .iter()
            .map(|event| event.status)
            .collect::<Vec<_>>(),
        ["started", "success", "started", "failed"]
    );
}

#[test]
fn typed_execution_graph_rejects_unsupported_settings_before_starting_nodes() {
    let options = |strategy: &str, memory: MirValue| {
        MirValue::Record(BTreeMap::from([
            (
                "execution".into(),
                MirValue::Record(BTreeMap::from([
                    ("strategy".into(), adt(strategy, Vec::new())),
                    ("error".into(), adt("FailFast", Vec::new())),
                    ("scheduling".into(), adt("Auto", Vec::new())),
                    ("backpressure".into(), adt("Block", Vec::new())),
                ])),
            ),
            (
                "resources".into(),
                MirValue::Record(BTreeMap::from([
                    ("memory".into(), memory),
                    ("cpu".into(), adt("None", Vec::new())),
                    ("annotations".into(), MirValue::Map(Vec::new())),
                ])),
            ),
        ]))
    };
    assert!(validate_plan_run_options(&options("Serial", adt("None", Vec::new()))).is_ok());
    let limits = validate_plan_run_options(&options(
        "Serial",
        adt(
            "Some",
            vec![adt("@MemoryLimitBytes", vec![MirValue::Int(1)])],
        ),
    ))
    .unwrap();
    assert_eq!(limits.memory.unwrap().resolve(None).unwrap().hard_bytes, 1);
    let unsupported =
        validate_plan_run_options(&options("Streaming", adt("None", Vec::new()))).unwrap_err();
    assert_eq!(
        unsupported.code.as_ref(),
        "execution.graph.setting_unsupported"
    );
    assert_eq!(unsupported.details["setting"], "execution.strategy");
    assert_eq!(unsupported.details["actual"], "Streaming");
    assert_eq!(unsupported.details["expected"], "Serial");
}

#[test]
fn typed_execution_graph_routes_explicit_public_inputs_over_data_edges() {
    let mut wire = execution_graph_wire();
    wire["execution_graphs"][0]["input_type"] = serde_json::json!("i64");
    wire["execution_graphs"][0]["nodes"] = wire["execution_graphs"][0]["nodes"].as_array().unwrap()
        [1..]
        .to_vec()
        .into();
    wire["execution_graphs"][0]["ports"] = serde_json::json!([
        {"id":"pipeline:input","graph_id":"pipeline","generation":1,"direction":"output","type_id":"i64","span":{"start":0,"end":0}},
        {"id":"sink:in","graph_id":"pipeline","generation":1,"node_id":"sink","direction":"input","type_id":"i64","span":{"start":2,"end":3}},
        {"id":"sink:out","graph_id":"pipeline","generation":1,"node_id":"sink","direction":"output","type_id":"i64","span":{"start":2,"end":3}}
    ]);
    wire["execution_graphs"][0]["edges"] = serde_json::json!([
        {"source":"pipeline:input","target":"sink:in","kind":"data","capacity":1,"span":{"start":1,"end":2}}
    ]);
    let program = ExecutableMirProgram::load_json(&serde_json::to_vec(&wire).unwrap()).unwrap();
    let outcome =
        program.run_execution_graph("pipeline", MirValue::Int(40), InterpreterOptions::default());
    assert_eq!(outcome.value.as_deref(), Some("42"));
    assert!(outcome.resource_leaks.is_empty());
}

#[test]
fn typed_execution_graph_routes_result_values_and_only_fails_them_explicitly() {
    let mut wire = execution_graph_wire();
    wire["functions"][0]["return_type"] = serde_json::json!("Result<i64,Str>");
    wire["functions"][0]["body"] = serde_json::json!(2);
    wire["functions"][0]["exprs"] = serde_json::json!([
        {"id":0,"ty":"(i64)->Result<i64,Str>","kind":{"kind":"identifier","ident":{"name":"Err"}}},
        {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":7,"raw":"7","base":"base10"}}},
        {"id":2,"ty":"Result<i64,Str>","kind":{"kind":"call","callee":0,"args":[1]}}
    ]);
    wire["execution_graphs"][0]["nodes"] = serde_json::json!([
        {"id":"source","graph_id":"pipeline","generation":1,"callable_id":"workspace::demo::source","input_ports":[],"output_port":"source:out","span":{"start":0,"end":1}}
    ]);
    wire["execution_graphs"][0]["ports"] = serde_json::json!([
        {"id":"pipeline:input","graph_id":"pipeline","generation":1,"direction":"output","type_id":"Unit","span":{"start":0,"end":0}},
        {"id":"source:out","graph_id":"pipeline","generation":1,"node_id":"source","direction":"output","type_id":"Result<i64,Str>","span":{"start":0,"end":1}}
    ]);
    wire["execution_graphs"][0]["edges"] = serde_json::json!([]);
    wire["execution_graphs"][0]["output_port"] = serde_json::json!("source:out");
    wire["execution_graphs"][0]["output_type"] = serde_json::json!("Result<i64,Str>");
    let program = ExecutableMirProgram::load_json(&serde_json::to_vec(&wire).unwrap()).unwrap();
    let delivered =
        program.run_execution_graph("pipeline", MirValue::Unit, InterpreterOptions::default());
    assert_eq!(delivered.value.as_deref(), Some("Err(7)"));

    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let error = machine
        .execute_execution_graph("pipeline", MirValue::Unit, true)
        .unwrap_err();
    assert_eq!(error.code.as_ref(), "execution.graph.node_failed");
    assert!(machine.resource_leaks().is_empty());
}

#[test]
fn typed_execution_graph_build_validation_and_execution_use_linear_indexes_at_scale() {
    for node_count in [100usize, 1_000, 10_000] {
        let construction_started = Instant::now();
        let mut wire = execution_graph_wire();
        let mut nodes = Vec::with_capacity(node_count);
        let mut ports = vec![serde_json::json!({
            "id":"scale:input","graph_id":"scale","generation":1,
            "direction":"output","type_id":"Unit","span":{"start":0,"end":0}
        })];
        let mut edges = Vec::with_capacity(node_count.saturating_sub(1));
        for index in 0..node_count {
            let id = format!("n{index}");
            let output = format!("{id}:out");
            let inputs = if index == 0 {
                Vec::new()
            } else {
                vec![format!("{id}:in")]
            };
            nodes.push(serde_json::json!({
                "id":id,"graph_id":"scale","generation":1,
                "callable_id":if index == 0 { "workspace::demo::source" } else { "workspace::demo::sink" },
                "input_ports":inputs,"output_port":output,"span":{"start":index,"end":index + 1}
            }));
            if index > 0 {
                ports.push(serde_json::json!({
                    "id":format!("n{index}:in"),"graph_id":"scale","generation":1,
                    "node_id":format!("n{index}"),"direction":"input","type_id":"i64",
                    "span":{"start":index,"end":index + 1}
                }));
                edges.push(serde_json::json!({
                    "source":format!("n{}:out", index - 1),"target":format!("n{index}:in"),
                    "kind":"data","capacity":1,"span":{"start":index,"end":index + 1}
                }));
            }
            ports.push(serde_json::json!({
                "id":format!("n{index}:out"),"graph_id":"scale","generation":1,
                "node_id":format!("n{index}"),"direction":"output","type_id":"i64",
                "span":{"start":index,"end":index + 1}
            }));
        }
        wire["execution_graphs"] = serde_json::json!([{
            "schema_version":"reml.execution-graph/1","graph_id":"scale","generation":1,
            "input_type":"Unit","output_type":"i64","input_port":"scale:input",
            "output_port":format!("n{}:out", node_count - 1),"nodes":nodes,"ports":ports,
            "edges":edges,"latent_effects":[],"required_capabilities":[],"capture":"reusable"
        }]);
        let construction = construction_started.elapsed();
        let validation_started = Instant::now();
        let program = ExecutableMirProgram::load_json(&serde_json::to_vec(&wire).unwrap()).unwrap();
        let validation = validation_started.elapsed();
        let execution_started = Instant::now();
        let outcome =
            program.run_execution_graph("scale", MirValue::Unit, InterpreterOptions::default());
        let execution = execution_started.elapsed();
        assert!(outcome.diagnostic.is_none());
        assert!(outcome.resource_leaks.is_empty());
        assert_eq!(outcome.operations.len(), node_count * 2);
        eprintln!(
            "typed_execution_graph_scale nodes={node_count} construction_ns={} validation_ns={} execution_ns={}",
            construction.as_nanos(),
            validation.as_nanos(),
            execution.as_nanos()
        );
    }
}

#[test]
fn executes_a_scalar_block() {
    let program = program(serde_json::json!({"body":3,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":20,"raw":"20","base":"base10"}}},
        {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":22,"raw":"22","base":"base10"}}},
        {"id":2,"ty":"i64","kind":{"kind":"binary","operator":"+","left":0,"right":1}},
        {"id":3,"ty":"i64","kind":{"kind":"block","statements":[],"tail":2}}
    ]}));
    let outcome = program.run("main", vec![], InterpreterOptions::default());
    assert_eq!(outcome.value.as_deref(), Some("42"));
    assert_eq!(outcome.exit_status, Some(42));
}

#[test]
fn rppeth_parse_control_reply_preserves_consumption_commitment_and_expected_tokens() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let trailing = || ParserValue::Value(Box::new(MirValue::Unit));
    let symbol = |text: &str| ParserValue::Symbol {
        trailing: Box::new(trailing()),
        text: text.into(),
    };
    let consumed_failure = || ParserValue::SkipR(Box::new(symbol("a")), Box::new(symbol("b")));

    let attempt = ParserValue::Or(
        Box::new(ParserValue::Attempt(Box::new(consumed_failure()))),
        Box::new(symbol("a")),
    );
    let reply = machine.parse_parser_reply(&attempt, "a").unwrap();
    assert!(reply.is_success());
    assert_eq!(reply.offset, 1);
    assert!(reply.consumed);
    assert!(!reply.committed);

    let cut = ParserValue::Or(
        Box::new(ParserValue::Cut(Box::new(consumed_failure()))),
        Box::new(symbol("a")),
    );
    let reply = machine.parse_parser_reply(&cut, "a").unwrap();
    assert!(!reply.is_success());
    assert_eq!(reply.offset, 1);
    assert!(reply.consumed);
    assert!(reply.committed);

    let cut_here = ParserValue::Or(
        Box::new(ParserValue::SkipR(
            Box::new(ParserValue::SkipL(
                Box::new(symbol("a")),
                Box::new(ParserValue::CutHere),
            )),
            Box::new(symbol("b")),
        )),
        Box::new(symbol("a")),
    );
    let reply = machine.parse_parser_reply(&cut_here, "a").unwrap();
    assert!(!reply.is_success());
    assert_eq!(reply.offset, 1);
    assert!(reply.consumed);
    assert!(reply.committed);

    let label = ParserValue::Label {
        name: "decimal integer".into(),
        parser: Box::new(ParserValue::Int10),
    };
    let reply = machine.parse_parser_reply(&label, "x").unwrap();
    assert_eq!(reply.expected, vec!["decimal integer"]);

    let reply = machine
        .parse_parser_reply(&ParserValue::Spanned(Box::new(ParserValue::Int10)), "42x")
        .unwrap();
    assert_eq!(reply.offset, 2);
    let Some(MirValue::Tuple(values)) = reply.value else {
        panic!("spanned parser must return a tuple");
    };
    assert_eq!(values[0], MirValue::String("42".into()));
    assert_eq!(values[1], mir_parser_span(Some("42x"), 0, 2));
}

#[test]
fn public_mir_core_parsers_match_shared_plan_execution_and_the_reference() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let trailing = ParserValue::Value(Box::new(MirValue::Unit));
    let comma = ParserValue::Symbol {
        trailing: Box::new(trailing.clone()),
        text: ",".into(),
    };
    let parser = ParserValue::SkipR(
        Box::new(ParserValue::SepBy {
            item: Box::new(ParserValue::Int10),
            separator: Box::new(comma),
            at_least_one: true,
        }),
        Box::new(ParserValue::Eof),
    );
    for source in ["1,22", "1,", "あ"] {
        let reference = machine.parse_parser_reply(&parser, source).unwrap();
        let plan = mir_parser_to_plan(&parser, &mut 0)
            .unwrap()
            .expect("G3 core parser must lower to a canonical plan");
        let canonical = machine
            .execute_public_parser_plan(plan, source, &[])
            .unwrap();
        assert_eq!(canonical.value, reference.value, "value drift: {source:?}");
        assert_eq!(
            canonical.offset, reference.offset,
            "offset drift: {source:?}"
        );
        assert_eq!(
            canonical.consumed, reference.consumed,
            "consumption drift: {source:?}"
        );
        assert_eq!(
            canonical.committed, reference.committed,
            "commit drift: {source:?}"
        );
        assert_eq!(
            canonical.expected, reference.expected,
            "expected-set drift: {source:?}"
        );
    }
}

#[test]
fn rppeth_recovery_reply_preserves_actions_sync_and_limits() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let trailing = ParserValue::Value(Box::new(MirValue::Unit));
    let until = ParserValue::Symbol {
        trailing: Box::new(trailing),
        text: ";".into(),
    };
    let parser = |action| ParserValue::Recover {
        parser: Box::new(ParserValue::Int10),
        until: Box::new(until.clone()),
        with: Box::new(MirValue::String("fallback".into())),
        action,
    };
    let profile = ParserRecoveryProfile {
        collect: true,
        max_diagnostics: 1,
        sync_tokens: vec![";".into()],
    };

    for action in [
        RecoveryActionValue::Default,
        RecoveryActionValue::Skip,
        RecoveryActionValue::Insert("=".into()),
        RecoveryActionValue::Context("expected assignment".into()),
    ] {
        let mut machine = Machine::new(&program, InterpreterOptions::default());
        machine.parser_recovery_profile = profile.clone();
        let reply = machine
            .parse_parser_reply(&parser(action.clone()), "x;rest")
            .unwrap();
        assert_eq!(reply.value, Some(MirValue::String("fallback".into())));
        assert_eq!(reply.offset, 2);
        assert!(reply.consumed);
        assert!(!reply.committed);
        let recovery = reply.recovery.expect("recovery metadata");
        assert_eq!(recovery.message, "integer");
        assert_eq!(recovery.offset, 0);
        assert_eq!(recovery.action, action);
        assert_eq!(recovery.sync.as_deref(), Some(";"));
    }

    let mut machine = Machine::new(&program, InterpreterOptions::default());
    machine.parser_recovery_profile = ParserRecoveryProfile {
        collect: true,
        max_diagnostics: 0,
        sync_tokens: vec![";".into()],
    };
    let reply = machine
        .parse_parser_reply(&parser(RecoveryActionValue::Default), "x;rest")
        .unwrap();
    assert!(!reply.is_success());
    assert!(reply.recovery.is_none());

    let mut machine = Machine::new(&program, InterpreterOptions::default());
    machine.parser_recovery_profile = profile;
    let sequenced = ParserValue::SkipR(
        Box::new(ParserValue::Then(
            Box::new(parser(RecoveryActionValue::Default)),
            Box::new(ParserValue::Int10),
        )),
        Box::new(ParserValue::Eof),
    );
    let reply = machine.parse_parser_reply(&sequenced, "x;42").unwrap();
    assert!(reply.is_success());
    assert_eq!(reply.offset, 4);
    assert_eq!(
        reply
            .recovery
            .expect("sequence must retain recovery")
            .action,
        RecoveryActionValue::Default
    );
}

#[test]
fn shared_parse_plan_evaluates_named_mir_callbacks_and_eof_in_one_executor() {
    use reml_parse_plan::{
        CallbackRef, IntegerOutput, NodeId, PlanNode, ValueKind, PLAN_FORMAT_VERSION,
    };

    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(3),
        nodes: vec![
            PlanNode::Integer {
                radix: 10,
                output: IntegerOutput::Int,
            },
            PlanNode::Map {
                child: NodeId(0),
                callback: CallbackRef::Named {
                    symbol: "increment".into(),
                    input: ValueKind::Int,
                    output: ValueKind::Int,
                },
            },
            PlanNode::Eof,
            PlanNode::SkipRight {
                left: NodeId(1),
                right: NodeId(2),
            },
        ],
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    };
    let plan_json = serde_json::to_string(&plan).unwrap();
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[
            {
                "name":"increment",
                "params":[{"name":"value","ty":"i64","span":{"start":0,"end":0}}],
                "return_type":"i64",
                "body":2,
                "exprs":[
                    {"id":0,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"value"}}},
                    {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
                    {"id":2,"ty":"i64","kind":{"kind":"binary","operator":"+","left":0,"right":1}}
                ]
            },
            {
                "name":"main",
                "params":[],
                "return_type":"Str",
                "body":3,
                "exprs":[
                    {"id":0,"ty":"(Str,Str)->Str","kind":{"kind":"identifier","ident":{"name":"internal.std.parse.plan.run_json"}}},
                    {"id":1,"ty":"Str","kind":{"kind":"literal","value":{"kind":"string","string_kind":"normal","value":plan_json}}},
                    {"id":2,"ty":"Str","kind":{"kind":"literal","value":{"kind":"string","string_kind":"normal","value":"41"}}},
                    {"id":3,"ty":"Str","kind":{"kind":"call","callee":0,"args":[1,2]}}
                ]
            }
        ]
    }))
    .unwrap();
    let program = ExecutableMirProgram::load_json(&bytes).unwrap();

    let outcome = program.run("main", vec![], InterpreterOptions::default());
    assert!(outcome.diagnostic.is_none(), "{:?}", outcome.diagnostic);
    let envelope: reml_parse_plan::PlanEnvelope =
        serde_json::from_str(outcome.value.as_deref().unwrap()).unwrap();
    assert_eq!(envelope.status, reml_parse_plan::PlanStatus::Success);
    assert_eq!(envelope.value, Some(PlanValue::Int(42)));
    assert_eq!(envelope.offset, 2);
    assert_eq!(envelope.metrics.callback_count, 1);
    assert!(outcome
        .operations
        .iter()
        .any(|event| event.operation_path == "internal.std.parse.plan.run_json"));
}

#[test]
fn racpeh_future_map_evaluates_once_when_spawned_and_joined() {
    let duration = "std.time.duration.from_millis";
    let sleep = "std.concurrency.task.sleep_async";
    let map = "std.concurrency.task.future.map";
    let spawn = "std.concurrency.task.spawn";
    let join = "std.concurrency.task.join_task";
    let operation = |path: &str| StdApiId::from_canonical_path(path).0;
    let exprs = serde_json::json!([
        {"id":0,"ty":"(Int)->Duration","std_api_id":operation(duration),"kind":{"kind":"identifier","ident":{"name":duration}}},
        {"id":1,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":2,"ty":"Duration","std_api_id":operation(duration),"kind":{"kind":"call","callee":0,"args":[1]}},
        {"id":3,"ty":"(Duration)->Future<Unit>","std_api_id":operation(sleep),"kind":{"kind":"identifier","ident":{"name":sleep}}},
        {"id":4,"ty":"Future<Unit>","std_api_id":operation(sleep),"kind":{"kind":"call","callee":3,"args":[2]}},
        {"id":5,"ty":"Unit","kind":{"kind":"identifier","ident":{"name":"ignored"}}},
        {"id":6,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}},
        {"id":7,"ty":"(Unit)->Int","kind":{"kind":"lambda","params":[{"name":"ignored","span":{"start":0,"end":0},"ty":"Unit"}],"body":6,"captures":[]}},
        {"id":8,"ty":"(Future<Unit>,(Unit)->Int)->Future<Int>","std_api_id":operation(map),"kind":{"kind":"identifier","ident":{"name":map}}},
        {"id":9,"ty":"Future<Int>","std_api_id":operation(map),"kind":{"kind":"call","callee":8,"args":[4,7]}},
        {"id":10,"ty":"(Future<Int>)->Task<Int>","std_api_id":operation(spawn),"kind":{"kind":"identifier","ident":{"name":spawn}}},
        {"id":11,"ty":"Task<Int>","std_api_id":operation(spawn),"kind":{"kind":"call","callee":10,"args":[9]}},
        {"id":12,"ty":"Task<Int>","kind":{"kind":"identifier","ident":{"name":"task"}}},
        {"id":13,"ty":"(Task<Int>)->Result<Int,AsyncError>","std_api_id":operation(join),"kind":{"kind":"identifier","ident":{"name":join}}},
        {"id":14,"ty":"Result<Int,AsyncError>","std_api_id":operation(join),"kind":{"kind":"call","callee":13,"args":[12]}},
        {"id":15,"ty":"Result<Int,AsyncError>","kind":{"kind":"block","statements":[{"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"task"}},"value":11,"mutable":false}}],"tail":14}}
    ]);
    let first = program(serde_json::json!({"body":15,"exprs":exprs}));
    let first = first.run("main", vec![], InterpreterOptions::default());
    assert_eq!(first.value.as_deref(), Some("Ok(42)"));
    assert_eq!(first.operations.len(), 5);
    let spawn_event = &first.operations[3];
    let join_event = &first.operations[4];
    assert_eq!(spawn_event.task_id, Some(1));
    assert_eq!(spawn_event.phase.as_deref(), Some("admitted"));
    assert_eq!(spawn_event.pending_count, Some(1));
    assert_eq!(join_event.task_id, Some(1));
    assert_eq!(join_event.phase.as_deref(), Some("join"));
    assert_eq!(join_event.pending_count, Some(1));

    let second_join_exprs = serde_json::json!([
        {"id":0,"ty":"(Int)->Duration","std_api_id":operation(duration),"kind":{"kind":"identifier","ident":{"name":duration}}},
        {"id":1,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":2,"ty":"Duration","std_api_id":operation(duration),"kind":{"kind":"call","callee":0,"args":[1]}},
        {"id":3,"ty":"(Duration)->Future<Unit>","std_api_id":operation(sleep),"kind":{"kind":"identifier","ident":{"name":sleep}}},
        {"id":4,"ty":"Future<Unit>","std_api_id":operation(sleep),"kind":{"kind":"call","callee":3,"args":[2]}},
        {"id":5,"ty":"Unit","kind":{"kind":"identifier","ident":{"name":"ignored"}}},
        {"id":6,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}},
        {"id":7,"ty":"(Unit)->Int","kind":{"kind":"lambda","params":[{"name":"ignored","span":{"start":0,"end":0},"ty":"Unit"}],"body":6,"captures":[]}},
        {"id":8,"ty":"(Future<Unit>,(Unit)->Int)->Future<Int>","std_api_id":operation(map),"kind":{"kind":"identifier","ident":{"name":map}}},
        {"id":9,"ty":"Future<Int>","std_api_id":operation(map),"kind":{"kind":"call","callee":8,"args":[4,7]}},
        {"id":10,"ty":"(Future<Int>)->Task<Int>","std_api_id":operation(spawn),"kind":{"kind":"identifier","ident":{"name":spawn}}},
        {"id":11,"ty":"Task<Int>","std_api_id":operation(spawn),"kind":{"kind":"call","callee":10,"args":[9]}},
        {"id":12,"ty":"Task<Int>","kind":{"kind":"identifier","ident":{"name":"task"}}},
        {"id":13,"ty":"(Task<Int>)->Result<Int,AsyncError>","std_api_id":operation(join),"kind":{"kind":"identifier","ident":{"name":join}}},
        {"id":14,"ty":"Result<Int,AsyncError>","std_api_id":operation(join),"kind":{"kind":"call","callee":13,"args":[12]}},
        {"id":15,"ty":"Result<Int,AsyncError>","std_api_id":operation(join),"kind":{"kind":"call","callee":13,"args":[12]}},
        {"id":16,"ty":"Result<Int,AsyncError>","kind":{"kind":"block","statements":[
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"task"}},"value":11,"mutable":false}},
            {"kind":{"kind":"expr","expr":14}}
        ],"tail":15}}
    ]);
    let second = program(serde_json::json!({"body":16,"exprs":second_join_exprs}));
    let second = second.run("main", vec![], InterpreterOptions::default());
    assert!(second.value.as_deref().is_some_and(
        |value| value.starts_with("Err({") && value.contains("kind: InvalidTaskState")
    ));
}

#[test]
fn p30_019_with_task_scope_cleans_up_tasks_and_scope_after_body_failure() {
    let duration = "std.time.duration.from_millis";
    let sleep = "std.concurrency.task.sleep_async";
    let scope_spawn = "std.concurrency.task.task_scope.spawn";
    let with_scope = "std.concurrency.task.with_task_scope";
    let operation = |path: &str| StdApiId::from_canonical_path(path).0;
    let scoped = serde_json::json!({"body":14,"exprs":[
        {"id":0,"ty":"(Int)->Duration","std_api_id":operation(duration),"kind":{"kind":"identifier","ident":{"name":duration}}},
        {"id":1,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":2,"ty":"Duration","std_api_id":operation(duration),"kind":{"kind":"call","callee":0,"args":[1]}},
        {"id":3,"ty":"(Duration)->Future<Unit>","std_api_id":operation(sleep),"kind":{"kind":"identifier","ident":{"name":sleep}}},
        {"id":4,"ty":"Future<Unit>","std_api_id":operation(sleep),"kind":{"kind":"call","callee":3,"args":[2]}},
        {"id":5,"ty":"TaskScope","kind":{"kind":"identifier","ident":{"name":"scope"}}},
        {"id":6,"ty":"(TaskScope,Future<Unit>)->Task<Unit>","std_api_id":operation(scope_spawn),"kind":{"kind":"identifier","ident":{"name":scope_spawn}}},
        {"id":7,"ty":"Task<Unit>","std_api_id":operation(scope_spawn),"kind":{"kind":"call","callee":6,"args":[5,4]}},
        {"id":8,"ty":"(Int)->Result<Int,Int>","kind":{"kind":"identifier","ident":{"name":"Err"}}},
        {"id":9,"ty":"Int","kind":{"kind":"literal","value":{"kind":"int","value":7,"raw":"7","base":"base10"}}},
        {"id":10,"ty":"Result<Int,Int>","kind":{"kind":"call","callee":8,"args":[9]}},
        {"id":11,"ty":"Result<Int,Int>","kind":{"kind":"block","statements":[{"kind":{"kind":"expr","expr":7}}],"tail":10}},
        {"id":12,"ty":"(TaskScope)->Result<Int,Int>","kind":{"kind":"lambda","params":[{"name":"scope","span":{"start":0,"end":0},"ty":"TaskScope"}],"body":11,"captures":[]}},
        {"id":13,"ty":"((TaskScope)->Result<Int,Int>)->Result<Int,Int>","std_api_id":operation(with_scope),"kind":{"kind":"identifier","ident":{"name":with_scope}}},
        {"id":14,"ty":"Result<Int,Int>","std_api_id":operation(with_scope),"kind":{"kind":"call","callee":13,"args":[12]}}
    ]});
    let mut panicking = scoped.clone();
    panicking["exprs"][9] = serde_json::json!({
        "id": 9, "ty": "Str", "kind": {"kind": "literal", "value": {"kind": "string", "value": "scope body failed"}}
    });
    panicking["exprs"][10] = serde_json::json!({
        "id": 10, "ty": "Never", "kind": {"kind": "panic", "argument": 9}
    });

    for (fixture, panics) in [(scoped, false), (panicking, true)] {
        let scoped = program(fixture);
        let mut machine = Machine::new(&scoped, InterpreterOptions::default());
        let result = machine.value(0, 14);

        if panics {
            let error = result.expect_err("scope body must preserve the panic diagnostic");
            assert_eq!(error.code.as_ref(), "execution.program.panic");
            assert_eq!(error.message.as_ref(), "scope body failed");
        } else {
            assert_eq!(result.expect("scope body must execute").display(), "Err(7)");
        }
        assert!(machine.task_scopes.is_empty());
        assert!(machine.pending_tasks.is_empty());
        assert_eq!(machine.joined_task_ids, HashSet::from([1]));
        assert!(machine.operation_events.iter().any(|event| {
            event.operation_path == with_scope
                && event.phase.as_deref() == Some("scope_enter")
                && event.scope_id == Some(1)
        }));
    }
}

#[test]
fn rfcpeh_path_cli_and_config_accept_valid_and_reject_invalid_carriers() {
    assert!(matches!(
        mir_sandbox_path(("logs/output.txt", EffectiveStyle::Posix), ("/workspace", EffectiveStyle::Posix), false),
        MirValue::Constructor { ref name, .. } if name == "Ok"
    ));
    assert!(matches!(
        mir_sandbox_path(("../escape.txt", EffectiveStyle::Posix), ("/workspace", EffectiveStyle::Posix), false),
        MirValue::Constructor { ref name, .. } if name == "Err"
    ));

    let command = cli_flag_command();
    assert_eq!(
        reml_contracts::cli_decoder::match_command(&command, &["--missing".into()])
            .err()
            .expect("unknown flag")
            .kind,
        reml_contracts::cli_decoder::ErrorKind::UnknownFlag,
    );
    assert!(matches!(
        mir_compatibility_profile("toml-relaxed"),
        MirValue::Constructor { ref name, .. } if name == "Ok"
    ));
    assert!(matches!(
        mir_compatibility_profile("unknown"),
        MirValue::Constructor { ref name, .. } if name == "Err"
    ));
}

#[test]
fn rfcpeh_scoped_io_invalidates_the_handle_after_callback_failure() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let mut host = HostMode::deterministic(0);
    if let HostMode::Deterministic { files, .. } = &mut host {
        files.insert("input.txt".into(), Vec::new());
    }
    let mut machine = Machine::new(
        &program,
        InterpreterOptions {
            host,
            ..Default::default()
        },
    );
    let expr = machine.expr(0, 0).unwrap().clone();
    let result = machine.call_scoped_io(
        0,
        &expr,
        crate::eval::scoped_io::ScopedIoKind::Reader,
        "input.txt",
        MirValue::String("@callable:main".into()),
        false,
    );
    assert!(result.is_err());
    assert!(machine.active_io_handles.is_empty());
}

#[test]
fn preflight_rejects_dangling_expression_references() {
    let dangling = serde_json::json!({"body":0,"exprs":[{"id":0,"ty":"i64","kind":{"kind":"binary","operator":"+","left":1,"right":2}}]});
    let bytes = serde_json::to_vec(&serde_json::json!({"schema_version":"frontend-mir/0.8","producer":{"name":"reml-frontend","version":"0"},"target_contract":{"name":"reml-backend-mir","version":"0.4"},"functions":[{"name":"main","return_type":"i64","body":dangling["body"],"exprs":dangling["exprs"]}]})).unwrap();
    assert_eq!(
        ExecutableMirProgram::load_json(&bytes)
            .unwrap_err()
            .code
            .as_ref(),
        "execution.mir.expr_unresolved"
    );
}

#[test]
fn preflight_rejects_variadic_functions_with_an_engine_diagnostic() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{
            "name":"main",
            "params":[{"name":"head","span":{"start":0,"end":0},"ty":"i64"}],
            "varargs":true,
            "return_type":"i64",
            "body":0,
            "exprs":[{"id":0,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"head"}}}]
        }]
    }))
    .unwrap();

    let diagnostic = ExecutableMirProgram::load_json(&bytes).unwrap_err();
    assert_eq!(
        diagnostic.code.as_ref(),
        "execution.mir.variadic_unsupported"
    );
    assert!(diagnostic.message.contains("main"));
}

#[test]
fn execution_enforces_the_budget_and_captures_breakpoint_snapshots() {
    let program = program(
        serde_json::json!({"body":0,"exprs":[{"id":0,"span":{"start":1,"end":2},"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}}]}),
    );
    let mut options = InterpreterOptions::default();
    options.budget.max_steps = 0;
    assert_eq!(
        program
            .run("main", vec![], options)
            .diagnostic
            .unwrap()
            .code
            .as_ref(),
        "execution.mir.budget_exhausted"
    );
    let mut options = InterpreterOptions::default();
    options.debug.break_expr_ids.insert(0);
    assert_eq!(program.run("main", vec![], options).breakpoints.len(), 1);

    let baseline = program.run("main", vec![], InterpreterOptions::default());
    let mut options = InterpreterOptions::default();
    options.debug.trace = true;
    options.debug.step_mode = DebugStepMode::Into;
    let debugged = program.run("main", vec![], options);
    assert_eq!(debugged.value, baseline.value);
    assert_eq!(debugged.usage, baseline.usage);
    assert!(!debugged.breakpoints.is_empty());

    let mut options = InterpreterOptions::default();
    options.budget.max_call_depth = 0;
    assert_eq!(
        program
            .run("main", vec![], options)
            .diagnostic
            .unwrap()
            .message
            .as_ref(),
        "resource budget exhausted: call_depth"
    );
    let mut options = InterpreterOptions::default();
    options.budget.max_allocation_bytes = 0;
    assert_eq!(
        program
            .run("main", vec![], options)
            .diagnostic
            .unwrap()
            .message
            .as_ref(),
        "resource budget exhausted: allocation"
    );
    let mut options = InterpreterOptions::default();
    options.budget.wall_time = Duration::ZERO;
    assert_eq!(
        program
            .run("main", vec![], options)
            .diagnostic
            .unwrap()
            .message
            .as_ref(),
        "resource budget exhausted: wall_time"
    );
    let options = InterpreterOptions::default();
    options.cancellation.store(true, Ordering::Relaxed);
    assert_eq!(
        program
            .run("main", vec![], options)
            .diagnostic
            .unwrap()
            .message
            .as_ref(),
        "execution cancelled"
    );
}

#[test]
fn runtime_rejects_out_of_bounds_array_indexes() {
    let program = program(serde_json::json!({
        "body": 2,
        "exprs": [
            {"id":0,"ty":"[Int64; 1]","kind":{"kind":"literal","value":{"kind":"array","elements":[{"kind":"literal","value":{"kind":"int","value":7,"raw":"7","base":"base10"}}]}}},
            {"id":1,"ty":"Int64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
            {"id":2,"ty":"Int64","kind":{"kind":"index","target":0,"index":1}}
        ]
    }));
    let outcome = program.run("main", vec![], InterpreterOptions::default());
    let diagnostic = outcome.diagnostic.unwrap();
    assert_eq!(diagnostic.code.as_ref(), "execution.program.panic");
    assert_eq!(diagnostic.message.as_ref(), "array index is out of range");
}

#[test]
fn runtime_budget_contract_records_all_interpreter_enforcement_values() {
    use reml_contracts::resource_cost::{seal_resource_cost_authority, ResourceCostExpr};
    use reml_analysis_model::semantic_query::ContractTarget;
    use reml_analysis_model::semantic_query::SemanticDefinitionIdentity;

    let authority = seal_resource_cost_authority(
        ContractTarget {
            definition: SemanticDefinitionIdentity {
                package_id: "workspace".into(),
                module_id: "Demo".into(),
                def_id: "workspace::Demo::main".into(),
            },
            semantic_target_sha256: "a".repeat(64),
        },
        "1".repeat(64),
        "2".repeat(64),
        "3".repeat(64),
        "4".repeat(64),
        ResourceCostExpr::Operation {
            steps: 1,
            allocation_bytes: 0,
        },
    )
    .unwrap();
    let budget = ResourceBudget::default();
    let contract = budget.contract(&authority).unwrap();
    assert_eq!(contract.max_steps, budget.max_steps);
    assert_eq!(contract.max_cleanup_steps, budget.max_cleanup_steps);
    assert_eq!(contract.max_call_depth, budget.max_call_depth as u64);
    assert_eq!(contract.max_allocation_bytes, budget.max_allocation_bytes);
    assert_eq!(contract.wall_time_ns, budget.wall_time.as_nanos() as u64);
    assert_eq!(
        contract.cleanup_wall_time_ns,
        budget.cleanup_wall_time.as_nanos() as u64
    );
}

#[test]
fn debug_controller_pauses_evaluation_until_resume() {
    let program = program(
        serde_json::json!({"body":0,"exprs":[{"id":0,"span":{"start":1,"end":2},"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":7,"raw":"7","base":"base10"}}}]}),
    );
    let (controller, stops) = debug_session_channel();
    let mut options = InterpreterOptions::default();
    options.debug.break_expr_ids.insert(0);
    options.debug.controller = Some(controller.clone());
    let (completed_tx, completed_rx) = mpsc::channel();
    let worker = std::thread::spawn(move || {
        let outcome = program.run("main", vec![], options);
        completed_tx.send(outcome.value).unwrap();
    });

    let stopped = stops.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(stopped.reason, DebugStopReason::Breakpoint);
    assert_eq!(stopped.snapshot.expr_id, 0);
    assert!(completed_rx
        .recv_timeout(Duration::from_millis(20))
        .is_err());

    controller.resume(DebugResumeAction::Continue);
    let value = completed_rx.recv_timeout(Duration::from_secs(1)).unwrap();
    assert_eq!(value.as_deref(), Some("7"));
    worker.join().unwrap();
}

#[test]
fn conditional_breakpoint_leaves_local_values_unchanged() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","params":[{"name":"input","span":{"start":0,"end":0},"ty":"i64"}],"return_type":"i64","body":0,"exprs":[
            {"id":0,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"input"}}}
        ]}]
    }))
    .unwrap();
    let program = ExecutableMirProgram::load_json(&bytes).unwrap();
    let mut options = InterpreterOptions::default();
    options
        .debug
        .conditional_breakpoints
        .push(ConditionalBreakpoint {
            expr_id: 0,
            local: "input".into(),
            equals: "42".into(),
        });
    let outcome = program.run("main", vec![MirValue::Int(42)], options);
    assert_eq!(outcome.value.as_deref(), Some("42"));
    assert_eq!(outcome.breakpoints.len(), 1);
    assert_eq!(outcome.breakpoints[0].locals[0].value, "42");
}

#[test]
fn source_breakpoints_map_stably_to_debug_source_locations() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "debug":{
            "schemaVersion":"frontend-mir-debug/0.1",
            "sources":[{"id":1,"path":"/workspace/main.reml","workspaceRelativePath":"src/main.reml","lineStarts":[0,10]}],
            "functions":[],
            "locations":[{"id":1,"kind":"expr","mirId":0,"source":{"fileId":1,"start":10,"end":11,"startLine":2,"startColumn":1,"endLine":2,"endColumn":2},"scope":{"function":"main"}}]
        },
        "functions":[{"name":"main","return_type":"i64","body":0,"exprs":[
            {"id":0,"span":{"start":10,"end":11},"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}}
        ]}]
    }))
    .unwrap();
    let program = ExecutableMirProgram::load_json(&bytes).unwrap();
    let mut options = InterpreterOptions::default();
    options.debug.source_breakpoints.push(SourceBreakpoint {
        path: "src/main.reml".into(),
        line: 2,
        condition: None,
    });
    let outcome = program.run("main", vec![], options);
    assert_eq!(outcome.breakpoints.len(), 1);
    assert_eq!(
        outcome.breakpoints[0].source,
        Some(SourceLocation {
            path: "src/main.reml".into(),
            line: 2,
            column: 1,
        })
    );
}

#[test]
fn integer_casts_reject_zero_width_and_handle_128_bits_safely() {
    use reml_mir::MirCastTarget;
    assert!(cast(MirValue::Int(0), MirCastTarget::SignedInt { bits: 0 }).is_err());
    assert!(cast(MirValue::Int(0), MirCastTarget::UnsignedInt { bits: 0 }).is_err());
    assert_eq!(
        cast(
            MirValue::Int(i128::MAX),
            MirCastTarget::SignedInt { bits: 128 }
        ),
        Ok(MirValue::Int(i128::MAX))
    );
    assert_eq!(
        cast(
            MirValue::Int(i128::MAX),
            MirCastTarget::UnsignedInt { bits: 128 }
        ),
        Ok(MirValue::UInt(i128::MAX as u128))
    );
}

#[test]
fn numeric_casts_to_bool_treat_only_zero_as_false() {
    use reml_mir::MirCastTarget;
    let cases = [
        (MirValue::Int(0), false),
        (MirValue::Int(-1), true),
        (MirValue::UInt(0), false),
        (MirValue::UInt(u64::MAX.into()), true),
        (MirValue::Float(-0.0), false),
        (MirValue::Float(0.25), true),
        (MirValue::Float(f64::NAN), true),
    ];
    for (value, expected) in cases {
        assert_eq!(
            cast(value, MirCastTarget::Bool),
            Ok(MirValue::Bool(expected))
        );
    }
}

#[test]
fn float_casts_round_to_32_bits_and_preserve_64_bit_precision() {
    use reml_mir::MirCastTarget;
    let value = 1.0_f64 / 10.0;
    assert_eq!(
        cast(MirValue::Float(value), MirCastTarget::Float { bits: 32 }),
        Ok(MirValue::Float((value as f32) as f64))
    );
    assert_eq!(
        cast(MirValue::Float(value), MirCastTarget::Float { bits: 64 }),
        Ok(MirValue::Float(value))
    );
    assert!(cast(MirValue::Float(value), MirCastTarget::Float { bits: 16 }).is_err());
}

#[test]
fn interpreter_accepts_the_canonical_format_specs_allowed_by_the_frontend() {
    assert_eq!(
        format_values(
            "n={:04} hex={:X} f={:.2} {{ok}}",
            &[MirValue::Int(7), MirValue::Int(255), MirValue::Float(1.25)]
        ),
        Ok(MirValue::String("n=0007 hex=FF f=1.25 {ok}".into()))
    );
    assert!(format_values("{}", &[]).is_err());
    assert!(format_values("{:x}", &[MirValue::String("x".into())]).is_err());
}

#[test]
fn float_literal_decoder_normalizes_digit_separators_on_all_raw_paths() {
    assert_eq!(parse_float_literal_raw("3.141_592"), Ok(3.141_592));
    assert_eq!(parse_float_literal_raw("1_2.5e-1"), Ok(1.25));
    assert!(parse_float_literal_raw("1.2.3").is_err());

    let literal = serde_json::json!({"kind":"float","raw":"3.141_592"});
    assert_eq!(parse_literal(&literal), Ok(MirValue::Float(3.141_592)));
    assert_eq!(
        scalar_pattern_value(&MirScalarLiteral::Float {
            raw: "3.141_592".into()
        }),
        Some(MirValue::Float(3.141_592))
    );
}

#[test]
fn checked_integer_addition_matches_rust_for_all_representative_pairs() {
    let values = [i64::MIN, -1, 0, 1, i64::MAX];
    for a in values {
        for b in values {
            let expected = a.checked_add(b).map(|value| MirValue::Int(value as i128));
            let actual = binary(
                "+",
                MirValue::Int(a as i128),
                MirValue::Int(b as i128),
                "i64",
            )
            .ok();
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn fixed_integer_runtime_matches_all_proof_logical_fixture_cases() {
    use reml_analysis_model::fixed_integer_semantics::{parse_operator, FixedIntegerSemanticsFixture};
    let fixture = FixedIntegerSemanticsFixture::from_json(include_bytes!(
        "../../../tests/examples/schema/fixed-integer-semantics-v1.json"
    ))
    .expect("logical fixture");
    for case in fixture.cases {
        let actual = if case.operation == "cast" {
            evaluate_fixed_integer_cast_runtime(
                &case.left,
                case.target.expect("validated cast target"),
            )
        } else {
            evaluate_fixed_integer_binary_runtime(
                parse_operator(&case.operation).expect("validated operation"),
                &case.left,
                case.right.as_ref().expect("validated right operand"),
            )
        };
        assert_eq!(actual, case.expected, "differential case: {}", case.id);
    }
}

#[test]
fn fixed_integer_runtime_matches_the_logical_core_at_all_widths_for_verified_operations() {
    use reml_analysis_model::fixed_integer_semantics::{
        evaluate_binary, FixedIntegerOperator, FixedIntegerType, FixedIntegerValue,
    };
    for bits in [8, 16, 32, 64] {
        for signed in [true, false] {
            let ty = FixedIntegerType { signed, bits };
            let value = |decimal: &str| FixedIntegerValue {
                ty,
                decimal: decimal.into(),
            };
            for (operator, left, right) in [
                (FixedIntegerOperator::Add, "1", "2"),
                (FixedIntegerOperator::Subtract, "3", "2"),
                (FixedIntegerOperator::Multiply, "2", "3"),
                (FixedIntegerOperator::Divide, "7", "3"),
                (FixedIntegerOperator::Remainder, "7", "3"),
            ] {
                let left = value(left);
                let right = value(right);
                assert_eq!(
                    evaluate_fixed_integer_binary_runtime(operator, &left, &right),
                    evaluate_binary(operator, &left, &right),
                    "{} {operator:?}",
                    ty.label()
                );
            }
        }
    }
}

#[test]
fn deterministic_host_operations_are_reproducible_and_omit_payloads_from_traces() {
    let path = "std.system.env.get";
    let api_id = StdApiId::from_canonical_path(path).0;
    let program = program(serde_json::json!({"body":2,"exprs":[
        {"id":0,"ty":"(String)->Result<Option<String>,EnvError>","std_api_id":api_id,"kind":{"kind":"identifier","ident":{"name":path}}},
        {"id":1,"ty":"String","kind":{"kind":"literal","value":{"kind":"string","value":"SECRET_TOKEN","string_kind":"normal"}}},
        {"id":2,"ty":"Result<Option<String>,EnvError>","std_api_id":api_id,"kind":{"kind":"call","callee":0,"args":[1]}}
    ]}));
    let options = || {
        let mut options = InterpreterOptions {
            profile: ExecutionProfileId::Deterministic,
            ..InterpreterOptions::default()
        };
        options.capabilities.insert("environment".into());
        options.debug.trace = true;
        options.host = HostMode::Deterministic {
            unix_time_ns: 10,
            monotonic_ns: 20,
            random_state: 7,
            files: BTreeMap::new(),
            environment: BTreeMap::from([("SECRET_TOKEN".into(), "redacted-value".into())]),
            io_fixture: None,
        };
        options
    };
    let first = program.run("main", vec![], options());
    let second = program.run("main", vec![], options());
    assert_eq!(first.value, second.value);
    assert_eq!(first.trace, second.trace);
    assert_eq!(first.value.as_deref(), Some("Ok(Some(redacted-value))"));
    assert!(!serde_json::to_string(&first.trace)
        .unwrap()
        .contains("redacted-value"));
}

#[test]
fn deterministic_host_supplies_a_seed_specific_virtual_temp_root() {
    let HostMode::Deterministic { environment, .. } =
        HostMode::deterministic_with_environment(7, BTreeMap::new())
    else {
        panic!("deterministic host expected");
    };
    assert_eq!(
        environment.get("TMPDIR").map(String::as_str),
        Some("/virtual/reml-test/0000000000000007")
    );
    assert_eq!(
        environment.get("TMPDIR"),
        environment.get("REML_TEST_TEMP_ROOT")
    );
}

#[test]
fn mir_text_decode_handles_bom_utf8_replacement_and_byte_limits() {
    let options = MirTextDecodeOptions {
        buffer_size: 16 * 1024,
        bom_handling: 0,
        invalid_sequence: 0,
        max_output_bytes: None,
    };
    assert_eq!(
        crate::eval::decode_mir_text(b"\xef\xbb\xbfReml".to_vec(), 16, options).unwrap(),
        "Reml"
    );
    let invalid = crate::eval::decode_mir_text(vec![b'a', 0xff, b'b'], 16, options).unwrap_err();
    assert_eq!(invalid.kind, "InvalidInput");

    let replaced = crate::eval::decode_mir_text(
        vec![b'a', 0xff, b'b'],
        16,
        MirTextDecodeOptions {
            invalid_sequence: 1,
            ..options
        },
    )
    .unwrap();
    assert_eq!(replaced, "a�b");

    let limited = crate::eval::decode_mir_text(b"ab".to_vec(), 1, options).unwrap_err();
    assert_eq!(limited.kind, "LimitExceeded");

    let output_limited = crate::eval::decode_mir_text(
        b"\xef\xbb\xbfA\xe3\x81".to_vec(),
        6,
        MirTextDecodeOptions {
            invalid_sequence: 1,
            max_output_bytes: Some(3),
            ..options
        },
    )
    .unwrap_err();
    assert_eq!(output_limited.kind, "LimitExceeded");
    assert_eq!(
        output_limited.message,
        "read_text decoded output exceeds max_output_bytes"
    );
}

#[test]
fn time_results_distinguish_opaque_timestamp_and_instant() {
    assert_eq!(
        Machine::clock_result(20, true),
        MirValue::Constructor {
            name: "Ok".into(),
            args: vec![MirValue::Constructor {
                name: "@Instant".into(),
                args: vec![MirValue::Int(0), MirValue::Int(20)],
            }],
        }
    );
    assert_eq!(
        Machine::clock_result(-1, false),
        MirValue::Constructor {
            name: "Ok".into(),
            args: vec![MirValue::Constructor {
                name: "@Timestamp.Wall".into(),
                args: vec![MirValue::Int(-1), MirValue::Int(999_999_999)],
            }],
        }
    );
}

#[test]
fn forged_std_api_ids_are_rejected_even_for_known_names() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"i64","body":1,"exprs":[
            {"id":0,"ty":"()->i64","std_api_id":1,"kind":{"kind":"identifier","ident":{"name":"std.time.now"}}},
            {"id":1,"ty":"i64","std_api_id":1,"kind":{"kind":"call","callee":0,"args":[]}}
        ]}]
    }))
    .unwrap();
    assert_eq!(
        ExecutableMirProgram::load_json(&bytes)
            .unwrap_err()
            .code
            .as_ref(),
        "execution.mir.operation_unresolved"
    );
}

#[test]
fn raw_pointer_types_are_rejected_until_the_memory_model_is_supported() {
    let bytes = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"Ptr<u8>","body":0,"exprs":[
            {"id":0,"ty":"Ptr<u8>","kind":{"kind":"literal","value":{"kind":"unit"}}}
        ]}]
    }))
    .unwrap();
    assert_eq!(
        ExecutableMirProgram::load_json(&bytes)
            .unwrap_err()
            .code
            .as_ref(),
        "execution.mir.pointer_unsupported"
    );
}

#[test]
fn mutable_capture_and_recursive_closure_preserve_slot_identity() {
    let mutable = program(serde_json::json!({"body":11,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":1,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"x"}}},
        {"id":2,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":3,"ty":"i64","kind":{"kind":"binary","operator":"+","left":1,"right":2}},
        {"id":4,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"x"}}},
        {"id":5,"ty":"i64","kind":{"kind":"block","statements":[{"kind":{"kind":"assign","target":4,"value":3}}],"tail":1}},
        {"id":6,"ty":"()->i64","kind":{"kind":"lambda","params":[],"body":5,"captures":[{"name":"x","span":{"start":0,"end":0},"ty":"i64","mutable":true}]}},
        {"id":7,"ty":"()->i64","kind":{"kind":"identifier","ident":{"name":"inc"}}},
        {"id":8,"ty":"i64","kind":{"kind":"call","callee":7,"args":[]}},
        {"id":9,"ty":"i64","kind":{"kind":"call","callee":7,"args":[]}},
        {"id":10,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"x"}}},
        {"id":11,"ty":"i64","kind":{"kind":"block","statements":[
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"x"}},"value":0,"mutable":true}},
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"inc"}},"value":6,"mutable":false}},
            {"kind":{"kind":"expr","expr":8}},
            {"kind":{"kind":"expr","expr":9}}
        ],"tail":10}}
    ]}));
    assert_eq!(
        mutable
            .run("main", vec![], InterpreterOptions::default())
            .value
            .as_deref(),
        Some("3")
    );

    let recursive = program(serde_json::json!({"body":17,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"n"}}},
        {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
        {"id":2,"ty":"Bool","kind":{"kind":"binary","operator":"==","left":0,"right":1}},
        {"id":3,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
        {"id":4,"ty":"(i64)->i64","kind":{"kind":"identifier","ident":{"name":"self_fn"}}},
        {"id":5,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"n"}}},
        {"id":6,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":7,"ty":"i64","kind":{"kind":"binary","operator":"-","left":5,"right":6}},
        {"id":8,"ty":"i64","kind":{"kind":"call","callee":4,"args":[7]}},
        {"id":9,"ty":"i64","kind":{"kind":"binary","operator":"+","left":8,"right":6}},
        {"id":10,"ty":"i64","kind":{"kind":"if_else","condition":2,"then_branch":3,"else_branch":9}},
        {"id":11,"ty":"(i64)->i64","kind":{"kind":"lambda","params":[{"name":"n","span":{"start":0,"end":0},"ty":"i64"}],"body":10,"captures":[]}},
        {"id":12,"ty":"(i64)->i64","kind":{"kind":"rec","target":11,"ident":{"name":"self_fn"}}},
        {"id":13,"ty":"(i64)->i64","kind":{"kind":"identifier","ident":{"name":"count"}}},
        {"id":14,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":5,"raw":"5","base":"base10"}}},
        {"id":15,"ty":"i64","kind":{"kind":"call","callee":13,"args":[14]}},
        {"id":16,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
        {"id":17,"ty":"i64","kind":{"kind":"block","statements":[{"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"count"}},"value":12,"mutable":false}}],"tail":15}}
    ]}));
    assert_eq!(
        recursive
            .run("main", vec![], InterpreterOptions::default())
            .value
            .as_deref(),
        Some("5")
    );
}

#[test]
fn propagate_short_circuits_from_nested_let_to_the_function_boundary() {
    let program = program(serde_json::json!({"body":6,"exprs":[
        {"id":0,"ty":"(i64)->Result<i64,i64>","kind":{"kind":"identifier","ident":{"name":"Err"}}},
        {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":7,"raw":"7","base":"base10"}}},
        {"id":2,"ty":"Result<i64,i64>","kind":{"kind":"call","callee":0,"args":[1]}},
        {"id":3,"ty":"i64","kind":{"kind":"propagate","expr":2}},
        {"id":4,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":42,"raw":"42","base":"base10"}}},
        {"id":5,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"value"}}},
        {"id":6,"ty":"i64","kind":{"kind":"block","statements":[{"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"value"}},"value":3,"mutable":false}}],"tail":4}}
    ]}));
    let outcome = program.run("main", vec![], InterpreterOptions::default());
    assert_eq!(outcome.value.as_deref(), Some("Err(7)"));
}

#[test]
fn preflight_rejects_cyclic_graphs_and_unreachable_native_calls() {
    let cyclic = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"i64","body":0,"exprs":[
            {"id":0,"ty":"i64","kind":{"kind":"block","tail":0}}
        ]}]
    }))
    .unwrap();
    assert_eq!(
        ExecutableMirProgram::load_json(&cyclic)
            .unwrap_err()
            .code
            .as_ref(),
        "execution.mir.control_invalid"
    );

    let native = serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"i64","body":3,"exprs":[
            {"id":0,"ty":"Bool","kind":{"kind":"literal","value":{"kind":"bool","value":false}}},
            {"id":1,"ty":"i64","kind":{"kind":"llvm_ir","result_type":"i64","template":"ret i64 1","inputs":[]}},
            {"id":2,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
            {"id":3,"ty":"i64","kind":{"kind":"if_else","condition":0,"then_branch":1,"else_branch":2}}
        ]}]
    })).unwrap();
    assert_eq!(
        ExecutableMirProgram::load_json(&native)
            .unwrap_err()
            .code
            .as_ref(),
        "execution.mir.native_unsupported"
    );
}

#[test]
fn numeric_parse_error_adapter_preserves_machine_metadata() {
    let MirValue::Record(span) = mir_parser_span(None, 2, 8) else {
        panic!("span must be a record");
    };
    let value = mir_parse_error_value(
        "parser.number.overflow",
        "numeric overflow: 999".into(),
        span,
        vec!["min: 0".into(), "max: 255".into()],
        BTreeMap::from([(
            "numeric".into(),
            MirValue::Record(BTreeMap::from([
                ("radix".into(), MirValue::Int(10)),
                ("target".into(), MirValue::String("u8".into())),
            ])),
        )]),
    );
    let MirValue::Record(error) = value else {
        panic!("parse error must be a record");
    };
    let diagnostic = mir_parse_error_to_plan_diagnostic(&error).expect("valid ParseError");
    assert_eq!(diagnostic.code, "parser.number.overflow");
    assert_eq!(diagnostic.message.as_deref(), Some("numeric overflow: 999"));
    assert_eq!(
        diagnostic.primary_span,
        Some(PlanByteSpan { start: 2, end: 8 })
    );
    assert_eq!(diagnostic.notes, ["min: 0", "max: 255"]);
    assert_eq!(
        diagnostic.extensions["numeric"]["radix"],
        serde_json::json!(10)
    );
    assert_eq!(
        diagnostic.extensions["numeric"]["target"],
        serde_json::json!("u8")
    );
}

#[test]
fn leaving_block_restores_shadowed_binding_after_defer_and_keeps_outer_assignment() {
    let program = program(serde_json::json!({"body":8,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
        {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":40,"raw":"40","base":"base10"}}},
        {"id":2,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}}},
        {"id":3,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"local"}}},
        {"id":4,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"total"}}},
        {"id":5,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"assign","target":4,"value":3}}
        ]}},
        {"id":6,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":1},"kind":{"kind":"var","name":"local"}},"value":2}},
            {"kind":{"kind":"defer","expr":5}}
        ]}},
        {"id":7,"ty":"i64","kind":{"kind":"binary","operator":"+","left":3,"right":4}},
        {"id":8,"ty":"i64","kind":{"kind":"block","statements":[
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":1},"kind":{"kind":"var","name":"total"}},"value":0,"mutable":true}},
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":1},"kind":{"kind":"var","name":"local"}},"value":1}},
            {"kind":{"kind":"expr","expr":6}}
        ],"tail":7}}
    ]}));
    let result = program.run("main", vec![], InterpreterOptions::default());
    assert!(result.diagnostic.is_none(), "{:?}", result.diagnostic);
    assert_eq!(result.value.as_deref(), Some("42"));
}

#[test]
fn budget_cancellation_runs_registered_defers_in_the_cleanup_lane() {
    let program = program(serde_json::json!({"body":5,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
        {"id":1,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"x"}}},
        {"id":2,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
        {"id":3,"ty":"i64","kind":{"kind":"binary","operator":"+","left":1,"right":2}},
        {"id":4,"ty":"()","kind":{"kind":"block","statements":[{"kind":{"kind":"assign","target":1,"value":3}}]}},
        {"id":5,"ty":"i64","kind":{"kind":"block","statements":[
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":1},"kind":{"kind":"var","name":"x"}},"value":0,"mutable":true}},
            {"kind":{"kind":"defer","expr":4}}
        ],"tail":1}}
    ]}));
    let mut options = InterpreterOptions::default();
    options.budget.max_steps = 2;
    options.debug.trace = true;
    let outcome = program.run("main", vec![], options);
    assert_eq!(
        outcome.diagnostic.unwrap().code.as_ref(),
        "execution.mir.budget_exhausted"
    );
    assert!(outcome
        .trace
        .iter()
        .any(|event| event.kind == TraceEventKind::Cleanup));
    assert!(outcome.resource_leaks.is_empty());
}

#[test]
fn cleanup_lane_stops_unbounded_cleanup_with_an_independent_budget() {
    let program = program(serde_json::json!({"body":3,"exprs":[
        {"id":0,"ty":"Bool","kind":{"kind":"literal","value":{"kind":"bool","value":true}}},
        {"id":1,"ty":"Unit","kind":{"kind":"literal","value":{"kind":"unit"}}},
        {"id":2,"ty":"Unit","kind":{"kind":"while","condition":0,"body":1}},
        {"id":3,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"defer","expr":2}}
        ],"tail":1}}
    ]}));
    let mut options = InterpreterOptions::default();
    options.budget.max_cleanup_steps = 4;
    let outcome = program.run("main", vec![], options);
    assert_eq!(
        outcome.diagnostic.unwrap().code.as_ref(),
        "test.execution.cleanup_timeout"
    );
    assert!(outcome.usage.cleanup_steps > 4);
    assert!(outcome.resource_leaks.is_empty());
}

#[test]
fn cleanup_budget_still_applies_after_returning_from_nested_defer() {
    let program = program(serde_json::json!({"body":5,"exprs":[
        {"id":0,"ty":"Bool","kind":{"kind":"literal","value":{"kind":"bool","value":true}}},
        {"id":1,"ty":"Unit","kind":{"kind":"literal","value":{"kind":"unit"}}},
        {"id":2,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"defer","expr":1}}
        ],"tail":1}},
        {"id":3,"ty":"Unit","kind":{"kind":"while","condition":0,"body":1}},
        {"id":4,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"expr","expr":2}}
        ],"tail":3}},
        {"id":5,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"defer","expr":4}}
        ],"tail":1}}
    ]}));
    let mut options = InterpreterOptions::default();
    options.budget.max_steps = 12;
    options.budget.max_cleanup_steps = 16;
    let outcome = program.run("main", vec![], options);
    assert_eq!(
        outcome.diagnostic.unwrap().code.as_ref(),
        "test.execution.cleanup_timeout"
    );
    assert!(outcome.usage.cleanup_steps > 16);
    assert!(outcome.usage.steps < 12);
}

#[test]
fn cleanup_budget_exhaustion_preserves_the_original_panic_and_skips_pending_cleanup() {
    let program = program(serde_json::json!({"body":5,"exprs":[
        {"id":0,"ty":"Bool","kind":{"kind":"literal","value":{"kind":"bool","value":true}}},
        {"id":1,"ty":"Unit","kind":{"kind":"literal","value":{"kind":"unit"}}},
        {"id":2,"ty":"Unit","kind":{"kind":"while","condition":0,"body":1}},
        {"id":3,"ty":"Str","kind":{"kind":"literal","value":{"kind":"string","value":"本体"}}},
        {"id":4,"ty":"Unit","kind":{"kind":"panic","argument":3}},
        {"id":5,"ty":"Unit","kind":{"kind":"block","statements":[
            {"kind":{"kind":"defer","expr":1}},
            {"kind":{"kind":"defer","expr":2}}
        ],"tail":4}}
    ]}));
    let mut options = InterpreterOptions::default();
    options.budget.max_cleanup_steps = 4;
    options.debug.trace = true;
    let outcome = program.run("main", vec![], options);
    let diagnostic = outcome.diagnostic.unwrap();
    assert_eq!(diagnostic.code.as_ref(), "execution.program.panic");
    assert_eq!(diagnostic.message.as_ref(), "本体");
    assert_eq!(
        diagnostic.details["cleanup_failures"][0]["code"],
        "test.execution.cleanup_timeout"
    );
    assert_eq!(
        outcome
            .trace
            .iter()
            .filter(|event| event.kind == TraceEventKind::Cleanup)
            .count(),
        1
    );
}

#[test]
fn confusable_script_policy_warns_for_latin_cyrillic_but_allows_japanese() {
    let mixed = confusable_scripts("pаy");
    assert!(mixed.contains("Latin"));
    assert!(mixed.contains("Cyrillic"));
    assert!(scripts_are_confusable(&mixed));

    let japanese = confusable_scripts("漢字かなカナ");
    assert!(!scripts_are_confusable(&japanese));
}

fn cli_flag_command() -> reml_contracts::cli_decoder::Command<()> {
    use reml_contracts::cli_decoder::{Command, Decoder};
    Command {
        name: "tool".into(),
        about: "tool help".into(),
        decoder: Arc::new(Decoder::Flag {
            name: "verbose".into(),
            help: "verbose output".into(),
        }),
    }
}

#[test]
fn p30_system_typed_cli_matching_recognizes_the_registered_flag() {
    use reml_contracts::cli_decoder::{match_command, Invocation};
    assert!(matches!(
        match_command(&cli_flag_command(), &["--verbose".into()]),
        Ok(Invocation::Flag(true))
    ));
}

fn left_chain(term: ParserValue) -> ParserValue {
    ParserValue::Chain {
        term: Box::new(term),
        operator: Box::new(ParserValue::Literal("+".into())),
        associativity: ChainAssociativity::Left,
    }
}

fn skip_left(left: ParserValue, right: ParserValue) -> ParserValue {
    ParserValue::SkipL(Box::new(left), Box::new(right))
}

#[test]
fn public_mir_operator_parsers_run_beside_identifiers_comments_and_nested_recursion() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let cell = Rc::new(RefCell::new(None));
    let group = skip_left(
        ParserValue::Literal("(".into()),
        ParserValue::SkipR(
            Box::new(ParserValue::Recursive(cell.clone())),
            Box::new(ParserValue::Literal(")".into())),
        ),
    );
    *cell.borrow_mut() = Some(Box::new(left_chain(ParserValue::Or(
        Box::new(ParserValue::Identifier),
        Box::new(group),
    ))));
    let block_comment = ParserValue::CommentBlock {
        open: "/*".into(),
        close: "*/".into(),
        nested: false,
    };
    let cases = [
        (left_chain(ParserValue::Identifier), "値_1"),
        (
            skip_left(
                ParserValue::CommentLine("//".into()),
                left_chain(ParserValue::Int10),
            ),
            "// note\n1",
        ),
        (skip_left(block_comment, left_chain(ParserValue::Int10)), "/* a */1"),
        (
            skip_left(
                ParserValue::Literal(">".into()),
                ParserValue::Recursive(cell.clone()),
            ),
            ">((x))",
        ),
    ];
    for (parser, source) in cases {
        let reply = machine
            .run_parser_reply_configured(&parser, source, &[], true)
            .unwrap_or_else(|error| panic!("{source:?}: {error:?}"));
        assert!(reply.is_success(), "{source:?}: {reply:?}");
        assert_eq!(reply.offset, source.len(), "{source:?}");
    }
}

#[test]
fn public_mir_identifier_and_comment_plans_match_the_reference() {
    let program = program(serde_json::json!({"body":0,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
    ]}));
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let line = ParserValue::CommentLine("//".into());
    let block = ParserValue::CommentBlock {
        open: "/*".into(),
        close: "*/".into(),
        nested: false,
    };
    let cases = [
        (ParserValue::Identifier, ["_a1 b", "値段+", "1a", ""]),
        (line, ["// x\ny", "// x", "//", "/ x"]),
        (block, ["/* a */b", "/**/", "/* /* */ */", "* a"]),
    ];
    for (parser, sources) in cases {
        for source in sources {
            let reference = machine.parse_parser_reply(&parser, source).unwrap();
            let plan = mir_parser_to_plan(&parser, &mut 0)
                .unwrap()
                .expect("lexical parser must lower to a canonical plan");
            let canonical = machine
                .execute_public_parser_plan(plan, source, &[])
                .unwrap();
            assert_eq!(canonical.value, reference.value, "value drift: {source:?}");
            assert_eq!(
                canonical.offset, reference.offset,
                "offset drift: {source:?}"
            );
        }
    }
}
