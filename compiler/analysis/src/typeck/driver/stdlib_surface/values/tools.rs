//! Registers `std.tools` and embedded DSL value bindings.

use super::*;

pub(in super::super::super) fn apply_std_tools_and_embedded(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let int_ty = Type::builtin(BuiltinType::Int);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let diagnostic_ty = Type::app("Diagnostic", Vec::new());
    let embedded_mode_ty = Type::app("EmbeddedMode", Vec::new());
    let context_bridge_ty = Type::app("ContextBridge", Vec::new());
    let lsp_server_ty = Type::app("LspServer", Vec::new());
    let lsp_position_ty = Type::app("LspPosition", Vec::new());
    let lsp_range_ty = Type::app("LspRange", Vec::new());
    let lsp_diagnostic_ty = Type::app("LspDiagnostic", Vec::new());
    let lsp_diagnostic_severity_ty = Type::app("LspDiagnosticSeverity", Vec::new());
    let derive_model_ty = Type::app("DeriveModel", Vec::new());
    let lsp_capabilities_ty = Type::app("LspCapabilities", Vec::new());
    let run_config_ty = Type::app("RunConfig", Vec::new());
    let list_of = |ty| Type::app("List", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let test_matcher_of = |ty| Type::app("TestMatcher", vec![ty]);
    let parser_expectation_of = |ty| Type::app("ParserExpectation", vec![ty]);
    let parser_case_of = |ty| Type::app("ParserCase", vec![ty]);
    let parser_error_expectation_ty = Type::app("ParserErrorExpectation", Vec::new());
    let parser_golden_case_ty = Type::app("ParserGoldenCase", Vec::new());
    let test_at_ty = Type::app("TestAt", Vec::new());

    registry.register_poly(
        "EmbeddedMode::ParallelSafe",
        Vec::new(),
        embedded_mode_ty.clone(),
    )?;
    registry.register_poly(
        "EmbeddedMode::SequentialOnly",
        Vec::new(),
        embedded_mode_ty.clone(),
    )?;
    registry.register_poly(
        "EmbeddedMode::Exclusive",
        Vec::new(),
        embedded_mode_ty.clone(),
    )?;
    let context_bridge_inherit_ty =
        Type::arrow(vec![list_of(str_ty.clone())], context_bridge_ty.clone());
    registry.register_poly(
        "std.tools.ContextBridge::inherit",
        Vec::new(),
        context_bridge_inherit_ty.clone(),
    )?;
    registry.register_poly_public_alias(
        "ContextBridge.inherit",
        "std.tools.ContextBridge.inherit",
        Vec::new(),
        context_bridge_inherit_ty,
    )?;

    registry.register_poly("std.tools.lsp.server", Vec::new(), lsp_server_ty.clone())?;
    registry.register_poly(
        "std.tools.lsp.position",
        Vec::new(),
        Type::arrow(
            vec![int_ty.clone(), int_ty.clone()],
            lsp_position_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.lsp.utf16_character",
        Vec::new(),
        Type::arrow(vec![str_ty.clone(), int_ty.clone()], int_ty.clone()),
    )?;
    registry.register_poly(
        "std.tools.lsp.range",
        Vec::new(),
        Type::arrow(
            vec![
                int_ty.clone(),
                int_ty.clone(),
                int_ty.clone(),
                int_ty.clone(),
            ],
            lsp_range_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.lsp.diagnostic",
        Vec::new(),
        Type::arrow(
            vec![
                lsp_range_ty.clone(),
                lsp_diagnostic_severity_ty.clone(),
                str_ty.clone(),
            ],
            lsp_diagnostic_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.lsp.diagnostic_related",
        Vec::new(),
        Type::arrow(
            vec![
                lsp_range_ty.clone(),
                lsp_diagnostic_severity_ty.clone(),
                str_ty.clone(),
                str_ty.clone(),
                lsp_range_ty,
                str_ty.clone(),
            ],
            lsp_diagnostic_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.lsp.encode_publish",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), list_of(lsp_diagnostic_ty.clone())],
            str_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.lsp.encode_publish_versioned",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), int_ty.clone(), list_of(lsp_diagnostic_ty)],
            str_ty.clone(),
        ),
    )?;
    for identity in [
        "std.tools.lsp.DiagnosticSeverity::Error",
        "std.tools.lsp.DiagnosticSeverity::Warning",
        "std.tools.lsp.DiagnosticSeverity::Information",
        "std.tools.lsp.DiagnosticSeverity::Hint",
    ] {
        registry.register_poly(identity, Vec::new(), lsp_diagnostic_severity_ty.clone())?;
    }

    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.syntax.collect",
        vec![a],
        Type::arrow(vec![parser_of(Type::var(a))], derive_model_ty.clone()),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.syntax.collect_with_source",
        vec![a],
        Type::arrow(
            vec![parser_of(Type::var(a)), str_ty.clone(), run_config_ty],
            derive_model_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.syntax.standard_capabilities",
        Vec::new(),
        Type::arrow(vec![derive_model_ty.clone()], lsp_capabilities_ty.clone()),
    )?;
    registry.register_poly(
        "std.tools.syntax.apply_standard_capabilities",
        Vec::new(),
        Type::arrow(
            vec![derive_model_ty, lsp_server_ty.clone()],
            lsp_server_ty.clone(),
        ),
    )?;

    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.fail",
        Vec::new(),
        Type::arrow(vec![str_ty.clone()], int_ty.clone()),
    )?;
    registry.register_poly(
        "std.tools.test.check",
        Vec::new(),
        Type::arrow(vec![bool_ty.clone(), str_ty.clone()], bool_ty.clone()),
    )?;
    registry.register_poly(
        "std.tools.test.assert_eq",
        vec![a],
        Type::arrow(
            vec![Type::var(a), Type::var(a)],
            result_of(unit.clone(), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.assert_eq_case",
        vec![a],
        Type::arrow(
            vec![str_ty.clone(), Type::var(a), Type::var(a)],
            result_of(unit.clone(), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.assert_round_trip_case",
        vec![a],
        Type::arrow(
            vec![str_ty.clone(), Type::var(a), Type::var(a)],
            result_of(unit.clone(), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.matcher.any",
        vec![a],
        Type::arrow(Vec::new(), test_matcher_of(Type::var(a))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.matcher.exact",
        vec![a],
        Type::arrow(vec![Type::var(a)], test_matcher_of(Type::var(a))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.matcher.pattern",
        vec![a],
        Type::arrow(vec![str_ty.clone()], test_matcher_of(Type::var(a))),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.matcher.list",
        vec![a],
        Type::arrow(
            vec![list_of(test_matcher_of(Type::var(a)))],
            test_matcher_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.matcher.record",
        vec![a],
        Type::arrow(
            vec![list_of(Type::app(
                "Tuple",
                vec![str_ty.clone(), test_matcher_of(Type::var(a))],
            ))],
            test_matcher_of(Type::var(a)),
        ),
    )?;
    registry.register_poly(
        "std.tools.test.at.offset",
        Vec::new(),
        Type::arrow(
            vec![int_ty.clone()],
            result_of(test_at_ty.clone(), diagnostic_ty.clone()),
        ),
    )?;
    registry.register_poly(
        "std.tools.test.error_expectation",
        Vec::new(),
        Type::arrow(
            vec![
                str_ty.clone(),
                option_of(test_at_ty),
                option_of(str_ty.clone()),
            ],
            parser_error_expectation_ty.clone(),
        ),
    )?;
    registry.register_poly(
        "std.tools.test.golden_case",
        Vec::new(),
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                str_ty.clone(),
                str_ty.clone(),
            ],
            parser_golden_case_ty.clone(),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.ast",
        vec![a],
        Type::arrow(
            vec![test_matcher_of(Type::var(a))],
            parser_expectation_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.ast_rest",
        vec![a],
        Type::arrow(
            vec![test_matcher_of(Type::var(a)), str_ty.clone()],
            parser_expectation_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.ast_span",
        vec![a],
        Type::arrow(
            vec![
                test_matcher_of(Type::var(a)),
                int_ty.clone(),
                int_ty.clone(),
            ],
            result_of(parser_expectation_of(Type::var(a)), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.recovered",
        vec![a],
        Type::arrow(
            vec![
                test_matcher_of(Type::var(a)),
                Type::builtin(BuiltinType::Bool),
            ],
            parser_expectation_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.metrics",
        vec![a],
        Type::arrow(
            vec![test_matcher_of(Type::var(a)), int_ty.clone()],
            result_of(parser_expectation_of(Type::var(a)), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.error",
        vec![a],
        Type::arrow(
            vec![parser_error_expectation_ty],
            parser_expectation_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.expectation.golden",
        vec![a],
        Type::arrow(
            vec![parser_golden_case_ty],
            parser_expectation_of(Type::var(a)),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.case",
        vec![a],
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                parser_expectation_of(Type::var(a)),
            ],
            parser_case_of(Type::var(a)),
        ),
    )?;
    registry.register_poly(
        "std.tools.test.assert_snapshot",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), str_ty.clone()],
            result_of(unit.clone(), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    let table_case_ty = Type::record([
        ("expected".into(), str_ty.clone()),
        ("input".into(), Type::var(a)),
    ]);
    let mut table_scheme = Scheme::simple(Type::arrow(
        vec![
            list_of(table_case_ty),
            Type::arrow(vec![Type::var(a)], str_ty.clone()),
        ],
        result_of(unit.clone(), diagnostic_ty.clone()),
    ));
    table_scheme.quantifiers.push(a);
    table_scheme
        .constraints
        .insert("Shareable".into(), Type::var(a));
    table_scheme.trait_obligations.push(TraitObligation {
        trait_identity: super::super::super::immutable::shareable_identity(),
        target_ty: Type::var(a),
        arguments: Vec::new(),
        associated_types: Default::default(),
        span: Span::default(),
    });
    registry.register("std.tools.test.table_test", table_scheme)?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.fuzz_bytes",
        vec![a],
        Type::arrow(
            vec![
                Type::var(a),
                Type::arrow(
                    vec![bytes_ty],
                    result_of(unit.clone(), diagnostic_ty.clone()),
                ),
            ],
            result_of(unit.clone(), diagnostic_ty.clone()),
        ),
    )?;
    let a = registry.next_type_var();
    registry.register_poly(
        "std.tools.test.test_parser",
        vec![a],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                list_of(parser_case_of(Type::var(a))),
            ],
            result_of(unit, diagnostic_ty),
        ),
    )?;

    let a = registry.next_type_var();
    registry.register_poly(
        "embedded_dsl",
        vec![a],
        Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                str_ty,
                parser_of(Type::var(a)),
                option_of(lsp_server_ty),
                embedded_mode_ty,
                context_bridge_ty,
            ],
            parser_of(Type::app("EmbeddedNode", vec![Type::var(a)])),
        ),
    )
}
