//! Formats FFI bridge metadata for audit logs and snapshots.
//!
//! Extracts key-value pairs from the backend's generated FFI stub plans
//! and formats them as strings for snapshots and audit logs.
//!
//! # Policy responsibilities
//! - The backend receives plugin policy and sandbox decisions from the runtime and frontend.
//! - This module only formats those decisions
//!   and carries them through to the output.

use std::collections::HashMap;
use std::fmt;

use crate::{ffi_lowering::FfiStubPlan, target_machine::TargetMachine};

/// Error that rejects reuse of a stable ID for a different contract.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BridgeMetadataError {
    stable_id: String,
}

impl fmt::Display for BridgeMetadataError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "bridge stable-id collision for {}",
            self.stable_id
        )
    }
}

impl std::error::Error for BridgeMetadataError {}

/// Metadata for an FFI stub.
///
/// Extracts and stores key-value pairs from a generation plan
/// for use in snapshots and audit logs.
///
/// # Examples
///
/// ```text
/// TODO: Add a minimal example once construction of FfiStubPlan is documented.
/// ```
///
/// # Notes
///
/// - `BridgeStubMetadata` owns its strings and arrays.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
///
/// Create metadata through [`BridgeMetadataContext`].
/// TODO: Add a direct construction example when one is available.
#[derive(Clone, Debug)]
pub struct BridgeStubMetadata {
    /// Stable ID derived from the contract.
    stable_id: String,
    /// Canonical fingerprint used to detect collisions.
    fingerprint: String,
    /// External name of the FFI declaration.
    extern_name: String,
    /// Generated stub symbol name.
    stub_symbol: String,
    /// Generated thunk symbol name.
    thunk_symbol: String,
    /// Target triple string.
    target: String,
    /// Platform label.
    platform: String,
    /// Calling convention.
    callconv: String,
    /// ABI name.
    abi: String,
    /// FFI ownership policy.
    ownership: String,
    /// Policy for wrapping return values.
    return_wrap: String,
    /// Handler for releasing return values.
    return_release_handler: String,
    /// Policy for adjusting reference counts on return values.
    return_rc_adjustment: String,
    /// Additional tag information.
    extras: Vec<(String, String)>,
}

impl BridgeStubMetadata {
    /// Builds metadata from an FFI stub plan.
    fn from_plan(plan: &FfiStubPlan) -> Self {
        let fingerprint = Self::canonical_fingerprint(plan);
        let stable_id = format!("{:016x}", Self::fnv1a64(fingerprint.as_bytes()));
        let sanitized = Self::sanitize_symbol(&plan.extern_name);
        let stub_symbol = format!("reml_bridge_stub_{sanitized}_{stable_id}");
        let thunk_symbol = format!("reml_bridge_thunk_{sanitized}_{stable_id}");
        let return_contract = plan.ownership_contracts.iter().find(|contract| {
            matches!(
                contract.subject,
                reml_mir::MirFfiOwnershipSubject::Return
            )
        });
        let ownership = if plan.ownership_contracts.is_empty() {
            plan.ownership.clone()
        } else {
            plan.ownership_contracts
                .iter()
                .map(|contract| contract.mode.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };
        let mut extras = plan.register_save_area_tags();
        for (index, contract) in plan.ownership_contracts.iter().enumerate() {
            extras.push((
                format!("bridge.ownership_contracts[{index}]"),
                serde_json::to_string(contract).unwrap_or_else(|_| "<invalid>".to_string()),
            ));
        }
        Self {
            stable_id,
            fingerprint,
            extern_name: plan.extern_name.clone(),
            stub_symbol,
            thunk_symbol,
            target: plan.target_triple.clone(),
            platform: plan.platform.clone(),
            callconv: plan.callconv.clone(),
            abi: plan.abi.clone(),
            ownership,
            return_wrap: return_contract
                .map(|_| "wrap_owned_foreign_ptr")
                .unwrap_or("none")
                .into(),
            return_release_handler: return_contract
                .and_then(|contract| contract.destructor_symbol.clone())
                .unwrap_or_else(|| "none".into()),
            return_rc_adjustment: "none".into(),
            extras,
        }
    }

    /// Returns the stub metadata as key-value pairs.
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `Vec` and its elements.
    /// - Newlines are removed from values for audit logging.
    pub fn field_pairs(&self, stub_index: usize) -> Vec<(String, String)> {
        let mut fields = vec![
            ("bridge.stub_index".into(), (stub_index + 1).to_string()),
            ("bridge.stable_id".into(), self.stable_id.clone()),
            ("bridge.extern_name".into(), self.extern_name.clone()),
            ("bridge.stub_symbol".into(), self.stub_symbol.clone()),
            ("bridge.thunk_symbol".into(), self.thunk_symbol.clone()),
            ("bridge.target".into(), self.target.clone()),
            ("bridge.platform".into(), self.platform.clone()),
            ("bridge.callconv".into(), self.callconv.clone()),
            ("bridge.abi".into(), self.abi.clone()),
            ("bridge.ownership".into(), self.ownership.clone()),
            ("bridge.return.ownership".into(), self.ownership.clone()),
            ("bridge.return.wrap".into(), self.return_wrap.clone()),
            (
                "bridge.return.release_handler".into(),
                self.return_release_handler.clone(),
            ),
            (
                "bridge.return.rc_adjustment".into(),
                self.return_rc_adjustment.clone(),
            ),
        ];
        for (key, value) in &self.extras {
            fields.push((key.clone(), value.clone()));
        }
        fields
            .into_iter()
            .map(|(k, v)| (k, Self::sanitize_value(&v)))
            .collect()
    }

    /// Builds a one-line snapshot entry.
    fn snapshot_entries(&self, stub_index: usize) -> Vec<String> {
        let mut entries = Vec::new();
        let prefix = format!("reml.bridge.stubs[{}]", stub_index + 1);
        for (key, value) in self.field_pairs(stub_index) {
            entries.push(format!("{}.{}={}", prefix, key, value));
        }
        entries
    }

    /// Replaces characters that are invalid in symbol names with `_`.
    fn sanitize_symbol(value: &str) -> String {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            "stub".into()
        } else {
            trimmed
                .chars()
                .map(|ch| {
                    if ch.is_alphanumeric() || ch == '_' {
                        ch
                    } else {
                        '_'
                    }
                })
                .collect()
        }
    }

    /// Removes newlines so the value can be included in an audit log.
    fn sanitize_value(value: &str) -> String {
        value.trim().replace(['\n', '\r'], " ")
    }

    /// Encodes every plan field as a canonical string with length prefixes.
    fn canonical_fingerprint(plan: &FfiStubPlan) -> String {
        let mut fields = vec![
            ("extern_name", plan.extern_name.as_str()),
            ("target", plan.target_triple.as_str()),
            ("platform", plan.platform.as_str()),
            ("arch", plan.arch.as_str()),
            ("callconv", plan.callconv.as_str()),
            ("abi", plan.abi.as_str()),
            ("ownership", plan.ownership.as_str()),
        ];
        fields.sort_unstable_by_key(|(key, _)| *key);
        let mut fingerprint = String::from("reml.bridge.identity/v1;");
        for (key, value) in fields {
            fingerprint.push_str(&format!("{}:{key}={}:{};", key.len(), value.len(), value));
        }
        let mut extras = plan.register_save_area_tags();
        for contract in &plan.ownership_contracts {
            extras.push((
                "ownership_contract".to_string(),
                serde_json::to_string(contract).unwrap_or_else(|_| "<invalid>".to_string()),
            ));
        }
        extras.sort_unstable();
        for (key, value) in extras {
            fingerprint.push_str(&format!("{}:{key}={}:{};", key.len(), value.len(), value));
        }
        fingerprint
    }

    fn fnv1a64(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }
}

/// Context for collecting bridge metadata.
///
/// Collects metadata from generated FFI stubs
/// and formats it for audit logs and snapshots.
///
/// # Examples
///
/// ```text
/// TODO: Add a minimal example once construction of TargetMachine and FfiStubPlan is documented.
/// ```
///
/// # Notes
///
/// - `BridgeMetadataContext` owns its strings and arrays.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
///
/// Construction requires a `FfiStubPlan` and related setup.
/// TODO: Add a minimal example for that setup.
#[derive(Clone, Debug)]
pub struct BridgeMetadataContext {
    /// Target triple.
    target: String,
    /// Target platform label.
    platform: String,
    /// Registered stubs.
    stubs: Vec<BridgeStubMetadata>,
    /// Lookup table for detecting collisions between stable IDs and canonical fingerprints.
    identities: HashMap<String, String>,
}

impl BridgeMetadataContext {
    /// Bridge metadata version.
    pub const VERSION: u32 = 2;

    /// Initializes the context from target information.
    pub fn new(target_machine: &TargetMachine) -> Self {
        let triple = target_machine.triple;
        Self {
            target: triple.to_string(),
            platform: triple.platform_label().to_string(),
            stubs: Vec::new(),
            identities: HashMap::new(),
        }
    }

    /// Registers an FFI stub plan.
    pub fn record_stub(&mut self, plan: &FfiStubPlan) -> Result<(), BridgeMetadataError> {
        let stub = BridgeStubMetadata::from_plan(plan);
        if let Some(existing) = self.identities.get(&stub.stable_id) {
            if existing == &stub.fingerprint {
                return Ok(());
            }
            return Err(BridgeMetadataError {
                stable_id: stub.stable_id,
            });
        }
        self.identities
            .insert(stub.stable_id.clone(), stub.fingerprint.clone());
        self.stubs.push(stub);
        Ok(())
    }

    /// Returns the target triple string.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// Returns the target platform label.
    pub fn platform(&self) -> &str {
        &self.platform
    }

    /// Returns whether any stubs are registered.
    pub fn has_stubs(&self) -> bool {
        !self.stubs.is_empty()
    }

    /// Returns the number of registered stubs.
    pub fn stub_count(&self) -> usize {
        self.stubs.len()
    }

    /// Returns the snapshot entries.
    ///
    /// # Notes
    ///
    /// - Returns an empty `Vec` when no stubs are registered.
    /// - Otherwise, the first line contains `reml.bridge.version`.
    pub fn snapshot_entries(&self) -> Vec<String> {
        if self.stubs.is_empty() {
            return Vec::new();
        }
        let mut entries = Vec::new();
        entries.push(format!("reml.bridge.version={}", Self::VERSION));
        let mut stubs = self.stubs.iter().collect::<Vec<_>>();
        stubs.sort_unstable_by(|left, right| left.stable_id.cmp(&right.stable_id));
        for (index, stub) in stubs.into_iter().enumerate() {
            entries.extend(stub.snapshot_entries(index));
        }
        entries
    }

    /// Returns the audit log entries.
    ///
    /// # Notes
    ///
    /// - Returns an empty `Vec` when no stubs are registered.
    /// - Records `audit.bridge.version` in place of `reml.bridge.version`.
    pub fn audit_entries(&self) -> Vec<(String, String)> {
        if self.stubs.is_empty() {
            return Vec::new();
        }
        let mut entries = Vec::new();
        entries.push(("audit.bridge.version".into(), Self::VERSION.to_string()));
        for stub_line in self.snapshot_entries().into_iter().skip(1) {
            entries.push(("audit.bridge.stub".into(), stub_line));
        }
        entries
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ffi_lowering::RegisterSaveArea;
    use crate::target_machine::{TargetMachineBuilder, Triple};

    fn plan(name: &str, ownership: &str) -> FfiStubPlan {
        FfiStubPlan {
            extern_name: name.to_string(),
            target_triple: Triple::LinuxGNU.as_str().to_string(),
            platform: Triple::LinuxGNU.platform_label().to_string(),
            arch: Triple::LinuxGNU.canonical_arch().to_string(),
            callconv: "c".to_string(),
            abi: "sysv".to_string(),
            ownership: ownership.to_string(),
            ownership_contracts: Vec::new(),
            register_save_area: None::<RegisterSaveArea>,
        }
    }

    #[test]
    fn symbols_and_snapshot_are_independent_of_registration_order() {
        let machine = TargetMachineBuilder::for_triple(Triple::LinuxGNU).build();
        let first = plan("alpha", "borrowed");
        let second = plan("beta", "owned");
        let mut forward = BridgeMetadataContext::new(&machine);
        forward.record_stub(&first).unwrap();
        forward.record_stub(&second).unwrap();
        let mut reverse = BridgeMetadataContext::new(&machine);
        reverse.record_stub(&second).unwrap();
        reverse.record_stub(&first).unwrap();

        assert_eq!(forward.snapshot_entries(), reverse.snapshot_entries());
        assert!(forward
            .snapshot_entries()
            .iter()
            .any(|entry| entry.contains("bridge.stable_id=")));
    }

    #[test]
    fn owned_return_contract_selects_release_handler() {
        let mut plan = plan("fixture_alloc", "borrowed");
        plan.ownership_contracts = vec![reml_mir::MirFfiOwnershipContract {
            schema_version: "reml.ffi-ownership/1".into(),
            extern_name: "fixture_alloc".into(),
            subject: reml_mir::MirFfiOwnershipSubject::Return,
            mode: "owned".into(),
            lifetime: None,
            mutability: Some("mut".into()),
            nullable: false,
            buffer: None,
            allocator_domain: Some("fixture".into()),
            destructor_symbol: Some("fixture_free".into()),
        }];
        let metadata = BridgeStubMetadata::from_plan(&plan);
        assert_eq!(metadata.return_release_handler, "fixture_free");
        assert_eq!(metadata.return_wrap, "wrap_owned_foreign_ptr");
        assert!(metadata
            .extras
            .iter()
            .any(|(_, value)| value.contains("reml.ffi-ownership/1")));
    }

    #[test]
    fn identical_contract_is_deduplicated() {
        let machine = TargetMachineBuilder::for_triple(Triple::LinuxGNU).build();
        let mut context = BridgeMetadataContext::new(&machine);
        let plan = plan("same", "borrowed");
        context.record_stub(&plan).unwrap();
        context.record_stub(&plan).unwrap();
        assert_eq!(context.stub_count(), 1);
    }
}
