//! Regression tests for type inference.
use super::*;

#[test]
fn mir_publishes_generic_sum_payload_types_in_declaration_order() {
    let report = typecheck_source(
        "type alias OptionalItems<X> = Option<List<X>>\n\
         type Packet<T, E> = | Empty | Data(OptionalItems<T>, E, Packet<T, E>)\n\
         fn main() -> i64 { 42 }",
    );
    assert!(
        report.can_publish_mir(),
        "violations={:?}",
        report.violations
    );
    let packet = report
        .mir
        .sum_types
        .iter()
        .find(|sum| sum.name == "Packet")
        .unwrap();
    assert_eq!(packet.type_parameters, ["'t0", "'t1"]);
    assert_eq!(packet.variants[0].name, "Empty");
    assert!(packet.variants[0].parameters.is_empty());
    assert_eq!(packet.variants[1].name, "Data");
    assert_eq!(
        packet.variants[1].parameters,
        ["Option<List<'t0>>", "'t1", "Packet<'t0, 't1>"]
    );
}

#[test]
fn mir_expands_record_aliases_in_sum_payloads_like_expression_types() {
    let report = typecheck_source(
        "type Message = { text: string, code: string }\n\
         type Pair<A> = { left: A, right: A }\n\
         type Event<T> = | One(Message) | Many((Message, int)) | Both(Pair<T>)\n\
         fn main() -> int = match One(Message { code: \"a\", text: \"b\" }) with | One(_) -> 42 | _ -> 1",
    );
    assert!(
        report.can_publish_mir(),
        "violations={:?}",
        report.violations
    );
    let event = report
        .mir
        .sum_types
        .iter()
        .find(|sum| sum.name == "Event")
        .unwrap();
    let payloads: Vec<_> = event
        .variants
        .iter()
        .map(|variant| variant.parameters.as_slice())
        .collect();
    assert_eq!(
        payloads,
        [
            ["{code: Str, text: Str}"],
            ["Tuple<{code: Str, text: Str}, i64>"],
            ["{left: 't0, right: 't0}"],
        ]
    );
    let main = report
        .mir
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    assert!(main.exprs.iter().any(|expr| expr.ty == payloads[0][0]));
}

#[test]
fn option_result_r0_preserves_generic_occurrences_and_var_regions() {
    let env = prelude_env();
    let entries: &[(&str, &[usize])] = &[
        ("Option.is_some", &[1]),
        ("Option.is_none", &[1]),
        ("Option.match", &[2, 3]),
        ("Option.tap_some", &[3]),
        ("Option.and_then", &[2, 2]),
        ("Option.unwrap_or", &[3]),
        ("Option.expect", &[2]),
        ("Option.unwrap_or_else", &[3]),
        ("Option.map", &[2, 2]),
        ("Option.ok_or", &[2, 2]),
        ("Result.ok", &[2, 1]),
        ("Result.err", &[1, 2]),
        ("Result.map_err", &[2, 2, 2]),
        ("Result.or_else", &[3, 2, 2]),
        ("Result.unwrap_or", &[3, 1]),
        ("Result.expect", &[2, 1]),
        ("Result.to_option", &[2, 1]),
        ("Result.from_option", &[2, 2]),
        ("Result.is_ok", &[1, 1]),
        ("Result.is_err", &[1, 1]),
        ("Result.unwrap_or_else", &[3, 2]),
        ("Result.match", &[2, 2, 3]),
        ("Result.tap_ok", &[3, 2]),
        ("Result.tap_err", &[2, 3]),
        ("Result.map", &[2, 2, 2]),
        ("Result.and_then", &[2, 3, 2]),
    ];

    for (owner, expected) in entries {
        let binding = env
            .lookup(owner)
            .unwrap_or_else(|| panic!("missing: {owner}"));
        let actual = binding
            .scheme
            .quantifiers
            .iter()
            .map(|variable| type_variable_occurrences(&binding.scheme.ty, *variable))
            .collect::<Vec<_>>();
        assert_eq!(actual, *expected, "generic occurrence order: {owner}");
    }

    let quantifier_ids = |owner: &str| {
        env.lookup(owner)
            .unwrap_or_else(|| panic!("missing: {owner}"))
            .scheme
            .quantifiers
            .iter()
            .map(TypeVariable::id)
            .collect::<Vec<_>>()
    };
    let early_ids = entries[..18]
        .iter()
        .flat_map(|(owner, _)| quantifier_ids(owner))
        .collect::<Vec<_>>();
    let late_ids = entries[18..]
        .iter()
        .flat_map(|(owner, _)| quantifier_ids(owner))
        .collect::<Vec<_>>();

    assert_eq!(early_ids.len(), 32, "early 18 Scheme TypeVar count");
    assert_eq!(late_ids.len(), 19, "late 8 Scheme TypeVar count");
    assert!(
        early_ids.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "OptionからResult.from_optionまでのTypeVar順: {early_ids:?}"
    );
    assert!(
        late_ids.windows(2).all(|pair| pair[1] == pair[0] + 1),
        "Result.is_okからResult.and_thenまでのTypeVar順: {late_ids:?}"
    );
    assert!(
        early_ids.last() < late_ids.first(),
        "std.errorsを挟むearly/late registration order"
    );
    assert_eq!(early_ids.len() + late_ids.len(), 51, "R0 total TypeVars");
}

#[test]
fn inner_call_result_binding_is_observed_with_real_module_env() {
    let source = canonical_nested_match_collect_source();
    let module = ParserDriver::parse(&source).value.expect("AST");
    let function = module
        .functions
        .iter()
        .find(|f| f.name.name == "collect")
        .expect("collect");
    let ExprKind::Block { statements, .. } = &function.body.kind else {
        panic!("関数本体は block のはず");
    };
    let StmtKind::Expr { expr } = &statements[0].kind else {
        panic!("先頭文は式文のはず");
    };
    let ExprKind::Match {
        target: outer_target,
        arms: outer_arms,
    } = &expr.kind
    else {
        panic!("先頭式は outer match のはず");
    };
    let ExprKind::Match {
        target: inner_target,
        arms: inner_arms,
    } = &outer_arms[0].body.kind
    else {
        panic!("Some arm の本体は inner match のはず");
    };

    let mut env = TypeEnv::new();
    let mut var_gen = TypeVarGen::default();
    let mut solver = ConstraintSolver::default();
    let mut constraints = Vec::new();
    let mut stats = FunctionStats::default();
    let mut metrics = TypecheckMetrics::default();
    let mut violations = Vec::new();
    let mut dict_refs = DictRefDrafts::default();
    let mut loop_context = LoopContextStack::default();
    let trait_names = collect_trait_names(&module);
    let trait_impl_index =
        collect_trait_impl_index(&module, &[], None, &env, &mut violations, None, None);
    let trait_method_impls =
        collect_trait_method_impls(&module, &[], None, &env, &mut violations, None, None, None);
    let context =
        FunctionContext::module(&trait_names, &trait_method_impls, &trait_impl_index, None);

    stdlib_surface::types::apply_prelude_types(&mut env);
    register_prelude_value_bindings(&mut env, &mut var_gen);
    register_type_decls(&module.decls, &mut env);
    register_module_functions(
        &module.functions,
        &mut env,
        &mut var_gen,
        &mut violations,
        None,
    );
    register_function_decls(&module.decls, &mut env, &mut var_gen, &mut violations);
    register_impl_method_decls(
        &module.decls,
        &mut env,
        &mut var_gen,
        &mut violations,
        &mut HashMap::new(),
    );

    for param in &function.params {
        let ty = param
            .type_annotation
            .as_ref()
            .and_then(|annot| type_from_annotation(annot, None, &env, &mut violations))
            .expect("collect params should have annotations");
        let scheme = Scheme::simple(ty);
        bind_pattern_to_env(&param.pattern, &scheme, &mut env, &mut var_gen, false);
    }

    let mut outer_target_state = InferState {
        env: &mut env,
        var_gen: &mut var_gen,
        solver: &mut solver,
        constraints: &mut constraints,
        stats: &mut stats,
        metrics: &mut metrics,
        violations: &mut violations,
        dict_refs: &mut dict_refs,
        context,
        loop_context: &mut loop_context,
    };
    let outer_target_result = infer_expr_with_state(outer_target, &mut outer_target_state);
    let outer_target_ty = solver.substitution().apply(&outer_target_result.ty);
    let mut arm_env = env.enter_scope();
    bind_pattern_to_env_with_type(
        &outer_arms[0].pattern,
        &outer_target_ty,
        &mut arm_env,
        &mut var_gen,
        &mut violations,
    );

    let mut inner_target_state = InferState {
        env: &mut arm_env,
        var_gen: &mut var_gen,
        solver: &mut solver,
        constraints: &mut constraints,
        stats: &mut stats,
        metrics: &mut metrics,
        violations: &mut violations,
        dict_refs: &mut dict_refs,
        context,
        loop_context: &mut loop_context,
    };
    let inner_target_result = infer_expr_with_state(inner_target, &mut inner_target_state);
    let call_ty_before_match = solver.substitution().apply(&inner_target_result.ty);
    for arm in inner_arms {
        constrain_unresolved_target_from_pattern(
            &arm.pattern,
            &inner_target_result.ty,
            &arm_env,
            &mut var_gen,
            &mut solver,
            &mut violations,
        );
    }
    let match_target_ty_after_pattern = solver.substitution().apply(&inner_target_result.ty);

    let is_option_diagnostic = |ty: &Type| {
        matches!(
            ty,
            Type::App { constructor, arguments }
                if constructor.as_ref() == "Option"
                    && arguments.len() == 1
                    && matches!(
                        &arguments[0],
                        Type::App { constructor, arguments }
                            if constructor.as_ref() == "Diagnostic" && arguments.is_empty()
                    )
        )
    };

    assert!(
        !matches!(call_ty_before_match, Type::Var(_)),
        "実環境相当の module_env では inner call の返り値は未拘束であってはならない: {:?}",
        call_ty_before_match
    );
    assert!(
        is_option_diagnostic(&call_ty_before_match),
        "実環境相当の module_env では inner call 返り値は Call 直後に Option<Diagnostic> へ拘束されfield名のあるaliasを保持するはず: before={:?}, after={:?}, violations={:?}",
        call_ty_before_match,
        match_target_ty_after_pattern,
        violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
    assert!(
        is_option_diagnostic(&match_target_ty_after_pattern),
        "inner match target 受け取り直後も Option<Diagnostic> を維持するはず: before={:?}, after={:?}, violations={:?}",
        call_ty_before_match,
        match_target_ty_after_pattern,
        violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn nested_match_under_map_get_outer_arm_keeps_inner_arms_in_real_module_env() {
    let source = canonical_nested_match_collect_source();
    let module = ParserDriver::parse(&source).value.expect("AST");
    let function = module
        .functions
        .iter()
        .find(|f| f.name.name == "collect")
        .expect("collect");
    let ExprKind::Block { statements, .. } = &function.body.kind else {
        panic!("関数本体は block のはず");
    };
    let StmtKind::Expr { expr } = &statements[0].kind else {
        panic!("先頭文は式文のはず");
    };
    let ExprKind::Match {
        target: outer_target,
        arms: outer_arms,
    } = &expr.kind
    else {
        panic!("先頭式は outer match のはず");
    };
    let ExprKind::Match {
        target: inner_target,
        arms: inner_arms,
    } = &outer_arms[0].body.kind
    else {
        panic!("Some arm の本体は inner match のはず");
    };
    let inner_arm_count = inner_arms.len();

    let mut env = TypeEnv::new();
    let mut var_gen = TypeVarGen::default();
    let mut solver = ConstraintSolver::default();
    let mut constraints = Vec::new();
    let mut stats = FunctionStats::default();
    let mut metrics = TypecheckMetrics::default();
    let mut violations = Vec::new();
    let mut dict_refs = DictRefDrafts::default();
    let mut loop_context = LoopContextStack::default();

    stdlib_surface::types::apply_prelude_types(&mut env);
    register_prelude_value_bindings(&mut env, &mut var_gen);
    register_type_decls(&module.decls, &mut env);
    register_module_functions(
        &module.functions,
        &mut env,
        &mut var_gen,
        &mut violations,
        None,
    );
    register_function_decls(&module.decls, &mut env, &mut var_gen, &mut violations);
    register_impl_method_decls(
        &module.decls,
        &mut env,
        &mut var_gen,
        &mut violations,
        &mut HashMap::new(),
    );

    let trait_names = collect_trait_names(&module);
    let trait_impl_index =
        collect_trait_impl_index(&module, &[], None, &env, &mut violations, None, None);
    let trait_method_impls =
        collect_trait_method_impls(&module, &[], None, &env, &mut violations, None, None, None);
    let context =
        FunctionContext::module(&trait_names, &trait_method_impls, &trait_impl_index, None);

    for param in &function.params {
        let ty = param
            .type_annotation
            .as_ref()
            .and_then(|annot| type_from_annotation(annot, None, &env, &mut violations))
            .expect("collect params should have annotations");
        let scheme = Scheme::simple(ty);
        bind_pattern_to_env(&param.pattern, &scheme, &mut env, &mut var_gen, false);
    }

    let mut outer_target_state = InferState {
        env: &mut env,
        var_gen: &mut var_gen,
        solver: &mut solver,
        constraints: &mut constraints,
        stats: &mut stats,
        metrics: &mut metrics,
        violations: &mut violations,
        dict_refs: &mut dict_refs,
        context,
        loop_context: &mut loop_context,
    };
    let outer_target_result = infer_expr_with_state(outer_target, &mut outer_target_state);
    let outer_target_ty = solver.substitution().apply(&outer_target_result.ty);
    let mut arm_env = env.enter_scope();
    bind_pattern_to_env_with_type(
        &outer_arms[0].pattern,
        &outer_target_ty,
        &mut arm_env,
        &mut var_gen,
        &mut violations,
    );

    let mut inner_target_state = InferState {
        env: &mut arm_env,
        var_gen: &mut var_gen,
        solver: &mut solver,
        constraints: &mut constraints,
        stats: &mut stats,
        metrics: &mut metrics,
        violations: &mut violations,
        dict_refs: &mut dict_refs,
        context,
        loop_context: &mut loop_context,
    };
    let inner_target_result = infer_expr_with_state(inner_target, &mut inner_target_state);
    for arm in inner_arms {
        constrain_unresolved_target_from_pattern(
            &arm.pattern,
            &inner_target_result.ty,
            &arm_env,
            &mut var_gen,
            &mut solver,
            &mut violations,
        );
    }
    let arm_target_ty = solver.substitution().apply(&inner_target_result.ty);
    let mut arm_body_types = Vec::new();
    let mut arm_type: Option<Type> = None;
    let mut arm_type_had_violations = false;
    for arm in inner_arms {
        let mut inner_arm_env = arm_env.enter_scope();
        bind_pattern_to_env_with_type(
            &arm.pattern,
            &arm_target_ty,
            &mut inner_arm_env,
            &mut var_gen,
            &mut violations,
        );
        let violation_count_before_body = violations.len();
        let mut body_state = InferState {
            env: &mut inner_arm_env,
            var_gen: &mut var_gen,
            solver: &mut solver,
            constraints: &mut constraints,
            stats: &mut stats,
            metrics: &mut metrics,
            violations: &mut violations,
            dict_refs: &mut dict_refs,
            context,
            loop_context: &mut loop_context,
        };
        let body_result = infer_expr_with_state(&arm.body, &mut body_state);
        let body_had_violations = violations.len() > violation_count_before_body;
        let resolved_body = solver.substitution().apply(&body_result.ty);
        arm_body_types.push(resolved_body.clone());
        if let Some(existing) = arm_type.as_ref() {
            unify_with_span(
                &arm_env,
                &mut solver,
                existing.clone(),
                body_result.ty.clone(),
                arm.body.span,
                &mut violations,
            );
            arm_type_had_violations |= body_had_violations;
        } else {
            arm_type = Some(body_result.ty.clone());
            arm_type_had_violations = body_had_violations;
        }
    }
    let resolved_match_ty = arm_type
        .as_ref()
        .map(|ty| solver.substitution().apply(ty))
        .unwrap_or_else(|| Type::builtin(BuiltinType::Unknown));
    assert_eq!(
        inner_arm_count, 2,
        "real module env でも inner match arm は保持されること"
    );
    assert_eq!(
        arm_body_types.len(),
        2,
        "inner arm body merge まで到達すること"
    );
    assert!(
        !matches!(resolved_match_ty, Type::Builtin(BuiltinType::Unknown)),
        "parser/AST に inner arms が残っている限り、arm merge 後の result を Unknown 起点で説明してはいけない: target={:?}, match={:?}, had_violations={}, violations={:?}",
        arm_target_ty,
        resolved_match_ty,
        arm_type_had_violations,
        violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
