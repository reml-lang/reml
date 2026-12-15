use reml_frontend::{
    parser::ParserDriver,
    typeck::{TypecheckConfig, TypecheckDriver},
};

fn typecheck(source: &str) -> reml_frontend::typeck::TypecheckReport {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parser diagnostics: {:?}",
        parsed.diagnostics
    );
    TypecheckDriver::infer_module(
        parsed.value.as_ref(),
        &TypecheckConfig::builder()
            .experimental_effects(true)
            .build(),
    )
}

#[test]
fn canonical_effect_owner_and_operation_survive_typed_and_mir_lowering() {
    let report = typecheck("fn main() = perform io.console::write(\"hello\")");
    assert!(report
        .violations
        .iter()
        .all(|violation| violation.code == "effects.contract.stage_mismatch"));
    let typed = serde_json::to_string(&report.typed_module).expect("typed JSON");
    let mir = serde_json::to_string(&report.mir).expect("MIR JSON");
    for projection in [&typed, &mir] {
        assert!(projection.contains("\"owner\":\"io::console\""));
        assert!(projection.contains("\"operation\":\"write\""));
    }
    assert!(mir.contains("effect_op_id"));
}

#[test]
fn legacy_dotted_effect_spelling_has_the_same_operation_identity() {
    let canonical = typecheck("fn main() = perform io.console::write(\"hello\")");
    let legacy = typecheck("fn main() = perform io.console.write(\"hello\")");
    let canonical_mir = serde_json::to_value(&canonical.mir).expect("canonical MIR JSON");
    let legacy_mir = serde_json::to_value(&legacy.mir).expect("legacy MIR JSON");
    fn operation_id(value: &serde_json::Value) -> Option<(String, String, String)> {
        match value {
            serde_json::Value::Object(object) => {
                if let (Some(id), Some(owner), Some(operation)) = (
                    object.get("effect_op_id"),
                    object.get("owner").and_then(serde_json::Value::as_str),
                    object.get("operation").and_then(serde_json::Value::as_str),
                ) {
                    return Some((id.to_string(), owner.into(), operation.into()));
                }
                object.values().find_map(operation_id)
            }
            serde_json::Value::Array(values) => values.iter().find_map(operation_id),
            _ => None,
        }
    }
    assert_eq!(operation_id(&canonical_mir), operation_id(&legacy_mir));
}

#[test]
fn lexically_handled_operation_keeps_handler_identity() {
    let report = typecheck(
        r#"
effect Counter : io { operation next : Unit -> Int64 }
fn main() -> Int64 {
  handle perform Counter::next(()) with
    handler Counter {
      operation next(_unit, resume) { resume(1) }
      return value { value }
    }
}

"#,
    );
    let typed = serde_json::to_string(&report.typed_module).expect("typed JSON");
    let mir = serde_json::to_string(&report.mir).expect("MIR JSON");
    for projection in [&typed, &mir] {
        assert!(projection.contains("\"handler_identity\":\"Counter\""));
        assert!(projection.contains("\"owner\":\"Counter\""));
        assert!(projection.contains("\"operation\":\"next\""));
    }
}

#[test]
fn resume_diagnostic_points_to_the_second_call_on_the_path() {
    let prefix = r#"
@effect_stage("experimental")
@effect_realm("local")
effect Counter : state { operation next : Unit -> Int64 }
fn evaluate(prefer_left: Bool) -> Int64 =
  handle perform Counter::next(()) with
    handler Counter {
      operation next(resume) {
"#;
    let suffix = r#"
      }
      return value { value }
    }
"#;
    let source = |body: &str| format!("{prefix}{body}{suffix}");
    for body in [
        "let _ = resume(19)\n        resume(23)",
        "let _ = if prefer_left then resume(19) else resume(21)\n        resume(23)",
    ] {
        let input = source(body);
        let report = typecheck(&input);
        let spans: Vec<_> = report
            .violations
            .iter()
            .filter(|violation| violation.code == "effects.handler.invalid_resume")
            .map(|violation| violation.span.unwrap())
            .collect();
        assert_eq!(spans.len(), 1, "{:?}", report.violations);
        let span = spans[0];
        assert_eq!(&input[span.start as usize..span.end as usize], "resume(23)");
        assert!(!report.can_publish_mir());
    }
    for body in [
        "if prefer_left then resume(19) else resume(21)",
        "let _ = if prefer_left then resume(19) else 0\n        resume(23)",
        "let _ = resume(19)\n        if false then resume(23) else 42",
    ] {
        let report = typecheck(&source(body));
        assert!(report.can_publish_mir(), "{:?}", report.violations);
    }
}
