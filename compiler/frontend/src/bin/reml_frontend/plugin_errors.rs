//! Assembles stable plugin error codes, Japanese details, and CLI messages without host I/O.
use reml_frontend::output::cli::{
    PLUGIN_INPUT_INVALID_OUTPUT_CODE, PLUGIN_INPUT_INVALID_POLICY_CODE,
    PLUGIN_INPUT_INVALID_STAGE_CODE, PLUGIN_INPUT_MISSING_BUNDLE_CODE,
    PLUGIN_INPUT_UNKNOWN_OPTION_CODE,
};
use reml_runtime::runtime::plugin::PluginError;
use reml_runtime_core::capability::CapabilityError;

/// Formats a `PluginError` as a Japanese CLI message.
pub(super) fn format_plugin_error(error: &PluginError) -> String {
    let code = plugin_error_code(error);
    let message = plugin_error_message(error);
    format!("[{code}] {message}")
}

fn plugin_error_code(error: &PluginError) -> &'static str {
    match error {
        PluginError::Load(_) => "runtime.plugin.load_failed",
        PluginError::Capability(_) => "runtime.plugin.policy_violation",
        PluginError::VerificationFailed { .. } => "runtime.plugin.verify_failed",
        PluginError::PolicyViolation { .. } => "runtime.plugin.policy_violation",
        PluginError::Io { .. } => "runtime.plugin.io_error",
        PluginError::AlreadyLoaded { .. } => "runtime.plugin.already_loaded",
        PluginError::NotLoaded { .. } => "runtime.plugin.not_loaded",
        PluginError::Bridge { .. } => "runtime.plugin.bridge_error",
        PluginError::InvocationFailed { code, .. } => code.diagnostic_code(),
        PluginError::BundleInstallFailed { .. } => "runtime.plugin.bundle_install_failed",
    }
}

fn plugin_error_message(error: &PluginError) -> String {
    match error {
        PluginError::Load(err) => err.to_string(),
        PluginError::Capability(err) => format!(
            "Capability の登録または検証に失敗しました: {}",
            err.detail()
        ),
        PluginError::VerificationFailed { message } => {
            format!("プラグイン検証に失敗しました: {message}")
        }
        PluginError::PolicyViolation { message } => {
            format!("プラグインポリシー違反を検知しました: {message}")
        }
        PluginError::Io { message } => format!("プラグイン I/O エラーが発生しました: {message}"),
        PluginError::AlreadyLoaded { plugin_id } => {
            format!("プラグインは既にロードされています: {plugin_id}")
        }
        PluginError::NotLoaded { plugin_id } => {
            format!("プラグインはロードされていません: {plugin_id}")
        }
        PluginError::Bridge { message } => {
            format!("プラグインブリッジでエラーが発生しました: {message}")
        }
        PluginError::InvocationFailed { code, message } => format!(
            "プラグイン呼び出しに失敗しました（{}）: {message}",
            code.as_str()
        ),
        PluginError::BundleInstallFailed {
            message,
            capability_error,
        } => bundle_install_message(message, capability_error.as_ref()),
    }
}

fn bundle_install_message(message: &str, capability_error: Option<&CapabilityError>) -> String {
    if let Some(error) = capability_error {
        format!(
            "バンドルのインストールに失敗しました: {message}（capability: {}）",
            error.detail()
        )
    } else {
        format!("バンドルのインストールに失敗しました: {message}")
    }
}

pub(super) fn format_plugin_input_error(subcommand: &str, message: &str) -> String {
    let code = plugin_input_error_code(message);
    format!("[{code}] plugin {subcommand}: {message}")
}
fn plugin_input_error_code(message: &str) -> &'static str {
    if message.contains("--bundle <path> が必要です")
        || message.contains("--bundle <path> または registry 参照")
    {
        PLUGIN_INPUT_MISSING_BUNDLE_CODE
    } else if message.contains("--policy") {
        PLUGIN_INPUT_INVALID_POLICY_CODE
    } else if message.contains("--stage") {
        PLUGIN_INPUT_INVALID_STAGE_CODE
    } else if message.contains("--output") {
        PLUGIN_INPUT_INVALID_OUTPUT_CODE
    } else {
        PLUGIN_INPUT_UNKNOWN_OPTION_CODE
    }
}
