use std::fmt::Write;

use reml_frontend::parser::ast::Module;
use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::typed::TypedExprKind;
use reml_frontend::typeck::{
    Constraint, Type, TypecheckConfig, TypecheckDriver, TypecheckReport, TypecheckViolationKind,
};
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
    let module = parse_module(source);
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
}

#[test]
fn tuple_pattern_rejects_known_arity_mismatch() {
    let report = typecheck_source(
        "fn main() -> int {\n  let (first, second, third) = (1, 2)\n  first + second + third\n}",
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "pattern.tuple.arity_mismatch"));
}

#[test]
fn tuple_pattern_propagates_nested_element_types() {
    let report = typecheck_source(
        "fn main() -> int {\n  let ((width, height), scale) = ((1080, \"1920\"), 2)\n  width + height + scale\n}",
    );
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "type.mismatch"));
}

#[test]
fn tuple_pattern_accepts_matching_nested_shape_and_wildcard() {
    let report = typecheck_source(
        "fn main() -> int {\n  let ((width, _), scale) = ((1080, \"1920\"), 2)\n  width + scale\n}",
    );
    assert!(
        report.violations.is_empty(),
        "matching tuple pattern must pass: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

fn canonical_nested_match_list_helper_source() -> String {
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
        "fn collect_validation_error(expected_map: Map<string, string>, acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {",
        "  match Map.get(expected_map, entry.name) with",
        "  | Some(name) ->",
        "    match validate_entry(entry, Some(name)) with",
        "    | Some(diagnostic) -> List.push_back(acc, diagnostic)",
        "    | Option.None -> acc",
        "  | Option.None -> acc",
        "}",
        "fn collect_validation_errors(expected_map: Map<string, string>, entries: List<Entry>) -> List<Diagnostic> {",
        "  List.fold(entries, List.empty(), |acc, entry| {",
        "    collect_validation_error(expected_map, acc, entry)",
        "  })",
        "}",
    ]
    .join("\n")
}

fn canonical_nested_match_over_map_get_source() -> String {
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

fn recursive_reml_type_with_box_source() -> String {
    [
        "use std.collections as Collections",
        "type GraphQLType =",
        "  | GraphqlScalar(string)",
        "  | GraphqlObject(string)",
        "  | GraphqlList(Box<GraphQLType>)",
        "  | GraphqlNonNull(Box<GraphQLType>)",
        "type RemlType =",
        "  | TyInt",
        "  | TyStr",
        "  | TyRecord",
        "  | TyValue",
        "  | TyList(Box<RemlType>)",
        "fn scalar_name_to_reml(name: string) -> RemlType {",
        "  match name with",
        "  | \"Int\" -> TyInt",
        "  | \"String\" -> TyStr",
        "  | _ -> TyValue",
        "}",
        "fn graphql_type_to_reml(gql_type: GraphQLType) -> RemlType {",
        "  match gql_type with",
        "  | GraphqlScalar(name) -> scalar_name_to_reml(name)",
        "  | GraphqlObject(_name) -> TyRecord",
        "  | GraphqlList(inner_type) -> TyList(Box.of(graphql_type_to_reml(Box.unbox(inner_type))))",
        "  | GraphqlNonNull(inner_type) -> graphql_type_to_reml(Box.unbox(inner_type))",
        "}",
        "fn type_to_string(ty: RemlType) -> string {",
        "  match ty with",
        "  | RemlType.TyInt -> \"Int\"",
        "  | RemlType.TyStr -> \"Str\"",
        "  | RemlType.TyRecord -> \"Record\"",
        "  | RemlType.TyValue -> \"Value\"",
        "  | TyList(inner) -> \"List<\" + type_to_string(Box.unbox(inner)) + \">\"",
        "}",
    ]
    .join("\n")
}

#[test]
fn hindley_milner_collects_binary_constraints() {
    let report = typecheck_source("fn sum(x_int, y_int) = x_int + y_int");
    assert_eq!(report.functions.len(), 1);
    assert_eq!(report.metrics.constraints_total, report.constraints.len());
    assert_eq!(report.constraints.len(), 1);
    assert!(matches!(
        &report.constraints[0],
        Constraint::Equal { left, right }
        if matches!(left, Type::Var(_)) && matches!(right, Type::Var(_))
    ));
    assert!(
        report.used_impls.is_empty(),
        "現状では辞書が未使用のため空の Vec を返す"
    );
}

#[test]
fn hindley_milner_flags_non_bool_condition() {
    let report = typecheck_source(
        "fn check(flag_bool: bool, value_int: int) = if value_int then flag_bool else flag_bool",
    );
    assert_eq!(report.functions.len(), 1);
    assert!(
        report.violations.iter().any(|violation| {
            matches!(violation.kind, TypecheckViolationKind::ConditionLiteralBool)
        }),
        "非 Bool 条件は diagnostic に記録される"
    );
}

#[test]
fn hindley_milner_constraints_json_roundtrip() {
    let report = typecheck_source("fn pair(x_int, y_int) = x_int + y_int");
    let serialized =
        serde_json::to_value(&report.constraints).expect("constraints should serialize");
    assert!(serialized.is_array());
}

#[test]
fn reports_ast_unavailable_when_module_is_absent() {
    let report = TypecheckDriver::infer_module(None, &TypecheckConfig::default());
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "typeck.aborted.ast_unavailable"),
        "AST 不在時の診断が出力される"
    );
    assert!(
        report.typed_module.functions.is_empty(),
        "AST 不在時は typed_module が空のまま"
    );
}

#[test]
fn type_alias_cycle_reports_violation() {
    let report = typecheck_source(
        "type alias A = B\n\
type alias B = A\n\
fn apply(x: A) = x",
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| { matches!(violation.kind, TypecheckViolationKind::TypeAliasCycle) }),
        "循環エイリアスは TypeAliasCycle を報告する"
    );
}

#[test]
fn type_alias_expansion_limit_reports_violation() {
    let mut source = String::new();
    for idx in 0..=32 {
        let _ = writeln!(&mut source, "type alias A{idx} = A{}", idx + 1);
    }
    let _ = writeln!(&mut source, "type alias A33 = int");
    let _ = writeln!(&mut source, "fn apply(x: A0) = x");

    let report = typecheck_source(&source);
    assert!(
        report.violations.iter().any(|violation| {
            matches!(
                violation.kind,
                TypecheckViolationKind::TypeAliasExpansionLimit
            )
        }),
        "展開上限超過は TypeAliasExpansionLimit を報告する"
    );
}

#[test]
fn type_alias_generics_expands_without_violation() {
    let report = typecheck_source(
        "type alias Id<T> = T\n\
fn apply(x: Id<int>) = x",
    );
    assert!(
        report.violations.iter().all(|violation| {
            !matches!(
                violation.kind,
                TypecheckViolationKind::TypeAliasCycle
                    | TypecheckViolationKind::TypeAliasExpansionLimit
            )
        }),
        "ジェネリクス展開は循環/上限診断を発生させない"
    );
}

#[test]
fn explicit_function_generic_is_shared_by_parameter_and_return_type() {
    let report = typecheck_source("fn keep<T>(value: T) -> T = value");
    assert!(
        report.violations.is_empty(),
        "明示的な型変数は引数と戻り値で同じスコープに解決される: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn explicit_function_generic_flows_through_record_payload() {
    let report = typecheck_source(
        "type Envelope<T> = { value: T }\n\
         fn wrap<T>(value: T) -> Envelope<T> = { value: value }\n\
         fn unwrap<T>(envelope: Envelope<T>) -> T = envelope.value",
    );
    assert!(
        report.violations.is_empty(),
        "明示的な型変数はレコードpayloadを往復できる: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn explicit_function_generic_flows_through_sum_payload() {
    let report = typecheck_source(
        "type Choice<T> = | Present(T) | Absent\n\
         fn present<T>(value: T) -> Choice<T> = Present(value)\n\
         fn or_else<T>(value: Choice<T>, fallback: T) -> T =\n\
           match value with | Present(inner) -> inner | Choice.Absent -> fallback",
    );
    assert!(
        report.violations.is_empty(),
        "明示的な型変数は合成型payloadを往復できる: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn explicit_function_generic_flows_through_nested_payload() {
    let report = typecheck_source(
        "type Envelope<T> = { value: T }\n\
         type Choice<T> = | Present(T) | Absent\n\
         fn nested<T>(value: T) -> Choice<Envelope<T>> = Present({ value: value })",
    );
    assert!(
        report.violations.is_empty(),
        "明示的な型変数は入れ子のpayloadを通過できる: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn explicit_function_generic_allows_phantom_return_independence() {
    let report = typecheck_source("fn discard<T>(value: T) -> int = 1");
    assert!(
        report.violations.is_empty(),
        "戻り値に現れない明示型変数も関数scopeで解決される: {:?}",
        report
            .violations
            .iter()
            .map(|violation| (&violation.code, &violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn sum_type_constructor_resolves_in_expr() {
    let report = typecheck_source(
        "type Foo = | Bar(int) | Baz\n\
fn make(x: int) = Bar(x)",
    );
    assert_eq!(report.functions.len(), 1);
    assert_eq!(
        report.functions[0].unresolved_identifiers, 0,
        "合成型のコンストラクタは未解決識別子として扱わない"
    );
}

#[test]
fn single_line_sum_type_constructor_resolves_in_expr() {
    let report = typecheck_source(
        "type Op = Add | Sub | Mul | Div\n\
fn make() = Add",
    );
    assert_eq!(report.functions.len(), 1);
    assert_eq!(
        report.functions[0].unresolved_identifiers, 0,
        "single-line sum type のコンストラクタは未解決識別子として扱わない"
    );
}

#[test]
fn qualified_function_call_keeps_path() {
    let report = typecheck_source(
        "fn Example.Dsl.Object.call(x: int) = x\n\
fn run() = Example.Dsl.Object.call(1)",
    );
    let run = report
        .typed_module
        .functions
        .iter()
        .find(|function| function.name == "run")
        .expect("run");
    let TypedExprKind::Call { callee, .. } = &run.body.kind else {
        panic!("run body should be call");
    };
    let TypedExprKind::Identifier { ident } = &callee.kind else {
        panic!("callee should be identifier");
    };
    assert_eq!(ident.name, "Example.Dsl.Object.call");
}

#[test]
fn sum_type_record_payload_constructor_and_match() {
    let report = typecheck_source(
        "type Person = | Named { name: string, age: int } | Anonymous\n\
fn label(p: Person) = match p with\n\
| Named({ name, age }) -> name\n\
| Person.Anonymous -> \"anon\"",
    );
    assert_eq!(report.functions.len(), 1);
    assert_eq!(
        report.functions[0].return_type, "Str",
        "レコード型ペイロードの束縛が戻り値型の収束に寄与する"
    );
}

#[test]
fn qualified_type_alias_config_compat_resolves() {
    let report = typecheck_source(
        "use std.system.config as Config\n\
type RuntimeCompat = Config.ConfigCompatibility\n\
fn default_compat() -> RuntimeCompat = std.system.config.config_compatibility.default()",
    );
    assert!(
        report.violations.is_empty(),
        "qualified Config.ConfigCompatibility should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn qualified_return_type_audit_envelope_resolves() {
    let report = typecheck_source(
        "use std.errors.diagnostic as Diag\n\
use std.collections.map as Map\n\
use std.encode.json as Json\n\
fn audit_envelope() -> Diag.AuditEnvelope {\n\
  Diag.AuditEnvelope {\n\
    audit_id: None,\n\
    change_set: None,\n\
    capability: None,\n\
    metadata: Map.empty_map(),\n\
  }\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "qualified Diag.AuditEnvelope should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn audit_envelope_audit_id_some_literal_is_typechecked() {
    let report = typecheck_source(
        "use std.errors.diagnostic as Diag\n\
use std.collections.map as Map\n\
use std.encode.json as Json\n\
fn audit_envelope() -> Diag.AuditEnvelope {\n\
  Diag.AuditEnvelope {\n\
    audit_id: Some(\"diag-audit-1\"),\n\
    change_set: Some(Json.object(Map.from_list([(\"kind\", Json.string(\"config.patch\"))]))),\n\
    capability: Some(\"audit\"),\n\
    metadata: Map.empty_map(),\n\
  }\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "AuditEnvelope.audit_id Some literal should typecheck: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn qualified_param_type_manifest_dsl_entry_resolves() {
    let report = typecheck_source(
        "use std.encode.manifest as Manifest\n\
fn read_entry(entry: Manifest.DslEntry) -> string = entry.kind",
    );
    assert!(
        report.violations.is_empty(),
        "qualified Manifest.DslEntry should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn fully_qualified_interop_resource_opaque_type_resolves_to_contract_identity() {
    let report = typecheck_source(
        "use std.interop.resource as resource\n\
fn exercise(owned: std.interop.resource.OwnedHandle<int>) -> int !{ffi} =\n\
  match resource.borrow(owned, |_borrowed| Ok(0)) with\n\
  | Err(_) -> 1\n\
  | Ok(value) -> value",
    );
    assert!(
        report.violations.is_empty(),
        "fully qualified resource handle should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn qualified_enum_type_trailing_comma_mode_resolves() {
    let report = typecheck_source(
        "use std.system.config as Config\n\
fn keep(mode: Config.TrailingCommaMode) -> int = 0",
    );
    assert!(
        report.violations.is_empty(),
        "qualified Config.TrailingCommaMode should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn config_compatibility_record_literal_resolves() {
    let report = typecheck_source(
        "use std.system.config as Config\n\
fn update(\n\
  mode: Config.TrailingCommaMode,\n\
  key: Config.KeyPolicy,\n\
  dup: Config.DuplicateKeyPolicy,\n\
  num: Config.NumberCompatibility,\n\
  trivia: ConfigTriviaProfile,\n\
  guards: Set<string>\n\
) -> Config.ConfigCompatibility {\n\
  ConfigCompatibility {\n\
    trivia: trivia,\n\
    trailing_comma: mode,\n\
    unquoted_key: key,\n\
    duplicate_key: dup,\n\
    number: num,\n\
    feature_guard: guards,\n\
  }\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "ConfigCompatibility record literal should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn diagnostic_helper_bindings_resolve() {
    let report = typecheck_source(
        "use std.errors.diagnostic as Diag\n\
use std.source.span as Span\n\
fn make_hint() -> Diag.Hint = Diag.hint_text(\"hint\")\n\
fn make_id() -> string = Diag.new_uuid()\n\
fn make_span() -> Span = std.parse.span.empty()\n\
fn emit(diag: Diagnostic) -> () = Diag.emit(diag)",
    );
    assert!(
        report.violations.is_empty(),
        "diagnostic helper bindings should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn recursive_box_payload_type_and_render_are_typechecked() {
    let report = typecheck_source(&recursive_reml_type_with_box_source());
    assert!(
        report.violations.is_empty(),
        "recursive Box payload should typecheck: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn diagnostic_builder_bindings_resolve() {
    let report = typecheck_source(
        "use std.errors.diagnostic as Diag\n\
use std.collections.map as Map\n\
fn empty_audit() -> AuditEnvelope = AuditEnvelope {\n\
  audit_id: None,\n\
  change_set: None,\n\
  capability: None,\n\
  metadata: Map.empty_map(),\n\
}\n\
fn build() -> Diagnostic =\n\
  Diag.builder(\"bad\")\n\
    .with_severity(Diag.Severity.Error)\n\
    .with_domain(Diag.DiagnosticDomain.Config)\n\
    .with_code(\"config.bad\")\n\
    .attach_audit(empty_audit())\n\
    .finish()",
    );
    assert!(
        report.violations.is_empty(),
        "diagnostic builder bindings should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn diagnostic_builder_add_hint_binding_resolves() {
    let report = typecheck_source(
        "use std.errors.diagnostic as Diag\n\
use std.collections.map as Map\n\
fn empty_audit() -> AuditEnvelope = AuditEnvelope {\n\
  audit_id: None,\n\
  change_set: None,\n\
  capability: None,\n\
  metadata: Map.empty_map(),\n\
}\n\
fn build() -> Diagnostic =\n\
  Diag.builder(\"bad\")\n\
    .with_severity(Diag.Severity.Warning)\n\
    .add_hint(Diag.hint_text(\"hint\"))\n\
    .attach_audit(empty_audit())\n\
    .finish()",
    );
    assert!(
        report.violations.is_empty(),
        "diagnostic builder add_hint binding should resolve: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn sum_type_constructor_arity_mismatch_is_reported() {
    let report = typecheck_source(
        "type Foo = | Bar(int, int) | Baz\n\
fn bad() = Bar(1)",
    );
    assert!(
        report.violations.iter().any(|violation| {
            matches!(
                violation.kind,
                TypecheckViolationKind::ConstructorArityMismatch
            )
        }),
        "コンストラクタの引数数不一致は診断される"
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "引数数不一致から派生した汎用の型不一致は重ねて診断しない"
    );
}

#[test]
fn branch_return_conflict_suppresses_derived_type_mismatch() {
    let report = typecheck_source(
        "fn choose_label(enabled: bool) -> string {\n\
           if enabled { \"enabled\" } else { 0 }\n\
         }",
    );
    assert!(
        report
            .violations
            .iter()
            .any(|violation| violation.code == "language.inference.return_conflict"),
        "分岐の戻り値型不一致は特化診断される"
    );
    assert!(
        !report
            .violations
            .iter()
            .any(|violation| violation.code == "type.mismatch"),
        "分岐型不一致から派生した汎用の型不一致は重ねて診断しない"
    );
}

#[test]
fn conditional_unifies_named_record_alias_with_its_structure() {
    let report = typecheck_source(
        "type ParseError = { code: string }\n\
fn failure() -> ParseError = { code: \"bad\" }\n\
fn parse(enabled: bool) -> Result<int, ParseError> {\n\
  if enabled then Err(failure()) else Err({ code: \"disabled\" })\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "if分岐では名前付きrecord aliasとその構造を同一視する: {:?}",
        report
            .violations
            .iter()
            .map(|violation| format!("{}:{}", violation.code, violation.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn sum_type_record_payload_constructor_zero_args_is_reported() {
    let report = typecheck_source(
        "type Person = | Named { name: string, age: int } | Anonymous\n\
fn bad() = Named()",
    );
    assert!(
        report.violations.iter().any(|violation| {
            matches!(
                violation.kind,
                TypecheckViolationKind::ConstructorArityMismatch
            )
        }),
        "レコード型ペイロードの引数 0 個は診断される"
    );
}

#[test]
fn sum_type_record_payload_constructor_two_args_is_reported() {
    let report = typecheck_source(
        "type Person = | Named { name: string, age: int } | Anonymous\n\
fn bad() = Named({ name: \"Ada\", age: 36 }, 1)",
    );
    assert!(
        report.violations.iter().any(|violation| {
            matches!(
                violation.kind,
                TypecheckViolationKind::ConstructorArityMismatch
            )
        }),
        "レコード型ペイロードの引数 2 個は診断される"
    );
}

#[test]
fn sum_type_pattern_arity_mismatch_is_reported() {
    let report = typecheck_source(
        "type Foo = | Bar(int, int) | Baz\n\
fn bad(x: Foo) = match x with\n\
| Bar(_) -> 0\n\
| Foo.Baz -> 1",
    );
    assert!(
        report.violations.iter().any(|violation| {
            matches!(
                violation.kind,
                TypecheckViolationKind::ConstructorArityMismatch
            )
        }),
        "パターンの引数数不一致も診断される"
    );
}

#[test]
fn loop_inner_match_return_result_tuple_does_not_collapse_to_unknown() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
type State = { tokens: List<int> }\n\
fn advance_items(state: State) -> Result<(int, State), int> {\n\
  var current: State = state\n\
  loop {\n\
    match List.pop_front(current.tokens) with\n\
    | Some((0, rest)) -> { current = { tokens: rest } }\n\
    | Some((value, rest)) -> return Result.ok((value, { tokens: rest }))\n\
    | Option.None -> return Result.err(0)\n\
  }\n\
  Result.err(0)\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "loop 内 nested match の return Result<tuple, _> で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn if_branch_return_does_not_conflict_with_unit_else_branch() {
    let report = typecheck_source(
        "fn read_flag(flag: bool) -> Result<int, int> {\n\
  loop {\n\
    if flag then {\n\
      return Result.ok(1)\n\
    } else {\n\
      let _ = 0\n\
    }\n\
    return Result.err(0)\n\
  }\n\
  Result.err(0)\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "return を含む if branch と Unit branch が衝突しないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn list_fold_callback_returning_map_via_match_is_typechecked() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
use std.collections.map as Map\n\
fn build(env: Map<string, int>, pairs: List<(string, int)>) -> Map<string, int> {\n\
  List.fold(pairs, env, |acc, pair| {\n\
    match pair with\n\
    | (param, value) -> Map.insert(acc, param, value)\n\
  })\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "List.fold callback が Map を返しても違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn list_any_callback_is_typechecked() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
fn has_large(xs: List<int>, threshold: int) -> bool {\n\
  List.any(xs, |x| x > threshold)\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "List.any callback が Bool を返す形で違反が出ないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn map_from_pairs_accepts_array_literal_as_list_argument() {
    let report = typecheck_source(
        "use std.collections.map as Map\n\
fn build() -> Result<Map<string, int>, CollectError> {\n\
  Map.from_pairs([(\"a\", 1), (\"b\", 2)])\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "Map.from_pairs が array literal を List<Tuple<..>> として受理すること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn if_then_block_tail_match_tuple_result_does_not_collapse_to_unknown() {
    let report = typecheck_source(
        "type Value = | VNumber(int) | VOther\n\
fn build(first: Value, second: Value, tail_empty: bool) -> Result<Value, string> {\n\
  if tail_empty then {\n\
    match (first, second) with\n\
    | (VNumber(lhs), VNumber(rhs)) -> Result.ok(VNumber(lhs + rhs))\n\
    | _ -> Result.err(\"bad\")\n\
  } else {\n\
    Result.err(\"arity\")\n\
  }\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "if の then block tail match が Unknown に落ちないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn recursive_list_helper_returning_list_via_fold_is_typechecked() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
type GraphQLField = { name: string }\n\
type GraphQLType = | GraphqlScalar(string) | GraphqlObject(string, List<GraphQLField>)\n\
type RemlDslEntry = {\n\
  name: string,\n\
  input_type: string,\n\
  output_type: string,\n\
  effects: List<string>,\n\
  capabilities: List<string>,\n\
  stage_bounds: string,\n\
}\n\
fn graphql_field_to_reml_entry(field: GraphQLField) -> RemlDslEntry {\n\
  RemlDslEntry {\n\
    name: field.name,\n\
    input_type: \"Record\",\n\
    output_type: \"Value\",\n\
    effects: List.singleton(\"io\"),\n\
    capabilities: List.singleton(\"network.http\"),\n\
    stage_bounds: \"beta..stable\",\n\
  }\n\
}\n\
fn entries_from_graphql_fields(fields: List<GraphQLField>) -> List<RemlDslEntry> {\n\
  List.map(fields, graphql_field_to_reml_entry)\n\
}\n\
fn entries_from_graphql_type(gql_type: GraphQLType) -> List<RemlDslEntry> {\n\
  match gql_type with\n\
  | GraphqlObject(_name, fields) -> entries_from_graphql_fields(fields)\n\
  | _ -> List.empty()\n\
}\n\
fn append_entries(acc: List<RemlDslEntry>, gql_type: GraphQLType) -> List<RemlDslEntry> {\n\
  List.append(acc, entries_from_graphql_type(gql_type))\n\
}\n\
fn collect_entries(types: List<GraphQLType>) -> List<RemlDslEntry> {\n\
  List.fold(types, List.empty(), append_entries)\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "List<T> を返す helper と List.append/List.fold の合成が Unknown に落ちないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn generic_alias_typed_record_literal_flows_into_manifest_signature() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
use std.collections.map as Map\n\
use std.collections.set as Set\n\
type alias JsonDslExportSignature = DslExportSignature<Json>\n\
fn sample_signature() -> JsonDslExportSignature {\n\
  JsonDslExportSignature {\n\
    name: \"sample\",\n\
    category: Some(\"config\"),\n\
    allows_effects: Set.from_list([\"config\"]),\n\
    requires_capabilities: List.empty(),\n\
    stage_bounds: None,\n\
    extra: Map.empty_map(),\n\
  }\n\
}\n\
fn accept_signature(signature: DslExportSignature<Json>) -> int {\n\
  let _ = signature\n\
  0\n\
}\n\
fn main() -> int {\n\
  accept_signature(sample_signature())\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "generic alias typed record literal should satisfy DslExportSignature<Json>: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn recursive_list_helper_returning_list_via_pop_front_is_typechecked() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
type Item = { name: string }\n\
type Entry = { name: string }\n\
fn entry_from_item(item: Item) -> Entry {\n\
  Entry { name: item.name }\n\
}\n\
fn entries_from_kind(item: Item) -> List<Entry> {\n\
  List.singleton(entry_from_item(item))\n\
}\n\
fn collect_entries(items: List<Item>) -> List<Entry> {\n\
  match List.pop_front(items) with\n\
  | Some((item, rest)) -> List.append(entries_from_kind(item), collect_entries(rest))\n\
  | Option.None -> List.empty()\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "List<T> を返す recursive helper と List.append の合成が Unknown に落ちないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn validation_result_fold_into_diagnostic_list_is_typechecked() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
use std.collections.map as Map\n\
type Diagnostic = { message: string }\n\
type Signature = { expected_name: string }\n\
type Entry = { name: string }\n\
fn validation_diagnostic(message: string) -> Diagnostic {\n\
  Diagnostic { message: message }\n\
}\n\
fn validate_entry(entry: Entry, expected_signature: Option<Signature>) -> Result<(), Diagnostic> {\n\
  match expected_signature with\n\
  | Some(signature) ->\n\
    if entry.name == signature.expected_name {\n\
      Ok(())\n\
    } else {\n\
      Err(validation_diagnostic(\"bad\"))\n\
    }\n\
  | Option.None -> Ok(())\n\
}\n\
fn collect_validation_error(expected_signatures: Map<string, Signature>, acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {\n\
  let expected_signature = Map.get(expected_signatures, entry.name);\n\
  let validation_result = validate_entry(entry, expected_signature);\n\
  match validation_result with\n\
  | Ok(()) -> acc\n\
  | Err(diagnostic) -> List.push_back(acc, diagnostic)\n\
}\n\
fn collect_validation_errors(expected_signatures: Map<string, Signature>, entries: List<Entry>) -> List<Diagnostic> {\n\
  List.fold(entries, List.empty(), |acc, entry| {\n\
    collect_validation_error(expected_signatures, acc, entry)\n\
  })\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "Result<(), Diagnostic> を fold で List<Diagnostic> へ畳み込む wiring は通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn canonical_nested_match_returning_list_helper_is_typechecked() {
    let source = canonical_nested_match_list_helper_source();
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "canonical nested match を含む List<Diagnostic> helper 戻りが Unknown に落ちないこと: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn option_returning_helper_with_record_payload_is_typechecked() {
    let report = typecheck_source(
        "type Diagnostic = { message: string }\n\
type Entry = { name: string }\n\
fn empty_diagnostic(message: string) -> Diagnostic {\n\
  Diagnostic { message: message }\n\
}\n\
fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {\n\
  match expected_name with\n\
  | Some(name) ->\n\
    if entry.name == name {\n\
      None\n\
    } else {\n\
      Some(empty_diagnostic(\"bad\"))\n\
    }\n\
  | Option.None -> None\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "Option<Record> を返す helper 自体は通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn nested_match_over_option_record_payload_is_typechecked() {
    let report = typecheck_source(
        "use std.collections.list as List\n\
type Diagnostic = { message: string }\n\
type Entry = { name: string }\n\
fn empty_diagnostic(message: string) -> Diagnostic {\n\
  Diagnostic { message: message }\n\
}\n\
fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {\n\
  match expected_name with\n\
  | Some(name) ->\n\
    if entry.name == name {\n\
      None\n\
    } else {\n\
      Some(empty_diagnostic(\"bad\"))\n\
    }\n\
  | Option.None -> None\n\
}\n\
fn collect(acc: List<Diagnostic>, entry: Entry) -> List<Diagnostic> {\n\
  match validate_entry(entry, Some(\"value\")) with\n\
  | Some(diagnostic) -> List.push_back(acc, diagnostic)\n\
  | Option.None -> acc\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "Option<Record> への nested match 単体は通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn nested_match_over_map_get_and_option_record_payload_is_typechecked() {
    let source = canonical_nested_match_over_map_get_source();
    let report = typecheck_source(&source);
    assert!(
        report.violations.is_empty(),
        "Map.get の outer match と Option<Record> の inner match を重ねても通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn match_over_map_get_binds_payload_type() {
    let report = typecheck_source(
        "use std.collections.map as Map\n\
type Entry = { name: string }\n\
fn read(expected_map: Map<string, string>, entry: Entry) -> string {\n\
  match Map.get(expected_map, entry.name) with\n\
  | Some(name) -> name\n\
  | Option.None -> \"\"\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "Map.get の payload が outer match で Str として束縛されること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}

#[test]
fn map_get_payload_flows_into_inner_call_argument() {
    let report = typecheck_source(
        "use std.collections.map as Map\n\
type Diagnostic = { message: string }\n\
type Entry = { name: string }\n\
fn empty_diagnostic(message: string) -> Diagnostic {\n\
  Diagnostic { message: message }\n\
}\n\
fn validate_entry(entry: Entry, expected_name: Option<string>) -> Option<Diagnostic> {\n\
  match expected_name with\n\
  | Some(name) ->\n\
    if entry.name == name {\n\
      None\n\
    } else {\n\
      Some(empty_diagnostic(\"bad\"))\n\
    }\n\
  | Option.None -> None\n\
}\n\
fn forward(expected_map: Map<string, string>, entry: Entry) -> Option<Diagnostic> {\n\
  match Map.get(expected_map, entry.name) with\n\
  | Some(name) -> validate_entry(entry, Some(name))\n\
  | Option.None -> None\n\
}",
    );
    assert!(
        report.violations.is_empty(),
        "Map.get outer arm の payload を inner call 引数へ流すところまでは通ること: {:?}",
        report
            .violations
            .iter()
            .map(|v| format!("{}:{}", v.code, v.message))
            .collect::<Vec<_>>()
    );
}
