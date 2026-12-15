//! Assembles plugin request policy and stage, caller information, and audit and input-source extensions.
use super::plugin_models::{PluginCliStage, PluginCommandInput, PluginInputRoute};

use reml_runtime::runtime::plugin_contract::{
    PluginActionKind, PluginActionRequest, PluginStage, PluginVerificationPolicyContract,
};
use reml_runtime_core::config::{resolve_plugin_policy_from_env, PluginPolicyMode};
use serde_json::{Map, Value};
use uuid::Uuid;

pub(super) fn build_plugin_action_request(
    action: PluginActionKind,
    input: &PluginCommandInput,
) -> PluginActionRequest {
    let cli_policy_profile = input.policy;
    let resolved_stage = input
        .stage
        .as_ref()
        .map(plugin_stage_from_cli)
        .unwrap_or(PluginStage::Dev);
    let policy_profile = cli_policy_profile.unwrap_or(PluginVerificationPolicyContract::Strict);
    let mut caller_context = Map::new();
    populate_caller_context(&mut caller_context);
    let mut extensions = Map::new();
    let audit_policy = if resolved_stage == PluginStage::Dev
        && cli_policy_profile.is_none()
        && resolve_plugin_policy_from_env().1 == Some(PluginPolicyMode::Permissive)
    {
        PluginVerificationPolicyContract::Permissive
    } else {
        policy_profile
    };
    populate_permissive_audit(audit_policy, &input.plugin_ref, &mut extensions);
    if let Some(kind) = input.artifact_kind {
        extensions.insert("artifact_kind".into(), serde_json::json!(kind));
    }
    populate_source_extensions(
        input.approval_token.as_ref(),
        input.route,
        &input.plugin_ref,
        input.registry_metadata.as_ref(),
        input.registry_remote_metadata.as_ref(),
        &mut extensions,
    );
    PluginActionRequest {
        action,
        request_id: Uuid::new_v4().to_string(),
        stage: resolved_stage,
        plugin_ref: input.plugin_ref.clone(),
        policy_profile,
        artifact_digest: None,
        caller_context,
        bundle_ref: input.bundle_path.clone(),
        requested_stage: input.stage.as_ref().map(plugin_stage_from_cli),
        policy: cli_policy_profile,
        dev_mode: input.dev_mode,
        offline_mode: input.offline_mode,
        legacy_module_path: input.legacy_module_path,
        extensions,
    }
}

fn populate_caller_context(caller_context: &mut Map<String, Value>) {
    caller_context.insert(
        "source".to_string(),
        Value::String("frontend-cli".to_string()),
    );
    caller_context.insert("command".to_string(), Value::String("plugin".to_string()));
}

fn populate_permissive_audit(
    policy_profile: PluginVerificationPolicyContract,
    plugin_ref: &str,
    extensions: &mut Map<String, Value>,
) {
    if matches!(policy_profile, PluginVerificationPolicyContract::Permissive) {
        let mut permissive_audit = Map::new();
        permissive_audit.insert(
            "reason_code".to_string(),
            Value::String("cli_permissive".to_string()),
        );
        permissive_audit.insert(
            "reason_detail".to_string(),
            Value::String("frontend cli permissive execution".to_string()),
        );
        permissive_audit.insert(
            "actor_id".to_string(),
            Value::String("frontend-cli".to_string()),
        );
        permissive_audit.insert(
            "actor_authn".to_string(),
            Value::String("local".to_string()),
        );
        permissive_audit.insert(
            "target_plugin".to_string(),
            Value::String(plugin_ref.to_string()),
        );
        permissive_audit.insert(
            "target_digest".to_string(),
            Value::String("sha256:unknown".to_string()),
        );
        permissive_audit.insert(
            "effective_scope".to_string(),
            Value::String("plugin-cli".to_string()),
        );
        permissive_audit.insert(
            "expires_at".to_string(),
            Value::String("2099-01-01T00:00:00Z".to_string()),
        );
        extensions.insert(
            "permissive_audit".to_string(),
            Value::Object(permissive_audit),
        );
    }
}

fn populate_source_extensions(
    approval_token: Option<&String>,
    route: PluginInputRoute,
    plugin_ref: &str,
    registry_metadata: Option<&Value>,
    registry_remote_metadata: Option<&Value>,
    extensions: &mut Map<String, Value>,
) {
    if let Some(token) = approval_token {
        extensions.insert("approval_token".to_string(), Value::String(token.clone()));
    }
    extensions.insert(
        "install.route".to_string(),
        Value::String(route.as_str().to_string()),
    );
    extensions.insert(
        "install.locator".to_string(),
        Value::String(plugin_ref.to_string()),
    );
    if let Some(metadata) = registry_metadata {
        extensions.insert("registry.plugin_metadata".to_string(), metadata.clone());
    }
    if let Some(metadata) = registry_remote_metadata {
        extensions.insert("registry.remote_metadata".to_string(), metadata.clone());
    }
}

fn plugin_stage_from_cli(stage: &PluginCliStage) -> PluginStage {
    match stage {
        PluginCliStage::Dev => PluginStage::Dev,
        PluginCliStage::Staging => PluginStage::Staging,
        PluginCliStage::Prod => PluginStage::Prod,
    }
}
