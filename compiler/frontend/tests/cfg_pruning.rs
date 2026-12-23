use reml_frontend::parser::{ParserDriver, ParserOptions, RunConfig};
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};
use serde_json::json;

fn parse_with_cfg(
    source: &str,
) -> reml_frontend::parser::ParseResult<reml_frontend::parser::ast::Module> {
    let run_config = RunConfig::default().insert_extension(
        "cfg",
        json!({
            "values": {
                "target_os": "linux",
                "target_family": "unix",
                "target_arch": "x86_64",
                "target_abi": "gnu",
                "target_profile": "debug",
                "target": "linux-x86_64"
            },
            "features": ["enabled"],
            "capabilities": ["net"]
        }),
    );
    let options = ParserOptions::from_run_config(&run_config);
    ParserDriver::parse_with_options_and_run_config(source, options, run_config)
}

fn parse_with_partial_cfg(
    source: &str,
) -> reml_frontend::parser::ParseResult<reml_frontend::parser::ast::Module> {
    let run_config = RunConfig::default().insert_extension(
        "cfg",
        json!({
            "values": {
                "target_family": "unix"
            }
        }),
    );
    let options = ParserOptions::from_run_config(&run_config);
    ParserDriver::parse_with_options_and_run_config(source, options, run_config)
}

#[test]
fn grouped_cfg_keeps_target_scope_and_short_circuit_order() {
    for prefix in [
        "@cfg(feature: \"off\") @cfg(not()) @pure",
        "@[cfg(feature: \"off\"), cfg(not()), pure]",
        "@[cfg(feature: \"off\"), inline] @[cfg(not()), pure]",
    ] {
        let result = parse_with_cfg(&format!("{prefix}\nfn excluded() = unresolved_name\n@[cfg(any(feature: \"enabled\", feature: \"other\")), pure]\nfn included() = 42"));
        assert!(
            result.diagnostics.is_empty(),
            "{prefix}: {:?}",
            result.diagnostics
        );
        let module = result.value.unwrap();
        assert_eq!(module.functions.len(), 1);
        assert_eq!(module.functions[0].name.name, "included");
    }
    let result = parse_with_cfg("@[cfg(all(feature: \"off\", not())), pure]\nfn value() = 1");
    assert!(result
        .diagnostics
        .iter()
        .any(|d| d.code.as_deref() == Some("language.cfg.malformed_predicate")));
}

#[test]
fn cfg_logical_predicates_prune_before_typecheck() {
    let result = parse_with_cfg(
        r#"
@cfg(any(target_os: "windows", feature: "disabled"))
fn excluded() = unresolved_name

@cfg(all(target_os: "linux", not(feature: "disabled"), capability: "net"))
fn included() = 42
"#,
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let module = result.value.expect("cfg fixture should parse");
    assert!(module
        .functions
        .iter()
        .all(|function| function.name.name != "excluded"));
    assert!(module
        .functions
        .iter()
        .any(|function| function.name.name == "included"));
    let report = TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default());
    assert!(
        report
            .violations
            .iter()
            .all(|violation| !violation.message.contains("unresolved_name")),
        "excluded branch reached typecheck: {:?}",
        report.violations
    );
}

#[test]
fn cfg_unknown_key_and_malformed_predicate_are_stable_errors() {
    let unknown = parse_with_cfg("@cfg(target_cpu: \"future\")\nfn value() = 1");
    assert!(unknown
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some("language.cfg.unknown_key")));

    let malformed = parse_with_cfg("@cfg(not())\nfn value() = 1");
    assert!(malformed
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some("language.cfg.malformed_predicate")));

    let contradictory =
        parse_with_cfg("@cfg(all(target_os: \"linux\", target_os: \"windows\"))\nfn value() = 1");
    assert!(contradictory.diagnostics.iter().any(|diagnostic| {
        diagnostic.code.as_deref() == Some("language.cfg.contradictory_predicate")
    }));
}

#[test]
fn cfg_provenance_records_environment_digest_and_removal_reason() {
    let source = r#"
@cfg(feature: "disabled")
fn excluded() = unresolved_name

@cfg(all(
    target_os: "linux",
    (any(capability: "net", not(feature: "unused"))),
))
fn included() = 42
"#;
    let first = parse_with_cfg(source);
    let second = parse_with_cfg(source);
    let first_provenance = first
        .run_config
        .extension("cfg_provenance")
        .expect("cfg provenance must be attached to the compile request");
    let second_provenance = second
        .run_config
        .extension("cfg_provenance")
        .expect("cfg provenance must be deterministic");
    let digest = first_provenance["environment_sha256"]
        .as_str()
        .expect("environment digest must be a string");
    assert_eq!(digest.len(), 64);
    assert_eq!(
        first_provenance["environment_sha256"],
        second_provenance["environment_sha256"]
    );
    let decisions = first_provenance["decisions"]
        .as_array()
        .expect("cfg decisions must be recorded");
    assert!(
        decisions.iter().any(|decision| {
            decision["adopted"] == false
                && decision["reason"] == "predicate_false_removed"
                && decision["predicate"] == r#"feature: "disabled""#
        }),
        "decisions={decisions:?}"
    );
    assert!(decisions.iter().any(|decision| {
        decision["adopted"] == true
            && decision["reason"] == "predicate_true"
            && decision["predicate"]
                == r#"all(target_os: "linux", any(capability: "net", not(feature: "unused")))"#
    }));
}

#[test]
fn cfg_any_and_all_short_circuit_unneeded_environment_lookups() {
    let any = parse_with_partial_cfg(
        "@cfg(any(target_family: \"unix\", target_abi: \"missing\"))\nfn selected() = 1",
    );
    assert!(any.diagnostics.is_empty(), "{:?}", any.diagnostics);
    assert!(any
        .value
        .expect("any fixture")
        .functions
        .iter()
        .any(|function| function.name.name == "selected"));

    let all = parse_with_partial_cfg(
        "@cfg(all(target_family: \"windows\", target_abi: \"missing\"))\nfn removed() = unresolved_name",
    );
    assert!(all.diagnostics.is_empty(), "{:?}", all.diagnostics);
    assert!(all
        .value
        .expect("all fixture")
        .functions
        .iter()
        .all(|function| function.name.name != "removed"));
}

#[test]
fn cfg_short_circuit_defers_unknown_key_until_it_is_evaluated() {
    let skipped = parse_with_partial_cfg(
        "@cfg(any(target_family: \"unix\", target_cpu: \"future\"))\nfn selected() = 1",
    );
    assert!(skipped.diagnostics.is_empty(), "{:?}", skipped.diagnostics);

    let evaluated = parse_with_partial_cfg(
        "@cfg(any(target_family: \"windows\", target_cpu: \"future\"))\nfn selected() = 1",
    );
    assert!(evaluated
        .diagnostics
        .iter()
        .any(|diagnostic| diagnostic.code.as_deref() == Some("language.cfg.unknown_key")));
}

#[test]
fn repeated_cfg_attributes_short_circuit_after_removal() {
    let result = parse_with_partial_cfg(
        "@cfg(target_family: \"windows\")\n@cfg(target_abi: \"missing\")\nfn removed() = unresolved_name",
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    assert!(result
        .value
        .expect("repeated cfg fixture")
        .functions
        .is_empty());
}

#[test]
fn excluded_name_diagnostic_uses_the_reference_and_failed_attribute() {
    let source = r#"@cfg(target_family: "unix")
@cfg(capability: "net.connect")
fn selected() = ignored_inside_excluded_body

fn main() -> int = selected()
"#;
    let parsed = parse_with_cfg(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let violation = &report.violations[0];
    assert_eq!(violation.code, "language.cfg.excluded_name");
    let span = violation.span.unwrap();
    assert_eq!(&source[span.start as usize..span.end as usize], "selected");
    let note = &violation.notes[0];
    let span = note.span.unwrap();
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        r#"@cfg(capability: "net.connect")"#
    );
    assert!(note.message.contains("ビルド時の採用"));
}

#[test]
fn excluded_names_follow_lexical_visibility_and_leave_live_bindings_intact() {
    let source = r#"@cfg(feature: "disabled")
fn chosen() = 0

@cfg(feature: "enabled")
fn chosen() = 42

@cfg(feature: "disabled")
const fallback: int = missing_initializer

fn with_local_binding() -> int {
  let fallback = 7
  fallback
}

fn use_excluded() -> int = fallback
fn unrelated() -> int = unknown_name
fn main() -> int = chosen() + with_local_binding()
"#;
    let parsed = parse_with_cfg(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    let id_for = |name: &str| -> &str {
        let start = source.find(name).unwrap() as u32;
        report
            .violations
            .iter()
            .find_map(|violation| {
                (violation.span.is_some_and(|span| span.start == start)).then_some(violation.code)
            })
            .unwrap()
    };
    assert_eq!(
        id_for("fallback\nfn unrelated"),
        "language.cfg.excluded_name"
    );
    assert_eq!(
        id_for("unknown_name\nfn main"),
        "language.scope.unresolved_ident"
    );
    assert!(report
        .violations
        .iter()
        .all(|violation| !violation.message.contains("chosen")));
}

#[test]
fn excluded_type_is_reported_once_at_the_annotation() {
    let source = "@cfg(feature: \"disabled\")\ntype Removed = int\n\nfn identity(value: Removed) -> int = 0\n";
    let parsed = parse_with_cfg(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let diagnostic = &report.violations[0];
    assert_eq!(diagnostic.code, "language.cfg.excluded_name");
    let reference = diagnostic.span.unwrap();
    assert_eq!(reference.start as usize, source.rfind("Removed").unwrap());
    assert_eq!(diagnostic.notes[0].span.unwrap().start, 0);
}

#[test]
fn excluded_effect_operation_points_to_its_attribute() {
    let source = r#"@cfg(feature: "disabled")
effect Counter : io {
  operation next : Unit -> int
}

fn main() -> int !{} = perform Counter.next(())
"#;
    let parsed = parse_with_cfg(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let diagnostic = &report.violations[0];
    assert_eq!(diagnostic.code, "language.cfg.excluded_name");
    let span = diagnostic.span.unwrap();
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        "Counter.next"
    );
    let span = diagnostic.notes[0].span.unwrap();
    assert_eq!(
        &source[span.start as usize..span.end as usize],
        r#"@cfg(feature: "disabled")"#
    );
}

#[test]
fn excluded_effect_operation_does_not_mask_live_or_unknown_operations() {
    let source = r#"@cfg(feature: "disabled")
effect Removed : io {
  operation next : Unit -> int
}

@cfg(feature: "disabled")
effect Counter : io {
  operation next : Unit -> int
}

effect Counter : io {
  operation next : Unit -> int
}

fn live() -> int = perform Counter.next(())
fn unknown() -> int = perform Removed.typo(())
"#;
    let parsed = parse_with_cfg(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let config = TypecheckConfig::builder()
        .experimental_effects(true)
        .build();
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &config);
    assert!(
        report
            .violations
            .iter()
            .all(|issue| issue.code != "language.cfg.excluded_name"),
        "{:?}",
        report.violations
    );
    assert!(
        report.violations.iter().any(|issue| {
            issue.code == "effects.declaration.metadata_invalid" && issue.message.contains("typo")
        }),
        "{:?}",
        report.violations
    );
}

#[test]
fn excluded_active_pattern_does_not_make_the_fallback_unreachable() {
    let source = r#"@cfg(feature: "disabled")
pattern (|Selected|)(n: int) = n

fn main() -> int {
  match 1 with
  | (|Selected|) selected -> selected
  | _ -> 0
}
"#;
    let parsed = parse_with_cfg(source);
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let report = TypecheckDriver::infer_module(parsed.value.as_ref(), &TypecheckConfig::default());
    assert_eq!(report.violations.len(), 1, "{:?}", report.violations);
    let diagnostic = &report.violations[0];
    assert_eq!(diagnostic.code, "language.cfg.excluded_name");
    let span = diagnostic.span.unwrap();
    assert_eq!(span.start as usize, source.rfind("Selected").unwrap());
    assert_eq!(diagnostic.notes[0].span.unwrap().start, 0);
}
