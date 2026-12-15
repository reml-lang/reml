//! Compares every plugin request field with the original implementation without executing runtime actions or host I/O.
use super::plugin_models::{PluginCliStage, PluginCommandInput, PluginInputRoute};
use super::*;
use reml_runtime::runtime::plugin_contract::PluginVerificationPolicyContract;

#[test]
fn plugin_request_fixture_covers_policy_stage_extensions_and_flags() {
    println!("[CMR_PLUGIN_REQUEST_BEGIN]");
    let mut index = 0usize;
    for action in [
        PluginActionKind::Install,
        PluginActionKind::Verify,
        PluginActionKind::DryRun,
    ] {
        for stage in [
            None,
            Some(PluginCliStage::Dev),
            Some(PluginCliStage::Staging),
            Some(PluginCliStage::Prod),
        ] {
            for policy in [
                None,
                Some(PluginVerificationPolicyContract::Strict),
                Some(PluginVerificationPolicyContract::Permissive),
            ] {
                for route in [PluginInputRoute::Bundle, PluginInputRoute::Registry] {
                    for metadata_mask in 0..4 {
                        for approval in [false, true] {
                            let input = PluginCommandInput {
                                plugin_ref: "reml:pkg/日本😀@1".into(),
                                bundle_path: if route == PluginInputRoute::Bundle { Some("日本😀/bundle.json".into()) } else { None },
                                registry_metadata: (metadata_mask & 1 != 0).then(|| json!({"plugin": {"nested": [1, "日本😀", null]}})),
                                registry_remote_metadata: (metadata_mask & 2 != 0).then(|| json!({"remote": {"url": "https://fixture.invalid/bundle", "array": [true, false]}})),
                                registry_fetch_evidence: None,
                                route,
                                policy,
                                stage: stage.clone(),
                                approval_token: approval.then(|| " token 日本😀 ".into()),
                                trust_store_path: Some("unused-local-trust.json".into()),
                                artifact_kind: None,
                                dev_mode: index & 1 != 0,
                                offline_mode: index & 2 != 0,
                                locked_sha256: None,
                                legacy_module_path: index & 4 != 0,
                                output: if index & 1 == 0 { OutputFormat::Human } else { OutputFormat::Json },
                            };
                            let mut request = build_plugin_action_request(action, &input);
                            assert_eq!(request.action, action);
                            assert_eq!(request.plugin_ref, input.plugin_ref);
                            assert_eq!(request.bundle_ref, input.bundle_path);
                            assert_eq!(request.dev_mode, input.dev_mode);
                            assert_eq!(request.offline_mode, input.offline_mode);
                            assert_eq!(request.legacy_module_path, input.legacy_module_path);
                            assert_eq!(
                                request.extensions.get("registry.plugin_metadata"),
                                input.registry_metadata.as_ref()
                            );
                            assert_eq!(
                                request.extensions.get("registry.remote_metadata"),
                                input.registry_remote_metadata.as_ref()
                            );
                            assert_eq!(
                                request.extensions.get("approval_token"),
                                input
                                    .approval_token
                                    .as_ref()
                                    .map(|v| Value::String(v.clone()))
                                    .as_ref()
                            );
                            assert_eq!(
                                request.extensions.contains_key("permissive_audit"),
                                request.policy_profile
                                    == PluginVerificationPolicyContract::Permissive
                            );
                            assert_eq!(
                                Uuid::parse_str(&request.request_id)
                                    .expect("UUID")
                                    .get_version_num(),
                                4
                            );
                            request.request_id = "<request-id>".into();
                            println!("{}", serde_json::to_string(&request).expect("request JSON"));
                            index += 1;
                        }
                    }
                }
            }
        }
    }
    assert_eq!(index, 576);
    println!("[CMR_PLUGIN_REQUEST_END]");
}
