use super::super::*;

fn fixture() -> ExecutableMirProgram {
    ExecutableMirProgram::load_json(&serde_json::to_vec(&serde_json::json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0.0.0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions":[{"name":"main","return_type":"i64","body":0,"exprs":[
            {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}}
        ]}]
    })).unwrap()).unwrap()
}

#[test]
fn operation_control_records_once_before_success_or_rejection() {
    let program = fixture();
    let expr = &program.functions[0].wire.exprs[0];
    let mut machine = Machine::new(
        &program,
        InterpreterOptions {
            debug: DebugOptions {
                trace: true,
                ..DebugOptions::default()
            },
            ..InterpreterOptions::default()
        },
    );
    let result = machine
        .call_named_operation(
            0,
            expr,
            "std.net.url.parse",
            vec![MirValue::String("https://example.test/".into())],
        )
        .unwrap();
    assert!(result.display().starts_with("Ok("));
    assert!(machine.usage.allocation_bytes > 0);
    let allocated = machine.usage.allocation_bytes;
    for (name, expected) in [
        ("std.net.url.parse", "execution.mir.type_contract_missing"),
        ("std.io.read_text", "execution.capability.denied"),
        (
            "unregistered.operation",
            "execution.mir.operation_unresolved",
        ),
    ] {
        assert_eq!(
            machine
                .call_named_operation(0, expr, name, vec![])
                .unwrap_err()
                .code
                .as_ref(),
            expected
        );
    }
    assert_eq!(machine.usage.operation_count, 4);
    assert_eq!(machine.operation_events.len(), 4);
    assert_eq!(machine.trace.len(), 4);
    assert_eq!(machine.usage.allocation_bytes, allocated);
    for (index, event) in machine.operation_events.iter().enumerate() {
        assert_eq!(event.sequence, index as u64 + 1);
        assert_eq!(event.status, "invoked");
        assert_eq!(machine.trace[index].kind, TraceEventKind::HostOperation);
        assert_eq!(
            machine.trace[index].detail.as_deref(),
            Some(event.operation_path.as_str())
        );
    }
}

#[test]
fn allocation_rejection_still_records_the_operation() {
    let program = fixture();
    let expr = &program.functions[0].wire.exprs[0];
    let mut options = InterpreterOptions {
        debug: DebugOptions {
            trace: true,
            ..DebugOptions::default()
        },
        ..InterpreterOptions::default()
    };
    options.budget.max_allocation_bytes = 0;
    let mut machine = Machine::new(&program, options);
    let error = machine
        .call_named_operation(
            0,
            expr,
            "std.net.url.parse",
            vec![MirValue::String("https://example.test/".into())],
        )
        .unwrap_err();
    assert_eq!(error.code.as_ref(), "execution.mir.budget_exhausted");
    assert_eq!(machine.usage.operation_count, 1);
    assert_eq!(machine.operation_events.len(), 1);
    assert_eq!(machine.trace.len(), 1);
}

#[test]
fn lexeme_preserves_body_success_only_for_an_empty_uncommitted_trailing_failure() {
    let program = fixture();
    let expr = &program.functions[0].wire.exprs[0];
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    let literal = |machine: &mut Machine<'_>, text: &str| {
        machine
            .call_named_operation(
                0,
                expr,
                "std.parse.string",
                vec![MirValue::String(text.into())],
            )
            .unwrap()
    };
    let body = literal(&mut machine, "x");
    let space = literal(&mut machine, " ");
    let marker = literal(&mut machine, "!");
    let consuming_space = machine
        .call_named_operation(
            0,
            expr,
            "std.parse.then",
            vec![space.clone(), marker.clone()],
        )
        .unwrap();
    let committed_space = machine
        .call_named_operation(0, expr, "std.parse.cut", vec![marker])
        .unwrap();

    for (trailing, input, offset, success, committed) in [
        (space.clone(), "x?", 1, true, false),
        (space, "x ?", 2, true, false),
        (consuming_space, "x ?", 2, false, false),
        (committed_space, "x?", 1, false, true),
    ] {
        for (name, args) in [
            ("std.parse.lexeme", vec![trailing.clone(), body.clone()]),
            (
                "std.parse.lexeme_with",
                vec![body.clone(), trailing.clone()],
            ),
        ] {
            let MirValue::Parser(parser) =
                machine.call_named_operation(0, expr, name, args).unwrap()
            else {
                panic!("{name} must return a parser");
            };
            let reply = machine.parse_parser_reply(&parser, input).unwrap();
            assert_eq!(reply.is_success(), success, "{name}: {input:?}");
            assert_eq!(reply.offset, offset, "{name}: {input:?}");
            assert!(reply.consumed, "{name}: {input:?}");
            assert_eq!(reply.committed, committed, "{name}: {input:?}");
            if success {
                assert_eq!(reply.value, Some(MirValue::String("x".into())));
            }
        }
    }
}

#[test]
fn grapheme_display_width_preserves_zero_width_text() {
    let program = fixture();
    let expr = &program.functions[0].wire.exprs[0];
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    for (text, columns) in [
        ("", 0),
        ("\u{301}", 0),
        ("\u{200d}", 0),
        ("·", 1),
        ("界", 2),
    ] {
        assert_eq!(
            machine
                .call_named_operation(
                    0,
                    expr,
                    "std.text.unicode.grapheme.display_width",
                    vec![MirValue::String(text.into())],
                )
                .unwrap(),
            MirValue::Int(columns),
            "{text:?}"
        );
    }
}

#[test]
fn string_slices_use_the_index_unit_of_the_named_operation() {
    let program = fixture();
    let expr = &program.functions[0].wire.exprs[0];
    let mut machine = Machine::new(&program, InterpreterOptions::default());
    for (name, indices, expected) in [
        ("std.text.string.slice_by_scalar", &[1, 2][..], "🙂"),
        ("std.text.string.slice_by_scalar", &[2, 2][..], ""),
        ("std.text.string.slice_from_scalar", &[1][..], "🙂"),
    ] {
        let mut arguments = vec![MirValue::String("é🙂".into())];
        arguments.extend(indices.iter().copied().map(MirValue::Int));
        assert_eq!(
            machine
                .call_named_operation(0, expr, name, arguments)
                .unwrap(),
            MirValue::String(expected.into()),
            "{name} {indices:?}"
        );
    }
    let error = machine
        .call_named_operation(
            0,
            expr,
            "std.text.string.slice_by_scalar",
            vec![
                MirValue::String("é🙂".into()),
                MirValue::Int(1),
                MirValue::Int(3),
            ],
        )
        .unwrap_err();
    assert_eq!(error.code.as_ref(), "execution.mir.index_out_of_bounds");

    let suffix = machine
        .call_named_operation(
            0,
            expr,
            "std.text.slice_from_byte",
            vec![MirValue::String("é🙂".into()), MirValue::UInt(2)],
        )
        .unwrap();
    assert_eq!(suffix, adt("Ok", vec![MirValue::String("🙂".into())]));
    let invalid_range = MirValue::Record(BTreeMap::from([
        ("start_byte".into(), MirValue::UInt(1)),
        ("end_byte".into(), MirValue::UInt(2)),
    ]));
    let error = machine
        .call_named_operation(
            0,
            expr,
            "std.text.slice_by_byte",
            vec![MirValue::String("é🙂".into()), invalid_range],
        )
        .unwrap();
    assert_eq!(
        error,
        adt(
            "Err",
            vec![MirValue::Record(BTreeMap::from([
                (
                    "kind".into(),
                    adt("TextPositionErrorKind::InsideScalar", vec![])
                ),
                ("offset".into(), MirValue::UInt(1)),
            ]))]
        ),
    );
}

fn family_results(family: &str) -> JsonValue {
    let routes: Vec<JsonValue> = serde_json::from_str(include_str!(
        "../../../tests/fixtures/named_operation_routes.json"
    ))
    .unwrap();
    let program = fixture();
    let expr = &program.functions[0].wire.exprs[0];
    JsonValue::Array(routes.iter().filter(|route| route["family"] == family).map(|route| {
        let name = route["name"].as_str().unwrap();
        let mut machine = Machine::new(&program, InterpreterOptions { debug: DebugOptions { trace: true, ..DebugOptions::default() }, ..InterpreterOptions::default() });
        let result = match machine.call_named_operation(0, expr, name, vec![MirValue::Unit; 3]) {
            Ok(value) => serde_json::json!({"value":value.display()}),
            Err(error) => serde_json::json!({"code":error.code,"message":error.message}),
        };
        assert_ne!(result["code"], "execution.mir.operation_unresolved", "registered route: {name}");
        serde_json::json!({"name":name,"result":result,"operation_count":machine.usage.operation_count,"allocation_count":machine.usage.allocation_count,"allocation_bytes":machine.usage.allocation_bytes,"operations":machine.operation_events,"trace":machine.trace})
    }).collect())
}

// Compare invalid-argument results, counts, events, and traces with the original behavior for each family.
fn check_family(family: &str) {
    let baseline: JsonValue = serde_json::from_str(include_str!(
        "../../../tests/fixtures/named_operation_baseline.json"
    ))
    .unwrap();
    let expected = &baseline[family];
    assert!(!expected.as_array().unwrap().is_empty());
    assert_eq!(&family_results(family), expected);
}

macro_rules! family_contract {
    ($($family:ident),* $(,)?) => { $(
        #[test]
        fn $family() { check_family(stringify!($family)); }
    )* };
}

family_contract!(
    collections_iter,
    collections_list,
    collections_map,
    collections_set,
    concurrency_actor,
    concurrency_plan,
    concurrency_resource,
    concurrency_stream,
    concurrency_task,
    diagnostics,
    duration,
    host,
    io,
    json,
    lsp,
    math,
    parse_bytes,
    parse_composition,
    parse_config,
    parse_numeric,
    parse_primitives,
    parse_recovery,
    parse_run,
    parse_stream,
    parse_tokens,
    path,
    schema,
    system,
    test_execution,
    test_expectation,
    text,
    text_pretty,
    text_regex,
    text_unicode,
    url
);
