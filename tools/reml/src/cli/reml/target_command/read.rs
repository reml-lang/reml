//! ターゲット定義の読み取りと出力。
use super::super::{command_failed, fail};
use reml_contracts::cli::TargetSelector;
use reml_driver::target_resolver::{
    list_target_profiles, parse_target_selector, profile_workspace, resolve_target_selector,
    TargetResolutionError,
};
use std::path::Path;

pub(super) fn list(workspace: &Path, output: &str) {
    let records = list_target_profiles(&profile_workspace(workspace))
        .unwrap_or_else(|error| report_error(error, output, None));
    if output == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(&records).expect("target list")
        );
    } else {
        for record in records {
            println!(
                "{}\t{}\t{}",
                record.profile.id,
                record.canonical_target.as_str(),
                record.source
            );
        }
    }
}

pub(super) fn show(
    value: Option<String>,
    target_json: Option<String>,
    workspace: &Path,
    output: &str,
) {
    if value.is_none() && target_json.is_none() {
        fail("target.id.missing".into());
    }
    let selector = parse_target_selector(value.as_deref(), target_json.as_deref())
        .unwrap_or_else(|error| report_error(error, output, None));
    let resolved = resolve_target_selector(&selector, &profile_workspace(workspace))
        .unwrap_or_else(|error| report_error(error, output, Some(&selector)));
    if output == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(&resolved).expect("target resolution")
        );
    } else {
        let requested = match &selector {
            TargetSelector::Canonical(target) => target.as_str(),
            TargetSelector::NamedProfile(id) | TargetSelector::TargetJson(id) => id,
        };
        println!(
            "{}\t{}\t{}",
            requested,
            resolved.canonical_target.as_str(),
            resolved.source
        );
    }
}

pub(super) fn validate(value: Option<String>, workspace: &Path, output: &str) {
    let path = value.unwrap_or_else(|| fail("target.path.missing".into()));
    let selector = TargetSelector::TargetJson(path);
    let resolved = resolve_target_selector(&selector, workspace)
        .unwrap_or_else(|error| report_error(error, output, Some(&selector)));
    if output == "json" {
        let mut result = serde_json::to_value(&resolved).expect("target resolution");
        result["valid"] = true.into();
        println!("{}", result);
    } else {
        println!("valid {}", resolved.source);
    }
}

fn report_error(
    error: TargetResolutionError,
    output: &str,
    selector: Option<&TargetSelector>,
) -> ! {
    if output == "json" {
        let diagnostic = error.diagnostic("target_resolution", selector);
        println!(
            "{}",
            serde_json::json!({ "valid": false, "diagnostics": [diagnostic] })
        );
        std::process::exit(1);
    }
    command_failed(error.to_string())
}
