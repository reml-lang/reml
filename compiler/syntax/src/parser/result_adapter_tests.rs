use super::*;

#[test]
fn cfg_adopts_requested_platform_when_it_differs_from_detected_host() {
    let (parsed, _) = crate::parser::ParserDriver::parse_with_options(
        r#"@cfg(all(target_os: "linux", target_family: "unix", target_arch: "x86_64", target_abi: "gnu"))
fn requested() = 42
@cfg(target_os: "macos")
fn detected() = 40"#,
        crate::parser::ParserOptions::default(),
    );
    let config = RunConfig::default().insert_extension(
        "target",
        serde_json::json!({
            "profile_id":"linux-x86_64",
            "triple":"x86_64-unknown-linux-gnu",
            "requested":{"os":"linux","family":"unix","arch":"x86_64","abi":"gnu"},
            "detected":{"os":"macos","family":"unix","arch":"aarch64","triple":"aarch64-apple-darwin"},
        }),
    );
    let result = parse_result_from_module(
        parsed,
        config,
        None,
        SyntaxRecoveryMode::Collect,
        SyntaxRecoveryLimits::default(),
    );
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    let functions = result.value.unwrap().functions;
    assert_eq!(functions.len(), 1);
    assert_eq!(functions[0].name.name, "requested");
    let values = &result.run_config.extension("cfg_provenance").unwrap()["environment"]["values"];
    assert_eq!(values["target_os"], "linux");
    assert_eq!(values["target_family"], "unix");
    assert_eq!(values["target_arch"], "x86_64");
    assert_eq!(values["target_abi"], "gnu");
    assert_eq!(values["triple"], "x86_64-unknown-linux-gnu");
}
