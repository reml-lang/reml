use reml_runtime::{
    cli::{arg, build, builder, command, flag, parse, CliEntry, CliErrorKind},
    config::{
        resolve_compat, CompatibilityLayer, ConfigCompatibility, ConfigFormat, ConfigSource,
        NumberCompatibility, ResolveCompatOptions, TrailingCommaMode,
    },
    stage::StageId,
};

#[test]
fn config_mode_preserves_its_closed_variants_and_stable_representation() {
    for (value, expected) in [
        (NumberCompatibility::Strict, "strict"),
        (NumberCompatibility::AllowLeadingPlus, "allow_leading_plus"),
        (NumberCompatibility::AllowHexFloat, "allow_hex_float"),
    ] {
        assert_eq!(serde_json::to_value(value).unwrap(), expected);
    }
    for (value, expected) in [
        (TrailingCommaMode::Forbid, "forbid"),
        (TrailingCommaMode::Arrays, "arrays"),
        (TrailingCommaMode::Objects, "objects"),
        (TrailingCommaMode::ArraysAndObjects, "arrays_and_objects"),
    ] {
        assert_eq!(serde_json::to_value(value).unwrap(), expected);
    }
}

#[test]
fn resolve_options_and_results_preserve_nested_owners_and_priority() {
    let mut cli_compatibility = ConfigCompatibility::strict_json();
    cli_compatibility.number = NumberCompatibility::AllowHexFloat;
    let options = ResolveCompatOptions {
        format: ConfigFormat::Json,
        stage: StageId::Stable,
        cli: Some(CompatibilityLayer::new(
            cli_compatibility,
            Some("cli-owner".into()),
        )),
        env: Some(CompatibilityLayer::new(
            ConfigCompatibility::relaxed_json(),
            Some("env-owner".into()),
        )),
        manifest: None,
    };
    let copied = options.clone();
    drop(options);
    let resolved = resolve_compat(copied);
    assert_eq!(resolved.public_source(), ConfigSource::Cli);
    assert_eq!(resolved.profile_label.as_deref(), Some("cli-owner"));
    assert_eq!(
        resolved.compatibility.number,
        NumberCompatibility::AllowHexFloat
    );

    let copied = resolved.clone();
    drop(resolved);
    assert_eq!(copied.public_source(), ConfigSource::Cli);
    assert_eq!(
        copied.compatibility.number,
        NumberCompatibility::AllowHexFloat
    );
}

#[test]
fn cli_builder_and_entry_independently_own_nested_specs() {
    let child = build(arg(builder(), "path", "input path"));
    let child_copy = child.clone();
    let root_builder = command(flag(builder(), "verbose", "details"), "run", "run", child);
    let builder_copy = root_builder.clone();
    drop(root_builder);
    let root = build(builder_copy);

    assert!(matches!(root.entries[0], CliEntry::Flag { .. }));
    assert!(matches!(root.entries[1], CliEntry::Command { .. }));
    drop(child_copy);
    let values = parse(root, vec!["run".into(), "main.reml".into()]).expect("nested parse");
    assert_eq!(values.command.as_deref(), Some("run"));
    assert_eq!(
        values.args.get("path").map(String::as_str),
        Some("main.reml")
    );
}

#[test]
fn cli_parse_failure_preserves_owned_error_details() {
    let spec = build(flag(arg(builder(), "path", "input"), "verbose", "details"));
    let error = parse(spec.clone(), vec!["--unknown".into()]).expect_err("unknown flag");
    assert_eq!(error.kind, CliErrorKind::UnknownFlag);
    assert!(!error.message.is_empty());
    assert!(error.hint.is_some());
    drop(spec);

    let copied = error.clone();
    drop(error);
    assert_eq!(copied.kind, CliErrorKind::UnknownFlag);
    assert!(!copied.message.is_empty());
}
