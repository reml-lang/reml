use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{
    Constraint, RuntimeCapability, StageContext, StageId, StageRequirement, TypecheckConfig,
    TypecheckDriver, TypecheckReport, TypecheckStatus,
};

use serde_json::Value;

fn parse_module(source: &str) -> Module {
    let result = ParserDriver::parse(source);
    assert!(
        result.diagnostics.is_empty(),
        "parser diagnostics: {:?}",
        result
            .diagnostics
            .iter()
            .map(|diag| &diag.message)
            .collect::<Vec<_>>()
    );
    result.value.expect("AST")
}

fn typecheck_source(source: &str) -> TypecheckReport {
    typecheck_source_with_config(source, &TypecheckConfig::default())
}

fn typecheck_source_with_config(source: &str, config: &TypecheckConfig) -> TypecheckReport {
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), config)
}

#[test]
fn typecheck_report_emits_typed_function_summary() {
    let report = typecheck_source("fn sum(x_int, y_int) = if true then x_int else y_int");
    assert_eq!(report.status, TypecheckStatus::Success);
    assert!(report.is_success());
    assert!(report.can_publish_mir());
    let typed_module = &report.typed_module;
    assert_eq!(typed_module.functions.len(), 1);
    let function = &typed_module.functions[0];
    assert_eq!(function.name, "sum");
    assert_eq!(function.params.len(), 2);
    let param_types = function
        .params
        .iter()
        .map(|param| param.ty.as_str())
        .collect::<Vec<_>>();
    assert_eq!(param_types.len(), 2);
    assert_eq!(
        param_types[0], param_types[1],
        "第一引数と第二引数は同じ型変数を共有"
    );
    assert!(
        param_types[0].starts_with("'"),
        "型は未解決型変数であるべき"
    );
    assert!(
        !function.return_type.is_empty(),
        "戻り型ラベルが記録されている"
    );
    assert_eq!(typed_module.schemes.len(), 1);
    assert!(typed_module.dict_refs.is_empty());
}

#[test]
fn typecheck_report_constraints_store_binary_equal() {
    let report = typecheck_source("fn double(x_int) = x_int + x_int");
    assert!(
        report
            .constraints
            .iter()
            .any(|constraint| matches!(constraint, Constraint::Equal { .. })),
        "Addition では何らかの Equal 制約が生成されている"
    );
}

#[test]
fn execution_graph_carrier_survives_typed_ast_to_mir_lowering() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::beta()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![RuntimeCapability::new("audit", StageId::beta())])
        .build();
    let report = typecheck_source_with_config(
        "fn source() -> int !{audit} = 1\nfn make() -> ExecutionGraph<Unit, int> = std.concurrency.plan.flow(source)\nfn execute(options: PlanRunOptions) -> Result<int, ExecutionGraphError> = std.concurrency.plan.run(make(), (), options)",
        &config,
    );
    assert!(
        report.is_success(),
        "violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| &violation.message)
            .collect::<Vec<_>>()
    );
    let make = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "make")
        .expect("make function");
    let scheme = &report.typed_module.schemes[make.scheme_id.expect("make scheme")];
    assert_eq!(scheme.execution_graph_types.len(), 1);
    assert_eq!(scheme.execution_graph_types[0].input, "Unit");
    assert_eq!(scheme.execution_graph_types[0].output, "Int");
    assert_eq!(scheme.execution_graph_types[0].latent_effects, ["audit"]);
    assert!(
        scheme.effects.is_empty(),
        "構築 API は callback effect を発火しない"
    );
    assert_eq!(report.mir.execution_graph_schemes.len(), 1);
    assert_eq!(
        report.mir.execution_graph_schemes[0].execution_graph_types[0].path,
        "type.result"
    );
    assert_eq!(report.typed_module.execution_graphs.len(), 1);
    let graph = &report.typed_module.execution_graphs[0];
    assert_eq!(graph.nodes.len(), 1);
    assert!(graph.nodes[0].callable_id.ends_with("::source"));
    assert_eq!(graph.latent_effects, ["audit"]);
    assert_eq!(
        report.mir.execution_graphs.as_slice(),
        std::slice::from_ref(graph)
    );
    let execute = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "execute")
        .expect("execute function");
    let serde_json::Value::Object(body) =
        serde_json::to_value(&execute.body).expect("typed execute JSON")
    else {
        panic!("typed body object")
    };
    assert_eq!(
        body.get("kind")
            .and_then(|kind| kind.get("invoked_latent_effects"))
            .and_then(serde_json::Value::as_array)
            .and_then(|effects| effects.first())
            .and_then(serde_json::Value::as_str),
        Some("audit")
    );
}

#[test]
fn execution_graph_run_rejects_pure_contexts_and_missing_capabilities() {
    let source = "fn source() -> int !{audit} = 1\nfn make() -> ExecutionGraph<Unit, int> = std.concurrency.plan.flow(source)\n@pure\nfn execute(options: PlanRunOptions) -> Result<int, ExecutionGraphError> = std.concurrency.plan.run(make(), (), options)";
    let report = typecheck_source(source);
    assert!(
        report.violations.iter().any(|violation| {
            violation.code == "effects.purity.violated" && violation.message.contains("pure")
        }),
        "violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (violation.code, violation.message.as_str()))
            .collect::<Vec<_>>()
    );
    assert!(report.violations.iter().any(|violation| {
        matches!(
            violation.code,
            "effects.contract.stage_mismatch" | "effects.contract.residual_leak"
        ) && violation.span.is_some()
    }));
}

#[test]
fn execution_graph_run_requires_capabilities_even_at_a_sufficient_stage() {
    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::beta()),
            capability: StageRequirement::AtLeast(StageId::beta()),
            stage_trace: Vec::new(),
        })
        .build();
    let report = typecheck_source_with_config(
        "fn source() -> int !{audit} = 1\nfn make() -> ExecutionGraph<Unit, int> = std.concurrency.plan.flow(source)\nfn execute(options: PlanRunOptions) -> Result<int, ExecutionGraphError> = std.concurrency.plan.run(make(), (), options)",
        &config,
    );
    assert!(report.violations.iter().any(|violation| {
        violation.code == "effects.contract.residual_leak" && violation.span.is_some()
    }));
}

#[test]
fn execution_graph_api_chain_lowers_to_a_mir_dag_with_resolved_callables() {
    let report = typecheck_source(
        "fn source() -> int = 40\nfn sink(value: int) -> int = value + 2\nfn make() -> ExecutionGraph<Unit, int> = std.concurrency.plan.then_step(std.concurrency.plan.flow(source), sink)",
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let graph = report
        .mir
        .execution_graphs
        .first()
        .expect("static execution graph");
    assert_eq!(graph.input_type, "Unit");
    assert_eq!(graph.output_type, "Int");
    assert_eq!(graph.nodes.len(), 2);
    assert_eq!(graph.edges.len(), 1);
    assert!(graph.nodes[0].callable_id.ends_with("::source"));
    assert!(graph.nodes[1].callable_id.ends_with("::sink"));
    let validated = reml_contracts::execution_graph::validate_execution_graph(graph.clone())
        .expect("frontend graph must pass the shared validator");
    assert_eq!(
        validated.topological_order(),
        [graph.nodes[0].id.clone(), graph.nodes[1].id.clone()]
    );
}

#[test]
fn piped_execution_graph_retains_each_stage_once() {
    let report = typecheck_source(
        "fn source() -> int = 40\nfn step(value: int) -> int = value + 1\nfn make() -> ExecutionGraph<Unit, int> = std.concurrency.plan.flow(source) |> std.concurrency.plan.then_step(step) |> std.concurrency.plan.then_step(step)",
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert_eq!(report.mir.execution_graphs.len(), 1);
    let graph = &report.mir.execution_graphs[0];
    assert_eq!(graph.nodes.len(), 3);
    assert_eq!(graph.edges.len(), 2);
    assert!(graph.nodes[0].callable_id.ends_with("::source"));
    assert!(graph.nodes[1..]
        .iter()
        .all(|node| node.callable_id.ends_with("::step")));
    reml_contracts::execution_graph::validate_execution_graph(graph.clone()).unwrap();
}

#[test]
fn only_stable_std_api_ids_trigger_execution_graph_lowering() {
    let report = typecheck_source(
        "fn source() -> int = 1\nfn flow(callback: () -> int) -> int = callback()\nfn main() -> int = flow(source)",
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    assert!(report.typed_module.execution_graphs.is_empty());
    assert!(report.mir.execution_graphs.is_empty());
}

#[test]
fn execution_graph_builder_api_infers_result_and_typed_handles() {
    let report = typecheck_source(
        "fn source() -> int = 1\nfn add(builder: PlanBuilder<Unit>) -> Result<(PlanBuilder<Unit>, PlanNode, OutputPort<int>), ExecutionGraphDefinitionError> = std.concurrency.plan.builder.add_source(builder, source)",
    );
    assert!(
        report.is_success(),
        "violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (violation.code, violation.message.as_str()))
            .collect::<Vec<_>>()
    );
    let add = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "add")
        .expect("add function");
    assert_eq!(
        add.return_type,
        "Result<Tuple<PlanBuilder<Unit>, PlanNode, OutputPort<Int>>, ExecutionGraphDefinitionError>"
    );
}

#[test]
fn typechecks_the_three_node_execution_graph_builder_example() {
    let source = include_str!("fixtures/inference/p1-normal-api-prototype.reml");
    let report = typecheck_source(source);
    assert!(
        report.is_success(),
        "violations: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (violation.code, violation.message.as_str(), violation.span))
            .collect::<Vec<_>>()
    );
    assert_eq!(report.typed_module.execution_graphs.len(), 2);
    let builder_graph = report
        .typed_module
        .execution_graphs
        .iter()
        .find(|graph| graph.graph_id.contains("#builder:"))
        .expect("builder graph");
    assert_eq!(builder_graph.input_type, "Unit");
    assert_eq!(builder_graph.output_type, "Int");
    assert_eq!(builder_graph.nodes.len(), 3);
    assert_eq!(builder_graph.edges.len(), 3);
    assert_eq!(
        report.mir.execution_graphs,
        report.typed_module.execution_graphs
    );
}

fn assert_plan_violation(source: &str, expected: &str) -> reml_frontend::Span {
    let report = typecheck_source(source);
    let violation = report
        .violations
        .iter()
        .find(|violation| violation.code == expected)
        .unwrap_or_else(|| {
            panic!(
                "expected {expected}; violations: {:?}",
                report
                    .violations
                    .iter()
                    .map(|violation| (violation.code, violation.message.as_str()))
                    .collect::<Vec<_>>()
            )
        });
    violation.span.expect("plan violation source span")
}

#[test]
fn execution_graph_builder_rejects_zero_capacity_at_the_connection() {
    let source = "fn source() -> int = 1\nfn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, source_node, source_output) = try std.concurrency.plan.builder.add_source(builder, source)\n  let (builder, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  let builder = try std.concurrency.plan.builder.connect(builder, source_output, step_input, 0 as u32)\n  std.concurrency.plan.builder.finish(builder, step_output)\n}";
    let span = assert_plan_violation(source, "plan.capacity.invalid");
    let connect = source.find("std.concurrency.plan.builder.connect").unwrap() as u32;
    assert!(span.start <= connect && connect < span.end);
}

#[test]
fn execution_graph_builder_rejects_handles_from_other_graphs() {
    let source = "fn source() -> int = 1\nfn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (left, left_input) = std.concurrency.plan.builder.create()\n  let (left, source_node, source_output) = try std.concurrency.plan.builder.add_source(left, source)\n  let (right, right_input) = std.concurrency.plan.builder.create()\n  let (right, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(right, step)\n  let right = try std.concurrency.plan.builder.connect(right, source_output, step_input)\n  std.concurrency.plan.builder.finish(right, step_output)\n}";
    assert_plan_violation(source, "plan.handle.foreign_graph");
}

#[test]
fn execution_graph_builder_rejects_mixed_data_and_order_cycles() {
    let source = "fn source() -> int = 1\nfn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, source_node, source_output) = try std.concurrency.plan.builder.add_source(builder, source)\n  let (builder, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  let builder = try std.concurrency.plan.builder.connect(builder, source_output, step_input)\n  let builder = try std.concurrency.plan.builder.order_before(builder, step_node, source_node)\n  std.concurrency.plan.builder.finish(builder, step_output)\n}";
    assert_plan_violation(source, "plan.graph.cycle");
}

#[test]
fn execution_graph_builder_rejects_stale_builder_aliases() {
    let source = "fn source() -> int = 1\nfn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let stale = builder\n  let (builder, source_node, source_output) = try std.concurrency.plan.builder.add_source(builder, source)\n  let (stale, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(stale, step)\n  std.concurrency.plan.builder.finish(stale, step_output)\n}";
    assert_plan_violation(source, "plan.handle.stale");
}

#[test]
fn execution_graph_builder_rejects_fan_out_and_unconnected_inputs() {
    let fan_out = "fn source() -> int = 1\nfn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, source_node, source_output) = try std.concurrency.plan.builder.add_source(builder, source)\n  let (builder, first_node, first_input, first_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  let (builder, second_node, second_input, second_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  let builder = try std.concurrency.plan.builder.connect(builder, source_output, first_input)\n  let builder = try std.concurrency.plan.builder.connect(builder, source_output, second_input)\n  std.concurrency.plan.builder.finish(builder, second_output)\n}";
    assert_plan_violation(fan_out, "plan.topology.unsupported_fan_out");

    let unconnected = "fn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  std.concurrency.plan.builder.finish(builder, step_output)\n}";
    assert_plan_violation(unconnected, "plan.graph.unconnected_input");
}

#[test]
fn execution_graph_builder_typechecks_port_types_and_directions() {
    let mismatch = typecheck_source(
        "fn source() -> int = 1\nfn step(value: string) -> string = value\nfn bad() -> Result<ExecutionGraph<Unit, string>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, source_node, source_output) = try std.concurrency.plan.builder.add_source(builder, source)\n  let (builder, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  let builder = try std.concurrency.plan.builder.connect(builder, source_output, step_input)\n  std.concurrency.plan.builder.finish(builder, step_output)\n}",
    );
    assert!(mismatch
        .violations
        .iter()
        .any(|violation| violation.code == "type.mismatch" && violation.span.is_some()));

    let reversed = typecheck_source(
        "fn step(value: int) -> int = value\nfn bad() -> Result<ExecutionGraph<int, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, step_node, step_input, step_output) = try std.concurrency.plan.builder.add_step(builder, step)\n  let builder = try std.concurrency.plan.builder.connect(builder, step_input, step_output)\n  std.concurrency.plan.builder.finish(builder, step_output)\n}",
    );
    assert!(reversed
        .violations
        .iter()
        .any(|violation| violation.code == "type.mismatch" && violation.span.is_some()));
}

#[test]
fn execution_graph_builder_preserves_latent_effects_in_schemes_and_mir() {
    let report = typecheck_source(
        "fn source() -> int !{audit} = 1\nfn make() -> Result<ExecutionGraph<Unit, int>, ExecutionGraphDefinitionError> = {\n  let (builder, input) = std.concurrency.plan.builder.create()\n  let (builder, source_node, source_output) = try std.concurrency.plan.builder.add_source(builder, source)\n  std.concurrency.plan.builder.finish(builder, source_output)\n}",
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let make = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "make")
        .expect("make function");
    let scheme = &report.typed_module.schemes[make.scheme_id.expect("make scheme")];
    assert_eq!(scheme.execution_graph_types[0].latent_effects, ["audit"]);
    assert!(scheme.effects.is_empty(), "builder construction stays pure");
    let graph = report
        .mir
        .execution_graphs
        .iter()
        .find(|graph| graph.graph_id.contains("#builder:"))
        .expect("builder graph");
    assert_eq!(graph.latent_effects, ["audit"]);
    assert_eq!(graph.required_capabilities[0].id, "audit");
}

#[test]
fn execution_graph_closure_captures_survive_the_module_boundary() {
    let report = typecheck_source(
        "fn make(seed: int) -> ExecutionGraph<Unit, int> = std.concurrency.plan.flow(() => seed)",
    );
    assert!(report.is_success(), "violations: {:?}", report.violations);
    let make = &report.typed_module.functions[0];
    let scheme = &report.typed_module.schemes[make.scheme_id.expect("make scheme")];
    assert_eq!(scheme.execution_graph_types[0].capture, "non_serializable");
    assert_eq!(
        report.mir.execution_graphs[0].capture,
        reml_contracts::execution_graph::ExecutionGraphCapture::NonSerializable
    );
    assert!(report.mir.execution_graphs[0].nodes[0]
        .callable_id
        .starts_with("synthetic:"));
}

#[test]
fn lambda_captures_follow_first_use_in_every_analysis() {
    fn collect(value: &Value, captures: &mut Vec<Vec<String>>) {
        match value {
            Value::Object(object) => {
                if let Some(Value::Array(items)) = object.get("captures") {
                    captures.push(
                        items
                            .iter()
                            .map(|item| item["name"].as_str().expect("capture name").to_string())
                            .collect(),
                    );
                }
                object.values().for_each(|value| collect(value, captures));
            }
            Value::Array(values) => values.iter().for_each(|value| collect(value, captures)),
            _ => {}
        }
    }

    for (source, expected) in [
        (
            "fn apply(g: fn(int) -> int) -> int = g(1)\n\
             fn f(a: int, b: int, c: int, d: int, e: int) -> int = apply(x => x + d + b + e + a + c + d)",
            vec!["d", "b", "e", "a", "c"],
        ),
        (
            "trait P { fn p(self) -> int; }\n\
             trait Q { fn q(self) -> int; }\n\
             trait R { fn r(self) -> int; }\n\
             trait S { fn s(self) -> int; }\n\
             impl P for int { fn p(self) -> int = 1 }\n\
             impl Q for int { fn q(self) -> int = 2 }\n\
             impl R for int { fn r(self) -> int = 3 }\n\
             impl S for int { fn s(self) -> int = 4 }\n\
             fn apply(g: fn(int) -> int) -> int = g(1)\n\
             fn f<A: P + Q + R + S>(a: A) -> int = apply(x => x + a.s() + a.r() + a.q() + a.p())",
            vec!["a", "__dict__P", "__dict__Q", "__dict__R", "__dict__S"],
        ),
    ] {
        // Hash maps get new seeds in each analysis, so a dependency on their order shows up here.
        for _ in 0..16 {
            let report = typecheck_source(source);
            assert!(report.is_success(), "violations: {:?}", report.violations);
            for carrier in [
                serde_json::to_value(&report.typed_module).expect("typed module"),
                serde_json::to_value(&report.mir).expect("MIR"),
            ] {
                let mut captures = Vec::new();
                collect(&carrier, &mut captures);
                assert!(!captures.is_empty());
                assert!(captures.iter().all(|names| *names == expected), "{captures:?}");
            }
        }
    }
}

#[test]
fn execution_graph_reports_unresolved_dynamic_callable_effects_with_spans() {
    let report = typecheck_source(
        "fn left() -> int = 1\nfn right() -> int = 2\nfn bad() -> ExecutionGraph<Unit, int> = std.concurrency.plan.flow(if true { left } else { right })",
    );
    let violation = report
        .violations
        .iter()
        .find(|violation| violation.code == "plan.effect.unresolved")
        .expect("unresolved callable effect violation");
    assert!(violation.span.is_some());
    assert_eq!(violation.domain(), "effects");
}

#[test]
fn typecheck_report_serializes_typed_module_and_metrics() {
    let report = typecheck_source("fn pair(x_int, y_int) = if true then x_int else y_int");
    assert_eq!(report.metrics.typed_functions, 1);
    assert!(report.metrics.constraints_total >= 1);
    let serialized =
        serde_json::to_value(&report).expect("TypecheckReport は serde_json で直列化可能");
    assert!(
        serialized.get("status").and_then(Value::as_str) == Some("success"),
        "status が明示的な success として出力される"
    );
    assert!(
        matches!(serialized.get("typed_module"), Some(Value::Object(_))),
        "typed_module が JSON オブジェクトとして出力される"
    );
    assert!(
        serialized
            .get("constraints")
            .and_then(|value| value.as_array())
            .is_some_and(|arr| !arr.is_empty()),
        "constraints 配列が空でない"
    );
}

#[test]
fn typecheck_report_marks_recovered_output_as_partial_and_not_publishable() {
    let report = typecheck_source("fn main() = unresolved_value");

    assert!(!report.violations.is_empty());
    assert_eq!(report.status, TypecheckStatus::Partial);
    assert!(!report.is_success());
    assert!(!report.can_publish_mir());
    assert!(
        !report.typed_module.functions.is_empty(),
        "partial reportは回復済みtyped moduleを保持できる"
    );
}

#[test]
fn absent_ast_is_failed_and_default_report_is_not_run() {
    let failed = TypecheckDriver::infer_module(None, &TypecheckConfig::default());
    assert_eq!(failed.status, TypecheckStatus::Failed);
    assert!(!failed.can_publish_mir());

    let not_run = TypecheckReport::default();
    assert_eq!(not_run.status, TypecheckStatus::NotRun);
    assert!(!not_run.can_publish_mir());
}

#[test]
fn status_violation_mismatch_fails_closed() {
    let mut report = typecheck_source("fn main() = unresolved_value");
    report.status = TypecheckStatus::Success;

    assert!(
        !report.can_publish_mir(),
        "statusだけをsuccessへ変更しても違反付きMIRを公開できない"
    );
}
