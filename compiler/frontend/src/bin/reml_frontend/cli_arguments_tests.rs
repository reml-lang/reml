//! Tests assembly order, precedence, rejected arguments, and host settings through the argument parser.
use super::parse_args_from_cli;
use crate::cli_state::CliArgs;
use reml_adapter::target;
use reml_frontend::{
    lexer::IdentifierProfile,
    output::cli::OutputFormat,
    parser::LeftRecursionMode,
    typeck::{StageId, TypeRowMode},
};
use std::path::PathBuf;

#[test]
fn parse_args_configuration_assembly_keeps_native_target_and_shared_run_settings() {
    let args = parse_test_args(&[
        "--runtime-capabilities",
        "alpha@beta,beta",
        "--trace",
        "--experimental-effects",
        "fixture.reml",
    ])
    .expect("設定組立");
    let inferred = target::infer_target_from_env().expect("host target推論");
    let native = args
        .typecheck_config
        .native_target
        .as_ref()
        .expect("native target");
    assert_eq!(native.triple, inferred.profile.triple);
    assert_eq!(native.os, inferred.profile.os);
    assert_eq!(native.family, inferred.profile.family);
    assert_eq!(native.arch, inferred.profile.arch);
    assert_eq!(args.target_cfg_extension, inferred.cfg_extension(0));
    assert_eq!(
        args.run_config.config.extension("target"),
        Some(&inferred.inferred_payload())
    );
    assert!(args.typecheck_config.trace_enabled && args.typecheck_config.experimental_effects);
    assert_eq!(
        serde_json::to_value(&args.typecheck_config.runtime_capabilities).unwrap(),
        serde_json::to_value(&args.runtime_capabilities).unwrap()
    );
    assert!(
        args.typecheck_config.recover.emit_expected_tokens
            && args.typecheck_config.recover.emit_context
    );
    assert_eq!(args.typecheck_config.recover.max_suggestions, 3);
}

#[test]
fn parse_args_source_inputs_keep_module_order_label_override_and_audit_occurrences() {
    let raw = [
        "--source-label",
        "old",
        "--source-label",
        "日本😀",
        "--source-module",
        "first.reml",
        "--source-module",
        "fixture.reml",
        "fixture.reml",
    ];
    let args = parse_test_args(&raw).expect("source入力");
    assert_eq!(args.input, PathBuf::from("fixture.reml"));
    assert_eq!(args.source_label.as_deref(), Some("日本😀"));
    assert_eq!(
        args.source_modules,
        [PathBuf::from("first.reml"), PathBuf::from("fixture.reml")]
    );
    let expected: Vec<String> = raw
        .iter()
        .map(|value| {
            if *value == "fixture.reml" {
                "日本😀".to_owned()
            } else {
                (*value).to_owned()
            }
        })
        .collect();
    assert_eq!(args.raw_args, expected);
    let unlabelled =
        parse_test_args(&["--source-module", "first.reml", "fixture.reml"]).expect("表示名無し");
    assert_eq!(
        unlabelled.raw_args,
        ["--source-module", "first.reml", "fixture.reml"]
    );
    assert_eq!(
        parse_test_args(&["first.reml", "second.reml"])
            .err()
            .as_deref(),
        Some("入力ファイルは 1 つのみ指定できます")
    );
}

#[test]
fn parse_args_host_inputs_keep_last_paths_and_ordered_capability_replacement() {
    let temp = tempfile::tempdir().expect("host入力領域");
    let config = temp.path().join("config-日本😀.json");
    let manifest = temp.path().join("reml-日本😀.toml");
    std::fs::write(&config, "{}").expect("config保存");
    std::fs::write(
        &manifest,
        "[project]\nname = \"host-inputs\"\nversion = \"0.1.0\"\nstage = \"beta\"\n",
    )
    .expect("manifest保存");
    let args = parse_test_args(&[
        "--config",
        "unused-first.json",
        "--config",
        config.to_str().unwrap(),
        "--manifest",
        "unused-first.toml",
        "--manifest",
        manifest.to_str().unwrap(),
        "--runtime-capabilities",
        " alpha@beta, beta, , ",
        "--runtime-capabilities",
        "alpha@experimental,, gamma, 日本😀",
        "fixture.reml",
    ])
    .expect("host引数の最後指定/空entry");
    assert_eq!(args.config_path.as_ref(), Some(&config));
    assert_eq!(
        args.manifest
            .as_ref()
            .and_then(|config| config.as_manifest().manifest_path()),
        Some(&manifest)
    );
    let ids: Vec<_> = args
        .runtime_capabilities
        .iter()
        .map(|cap| cap.id().as_str())
        .collect();
    assert_eq!(ids, ["beta", "alpha", "gamma", "日本😀"]);
    assert_eq!(
        args.runtime_capabilities[1].stage(),
        &StageId::experimental()
    );
    assert_eq!(
        args.run_config.config.extension("config").unwrap()["manifest"]["project"]["name"],
        "host-inputs"
    );
}

#[test]
fn parse_args_manifest_settings_apply_payload_and_keep_load_rejection() {
    let temp = tempfile::tempdir().expect("manifest設定領域");
    let path = temp.path().join("reml.toml");
    std::fs::write(
        &path,
        "[project]\nname = \"settings-test\"\nversion = \"0.1.0\"\nstage = \"beta\"\n",
    )
    .expect("manifest保存");
    let args = parse_test_args(&["--manifest", path.to_str().unwrap(), "fixture.reml"])
        .expect("manifest適用");
    let config = args
        .run_config
        .config
        .extension("config")
        .expect("config拡張");
    assert_eq!(config["manifest"]["project"]["name"], "settings-test");
    std::fs::write(&path, "[").expect("拒否fixture");
    let error = parse_test_args(&["--manifest", path.to_str().unwrap(), "fixture.reml"])
        .err()
        .expect("manifest拒否");
    assert!(error.contains(path.to_str().unwrap()));
}

#[test]
fn parse_args_lsp_settings_apply_only_selected_formats_and_respect_explicit_flags() {
    struct Restore(Option<std::ffi::OsString>);
    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(value) = self.0.take() {
                std::env::set_var("REML_LSP_CONFIG_PATH", value);
            } else {
                std::env::remove_var("REML_LSP_CONFIG_PATH");
            }
        }
    }
    let _restore = Restore(std::env::var_os("REML_LSP_CONFIG_PATH"));
    let temp = tempfile::tempdir().expect("LSP設定領域");
    let path = temp.path().join("lsp.json");
    std::fs::write(&path, r#"{"trace":true,"mergeWarnings":true,"packrat":false,"requireEof":true,"leftRecursion":"on","experimentalEffects":true}"#)
        .expect("LSP設定保存");
    std::env::set_var("REML_LSP_CONFIG_PATH", &path);
    let json = parse_test_args(&["--output", "json", "fixture.reml"]).expect("非LSP形式");
    assert!(!json.run_config.trace && json.run_config.packrat);
    for format in ["lsp", "lsp-derive"] {
        let args = parse_test_args(&["--output", format, "fixture.reml"]).expect("LSP適用");
        assert!(args.run_config.trace && args.run_config.merge_warnings);
        assert!(!args.run_config.packrat && args.run_config.require_eof);
        assert!(matches!(
            args.run_config.left_recursion,
            LeftRecursionMode::On
        ));
        assert!(args.run_config.experimental_effects);
        let explicit = parse_test_args(&[
            "--output",
            format,
            "--no-trace",
            "--no-merge-warnings",
            "--no-experimental-effects",
            "fixture.reml",
        ])
        .expect("明示指定優先");
        assert!(!explicit.run_config.trace && !explicit.run_config.merge_warnings);
        assert!(!explicit.run_config.experimental_effects);
    }
}

#[test]
fn parse_args_workspace_settings_preserve_nested_updates_capability_order_and_relative_debug() {
    let temp = tempfile::tempdir().expect("workspace設定領域");
    let path = temp.path().join("settings.json");
    std::fs::write(&path, r#"{
        "parser": {
            "require_eof":false,"ack_experimental_diagnostics":true,"left_recursion":"on",
            "stream":{"enabled":true,"resume_hint":"日本😀","checkpoint":"checkpoint",
                "demand_min_bytes":0,"demand_preferred_bytes":18446744073709551615,
                "chunk_size":3,"flow_policy":"bounded","flow_max_lag":4},
            "extensions":{"lex":{"identifier_profile":"unicode","identifier_locale":"ja-JP","custom_key":"日本😀"}}
        },
        "effects":{"experimental_effects":true,"type_row_mode":"strict","runtime_capabilities":["alpha@beta","beta"]},
        "runtime_capabilities":[{"id":"alpha","stage":"experimental"},"gamma"],
        "typecheck":{"emit_typeck_debug":"debug/out.json","emit_debug_path":"ignored.json"}
    }"#).expect("workspace保存");
    let args = parse_test_args(&["--config", path.to_str().unwrap(), "fixture.reml"])
        .expect("workspace適用");
    assert!(!args.run_config.require_eof);
    assert!(args.run_config.ack_experimental_diagnostics && args.run_config.experimental_effects);
    assert!(matches!(
        args.run_config.left_recursion,
        LeftRecursionMode::On
    ));
    assert!(matches!(
        args.run_config.lex_identifier_profile,
        IdentifierProfile::Unicode
    ));
    assert!(args.run_config.lex_identifier_locale.is_some());
    assert_eq!(
        args.run_config.config.extension("lex").unwrap()["custom_key"],
        "日本😀"
    );
    assert!(args.stream_config.enabled);
    assert_eq!(args.stream_config.resume_hint.as_deref(), Some("日本😀"));
    assert_eq!(args.stream_config.checkpoint.as_deref(), Some("checkpoint"));
    assert_eq!(args.stream_config.demand_min_bytes, Some(0));
    assert_eq!(args.stream_config.demand_preferred_bytes, Some(u64::MAX));
    assert_eq!(args.stream_config.chunk_size, Some(3));
    assert_eq!(args.stream_config.flow_policy.as_deref(), Some("bounded"));
    assert_eq!(args.stream_config.flow_max_lag, Some(4));
    let ids: Vec<_> = args
        .runtime_capabilities
        .iter()
        .map(|cap| cap.id().as_str())
        .collect();
    assert_eq!(ids, ["beta", "alpha", "gamma"]);
    assert_eq!(
        args.runtime_capabilities[1].stage(),
        &StageId::experimental()
    );
    assert_eq!(
        args.emit_typeck_debug,
        Some(temp.path().join("debug/out.json"))
    );
    let overridden = parse_test_args(&[
        "--config",
        path.to_str().unwrap(),
        "--emit-typeck-debug",
        "explicit.json",
        "fixture.reml",
    ])
    .expect("出力先の明示指定");
    assert_eq!(
        overridden.emit_typeck_debug,
        Some(PathBuf::from("explicit.json"))
    );
}

#[test]
fn parse_args_execution_control_keeps_defaults_order_harness_and_lsp_validation() {
    let defaults = parse_test_args(&["fixture.reml"]).expect("既定実行");
    assert!(defaults.runtime_phase_enabled);
    assert!(defaults.test_harness.is_none());
    let args = parse_test_args(&[
        "--runtime-phase",
        "off",
        "--no-runtime-phase",
        "--runtime-phase",
        "on",
        "--test-harness",
        "old",
        "--test-harness",
        "日本😀",
        "fixture.reml",
    ])
    .expect("実行制御の上書き");
    assert!(args.runtime_phase_enabled);
    assert_eq!(args.test_harness.as_deref(), Some("日本😀"));
    assert!(
        !parse_test_args(&[
            "--runtime-phase",
            "on",
            "--no-runtime-phase",
            "fixture.reml"
        ])
        .expect("最後の無効指定")
        .runtime_phase_enabled
    );
    let args = parse_test_args(&["--stdio", "--lsp", "--no-runtime-phase"]).expect("LSP入力の既定");
    assert!(args.lsp_mode && args.lsp_stdio);
    assert_eq!(args.input, PathBuf::from("<lsp-stdio>"));
    let error = parse_test_args(&["--lsp", "--source-label", "label", "fixture.reml"])
        .err()
        .expect("LSP併用条件");
    assert_eq!(error, "--lsp を指定する場合は --stdio を併用してください");
}

#[test]
fn parse_args_output_options_keep_flags_format_alias_and_telemetry_order() {
    let args = parse_test_args(&[
        "--emit-effects",
        "--emit-diagnostics",
        "--emit-audit-log",
        "--show-stage-context",
        "--diagnostics-stream",
        "--fail-on-warning",
        "--output",
        "human",
        "--format",
        "json",
        "--emit-telemetry",
        "constraint_graph=日本😀.json",
        "--emit-telemetry",
        "constraint_graph",
        "fixture.reml",
    ])
    .expect("出力制御");
    assert!(args.emit_effects && args.emit_diagnostics && args.emit_audit);
    assert!(args.show_stage_context && args.diagnostics_stream && args.fail_on_warning);
    assert!(matches!(args.output_format, OutputFormat::Json));
    assert_eq!(args.telemetry_requests.len(), 2);
    assert_eq!(args.telemetry_requests[0].label(), "constraint_graph");
    assert_eq!(
        args.telemetry_requests[0].destination,
        Some(PathBuf::from("日本😀.json"))
    );
    assert!(args.telemetry_requests[1].destination.is_none());
}

#[test]
fn parse_args_dualwrite_keeps_overrides_pair_validation_and_root_without_labels() {
    let args = parse_test_args(&[
        "--dualwrite-run-label",
        "old",
        "--dualwrite-run-label",
        "last",
        "--dualwrite-case-label",
        "日本😀",
        "--dualwrite-root",
        "out",
        "fixture.reml",
    ])
    .expect("dualwrite設定");
    let options = args.dualwrite.expect("ラベルpair");
    assert_eq!(options.run_label, "last");
    assert_eq!(options.case_label, "日本😀");
    assert_eq!(options.root, Some(PathBuf::from("out")));
    let args = parse_test_args(&["--dualwrite-root", "unused", "fixture.reml"])
        .expect("root単独の既存条件");
    assert!(args.dualwrite.is_none());
    for label in ["--dualwrite-run-label", "--dualwrite-case-label"] {
        assert_eq!(
            parse_test_args(&[label, "value", "fixture.reml"])
                .err()
                .as_deref(),
            Some("dual-write の run/case ラベルはセットで指定してください")
        );
    }
    assert!(parse_test_args(&["--dualwrite-run-label", "run"])
        .err()
        .unwrap()
        .contains("入力ファイルが指定されていません"));
}

#[test]
fn parse_args_trait_inputs_keep_lock_override_vector_order_and_export_identity() {
    let args = parse_test_args(&[
        "--trait-lock",
        "old",
        "--trait-lock",
        "lock.json",
        "--trait-artifact",
        "first",
        "--trait-artifact",
        "日本😀",
        "--trait-code-artifact",
        "code1",
        "--trait-code-artifact",
        "code2",
        "fixture.reml",
    ])
    .expect("trait入力");
    assert_eq!(args.trait_lock, Some(PathBuf::from("lock.json")));
    assert_eq!(
        args.trait_artifacts,
        vec![PathBuf::from("first"), PathBuf::from("日本😀")]
    );
    assert_eq!(
        args.trait_code_artifacts,
        vec![PathBuf::from("code1"), PathBuf::from("code2")]
    );
    let args = parse_test_args(&[
        "--emit-trait-artifact",
        "trait.json",
        "--emit-trait-code-artifact",
        "code.json",
        "--package-identity",
        "identity.json",
        "fixture.reml",
    ])
    .expect("export組合せ");
    assert_eq!(args.package_identity, Some(PathBuf::from("identity.json")));
}

#[test]
fn parse_args_trait_export_rejections_keep_required_combinations_and_priority() {
    let cases: &[(&[&str], &str)] = &[
        (
            &["--trait-artifact", "a", "--trait-code-artifact", "b"],
            "--trait-artifact は --trait-lock と併用してください",
        ),
        (
            &["--trait-code-artifact", "a"],
            "--trait-code-artifact は --trait-lock と併用してください",
        ),
        (
            &["--lsp", "--stdio", "--trait-lock", "lock"],
            "package trait artifact 入力は --lsp --stdio では指定できません",
        ),
        (
            &["--package-identity", "id", "fixture.reml"],
            "--emit-trait-artifact と --package-identity はセットで指定してください",
        ),
        (
            &["--emit-trait-code-artifact", "code", "fixture.reml"],
            "--emit-trait-code-artifact は --emit-trait-artifact と併用してください",
        ),
    ];
    for (args, message) in cases {
        assert_eq!(parse_test_args(args).err().as_deref(), Some(*message));
    }
}

#[test]
fn parse_args_typecheck_options_keep_stage_order_recovery_and_profile() {
    let args = parse_test_args(&[
        "--type-row-mode",
        "metadata",
        "--type-row-mode",
        "dual",
        "--effect-stage-runtime",
        "stable",
        "--effect-stage-capability",
        "experimental",
        "--effect-stage",
        "beta",
        "--recover-expected-tokens",
        "off",
        "--recover-context",
        "off",
        "--recover-max-suggestions",
        "0",
        "--build-profile",
        "production",
        "fixture.reml",
    ])
    .expect("型検査設定");
    let config = args.typecheck_config;
    assert_eq!(config.type_row_mode, TypeRowMode::DualWrite);
    assert_eq!(config.effect_context.runtime.label(), "beta");
    assert_eq!(config.effect_context.capability.label(), "beta");
    assert!(
        config.effect_context.runtime.is_exact() && config.effect_context.capability.is_exact()
    );
    assert!(!config.recover.emit_expected_tokens && !config.recover.emit_context);
    assert_eq!(config.recover.max_suggestions, 0);
    assert!(config.production_lints);
    let args = parse_test_args(&[
        "--effect-stage",
        "beta",
        "--effect-stage-runtime",
        "stable",
        "--effect-stage-capability",
        "experimental",
        "--build-profile",
        "production",
        "--build-profile",
        "test",
        "fixture.reml",
    ])
    .expect("後続指定");
    assert_eq!(
        args.typecheck_config.effect_context.runtime.label(),
        "at_least:stable"
    );
    assert_eq!(
        args.typecheck_config.effect_context.capability.label(),
        "at_least:experimental"
    );
    assert!(!args.typecheck_config.production_lints);
}

#[test]
fn parse_args_artifact_paths_keep_each_destination_and_mir_alias_override() {
    let args = parse_test_args(&[
        "--emit-parse-debug",
        "parse.json",
        "--emit-ast",
        "ast.json",
        "--emit-typed-ast",
        "typed.json",
        "--emit-mir",
        "old.json",
        "--debug-mir",
        "mir.json",
        "--emit-trait-artifact",
        "trait.json",
        "--emit-trait-code-artifact",
        "trait-code.json",
        "--package-identity",
        "identity.json",
        "--emit-constraints",
        "constraints.json",
        "--emit-typeck-debug",
        "typeck.json",
        "--emit-effects-metrics",
        "metrics.json",
        "--emit-impl-registry",
        "impl.json",
        "--emit-tokens",
        "日本😀.json",
        "--trace-output",
        "trace.json",
        "fixture.reml",
    ])
    .expect("成果物出力先");
    for (actual, expected) in [
        (args.parse_debug_output, "parse.json"),
        (args.emit_ast, "ast.json"),
        (args.emit_typed_ast, "typed.json"),
        (args.emit_mir, "mir.json"),
        (args.emit_trait_artifact, "trait.json"),
        (args.emit_trait_code_artifact, "trait-code.json"),
        (args.emit_constraints, "constraints.json"),
        (args.emit_typeck_debug, "typeck.json"),
        (args.emit_effects_metrics, "metrics.json"),
        (args.emit_impl_registry, "impl.json"),
        (args.emit_tokens, "日本😀.json"),
        (args.trace_output, "trace.json"),
    ] {
        assert_eq!(actual, Some(PathBuf::from(expected)));
    }
}

#[test]
fn parse_args_stream_settings_keep_values_bounds_and_boolean_override() {
    let args = parse_test_args(&[
        "--streaming",
        "--stream-resume-hint",
        "日本😀",
        "--stream-flow-policy",
        "bounded",
        "--stream-flow-max-lag",
        "18446744073709551615",
        "--stream-demand-min-bytes",
        "0",
        "--stream-demand-preferred-bytes",
        "4096",
        "--stream-checkpoint",
        "復帰点",
        "fixture.reml",
    ])
    .expect("stream設定");
    let settings = args.stream_config;
    assert!(settings.enabled);
    assert_eq!(settings.resume_hint.as_deref(), Some("日本😀"));
    assert_eq!(settings.flow_policy.as_deref(), Some("bounded"));
    assert_eq!(settings.flow_max_lag, Some(u64::MAX));
    assert_eq!(settings.demand_min_bytes, Some(0));
    assert_eq!(settings.demand_preferred_bytes, Some(4096));
    assert_eq!(settings.checkpoint.as_deref(), Some("復帰点"));
    let args = parse_test_args(&["--streaming", "--no-streaming", "fixture.reml"])
        .expect("streamの後勝ち");
    assert!(!args.stream_config.enabled);
}

#[test]
fn parse_args_run_settings_keep_ordered_boolean_and_value_updates() {
    let args = parse_test_args(&[
        "--trace",
        "--no-trace",
        "--merge-warnings",
        "--no-merge-warnings",
        "--packrat",
        "--no-packrat",
        "--require-eof",
        "--no-require-eof",
        "--legacy-result",
        "--no-legacy-result",
        "--allow-top-level-expr",
        "--no-allow-top-level-expr",
        "--experimental-effects",
        "--no-experimental-effects",
        "--ack-experimental-diagnostics",
        "--no-ack-experimental-diagnostics",
        "--left-recursion",
        "on",
        "--lex-profile",
        "ascii",
        "--lex-locale",
        "en-US",
        "fixture.reml",
    ])
    .expect("実行設定の上書き");
    let settings = args.run_config;
    assert!(!settings.trace && !settings.merge_warnings && !settings.packrat);
    assert!(!settings.require_eof && !settings.legacy_result && !settings.allow_top_level_expr);
    assert!(!settings.experimental_effects && !settings.ack_experimental_diagnostics);
    assert_eq!(settings.left_recursion, LeftRecursionMode::On);
    assert_eq!(
        settings.lex_identifier_profile,
        IdentifierProfile::AsciiCompat
    );
    assert!(settings.lex_identifier_locale.is_some());
}

#[test]
fn parse_args_run_settings_keep_workspace_precedence_and_explicit_flags() {
    let temp = tempfile::tempdir().expect("設定領域");
    let path = temp.path().join("workspace.json");
    std::fs::write(
        &path,
        r#"{
        "parser": {"trace":true,"merge_warnings":true,"allow_top_level_expr":true,"packrat":true},
        "effects": {"experimental_effects":true}
    }"#,
    )
    .expect("設定保存");
    let args = parse_test_args(&[
        "--config",
        path.to_str().unwrap(),
        "--no-trace",
        "--no-merge-warnings",
        "--no-allow-top-level-expr",
        "--no-packrat",
        "--no-experimental-effects",
        "fixture.reml",
    ])
    .expect("既存の設定優先順");
    assert!(!args.run_config.trace && !args.run_config.merge_warnings);
    assert!(!args.run_config.allow_top_level_expr);
    // These two assertions pin the behavior that workspace settings loaded later take precedence.
    assert!(args.run_config.packrat && args.run_config.experimental_effects);
}

/// Parses CLI arguments and returns the error message as a string for tests.
fn parse_test_args(raw: &[&str]) -> Result<CliArgs, String> {
    parse_args_from_cli(
        "reml_frontend".to_string(),
        raw.iter().map(|arg| (*arg).to_string()).collect(),
    )
    .map_err(|err| err.to_string())
}

#[test]
fn parse_args_rejects_unknown_option() {
    let err = match parse_test_args(&[
        "--unknown",
        "libraries/std/diagnostics/tests/examples/pipeline_success.reml",
    ]) {
        Ok(_) => panic!("未知オプションはエラーになるべき"),
        Err(err) => err,
    };
    assert!(err.contains("未知のオプション: --unknown"), "actual: {err}");
}

#[test]
fn parse_args_rejects_missing_input_in_cli_mode() {
    let err = match parse_test_args(&["--output", "json"]) {
        Ok(_) => panic!("入力未指定はエラーになるべき"),
        Err(err) => err,
    };
    assert!(
        err.contains("入力ファイルが指定されていません"),
        "actual: {err}"
    );
}

#[test]
fn parse_args_accepts_batch_source_label() {
    let args = parse_test_args(&[
        "--source-label",
        "<command-line>",
        "libraries/std/diagnostics/tests/examples/pipeline_success.reml",
    ])
    .expect("batch source label should parse");
    assert_eq!(args.source_label.as_deref(), Some("<command-line>"));
    assert!(!args
        .raw_args
        .iter()
        .any(|arg| arg.contains("pipeline_success.reml")));
    assert_eq!(
        args.raw_args.last().map(String::as_str),
        Some("<command-line>")
    );
}

#[test]
fn parse_args_rejects_source_label_in_lsp_mode() {
    let error = parse_test_args(&["--lsp", "--stdio", "--source-label", "scratch"])
        .err()
        .expect("LSP source label should fail");
    assert!(error.contains("batch frontend 専用"), "actual: {error}");
}

#[test]
fn parse_args_rejects_lsp_without_stdio() {
    let err = match parse_test_args(&["--lsp"]) {
        Ok(_) => panic!("--lsp 単独はエラーになるべき"),
        Err(err) => err,
    };
    assert!(
        err.contains("--lsp を指定する場合は --stdio を併用してください"),
        "actual: {err}"
    );
}

#[test]
fn parse_args_rejects_stdio_without_lsp() {
    let err = match parse_test_args(&["--stdio"]) {
        Ok(_) => panic!("--stdio 単独はエラーになるべき"),
        Err(err) => err,
    };
    assert!(
        err.contains("--stdio は --lsp と併用してください"),
        "actual: {err}"
    );
}

#[test]
fn parse_args_rejects_input_with_lsp_stdio_mode() {
    let err = match parse_test_args(&[
        "--lsp",
        "--stdio",
        "libraries/std/diagnostics/tests/examples/pipeline_success.reml",
    ]) {
        Ok(_) => panic!("LSP stdio モードで入力ファイル指定はエラーになるべき"),
        Err(err) => err,
    };
    assert!(
        err.contains("--lsp --stdio では入力ファイルを指定できません"),
        "actual: {err}"
    );
}

#[test]
fn parse_args_enables_fail_on_warning() {
    let args = parse_test_args(&[
        "--fail-on-warning",
        "docs/books/programming/examples/V05/check/must_use_discarded_option.reml",
    ])
    .expect("--fail-on-warning should be accepted");

    assert!(args.fail_on_warning);
}

#[test]
fn lsp_output_preserves_explicit_experimental_effects_flag() {
    let args = parse_test_args(&[
        "--output",
        "lsp",
        "--experimental-effects",
        "docs/books/programming/examples/V05/compile-fail/effect_metadata_invalid.reml",
    ])
    .expect("LSP projection should accept the explicit effects flag");

    assert!(args.typecheck_config.experimental_effects);
    assert!(args.run_config.experimental_effects);
}
