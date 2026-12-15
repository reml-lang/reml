//! Builds matcher and expectation values, borrowing only the diagnostic location and allocator.
use super::super::*;
use super::ValueOperationContext;

pub(in crate::eval) fn call(
    context: &mut ValueOperationContext<'_>,
    name: &str,
    args: Vec<MirValue>,
) -> Result<MirValue, MirDiagnostic> {
    let function_name = context.function_name;
    let expr = context.expr;
    match name {
        "std.tools.test.matcher.any" => match args.as_slice() {
            [] => context.allocate(MirValue::Constructor {
                name: "Any".into(),
                args: Vec::new(),
            }),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.test.matcher.any argument mismatch",
            )),
        },
        "std.tools.test.matcher.exact" => {
            test_value_constructor("Exact", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.matcher.pattern" => {
            test_value_constructor("Pattern", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.matcher.list" => {
            test_value_constructor("List", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.matcher.record" => {
            test_value_constructor("Record", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.at.offset" => match args.as_slice() {
            [MirValue::Int(offset)] if *offset >= 0 => {
                context.allocate(adt("Ok", vec![adt("Offset", args)]))
            }
            [MirValue::Int(_)] => context.allocate(mir_test_failure(
                "パーサーの期待位置には0以上の値を指定してください",
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "パーサーの期待位置にはIntが必要です",
            )),
        },
        "std.tools.test.expectation.ast" => {
            test_value_constructor("Ast", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.expectation.ast_rest" => context.allocate(MirValue::Constructor {
            name: "AstRest".into(),
            args,
        }),
        "std.tools.test.expectation.ast_span" => match args.as_slice() {
            [_, MirValue::Int(start), MirValue::Int(end)] if *start >= 0 && start <= end => {
                context.allocate(adt("Ok", vec![adt("AstSpan", args)]))
            }
            [_, MirValue::Int(_), MirValue::Int(_)] => context.allocate(mir_test_failure(
                "パーサーの期待範囲には0以上で始点が終点以下の範囲を指定してください",
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "パーサーの期待範囲にはmatcherと二つのIntが必要です",
            )),
        },
        "std.tools.test.expectation.recovered" => context.allocate(MirValue::Constructor {
            name: "Recovered".into(),
            args,
        }),
        "std.tools.test.expectation.metrics" => match args.as_slice() {
            [_, MirValue::Int(count)] if *count >= 0 => {
                context.allocate(adt("Ok", vec![adt("Metrics", args)]))
            }
            [_, MirValue::Int(_)] => context.allocate(mir_test_failure(
                "パーサーの期待回復回数には0以上の値を指定してください",
            )),
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "パーサーの回復回数にはmatcherとIntが必要です",
            )),
        },
        "std.tools.test.expectation.golden" => {
            test_value_constructor("Golden", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.expectation.error" => {
            test_value_constructor("Error", args).and_then(|value| context.allocate(value))
        }
        "std.tools.test.golden_case" => match args.as_slice() {
            [MirValue::String(case_id), MirValue::String(input_path), MirValue::String(expected_ast_path), MirValue::String(expected_error_path)] => {
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("case_id".into(), MirValue::String(case_id.clone())),
                    (
                        "expected_ast_path".into(),
                        MirValue::String(expected_ast_path.clone()),
                    ),
                    (
                        "expected_error_path".into(),
                        MirValue::String(expected_error_path.clone()),
                    ),
                    ("input_path".into(), MirValue::String(input_path.clone())),
                ])))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.test.golden_case argument mismatch",
            )),
        },
        "std.tools.test.error_expectation" => match args.as_slice() {
            [MirValue::String(code), at, message] => {
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("at".into(), at.clone()),
                    ("code".into(), MirValue::String(code.clone())),
                    ("message".into(), message.clone()),
                ])))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.test.error_expectation argument mismatch",
            )),
        },
        "std.tools.test.case" => match args.as_slice() {
            [MirValue::String(name), MirValue::String(source), expectation] => {
                context.allocate(MirValue::Record(BTreeMap::from([
                    ("expect".into(), expectation.clone()),
                    ("name".into(), MirValue::String(name.clone())),
                    ("source".into(), MirValue::String(source.clone())),
                ])))
            }
            _ => Err(at_expr(
                function_name,
                expr,
                "execution.mir.type_contract_missing",
                "std.tools.test.case argument mismatch",
            )),
        },
        _ => Err(at_expr(
            function_name,
            expr,
            "execution.mir.operation_unresolved",
            format!("operation is unsupported: {name}"),
        )),
    }
}
