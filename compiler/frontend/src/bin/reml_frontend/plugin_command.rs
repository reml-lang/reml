//! Dispatches plugin actions. Each action owns its input, request, and response.
use super::cli_entry::validate_public_cli_protocol;
use super::plugin_arguments::{parse_plugin_command_input, resolve_plugin_command_source};
use super::plugin_audit_output::emit_plugin_audit_events;
use super::plugin_audit_output::emit_reserved_plugin_flag_notice;
use super::plugin_errors::format_plugin_error;
use super::plugin_errors::format_plugin_input_error;
use super::plugin_executor::{
    run_plugin_dry_run_action, run_plugin_install_action, run_plugin_verify_action,
};
use super::plugin_install_cache::build_plugin_install_cache_entries;
use super::plugin_models::{PluginCommandInput, PluginInputRoute};
use super::plugin_presentation::print_plugin_dry_run_human;
use super::plugin_presentation::print_plugin_dry_run_json;
use super::plugin_presentation::print_plugin_install_human;
use super::plugin_presentation::print_plugin_operation_state;
use super::plugin_presentation::print_plugin_verification_human;
use super::plugin_request::build_plugin_action_request;
use reml_frontend::output::cli::OutputFormat;
use reml_runtime::config::record_plugin_install_entries_for_current_project;
use reml_runtime::runtime::plugin_contract::{
    PluginActionKind, PluginDecision, PluginDryRunResponse,
};
use serde_json::{json, Map, Value};
use std::env;

/// Detects and handles the plugin subcommand.
pub(super) fn try_run_plugin_command() -> Result<bool, Box<dyn std::error::Error>> {
    let mut argv = env::args();
    let _program_name = argv.next();
    let args: Vec<String> = argv.collect();
    if args.first().map(|arg| arg.as_str()) != Some("plugin") {
        return Ok(false);
    }
    validate_public_cli_protocol()?;
    let mut iter = args.iter().skip(1);
    let subcommand = iter.next().ok_or(
        "plugin には install|verify|dry-run を指定してください（依存追加は `reml add` を使用）",
    )?;
    let action = match subcommand.as_str() {
        "install" => PluginActionKind::Install,
        "verify" => PluginActionKind::Verify,
        "dry-run" => PluginActionKind::DryRun,
        "add" => return Err(
            "plugin add は未サポートです。依存追加は `reml add <package>` を使用してください".into(),
        ),
        other => return Err(format!(
            "plugin {other} は未サポートです（依存追加は `reml add`、導入判定は `reml plugin install`）"
        )
        .into()),
    };
    let (mut input, fixture_path) = parse_plugin_command_input(subcommand, iter)
        .map_err(|err| format_plugin_input_error(subcommand, &err.to_string()))?;
    emit_reserved_plugin_flag_notice(input.legacy_module_path);
    if let Err(error) = resolve_plugin_command_source(&mut input, fixture_path.as_deref()) {
        let message = format_plugin_input_error(subcommand, &error.to_string());
        if action == PluginActionKind::DryRun {
            print_denied_dry_run(&input, &message)?;
        }
        return Err(message.into());
    }
    match action {
        PluginActionKind::Install => run_install_command(input),
        PluginActionKind::Verify => run_verify_command(input),
        PluginActionKind::DryRun => run_dry_run_command(input),
    }
}

fn run_install_command(input: PluginCommandInput) -> Result<bool, Box<dyn std::error::Error>> {
    let output = input.output;
    let request = build_plugin_action_request(PluginActionKind::Install, &input);
    let mut response = match run_plugin_install_action(&request, input.trust_store_path.as_deref())
    {
        Ok(response) => response,
        Err(err) => {
            emit_plugin_audit_events();
            return Err(action_error(&input, &err).into());
        }
    };
    let installed = response.decision == PluginDecision::Allow;
    if installed {
        let cache_entries = build_plugin_install_cache_entries(&request, &response)
            .map_err(|err| format!("runtime.plugin.install_cache_failed: {err}"))?;
        record_plugin_install_entries_for_current_project(cache_entries)
            .map_err(|err| format!("runtime.plugin.install_cache_failed: {err}"))?;
    }
    describe_operation(&mut response.extensions, &input, installed);
    emit_plugin_audit_events();
    match output {
        OutputFormat::Human => {
            print_plugin_install_human(&response);
            print_plugin_operation_state(&response.extensions);
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        _ => {}
    }
    finish_decision(response.decision, &response.extensions)
}

fn run_verify_command(input: PluginCommandInput) -> Result<bool, Box<dyn std::error::Error>> {
    let output = input.output;
    let request = build_plugin_action_request(PluginActionKind::Verify, &input);
    let mut response = match run_plugin_verify_action(&request, input.trust_store_path.as_deref()) {
        Ok(response) => response,
        Err(err) => {
            emit_plugin_audit_events();
            return Err(action_error(&input, &err).into());
        }
    };
    describe_operation(&mut response.extensions, &input, false);
    emit_plugin_audit_events();
    match output {
        OutputFormat::Human => {
            print_plugin_verification_human(&response);
            print_plugin_operation_state(&response.extensions);
        }
        OutputFormat::Json => {
            println!("{}", serde_json::to_string_pretty(&response)?);
        }
        _ => {}
    }
    finish_decision(response.decision, &response.extensions)
}

fn run_dry_run_command(input: PluginCommandInput) -> Result<bool, Box<dyn std::error::Error>> {
    let output = input.output;
    let request = build_plugin_action_request(PluginActionKind::DryRun, &input);
    let mut response = match run_plugin_dry_run_action(&request, input.trust_store_path.as_deref())
    {
        Ok(response) => response,
        Err(err) => {
            emit_plugin_audit_events();
            let message = action_error(&input, &err);
            print_denied_dry_run(&input, &message)?;
            return Err(message.into());
        }
    };
    describe_operation(&mut response.extensions, &input, false);
    emit_plugin_audit_events();
    match output {
        OutputFormat::Human => {
            print_plugin_dry_run_human(&response);
            print_plugin_operation_state(&response.extensions);
        }
        OutputFormat::Json => {
            print_plugin_dry_run_json(&response)?;
        }
        _ => {}
    }
    finish_decision(response.decision, &response.extensions)
}

fn finish_decision(
    decision: PluginDecision,
    extensions: &Map<String, Value>,
) -> Result<bool, Box<dyn std::error::Error>> {
    if decision == PluginDecision::Allow {
        return Ok(true);
    }
    let reasons = extensions
        .get("artifact_blocking_reasons")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>();
    Err(format!(
        "runtime.plugin.artifact_selection_denied: {}",
        reasons.join(", ")
    )
    .into())
}

fn describe_operation(
    extensions: &mut Map<String, Value>,
    input: &PluginCommandInput,
    installed: bool,
) {
    let source = match input.route {
        PluginInputRoute::Bundle => "local_development",
        PluginInputRoute::Registry if input.offline_mode => "registry_cache",
        PluginInputRoute::Registry => "registry",
    };
    extensions.insert("acquisition".into(), json!(source));
    extensions.insert("locator".into(), json!(input.plugin_ref));
    extensions.insert("registered".into(), json!(installed));
    extensions.insert("activated".into(), json!(installed));
    if let Some(evidence) = &input.registry_fetch_evidence {
        extensions.insert("registry.fetch".into(), evidence.clone());
    }
}

fn action_error(
    input: &PluginCommandInput,
    error: &reml_runtime::runtime::plugin::PluginError,
) -> String {
    let mut message = format_plugin_error(error);
    if input.offline_mode && input.route == PluginInputRoute::Registry {
        message.push_str("。現在の信頼設定を確認し、必要なら接続できるときに同じレジストリ参照を再検証してください");
    }
    message
}

fn print_denied_dry_run(
    input: &PluginCommandInput,
    message: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut response = PluginDryRunResponse {
        action: Some(PluginActionKind::DryRun),
        source: Some(input.route.as_str().into()),
        decision: PluginDecision::Deny,
        would_install: false,
        blocking_reasons: vec![message.into()],
        resolved_runtime_artifacts: Vec::new(),
        warnings: Vec::new(),
        failure_class: None,
        stage: None,
        checks: Vec::new(),
        planned_plugins: Vec::new(),
        audit_events: Vec::new(),
        extensions: Map::new(),
    };
    describe_operation(&mut response.extensions, input, false);
    match input.output {
        OutputFormat::Json => print_plugin_dry_run_json(&response)?,
        OutputFormat::Human => {
            print_plugin_dry_run_human(&response);
            print_plugin_operation_state(&response.extensions);
        }
        _ => {}
    }
    Ok(())
}
