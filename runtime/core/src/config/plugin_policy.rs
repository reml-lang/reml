//! Internal plugin policy precedence and environment resolution.
//!
//! The plugin runtime manager uses these helpers to resolve stages and policies,
//! read environment overrides, and reject forbidden combinations.
//! The public configuration facade is defined separately.

use std::env;

/// Environment variable key used to resolve the plugin stage.
pub const REML_PLUGIN_STAGE_ENV: &str = "REML_PLUGIN_STAGE";
/// Environment variable key used to resolve the plugin policy.
pub const REML_PLUGIN_POLICY_ENV: &str = "REML_PLUGIN_POLICY";

/// Stage used during plugin policy resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginPolicyStage {
    /// Development environment.
    Dev,
    /// Staging environment.
    Staging,
    /// Production environment.
    Prod,
}

impl PluginPolicyStage {
    /// Returns the string label used for auditing.
    pub fn as_str(self) -> &'static str {
        match self {
            PluginPolicyStage::Dev => "dev",
            PluginPolicyStage::Staging => "staging",
            PluginPolicyStage::Prod => "prod",
        }
    }
}

/// Validation policy used during plugin policy resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginPolicyMode {
    /// Strict validation.
    Strict,
    /// Permissive validation.
    Permissive,
}

impl PluginPolicyMode {
    /// Returns the string label used for auditing.
    pub fn as_str(self) -> &'static str {
        match self {
            PluginPolicyMode::Strict => "strict",
            PluginPolicyMode::Permissive => "permissive",
        }
    }
}

/// Returns the default policy for a stage.
pub fn default_plugin_policy_for_stage(stage: PluginPolicyStage) -> PluginPolicyMode {
    match stage {
        PluginPolicyStage::Dev => PluginPolicyMode::Permissive,
        PluginPolicyStage::Staging | PluginPolicyStage::Prod => PluginPolicyMode::Strict,
    }
}

/// Input source from which the plugin policy was resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginPolicySource {
    /// Command-line argument.
    Cli,
    /// Configuration file.
    Config,
    /// Environment variable.
    Env,
    /// Default value.
    Default,
}

impl PluginPolicySource {
    /// Returns the string label used for auditing.
    pub fn as_str(self) -> &'static str {
        match self {
            PluginPolicySource::Cli => "cli",
            PluginPolicySource::Config => "config",
            PluginPolicySource::Env => "env",
            PluginPolicySource::Default => "default",
        }
    }
}

/// Inputs to plugin policy precedence resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PluginPolicyResolutionInput {
    /// Stage supplied by the CLI.
    pub cli_stage: Option<PluginPolicyStage>,
    /// Stage supplied by configuration.
    pub config_stage: Option<PluginPolicyStage>,
    /// Stage supplied by the environment.
    pub env_stage: Option<PluginPolicyStage>,
    /// Default stage.
    pub default_stage: PluginPolicyStage,
    /// Policy supplied by the CLI.
    pub cli_policy: Option<PluginPolicyMode>,
    /// Policy supplied by configuration.
    pub config_policy: Option<PluginPolicyMode>,
    /// Policy supplied by the environment.
    pub env_policy: Option<PluginPolicyMode>,
    /// Default policy.
    pub default_policy: PluginPolicyMode,
}

/// Result of plugin policy precedence resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResolvedPluginPolicy {
    /// Resolved stage.
    pub stage: PluginPolicyStage,
    /// Source of the resolved stage.
    pub stage_source: PluginPolicySource,
    /// Resolved policy.
    pub policy: PluginPolicyMode,
    /// Source of the resolved policy.
    pub policy_source: PluginPolicySource,
}

/// Resolves the plugin policy in descending precedence: CLI, configuration, environment, then defaults.
pub fn resolve_plugin_policy_precedence(
    input: PluginPolicyResolutionInput,
) -> ResolvedPluginPolicy {
    let (stage, stage_source) = if let Some(stage) = input.cli_stage {
        (stage, PluginPolicySource::Cli)
    } else if let Some(stage) = input.config_stage {
        (stage, PluginPolicySource::Config)
    } else if let Some(stage) = input.env_stage {
        (stage, PluginPolicySource::Env)
    } else {
        (input.default_stage, PluginPolicySource::Default)
    };

    let (policy, policy_source) = if let Some(policy) = input.cli_policy {
        (policy, PluginPolicySource::Cli)
    } else if let Some(policy) = input.config_policy {
        (policy, PluginPolicySource::Config)
    } else if let Some(policy) = input.env_policy {
        (policy, PluginPolicySource::Env)
    } else {
        (input.default_policy, PluginPolicySource::Default)
    };

    ResolvedPluginPolicy {
        stage,
        stage_source,
        policy,
        policy_source,
    }
}

/// Resolves values from `REML_PLUGIN_STAGE` and `REML_PLUGIN_POLICY`.
pub fn resolve_plugin_policy_from_env() -> (Option<PluginPolicyStage>, Option<PluginPolicyMode>) {
    let stage = env::var(REML_PLUGIN_STAGE_ENV)
        .ok()
        .and_then(|value| parse_plugin_policy_stage_value(value.trim()));
    let policy = env::var(REML_PLUGIN_POLICY_ENV)
        .ok()
        .and_then(|value| parse_plugin_policy_mode_value(value.trim()));
    (stage, policy)
}

/// Checks whether the `prod + permissive` combination must be rejected.
pub fn is_prod_permissive_combination(resolved: &ResolvedPluginPolicy) -> bool {
    matches!(
        (resolved.stage, resolved.policy),
        (PluginPolicyStage::Prod, PluginPolicyMode::Permissive)
    )
}

/// Parses the string representation of a plugin policy stage.
pub fn parse_plugin_policy_stage_value(value: &str) -> Option<PluginPolicyStage> {
    match value {
        "dev" => Some(PluginPolicyStage::Dev),
        "staging" => Some(PluginPolicyStage::Staging),
        "prod" => Some(PluginPolicyStage::Prod),
        _ => None,
    }
}

/// Parses the string representation of a plugin policy mode.
pub fn parse_plugin_policy_mode_value(value: &str) -> Option<PluginPolicyMode> {
    match value {
        "strict" => Some(PluginPolicyMode::Strict),
        "permissive" => Some(PluginPolicyMode::Permissive),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plugin_policy_precedence_prefers_cli_over_config_env_default() {
        let resolved = resolve_plugin_policy_precedence(PluginPolicyResolutionInput {
            cli_stage: Some(PluginPolicyStage::Prod),
            config_stage: Some(PluginPolicyStage::Staging),
            env_stage: Some(PluginPolicyStage::Dev),
            default_stage: PluginPolicyStage::Dev,
            cli_policy: Some(PluginPolicyMode::Permissive),
            config_policy: Some(PluginPolicyMode::Strict),
            env_policy: Some(PluginPolicyMode::Strict),
            default_policy: PluginPolicyMode::Strict,
        });

        assert_eq!(resolved.stage, PluginPolicyStage::Prod);
        assert_eq!(resolved.stage_source, PluginPolicySource::Cli);
        assert_eq!(resolved.policy, PluginPolicyMode::Permissive);
        assert_eq!(resolved.policy_source, PluginPolicySource::Cli);
    }

    #[test]
    fn plugin_policy_precedence_falls_back_to_default() {
        let resolved = resolve_plugin_policy_precedence(PluginPolicyResolutionInput {
            cli_stage: None,
            config_stage: None,
            env_stage: None,
            default_stage: PluginPolicyStage::Staging,
            cli_policy: None,
            config_policy: None,
            env_policy: None,
            default_policy: PluginPolicyMode::Strict,
        });

        assert_eq!(resolved.stage, PluginPolicyStage::Staging);
        assert_eq!(resolved.stage_source, PluginPolicySource::Default);
        assert_eq!(resolved.policy, PluginPolicyMode::Strict);
        assert_eq!(resolved.policy_source, PluginPolicySource::Default);
    }

    #[test]
    fn plugin_policy_env_resolution_reads_known_values() {
        std::env::set_var(REML_PLUGIN_STAGE_ENV, "prod");
        std::env::set_var(REML_PLUGIN_POLICY_ENV, "permissive");
        let (stage, policy) = resolve_plugin_policy_from_env();
        std::env::remove_var(REML_PLUGIN_STAGE_ENV);
        std::env::remove_var(REML_PLUGIN_POLICY_ENV);

        assert_eq!(stage, Some(PluginPolicyStage::Prod));
        assert_eq!(policy, Some(PluginPolicyMode::Permissive));
    }

    #[test]
    fn plugin_default_policy_depends_on_stage() {
        assert_eq!(
            default_plugin_policy_for_stage(PluginPolicyStage::Dev),
            PluginPolicyMode::Permissive
        );
        assert_eq!(
            default_plugin_policy_for_stage(PluginPolicyStage::Staging),
            PluginPolicyMode::Strict
        );
        assert_eq!(
            default_plugin_policy_for_stage(PluginPolicyStage::Prod),
            PluginPolicyMode::Strict
        );
    }

    #[test]
    fn prod_permissive_combination_is_detected() {
        let resolved = ResolvedPluginPolicy {
            stage: PluginPolicyStage::Prod,
            stage_source: PluginPolicySource::Cli,
            policy: PluginPolicyMode::Permissive,
            policy_source: PluginPolicySource::Env,
        };
        assert!(is_prod_permissive_combination(&resolved));
    }
}
