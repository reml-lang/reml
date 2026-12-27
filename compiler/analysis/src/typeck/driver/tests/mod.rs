//! Tests for inference, diagnostics, and contracts using inputs and expectations at the public boundary.
use super::*;
use crate::parser::ast::{ExprKind, StmtKind};
use crate::parser::ParserDriver;
use reml_contracts::stdlib_api::{manifest, validate_manifest, StdApiCategory};

mod allocation;
mod diagnostics;
mod inference;
mod propagation;
mod registry;
mod safety;
mod tuple_lambdas;

fn canonical_nested_match_collect_source() -> String {
    [
        "use std.collections.list as List",
        "use std.collections.map as Map",
        "type Diagnostic = { message: string }",
        "type Entry = { name: string }",
        "fn empty_diagnostic(message: string) -> Diagnostic {",
        "  Diagnostic { message: message }",
        "}",
        "fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {",
        "  match expected_name with",
        "  | Some(name) ->",
        "    if entry.name == name {",
        "      None",
        "    } else {",
        "      Some(empty_diagnostic(\"bad\"))",
        "    }",
        "  | Option.None -> None",
        "}",
        "fn collect(expected_map: Map<string, string>, acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {",
        "  match Map.get(expected_map, entry.name) with",
        "  | Some(name) ->",
        "    match validate_entry(entry, Some(name)) with",
        "    | Some(diagnostic) -> List.push_back(acc, diagnostic)",
        "    | Option.None -> acc",
        "  | Option.None -> acc",
        "}",
    ]
    .join("\n")
}

fn prelude_env() -> TypeEnv {
    let mut env = TypeEnv::new();
    stdlib_surface::types::apply_prelude_types(&mut env);
    let mut var_gen = TypeVarGen::default();
    register_prelude_value_bindings(&mut env, &mut var_gen);
    env
}

fn typecheck_source(source: &str) -> TypecheckReport {
    let module = ParserDriver::parse(source).value.expect("AST");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

fn violation_codes(report: &TypecheckReport) -> BTreeSet<&str> {
    report
        .violations
        .iter()
        .map(|violation| violation.code)
        .collect()
}

fn diagnostic_extension<'a>(
    report: &'a TypecheckReport,
    code: &str,
    key: &str,
) -> &'a serde_json::Value {
    report
        .violations
        .iter()
        .find(|violation| violation.code == code)
        .and_then(|violation| {
            violation.notes.iter().find_map(|note| {
                note.diagnostic_extension
                    .as_ref()
                    .filter(|(extension_key, _)| extension_key == key)
                    .map(|(_, value)| value)
            })
        })
        .expect("structured diagnostic extension")
}

fn type_variable_occurrences(ty: &Type, variable: TypeVariable) -> usize {
    match ty {
        Type::Var(candidate) => usize::from(*candidate == variable),
        Type::Builtin(_) | Type::Bound { .. } => 0,
        Type::Forall { body, .. } => type_variable_occurrences(body, variable),
        Type::Arrow {
            parameters, result, ..
        } => {
            parameters
                .iter()
                .map(|parameter| type_variable_occurrences(parameter, variable))
                .sum::<usize>()
                + type_variable_occurrences(result, variable)
        }
        Type::App { arguments, .. } => arguments
            .iter()
            .map(|argument| type_variable_occurrences(argument, variable))
            .sum(),
        Type::ExecutionGraph(graph) => {
            type_variable_occurrences(&graph.input, variable)
                + type_variable_occurrences(&graph.output, variable)
        }
        Type::Future { output, .. } => type_variable_occurrences(output, variable),
        Type::PlanBuilder(builder) => type_variable_occurrences(&builder.input, variable),
        Type::Record { fields } => fields
            .values()
            .map(|ty| type_variable_occurrences(ty, variable))
            .sum(),
        Type::Slice { element } | Type::FixedArray { element, .. } => {
            type_variable_occurrences(element, variable)
        }
        Type::Ref { target, .. } => type_variable_occurrences(target, variable),
    }
}
