//! Lowers FFI calls and generates audit tags.
//!
//! Derives ABI information from simplified Reml types and prepares the metadata
//! needed by FFI stub generation and audit logs. Use [`FfiLowering::lower_call`] to lower a call.

use crate::target_machine::Triple;
use crate::type_mapping::{RemlType, TypeLayout, TypeMappingContext};
use reml_mir::MirFfiOwnershipContract;

/// Signature of an FFI call.
///
/// Holds the input to subsequent lowering.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{FfiCallSignature, RemlType};
///
/// let signature = FfiCallSignature {
///     name: "reml_parse".to_string(),
///     calling_conv: "c".to_string(),
///     args: vec![RemlType::String],
///     ret: Some(RemlType::ParseResult),
///     variadic: false,
///     ownership_contracts: Vec::new(),
/// };
/// let _ = signature;
/// ```
///
/// # Notes
///
/// - `FfiCallSignature` owns its strings and type information.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct FfiCallSignature {
    /// Externally visible symbol name.
    pub name: String,
    /// Calling convention identifier, such as `c` or `system`.
    pub calling_conv: String,
    /// Argument types.
    pub args: Vec<RemlType>,
    /// Return type, or `None` for `void`.
    pub ret: Option<RemlType>,
    /// Whether variadic arguments are allowed.
    pub variadic: bool,
    /// `reml.ffi-ownership/1` contract validated by the frontend.
    pub ownership_contracts: Vec<MirFfiOwnershipContract>,
}

/// Register save area information.
///
/// Estimates the register save area required by the Darwin ABI.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::ffi_lowering::RegisterSaveArea;
///
/// let area = RegisterSaveArea {
///     gpr_count: 8,
///     gpr_slot_size: 8,
///     gpr_total_size: 64,
///     vector_count: 8,
///     vector_slot_size: 16,
///     vector_total_size: 128,
///     stack_alignment: 16,
/// };
/// let _ = area;
/// ```
///
/// # Notes
///
/// - `RegisterSaveArea` owns all its values.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct RegisterSaveArea {
    /// Number of general-purpose registers to save.
    pub gpr_count: u32,
    /// Size of one general-purpose register slot.
    pub gpr_slot_size: u32,
    /// Total size of the general-purpose register area.
    pub gpr_total_size: u32,
    /// Number of vector registers to save.
    pub vector_count: u32,
    /// Size of one vector register slot.
    pub vector_slot_size: u32,
    /// Total size of the vector register area.
    pub vector_total_size: u32,
    /// Stack alignment.
    pub stack_alignment: u32,
}

/// Stub plan used to derive audit tags.
///
/// Stores the source data for metadata attached to audit logs.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::ffi_lowering::{FfiStubPlan, RegisterSaveArea};
///
/// let plan = FfiStubPlan {
///     extern_name: "reml_parse".to_string(),
///     target_triple: "x86_64-unknown-linux-gnu".to_string(),
///     platform: "linux-x86_64".to_string(),
///     arch: "x86_64".to_string(),
///     callconv: "c".to_string(),
///     abi: "sysv".to_string(),
///     ownership: "borrowed".to_string(),
///     ownership_contracts: Vec::new(),
///     register_save_area: Some(RegisterSaveArea {
///         gpr_count: 8,
///         gpr_slot_size: 8,
///         gpr_total_size: 64,
///         vector_count: 8,
///         vector_slot_size: 16,
///         vector_total_size: 128,
///         stack_alignment: 16,
///     }),
/// };
/// let _ = plan;
/// ```
///
/// # Notes
///
/// - `FfiStubPlan` owns its strings and register save area.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct FfiStubPlan {
    /// External symbol name.
    pub extern_name: String,
    /// LLVM target triple.
    pub target_triple: String,
    /// Platform name for audit logging.
    pub platform: String,
    /// Architecture name for audit logging.
    pub arch: String,
    /// Calling convention identifier.
    pub callconv: String,
    /// Backend ABI identifier.
    pub abi: String,
    /// Label describing how ownership is handled.
    pub ownership: String,
    /// Canonical ownership contract for the subject.
    pub ownership_contracts: Vec<MirFfiOwnershipContract>,
    /// Register save area information, for example for Darwin.
    pub register_save_area: Option<RegisterSaveArea>,
}

impl FfiStubPlan {
    /// Builds audit tags for the register save area.
    pub(crate) fn register_save_area_tags(&self) -> Vec<(String, String)> {
        let mut tags = Vec::new();
        if let Some(area) = &self.register_save_area {
            tags.push((
                "bridge.darwin.register_save_area.general.count".into(),
                area.gpr_count.to_string(),
            ));
            tags.push((
                "bridge.darwin.register_save_area.general.slot_size".into(),
                area.gpr_slot_size.to_string(),
            ));
            tags.push((
                "bridge.darwin.register_save_area.general.total_size".into(),
                area.gpr_total_size.to_string(),
            ));
            tags.push((
                "bridge.darwin.register_save_area.vector.count".into(),
                area.vector_count.to_string(),
            ));
            tags.push((
                "bridge.darwin.register_save_area.vector.slot_size".into(),
                area.vector_slot_size.to_string(),
            ));
            tags.push((
                "bridge.darwin.register_save_area.vector.total_size".into(),
                area.vector_total_size.to_string(),
            ));
            tags.push((
                "bridge.darwin.register_save_area.alignment".into(),
                area.stack_alignment.to_string(),
            ));
        }
        tags
    }

    /// Returns the tags for the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::ffi_lowering::{FfiStubPlan, RegisterSaveArea};
    ///
    /// let plan = FfiStubPlan {
    ///     extern_name: "reml_parse".to_string(),
    ///     target_triple: "x86_64-unknown-linux-gnu".to_string(),
    ///     platform: "linux-x86_64".to_string(),
    ///     arch: "x86_64".to_string(),
    ///     callconv: "c".to_string(),
    ///     abi: "sysv".to_string(),
    ///     ownership: "borrowed".to_string(),
    ///     ownership_contracts: Vec::new(),
    ///     register_save_area: Some(RegisterSaveArea {
    ///         gpr_count: 8,
    ///         gpr_slot_size: 8,
    ///         gpr_total_size: 64,
    ///         vector_count: 8,
    ///         vector_slot_size: 16,
    ///         vector_total_size: 128,
    ///         stack_alignment: 16,
    ///     }),
    /// };
    /// let tags = plan.audit_tags();
    /// assert!(tags.iter().any(|(k, _)| k == "bridge.platform"));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned list.
    /// - The returned list holds no references and has no borrowed lifetime constraints.
    /// - Generating the list uses no shared state and is safe through shared references.
    pub fn audit_tags(&self) -> Vec<(String, String)> {
        let mut tags = vec![
            ("bridge.platform".into(), self.platform.clone()),
            ("bridge.target".into(), self.target_triple.clone()),
            ("bridge.arch".into(), self.arch.clone()),
            ("bridge.callconv".into(), self.callconv.clone()),
            ("bridge.abi".into(), self.abi.clone()),
            ("bridge.ownership".into(), self.ownership.clone()),
        ];
        for (index, contract) in self.ownership_contracts.iter().enumerate() {
            tags.push((
                format!("bridge.ownership_contracts[{index}]"),
                serde_json::to_string(contract).unwrap_or_else(|_| "<invalid>".to_string()),
            ));
        }
        tags.extend(self.register_save_area_tags());
        tags
    }
}

/// Simplified representation of a lowered FFI call.
///
/// Holds the lowered types and audit tags.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{
///     DataLayoutSpec, FfiCallSignature, FfiLowering, RemlType, Triple, TypeMappingContext,
/// };
///
/// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
/// let lowering = FfiLowering::new(context, vec![], Triple::LinuxGNU, "sysv");
/// let signature = FfiCallSignature {
///     name: "reml_parse".to_string(),
///     calling_conv: "c".to_string(),
///     args: vec![RemlType::String],
///     ret: Some(RemlType::ParseResult),
///     variadic: false,
///     ownership_contracts: Vec::new(),
/// };
/// let lowered = lowering.lower_call(&signature);
/// let _ = lowered;
/// ```
///
/// # Notes
///
/// - `LoweredFfiCall` owns the information it holds.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct LoweredFfiCall {
    /// Signature formatted for audit logging.
    pub signature: String,
    /// Lowered return type layout.
    pub lowered_type: TypeLayout,
    /// Generated stub plan.
    pub stub_plan: FfiStubPlan,
    /// Tags for the audit log.
    pub audit_tags: Vec<(String, String)>,
}

impl LoweredFfiCall {
    /// Returns a short string for the audit log.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{
    ///     DataLayoutSpec, FfiCallSignature, FfiLowering, RemlType, Triple, TypeMappingContext,
    /// };
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
    /// let lowering = FfiLowering::new(context, vec![], Triple::LinuxGNU, "sysv");
    /// let signature = FfiCallSignature {
    ///     name: "reml_parse".to_string(),
    ///     calling_conv: "c".to_string(),
    ///     args: vec![RemlType::String],
    ///     ret: Some(RemlType::ParseResult),
    ///     variadic: false,
    ///     ownership_contracts: Vec::new(),
    /// };
    /// let lowered = lowering.lower_call(&signature);
    /// let description = lowered.describe();
    /// assert!(description.contains("reml_parse"));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned string.
    /// - The returned string holds no references and has no borrowed lifetime constraints.
    /// - Formatting uses no shared state and is safe through shared references.
    pub fn describe(&self) -> String {
        format!(
            "{} -> {} via {} [{}/{}]",
            self.signature,
            self.lowered_type.description,
            self.stub_plan.callconv,
            self.stub_plan.platform,
            self.stub_plan.arch,
        )
    }
}

/// Lowers FFI boundaries, including reference counting and panic handling.
///
/// Converts FFI signatures into the LLVM backend's simplified representation.
///
/// # Examples
///
/// ```
/// use reml_llvm_backend::{
///     DataLayoutSpec, FfiLowering, Triple, TypeMappingContext,
/// };
///
/// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
/// let lowering = FfiLowering::new(context, vec![], Triple::LinuxGNU, "sysv");
/// let _ = lowering;
/// ```
///
/// # Notes
///
/// - `FfiLowering` owns the information needed for conversion.
/// - It holds no references and has no borrowed lifetime constraints.
/// - It has no shared mutable state and can be shared safely between threads.
#[derive(Clone, Debug)]
pub struct FfiLowering {
    /// Context for estimating type layouts.
    type_mapping: TypeMappingContext,
    /// Runtime symbols.
    runtime_symbols: Vec<String>,
    /// LLVM target triple.
    target_triple: Triple,
    /// Platform label for audit logging.
    platform_label: String,
    /// Architecture label for audit logging.
    arch_label: String,
    /// Backend ABI identifier.
    backend_abi: String,
    /// Ownership handling label.
    ownership: String,
}

impl FfiLowering {
    /// Initializes lowering from target information and runtime symbols.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{
    ///     DataLayoutSpec, FfiLowering, Triple, TypeMappingContext,
    /// };
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
    /// let lowering = FfiLowering::new(context, vec![], Triple::LinuxGNU, "sysv");
    /// let _ = lowering;
    /// ```
    ///
    /// # Notes
    ///
    /// - Moves ownership of `runtime_symbols` into `FfiLowering`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - It has no shared mutable state and can be shared safely between threads.
    pub fn new(
        type_mapping: TypeMappingContext,
        runtime_symbols: Vec<String>,
        target_triple: Triple,
        backend_abi: impl Into<String>,
    ) -> Self {
        let platform_label = target_triple.platform_label().into();
        let arch_label = target_triple.canonical_arch().into();
        Self {
            type_mapping,
            runtime_symbols,
            target_triple,
            platform_label,
            arch_label,
            backend_abi: backend_abi.into(),
            ownership: "borrowed".into(),
        }
    }

    /// Lowers an FFI call and builds its stub plan and type information.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{
    ///     DataLayoutSpec, FfiCallSignature, FfiLowering, RemlType, Triple, TypeMappingContext,
    /// };
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
    /// let lowering = FfiLowering::new(context, vec![], Triple::LinuxGNU, "sysv");
    /// let signature = FfiCallSignature {
    ///     name: "reml_parse".to_string(),
    ///     calling_conv: "c".to_string(),
    ///     args: vec![RemlType::String],
    ///     ret: Some(RemlType::ParseResult),
    ///     variadic: false,
    ///     ownership_contracts: Vec::new(),
    /// };
    /// let lowered = lowering.lower_call(&signature);
    /// assert!(lowered.signature.contains("reml_parse"));
    /// ```
    ///
    /// # Notes
    ///
    /// - The caller owns the returned `LoweredFfiCall`.
    /// - The returned value holds no references and has no borrowed lifetime constraints.
    /// - Lowering uses no shared state and is safe through shared references.
    pub fn lower_call(&self, sig: &FfiCallSignature) -> LoweredFfiCall {
        let layout = sig
            .ret
            .as_ref()
            .map(|ty| self.type_mapping.layout_of(ty))
            .unwrap_or_else(|| TypeLayout {
                size: 0,
                align: 1,
                description: "void".into(),
            });
        let stub_plan = self.build_stub_plan(sig);
        let audit_tags = stub_plan.audit_tags();
        LoweredFfiCall {
            signature: format!("{}::{}", sig.calling_conv, sig.name),
            lowered_type: layout,
            stub_plan,
            audit_tags,
        }
    }

    /// Returns the runtime symbols.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_llvm_backend::{
    ///     DataLayoutSpec, FfiLowering, Triple, TypeMappingContext,
    /// };
    ///
    /// let context = TypeMappingContext::new(DataLayoutSpec::system_v());
    /// let lowering = FfiLowering::new(context, vec!["reml_parse".to_string()], Triple::LinuxGNU, "sysv");
    /// let symbols = lowering.runtime_symbol_list();
    /// assert_eq!(symbols.len(), 1);
    /// ```
    ///
    /// # Notes
    ///
    /// - `FfiLowering` retains ownership of the referenced symbols.
    /// - The returned borrow is tied to `self`.
    /// - The symbols have no shared mutable state and can be read safely between threads.
    pub fn runtime_symbol_list(&self) -> &[String] {
        &self.runtime_symbols
    }

    /// Builds the stub plan used for audit tags.
    fn build_stub_plan(&self, sig: &FfiCallSignature) -> FfiStubPlan {
        FfiStubPlan {
            extern_name: sig.name.clone(),
            target_triple: self.target_triple.as_str().into(),
            platform: self.platform_label.clone(),
            arch: self.arch_label.clone(),
            callconv: sig.calling_conv.clone(),
            abi: self.backend_abi.clone(),
            ownership: self.ownership.clone(),
            ownership_contracts: sig.ownership_contracts.clone(),
            register_save_area: self.register_save_area(),
        }
    }

    /// Returns the default register save area for the target.
    fn register_save_area(&self) -> Option<RegisterSaveArea> {
        match self.target_triple {
            Triple::AppleDarwin | Triple::AppleDarwinArm64 | Triple::LinuxGNUArm64 => {
                Some(RegisterSaveArea {
                    gpr_count: 8,
                    gpr_slot_size: 8,
                    gpr_total_size: 64,
                    vector_count: 8,
                    vector_slot_size: 16,
                    vector_total_size: 128,
                    stack_alignment: 16,
                })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variadic_signature_is_tested_without_legacy_mir_json() {
        let lowering = FfiLowering::new(
            TypeMappingContext::new(crate::target_machine::DataLayoutSpec::system_v()),
            vec!["printf".into()],
            Triple::LinuxGNU,
            "sysv",
        );
        let signature = FfiCallSignature {
            name: "printf".into(),
            calling_conv: "c".into(),
            args: vec![RemlType::I32],
            ret: Some(RemlType::I32),
            variadic: true,
            ownership_contracts: Vec::new(),
        };
        let lowered = lowering.lower_call(&signature);
        assert!(signature.variadic);
        assert_eq!(lowered.signature, "c::printf");
        assert_eq!(lowered.stub_plan.extern_name, "printf");
    }

    #[test]
    fn ownership_contract_reaches_stub_plan_and_audit_tags() {
        let lowering = FfiLowering::new(
            TypeMappingContext::new(crate::target_machine::DataLayoutSpec::system_v()),
            vec!["fixture_alloc".into()],
            Triple::LinuxGNU,
            "sysv",
        );
        let contract = MirFfiOwnershipContract {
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
        };
        let lowered = lowering.lower_call(&FfiCallSignature {
            name: "fixture_alloc".into(),
            calling_conv: "c".into(),
            args: Vec::new(),
            ret: Some(RemlType::Pointer),
            variadic: false,
            ownership_contracts: vec![contract.clone()],
        });
        assert_eq!(lowered.stub_plan.ownership_contracts, vec![contract]);
        assert!(lowered.audit_tags.iter().any(|(key, value)| {
            key == "bridge.ownership_contracts[0]" && value.contains("fixture_free")
        }));
    }
}
