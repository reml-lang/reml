//! Lowers the typed AST to a serializable mid-level intermediate representation.
//!
//! [`MirModule::from_typed_module`](crate::semantics::mir::MirModule::from_typed_module) builds a MIR module.
//! [`build_match_lowerings`](crate::semantics::mir::build_match_lowerings) collects match lowering summaries.

use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::parser::ast::{Ident, IntBase, Literal, LiteralKind, StringKind};
use crate::semantics::typed;
use crate::span::Span;
use reml_api_ids::{
    EffectOpId, RuntimeCallId, StdApiId, GENERATOR_FROM_THUNK, GENERATOR_FROM_THUNK_KEY,
    GENERATOR_YIELD,
};
use reml_contracts::dsl_export::DslExportDescriptor;
use reml_mir::{
    MirActivePatternCall as SharedActivePatternCall,
    MirActivePatternEnvelope as SharedActivePatternEnvelope,
    MirActivePatternKind as SharedActivePatternKind,
    MirActiveReturnCarrier as SharedActiveReturnCarrier, MirAsmInput as SharedAsmInput,
    MirAsmOption as SharedAsmOption, MirAsmOutput as SharedAsmOutput, MirDebugFunction,
    MirDebugInfo, MirDebugLocation, MirDebugRange, MirDebugScope, MirDebugSource,
    MirEffectCall as SharedEffectCall, MirEffectMeta as SharedEffectMeta, MirEnvelopeHeader,
    MirExecutableBodyEnvelope, MirExternAbi as SharedExternAbi,
    MirExternBinding as SharedExternBinding, MirFunctionEnvelope,
    MirHandlerDecl as SharedHandlerDecl, MirHandlerEntry as SharedHandlerEntry,
    MirIdentifier as SharedIdentifier, MirIntBase, MirJumpTarget as SharedJumpTarget,
    MirMatchArm as SharedMatchArm, MirParameter, MirPattern as SharedPattern,
    MirPatternKind as SharedPatternKind, MirPatternRecordField as SharedPatternRecordField,
    MirPilotExpr, MirPilotExprKind, MirPilotSubsetError, MirPluginBootstrap, MirPrimitiveType,
    MirProducer, MirRecordField, MirScalarLiteral, MirSlicePattern as SharedSlicePattern,
    MirSliceRest as SharedSliceRest, MirStringKind,
    MirTaggedPatternKind as SharedTaggedPatternKind, MirTargetContract,
    NativeAggregatePassMode as SharedNativeAggregatePassMode,
    NativeIntegerSignedness as SharedNativeIntegerSignedness,
    NativeOperandType as SharedNativeOperandType,
    NativePointerMutability as SharedNativePointerMutability,
    NativeWritebackMode as SharedNativeWritebackMode, MIR_DEBUG_SCHEMA_VERSION,
};

/// The MIR schema version.
pub use reml_mir::MIR_SCHEMA_VERSION;

/// Identifier for a MIR expression node.
pub type MirExprId = usize;

/// Returns true for false values so Serde can omit them.
fn is_false(value: &bool) -> bool {
    !*value
}

fn default_mir_schema_version() -> &'static str {
    MIR_SCHEMA_VERSION
}

/// A MIR module lowered from the typed AST.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirModule {
    /// The MIR schema version.
    #[serde(
        default = "default_mir_schema_version",
        skip_deserializing
    )]
    pub schema_version: &'static str,
    /// Audit information for the frontend component that produced the MIR.
    pub producer: MirProducer,
    /// The target contract passed to the backend reader.
    pub target_contract: MirTargetContract,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub graphics_profiles: BTreeMap<String, reml_contracts::stdlib::v3::GraphicsProfileProvider>,
    /// The module name, omitted when unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// Metadata needed to transport diagnostics.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub diagnostics_metadata: BTreeMap<String, String>,
    /// Extensions for runtime configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_config: Option<Value>,
    /// Source map for debuggers and DWARF generation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debug: Option<MirDebugInfo>,
    /// Runtime bootstrap information for installed extension plugins.
    #[serde(default)]
    pub plugin_bootstrap: Vec<MirPluginBootstrap>,
    /// Versioned DSL export descriptors normalized from source attributes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dsl_exports: Vec<DslExportDescriptor>,
    /// Effect declaration metadata normalized by the frontend.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effect_declarations: Vec<typed::TypedEffectDeclaration>,
    /// Latent execution graph contracts extracted from Scheme.ty and retained through backend lowering.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub execution_graph_schemes: Vec<typed::SchemeInfo>,
    /// Execution graphs extracted from ordinary API calls and validated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub execution_graphs: Vec<reml_contracts::execution_graph::ExecutionGraph>,
    /// Static test descriptors populated only in the test profile.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub test_descriptors: Vec<reml_contracts::testing::MirTestDescriptor>,
    /// Function definitions in the module.
    pub functions: Vec<MirFunction>,
    /// Declarations needed to lay out sum types in the module.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sum_types: Vec<reml_mir::MirSumType>,
    /// C 互換構造体の宣言順のフィールド型。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub c_structs: Vec<reml_contracts::target_layout::c_struct::CStructDeclaration>,
    /// 型宣言を展開すると同期資源を所有する具体的な型。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sync_owner_types: Vec<String>,
    /// Active pattern definitions.
    pub active_patterns: Vec<MirActivePattern>,
    /// Module binding definitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub module_bindings: Vec<MirModuleBinding>,
    /// Extern definitions.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub externs: Vec<MirExtern>,
    /// Type class dictionary references.
    pub dict_refs: Vec<typed::DictRef>,
    /// Implementation block summaries.
    pub impls: BTreeMap<String, MirImplSpec>,
    /// Qualified call resolution details.
    pub qualified_calls: BTreeMap<String, MirQualifiedCall>,
    /// Duplicate implementation resolution entries.
    pub impl_registry_duplicates: Vec<String>,
    /// Unresolved implementation entries.
    pub impl_registry_unresolved: Vec<String>,
}

const ENTRY_FUNCTION: &str = "main";
/// Holds the body of a `main` that returns a `Future`.
const ASYNC_ENTRY_BODY: &str = "__reml_async_main";

impl MirModule {
    /// Builds the entry initialization function from linked bindings.
    pub fn rebuild_module_init(&mut self) {
        if let Some(mut init) =
            build_module_init_function(&self.module_bindings, &mut self.qualified_calls)
        {
            attach_allocation_artifact_contract(&mut init);
            self.functions.push(init);
        }
    }

    /// Makes `main` wait for the `Future` it returns and return the resulting value.
    ///
    /// The original function keeps its `Future` type under another name, so other callers of
    /// `main` still receive a `Future`. `is_local` tells whether a reference in the named
    /// function points to a local binding instead of the entry function.
    pub(crate) fn await_entry_future(&mut self, is_local: impl Fn(&str, Span) -> bool) {
        const ENTRY: &str = ENTRY_FUNCTION;
        const BODY: &str = ASYNC_ENTRY_BODY;
        let Some(index) = self.functions.iter().position(|function| {
            function.name == ENTRY && future_result(&function.return_type).is_some()
        }) else {
            return;
        };
        self.redirect_entry_references(BODY, is_local);
        self.rename_entry(index, BODY);
        let body_function = &self.functions[index];
        let mut entry = MirFunction {
            definition: None,
            name: ENTRY.to_string(),
            is_public: body_function.is_public,
            span: body_function.span,
            attributes: Vec::new(),
            allocation_summary_schema: None,
            allocation_summary: reml_mir::MirAllocationSummary::Unknown,
            allocation_evidence: Vec::new(),
            allocation_body_sha256: None,
            capability_requirements: Vec::new(),
            declared_effects: Vec::new(),
            effects: Vec::new(),
            effect_details: None,
            call_effects: None,
            params: body_function.params.clone(),
            generic_layout_params: Vec::new(),
            varargs: body_function.varargs,
            return_type: String::new(),
            is_async: false,
            is_unsafe: false,
            body: 0,
            exprs: Vec::new(),
            dict_ref_ids: Vec::new(),
        };
        let expression = |kind, ty: &str| typed::TypedExpr {
            span: entry.span,
            kind,
            ty: ty.to_string(),
            std_api_id: None,
            runtime_call_id: None,
            factory_layout: None,
            dict_ref_ids: Vec::new(),
        };
        let identifier = |name: &str, ty: &str| {
            let ident = Ident {
                name: name.to_string(),
                span: entry.span,
            };
            expression(typed::TypedExprKind::Identifier { ident }, ty)
        };
        let mut ty = body_function.return_type.clone();
        let parameters = entry
            .params
            .iter()
            .map(|param| param.ty.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let mut value = expression(
            typed::TypedExprKind::Call {
                callee: Box::new(identifier(BODY, &format!("({parameters}) -> {ty}"))),
                args: entry
                    .params
                    .iter()
                    .map(|param| identifier(&param.name, &param.ty))
                    .collect(),
                qualified: None,
                extern_binding: None,
                resolved_function: None,
                invoked_latent_effects: Vec::new(),
                invocation_types: Vec::new(),
                evaluation_order: Vec::new(),
                is_constructor: false,
            },
            &ty,
        );
        // 得た値も `Future` なら、本体を実行しないまま終わらないように続けて待つ。
        while let Some(result) = future_result(&ty).map(str::to_string) {
            let expr = Box::new(value);
            value = expression(typed::TypedExprKind::Await { expr }, &result);
            ty = result;
        }
        let mut builder = MirExprBuilder::new(ENTRY.to_string());
        entry.body = builder.lower_expr(&value);
        let (exprs, calls) = builder.finish();
        entry.exprs = exprs;
        entry.return_type = ty;
        self.qualified_calls.extend(calls);
        self.functions.push(entry);
        self.refresh_allocation_artifact_contracts();
    }

    /// Frees the name `main` for the test harness, which becomes the entry of a test profile.
    ///
    /// A source `main` that a function or a test refers to stays callable under another name.
    /// `is_local` has the same meaning as in [`Self::await_entry_future`].
    pub(crate) fn detach_source_entry(&mut self, is_local: impl Fn(&str, Span) -> bool) {
        const BODY: &str = "__reml_source_main";
        let Some(index) = self
            .functions
            .iter()
            .position(|function| function.name == ENTRY_FUNCTION)
        else {
            return;
        };
        let body = if self
            .functions
            .iter()
            .any(|function| function.name == ASYNC_ENTRY_BODY)
        {
            // `main` only waits for this body. The source refers to the body.
            self.remove_function(ENTRY_FUNCTION);
            ASYNC_ENTRY_BODY
        } else {
            self.rename_entry(index, BODY);
            BODY
        };
        // Local references of the body are recorded under the name `main`.
        self.redirect_entry_references(body, |function, span| {
            let owner = if function == body {
                ENTRY_FUNCTION
            } else {
                function
            };
            is_local(owner, span)
        });
        let referenced = self.functions.iter().any(|function| {
            function.name != body
                && function.exprs.iter().any(|expr| {
                    matches!(&expr.kind, MirExprKind::Identifier { ident } if ident.name == body)
                })
        });
        if !referenced {
            self.remove_function(body);
        }
        self.refresh_allocation_artifact_contracts();
    }

    /// Points references to the entry function at `body`.
    fn redirect_entry_references(&mut self, body: &str, is_local: impl Fn(&str, Span) -> bool) {
        for function in &mut self.functions {
            for expr in &mut function.exprs {
                if let MirExprKind::Identifier { ident } = &mut expr.kind {
                    if ident.name == ENTRY_FUNCTION && !is_local(&function.name, ident.span) {
                        ident.name = body.to_string();
                    }
                }
            }
        }
    }

    /// Renames the entry function at `index` together with the data keyed by its name.
    fn rename_entry(&mut self, index: usize, name: &str) {
        self.qualified_calls = std::mem::take(&mut self.qualified_calls)
            .into_iter()
            .map(|(key, call)| match key.split_once('#') {
                Some((ENTRY_FUNCTION, expression)) => (format!("{name}#{expression}"), call),
                _ => (key, call),
            })
            .collect();
        let function = &mut self.functions[index];
        function.name = name.to_string();
        for requirement in &mut function.capability_requirements {
            requirement.target = name.to_string();
        }
        if let Some(debug) = &mut self.debug {
            for function in &mut debug.functions {
                if function.name == ENTRY_FUNCTION {
                    function.name = name.to_string();
                }
            }
            for location in &mut debug.locations {
                if location.scope.function == ENTRY_FUNCTION {
                    location.scope.function = name.to_string();
                }
            }
        }
    }

    /// Removes a function together with the data keyed by its name.
    fn remove_function(&mut self, name: &str) {
        self.functions.retain(|function| function.name != name);
        self.qualified_calls
            .retain(|key, _| key.split_once('#').is_none_or(|(owner, _)| owner != name));
        if let Some(debug) = &mut self.debug {
            debug.functions.retain(|function| function.name != name);
            debug
                .locations
                .retain(|location| location.scope.function != name);
        }
    }

    /// Reseals allocation body digests after the final pass that changes MIR bodies.
    pub fn refresh_allocation_artifact_contracts(&mut self) {
        for function in &mut self.functions {
            attach_allocation_artifact_contract(function);
        }
    }

    /// Includes the same descriptors used for static discovery in test-profile MIR.
    pub fn attach_test_discovery(
        &mut self,
        artifact: &reml_contracts::testing::TestDiscoveryArtifact,
    ) -> Result<(), &'static str> {
        artifact.validate()?;
        self.test_descriptors = artifact.tests.clone();
        Ok(())
    }

    /// Adds a hidden zero-argument harness and descriptor for the test profile.
    pub fn attach_test_profile(
        &mut self,
        typed: &typed::TypedModule,
        artifact: &reml_contracts::testing::TestDiscoveryArtifact,
    ) -> Result<(), &'static str> {
        artifact.validate()?;
        if typed.tests.len() != artifact.tests.len() {
            return Err("test.harness.missing");
        }
        for descriptor in &artifact.tests {
            let test = typed
                .tests
                .iter()
                .find(|test| test.identifier == descriptor.identifier)
                .ok_or("test.harness.missing")?;
            let mut builder = MirExprBuilder::new(descriptor.harness_symbol.clone());
            let body = builder.lower_expr(&test.body);
            let (exprs, calls) = builder.finish();
            self.qualified_calls.extend(calls);
            let mut harness = MirFunction {
                definition: None,
                name: descriptor.harness_symbol.clone(),
                is_public: false,
                span: test.span,
                attributes: test.attributes.clone(),
                allocation_summary_schema: None,
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                allocation_evidence: Vec::new(),
                allocation_body_sha256: None,
                capability_requirements: test
                    .capability_requirements
                    .iter()
                    .map(
                        |requirement| reml_mir::MirCapabilityRequirement {
                            schema_version: reml_mir::MIR_CAPABILITY_REQUIREMENT_SCHEMA
                                .to_string(),
                            target: descriptor.harness_symbol.clone(),
                            id: Some(requirement.id.clone()),
                            stage: requirement.stage.clone(),
                            compile_grant_stage: None,
                            compile_grant_source: None,
                            runtime_effective_grants: Vec::new(),
                        },
                    )
                    .collect(),
                declared_effects: Vec::new(),
                effects: test.effects.clone(),
                effect_details: None,
                call_effects: None,
                params: Vec::new(),
                generic_layout_params: Vec::new(),
                varargs: false,
                return_type: normalize_mir_type_label(&test.return_type),
                is_async: false,
                is_unsafe: false,
                body,
                exprs,
                dict_ref_ids: test.body.dict_ref_ids.clone(),
            };
            attach_allocation_artifact_contract(&mut harness);
            self.functions.push(harness);
        }
        self.test_descriptors = artifact.tests.clone();
        Ok(())
    }

    /// 実行要求で付与された権限を、MIRの各関数が宣言する要件へ記録する。
    pub fn apply_capability_grants(&mut self, compile_stage: &str, runtime_grants: &[String]) {
        self.apply_capability_grants_with_source(compile_stage, None, runtime_grants);
    }

    /// 付与された権限とコンパイル Stage の設定元を記録する。
    pub fn apply_capability_grants_with_source(
        &mut self,
        compile_stage: &str,
        compile_source: Option<&str>,
        runtime_grants: &[String],
    ) {
        let mut grants = runtime_grants.to_vec();
        fn order(label: &str) -> (Option<reml_mir::CapabilityStage>, &str) {
            use reml_mir::CapabilityStage;
            let (id, stage) = label.split_once(['@', ':']).unwrap_or((label, "stable"));
            (CapabilityStage::parse(stage), id)
        }
        grants.sort_by(|left, right| order(left).cmp(&order(right)).then_with(|| left.cmp(right)));
        grants.dedup();
        for function in &mut self.functions {
            for requirement in &mut function.capability_requirements {
                requirement.compile_grant_stage = Some(compile_stage.to_owned());
                requirement.compile_grant_source = compile_source.map(str::to_owned);
                requirement.runtime_effective_grants = grants.clone();
            }
        }
    }

    /// Lowers assertions to process exit status for a native test entry point.
    ///
    /// `expect` sets a failure flag and continues. `require` becomes an early return that
    /// runs existing defers. This lowering applies only in the test profile.
    pub fn lower_test_harness_exit_status(
        &mut self,
        harness_symbol: &str,
    ) -> Result<(), &'static str> {
        let function = self
            .functions
            .iter_mut()
            .find(|function| function.name == harness_symbol)
            .ok_or("test.harness.missing")?;
        lower_assertions_to_exit_status(function)?;
        attach_allocation_artifact_contract(function);
        Ok(())
    }

    /// Lowers a typed module to MIR.
    ///
    /// The generated module uses [`MIR_SCHEMA_VERSION`] and normalizes type names to MIR spelling.
    ///
    /// # Examples
    ///
    /// ```
    /// use reml_frontend::semantics::mir::{MirModule, MIR_SCHEMA_VERSION};
    /// use reml_frontend::semantics::typed::TypedModule;
    ///
    /// let module = TypedModule::default();
    /// let mir = MirModule::from_typed_module(&module);
    /// assert_eq!(mir.schema_version, MIR_SCHEMA_VERSION);
    /// ```
    pub fn from_typed_module(module: &typed::TypedModule) -> Self {
        let mut mir = Self::lower_without_allocation_contracts(module);
        mir.refresh_allocation_artifact_contracts();
        mir
    }

    /// 割り当て契約のハッシュを付けずに変換する。呼び出し側は、内容を確定した後に
    /// `refresh_allocation_artifact_contracts` を呼ぶ。
    pub(crate) fn lower_without_allocation_contracts(module: &typed::TypedModule) -> Self {
        let mut qualified_calls = BTreeMap::new();
        let mut functions: Vec<MirFunction> = module
            .functions
            .iter()
            .map(|function| {
                let scheme = function
                    .scheme_id
                    .and_then(|scheme_id| module.schemes.get(scheme_id));
                let (mir_function, calls) = lower_function(function, scheme);
                qualified_calls.extend(calls);
                mir_function
            })
            .collect();
        let mut module_bindings = Vec::new();
        if !module.module_bindings.is_empty() {
            for binding in &module.module_bindings {
                let function_name = format!("__reml_module_binding__{}", binding.name);
                let mut builder = MirExprBuilder::new(function_name.clone());
                let body = builder.lower_expr(&binding.value);
                let (exprs, calls) = builder.finish();
                qualified_calls.extend(calls);
                functions.push(MirFunction {
                    definition: None,
                    name: function_name.clone(),
                    is_public: false,
                    span: binding.span,
                    attributes: Vec::new(),
                    allocation_summary_schema: None,
                    allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                    allocation_evidence: Vec::new(),
                    allocation_body_sha256: None,
                    capability_requirements: Vec::new(),
                    declared_effects: Vec::new(),
                    effects: Vec::new(),
                    effect_details: None,
                    call_effects: None,
                    params: Vec::new(),
                    generic_layout_params: Vec::new(),
                    varargs: false,
                    return_type: normalize_mir_type_label(&binding.ty),
                    is_async: false,
                    is_unsafe: false,
                    body,
                    exprs,
                    dict_ref_ids: binding.value.dict_ref_ids.clone(),
                });
                module_bindings.push(MirModuleBinding {
                    name: binding.name.clone(),
                    span: binding.span,
                    ty: normalize_mir_type_label(&binding.ty),
                    function: function_name,
                });
            }
            if let Some(init_fn) =
                build_module_init_function(&module_bindings, &mut qualified_calls)
            {
                functions.push(init_fn);
            }
        }
        let active_patterns = module
            .active_patterns
            .iter()
            .map(|pattern| {
                let (mir_pattern, calls) = lower_active_pattern(pattern);
                qualified_calls.extend(calls);
                mir_pattern
            })
            .collect();
        Self {
            schema_version: MIR_SCHEMA_VERSION,
            producer: MirProducer::frontend(env!("CARGO_PKG_VERSION")),
            target_contract: MirTargetContract::current(),
            graphics_profiles: BTreeMap::new(),
            module: None,
            diagnostics_metadata: BTreeMap::new(),
            run_config: None,
            debug: None,
            plugin_bootstrap: Vec::new(),
            dsl_exports: Vec::new(),
            effect_declarations: module.effect_declarations.clone(),
            execution_graph_schemes: module
                .schemes
                .iter()
                .filter(|scheme| !scheme.execution_graph_types.is_empty())
                .cloned()
                .collect(),
            execution_graphs: module.execution_graphs.clone(),
            test_descriptors: Vec::new(),
            functions,
            sum_types: Vec::new(),
            c_structs: Vec::new(),
            sync_owner_types: Vec::new(),
            active_patterns,
            module_bindings,
            externs: module
                .externs
                .iter()
                .map(|extern_item| MirExtern {
                    name: extern_item.name.clone(),
                    span: extern_item.span,
                    abi: if extern_item.abi.eq_ignore_ascii_case("c") {
                        "C".to_string()
                    } else {
                        "system".to_string()
                    },
                    symbol: extern_item.symbol.clone(),
                    params: extern_item
                        .params
                        .iter()
                        .map(|param| MirExternParam {
                            name: param.name.clone(),
                            ty: param.ty.clone(),
                        })
                        .collect(),
                    return_type: extern_item.return_type.clone(),
                    varargs: extern_item.varargs,
                    calling_convention: extern_item.calling_convention.clone(),
                    target: extern_item.target.clone(),
                    ownership: extern_item.ownership.clone(),
                    ownership_contracts: extern_item.ownership_contracts.clone(),
                    links: extern_item.links.clone(),
                })
                .collect(),
            dict_refs: module.dict_refs.clone(),
            impls: BTreeMap::new(),
            qualified_calls,
            impl_registry_duplicates: Vec::new(),
            impl_registry_unresolved: Vec::new(),
        }
    }

    /// Projects the envelope header as the shared contract passed to the backend.
    pub fn envelope_header(&self) -> MirEnvelopeHeader {
        MirEnvelopeHeader {
            schema_version: Some(self.schema_version.to_string()),
            producer: Some(self.producer.clone()),
            target_contract: Some(self.target_contract.clone()),
            module: self.module.clone(),
            diagnostics_metadata: self.diagnostics_metadata.clone(),
        }
    }
}

fn lower_assertions_to_exit_status(function: &mut MirFunction) -> Result<(), &'static str> {
    const FAILURE_BINDING: &str = "__reml_test_failure_status";

    fn append_expr(
        exprs: &mut Vec<MirExpr>,
        next_id: &mut MirExprId,
        span: Span,
        ty: &str,
        kind: MirExprKind,
    ) -> MirExprId {
        let id = *next_id;
        *next_id += 1;
        exprs.push(MirExpr {
            id,
            span,
            ty: ty.to_string(),
            std_api_id: None,
            runtime_call_id: None,
            dict_ref_ids: Vec::new(),
            callable_layout_types: Vec::new(),
            factory_layout: None,
            kind,
        });
        id
    }

    fn int_literal(value: i64) -> MirExprKind {
        MirExprKind::Literal(Literal {
            value: LiteralKind::Int {
                value: i128::from(value),
                raw: value.to_string(),
                base: IntBase::Base10,
            },
        })
    }

    fn unit_literal() -> MirExprKind {
        MirExprKind::Literal(Literal {
            value: LiteralKind::Unit,
        })
    }

    fn result_status(
        function: &mut MirFunction,
        next_id: &mut MirExprId,
        span: Span,
        value: MirExprId,
        success: MirExprId,
        failure: MirExprId,
    ) -> MirExprId {
        let wildcard = typed::TypedPattern {
            span,
            ty: None,
            kind: typed::TypedPatternKind::Wildcard,
        };
        let err = typed::TypedPattern {
            span,
            ty: Some(function.return_type.clone()),
            kind: typed::TypedPatternKind::Constructor {
                name: "Err".into(),
                args: vec![wildcard.clone()],
            },
        };
        let cases = [(err, failure), (wildcard, success)];
        let arms = cases
            .iter()
            .map(|(pattern, body)| MirMatchArm {
                pattern: lower_pattern(pattern),
                body: *body,
                guard: None,
                alias: None,
            })
            .collect();
        let lowered_arms = cases
            .iter()
            .map(|(pattern, _)| MatchArmLowering {
                pattern: lower_pattern_for_lowering(pattern),
                has_guard: false,
                alias: None,
            })
            .collect();
        append_expr(
            &mut function.exprs,
            next_id,
            span,
            "i64",
            MirExprKind::Match {
                target: value,
                arms,
                lowering: MatchLoweringPlan {
                    owner: function.name.clone(),
                    span,
                    target_type: function.return_type.clone(),
                    arm_count: 2,
                    arms: lowered_arms,
                    coverage: typed::TypedMatchCoverage::default(),
                },
            },
        )
    }

    let mut next_id = function.exprs.iter().map(|expr| expr.id).max().unwrap_or(0) + 1;
    let original_len = function.exprs.len();
    let returns_result = function.return_type.starts_with("Result<");
    let callable_spans = function
        .exprs
        .iter()
        .filter_map(|expr| {
            matches!(
                expr.kind,
                MirExprKind::Lambda { .. } | MirExprKind::Async { .. }
            )
            .then_some(expr.span)
        })
        .collect::<Vec<_>>();
    let result_values = function
        .exprs
        .iter()
        .filter_map(|expr| (returns_result && expr.ty == function.return_type).then_some(expr.id))
        .collect::<std::collections::BTreeSet<_>>();
    let status = append_expr(
        &mut function.exprs,
        &mut next_id,
        function.span,
        "i64",
        MirExprKind::Identifier {
            ident: Ident {
                name: FAILURE_BINDING.into(),
                span: function.span,
            },
        },
    );
    let result_failure = returns_result.then(|| {
        append_expr(
            &mut function.exprs,
            &mut next_id,
            function.span,
            "i64",
            int_literal(1),
        )
    });
    for index in 0..original_len {
        let expr = &function.exprs[index];
        if let MirExprKind::Return { value } = expr.kind {
            let span = expr.span;
            if callable_spans
                .iter()
                .any(|owner| owner.start <= span.start && span.end <= owner.end)
            {
                continue;
            }
            let returned_status = match (value, result_failure) {
                (Some(value), Some(failure)) if result_values.contains(&value) => {
                    result_status(function, &mut next_id, span, value, status, failure)
                }
                (Some(value), _) => append_expr(
                    &mut function.exprs,
                    &mut next_id,
                    span,
                    "i64",
                    MirExprKind::Block {
                        statements: vec![MirStmt {
                            span,
                            kind: MirStmtKind::Expr { expr: value },
                        }],
                        tail: Some(status),
                        defers: Vec::new(),
                        defer_lifo: Vec::new(),
                    },
                ),
                (None, _) => status,
            };
            function.exprs[index].kind = MirExprKind::Return {
                value: Some(returned_status),
            };
            continue;
        }
        let MirExprKind::Block {
            mut statements,
            tail,
            defers,
            defer_lifo,
        } = function.exprs[index].kind.clone()
        else {
            continue;
        };
        let mut changed = false;
        for statement in &mut statements {
            let (condition, required) = match statement.kind {
                MirStmtKind::Expect { condition } => (condition, false),
                MirStmtKind::Require { condition } => (condition, true),
                _ => continue,
            };
            changed = true;
            let unit = append_expr(
                &mut function.exprs,
                &mut next_id,
                statement.span,
                "Unit",
                unit_literal(),
            );
            let one = append_expr(
                &mut function.exprs,
                &mut next_id,
                statement.span,
                "i64",
                int_literal(1),
            );
            let failure = if required {
                append_expr(
                    &mut function.exprs,
                    &mut next_id,
                    statement.span,
                    "Never",
                    MirExprKind::Return { value: Some(one) },
                )
            } else {
                let target = append_expr(
                    &mut function.exprs,
                    &mut next_id,
                    statement.span,
                    "i64",
                    MirExprKind::Identifier {
                        ident: Ident {
                            name: FAILURE_BINDING.to_string(),
                            span: statement.span,
                        },
                    },
                );
                append_expr(
                    &mut function.exprs,
                    &mut next_id,
                    statement.span,
                    "Unit",
                    MirExprKind::Block {
                        statements: vec![MirStmt {
                            span: statement.span,
                            kind: MirStmtKind::Assign { target, value: one },
                        }],
                        tail: Some(unit),
                        defers: Vec::new(),
                        defer_lifo: Vec::new(),
                    },
                )
            };
            let branch = append_expr(
                &mut function.exprs,
                &mut next_id,
                statement.span,
                "Unit",
                MirExprKind::IfElse {
                    condition,
                    then_branch: unit,
                    else_branch: failure,
                },
            );
            statement.kind = MirStmtKind::Expr { expr: branch };
        }
        if changed {
            function.exprs[index].kind = MirExprKind::Block {
                statements,
                tail,
                defers,
                defer_lifo,
            };
        }
    }

    let body_index = function
        .exprs
        .iter()
        .position(|expr| expr.id == function.body)
        .ok_or("test.harness.missing")?;
    let MirExprKind::Block {
        mut statements,
        tail,
        defers,
        defer_lifo,
    } = function.exprs[body_index].kind.clone()
    else {
        return Err("test.harness.invalid_body");
    };
    let span = function.exprs[body_index].span;
    let zero = append_expr(
        &mut function.exprs,
        &mut next_id,
        span,
        "i64",
        int_literal(0),
    );
    statements.insert(
        0,
        MirStmt {
            span,
            kind: MirStmtKind::Let {
                pattern: MirPattern {
                    span,
                    ty: Some("i64".to_string()),
                    kind: MirPatternKind::Var {
                        name: FAILURE_BINDING.to_string(),
                    },
                },
                value: zero,
                mutable: true,
            },
        },
    );
    let mut exit_status = status;
    if let Some(old_tail) = tail {
        let already_present = statements.last().is_some_and(
            |statement| matches!(statement.kind, MirStmtKind::Expr { expr } if expr == old_tail),
        );
        if let Some(failure) = result_failure {
            if already_present {
                statements.pop();
            }
            exit_status = result_status(function, &mut next_id, span, old_tail, status, failure);
        } else if !already_present {
            statements.push(MirStmt {
                span,
                kind: MirStmtKind::Expr { expr: old_tail },
            });
        }
    }
    function.exprs[body_index].ty = "i64".to_string();
    function.exprs[body_index].kind = MirExprKind::Block {
        statements,
        tail: Some(exit_status),
        defers,
        defer_lifo,
    };
    function.return_type = "i64".to_string();
    Ok(())
}

impl Default for MirModule {
    fn default() -> Self {
        Self {
            schema_version: MIR_SCHEMA_VERSION,
            producer: MirProducer::frontend(env!("CARGO_PKG_VERSION")),
            target_contract: MirTargetContract::current(),
            graphics_profiles: BTreeMap::new(),
            module: None,
            diagnostics_metadata: BTreeMap::new(),
            run_config: None,
            debug: None,
            plugin_bootstrap: Vec::new(),
            dsl_exports: Vec::new(),
            effect_declarations: Vec::new(),
            execution_graph_schemes: Vec::new(),
            execution_graphs: Vec::new(),
            test_descriptors: Vec::new(),
            functions: Vec::new(),
            sum_types: Vec::new(),
            c_structs: Vec::new(),
            sync_owner_types: Vec::new(),
            active_patterns: Vec::new(),
            module_bindings: Vec::new(),
            externs: Vec::new(),
            dict_refs: Vec::new(),
            impls: BTreeMap::new(),
            qualified_calls: BTreeMap::new(),
            impl_registry_duplicates: Vec::new(),
            impl_registry_unresolved: Vec::new(),
        }
    }
}

impl TryFrom<&MirExtern> for SharedExternBinding {
    type Error = MirPilotSubsetError;

    fn try_from(extern_item: &MirExtern) -> Result<Self, Self::Error> {
        let abi = match extern_item.abi.as_str() {
            "C" => SharedExternAbi::C,
            "system" => SharedExternAbi::System,
            other => {
                return Err(MirPilotSubsetError::UnsupportedVariant {
                    kind: format!("extern.abi.{other}"),
                });
            }
        };
        Ok(Self {
            name: extern_item.name.clone(),
            span: extern_item.span.into(),
            abi,
            symbol: extern_item.symbol.clone(),
            params: extern_item
                .params
                .iter()
                .map(|param| reml_mir::MirExternParameter {
                    name: param.name.clone(),
                    ty: param.ty.clone(),
                })
                .collect(),
            return_type: Some(extern_item.return_type.clone()),
            varargs: extern_item.varargs,
            calling_convention: extern_item.calling_convention.clone(),
            target: extern_item.target.clone(),
            ownership: extern_item.ownership.clone(),
            ownership_contracts: extern_item.ownership_contracts.clone(),
            links: extern_item.links.clone(),
        })
    }
}

/// Builds a shared debug source map from spans in the MIR module.
pub fn debug_info_from_module_source(
    module: &MirModule,
    input_path: &Path,
    source: &str,
) -> MirDebugInfo {
    let line_starts = compute_line_starts(source);
    let source_path = std::fs::canonicalize(input_path).unwrap_or_else(|_| input_path.into());
    let workspace_relative_path = std::env::current_dir()
        .ok()
        .and_then(|cwd| source_path.strip_prefix(cwd).ok().map(Path::to_path_buf))
        .map(|path| path.to_string_lossy().to_string());
    let source_file = MirDebugSource {
        id: 1,
        path: source_path.to_string_lossy().to_string(),
        workspace_relative_path,
        line_starts: line_starts.clone(),
    };

    let mut functions = Vec::new();
    let mut locations = Vec::new();
    let mut next_location_id = 1usize;
    for function in &module.functions {
        functions.push(MirDebugFunction {
            name: function.name.clone(),
            source: range_from_span(function.span, &line_starts),
        });
        locations.push(MirDebugLocation {
            id: next_location_id,
            kind: "function".to_string(),
            mir_id: None,
            source: range_from_span(function.span, &line_starts),
            scope: MirDebugScope {
                function: function.name.clone(),
            },
            asm_lines: Vec::new(),
        });
        next_location_id += 1;

        for expr in &function.exprs {
            locations.push(MirDebugLocation {
                id: next_location_id,
                kind: "expr".to_string(),
                mir_id: Some(expr.id),
                source: range_from_span(expr.span, &line_starts),
                scope: MirDebugScope {
                    function: function.name.clone(),
                },
                asm_lines: asm_lines(expr, source),
            });
            next_location_id += 1;
        }
    }

    MirDebugInfo {
        schema_version: MIR_DEBUG_SCHEMA_VERSION.to_string(),
        sources: vec![source_file],
        functions,
        locations,
    }
}

/// Builds a debug source map associating every linked MIR function with its original source.
pub fn debug_info_from_module_sources(
    module: &MirModule,
    sources: &[(PathBuf, String, BTreeSet<String>)],
) -> MirDebugInfo {
    let mut debug_sources = Vec::new();
    let mut functions = Vec::new();
    let mut locations = Vec::new();
    let mut next_location_id = 1usize;
    for (index, (input_path, source, function_names)) in sources.iter().enumerate() {
        let file_id = u32::try_from(index + 1).unwrap_or(u32::MAX);
        let line_starts = compute_line_starts(source);
        let source_path = std::fs::canonicalize(input_path).unwrap_or_else(|_| input_path.clone());
        let workspace_relative_path = std::env::current_dir()
            .ok()
            .and_then(|cwd| source_path.strip_prefix(cwd).ok().map(Path::to_path_buf))
            .map(|path| path.to_string_lossy().to_string());
        debug_sources.push(MirDebugSource {
            id: file_id,
            path: source_path.to_string_lossy().to_string(),
            workspace_relative_path,
            line_starts: line_starts.clone(),
        });
        for function in module
            .functions
            .iter()
            .filter(|function| function_names.contains(&function.name))
        {
            let mut source_range = range_from_span(function.span, &line_starts);
            source_range.file_id = file_id;
            functions.push(MirDebugFunction {
                name: function.name.clone(),
                source: source_range,
            });
            locations.push(MirDebugLocation {
                id: next_location_id,
                kind: "function".to_string(),
                mir_id: None,
                source: source_range,
                scope: MirDebugScope {
                    function: function.name.clone(),
                },
                asm_lines: Vec::new(),
            });
            next_location_id += 1;
            for expr in &function.exprs {
                let mut source_range = range_from_span(expr.span, &line_starts);
                source_range.file_id = file_id;
                locations.push(MirDebugLocation {
                    id: next_location_id,
                    kind: "expr".to_string(),
                    mir_id: Some(expr.id),
                    source: source_range,
                    scope: MirDebugScope {
                        function: function.name.clone(),
                    },
                    asm_lines: asm_lines(expr, source),
                });
                next_location_id += 1;
            }
        }
    }
    MirDebugInfo {
        schema_version: MIR_DEBUG_SCHEMA_VERSION.to_string(),
        sources: debug_sources,
        functions,
        locations,
    }
}

/// Finds where each line of an `asm` template starts in the source.
fn asm_lines(expr: &MirExpr, source: &str) -> Vec<u32> {
    let MirExprKind::Asm { .. } = &expr.kind else {
        return Vec::new();
    };
    source
        .get(expr.span.start as usize..expr.span.end as usize)
        .map(crate::parser::asm_template::asm_literal_lines)
        .unwrap_or_default()
        .into_iter()
        .map(|offset| expr.span.start + offset as u32)
        .collect()
}

fn compute_line_starts(source: &str) -> Vec<u32> {
    let mut starts = vec![0];
    for (index, byte) in source.bytes().enumerate() {
        if byte == b'\n' {
            starts.push((index + 1) as u32);
        }
    }
    starts
}

fn range_from_span(span: Span, line_starts: &[u32]) -> MirDebugRange {
    let (start_line, start_column) = line_column_for_offset(span.start, line_starts);
    let (end_line, end_column) = line_column_for_offset(span.end, line_starts);
    MirDebugRange {
        file_id: 1,
        start: span.start,
        end: span.end,
        start_line,
        start_column,
        end_line,
        end_column,
    }
}

fn line_column_for_offset(offset: u32, line_starts: &[u32]) -> (u32, u32) {
    let line_index = match line_starts.binary_search(&offset) {
        Ok(index) => index,
        Err(0) => 0,
        Err(index) => index.saturating_sub(1),
    };
    let line_start = line_starts.get(line_index).copied().unwrap_or(0);
    (
        (line_index + 1) as u32,
        offset.saturating_sub(line_start) + 1,
    )
}

/// Summary of an implementation block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirImplSpec {
    /// The implemented trait name.
    #[serde(default, rename = "trait", skip_serializing_if = "Option::is_none")]
    pub trait_name: Option<String>,
    /// The type receiving the implementation.
    pub target: String,
    /// The associated types.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub associated_types: Vec<MirAssociatedType>,
    /// The associated constants.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub associated_consts: Vec<MirAssociatedConst>,
    /// The method names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub methods: Vec<String>,
    /// The implementation block span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Summary of an associated type.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirAssociatedType {
    /// The associated type name.
    pub name: String,
    /// The concrete associated type.
    pub ty: String,
}

/// Summary of an associated constant.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirAssociatedConst {
    pub name: String,
    pub ty: String,
    pub binding: String,
}

/// Resolution details for a qualified call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirQualifiedCall {
    /// The qualified call kind.
    pub kind: MirQualifiedCallKind,
    /// The owner type or trait name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The callee name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The resolved implementation ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impl_id: Option<String>,
    /// The Self type specified with `via`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explicit_self_type: Option<String>,
    /// The explicit arguments of the trait reference.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trait_arguments: Vec<String>,
    /// Whether the source used the full witness form.
    #[serde(default, skip_serializing_if = "is_false")]
    pub witness_explicit: bool,
    /// Source-independent dispatch identity resolved in the typed AST.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<Box<typed::ResolvedCallIdentity>>,
    /// The receiver evaluation count and argument order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluation: Option<Box<typed::CallEvaluationPlan>>,
    /// The normalized receiver type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receiver_ty: Option<String>,
    /// The implementation candidates.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub impl_candidates: Vec<String>,
    /// The call site span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub span: Option<Span>,
}

/// Kind of qualified call.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MirQualifiedCallKind {
    /// A call to a type method.
    TypeMethod,
    /// A call to a type's associated function.
    TypeAssoc,
    /// A call to a trait method.
    TraitMethod,
    /// An unresolved call kind.
    Unknown,
}

/// A MIR function definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirFunction {
    /// Definition identity retained for a function originating in source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<reml_analysis_model::semantic_query::SemanticDefinitionIdentity>,
    /// The function name.
    pub name: String,
    /// Whether the function is visible outside the module.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_public: bool,
    /// The function definition span.
    pub span: Span,
    /// Function attributes.
    pub attributes: Vec<String>,
    /// Schema for the serialized allocation summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocation_summary_schema: Option<String>,
    /// Conservative summary based on `reml.allocation-summary/1`.
    #[serde(default)]
    pub allocation_summary: reml_mir::MirAllocationSummary,
    /// Direct and transitive evidence based on `reml.allocation-source/1`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allocation_evidence: Vec<reml_mir::MirAllocationEvidence>,
    /// SHA-256 digest linking the function body to its summary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allocation_body_sha256: Option<String>,
    /// Capability requirements propagated across artifact and runtime boundaries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capability_requirements: Vec<reml_mir::MirCapabilityRequirement>,
    /// The canonical effect row declared in the source signature.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub declared_effects: Vec<String>,
    /// 呼び出し元へ公開する効果。注釈があればその上限を公開する。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub effects: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_details: Option<reml_analysis_model::effect_row::FunctionEffectDetails>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_effects: Option<reml_analysis_model::effect_row::CallableEffectRow>,
    /// The parameters.
    pub params: Vec<MirParam>,
    /// Hidden target layout requirement for generic raw operations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generic_layout_params: Vec<reml_mir::MirGenericLayoutParam>,
    /// Whether the function is variadic.
    #[serde(default, skip_serializing_if = "is_false")]
    pub varargs: bool,
    /// The return type.
    pub return_type: String,
    /// Whether the function is async.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_async: bool,
    /// Whether the function is unsafe.
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_unsafe: bool,
    /// The body expression ID.
    pub body: MirExprId,
    /// The expression nodes used by the function.
    pub exprs: Vec<MirExpr>,
    /// Dictionary reference IDs used by the function.
    pub dict_ref_ids: Vec<typed::DictRefId>,
}

/// MIR representation of a module binding.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirModuleBinding {
    /// The binding name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The binding type.
    pub ty: String,
    /// The name of the function that produces the bound value.
    pub function: String,
}

/// MIR representation of an extern definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirExtern {
    /// The extern name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The ABI name.
    pub abi: String,
    /// The linker symbol name.
    pub symbol: String,
    /// The parameter contracts.
    pub params: Vec<MirExternParam>,
    /// The return type.
    pub return_type: String,
    /// Whether it uses C variadic arguments.
    pub varargs: bool,
    /// The normalized calling convention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub calling_convention: Option<String>,
    /// Target triples on which the extern is available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// The unverified ownership request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership: Option<String>,
    /// The verified versioned ownership contract.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ownership_contracts: Vec<reml_mir::MirFfiOwnershipContract>,
    /// Libraries requested with `@link`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<reml_mir::extern_links::MirExternLink>,
}

/// MIR representation of an extern parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirExternParam {
    pub name: String,
    pub ty: String,
}

/// MIR representation of an active pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirActivePattern {
    /// The active pattern name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The active pattern kind.
    pub kind: typed::ActivePatternKind,
    /// The return carrier kind.
    pub return_carrier: typed::ActiveReturnCarrier,
    /// Whether a failed match requires a fallthrough path.
    pub has_miss_path: bool,
    /// The parameters.
    pub params: Vec<MirParam>,
    /// The body expression ID.
    pub body: MirExprId,
    /// The expression nodes.
    pub exprs: Vec<MirExpr>,
    /// Dictionary reference IDs used by the active pattern.
    pub dict_ref_ids: Vec<typed::DictRefId>,
}

/// MIR function parameter information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirParam {
    /// The parameter name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The parameter type.
    pub ty: String,
}

impl From<&MirParam> for MirParameter {
    fn from(param: &MirParam) -> Self {
        Self {
            name: param.name.clone(),
            span: param.span.into(),
            ty: param.ty.clone(),
        }
    }
}

/// Returns `T` when the whole type label is `Future<T>`.
fn future_result(ty: &str) -> Option<&str> {
    let result = ty.trim().strip_prefix("Future<")?.strip_suffix('>')?;
    let mut depth = 0_i32;
    let mut previous = ' ';
    for character in result.chars() {
        match character {
            '<' => depth += 1,
            '>' if previous != '-' => depth -= 1,
            _ => {}
        }
        if depth < 0 {
            return None;
        }
        previous = character;
    }
    Some(result.trim())
}

fn attach_allocation_artifact_contract(function: &mut MirFunction) {
    function.allocation_summary_schema = Some("reml.allocation-summary/1".to_string());
    function.allocation_body_sha256 = None;
    function.allocation_body_sha256 =
        reml_mir::serialized_mir_function_allocation_body_sha256(function).ok();
}

impl TryFrom<&MirFunction> for MirFunctionEnvelope<MirPilotExpr> {
    type Error = MirPilotSubsetError;

    fn try_from(function: &MirFunction) -> Result<Self, Self::Error> {
        let exprs = function
            .exprs
            .iter()
            .map(MirPilotExpr::try_from)
            .collect::<Result<Vec<_>, _>>()?;
        let mut envelope = Self {
            definition: function.definition.clone(),
            name: function.name.clone(),
            is_public: function.is_public,
            span: function.span.into(),
            attributes: function.attributes.clone(),
            allocation_summary_schema: function.allocation_summary_schema.clone(),
            allocation_summary: function.allocation_summary,
            allocation_evidence: function.allocation_evidence.clone(),
            allocation_body_sha256: function.allocation_body_sha256.clone(),
            capability_requirements: function.capability_requirements.clone(),
            declared_effects: function.declared_effects.clone(),
            effects: Some(function.effects.clone()),
            effect_details: function.effect_details.clone(),
            call_effects: function.call_effects.clone(),
            params: function.params.iter().map(MirParameter::from).collect(),
            generic_layout_params: function.generic_layout_params.clone(),
            varargs: function.varargs,
            return_type: function.return_type.clone(),
            is_async: function.is_async,
            is_unsafe: function.is_unsafe,
            body: function.body,
            exprs,
            dict_ref_ids: function.dict_ref_ids.clone(),
        };
        envelope.allocation_body_sha256 = Some(
            reml_mir::serialized_mir_function_allocation_body_sha256(&envelope).map_err(|_| {
                MirPilotSubsetError::NonPrimitiveType {
                    found: "allocation body digest serialization".to_string(),
                }
            })?,
        );
        Ok(envelope)
    }
}

fn shared_active_kind(kind: &typed::ActivePatternKind) -> SharedActivePatternKind {
    match kind {
        typed::ActivePatternKind::Partial => SharedActivePatternKind::Partial,
        typed::ActivePatternKind::Total => SharedActivePatternKind::Total,
    }
}

impl TryFrom<&MirActivePattern> for SharedActivePatternEnvelope<MirPilotExpr> {
    type Error = MirPilotSubsetError;

    fn try_from(active: &MirActivePattern) -> Result<Self, Self::Error> {
        Ok(Self {
            executable: MirExecutableBodyEnvelope {
                name: active.name.clone(),
                span: active.span.into(),
                params: active.params.iter().map(MirParameter::from).collect(),
                body: active.body,
                exprs: active
                    .exprs
                    .iter()
                    .map(MirPilotExpr::try_from)
                    .collect::<Result<Vec<_>, _>>()?,
                dict_ref_ids: active.dict_ref_ids.clone(),
            },
            kind: shared_active_kind(&active.kind),
            return_carrier: match active.return_carrier {
                typed::ActiveReturnCarrier::OptionLike => SharedActiveReturnCarrier::OptionLike,
                typed::ActiveReturnCarrier::Value => SharedActiveReturnCarrier::Value,
            },
            has_miss_path: active.has_miss_path,
        })
    }
}

impl TryFrom<&MirPattern> for SharedPattern {
    type Error = MirPilotSubsetError;

    fn try_from(pattern: &MirPattern) -> Result<Self, Self::Error> {
        let kind = match &pattern.kind {
            MirPatternKind::Wildcard => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Wildcard)
            }
            MirPatternKind::Var { name } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Var { name: name.clone() })
            }
            MirPatternKind::Literal(literal) => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Literal {
                    value: project_scalar_literal(literal)?,
                })
            }
            MirPatternKind::Tuple { elements } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Tuple {
                    elements: project_patterns(elements)?,
                })
            }
            MirPatternKind::Record { fields, has_rest } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Record {
                    fields: fields
                        .iter()
                        .map(|field| {
                            Ok(SharedPatternRecordField {
                                key: field.key.clone(),
                                value: field
                                    .value
                                    .as_deref()
                                    .map(SharedPattern::try_from)
                                    .transpose()?
                                    .map(Box::new),
                            })
                        })
                        .collect::<Result<Vec<_>, MirPilotSubsetError>>()?,
                    has_rest: *has_rest,
                })
            }
            MirPatternKind::Constructor { name, args } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Constructor {
                    name: name.clone(),
                    args: project_patterns(args)?,
                })
            }
            MirPatternKind::Binding { name, pattern } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Binding {
                    name: name.clone(),
                    pattern: Box::new(SharedPattern::try_from(pattern.as_ref())?),
                })
            }
            MirPatternKind::Or { variants } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Or {
                    variants: project_patterns(variants)?,
                })
            }
            MirPatternKind::Slice(slice) => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Slice(SharedSlicePattern {
                    head: project_patterns(&slice.head)?,
                    rest: slice.rest.as_ref().map(|rest| SharedSliceRest {
                        binding: rest.binding.clone(),
                    }),
                    tail: project_patterns(&slice.tail)?,
                }))
            }
            MirPatternKind::Range {
                start,
                end,
                inclusive,
            } => SharedPatternKind::Tagged(SharedTaggedPatternKind::Range {
                start: start
                    .as_deref()
                    .map(SharedPattern::try_from)
                    .transpose()?
                    .map(Box::new),
                end: end
                    .as_deref()
                    .map(SharedPattern::try_from)
                    .transpose()?
                    .map(Box::new),
                inclusive: *inclusive,
            }),
            MirPatternKind::Regex { pattern } => {
                SharedPatternKind::Tagged(SharedTaggedPatternKind::Regex {
                    pattern: pattern.clone(),
                })
            }
            MirPatternKind::Active(call) => SharedPatternKind::Active(SharedActivePatternCall {
                name: call.name.clone(),
                kind: shared_active_kind(&call.kind),
                argument: call
                    .argument
                    .as_deref()
                    .map(SharedPattern::try_from)
                    .transpose()?
                    .map(Box::new),
                input_binding: call.input_binding.clone(),
                miss_target: call.miss_target.as_ref().map(|_| SharedJumpTarget::NextArm),
            }),
        };
        Ok(Self {
            span: pattern.span.into(),
            ty: pattern.ty.clone(),
            kind,
        })
    }
}

fn project_patterns(patterns: &[MirPattern]) -> Result<Vec<SharedPattern>, MirPilotSubsetError> {
    patterns.iter().map(SharedPattern::try_from).collect()
}

/// MIR lambda capture information.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirLambdaCapture {
    /// The captured name.
    pub name: String,
    /// The definition span.
    pub span: Span,
    /// The captured type.
    pub ty: String,
    /// Whether the capture is mutable.
    #[serde(default, skip_serializing_if = "is_false")]
    pub mutable: bool,
}

/// A MIR expression node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirExpr {
    /// The expression node ID.
    pub id: MirExprId,
    /// The expression span.
    pub span: Span,
    /// The expression type.
    pub ty: String,
    /// The standard API ID resolved during type checking.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub std_api_id: Option<StdApiId>,
    /// Stable ID of an internal compiler runtime operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runtime_call_id: Option<RuntimeCallId>,
    /// Dictionary references used by the expression.
    pub dict_ref_ids: Vec<typed::DictRefId>,
    /// 多相ラムダの型変数、または呼び出し位置で具体化した型引数。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub callable_layout_types: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub factory_layout: Option<reml_mir::MirFactoryLayout>,
    /// The expression kind.
    pub kind: MirExprKind,
}

impl TryFrom<&MirExpr> for MirPilotExpr {
    type Error = MirPilotSubsetError;

    fn try_from(expr: &MirExpr) -> Result<Self, Self::Error> {
        let kind = match &expr.kind {
            MirExprKind::Literal(literal) => {
                MirPrimitiveType::try_from(expr.ty.as_str())?;
                MirPilotExprKind::Literal {
                    value: project_scalar_literal(literal)?,
                }
            }
            MirExprKind::Call { callee, args, .. } => MirPilotExprKind::Call {
                callee: *callee,
                args: args.clone(),
            },
            MirExprKind::Match { target, arms, .. } => MirPilotExprKind::Match {
                target: *target,
                arms: arms
                    .iter()
                    .map(|arm| {
                        Ok(SharedMatchArm {
                            pattern: SharedPattern::try_from(&arm.pattern)?,
                            guard: arm.guard,
                            alias: arm.alias.clone(),
                            body: arm.body,
                        })
                    })
                    .collect::<Result<Vec<_>, MirPilotSubsetError>>()?,
            },
            MirExprKind::PerformCall { call } => MirPilotExprKind::PerformCall {
                call: SharedEffectCall {
                    effect_op_id: call.effect_op_id,
                    effect: SharedIdentifier {
                        name: call.effect.name.clone(),
                        span: call.effect.span.into(),
                    },
                    owner: call.owner.clone(),
                    argument: call.argument,
                },
            },
            MirExprKind::Handle { target, handler } => MirPilotExprKind::Handle {
                target: *target,
                handler: project_handler(handler),
            },
            MirExprKind::Resume { value } => MirPilotExprKind::Resume { value: *value },
            MirExprKind::EffectBlock { body } => MirPilotExprKind::EffectBlock { body: *body },
            MirExprKind::Unsafe { body } => MirPilotExprKind::Unsafe { body: *body },
            MirExprKind::Asm {
                template,
                outputs,
                inputs,
                clobbers,
                options,
            } => MirPilotExprKind::Asm {
                template: template.clone(),
                outputs: outputs
                    .iter()
                    .map(|output| SharedAsmOutput {
                        constraint: output.constraint.clone(),
                        target: output.target,
                        operand_type: Some(output.operand_type.clone()),
                        writeback: Some(output.writeback),
                    })
                    .collect(),
                inputs: inputs
                    .iter()
                    .map(|input| SharedAsmInput {
                        constraint: input.constraint.clone(),
                        expr: input.expr,
                        operand_type: Some(input.operand_type.clone()),
                    })
                    .collect(),
                clobbers: clobbers.clone(),
                options: options
                    .iter()
                    .map(|option| match option.as_str() {
                        "volatile" => Ok(SharedAsmOption::Volatile),
                        "sideeffect" => Ok(SharedAsmOption::SideEffect),
                        "alignstack" => Ok(SharedAsmOption::AlignStack),
                        "align_stack" => Ok(SharedAsmOption::AlignStackAlias),
                        other => Err(MirPilotSubsetError::UnsupportedVariant {
                            kind: format!("asm.option.{other}"),
                        }),
                    })
                    .collect::<Result<Vec<_>, _>>()?,
            },
            MirExprKind::LlvmIr {
                result_type,
                result_abi,
                template,
                inputs,
                input_types,
            } => MirPilotExprKind::LlvmIr {
                result_type: result_type.clone(),
                result_abi: Some(result_abi.clone()),
                template: template.clone(),
                inputs: inputs.clone(),
                input_types: input_types.clone(),
            },
            other => {
                return Err(MirPilotSubsetError::OutsidePilot {
                    kind: mir_expr_kind_label(other).to_string(),
                });
            }
        };
        Ok(Self {
            id: expr.id,
            ty: expr.ty.clone(),
            kind,
        })
    }
}

fn project_handler(handler: &MirHandlerDecl) -> SharedHandlerDecl {
    SharedHandlerDecl {
        name: handler.name.clone(),
        owner: handler.owner.clone(),
        entries: handler
            .entries
            .iter()
            .map(|entry| match entry {
                MirHandlerEntry::Operation {
                    name,
                    params,
                    body,
                    span,
                } => SharedHandlerEntry::Operation {
                    name: name.clone(),
                    params: params.iter().map(MirParameter::from).collect(),
                    body: *body,
                    span: (*span).into(),
                },
                MirHandlerEntry::Return {
                    value_ident,
                    body,
                    span,
                } => SharedHandlerEntry::Return {
                    value_ident: value_ident.clone(),
                    body: *body,
                    span: (*span).into(),
                },
            })
            .collect(),
        span: handler.span.into(),
        effect_meta: handler.effect_meta.as_ref().map(|meta| SharedEffectMeta {
            effect_tag: meta.effect_tag.clone(),
            stage: meta.stage.clone(),
            capability_id: meta.capability_id.clone(),
        }),
    }
}

fn project_scalar_literal(literal: &Literal) -> Result<MirScalarLiteral, MirPilotSubsetError> {
    match &literal.value {
        LiteralKind::Int { value, raw, base } => Ok(MirScalarLiteral::Int {
            value: *value,
            raw: raw.clone(),
            base: match base {
                crate::parser::ast::IntBase::Base2 => MirIntBase::Base2,
                crate::parser::ast::IntBase::Base8 => MirIntBase::Base8,
                crate::parser::ast::IntBase::Base10 => MirIntBase::Base10,
                crate::parser::ast::IntBase::Base16 => MirIntBase::Base16,
            },
        }),
        LiteralKind::Float { raw } => Ok(MirScalarLiteral::Float { raw: raw.clone() }),
        LiteralKind::Char { value } => Ok(MirScalarLiteral::Char {
            value: value.clone(),
        }),
        LiteralKind::String { value, string_kind } => Ok(MirScalarLiteral::String {
            value: value.clone(),
            string_kind: match string_kind {
                crate::parser::ast::StringKind::Normal => MirStringKind::Normal,
                crate::parser::ast::StringKind::Raw => MirStringKind::Raw,
                crate::parser::ast::StringKind::Multiline => MirStringKind::Multiline,
                crate::parser::ast::StringKind::C => MirStringKind::C,
            },
        }),
        LiteralKind::Bool { value } => Ok(MirScalarLiteral::Bool { value: *value }),
        LiteralKind::Unit => Ok(MirScalarLiteral::Unit),
        LiteralKind::Bytes { .. }
        | LiteralKind::Tuple { .. }
        | LiteralKind::Array { .. }
        | LiteralKind::Repeat { .. }
        | LiteralKind::Buffer { .. }
        | LiteralKind::Set { .. }
        | LiteralKind::Record { .. } => Err(MirPilotSubsetError::OutsidePilot {
            kind: "composite_literal".to_string(),
        }),
    }
}

fn mir_expr_kind_label(kind: &MirExprKind) -> &'static str {
    match kind {
        MirExprKind::Literal(_) => "literal",
        MirExprKind::Call { .. } => "call",
        _ => "non_pilot_expression",
    }
}

/// A MIR statement node.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirStmt {
    /// The statement span.
    pub span: Span,
    /// The statement kind.
    pub kind: MirStmtKind,
}

/// Kind of MIR statement.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirStmtKind {
    /// A binding statement.
    Let {
        /// The binding pattern.
        pattern: MirPattern,
        /// The bound value's expression ID.
        value: MirExprId,
        /// Whether the binding is mutable.
        mutable: bool,
    },
    /// An expression statement.
    Expr {
        /// The ID of the expression to evaluate.
        expr: MirExprId,
    },
    /// An assignment statement.
    Assign {
        /// The assignment target expression ID.
        target: MirExprId,
        /// The expression ID of the value to assign.
        value: MirExprId,
    },
    /// A defer statement.
    Defer {
        /// The ID of the expression evaluated later.
        expr: MirExprId,
    },
    /// A test assertion that permits execution to continue.
    Expect { condition: MirExprId },
    /// A test assertion that stops the test body on failure.
    Require { condition: MirExprId },
}

/// Kind of MIR expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirExprKind {
    /// A literal expression.
    Literal(Literal),
    /// An explicit cast.
    AsCast {
        /// The expression ID of the cast operand.
        expr: MirExprId,
        /// The cast target.
        target: typed::CastTarget,
    },
    /// A format call.
    FormatCall {
        /// The format template.
        template: String,
        /// The argument expression IDs.
        args: Vec<MirExprId>,
    },
    /// An identifier reference.
    Identifier {
        /// The referenced identifier.
        ident: Ident,
    },
    /// Source of a typed C function pointer.
    ExternAddress {
        binding: String,
    },
    /// C の呼出規約で Reml の関数を呼ぶ中継の番地。
    FunctionAddress {
        function: MirExprId,
    },
    /// A function call.
    Call {
        /// The callee expression ID.
        callee: MirExprId,
        /// The argument expression IDs.
        args: Vec<MirExprId>,
        /// The extern binding name resolved during type checking.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        extern_binding: Option<String>,
    },
    /// A lambda expression.
    Lambda {
        /// The parameters.
        params: Vec<MirParam>,
        /// The body expression ID.
        body: MirExprId,
        /// The captures.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        captures: Vec<MirLambdaCapture>,
    },
    /// A recursive expression (`rec`).
    Rec {
        /// The ID of the expression being bound recursively.
        target: MirExprId,
        /// The optional recursive binding name.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        ident: Option<Ident>,
    },
    /// A block expression.
    Block {
        /// The statements.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        statements: Vec<MirStmt>,
        /// The optional tail expression.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tail: Option<MirExprId>,
        /// The expressions registered for deferred execution.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        defers: Vec<MirExprId>,
        /// The deferred expressions in last-in, first-out order.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        defer_lifo: Vec<MirExprId>,
    },
    /// A return expression.
    Return {
        /// The optional expression ID of the return value.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        value: Option<MirExprId>,
    },
    /// An error propagation expression.
    Propagate {
        /// The expression ID of the value to propagate.
        expr: MirExprId,
    },
    /// A panic call.
    Panic {
        /// The optional panic argument.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        argument: Option<MirExprId>,
    },
    /// A binary operation.
    Binary {
        /// The spelling of the operator.
        operator: String,
        /// The left operand's expression ID.
        left: MirExprId,
        /// The right operand's expression ID.
        right: MirExprId,
    },
    /// A field reference.
    FieldAccess {
        /// The receiver expression ID.
        target: MirExprId,
        /// The field name.
        field: String,
    },
    /// A tuple element reference.
    TupleAccess {
        /// The tuple expression ID.
        target: MirExprId,
        /// The element index.
        index: u32,
    },
    /// Tuple construction.
    Tuple {
        elements: Vec<MirExprId>,
    },
    /// Array construction with element expression IDs in source order.
    Array {
        elements: Vec<MirExprId>,
    },
    /// 一度だけ評価した値を並べた固定長配列の構築。
    ArrayRepeat {
        value: MirExprId,
        length: u64,
    },
    /// Record construction with field initializers in source order.
    Record {
        fields: Vec<MirRecordField>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        type_name: Option<String>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        c_struct: bool,
    },
    /// An indexing expression.
    Index {
        /// The indexed expression ID.
        target: MirExprId,
        /// The index expression ID.
        index: MirExprId,
    },
    /// A match expression.
    Match {
        /// The scrutinee expression ID.
        target: MirExprId,
        /// The match arms.
        arms: Vec<MirMatchArm>,
        /// The lowering plan.
        lowering: MatchLoweringPlan,
    },
    /// An if-else expression.
    IfElse {
        /// The condition expression ID.
        condition: MirExprId,
        /// The then branch expression ID.
        then_branch: MirExprId,
        /// The else branch expression ID.
        else_branch: MirExprId,
    },
    /// A while loop.
    While {
        /// The loop condition expression ID.
        condition: MirExprId,
        /// The loop body expression ID.
        body: MirExprId,
    },
    WhileMatch {
        matched: MirExprId,
    },
    /// 無条件に反復し、break から値を受け取る。
    Loop {
        body: MirExprId,
    },
    /// Transfer to the exit or next iteration of the nearest loop.
    LoopControl {
        action: reml_mir::MirLoopAction,
    },
    /// 値を評価し、最も内側の無条件ループを抜ける。
    BreakValue {
        value: MirExprId,
    },
    IterOpen {
        source: MirExprId,
    },
    IterNext {
        cursor: MirExprId,
    },
    /// Length of an array evaluated once for a for loop.
    ArrayLength {
        target: MirExprId,
    },
    /// A for loop whose finite source is sealed by the frontend.
    ///
    /// The source pattern and witness accompany the executable lowering.
    For {
        /// The iteration binding pattern.
        pattern: MirPattern,
        /// The finite source expression.
        iterator: MirExprId,
        /// The loop body.
        body: MirExprId,
        /// The witness binding finiteness to the frontend's proof.
        witness: typed::TypedFiniteForWitness,
        /// Common executable lowering of this loop.
        lowered: MirExprId,
    },
    /// An effect invocation.
    PerformCall {
        /// The effect invocation details.
        call: MirEffectCall,
    },
    /// An expression that applies a handler.
    Handle {
        /// The expression ID of the handled expression.
        target: MirExprId,
        /// The handler definition.
        handler: MirHandlerDecl,
    },
    /// A resume expression.
    Resume {
        /// The expression ID of the value passed to resume.
        value: MirExprId,
    },
    /// An effect block.
    EffectBlock {
        /// The block body expression ID.
        body: MirExprId,
    },
    /// An async expression.
    Async {
        /// The async body expression ID.
        body: MirExprId,
        /// Whether the async block captures by move.
        #[serde(default, skip_serializing_if = "is_false")]
        is_move: bool,
    },
    /// An await expression.
    Await {
        /// The awaited expression ID.
        expr: MirExprId,
    },
    /// An unsafe block.
    Unsafe {
        /// The expression ID of the unsafe block body.
        body: MirExprId,
    },
    /// Inline assembly.
    Asm {
        /// The assembly template.
        template: String,
        /// The output operands.
        outputs: Vec<MirAsmOutput>,
        /// The input operands.
        inputs: Vec<MirAsmInput>,
        /// The clobbers.
        clobbers: Vec<String>,
        /// The assembly options.
        options: Vec<String>,
    },
    /// Embedded LLVM IR.
    LlvmIr {
        /// The result type.
        result_type: String,
        /// The result ABI type passed to the backend.
        result_abi: SharedNativeOperandType,
        /// The IR template.
        template: String,
        /// The input expression IDs.
        inputs: Vec<MirExprId>,
        /// The input ABI types in placeholder order.
        input_types: Vec<SharedNativeOperandType>,
    },
    /// An unclassified expression.
    #[serde(rename = "unknown")]
    Unknown,
}

/// MIR representation of an effect invocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirEffectCall {
    /// Stable operation ID independent of its source spelling.
    pub effect_op_id: EffectOpId,
    /// The effect name.
    pub effect: Ident,
    /// Identity of the effect that owns the operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The operation name within its owner.
    pub operation: String,
    /// The resolved handler identity, if available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handler_identity: Option<String>,
    /// The argument expression ID.
    pub argument: MirExprId,
}

/// A MIR handler definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirHandlerDecl {
    /// The handler name.
    pub name: String,
    /// Resolved owner for a standard effect.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// The handler entries.
    pub entries: Vec<MirHandlerEntry>,
    /// The definition span.
    pub span: Span,
    /// Optional effect metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_meta: Option<MirEffectMeta>,
}

/// A MIR handler entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirHandlerEntry {
    /// A handler for an effect operation.
    Operation {
        /// The operation name.
        name: String,
        /// The parameters.
        params: Vec<MirParam>,
        /// The body expression ID.
        body: MirExprId,
        /// The definition span.
        span: Span,
    },
    /// A return handler.
    Return {
        /// The identifier bound to the return value.
        value_ident: String,
        /// The body expression ID.
        body: MirExprId,
        /// The definition span.
        span: Span,
    },
}

/// MIR metadata for an effect.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirEffectMeta {
    /// The optional effect tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect_tag: Option<String>,
    /// The optional stage information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// The optional capability ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capability_id: Option<String>,
}

/// A MIR inline assembly output.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirAsmOutput {
    /// The constraint string.
    pub constraint: String,
    /// The output target expression ID.
    pub target: MirExprId,
    /// The output target ABI type.
    pub operand_type: SharedNativeOperandType,
    /// The writeback strategy for the typed output.
    pub writeback: SharedNativeWritebackMode,
}

/// A MIR inline assembly input.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirAsmInput {
    /// The constraint string.
    pub constraint: String,
    /// The input expression ID.
    pub expr: MirExprId,
    /// The input value's ABI type.
    pub operand_type: SharedNativeOperandType,
}

/// MIR representation of a match arm.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirMatchArm {
    /// The match pattern.
    pub pattern: MirPattern,
    /// The optional guard condition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guard: Option<MirExprId>,
    /// The optional alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    /// The body expression ID.
    pub body: MirExprId,
}

/// MIR representation of a pattern.
#[derive(Debug, Clone)]
pub struct MirPattern {
    /// The pattern span.
    pub span: Span,
    /// The optional pattern type.
    pub ty: Option<String>,
    /// The pattern kind.
    pub kind: MirPatternKind,
}

impl Serialize for MirPattern {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        SharedPattern::try_from(self)
            .map_err(serde::ser::Error::custom)?
            .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MirPattern {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let shared = SharedPattern::deserialize(deserializer)?;
        Ok(mir_pattern_from_shared(shared))
    }
}

fn mir_pattern_from_shared(shared: SharedPattern) -> MirPattern {
    let span = Span::new(shared.span.start, shared.span.end);
    let kind = match shared.kind {
        SharedPatternKind::Tagged(tagged) => match tagged {
            SharedTaggedPatternKind::Wildcard => MirPatternKind::Wildcard,
            SharedTaggedPatternKind::Var { name } => MirPatternKind::Var { name },
            SharedTaggedPatternKind::Literal { value } => {
                MirPatternKind::Literal(literal_from_shared_scalar(value, span))
            }
            SharedTaggedPatternKind::Tuple { elements } => MirPatternKind::Tuple {
                elements: elements.into_iter().map(mir_pattern_from_shared).collect(),
            },
            SharedTaggedPatternKind::Record { fields, has_rest } => MirPatternKind::Record {
                fields: fields
                    .into_iter()
                    .map(|field| MirPatternRecordField {
                        key: field.key,
                        value: field
                            .value
                            .map(|pattern| Box::new(mir_pattern_from_shared(*pattern))),
                    })
                    .collect(),
                has_rest,
            },
            SharedTaggedPatternKind::Constructor { name, args } => MirPatternKind::Constructor {
                name,
                args: args.into_iter().map(mir_pattern_from_shared).collect(),
            },
            SharedTaggedPatternKind::Binding { name, pattern } => MirPatternKind::Binding {
                name,
                pattern: Box::new(mir_pattern_from_shared(*pattern)),
            },
            SharedTaggedPatternKind::Or { variants } => MirPatternKind::Or {
                variants: variants.into_iter().map(mir_pattern_from_shared).collect(),
            },
            SharedTaggedPatternKind::Slice(slice) => MirPatternKind::Slice(MirSlicePattern {
                head: slice.head.into_iter().map(mir_pattern_from_shared).collect(),
                rest: slice.rest.map(|rest| MirSliceRest {
                    binding: rest.binding,
                }),
                tail: slice.tail.into_iter().map(mir_pattern_from_shared).collect(),
            }),
            SharedTaggedPatternKind::Range {
                start,
                end,
                inclusive,
            } => MirPatternKind::Range {
                start: start.map(|pattern| Box::new(mir_pattern_from_shared(*pattern))),
                end: end.map(|pattern| Box::new(mir_pattern_from_shared(*pattern))),
                inclusive,
            },
            SharedTaggedPatternKind::Regex { pattern } => MirPatternKind::Regex { pattern },
        },
        SharedPatternKind::Active(call) => MirPatternKind::Active(MirActivePatternCall {
            name: call.name,
            kind: match call.kind {
                SharedActivePatternKind::Partial => typed::ActivePatternKind::Partial,
                SharedActivePatternKind::Total => typed::ActivePatternKind::Total,
            },
            argument: call
                .argument
                .map(|pattern| Box::new(mir_pattern_from_shared(*pattern))),
            input_binding: call.input_binding,
            miss_target: call.miss_target.map(|_| MirJumpTarget::NextArm),
        }),
    };
    MirPattern {
        span,
        ty: shared.ty,
        kind,
    }
}

fn literal_from_shared_scalar(value: MirScalarLiteral, _span: Span) -> Literal {
    let kind = match value {
        MirScalarLiteral::Int { value, raw, base } => LiteralKind::Int {
            value,
            raw,
            base: match base {
                MirIntBase::Base2 => IntBase::Base2,
                MirIntBase::Base8 => IntBase::Base8,
                MirIntBase::Base10 => IntBase::Base10,
                MirIntBase::Base16 => IntBase::Base16,
            },
        },
        MirScalarLiteral::Float { raw } => LiteralKind::Float { raw },
        MirScalarLiteral::Char { value } => LiteralKind::Char { value },
        MirScalarLiteral::String { value, string_kind } => LiteralKind::String {
            value,
            string_kind: match string_kind {
                MirStringKind::Normal => StringKind::Normal,
                MirStringKind::Raw => StringKind::Raw,
                MirStringKind::Multiline => StringKind::Multiline,
                MirStringKind::C => StringKind::C,
            },
        },
        MirScalarLiteral::Bool { value } => LiteralKind::Bool { value },
        MirScalarLiteral::Unit => LiteralKind::Unit,
    };
    Literal { value: kind }
}

/// Kind of MIR pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MirPatternKind {
    /// A wildcard.
    Wildcard,
    /// A variable binding.
    Var {
        /// The binding name.
        name: String,
    },
    /// A literal.
    Literal(Literal),
    /// A tuple pattern.
    Tuple {
        /// The element patterns.
        elements: Vec<MirPattern>,
    },
    /// A record pattern.
    Record {
        /// The fields.
        fields: Vec<MirPatternRecordField>,
        /// Whether the pattern includes `..`.
        has_rest: bool,
    },
    /// A constructor pattern.
    Constructor {
        /// The constructor name.
        name: String,
        /// The argument patterns.
        args: Vec<MirPattern>,
    },
    /// A binding pattern.
    Binding {
        /// The binding name.
        name: String,
        /// The nested pattern.
        pattern: Box<MirPattern>,
    },
    /// An or-pattern.
    Or {
        /// The alternative patterns.
        variants: Vec<MirPattern>,
    },
    /// A slice pattern.
    Slice(MirSlicePattern),
    /// A range pattern.
    Range {
        /// The optional lower bound pattern.
        start: Option<Box<MirPattern>>,
        /// The optional upper bound pattern.
        end: Option<Box<MirPattern>>,
        /// Whether the upper bound is inclusive.
        inclusive: bool,
    },
    /// A regular expression pattern.
    Regex {
        /// The regular expression string.
        pattern: String,
    },
    /// An active pattern invocation.
    Active(MirActivePatternCall),
}

/// MIR representation of a slice pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirSlicePattern {
    /// The leading element patterns.
    pub head: Vec<MirPattern>,
    /// The optional rest element.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rest: Option<MirSliceRest>,
    /// The trailing element patterns.
    pub tail: Vec<MirPattern>,
}

/// A rest element in a slice pattern.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirSliceRest {
    /// The optional name bound to the rest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binding: Option<String>,
}

/// MIR representation of a record pattern field.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirPatternRecordField {
    /// The field name.
    pub key: String,
    /// The optional field pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Box<MirPattern>>,
}

/// MIR representation of an active pattern invocation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirActivePatternCall {
    /// The active pattern name.
    pub name: String,
    /// The active pattern kind.
    pub kind: typed::ActivePatternKind,
    /// The optional argument pattern.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub argument: Option<Box<MirPattern>>,
    /// The optional name bound to the input.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_binding: Option<String>,
    /// The optional jump target on a failed match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub miss_target: Option<MirJumpTarget>,
}

/// Jump target for a pattern match.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MirJumpTarget {
    /// Continue with the next match arm.
    NextArm,
}

/// Lowering plan for a match expression.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchLoweringPlan {
    /// The lowering owner, such as a function name.
    pub owner: String,
    /// The match expression span.
    pub span: Span,
    /// The scrutinee type.
    pub target_type: String,
    /// The number of arms.
    pub arm_count: usize,
    /// The lowering information for each arm.
    pub arms: Vec<MatchArmLowering>,
    /// The exhaustiveness witness sealed by the type checker.
    pub coverage: typed::TypedMatchCoverage,
}

/// Lowering information for a match arm.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchArmLowering {
    /// The lowered pattern.
    pub pattern: PatternLowering,
    /// Whether the arm has a guard.
    pub has_guard: bool,
    /// The optional alias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
}

/// Summary of pattern lowering.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternLowering {
    /// The pattern kind label.
    pub label: String,
    /// Whether a None result signals a failed match.
    pub miss_on_none: bool,
    /// Whether the pattern always matches.
    pub always_matches: bool,
    /// Lowering summaries for child patterns.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<PatternLowering>,
}

/// Normalizes the complete type label to MIR spelling.
pub(crate) use reml_mir::normalize_mir_type_label;

/// Resolves a typed Reml type to its wire representation in the native ABI contract.
fn native_operand_type(label: &str) -> SharedNativeOperandType {
    let normalized = normalize_mir_type_label(label);
    if normalized == "()" {
        return SharedNativeOperandType::Unit;
    }
    if normalized == "Bool" {
        return SharedNativeOperandType::Integer {
            bits: 1,
            signedness: SharedNativeIntegerSignedness::Unsigned,
        };
    }
    if normalized == "Char" {
        return SharedNativeOperandType::Integer {
            bits: 32,
            signedness: SharedNativeIntegerSignedness::Unsigned,
        };
    }
    for (prefix, signedness) in [
        ('i', SharedNativeIntegerSignedness::Signed),
        ('u', SharedNativeIntegerSignedness::Unsigned),
    ] {
        if let Some(bits) = normalized
            .strip_prefix(prefix)
            .and_then(|value| value.parse::<u16>().ok())
        {
            return SharedNativeOperandType::Integer { bits, signedness };
        }
    }
    if let Some(bits) = normalized
        .strip_prefix('f')
        .and_then(|value| value.parse::<u16>().ok())
    {
        return SharedNativeOperandType::Float { bits };
    }
    if normalized.starts_with("Ptr<") || normalized.starts_with("Ref<") {
        return SharedNativeOperandType::Pointer {
            address_space: 0,
            mutability: if normalized.starts_with("Ptr<") {
                SharedNativePointerMutability::Mut
            } else {
                SharedNativePointerMutability::Const
            },
        };
    }
    SharedNativeOperandType::Aggregate {
        layout_id: normalized,
        pass_mode: SharedNativeAggregatePassMode::Indirect,
    }
}

/// Selects inline assembly output writeback ownership from the ABI type.
fn native_writeback_mode(operand: &SharedNativeOperandType) -> SharedNativeWritebackMode {
    match operand {
        SharedNativeOperandType::Integer { .. } | SharedNativeOperandType::Float { .. } => {
            SharedNativeWritebackMode::Scalar
        }
        SharedNativeOperandType::Pointer { mutability, .. } => match mutability {
            SharedNativePointerMutability::Mut => SharedNativeWritebackMode::Pointer,
            SharedNativePointerMutability::Const => SharedNativeWritebackMode::Reference,
        },
        SharedNativeOperandType::Aggregate {
            pass_mode: SharedNativeAggregatePassMode::Indirect,
            ..
        } => SharedNativeWritebackMode::AggregateIndirect,
        SharedNativeOperandType::Aggregate {
            pass_mode: SharedNativeAggregatePassMode::Direct,
            ..
        }
        | SharedNativeOperandType::Unit => SharedNativeWritebackMode::Scalar,
    }
}

/// Lowers a typed function to MIR and collects qualified calls.
fn lower_function(
    function: &typed::TypedFunction,
    scheme: Option<&typed::SchemeInfo>,
) -> (MirFunction, BTreeMap<String, MirQualifiedCall>) {
    let mut builder = MirExprBuilder::new(function.name.clone());
    let body = builder.lower_callable_body(&function.body, &function.params, &[]);
    let (exprs, qualified_calls) = builder.finish();
    let mir_function = MirFunction {
        definition: Some(function.definition.clone()),
        name: function.name.clone(),
        is_public: function.is_public,
        span: function.span,
        attributes: function.attributes.clone(),
        allocation_summary_schema: None,
        allocation_summary: match function.allocation_summary {
            typed::TypedAllocationSummary::NoAlloc => {
                reml_mir::MirAllocationSummary::NoAlloc
            }
            typed::TypedAllocationSummary::MayAlloc => {
                reml_mir::MirAllocationSummary::MayAlloc
            }
            typed::TypedAllocationSummary::Unknown => {
                reml_mir::MirAllocationSummary::Unknown
            }
        },
        allocation_evidence: function.allocation_evidence.clone(),
        allocation_body_sha256: None,
        capability_requirements: function
            .capability_requirements
            .iter()
            .map(
                |requirement| reml_mir::MirCapabilityRequirement {
                    schema_version: reml_mir::MIR_CAPABILITY_REQUIREMENT_SCHEMA
                        .to_string(),
                    target: function.name.clone(),
                    id: Some(requirement.id.clone()),
                    stage: requirement.stage.clone(),
                    compile_grant_stage: None,
                    compile_grant_source: None,
                    runtime_effective_grants: Vec::new(),
                },
            )
            .collect(),
        declared_effects: function.declared_effects.clone(),
        effects: function.effects.clone(),
        effect_details: function.effect_details.clone(),
        call_effects: function
            .effect_details
            .as_ref()
            .map(|_| function.exported_call_effects(scheme)),
        params: function
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| lower_callable_parameter(index, param))
            .collect(),
        generic_layout_params: scheme
            .into_iter()
            .flat_map(|scheme| scheme.quantifiers.iter())
            // 制約だけに現れる型引数には、呼び出しの引数から配置を渡せない。
            .filter(|type_variable| {
                !function
                    .dict_params
                    .iter()
                    .any(|param| param.target_ty == **type_variable)
                    || function
                        .params
                        .iter()
                        .map(|param| param.ty.as_str())
                        .chain([function.return_type.as_str()])
                        .any(|ty| mentions_type_variable(ty, type_variable))
            })
            .map(|type_variable| reml_mir::MirGenericLayoutParam {
                schema_version: "reml.generic-layout-param/1".to_string(),
                type_variable: type_variable.clone(),
                copy_witness_param: function
                    .dict_params
                    .iter()
                    .find(|param| param.trait_name == "Copy" && param.target_ty == *type_variable)
                    .map(|param| param.name.clone()),
                copy_witness_trait: scheme
                    .and_then(|scheme| {
                        scheme.trait_obligations.iter().find(|obligation| {
                            obligation.trait_name == "Copy"
                                && obligation.target_ty == *type_variable
                        })
                    })
                    .map(|obligation| {
                        format!("{}::{}", obligation.trait_module, obligation.trait_name)
                    }),
                dictionary_params: function
                    .dict_params
                    .iter()
                    .filter(|param| param.target_ty == *type_variable)
                    .map(|param| param.name.clone())
                    .collect(),
            })
            .collect(),
        varargs: function.varargs,
        return_type: normalize_mir_type_label(&function.return_type),
        is_async: function.is_async,
        is_unsafe: function.is_unsafe,
        body,
        exprs,
        dict_ref_ids: function.dict_ref_ids.clone(),
    };
    (mir_function, qualified_calls)
}

/// Generates the initialization function that evaluates module bindings.
fn build_module_init_function(
    bindings: &[MirModuleBinding],
    qualified_calls: &mut BTreeMap<String, MirQualifiedCall>,
) -> Option<MirFunction> {
    if bindings.is_empty() {
        return None;
    }
    let mut statements = Vec::new();
    for binding in bindings {
        let span = binding.span;
        let callee = typed::TypedExpr {
            span,
            kind: typed::TypedExprKind::Identifier {
                ident: Ident {
                    name: binding.function.clone(),
                    span,
                },
            },
            ty: format!("() -> {}", binding.ty),
            std_api_id: None,
            runtime_call_id: None,
            factory_layout: None,
            dict_ref_ids: Vec::new(),
        };
        let call = typed::TypedExpr {
            span,
            kind: typed::TypedExprKind::Call {
                callee: Box::new(callee),
                args: Vec::new(),
                qualified: None,
                extern_binding: None,
                resolved_function: None,
                invoked_latent_effects: Vec::new(),
                invocation_types: Vec::new(),
                evaluation_order: Vec::new(),
                is_constructor: false,
            },
            ty: binding.ty.clone(),
            std_api_id: None,
            runtime_call_id: None,
            factory_layout: None,
            dict_ref_ids: Vec::new(),
        };
        statements.push(typed::TypedStmt {
            span,
            kind: typed::TypedStmtKind::Expr { expr: call },
        });
    }
    let unit_expr = typed::TypedExpr {
        span: Span::default(),
        kind: typed::TypedExprKind::Literal(Literal {
            value: LiteralKind::Unit,
        }),
        ty: "Unit".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        dict_ref_ids: Vec::new(),
    };
    let block_expr = typed::TypedExpr {
        span: Span::default(),
        kind: typed::TypedExprKind::Block {
            comptime: false,
            statements,
            tail: Some(Box::new(unit_expr)),
            defers: Vec::new(),
        },
        ty: "Unit".to_string(),
        std_api_id: None,
        runtime_call_id: None,
        factory_layout: None,
        dict_ref_ids: Vec::new(),
    };
    let mut builder = MirExprBuilder::new("__reml_module_init".to_string());
    let body = builder.lower_expr(&block_expr);
    let (exprs, calls) = builder.finish();
    qualified_calls.extend(calls);
    Some(MirFunction {
        definition: None,
        name: "__reml_module_init".to_string(),
        is_public: false,
        span: Span::default(),
        attributes: Vec::new(),
        allocation_summary_schema: None,
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        allocation_evidence: Vec::new(),
        allocation_body_sha256: None,
        capability_requirements: Vec::new(),
        declared_effects: Vec::new(),
        effects: Vec::new(),
        effect_details: None,
        call_effects: None,
        params: Vec::new(),
        generic_layout_params: Vec::new(),
        varargs: false,
        return_type: normalize_mir_type_label("Unit"),
        is_async: false,
        is_unsafe: false,
        body,
        exprs,
        dict_ref_ids: Vec::new(),
    })
}

/// Lowers a typed active pattern to MIR.
fn lower_active_pattern(
    pattern: &typed::TypedActivePattern,
) -> (MirActivePattern, BTreeMap<String, MirQualifiedCall>) {
    let mut builder = MirExprBuilder::new(pattern.name.clone());
    let body = builder.lower_expr(&pattern.body);
    let (exprs, qualified_calls) = builder.finish();
    let mir_pattern = MirActivePattern {
        name: pattern.name.clone(),
        span: pattern.span,
        kind: pattern.kind.clone(),
        return_carrier: pattern.return_carrier.clone(),
        has_miss_path: pattern.has_miss_path,
        params: pattern
            .params
            .iter()
            .map(|param| MirParam {
                name: param.name.clone(),
                span: param.span,
                ty: normalize_mir_type_label(&param.ty),
            })
            .collect(),
        body,
        exprs,
        dict_ref_ids: pattern.dict_ref_ids.clone(),
    };
    (mir_pattern, qualified_calls)
}

/// Builder that lowers expressions and collects qualified calls.
struct MirExprBuilder {
    /// Owner name used to build qualified call keys.
    owner: String,
    /// The generated expression nodes.
    exprs: Vec<MirExpr>,
    /// The qualified call resolution details.
    qualified_calls: BTreeMap<String, MirQualifiedCall>,
    /// Proof-only loop contracts stored separately from executable expressions.
    /// The element type of a yield in the callable currently being lowered.
    generator_element: Option<String>,
}

impl MirExprBuilder {
    /// Initializes the builder with the given owner name.
    fn new(owner: String) -> Self {
        Self {
            owner,
            exprs: Vec::new(),
            qualified_calls: BTreeMap::new(),
            generator_element: None,
        }
    }

    /// A yielding callable captures its arguments and runs only when its generator advances.
    fn lower_callable_body(
        &mut self,
        body: &typed::TypedExpr,
        params: &[typed::TypedParam],
        captures: &[typed::TypedLambdaCapture],
    ) -> MirExprId {
        let outer_generator = self.generator_element.take();
        let lowered = self.lower_expr(body);
        let lowered = self.bind_callable_patterns(body, lowered, params);
        let Some(element) = std::mem::replace(&mut self.generator_element, outer_generator) else {
            return lowered;
        };
        let span = body.span;
        let result_type = format!("Generator<{element}>");
        let deferred_body = self.push_expr(
            span,
            "()".into(),
            None,
            None,
            Vec::new(),
            MirExprKind::Block {
                statements: vec![MirStmt {
                    span,
                    kind: MirStmtKind::Expr { expr: lowered },
                }],
                tail: None,
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
            None,
        );
        let thunk = self.push_expr(
            span,
            "() -> ()".into(),
            None,
            None,
            Vec::new(),
            MirExprKind::Lambda {
                params: Vec::new(),
                body: deferred_body,
                captures: captures
                    .iter()
                    .map(|capture| MirLambdaCapture {
                        name: capture.name.clone(),
                        span: capture.span,
                        ty: normalize_mir_type_label(&capture.ty),
                        mutable: capture.mutable,
                    })
                    .chain(params.iter().enumerate().map(|(index, param)| {
                        let param = lower_callable_parameter(index, param);
                        MirLambdaCapture {
                            name: param.name,
                            span: param.span,
                            ty: param.ty,
                            mutable: false,
                        }
                    }))
                    .collect(),
            },
            None,
        );
        let factory = self.push_expr(
            span,
            format!("(() -> ()) -> {result_type}"),
            None,
            Some(GENERATOR_FROM_THUNK),
            Vec::new(),
            MirExprKind::Identifier {
                ident: Ident {
                    name: GENERATOR_FROM_THUNK_KEY.into(),
                    span,
                },
            },
            None,
        );
        self.push_expr(
            span,
            result_type,
            None,
            None,
            Vec::new(),
            MirExprKind::Call {
                callee: factory,
                args: vec![thunk],
                extern_binding: None,
            },
            None,
        )
    }

    /// Lowers a typed expression to MIR and returns its expression ID.
    /// Binds the names inside a parameter pattern from its single incoming argument.
    fn bind_callable_patterns(
        &mut self,
        body: &typed::TypedExpr,
        lowered: MirExprId,
        params: &[typed::TypedParam],
    ) -> MirExprId {
        let mut statements = Vec::new();
        for (index, param) in params.iter().enumerate() {
            let Some(pattern) = &param.pattern else {
                continue;
            };
            let param = lower_callable_parameter(index, param);
            let value = self.push_expr(
                param.span,
                param.ty,
                None,
                None,
                Vec::new(),
                MirExprKind::Identifier {
                    ident: Ident {
                        name: param.name,
                        span: param.span,
                    },
                },
                None,
            );
            statements.push(MirStmt {
                span: param.span,
                kind: MirStmtKind::Let {
                    pattern: lower_pattern(pattern),
                    value,
                    mutable: false,
                },
            });
        }
        if statements.is_empty() {
            return lowered;
        }
        self.push_expr(
            body.span,
            body.ty.clone(),
            None,
            None,
            body.dict_ref_ids.clone(),
            MirExprKind::Block {
                statements,
                tail: Some(lowered),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
            None,
        )
    }

    fn lower_expr(&mut self, expr: &typed::TypedExpr) -> MirExprId {
        let kind = match &expr.kind {
            typed::TypedExprKind::Literal(literal) => MirExprKind::Literal(literal.clone()),
            typed::TypedExprKind::Tuple { elements } => MirExprKind::Tuple {
                elements: elements
                    .iter()
                    .map(|element| self.lower_expr(element))
                    .collect(),
            },
            typed::TypedExprKind::Array { elements } => MirExprKind::Array {
                elements: elements
                    .iter()
                    .map(|element| self.lower_expr(element))
                    .collect(),
            },
            typed::TypedExprKind::ArrayRepeat { value, length } => MirExprKind::ArrayRepeat {
                value: self.lower_expr(value),
                length: *length,
            },
            typed::TypedExprKind::Record { fields, type_name } => MirExprKind::Record {
                fields: fields
                    .iter()
                    .map(|(name, value)| MirRecordField {
                        name: name.clone(),
                        value: self.lower_expr(value),
                    })
                    .collect(),
                c_struct: false,
                type_name: type_name.clone(),
            },
            typed::TypedExprKind::InterpolatedString { segments } => {
                let mut template = String::new();
                let mut args = Vec::new();
                for segment in segments {
                    match segment {
                        typed::TypedInterpolatedStringSegment::Text { value } => {
                            template.push_str(&escape_runtime_format_template(value));
                        }
                        typed::TypedInterpolatedStringSegment::Expr { expr } => {
                            template.push_str("{}");
                            args.push(self.lower_expr(expr));
                        }
                    }
                }
                MirExprKind::FormatCall { template, args }
            }
            typed::TypedExprKind::AsCast { expr, target } => MirExprKind::AsCast {
                expr: self.lower_expr(expr),
                target: target.clone(),
            },
            typed::TypedExprKind::FormatCall { template, args, .. } => MirExprKind::FormatCall {
                template: template.clone(),
                args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
            },
            typed::TypedExprKind::Identifier { ident } => {
                let mut ident = ident.clone();
                if let Some(path) = ident.name.strip_prefix(typed::LIST_STORAGE_PREFIX) {
                    ident.name = path.to_owned();
                }
                MirExprKind::Identifier { ident }
            }
            typed::TypedExprKind::ExternAddress { binding } => MirExprKind::ExternAddress {
                binding: binding.clone(),
            },
            typed::TypedExprKind::FunctionAddress { function } => MirExprKind::FunctionAddress {
                function: self.lower_expr(function),
            },
            typed::TypedExprKind::Call {
                callee,
                args,
                qualified: _,
                extern_binding,
                resolved_function: _,
                invoked_latent_effects: _,
                evaluation_order: _,
                is_constructor: _,
                ..
            } => {
                if let typed::TypedExprKind::Identifier { ident } = &callee.kind {
                    if ident.name == "panic" {
                        let argument = args.first().map(|arg| self.lower_expr(arg));
                        MirExprKind::Panic { argument }
                    } else if ident.name == "assert" {
                        let condition = args
                            .first()
                            .map(|arg| self.lower_expr(arg))
                            .expect("typecheck guarantees the assert condition");
                        let then_branch = self.push_expr(
                            expr.span,
                            "Unit".to_string(),
                            None,
                            None,
                            Vec::new(),
                            MirExprKind::Literal(Literal {
                                value: LiteralKind::Unit,
                            }),
                            None,
                        );
                        let message = self.push_expr(
                            expr.span,
                            "Str".to_string(),
                            None,
                            None,
                            Vec::new(),
                            MirExprKind::Literal(Literal {
                                value: LiteralKind::String {
                                    value: "assertion failed".to_string(),
                                    string_kind: StringKind::Normal,
                                },
                            }),
                            None,
                        );
                        let else_branch = self.push_expr(
                            expr.span,
                            "Unit".to_string(),
                            None,
                            None,
                            Vec::new(),
                            MirExprKind::Panic {
                                argument: Some(message),
                            },
                            None,
                        );
                        MirExprKind::IfElse {
                            condition,
                            then_branch,
                            else_branch,
                        }
                    } else {
                        MirExprKind::Call {
                            callee: self.lower_expr(callee),
                            args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
                            extern_binding: extern_binding.clone(),
                        }
                    }
                } else {
                    MirExprKind::Call {
                        callee: self.lower_expr(callee),
                        args: args.iter().map(|arg| self.lower_expr(arg)).collect(),
                        extern_binding: extern_binding.clone(),
                    }
                }
            }
            typed::TypedExprKind::Lambda {
                params,
                body,
                captures,
                ..
            } => MirExprKind::Lambda {
                params: params
                    .iter()
                    .enumerate()
                    .map(|(index, param)| lower_callable_parameter(index, param))
                    .collect(),
                body: self.lower_callable_body(body, params, captures),
                captures: captures
                    .iter()
                    .map(|capture| MirLambdaCapture {
                        name: capture.name.clone(),
                        span: capture.span,
                        ty: capture.ty.clone(),
                        mutable: capture.mutable,
                    })
                    .collect(),
            },
            typed::TypedExprKind::Rec { target, ident } => MirExprKind::Rec {
                target: self.lower_expr(target),
                ident: ident.clone(),
            },
            typed::TypedExprKind::Block {
                statements,
                tail,
                defers,
                ..
            } => {
                let statements = statements
                    .iter()
                    .map(|stmt| self.lower_stmt(stmt))
                    .collect::<Vec<_>>();
                let defers = defers
                    .iter()
                    .map(|defer| self.lower_expr(defer))
                    .collect::<Vec<_>>();
                let defer_lifo = defers.iter().copied().rev().collect::<Vec<_>>();
                MirExprKind::Block {
                    statements,
                    tail: tail.as_ref().map(|tail| self.lower_expr(tail)),
                    defers,
                    defer_lifo,
                }
            }
            typed::TypedExprKind::Return { value } => MirExprKind::Return {
                value: value.as_ref().map(|value| self.lower_expr(value)),
            },
            typed::TypedExprKind::Propagate { expr } => MirExprKind::Propagate {
                expr: self.lower_expr(expr),
            },
            typed::TypedExprKind::Binary {
                operator,
                left,
                right,
            } => MirExprKind::Binary {
                operator: operator.clone(),
                left: self.lower_expr(left),
                right: self.lower_expr(right),
            },
            typed::TypedExprKind::FieldAccess { target, field } => {
                let target_type = target.ty.trim_start_matches('&').trim_start();
                let target_type = target_type.strip_prefix("write ").unwrap_or(target_type).trim_start();
                let id = self.lower_expr(target);
                if field.name == "len" && target_type.starts_with('[') && target_type.ends_with(']') {
                    MirExprKind::ArrayLength { target: id }
                } else {
                    MirExprKind::FieldAccess {
                        target: id,
                        field: field.name.clone(),
                    }
                }
            }
            typed::TypedExprKind::TupleAccess { target, index } => MirExprKind::TupleAccess {
                target: self.lower_expr(target),
                index: *index,
            },
            typed::TypedExprKind::Index { target, index } => MirExprKind::Index {
                target: self.lower_expr(target),
                index: self.lower_expr(index),
            },
            typed::TypedExprKind::Match {
                target,
                arms,
                coverage,
            } => MirExprKind::Match {
                target: self.lower_expr(target),
                arms: arms
                    .iter()
                    .map(|arm| MirMatchArm {
                        pattern: lower_pattern(&arm.pattern),
                        guard: arm.guard.as_ref().map(|guard| self.lower_expr(guard)),
                        alias: arm.alias.clone(),
                        body: self.lower_expr(&arm.body),
                    })
                    .collect(),
                lowering: build_match_lowering(expr.span, target, arms, coverage),
            },
            typed::TypedExprKind::IfElse {
                condition,
                then_branch,
                else_branch,
            } => MirExprKind::IfElse {
                condition: self.lower_expr(condition),
                then_branch: self.lower_expr(then_branch),
                else_branch: self.lower_expr(else_branch),
            },
            typed::TypedExprKind::While {
                pattern,
                condition,
                body,
            } => {
                let condition = self.lower_expr(condition);
                let body = self.lower_expr(body);
                match pattern {
                    Some(pattern) => MirExprKind::WhileMatch {
                        matched: self.lower_while_match(expr.span, condition, pattern, body),
                    },
                    None => MirExprKind::While { condition, body },
                }
            }
            typed::TypedExprKind::Loop { body } => MirExprKind::Loop {
                body: self.lower_expr(body),
            },
            typed::TypedExprKind::LoopControl {
                value: Some(value), ..
            } => MirExprKind::BreakValue {
                value: self.lower_expr(value),
            },
            typed::TypedExprKind::LoopControl {
                action,
                value: None,
            } => MirExprKind::LoopControl { action: *action },
            typed::TypedExprKind::For {
                pattern,
                iterator,
                body,
                witness,
                iter_element,
            } => {
                let iterator = self.lower_expr(iterator);
                let body = self.lower_expr(body);
                if let Some(element) = iter_element {
                    self.lower_iter_for(expr.span, pattern, iterator, body, element)
                } else {
                    let witness = witness
                        .as_deref()
                        .expect("有限列の for には反復の証跡が必要です");
                    let pattern = lower_pattern(pattern);
                    let lowered = self.lower_for(expr.span, &pattern, iterator, body, witness);
                    MirExprKind::For {
                        pattern,
                        iterator,
                        body,
                        witness: witness.clone(),
                        lowered,
                    }
                }
            }
            typed::TypedExprKind::PerformCall { call } => MirExprKind::PerformCall {
                call: MirEffectCall {
                    effect_op_id: EffectOpId::from_manifest_key(&call.effect.name),
                    effect: call.effect.clone(),
                    owner: call.owner.clone(),
                    operation: call.operation.clone(),
                    handler_identity: call.handler_identity.clone(),
                    argument: self.lower_expr(&call.argument),
                },
            },
            typed::TypedExprKind::Resume { value } => MirExprKind::Resume {
                value: self.lower_expr(value),
            },
            typed::TypedExprKind::Handle { target, handler } => MirExprKind::Handle {
                target: self.lower_expr(target),
                handler: lower_handler_decl(handler, self),
            },
            typed::TypedExprKind::EffectBlock { body, .. } => MirExprKind::EffectBlock {
                body: self.lower_expr(body),
            },
            typed::TypedExprKind::Async {
                body,
                is_move: _,
                captures,
            } => {
                let body = self.lower_expr(body);
                // Phase C lowers async to a minimal Future representation, a zero-argument lambda.
                MirExprKind::Lambda {
                    params: Vec::new(),
                    body,
                    captures: captures
                        .iter()
                        .map(|capture| MirLambdaCapture {
                            name: capture.name.clone(),
                            span: capture.span,
                            ty: capture.ty.clone(),
                            mutable: capture.mutable,
                        })
                        .collect(),
                }
            }
            typed::TypedExprKind::Await { expr } => {
                let argument = self.lower_expr(expr);
                MirExprKind::PerformCall {
                    call: MirEffectCall {
                        effect_op_id: EffectOpId::from_manifest_key("effect.async.await.v1"),
                        effect: Ident {
                            name: "effect.async.await".to_string(),
                            span: expr.span,
                        },
                        owner: Some("effect.async".into()),
                        operation: "await".into(),
                        handler_identity: None,
                        argument,
                    },
                }
            }
            typed::TypedExprKind::Yield { expr } => {
                let argument = self.lower_expr(expr);
                self.generator_element
                    .get_or_insert_with(|| self.exprs[argument].ty.clone());
                MirExprKind::PerformCall {
                    call: MirEffectCall {
                        effect_op_id: GENERATOR_YIELD,
                        effect: Ident {
                            name: "effect.generator.yield".to_string(),
                            span: expr.span,
                        },
                        owner: Some("effect.generator".into()),
                        operation: "yield".into(),
                        handler_identity: None,
                        argument,
                    },
                }
            }
            typed::TypedExprKind::Spawn { expr } => {
                let argument = self.lower_expr(expr);
                MirExprKind::PerformCall {
                    call: MirEffectCall {
                        effect_op_id: EffectOpId::from_manifest_key("effect.async.spawn.v1"),
                        effect: Ident {
                            name: "effect.async.spawn".to_string(),
                            span: expr.span,
                        },
                        owner: Some("effect.async".into()),
                        operation: "spawn".into(),
                        handler_identity: None,
                        argument,
                    },
                }
            }
            typed::TypedExprKind::Join { expr: task } => {
                let callee = self.push_expr(
                    expr.span,
                    format!("({}) -> {}", task.ty, expr.ty),
                    expr.std_api_id,
                    None,
                    Vec::new(),
                    MirExprKind::Identifier {
                        ident: Ident {
                            name: "std.concurrency.task.join_task".into(),
                            span: expr.span,
                        },
                    },
                    None,
                );
                MirExprKind::Call {
                    callee,
                    args: vec![self.lower_expr(task)],
                    extern_binding: None,
                }
            }
            typed::TypedExprKind::Unsafe { body } => MirExprKind::Unsafe {
                body: self.lower_expr(body),
            },
            typed::TypedExprKind::Asm {
                template,
                outputs,
                inputs,
                clobbers,
                options,
            } => MirExprKind::Asm {
                template: template.clone(),
                outputs: outputs
                    .iter()
                    .map(|output| {
                        let operand_type = native_operand_type(&output.target.ty);
                        MirAsmOutput {
                            constraint: output.constraint.clone(),
                            target: self.lower_expr(&output.target),
                            writeback: native_writeback_mode(&operand_type),
                            operand_type,
                        }
                    })
                    .collect(),
                inputs: inputs
                    .iter()
                    .map(|input| MirAsmInput {
                        constraint: input.constraint.clone(),
                        expr: self.lower_expr(&input.expr),
                        operand_type: native_operand_type(&input.expr.ty),
                    })
                    .collect(),
                clobbers: clobbers.clone(),
                options: options.clone(),
            },
            typed::TypedExprKind::LlvmIr {
                result_type,
                template,
                inputs,
            } => MirExprKind::LlvmIr {
                result_type: result_type.clone(),
                result_abi: native_operand_type(&expr.ty),
                template: template.clone(),
                inputs: inputs.iter().map(|input| self.lower_expr(input)).collect(),
                input_types: inputs
                    .iter()
                    .map(|input| native_operand_type(&input.ty))
                    .collect(),
            },
            typed::TypedExprKind::Unknown => MirExprKind::Unknown,
        };
        let qualified_call = match &expr.kind {
            typed::TypedExprKind::Call {
                qualified, args, ..
            } => qualified.as_ref().map(|call| {
                let receiver_ty = match call.kind {
                    typed::QualifiedCallKind::TypeMethod
                    | typed::QualifiedCallKind::TraitMethod => {
                        args.first().map(|arg| normalize_mir_type_label(&arg.ty))
                    }
                    _ => None,
                };
                MirQualifiedCall {
                    kind: map_qualified_call_kind(&call.kind),
                    owner: call.owner.clone(),
                    name: call.name.clone(),
                    impl_id: call.impl_id.clone(),
                    explicit_self_type: call
                        .witness
                        .as_ref()
                        .map(|witness| witness.self_type.clone()),
                    trait_arguments: call
                        .witness
                        .as_ref()
                        .map(|witness| witness.trait_arguments.clone())
                        .unwrap_or_default(),
                    witness_explicit: call.witness.is_some(),
                    identity: call.identity.clone(),
                    evaluation: call.evaluation.clone(),
                    receiver_ty,
                    impl_candidates: Vec::new(),
                    span: Some(expr.span),
                }
            }),
            _ => None,
        };
        let layout_types = match (&expr.kind, &kind) {
            (
                typed::TypedExprKind::Call {
                    invocation_types, ..
                },
                MirExprKind::Call { .. },
            ) => invocation_types.as_slice(),
            (
                typed::TypedExprKind::Lambda {
                    layout_parameters, ..
                },
                MirExprKind::Lambda { .. },
            ) => layout_parameters.as_slice(),
            _ => &[],
        };
        let id = self.push_expr(
            expr.span,
            expr.ty.clone(),
            expr.std_api_id,
            expr.runtime_call_id,
            expr.dict_ref_ids.clone(),
            kind,
            qualified_call,
        );
        self.exprs[id].callable_layout_types = layout_types
            .iter()
            .map(|ty| normalize_mir_type_label(ty))
            .collect();
        let mut factory_layout = expr.factory_layout.clone();
        if let Some(reml_mir::MirFactoryLayout::Instantiation { types }) =
            &mut factory_layout
        {
            for ty in types.iter_mut().flatten() {
                *ty = normalize_mir_type_label(ty);
            }
        }
        self.exprs[id].factory_layout = factory_layout;
        if let typed::TypedExprKind::Call {
            callee,
            evaluation_order,
            ..
        } = &expr.kind
        {
            if !evaluation_order.is_empty() {
                let computed_callee =
                    !matches!(callee.kind, typed::TypedExprKind::Identifier { .. });
                return self.order_call_evaluation(id, evaluation_order, computed_callee);
            }
        }
        id
    }

    /// Evaluates explicitly ordered call operands before passing their values in ABI order.
    fn order_call_evaluation(
        &mut self,
        id: MirExprId,
        order: &[usize],
        computed_callee: bool,
    ) -> MirExprId {
        let value = &self.exprs[id];
        let MirExprKind::Call {
            mut callee,
            mut args,
            extern_binding,
        } = value.kind.clone()
        else {
            return id;
        };
        let span = value.span;
        let ty = value.ty.clone();
        let receiver_shuffle = value.std_api_id
            == Some(StdApiId::from_canonical_path("std.random.shuffle"))
            && order == [1, 0];
        let mut statements = Vec::with_capacity(order.len() + usize::from(computed_callee));
        if computed_callee {
            let (statement, reference) = self.bind_call_operand(id, callee, "callee".into());
            statements.push(statement);
            callee = reference;
        }
        for slot in order.iter().copied().chain(order.len()..args.len()) {
            if receiver_shuffle && slot == 0 {
                // 受け手を先に評価済み。乱数源の借用は既存の呼び出しに任せる。
                continue;
            }
            let (statement, reference) = self.bind_call_operand(id, args[slot], slot.to_string());
            statements.push(statement);
            args[slot] = reference;
        }
        self.exprs[id].kind = MirExprKind::Call {
            callee,
            args,
            extern_binding,
        };
        self.push_expr(
            span,
            ty,
            None,
            None,
            Vec::new(),
            MirExprKind::Block {
                statements,
                tail: Some(id),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
            None,
        )
    }

    fn bind_call_operand(
        &mut self,
        call: MirExprId,
        value: MirExprId,
        position: String,
    ) -> (MirStmt, MirExprId) {
        self.bind_internal_operand(format!("__reml_call.{call}.{position}"), value, false)
    }

    fn bind_internal_operand(
        &mut self,
        name: String,
        value: MirExprId,
        mutable: bool,
    ) -> (MirStmt, MirExprId) {
        let operand = &self.exprs[value];
        let span = operand.span;
        let ty = operand.ty.clone();
        let reference = self.push_expr(
            span,
            ty.clone(),
            None,
            None,
            Vec::new(),
            MirExprKind::Identifier {
                ident: Ident {
                    name: name.clone(),
                    span,
                },
            },
            None,
        );
        let statement = MirStmt {
            span,
            kind: MirStmtKind::Let {
                pattern: MirPattern {
                    span,
                    ty: Some(ty),
                    kind: MirPatternKind::Var { name },
                },
                value,
                mutable,
            },
        };
        (statement, reference)
    }

    fn lower_while_match(
        &mut self,
        span: Span,
        target: MirExprId,
        pattern: &typed::TypedPattern,
        body: MirExprId,
    ) -> MirExprId {
        let emit = |builder: &mut Self, ty: &str, kind| {
            builder.push_expr(span, ty.into(), None, None, Vec::new(), kind, None)
        };
        let body = emit(
            self,
            "Unit",
            MirExprKind::Block {
                statements: vec![MirStmt {
                    span,
                    kind: MirStmtKind::Expr { expr: body },
                }],
                tail: None,
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        );
        let stop = emit(
            self,
            "Never",
            MirExprKind::LoopControl {
                action: reml_mir::MirLoopAction::Break,
            },
        );
        let target_type = self.exprs[target].ty.clone();
        let wildcard = typed::TypedPattern {
            span,
            ty: Some(target_type.clone()),
            kind: typed::TypedPatternKind::Wildcard,
        };
        let arms = [(pattern, body), (&wildcard, stop)];
        let lowering = MatchLoweringPlan {
            owner: self.owner.clone(),
            span,
            target_type,
            arm_count: arms.len(),
            arms: arms
                .iter()
                .map(|(pattern, _)| MatchArmLowering {
                    pattern: lower_pattern_for_lowering(pattern),
                    has_guard: false,
                    alias: None,
                })
                .collect(),
            coverage: typed::TypedMatchCoverage::default(),
        };
        emit(
            self,
            "Unit",
            MirExprKind::Match {
                target,
                arms: arms
                    .into_iter()
                    .map(|(pattern, body)| MirMatchArm {
                        pattern: lower_pattern(pattern),
                        body,
                        guard: None,
                        alias: None,
                    })
                    .collect(),
                lowering,
            },
        )
    }

    fn lower_iter_for(
        &mut self,
        span: Span,
        pattern: &typed::TypedPattern,
        source: MirExprId,
        body: MirExprId,
        element: &str,
    ) -> MirExprKind {
        let emit = |builder: &mut Self, ty: String, kind| {
            builder.push_expr(span, ty, None, None, Vec::new(), kind, None)
        };
        let opened = emit(
            self,
            format!("Iter<{element}>"),
            MirExprKind::IterOpen { source },
        );
        let (bind_cursor, cursor) =
            self.bind_internal_operand(format!("__reml_for.{opened}.cursor"), opened, false);
        let option = format!("Option<{element}>");
        let step = emit(self, option.clone(), MirExprKind::IterNext { cursor });
        let some = typed::TypedPattern {
            span,
            ty: Some(option),
            kind: typed::TypedPatternKind::Constructor {
                name: "Some".into(),
                args: vec![pattern.clone()],
            },
        };
        let matched = self.lower_while_match(span, step, &some, body);
        let loop_expr = emit(self, "Unit".into(), MirExprKind::WhileMatch { matched });
        MirExprKind::Block {
            statements: vec![bind_cursor],
            tail: Some(loop_expr),
            defers: Vec::new(),
            defer_lifo: Vec::new(),
        }
    }

    fn lower_for(
        &mut self,
        span: Span,
        pattern: &MirPattern,
        iterator: MirExprId,
        body: MirExprId,
        witness: &typed::TypedFiniteForWitness,
    ) -> MirExprId {
        let element_ty = witness.element_type.as_str();
        if self.exprs[iterator].ty.starts_with("List<") {
            return self.lower_list_for(span, pattern, iterator, body, element_ty);
        }
        let inclusive = witness.source_kind == "inclusive_integer_range";
        let integer_range = inclusive || witness.source_kind == "integer_range";
        let buffer = witness.source_kind == "buffer";
        // 長さと要素を標準関数で読む走査対象。
        let reads = match witness.source_kind.as_str() {
            "buffer" => Some((
                reml_contracts::stdlib::v3::BUFFER_LEN,
                reml_contracts::stdlib::v3::BUFFER_GET,
            )),
            "bytes" => Some((
                reml_contracts::value_reads::BYTES_LEN,
                reml_contracts::value_reads::BYTES_AT,
            )),
            _ => None,
        };
        let loop_id = self.exprs.len();
        let iterator = if buffer {
            self.emit_for_call(
                span, reml_mir::BUFFER_READ_BORROW_SYMBOL,
                None, vec![iterator], &format!("Buffer<{element_ty}>"),
            )
        } else {
            iterator
        };
        // ソースから参照できないように途中にドットを入れる。
        let source_kind = if integer_range { "range" } else { "array" };
        let (bind_source, source) = self.bind_internal_operand(
            format!("__reml_for.{loop_id}.{source_kind}"),
            iterator,
            false,
        );
        if buffer {
            // 束縛は読み取り借用のハンドルを所有し、各操作はそのハンドルを借りる。
            self.exprs[source].ty = format!("&{}", self.exprs[source].ty);
        }
        let emit = |builder: &mut Self, ty: &str, kind| {
            builder.push_expr(span, ty.into(), None, None, Vec::new(), kind, None)
        };
        let index_ty = if integer_range { element_ty } else { "Int" };
        let integer = |builder: &mut Self, value| {
            emit(
                builder,
                index_ty,
                MirExprKind::Literal(Literal {
                    value: LiteralKind::Int {
                        value,
                        raw: value.to_string(),
                        base: IntBase::Base10,
                    },
                }),
            )
        };
        let (start, bound, bound_name) = if integer_range {
            let endpoint = |builder: &mut Self, index| {
                emit(
                    builder,
                    index_ty,
                    MirExprKind::TupleAccess {
                        target: source,
                        index,
                    },
                )
            };
            (endpoint(self, 0), endpoint(self, 1), "end")
        } else if let Some((length, _)) = reads {
            let length = self.emit_for_call(
                span, length, Some(StdApiId::from_canonical_path(length)),
                vec![source], "Int",
            );
            (integer(self, 0), length, "length")
        } else {
            let length = emit(self, "Int", MirExprKind::ArrayLength { target: source });
            (integer(self, 0), length, "length")
        };
        let one = integer(self, 1);
        let (bind_index, index) =
            self.bind_internal_operand(format!("__reml_for.{loop_id}.index"), start, true);
        let (bind_bound, bound) =
            self.bind_internal_operand(format!("__reml_for.{loop_id}.{bound_name}"), bound, false);
        let below_end = emit(
            self,
            "Bool",
            MirExprKind::Binary {
                operator: "<".into(),
                left: index,
                right: bound,
            },
        );
        let mut setup = vec![bind_source, bind_bound, bind_index];
        let (condition, active) = if inclusive {
            let in_range = emit(
                self,
                "Bool",
                MirExprKind::Binary {
                    operator: "<=".into(),
                    left: index,
                    right: bound,
                },
            );
            let (bind_active, active) = self.bind_internal_operand(
                format!("__reml_for.{loop_id}.active"),
                in_range,
                true,
            );
            setup.push(bind_active);
            (active, Some(active))
        } else {
            (below_end, None)
        };
        let item = if integer_range {
            index
        } else if let Some((_, element)) = reads {
            self.emit_for_call(
                span, element, Some(StdApiId::from_canonical_path(element)),
                vec![source, index], element_ty,
            )
        } else {
            emit(
                self,
                element_ty,
                MirExprKind::Index {
                    target: source,
                    index,
                },
            )
        };
        let next = emit(
            self,
            index_ty,
            MirExprKind::Binary {
                operator: "+".into(),
                left: index,
                right: one,
            },
        );
        let mut advance = MirStmt {
            span,
            kind: MirStmtKind::Assign { target: index, value: next },
        };
        if let Some(active) = active {
            let done = emit(
                self,
                "Bool",
                MirExprKind::Literal(Literal { value: LiteralKind::Bool { value: false } }),
            );
            let branch = |builder: &mut Self, statement: MirStmt| {
                emit(builder, "Unit", MirExprKind::Block {
                    statements: vec![statement],
                    tail: None,
                    defers: Vec::new(),
                    defer_lifo: Vec::new(),
                })
            };
            let then_branch = branch(self, advance);
            let else_branch = branch(self, MirStmt {
                span,
                kind: MirStmtKind::Assign { target: active, value: done },
            });
            let update = emit(self, "Unit", MirExprKind::IfElse {
                condition: below_end,
                then_branch,
                else_branch,
            });
            advance = MirStmt { span, kind: MirStmtKind::Expr { expr: update } };
        }
        let iteration = emit(
            self,
            "Unit",
            MirExprKind::Block {
                statements: vec![
                    MirStmt {
                        span,
                        kind: MirStmtKind::Let {
                            pattern: pattern.clone(),
                            value: item,
                            mutable: false,
                        },
                    },
                    // 本体の continue が次の要素に進むよう、先に走査位置を更新する。
                    advance,
                    MirStmt {
                        span,
                        kind: MirStmtKind::Expr { expr: body },
                    },
                ],
                tail: None,
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        );
        let executable = emit(
            self,
            "Unit",
            MirExprKind::While {
                condition,
                body: iteration,
            },
        );
        emit(
            self,
            "Unit",
            MirExprKind::Block {
                statements: setup,
                tail: Some(executable),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        )
    }

    fn emit_for_call(
        &mut self,
        span: Span,
        name: &str,
        api: Option<StdApiId>,
        args: Vec<MirExprId>,
        ty: &str,
    ) -> MirExprId {
        let parameters = args.iter().map(|arg| self.exprs[*arg].ty.as_str()).collect::<Vec<_>>().join(", ");
        let callee = self.push_expr(
            span,
            format!("({parameters}) -> {ty}"),
            api,
            None,
            Vec::new(),
            MirExprKind::Identifier { ident: Ident { name: name.into(), span } },
            None,
        );
        self.push_expr(
            span, ty.into(), api, None, Vec::new(),
            MirExprKind::Call { callee, args, extern_binding: None },
            None,
        )
    }

    fn lower_list_for(
        &mut self,
        span: Span,
        pattern: &MirPattern,
        iterator: MirExprId,
        body: MirExprId,
        element_ty: &str,
    ) -> MirExprId {
        let loop_id = self.exprs.len();
        let list_ty = self.exprs[iterator].ty.clone();
        let tuple_ty = format!("Tuple<{element_ty}, {list_ty}>");
        let option_ty = format!("Option<{tuple_ty}>");
        let tail_name = format!("__reml_for.{loop_id}.tail");
        let item_name = format!("__reml_for.{loop_id}.item");
        let emit = |builder: &mut Self, ty: &str, kind| {
            builder.push_expr(span, ty.into(), None, None, Vec::new(), kind, None)
        };
        let (bind_remaining, remaining) =
            self.bind_internal_operand(format!("__reml_for.{loop_id}.remaining"), iterator, true);
        let id = StdApiId::from_canonical_path("std.collections.list.pop_front");
        let callee = self.push_expr(
            span,
            format!("({list_ty}) -> {option_ty}"),
            Some(id),
            None,
            Vec::new(),
            MirExprKind::Identifier {
                ident: Ident {
                    name: "std.collections.list.pop_front".into(),
                    span,
                },
            },
            None,
        );
        let step = self.push_expr(
            span,
            option_ty.clone(),
            Some(id),
            None,
            Vec::new(),
            MirExprKind::Call {
                callee,
                args: vec![remaining],
                extern_binding: None,
            },
            None,
        );
        let next = emit(
            self,
            &list_ty,
            MirExprKind::Identifier {
                ident: Ident {
                    name: tail_name.clone(),
                    span,
                },
            },
        );
        let item = emit(
            self,
            element_ty,
            MirExprKind::Identifier {
                ident: Ident {
                    name: item_name.clone(),
                    span,
                },
            },
        );
        let iteration = emit(
            self,
            "Unit",
            MirExprKind::Block {
                statements: vec![
                    MirStmt {
                        span,
                        kind: MirStmtKind::Let {
                            pattern: pattern.clone(),
                            value: item,
                            mutable: false,
                        },
                    },
                    MirStmt {
                        span,
                        kind: MirStmtKind::Assign {
                            target: remaining,
                            value: next,
                        },
                    },
                    MirStmt {
                        span,
                        kind: MirStmtKind::Expr { expr: body },
                    },
                ],
                tail: None,
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        );
        let stop = emit(
            self,
            "Never",
            MirExprKind::LoopControl {
                action: reml_mir::MirLoopAction::Break,
            },
        );
        let tuple = MirPattern {
            span,
            ty: Some(tuple_ty),
            kind: MirPatternKind::Tuple {
                elements: vec![
                    MirPattern {
                        span,
                        ty: Some(element_ty.into()),
                        kind: MirPatternKind::Var { name: item_name },
                    },
                    MirPattern {
                        span,
                        ty: Some(list_ty),
                        kind: MirPatternKind::Var { name: tail_name },
                    },
                ],
            },
        };
        let some = MirPattern {
            span,
            ty: Some(option_ty.clone()),
            kind: MirPatternKind::Constructor {
                name: "Some".into(),
                args: vec![tuple],
            },
        };
        let fallback = MirPattern {
            span,
            ty: Some(option_ty.clone()),
            kind: MirPatternKind::Wildcard,
        };
        let lowering = MatchLoweringPlan {
            owner: self.owner.clone(),
            span,
            target_type: option_ty,
            arm_count: 2,
            arms: [("Some", false), ("_", true)]
                .into_iter()
                .map(|(label, always_matches)| MatchArmLowering {
                    pattern: PatternLowering {
                        label: label.into(),
                        miss_on_none: false,
                        always_matches,
                        children: Vec::new(),
                    },
                    has_guard: false,
                    alias: None,
                })
                .collect(),
            coverage: typed::TypedMatchCoverage::default(),
        };
        let match_step = emit(
            self,
            "Unit",
            MirExprKind::Match {
                target: step,
                arms: vec![
                    MirMatchArm {
                        pattern: some,
                        body: iteration,
                        guard: None,
                        alias: None,
                    },
                    MirMatchArm {
                        pattern: fallback,
                        body: stop,
                        guard: None,
                        alias: None,
                    },
                ],
                lowering,
            },
        );
        let condition = emit(
            self,
            "Bool",
            MirExprKind::Literal(Literal {
                value: LiteralKind::Bool { value: true },
            }),
        );
        let loop_expr = emit(
            self,
            "Unit",
            MirExprKind::While {
                condition,
                body: match_step,
            },
        );
        emit(
            self,
            "Unit",
            MirExprKind::Block {
                statements: vec![bind_remaining],
                tail: Some(loop_expr),
                defers: Vec::new(),
                defer_lifo: Vec::new(),
            },
        )
    }

    /// Lowers a typed statement to MIR.
    fn lower_stmt(&mut self, stmt: &typed::TypedStmt) -> MirStmt {
        let kind = match &stmt.kind {
            typed::TypedStmtKind::Let { pattern, value } => MirStmtKind::Let {
                pattern: lower_pattern(pattern),
                value: self.lower_expr(value),
                mutable: false,
            },
            typed::TypedStmtKind::Var { pattern, value } => MirStmtKind::Let {
                pattern: lower_pattern(pattern),
                value: self.lower_expr(value),
                mutable: true,
            },
            typed::TypedStmtKind::Expr { expr } => MirStmtKind::Expr {
                expr: self.lower_expr(expr),
            },
            typed::TypedStmtKind::Assign { target, value, .. } => MirStmtKind::Assign {
                target: self.lower_expr(target),
                value: self.lower_expr(value),
            },
            typed::TypedStmtKind::Defer { expr } => MirStmtKind::Defer {
                expr: self.lower_expr(expr),
            },
            typed::TypedStmtKind::Expect { condition } => MirStmtKind::Expect {
                condition: self.lower_expr(condition),
            },
            typed::TypedStmtKind::Require { condition } => MirStmtKind::Require {
                condition: self.lower_expr(condition),
            },
        };
        MirStmt {
            span: stmt.span,
            kind,
        }
    }

    /// Registers a MIR expression node and returns its ID.
    #[allow(clippy::too_many_arguments)]
    fn push_expr(
        &mut self,
        span: Span,
        ty: String,
        std_api_id: Option<StdApiId>,
        runtime_call_id: Option<RuntimeCallId>,
        dict_ref_ids: Vec<typed::DictRefId>,
        kind: MirExprKind,
        qualified_call: Option<MirQualifiedCall>,
    ) -> MirExprId {
        let id = self.exprs.len();
        let ty = normalize_mir_type_label(&ty);
        if let Some(call) = qualified_call {
            let key = format!("{}#{}", self.owner, id);
            self.qualified_calls.insert(key, call);
        }
        self.exprs.push(MirExpr {
            id,
            span,
            ty,
            std_api_id,
            runtime_call_id,
            dict_ref_ids,
            callable_layout_types: Vec::new(),
            factory_layout: None,
            kind,
        });
        id
    }

    /// Returns the generated result.
    fn finish(self) -> (Vec<MirExpr>, BTreeMap<String, MirQualifiedCall>) {
        (self.exprs, self.qualified_calls)
    }

    /// Removes duplicate resume expressions in the handler body block.
    fn dedupe_handler_body_block(&mut self, body_id: MirExprId) -> MirExprId {
        let should_dedupe = {
            let Some(expr) = self.exprs.get(body_id) else {
                return body_id;
            };
            let MirExprKind::Block {
                statements, tail, ..
            } = &expr.kind
            else {
                return body_id;
            };
            let Some(tail_id) = *tail else {
                return body_id;
            };
            let Some(last_stmt) = statements.last() else {
                return body_id;
            };
            let MirStmtKind::Expr { expr: stmt_expr_id } = last_stmt.kind else {
                return body_id;
            };
            self.is_duplicate_resume(stmt_expr_id, tail_id)
        };
        if should_dedupe {
            if let Some(expr) = self.exprs.get_mut(body_id) {
                if let MirExprKind::Block { statements, .. } = &mut expr.kind {
                    statements.pop();
                }
            }
        }
        body_id
    }

    /// Checks whether consecutive resume expressions are identical.
    fn is_duplicate_resume(&self, stmt_expr_id: MirExprId, tail_id: MirExprId) -> bool {
        if stmt_expr_id == tail_id {
            return true;
        }
        let (Some(stmt_expr), Some(tail_expr)) =
            (self.exprs.get(stmt_expr_id), self.exprs.get(tail_id))
        else {
            return false;
        };
        if stmt_expr.span != tail_expr.span {
            return false;
        }
        matches!(
            (&stmt_expr.kind, &tail_expr.kind),
            (MirExprKind::Resume { .. }, MirExprKind::Resume { .. })
        )
    }
}

fn escape_runtime_format_template(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '{' => escaped.push_str("{{"),
            '}' => escaped.push_str("}}"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

/// Lowers a handler declaration to MIR.
fn lower_handler_decl(
    handler: &typed::TypedHandlerDecl,
    builder: &mut MirExprBuilder,
) -> MirHandlerDecl {
    let entries = handler
        .entries
        .iter()
        .map(|entry| match entry {
            typed::TypedHandlerEntry::Operation {
                name,
                params,
                body,
                span,
            } => MirHandlerEntry::Operation {
                name: name.name.clone(),
                params: params
                    .iter()
                    .enumerate()
                    .map(|(index, param)| MirParam {
                        // 破棄した継続も実行時は末尾のpayload引数に含めない。
                        name: if index + 1 == params.len() && param.name == "_" {
                            "resume".into()
                        } else {
                            param.name.clone()
                        },
                        span: param.span,
                        ty: normalize_mir_type_label(&param.ty),
                    })
                    .collect(),
                body: {
                    let body_id = builder.lower_expr(body);
                    builder.dedupe_handler_body_block(body_id)
                },
                span: *span,
            },
            typed::TypedHandlerEntry::Return {
                value_ident,
                body,
                span,
            } => MirHandlerEntry::Return {
                value_ident: value_ident.name.clone(),
                body: {
                    let body_id = builder.lower_expr(body);
                    builder.dedupe_handler_body_block(body_id)
                },
                span: *span,
            },
        })
        .collect();
    let effect_meta = handler.effect_meta.as_ref().map(|meta| MirEffectMeta {
        effect_tag: meta.effect_tag.as_ref().map(|tag| tag.name.clone()),
        stage: meta.stage.as_ref().map(|stage| stage.label()),
        capability_id: meta.capability_id.clone(),
    });
    MirHandlerDecl {
        name: handler.name.name.clone(),
        owner: handler.owner.clone(),
        entries,
        span: handler.span,
        effect_meta,
    }
}

/// Converts a qualified call classification to its MIR representation.
fn map_qualified_call_kind(kind: &typed::QualifiedCallKind) -> MirQualifiedCallKind {
    match kind {
        typed::QualifiedCallKind::TypeMethod => MirQualifiedCallKind::TypeMethod,
        typed::QualifiedCallKind::TypeAssoc => MirQualifiedCallKind::TypeAssoc,
        typed::QualifiedCallKind::TraitMethod => MirQualifiedCallKind::TraitMethod,
        typed::QualifiedCallKind::Unknown => MirQualifiedCallKind::Unknown,
    }
}

fn lower_callable_parameter(index: usize, param: &typed::TypedParam) -> MirParam {
    MirParam {
        name: if param.pattern.is_some() {
            format!("$parameter${index}")
        } else {
            param.name.clone()
        },
        span: param.span,
        ty: normalize_mir_type_label(&param.ty),
    }
}

/// Lowers a typed pattern to MIR.
fn lower_pattern(pattern: &typed::TypedPattern) -> MirPattern {
    let kind = match &pattern.kind {
        typed::TypedPatternKind::Wildcard => MirPatternKind::Wildcard,
        typed::TypedPatternKind::Var { name } => MirPatternKind::Var { name: name.clone() },
        typed::TypedPatternKind::Literal(literal) => MirPatternKind::Literal(literal.clone()),
        typed::TypedPatternKind::Tuple { elements } => MirPatternKind::Tuple {
            elements: elements.iter().map(lower_pattern).collect(),
        },
        typed::TypedPatternKind::Record { fields, has_rest } => MirPatternKind::Record {
            fields: fields
                .iter()
                .map(|field| MirPatternRecordField {
                    key: field.key.clone(),
                    value: field
                        .value
                        .as_ref()
                        .map(|value| Box::new(lower_pattern(value))),
                })
                .collect(),
            has_rest: *has_rest,
        },
        typed::TypedPatternKind::Constructor { name, args } => MirPatternKind::Constructor {
            name: name.clone(),
            args: args.iter().map(lower_pattern).collect(),
        },
        typed::TypedPatternKind::Binding { name, pattern } => MirPatternKind::Binding {
            name: name.clone(),
            pattern: Box::new(lower_pattern(pattern)),
        },
        typed::TypedPatternKind::Or { variants } => MirPatternKind::Or {
            variants: variants.iter().map(lower_pattern).collect(),
        },
        typed::TypedPatternKind::Slice { elements } => {
            let mut head = Vec::new();
            let mut tail = Vec::new();
            let mut rest = None;
            let mut seen_rest = false;
            for item in elements {
                match item {
                    typed::TypedSlicePatternItem::Element(pat) => {
                        if seen_rest {
                            tail.push(lower_pattern(pat));
                        } else {
                            head.push(lower_pattern(pat));
                        }
                    }
                    typed::TypedSlicePatternItem::Rest { ident } => {
                        seen_rest = true;
                        rest = Some(MirSliceRest {
                            binding: ident.clone(),
                        });
                    }
                }
            }
            MirPatternKind::Slice(MirSlicePattern { head, rest, tail })
        }
        typed::TypedPatternKind::Range {
            start,
            end,
            inclusive,
        } => MirPatternKind::Range {
            start: start.as_ref().map(|value| Box::new(lower_pattern(value))),
            end: end.as_ref().map(|value| Box::new(lower_pattern(value))),
            inclusive: *inclusive,
        },
        typed::TypedPatternKind::Regex { pattern } => MirPatternKind::Regex {
            pattern: pattern.clone(),
        },
        typed::TypedPatternKind::ActivePattern {
            name,
            is_partial,
            argument,
        } => MirPatternKind::Active(MirActivePatternCall {
            name: name.clone(),
            kind: if *is_partial {
                typed::ActivePatternKind::Partial
            } else {
                typed::ActivePatternKind::Total
            },
            argument: argument
                .as_ref()
                .map(|value| Box::new(lower_pattern(value))),
            input_binding: None,
            miss_target: if *is_partial {
                Some(MirJumpTarget::NextArm)
            } else {
                None
            },
        }),
    };
    MirPattern {
        span: pattern.span,
        ty: pattern.ty.clone(),
        kind,
    }
}

/// Builds the lowering plan for a match expression.
fn build_match_lowering(
    match_span: Span,
    target: &typed::TypedExpr,
    arms: &[typed::TypedMatchArm],
    coverage: &typed::TypedMatchCoverage,
) -> MatchLoweringPlan {
    let arms_lowered = arms
        .iter()
        .map(|arm| MatchArmLowering {
            pattern: lower_pattern_for_lowering(&arm.pattern),
            has_guard: arm.guard.is_some(),
            alias: arm.alias.clone(),
        })
        .collect::<Vec<_>>();
    MatchLoweringPlan {
        owner: "<inline match>".to_string(),
        span: match_span,
        target_type: target.ty.clone(),
        arm_count: arms.len(),
        arms: arms_lowered,
        coverage: coverage.clone(),
    }
}

/// Summarizes a pattern for lowering.
fn lower_pattern_for_lowering(pattern: &typed::TypedPattern) -> PatternLowering {
    match &pattern.kind {
        typed::TypedPatternKind::Wildcard => PatternLowering {
            label: "_".to_string(),
            miss_on_none: false,
            always_matches: true,
            children: Vec::new(),
        },
        typed::TypedPatternKind::Var { name } => PatternLowering {
            label: format!("var({})", name),
            miss_on_none: false,
            always_matches: true,
            children: Vec::new(),
        },
        typed::TypedPatternKind::Literal(literal) => PatternLowering {
            label: format!("literal({:?})", literal),
            miss_on_none: false,
            always_matches: false,
            children: Vec::new(),
        },
        typed::TypedPatternKind::Tuple { elements } => PatternLowering {
            label: "tuple".to_string(),
            miss_on_none: false,
            always_matches: false,
            children: elements.iter().map(lower_pattern_for_lowering).collect(),
        },
        typed::TypedPatternKind::Record { fields, has_rest } => {
            let mut children = fields
                .iter()
                .filter_map(|field| {
                    field
                        .value
                        .as_ref()
                        .map(|value| lower_pattern_for_lowering(value))
                })
                .collect::<Vec<_>>();
            if *has_rest {
                children.push(PatternLowering {
                    label: "rest".to_string(),
                    miss_on_none: false,
                    always_matches: true,
                    children: Vec::new(),
                });
            }
            PatternLowering {
                label: "record".to_string(),
                miss_on_none: false,
                always_matches: false,
                children,
            }
        }
        typed::TypedPatternKind::Constructor { name, args } => PatternLowering {
            label: format!("ctor({})", name),
            miss_on_none: false,
            always_matches: false,
            children: args.iter().map(lower_pattern_for_lowering).collect(),
        },
        typed::TypedPatternKind::Binding { name, pattern } => {
            let child = lower_pattern_for_lowering(pattern);
            PatternLowering {
                label: format!("binding(as {})", name),
                miss_on_none: child.miss_on_none,
                always_matches: child.always_matches,
                children: vec![child],
            }
        }
        typed::TypedPatternKind::Or { variants } => {
            let lowered_variants: Vec<_> =
                variants.iter().map(lower_pattern_for_lowering).collect();
            let miss_on_none = lowered_variants.iter().any(|variant| variant.miss_on_none);
            PatternLowering {
                label: "or".to_string(),
                miss_on_none,
                always_matches: false,
                children: lowered_variants,
            }
        }
        typed::TypedPatternKind::Slice { elements } => PatternLowering {
            label: "slice".to_string(),
            miss_on_none: false,
            always_matches: false,
            children: elements
                .iter()
                .map(|item| match item {
                    typed::TypedSlicePatternItem::Element(pat) => lower_pattern_for_lowering(pat),
                    typed::TypedSlicePatternItem::Rest { ident } => PatternLowering {
                        label: ident
                            .as_ref()
                            .map(|name| format!("rest({})", name))
                            .unwrap_or_else(|| "rest".to_string()),
                        miss_on_none: false,
                        always_matches: true,
                        children: Vec::new(),
                    },
                })
                .collect(),
        },
        typed::TypedPatternKind::Range {
            start,
            end,
            inclusive,
        } => {
            let mut children = Vec::new();
            if let Some(start_pat) = start {
                children.push(lower_pattern_for_lowering(start_pat));
            }
            if let Some(end_pat) = end {
                children.push(lower_pattern_for_lowering(end_pat));
            }
            PatternLowering {
                label: if *inclusive {
                    "range(..=)".to_string()
                } else {
                    "range(..)".to_string()
                },
                miss_on_none: false,
                always_matches: false,
                children,
            }
        }
        typed::TypedPatternKind::Regex { pattern } => PatternLowering {
            label: format!("regex({})", pattern),
            miss_on_none: false,
            always_matches: false,
            children: Vec::new(),
        },
        typed::TypedPatternKind::ActivePattern {
            name,
            is_partial,
            argument,
        } => {
            let child = argument.as_ref().map(|arg| lower_pattern_for_lowering(arg));
            PatternLowering {
                label: if *is_partial {
                    format!("active(|{}|_|)", name)
                } else {
                    format!("active(|{}|)", name)
                },
                miss_on_none: *is_partial || child.as_ref().is_some_and(|child| child.miss_on_none),
                always_matches: !*is_partial
                    && child.as_ref().is_none_or(|child| child.always_matches),
                children: child.into_iter().collect(),
            }
        }
    }
}

/// Builds match lowering summaries from a typed module.
///
/// # Examples
///
/// ```
/// use reml_frontend::semantics::mir::build_match_lowerings;
/// use reml_frontend::semantics::typed::TypedModule;
///
/// let module = TypedModule::default();
/// let plans = build_match_lowerings(&module);
/// assert!(plans.is_empty());
/// ```
pub fn build_match_lowerings(module: &typed::TypedModule) -> Vec<MatchLoweringPlan> {
    let mut plans = Vec::new();
    for function in &module.functions {
        collect_match_lowerings_from_expr(
            &function.body,
            &format!("fn {}", function.name),
            &mut plans,
        );
    }
    for active in &module.active_patterns {
        let owner = format!("active {}", active.name);
        collect_match_lowerings_from_expr(&active.body, &owner, &mut plans);
    }
    plans
}

/// Collects match lowering summaries from the expression tree.
fn collect_match_lowerings_from_expr(
    expr: &typed::TypedExpr,
    owner: &str,
    plans: &mut Vec<MatchLoweringPlan>,
) {
    match &expr.kind {
        typed::TypedExprKind::Record { fields, .. } => {
            for (_, value) in fields {
                collect_match_lowerings_from_expr(value, owner, plans);
            }
        }
        typed::TypedExprKind::Tuple { elements } | typed::TypedExprKind::Array { elements } => {
            for element in elements {
                collect_match_lowerings_from_expr(element, owner, plans);
            }
        }
        typed::TypedExprKind::ArrayRepeat { value, .. } => {
            collect_match_lowerings_from_expr(value, owner, plans);
        }
        typed::TypedExprKind::Match {
            target,
            arms,
            coverage,
        } => {
            let lowering = build_match_lowering(expr.span, target, arms, coverage);
            plans.push(MatchLoweringPlan {
                owner: owner.to_string(),
                ..lowering
            });
            collect_match_lowerings_from_expr(target, owner, plans);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    collect_match_lowerings_from_expr(guard, owner, plans);
                }
                collect_match_lowerings_from_expr(&arm.body, owner, plans);
            }
        }
        typed::TypedExprKind::Call {
            callee,
            args,
            qualified: _,
            extern_binding: _,
            resolved_function: _,
            invoked_latent_effects: _,
            evaluation_order: _,
            is_constructor: _,
            ..
        } => {
            collect_match_lowerings_from_expr(callee, owner, plans);
            for arg in args {
                collect_match_lowerings_from_expr(arg, owner, plans);
            }
        }
        typed::TypedExprKind::FieldAccess { target, .. }
        | typed::TypedExprKind::TupleAccess { target, .. } => {
            collect_match_lowerings_from_expr(target, owner, plans);
        }
        typed::TypedExprKind::InterpolatedString { segments } => {
            for segment in segments {
                if let typed::TypedInterpolatedStringSegment::Expr { expr } = segment {
                    collect_match_lowerings_from_expr(expr, owner, plans);
                }
            }
        }
        typed::TypedExprKind::AsCast { expr, .. }
        | typed::TypedExprKind::FunctionAddress { function: expr } => {
            collect_match_lowerings_from_expr(expr, owner, plans);
        }
        typed::TypedExprKind::FormatCall { args, .. } => {
            for arg in args {
                collect_match_lowerings_from_expr(arg, owner, plans);
            }
        }
        typed::TypedExprKind::Index { target, index } => {
            collect_match_lowerings_from_expr(target, owner, plans);
            collect_match_lowerings_from_expr(index, owner, plans);
        }
        typed::TypedExprKind::Binary { left, right, .. } => {
            collect_match_lowerings_from_expr(left, owner, plans);
            collect_match_lowerings_from_expr(right, owner, plans);
        }
        typed::TypedExprKind::IfElse {
            condition,
            then_branch,
            else_branch,
        } => {
            collect_match_lowerings_from_expr(condition, owner, plans);
            collect_match_lowerings_from_expr(then_branch, owner, plans);
            collect_match_lowerings_from_expr(else_branch, owner, plans);
        }
        typed::TypedExprKind::While {
            condition, body, ..
        } => {
            collect_match_lowerings_from_expr(condition, owner, plans);
            collect_match_lowerings_from_expr(body, owner, plans);
        }
        typed::TypedExprKind::For { iterator, body, .. } => {
            collect_match_lowerings_from_expr(iterator, owner, plans);
            collect_match_lowerings_from_expr(body, owner, plans);
        }
        typed::TypedExprKind::Lambda { body, .. } => {
            collect_match_lowerings_from_expr(body, owner, plans);
        }
        typed::TypedExprKind::Rec { target, .. } => {
            collect_match_lowerings_from_expr(target, owner, plans);
        }
        typed::TypedExprKind::Block {
            statements,
            tail,
            defers,
            ..
        } => {
            for stmt in statements {
                collect_match_lowerings_from_stmt(stmt, owner, plans);
            }
            if let Some(tail) = tail {
                collect_match_lowerings_from_expr(tail, owner, plans);
            }
            for defer in defers {
                collect_match_lowerings_from_expr(defer, owner, plans);
            }
        }
        typed::TypedExprKind::Return { value }
        | typed::TypedExprKind::LoopControl { value, .. } => {
            if let Some(value) = value {
                collect_match_lowerings_from_expr(value, owner, plans);
            }
        }
        typed::TypedExprKind::Propagate { expr } => {
            collect_match_lowerings_from_expr(expr, owner, plans);
        }
        typed::TypedExprKind::PerformCall { call } => {
            collect_match_lowerings_from_expr(&call.argument, owner, plans);
        }
        typed::TypedExprKind::Resume { value } => {
            collect_match_lowerings_from_expr(value, owner, plans);
        }
        typed::TypedExprKind::Handle { target, handler } => {
            collect_match_lowerings_from_expr(target, owner, plans);
            for entry in &handler.entries {
                match entry {
                    typed::TypedHandlerEntry::Operation { body, .. }
                    | typed::TypedHandlerEntry::Return { body, .. } => {
                        collect_match_lowerings_from_expr(body, owner, plans);
                    }
                }
            }
        }
        typed::TypedExprKind::Asm {
            outputs, inputs, ..
        } => {
            for output in outputs {
                collect_match_lowerings_from_expr(&output.target, owner, plans);
            }
            for input in inputs {
                collect_match_lowerings_from_expr(&input.expr, owner, plans);
            }
        }
        typed::TypedExprKind::LlvmIr { inputs, .. } => {
            for input in inputs {
                collect_match_lowerings_from_expr(input, owner, plans);
            }
        }
        typed::TypedExprKind::EffectBlock { body, .. }
        | typed::TypedExprKind::Loop { body }
        | typed::TypedExprKind::Async { body, .. }
        | typed::TypedExprKind::Unsafe { body } => {
            collect_match_lowerings_from_expr(body, owner, plans);
        }
        typed::TypedExprKind::Await { expr }
        | typed::TypedExprKind::Yield { expr }
        | typed::TypedExprKind::Spawn { expr }
        | typed::TypedExprKind::Join { expr } => {
            collect_match_lowerings_from_expr(expr, owner, plans);
        }
        typed::TypedExprKind::Literal(_)
        | typed::TypedExprKind::Identifier { .. }
        | typed::TypedExprKind::ExternAddress { .. }
        | typed::TypedExprKind::Unknown => {}
    }
}

/// Collects match lowering summaries from a statement.
fn collect_match_lowerings_from_stmt(
    stmt: &typed::TypedStmt,
    owner: &str,
    plans: &mut Vec<MatchLoweringPlan>,
) {
    match &stmt.kind {
        typed::TypedStmtKind::Let { value, .. } | typed::TypedStmtKind::Var { value, .. } => {
            collect_match_lowerings_from_expr(value, owner, plans);
        }
        typed::TypedStmtKind::Expr { expr } => {
            collect_match_lowerings_from_expr(expr, owner, plans);
        }
        typed::TypedStmtKind::Assign { target, value, .. } => {
            collect_match_lowerings_from_expr(target, owner, plans);
            collect_match_lowerings_from_expr(value, owner, plans);
        }
        typed::TypedStmtKind::Defer { expr } => {
            collect_match_lowerings_from_expr(expr, owner, plans);
        }
        typed::TypedStmtKind::Expect { condition }
        | typed::TypedStmtKind::Require { condition } => {
            collect_match_lowerings_from_expr(condition, owner, plans);
        }
    }
}

#[cfg(test)]
mod shared_contract_tests {
    use reml_mir::MirSpan;
    use super::*;
    use crate::parser::ast::{IntBase, LiteralKind};

    fn expr(id: usize, ty: &str, kind: MirExprKind) -> MirExpr {
        MirExpr {
            id,
            span: Span::new(0, 1),
            ty: ty.to_string(),
            std_api_id: None,
            runtime_call_id: None,
            dict_ref_ids: Vec::new(),
            callable_layout_types: Vec::new(),
            factory_layout: None,
            kind,
        }
    }

    #[test]
    fn module_projects_current_shared_envelope_header() {
        let module = MirModule::default();
        let header = module.envelope_header();
        assert_eq!(header.schema_version.as_deref(), Some(MIR_SCHEMA_VERSION));
        assert_eq!(
            header
                .producer
                .as_ref()
                .map(|producer| producer.name.as_str()),
            Some(reml_mir::MIR_PRODUCER_NAME)
        );
        assert_eq!(
            header
                .target_contract
                .as_ref()
                .map(|target| target.name.as_str()),
            Some(reml_mir::MIR_TARGET_CONTRACT_NAME)
        );
    }

    #[test]
    fn scalar_literal_and_basic_call_project_to_shared_subset() {
        let literal = expr(
            1,
            "i64",
            MirExprKind::Literal(Literal {
                value: LiteralKind::Int {
                    value: 42,
                    raw: "42".to_string(),
                    base: IntBase::Base10,
                },
            }),
        );
        let projected = MirPilotExpr::try_from(&literal).expect("scalar literal should project");
        assert!(matches!(
            projected.kind,
            MirPilotExprKind::Literal {
                value: MirScalarLiteral::Int { value: 42, .. }
            }
        ));

        let call = expr(
            2,
            "i64",
            MirExprKind::Call {
                callee: 0,
                args: vec![1],
                extern_binding: None,
            },
        );
        let projected = MirPilotExpr::try_from(&call).expect("basic call should project");
        assert_eq!(
            projected.kind,
            MirPilotExprKind::Call {
                callee: 0,
                args: vec![1]
            }
        );
    }

    #[test]
    fn effect_handler_variants_project_to_shared_contract() {
        let perform = expr(
            1,
            "i64",
            MirExprKind::PerformCall {
                call: MirEffectCall {
                    effect_op_id: EffectOpId::from_manifest_key("Counter::next"),
                    effect: Ident {
                        name: "Counter::next".into(),
                        span: Span::new(2, 8),
                    },
                    owner: Some("Counter".into()),
                    operation: "next".into(),
                    handler_identity: None,
                    argument: 0,
                },
            },
        );
        let projected = MirPilotExpr::try_from(&perform).expect("perform should project");
        assert!(
            matches!(projected.kind, MirPilotExprKind::PerformCall { call } if call.effect.name == "Counter::next" && call.effect.span == MirSpan { start: 2, end: 8 })
        );

        let handle = expr(
            4,
            "i64",
            MirExprKind::Handle {
                target: 1,
                handler: MirHandlerDecl {
                    name: "Counter".into(),
                    owner: None,
                    entries: vec![MirHandlerEntry::Return {
                        value_ident: "value".into(),
                        body: 3,
                        span: Span::new(5, 9),
                    }],
                    span: Span::new(1, 10),
                    effect_meta: Some(MirEffectMeta {
                        effect_tag: Some("io".into()),
                        stage: None,
                        capability_id: None,
                    }),
                },
            },
        );
        let projected = MirPilotExpr::try_from(&handle).expect("handler should project");
        assert!(
            matches!(projected.kind, MirPilotExprKind::Handle { handler, .. } if handler.effect_meta.as_ref().and_then(|meta| meta.effect_tag.as_deref()) == Some("io"))
        );
        assert!(matches!(
            MirPilotExpr::try_from(&expr(5, "i64", MirExprKind::Resume { value: 2 }))
                .unwrap()
                .kind,
            MirPilotExprKind::Resume { value: 2 }
        ));
        assert!(matches!(
            MirPilotExpr::try_from(&expr(6, "i64", MirExprKind::EffectBlock { body: 4 }))
                .unwrap()
                .kind,
            MirPilotExprKind::EffectBlock { body: 4 }
        ));
    }

    #[test]
    fn extern_and_native_variants_project_to_shared_contract() {
        let extern_item = MirExtern {
            name: "puts".into(),
            span: Span::new(1, 8),
            abi: "C".into(),
            symbol: "puts".into(),
            params: vec![MirExternParam {
                name: "text".into(),
                ty: "Ptr<U8>".into(),
            }],
            return_type: "Int".into(),
            varargs: false,
            calling_convention: Some("c".into()),
            target: None,
            ownership: None,
            ownership_contracts: Vec::new(),
            links: Vec::new(),
        };
        let projected = SharedExternBinding::try_from(&extern_item).expect("extern should project");
        assert_eq!(projected.abi, SharedExternAbi::C);
        assert_eq!(projected.symbol, "puts");
        let native = expr(
            2,
            "()",
            MirExprKind::Asm {
                template: "nop".into(),
                outputs: vec![],
                inputs: vec![MirAsmInput {
                    constraint: "r".into(),
                    expr: 0,
                    operand_type: SharedNativeOperandType::Integer {
                        bits: 64,
                        signedness: SharedNativeIntegerSignedness::Signed,
                    },
                }],
                clobbers: vec!["memory".into()],
                options: vec!["volatile".into()],
            },
        );
        assert!(
            matches!(MirPilotExpr::try_from(&native).unwrap().kind, MirPilotExprKind::Asm { options, .. } if options == vec![SharedAsmOption::Volatile])
        );
        assert!(matches!(
            MirPilotExpr::try_from(&expr(3, "i64", MirExprKind::Unsafe { body: 0 }))
                .unwrap()
                .kind,
            MirPilotExprKind::Unsafe { body: 0 }
        ));
        assert!(
            matches!(MirPilotExpr::try_from(&expr(4, "i64", MirExprKind::LlvmIr { result_type: "i64".into(), result_abi: SharedNativeOperandType::Integer { bits: 64, signedness: SharedNativeIntegerSignedness::Signed }, template: "%0 = add i64 $0, 1".into(), inputs: vec![0], input_types: vec![SharedNativeOperandType::Integer { bits: 64, signedness: SharedNativeIntegerSignedness::Signed }] })).unwrap().kind, MirPilotExprKind::LlvmIr { inputs, .. } if inputs == vec![0])
        );
    }

    #[test]
    fn debug_writer_uses_shared_contract_shape() {
        let module = MirModule::default();
        let debug = debug_info_from_module_source(&module, Path::new("shared-debug.reml"), "main");
        assert_eq!(debug.schema_version, MIR_DEBUG_SCHEMA_VERSION);
        assert_eq!(debug.sources.len(), 1);
    }

    #[test]
    fn composite_literal_remains_outside_pilot() {
        let tuple = expr(
            3,
            "(i64, i64)",
            MirExprKind::Literal(Literal {
                value: LiteralKind::Tuple {
                    elements: Vec::new(),
                },
            }),
        );
        assert!(matches!(
            MirPilotExpr::try_from(&tuple),
            Err(MirPilotSubsetError::NonPrimitiveType { .. })
                | Err(MirPilotSubsetError::OutsidePilot { .. })
        ));
    }

    #[test]
    fn eligible_function_projects_to_shared_envelope() {
        let function = MirFunction {
            definition: None,
            name: "pilot".to_string(),
            is_public: false,
            span: Span::new(0, 10),
            attributes: Vec::new(),
            allocation_summary_schema: Some("reml.allocation-summary/1".to_string()),
            allocation_summary: reml_mir::MirAllocationSummary::NoAlloc,
            allocation_evidence: Vec::new(),
            allocation_body_sha256: None,
            params: vec![MirParam {
                name: "value".to_string(),
                span: Span::new(3, 8),
                ty: "i64".to_string(),
            }],
            generic_layout_params: Vec::new(),
            varargs: false,
            return_type: "i64".to_string(),
            is_async: false,
            is_unsafe: false,
            capability_requirements: Vec::new(),
            declared_effects: Vec::new(),
            effects: Vec::new(),
            effect_details: None,
            call_effects: None,
            body: 0,
            exprs: vec![expr(
                0,
                "i64",
                MirExprKind::Literal(Literal {
                    value: LiteralKind::Int {
                        value: 1,
                        raw: "1".to_string(),
                        base: IntBase::Base10,
                    },
                }),
            )],
            dict_ref_ids: Vec::new(),
        };
        let projected = MirFunctionEnvelope::<MirPilotExpr>::try_from(&function)
            .expect("eligible function should project");
        assert_eq!(
            projected.allocation_summary_schema.as_deref(),
            Some("reml.allocation-summary/1")
        );
        assert_eq!(
            projected.allocation_summary,
            reml_mir::MirAllocationSummary::NoAlloc
        );
        assert_eq!(
            projected.allocation_body_sha256.as_deref().map(str::len),
            Some(64)
        );
        assert_eq!(projected.params[0].name, "value");
        assert_eq!(projected.body, 0);
        assert_eq!(projected.exprs.len(), 1);
    }

    #[test]
    fn active_pattern_call_and_match_project_to_shared_variant() {
        let active_pattern = MirPattern {
            span: Span::new(1, 4),
            ty: None,
            kind: MirPatternKind::Active(MirActivePatternCall {
                name: "IsFoo".to_string(),
                kind: typed::ActivePatternKind::Partial,
                argument: Some(Box::new(MirPattern {
                    span: Span::new(3, 4),
                    ty: None,
                    kind: MirPatternKind::Literal(Literal {
                        value: LiteralKind::Unit,
                    }),
                })),
                input_binding: None,
                miss_target: Some(MirJumpTarget::NextArm),
            }),
        };
        let match_expr = expr(
            2,
            "i64",
            MirExprKind::Match {
                target: 0,
                arms: vec![MirMatchArm {
                    pattern: active_pattern,
                    guard: None,
                    alias: None,
                    body: 1,
                }],
                lowering: MatchLoweringPlan {
                    owner: "pilot".to_string(),
                    span: Span::new(0, 5),
                    target_type: "i64".to_string(),
                    arm_count: 1,
                    arms: Vec::new(),
                    coverage: typed::TypedMatchCoverage::default(),
                },
            },
        );
        let projected = MirPilotExpr::try_from(&match_expr).expect("match should project");
        assert!(
            matches!(projected.kind, MirPilotExprKind::Match { target: 0, ref arms }
            if matches!(arms[0].pattern.kind, SharedPatternKind::Active(_)))
        );
    }

    #[test]
    fn native_output_writeback_follows_typed_abi_ownership() {
        let cases = [
            ("i64", SharedNativeWritebackMode::Scalar),
            ("Ptr<i64>", SharedNativeWritebackMode::Pointer),
            ("Ref<i64>", SharedNativeWritebackMode::Reference),
            ("(i64,i64)", SharedNativeWritebackMode::AggregateIndirect),
        ];
        for (label, expected) in cases {
            let operand = native_operand_type(label);
            assert_eq!(native_writeback_mode(&operand), expected, "type={label}");
        }
    }
}

/// 型の表記 `ty` に、型引数 `'t1` そのものが現れるか。`'t12` の一部とは区別する。
fn mentions_type_variable(ty: &str, variable: &str) -> bool {
    ty.match_indices(variable).any(|(start, _)| {
        !ty[start + variable.len()..]
            .starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_')
    })
}
