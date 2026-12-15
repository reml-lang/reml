//! Compares the public strings for all plugin error and invocation categories with the original implementation.
use super::plugin_errors::format_plugin_error;
use reml_runtime::{
    runtime::plugin::{PluginError, PluginInvokeErrorCode, PluginLoadError},
    CapabilityError,
};

fn capability_error() -> CapabilityError {
    CapabilityError::NotRegistered {
        capability_id: "fixture.cap".into(),
        message: "日本😀\n追加詳細".into(),
    }
}

#[test]
fn plugin_error_fixture_covers_every_variant_and_invocation_code() {
    let detail = || "日本😀\n追加詳細".to_string();
    let mut errors = vec![
        PluginError::Load(PluginLoadError::SignatureMissing),
        PluginError::Capability(capability_error()),
        PluginError::VerificationFailed { message: detail() },
        PluginError::PolicyViolation { message: detail() },
        PluginError::Io { message: detail() },
        PluginError::AlreadyLoaded {
            plugin_id: detail(),
        },
        PluginError::NotLoaded {
            plugin_id: detail(),
        },
        PluginError::Bridge { message: detail() },
        PluginError::BundleInstallFailed {
            message: detail(),
            capability_error: None,
        },
        PluginError::BundleInstallFailed {
            message: detail(),
            capability_error: Some(capability_error()),
        },
    ];
    for code in [
        PluginInvokeErrorCode::NativeUnsupported,
        PluginInvokeErrorCode::EntrypointNotAllowed,
        PluginInvokeErrorCode::AbiMismatch,
        PluginInvokeErrorCode::PayloadTooLarge,
        PluginInvokeErrorCode::InvalidResponseLength,
        PluginInvokeErrorCode::ResponseTooLarge,
        PluginInvokeErrorCode::MemoryOutOfBounds,
        PluginInvokeErrorCode::MissingExport,
        PluginInvokeErrorCode::SignatureMismatch,
        PluginInvokeErrorCode::Trap,
        PluginInvokeErrorCode::ResourceExhausted,
        PluginInvokeErrorCode::InternalState,
    ] {
        errors.push(PluginError::InvocationFailed {
            code,
            message: detail(),
        });
    }
    println!("[CMR_PLUGIN_ERROR_BEGIN]");
    for (index, error) in errors.iter().enumerate() {
        let text = format_plugin_error(error);
        assert!(text.starts_with("[runtime.plugin."));
        if index > 0 {
            assert!(text.contains("日本😀\n追加詳細"));
        }
        println!("{}", serde_json::to_string(&text).expect("文字列JSON"));
    }
    assert_eq!(errors.len(), 22);
    println!("[CMR_PLUGIN_ERROR_END]");
}
