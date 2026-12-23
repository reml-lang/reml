use reml_frontend::parser::ParserDriver;
use reml_frontend::semantics::mir::MirModule;
use reml_frontend::typeck::{
    RuntimeCapability, StageContext, StageId, StageRequirement, TypecheckConfig, TypecheckDriver,
};

fn parsed_module(source: &str) -> reml_frontend::parser::ast::Module {
    let parsed = ParserDriver::parse(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    parsed.value.expect("fixture should parse")
}

#[test]
fn requires_capability_checks_grant_and_reaches_mir() {
    let module = parsed_module(
        "@requires_capability(id: \"runtime.experimental\", stage: \"experimental\")\nfn privileged() = 1",
    );
    let denied = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(denied
        .violations
        .iter()
        .any(|violation| violation.code == "capability.attribute.grant_missing"));

    let config = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::experimental()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![RuntimeCapability::new(
            "runtime.experimental",
            StageId::experimental(),
        )])
        .build();
    let granted = TypecheckDriver::infer_module(Some(&module), &config);
    assert!(granted
        .violations
        .iter()
        .all(|violation| !violation.code.starts_with("capability.attribute.")));
    let mir = MirModule::from_typed_module(&granted.typed_module);
    assert!(mir.functions[0]
        .attributes
        .contains(&"requires_capability:id=runtime.experimental;stage=experimental".to_string()));
    assert_eq!(mir.functions[0].capability_requirements.len(), 1);
    assert_eq!(
        mir.functions[0].capability_requirements[0].id.as_deref(),
        Some("runtime.experimental")
    );
    assert_eq!(
        mir.functions[0].capability_requirements[0].schema_version,
        "reml.capability-requirement/2"
    );
}

#[test]
fn requires_capability_matches_identity_and_all_repeated_requirements() {
    let module = parsed_module(
        "@requires_capability(id: \"net.connect\", stage: \"beta\")\n@requires_capability(id: \"audit.emit\", stage: \"stable\")\nfn privileged() = 1",
    );
    let wrong_id = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::stable()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![
            RuntimeCapability::new("fs.read", StageId::experimental()),
            RuntimeCapability::new("audit.emit", StageId::stable()),
        ])
        .build();
    let denied = TypecheckDriver::infer_module(Some(&module), &wrong_id);
    assert!(denied.violations.iter().any(|violation| {
        violation.code == "capability.attribute.grant_missing"
            && violation.capability.as_deref() == Some("net.connect")
    }));

    let granted = TypecheckConfig::builder()
        .effect_context(StageContext {
            runtime: StageRequirement::AtLeast(StageId::stable()),
            capability: StageRequirement::AtLeast(StageId::experimental()),
            stage_trace: Vec::new(),
        })
        .runtime_capabilities(vec![
            RuntimeCapability::new("net.connect", StageId::beta()),
            RuntimeCapability::new("audit.emit", StageId::stable()),
        ])
        .build();
    let report = TypecheckDriver::infer_module(Some(&module), &granted);
    assert!(report
        .violations
        .iter()
        .all(|violation| !violation.code.starts_with("capability.attribute.")));
    assert_eq!(
        MirModule::from_typed_module(&report.typed_module).functions[0]
            .capability_requirements
            .len(),
        2
    );

    let duplicate = parsed_module(
        "@requires_capability(id: \"net.connect\", stage: \"beta\")\n@requires_capability(id: \"net.connect\", stage: \"stable\")\nfn duplicate() = 1",
    );
    let report = TypecheckDriver::infer_module(Some(&duplicate), &granted);
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "capability.attribute.duplicate_id"));
}

#[test]
fn grouping_preserves_typed_and_mir_attributes() {
    for inline in ["inline", "inline(\"always\")", "inline(\"never\")"] {
        let lower = |prefix: &str| {
            let module =
                parsed_module(&format!("{prefix}\nfn identity(value: int) -> int = value"));
            let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
            assert!(report.violations.is_empty(), "{:?}", report.violations);
            let mir = MirModule::from_typed_module(&report.typed_module);
            (
                report.typed_module.functions[0].attributes.clone(),
                mir.functions[0].attributes.clone(),
            )
        };
        assert_eq!(
            lower(&format!("@pure @{inline}")),
            lower(&format!("@[pure, {inline}]"))
        );
    }
}

#[test]
fn inline_hint_reaches_typed_and_mir_without_changing_semantics() {
    assert_eq!(
        reml_frontend::attribute_registry::lookup_attribute("inline")
            .expect("inline attribute is registered")
            .carrier,
        "MirFunction.attributes"
    );
    let module = parsed_module(
        "@inline\nfn hinted(value: int) -> int = value + 1\n\n@inline(\"always\")\nfn forced(value: int) -> int = value + 1\n\n@inline(\"never\")\nfn forbidden(value: int) -> int = value + 1",
    );
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    assert!(report.typed_module.functions[0]
        .attributes
        .contains(&"inline".to_string()));
    let mir = MirModule::from_typed_module(&report.typed_module);
    assert!(mir.functions[0].attributes.contains(&"inline".to_string()));
    assert!(mir.functions[1]
        .attributes
        .contains(&"inline:always".to_string()));
    assert!(mir.functions[2]
        .attributes
        .contains(&"inline:never".to_string()));

    let invalid = ParserDriver::parse("@inline(\"sometimes\")\nfn value() = 1");
    assert!(invalid.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.as_deref() == Some("language.attribute.invalid_arguments")
    }));
}

#[test]
fn runtime_and_audit_claims_are_explicitly_unsupported() {
    for source in ["@no_audit\nfn value() = 1", "@reentrant\nfn value() = 1"] {
        let parsed = ParserDriver::parse(source);
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|diagnostic| diagnostic.code.as_deref()
                    == Some("language.attribute.unsupported"))
        );
        assert!(parsed.diagnostics.iter().any(|diagnostic| {
            diagnostic.recoverability == reml_frontend::Recoverability::Fatal
        }));
    }
    let no_audit = ParserDriver::parse("@no_audit\nfn value() = 1");
    assert!(no_audit.diagnostics.iter().any(|diagnostic| {
        diagnostic.notes.iter().any(|note| {
            note.label == "language.attribute.no_audit.withdrawn"
                && note.message.contains("mandatory event")
        })
    }));
    let reentrant = ParserDriver::parse("@reentrant\nfn value() = 1");
    assert!(reentrant.diagnostics.iter().any(|diagnostic| {
        diagnostic.notes.iter().any(|note| {
            note.label == "language.attribute.reentrant.deferred"
                && note.message.contains("continuation ownership")
        })
    }));
}

#[test]
fn handles_requires_a_complete_lexical_handler() {
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let valid = parsed_module(
        r#"
effect Console : io {
  operation log : string -> Unit
}

@handles(Console)
fn logged() =
  handle perform Console.log("hello") with handler Console {
    operation log(message, resume) { resume(()) }
    return value { value }
  }
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&valid), &config);
    assert!(report
        .violations
        .iter()
        .all(|violation| violation.code != "effects.handles.contract_mismatch"));

    let missing = parsed_module(
        r#"
effect Console : io {
  operation log : string -> Unit
}

@handles(Console)
fn logged() = perform Console.log("hello")
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&missing), &config);
    assert!(report.violations.iter().any(|violation| {
        violation.code == "effects.handles.contract_mismatch"
            && violation.message.contains("lexical handler")
    }));
}

#[test]
fn handles_forwarding_remains_in_the_residual_effect_set() {
    let source = r#"
effect Console : io {
  operation log : string -> Unit
}

@handles(Console)
@dsl_export(allows_effects: [])
pub fn forwarded() =
  handle perform Console.log("hello") with handler Console {
    operation log(message, resume) {
      FORWARDING
    }
    return value { value }
  }
"#;
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    for forwarding in [
        "perform Console.log(message)\n      resume(())",
        "resume(perform Console.log(message))",
    ] {
        let module = parsed_module(&source.replace("FORWARDING", forwarding));
        let report = TypecheckDriver::infer_module(Some(&module), &config);
        assert!(
            report.violations.iter().any(|violation| {
                violation.code == "effects.handles.contract_mismatch"
                    && violation.message.contains("残余effect")
            }),
            "{forwarding}: {:?}",
            report.violations
        );
    }
}

#[test]
fn handles_rejects_unknown_and_incomplete_effect_handlers() {
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let unknown = parsed_module(
        r#"
@handles(Missing)
fn value() = 1
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&unknown), &config);
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "effects.handles.undefined"));

    let incomplete = parsed_module(
        r#"
effect Console : io {
  operation log : string -> Unit
  operation ask : string -> string
}

@handles(Console)
fn logged() =
  handle perform Console.log("hello") with handler Console {
    operation log(message, resume) { resume(()) }
    return value { value }
  }
"#,
    );
    let report = TypecheckDriver::infer_module(Some(&incomplete), &config);
    assert!(report.violations.iter().any(|violation| {
        violation.code == "effects.handles.contract_mismatch"
            && violation.message.contains("全operation")
    }));
    assert!(report
        .violations
        .iter()
        .any(|violation| violation.code == "effects.handler.operation_missing"));
}

#[test]
fn handles_rejects_an_unhandled_site_even_when_another_site_is_caught() {
    let module = parsed_module(
        r#"
effect Console : io {
  operation log : string -> Unit
}

@handles(Console)
fn partly_handled() {
  handle perform Console.log("caught") with handler Console {
    operation log(message, resume) { resume(()) }
    return value { value }
  }
  perform Console.log("residual")
}
"#,
    );
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = TypecheckDriver::infer_module(Some(&module), &config);
    assert!(
        report.violations.iter().any(|violation| {
            violation.code == "effects.handles.contract_mismatch"
                && violation.message.contains("残余effect")
        }),
        "violations={:?}",
        report.violations
    );
}
