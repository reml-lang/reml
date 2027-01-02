//! 取得時点の登録・起動時の付与・提供状態からCapabilityを判定する。

use crate::capability::{CapabilityDescriptor, CapabilityProvider, CapabilityRegistry};
use crate::launch_capability_abi::native_launch_grant;
use crate::stage::StageId;
use reml_mir::CapabilityStage;

pub(crate) const TCP_CONNECT_CAPABILITY: &str = "net.tcp.connect";
pub(crate) const TCP_LISTEN_CAPABILITY: &str = "net.tcp.listen";
pub(crate) const UDP_BIND_CAPABILITY: &str = "net.udp.bind";
pub(crate) const UDP_RECEIVE_CAPABILITY: &str = "net.udp.receive";
pub(crate) const UDP_SEND_CAPABILITY: &str = "net.udp.send";

const SOCKET_CAPABILITIES: [&str; 5] = [
    TCP_CONNECT_CAPABILITY,
    TCP_LISTEN_CAPABILITY,
    UDP_BIND_CAPABILITY,
    UDP_RECEIVE_CAPABILITY,
    UDP_SEND_CAPABILITY,
];

/// 公開 `CapabilityCheckErrorKind` と一致する構築タグ。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CapabilityCheckErrorKind {
    NotRegistered = 0,
    PermissionDenied = 1,
    StageInsufficient = 2,
    TargetUnsupported = 3,
    ProviderUnavailable = 4,
    Indeterminate = 5,
}

impl CapabilityCheckErrorKind {
    pub(crate) fn diagnostic_code(self) -> &'static str {
        match self {
            Self::NotRegistered => "execution.capability.not_registered",
            Self::PermissionDenied => "execution.capability.denied",
            Self::StageInsufficient => "execution.capability.stage_insufficient",
            Self::TargetUnsupported => "execution.capability.target_unsupported",
            Self::ProviderUnavailable => "execution.capability.provider_unavailable",
            Self::Indeterminate => "execution.capability.indeterminate",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct CapabilityCheckFailure {
    pub kind: CapabilityCheckErrorKind,
    pub actual_stage: Option<StageId>,
    pub policy_denied: bool,
}

impl CapabilityCheckFailure {
    pub fn new(kind: CapabilityCheckErrorKind) -> Self {
        Self {
            kind,
            actual_stage: None,
            policy_denied: false,
        }
    }
}

/// 実行側と事前照会で同じ理由を使う。保持中の照会結果は、後続の操作の許可証にしない。
pub(crate) fn check_capability_for_launch(
    launch: u64,
    id: &str,
    required_stage: StageId,
    target: &str,
) -> Result<StageId, CapabilityCheckFailure> {
    use CapabilityCheckErrorKind::*;
    let failure = CapabilityCheckFailure::new;
    let descriptor = CapabilityRegistry::registry()
        .describe(id)
        .map_err(|_| failure(NotRegistered))?;
    check_registered_capability_for_launch(launch, &descriptor, required_stage, target)
}

pub(crate) fn check_registered_capability_for_launch(
    launch: u64,
    descriptor: &CapabilityDescriptor,
    required_stage: StageId,
    target: &str,
) -> Result<StageId, CapabilityCheckFailure> {
    use CapabilityCheckErrorKind::*;
    let failure = CapabilityCheckFailure::new;
    let id = descriptor.id.as_str();
    match target {
        "native" if !cfg!(target_arch = "wasm32") => {}
        "native" | "wasm32-unknown-unknown" | "wasm32-wasip2" | "wasm32-wasip3" => {
            return Err(failure(TargetUnsupported));
        }
        _ => return Err(failure(Indeterminate)),
    }
    let granted = native_launch_grant(launch, id)
        .ok_or_else(|| failure(Indeterminate))?
        .ok_or_else(|| failure(PermissionDenied))?;
    let granted_stage = match granted {
        CapabilityStage::Experimental => StageId::Experimental,
        CapabilityStage::Beta => StageId::Beta,
        CapabilityStage::Stable => StageId::Stable,
    };
    let provider_stage = descriptor.stage();
    if provider_stage.to_public_tag().is_err() {
        return Err(failure(Indeterminate));
    }
    let actual_stage = granted_stage.min(provider_stage);
    if actual_stage < required_stage {
        return Err(CapabilityCheckFailure {
            kind: StageInsufficient,
            actual_stage: Some(actual_stage),
            policy_denied: false,
        });
    }
    if SOCKET_CAPABILITIES.contains(&id) && !descriptor.effect_scope().contains("net") {
        return Err(CapabilityCheckFailure {
            policy_denied: true,
            ..failure(PermissionDenied)
        });
    }
    match &descriptor.metadata().provider {
        CapabilityProvider::Core | CapabilityProvider::RuntimeComponent { .. } => Ok(actual_stage),
        CapabilityProvider::ExternalBridge { name, .. } => {
            match crate::runtime::bridge::runtime_bridge_registry().try_describe_bridge(name) {
                Ok(None) => Err(failure(ProviderUnavailable)),
                Ok(Some(_)) | Err(_) => Err(failure(Indeterminate)),
            }
        }
        CapabilityProvider::Plugin { .. } => Err(failure(Indeterminate)),
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::capability::{
        CapabilityDescriptor, CapabilityHandle, IoCapability, IoCapabilityMetadata,
    };
    use crate::launch_capability_abi::{
        reml_capture_launch_capabilities_v1, reml_release_launch_capabilities_v1,
        with_native_launch_capabilities,
    };

    #[test]
    fn checks_keep_registration_target_launch_grant_and_provider_distinct() {
        use CapabilityCheckErrorKind::*;
        let _guard = crate::test_support::lock();
        let registry = CapabilityRegistry::registry();
        let id = "example.capability-check";
        let descriptor =
            CapabilityDescriptor::new(id, StageId::Stable, ["net"], CapabilityProvider::Core);
        registry
            .register(CapabilityHandle::Io(IoCapability::new(
                descriptor,
                IoCapabilityMetadata::default(),
            )))
            .unwrap();

        let mut launches = Vec::new();
        for grants in [
            "",
            "example.capability-check@beta",
            "example.capability-check@stable",
        ] {
            launches.push(with_native_launch_capabilities(grants.to_owned(), || {
                reml_capture_launch_capabilities_v1()
            }));
        }
        let check =
            |launch, target| check_capability_for_launch(launch, id, StageId::Stable, target);
        assert_eq!(
            check(launches[0], "native"),
            Err(CapabilityCheckFailure::new(PermissionDenied))
        );
        assert_eq!(
            check(launches[1], "native"),
            Err(CapabilityCheckFailure {
                kind: StageInsufficient,
                actual_stage: Some(StageId::Beta),
                policy_denied: false,
            })
        );
        assert_eq!(check(launches[2], "native"), Ok(StageId::Stable));
        assert_eq!(
            check(launches[2], "wasm32-wasip2"),
            Err(CapabilityCheckFailure::new(TargetUnsupported))
        );
        assert_eq!(
            check(0, "native"),
            Err(CapabilityCheckFailure::new(Indeterminate))
        );
        assert_eq!(
            check(launches[2], "unknown"),
            Err(CapabilityCheckFailure::new(Indeterminate))
        );

        registry.unregister(id).unwrap();
        assert_eq!(
            check(launches[2], "native"),
            Err(CapabilityCheckFailure::new(NotRegistered))
        );
        let descriptor =
            CapabilityDescriptor::new(id, StageId::Beta, ["net"], CapabilityProvider::Core);
        registry
            .register(CapabilityHandle::Io(IoCapability::new(
                descriptor,
                IoCapabilityMetadata::default(),
            )))
            .unwrap();
        assert_eq!(
            check(launches[2], "native"),
            Err(CapabilityCheckFailure {
                kind: StageInsufficient,
                actual_stage: Some(StageId::Beta),
                policy_denied: false,
            })
        );
        registry.unregister(id).unwrap();
        let descriptor = CapabilityDescriptor::new(
            id,
            StageId::Stable,
            ["net"],
            CapabilityProvider::ExternalBridge {
                name: "example.missing-bridge".into(),
                version: None,
            },
        );
        registry
            .register(CapabilityHandle::Io(IoCapability::new(
                descriptor,
                IoCapabilityMetadata::default(),
            )))
            .unwrap();
        assert_eq!(
            check(launches[2], "native"),
            Err(CapabilityCheckFailure::new(ProviderUnavailable))
        );
        registry.unregister(id).unwrap();
        for launch in launches {
            reml_release_launch_capabilities_v1(launch);
        }
    }
}
