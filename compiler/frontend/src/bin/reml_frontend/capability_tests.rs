//! Tests every metadata, security, and provider form through the capability renderer.
use super::print_capability_descriptor_human;
use reml_runtime::{
    stage::StageId as RuntimeStageId, CapabilityDescriptor, CapabilityIsolationLevel,
    CapabilityPermission, CapabilityProvider, CapabilityTimestamp,
};

#[test]
fn capability_human_format_fixture_covers_metadata_security_and_provider_variants() {
    use reml_runtime::{CapabilitySandboxProfile, CapabilitySecuritySignature};
    println!("[CMR_CAPABILITY_FIXTURE_BEGIN]");
    let minimal = CapabilityDescriptor::new(
        "fixture.empty",
        RuntimeStageId::Stable,
        Vec::<String>::new(),
        CapabilityProvider::Core,
    );
    print_capability_descriptor_human(&minimal);
    let providers = [
        CapabilityProvider::Core,
        CapabilityProvider::Plugin {
            package: "日本😀".into(),
            version: Some("1.2".into()),
        },
        CapabilityProvider::Plugin {
            package: "日本😀".into(),
            version: None,
        },
        CapabilityProvider::ExternalBridge {
            name: "bridge".into(),
            version: Some("2.3".into()),
        },
        CapabilityProvider::ExternalBridge {
            name: "bridge".into(),
            version: None,
        },
        CapabilityProvider::RuntimeComponent {
            name: "runtime".into(),
        },
    ];
    for (index, provider) in providers.into_iter().enumerate() {
        let mut descriptor =
            CapabilityDescriptor::new("fixture.full", RuntimeStageId::Beta, ["z", "a"], provider)
                .with_manifest_path("/fixture 日本😀/reml.toml")
                .with_last_verified_at(CapabilityTimestamp {
                    seconds: 42,
                    nanos: if index % 2 == 0 { 123456789 } else { -7 },
                });
        let security = &mut descriptor.metadata_mut().security;
        security.audit_required = index % 2 == 0;
        security.isolation_level = match index % 3 {
            0 => CapabilityIsolationLevel::None,
            1 => CapabilityIsolationLevel::Sandboxed,
            _ => CapabilityIsolationLevel::FullIsolation,
        };
        security.permissions = vec![
            CapabilityPermission::ReadConfig,
            CapabilityPermission::WriteConfig,
            CapabilityPermission::FileSystem {
                pattern: "日本😀/*".into(),
            },
            CapabilityPermission::Network {
                pattern: "example.test".into(),
            },
            CapabilityPermission::Runtime {
                operation: "test".into(),
            },
        ];
        security.policy = Some("policy 日本😀".into());
        security.sandbox_profile = Some(CapabilitySandboxProfile {
            name: "sandbox".into(),
            version: if index % 2 == 0 {
                Some("v1".into())
            } else {
                None
            },
        });
        security.signature = Some(CapabilitySecuritySignature {
            issuer: if index % 2 == 0 {
                Some("issuer".into())
            } else {
                None
            },
            algorithm: Some("test-only".into()),
            digest: Some("fixture".into()),
        });
        print_capability_descriptor_human(&descriptor);
    }
    println!("[CMR_CAPABILITY_FIXTURE_END]");
}
