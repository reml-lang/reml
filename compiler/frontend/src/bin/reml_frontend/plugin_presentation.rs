//! Formats human-readable plugin responses and dry-run JSON. Borrows responses and preserves output order and wording.
use reml_runtime::runtime::plugin_contract::{
    PluginDecision, PluginDryRunResponse, PluginInstallResponse, PluginVerificationResult,
    PluginVerifyResponse,
};
use serde_json::{Map, Value};

/// Displays a human-readable plugin install result.
pub(super) fn print_plugin_install_human(response: &PluginInstallResponse) {
    println!("plugin.install: {}", decision_label(response.decision));
    print_plugin_route_and_legacy_human(
        response.source.as_deref(),
        response
            .extensions
            .get("legacy_format")
            .and_then(Value::as_bool),
    );
    if let (Some(bundle_id), Some(bundle_version)) = (
        response.bundle_id.as_deref(),
        response.bundle_version.as_deref(),
    ) {
        println!("  bundle: {bundle_id}@{bundle_version}");
    }
    if let Some(signature_status) = response.signature_status.as_deref() {
        println!("  signature_status: {signature_status}");
    }
    if let Some(integrity_status) = response.integrity_status.as_deref() {
        println!("  integrity_status: {integrity_status}");
    }
    for plugin in &response.installed_plugins {
        println!(
            "plugin.install: {} ({} caps)",
            plugin.plugin_id,
            plugin.capabilities.len()
        );
    }
}

/// Displays a human-readable plugin verify result.
pub(super) fn print_plugin_verification_human(verification: &PluginVerifyResponse) {
    println!("plugin.verify: {}", decision_label(verification.decision));
    print_plugin_route_and_legacy_human(
        verification.source.as_deref(),
        verification
            .extensions
            .get("legacy_format")
            .and_then(Value::as_bool),
    );
    if let (Some(bundle_id), Some(bundle_version)) = (
        verification.bundle_id.as_deref(),
        verification.bundle_version.as_deref(),
    ) {
        println!("  bundle: {bundle_id}@{bundle_version}");
    }
    print_verification_results(verification);
    print_verification_details(verification);
    if verification.source.as_deref() == Some("bundle")
        && verification.integrity_result == PluginVerificationResult::Pass
        && verification.signature_status.as_deref() == Some("unsigned_development")
    {
        println!("  ローカル開発用・ハッシュ一致・署名なし・未有効化");
    }
}

/// Displays a human-readable plugin dry-run result.
pub(super) fn print_plugin_dry_run_human(response: &PluginDryRunResponse) {
    println!("plugin.dry-run: {}", decision_label(response.decision));
    let has_legacy_warning = response
        .warnings
        .iter()
        .any(|warning| warning == "legacy_module_path_normalized");
    print_plugin_route_and_legacy_human(response.source.as_deref(), Some(has_legacy_warning));
    println!(
        "  would_install: {}",
        if response.would_install {
            "true"
        } else {
            "false"
        }
    );
    print_human_list("blocking_reasons", &response.blocking_reasons);
    print_human_list("warnings", &response.warnings);
    for check in &response.checks {
        if let Some(message) = &check.message {
            println!("  {}: {message}", check.name);
        }
    }
    if let Some(planned) = response
        .extensions
        .get("planned_capabilities")
        .and_then(Value::as_object)
    {
        for (plugin, capabilities) in planned {
            let names = capabilities
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            println!("  適用予定の権限 ({plugin}): {}", names.join(", "));
        }
    }
}

pub(super) fn print_plugin_operation_state(extensions: &Map<String, Value>) {
    if let Some(locator) = extensions.get("locator").and_then(Value::as_str) {
        let source = match extensions.get("acquisition").and_then(Value::as_str) {
            Some("local_development") => "ローカル開発用",
            Some("registry_cache") => "レジストリの保存データ",
            _ => "レジストリ",
        };
        println!("  {source}: {locator}");
    }
    if let Some(fetch) = extensions.get("registry.fetch") {
        if let Some(source) = fetch["source_url"].as_str() {
            println!(
                "  配布情報の取得先 {source}、版 {}、有効期限 {} (UNIX秒)",
                fetch["version"], fetch["expires_at_unix"]
            );
        }
        if fetch["cached"].as_bool() == Some(true) {
            let freshness = if fetch["latest_checked"].as_bool() == Some(true) {
                "最新版を確認済み"
            } else {
                "最新版は未確認"
            };
            println!("  署名とハッシュを照合した保存版を使用しました ({freshness})");
        } else if fetch["latest_checked"].as_bool() == Some(false) {
            println!("  上流の最新版は未確認です");
        }
        for switch in fetch["switches"].as_array().into_iter().flatten() {
            println!(
                "  切替前 {}  {}",
                switch["source_url"].as_str().unwrap_or_default(),
                switch["reason"].as_str().unwrap_or_default()
            );
        }
    }
    if extensions.get("activated").and_then(Value::as_bool) == Some(true) {
        println!("  登録済み・有効化済み");
    } else {
        println!("  この操作による登録・有効化なし");
    }
    if let Some(stage) = extensions.get("deployment_stage").and_then(Value::as_str) {
        println!("  導入環境: {stage}");
    }
    if let Some(artifacts) = extensions
        .get("artifact_assessments")
        .and_then(Value::as_array)
    {
        for assessment in artifacts {
            let artifact = &assessment["artifact"];
            let kind = artifact["kind"].as_str().unwrap_or_default();
            let target = artifact["target"].as_str().unwrap_or_default();
            let stage = artifact["stage_requirement"].to_string();
            let signature = assessment["publisher_signature"]
                .as_str()
                .unwrap_or("unverified");
            println!(
                "  {kind} ({target})  選択={}  実行可={}  正式配布可={}  発行元署名={signature}  成熟度の条件={stage}",
                assessment["selected"], assessment["executable"], assessment["distribution_eligible"],
            );
            for reason in assessment["blocking_reasons"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                println!("    {reason}");
            }
        }
    }
}

pub(super) fn print_plugin_dry_run_json(
    response: &PluginDryRunResponse,
) -> Result<(), Box<dyn std::error::Error>> {
    println!("{}", serde_json::to_string_pretty(response)?);
    Ok(())
}

fn print_plugin_route_and_legacy_human(source: Option<&str>, legacy_format: Option<bool>) {
    if let Some(source) = source {
        println!("  source: {source}");
    }
    if legacy_format == Some(true) {
        println!("  legacy_format: true");
        println!("  warning: module_path 互換入力を runtime_artifacts[] へ正規化しました");
    }
}

fn decision_label(decision: PluginDecision) -> &'static str {
    match decision {
        PluginDecision::Allow => "allow",
        PluginDecision::Deny => "deny",
    }
}

fn verification_result_label(result: PluginVerificationResult) -> &'static str {
    match result {
        PluginVerificationResult::Pass => "pass",
        PluginVerificationResult::Warn => "warn",
        PluginVerificationResult::Fail => "fail",
        PluginVerificationResult::NotApplicable => "not_applicable",
    }
}

fn print_verification_results(verification: &PluginVerifyResponse) {
    println!(
        "  integrity_result: {}",
        verification_result_label(verification.integrity_result)
    );
    println!(
        "  signature_result: {}",
        verification_result_label(verification.signature_result)
    );
    println!(
        "  capability_result: {}",
        verification_result_label(verification.capability_result)
    );
    println!(
        "  sandbox_result: {}",
        verification_result_label(verification.sandbox_result)
    );
}

fn print_verification_details(verification: &PluginVerifyResponse) {
    if let Some(signature_status) = verification.signature_status.as_deref() {
        println!("  signature_status: {signature_status}");
    }
    if let Some(integrity_status) = verification.integrity_status.as_deref() {
        println!("  integrity_status: {integrity_status}");
    }
    if let Some(bundle_hash) = &verification.bundle_hash {
        println!("  bundle_hash: {bundle_hash}");
    }
    print_human_list("manifests", &verification.manifest_paths);
}

fn print_human_list(label: &str, entries: &[String]) {
    if entries.is_empty() {
        println!("  {label}: (none)");
    } else {
        println!("  {label}:");
        for entry in entries {
            println!("    - {entry}");
        }
    }
}
