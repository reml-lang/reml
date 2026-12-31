//! `base.builtin.option` と `base.builtin.result` の公開契約。

use super::*;
use crate::stdlib::*;

const SPEC: &str = "libraries/base/builtin/reference.md";
const FRONTEND: &str = "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs";
const BACKEND: &str = "compiler/backend/llvm/src/builtin_api_routes.rs";
const AUDIT: &str = "SIC2-W8-errors-FG5";

struct Operation {
    path: &'static str,
    type_parameters: &'static [&'static str],
    parameters: Vec<(&'static str, TypeExpr, Ownership)>,
    result: TypeExpr,
    /// ランタイム関数の引数。呼び出し側が所有権を渡すものは `Owned` とする。
    abi: &'static [(&'static str, Ownership)],
}

impl Operation {
    /// `base.builtin.option.map` なら `option`。
    fn module(&self) -> &'static str {
        self.path.split('.').nth(2).expect("操作の名前空間")
    }

    fn name(&self) -> &'static str {
        self.path.rsplit('.').next().expect("操作の名前")
    }

    fn key(&self) -> SurfaceKey {
        SurfaceKey::from_category_path(StdlibCategory::Value, self.path)
    }

    fn abi_key(&self) -> AbiKey {
        AbiKey::new(format!("abi:value:{}", self.path))
    }

    fn lowering_id(&self) -> BuiltinLoweringId {
        BuiltinLoweringId(format!(
            "base-builtin-{}-{}.lowering-v1",
            self.module(),
            self.name().replace('_', "-")
        ))
    }

    fn symbol(&self) -> String {
        format!("reml_std_errors_{}_{}_v1", self.module(), self.name())
    }

    fn runtime_source(&self) -> &'static str {
        if self.path == "base.builtin.option.and_then" {
            "runtime/src/errors_adt_abi.rs"
        } else {
            "runtime/src/lib.rs"
        }
    }
}

fn operations() -> Vec<Operation> {
    use Ownership::{Borrowed, Owned};
    let v = TypeExpr::variable;
    let option = |value| TypeExpr::named("Option", vec![value]);
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let function = |parameters, output| TypeExpr::Function {
        parameters,
        result: Box::new(output),
        effects: EffectSet::default(),
    };
    let boolean = || TypeExpr::primitive(PrimitiveType::Bool);
    const VALUE: &[(&str, Ownership)] = &[("value", Ownership::Owned)];
    const READ: &[(&str, Ownership)] = &[("result", Ownership::Borrowed)];
    const CALLBACK: &[(&str, Ownership)] = &[
        ("value", Ownership::Owned),
        ("closure", Ownership::Borrowed),
    ];
    vec![
        Operation {
            path: "base.builtin.option.and_then",
            type_parameters: &["T", "U"],
            parameters: vec![
                ("option", option(v("T")), Owned),
                ("f", function(vec![v("T")], option(v("U"))), Borrowed),
            ],
            result: option(v("U")),
            abi: CALLBACK,
        },
        Operation {
            path: "base.builtin.option.map",
            type_parameters: &["T", "U"],
            parameters: vec![
                ("option", option(v("T")), Owned),
                ("f", function(vec![v("T")], v("U")), Borrowed),
            ],
            result: option(v("U")),
            abi: CALLBACK,
        },
        Operation {
            path: "base.builtin.option.none",
            type_parameters: &["T"],
            parameters: Vec::new(),
            result: option(v("T")),
            abi: &[],
        },
        Operation {
            path: "base.builtin.option.ok_or",
            type_parameters: &["T", "E"],
            parameters: vec![
                ("option", option(v("T")), Owned),
                ("err", function(Vec::new(), v("E")), Borrowed),
            ],
            result: result(v("T"), v("E")),
            abi: CALLBACK,
        },
        Operation {
            path: "base.builtin.option.some",
            type_parameters: &["T"],
            parameters: vec![("value", v("T"), Owned)],
            result: option(v("T")),
            abi: VALUE,
        },
        Operation {
            path: "base.builtin.result.and_then",
            type_parameters: &["T", "U", "E"],
            parameters: vec![
                ("result", result(v("T"), v("E")), Owned),
                (
                    "f",
                    function(vec![v("T")], result(v("U"), v("E"))),
                    Borrowed,
                ),
            ],
            result: result(v("U"), v("E")),
            abi: CALLBACK,
        },
        Operation {
            path: "base.builtin.result.err",
            type_parameters: &["T", "E"],
            parameters: vec![("error", v("E"), Owned)],
            result: result(v("T"), v("E")),
            abi: VALUE,
        },
        Operation {
            path: "base.builtin.result.is_err",
            type_parameters: &["T", "E"],
            parameters: vec![("result", result(v("T"), v("E")), Borrowed)],
            result: boolean(),
            abi: READ,
        },
        Operation {
            path: "base.builtin.result.is_ok",
            type_parameters: &["T", "E"],
            parameters: vec![("result", result(v("T"), v("E")), Borrowed)],
            result: boolean(),
            abi: READ,
        },
        Operation {
            path: "base.builtin.result.map",
            type_parameters: &["T", "U", "E"],
            parameters: vec![
                ("result", result(v("T"), v("E")), Owned),
                ("f", function(vec![v("T")], v("U")), Borrowed),
            ],
            result: result(v("U"), v("E")),
            abi: CALLBACK,
        },
        Operation {
            path: "base.builtin.result.map_error",
            type_parameters: &["T", "E", "F"],
            parameters: vec![
                ("result", result(v("T"), v("E")), Owned),
                ("f", function(vec![v("E")], v("F")), Borrowed),
            ],
            result: result(v("T"), v("F")),
            abi: CALLBACK,
        },
        Operation {
            path: "base.builtin.result.ok",
            type_parameters: &["T", "E"],
            parameters: vec![("value", v("T"), Owned)],
            result: result(v("T"), v("E")),
            abi: VALUE,
        },
        Operation {
            path: "base.builtin.result.unwrap_or",
            type_parameters: &["T", "E"],
            parameters: vec![
                ("result", result(v("T"), v("E")), Owned),
                ("fallback", v("T"), Owned),
            ],
            result: v("T"),
            abi: &[("result", Ownership::Owned), ("fallback", Ownership::Owned)],
        },
    ]
}

pub fn catalog_contract() -> StdlibContractV3 {
    let operations = operations();
    StdlibContractV3 {
        surfaces: operations.iter().map(surface).collect(),
        frontend: operations.iter().map(frontend).collect(),
        execution: operations.iter().map(execution).collect(),
        artifact_abis: operations.iter().map(abi).collect(),
    }
}

fn surface(operation: &Operation) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: operation.key(),
        canonical_path: operation.path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: format!("base.builtin.{}", operation.module()),
        catalog_family: "builtin".into(),
        subfamily: Some(operation.module().into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: SPEC.into(),
    }
}

fn frontend(operation: &Operation) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: operation.key(),
        signature: Some(Signature {
            id: format!("{}-v1", operation.path.replace('.', "-")),
            type_parameters: operation
                .type_parameters
                .iter()
                .map(|name| TypeParameter {
                    name: (*name).into(),
                    constraints: Vec::new(),
                })
                .collect(),
            parameters: operation
                .parameters
                .iter()
                .map(|(name, ty, _)| Parameter {
                    name: (*name).into(),
                    ty: ty.clone(),
                })
                .collect(),
            result: operation.result.clone(),
            effects: EffectSet::default(),
            ownership: OwnershipContract {
                parameters: operation
                    .parameters
                    .iter()
                    .map(|(_, _, ownership)| ownership.clone())
                    .collect(),
                result: Ownership::Owned,
            },
        }),
        binding: FrontendBinding::Generated,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: FRONTEND.into(),
    }
}

fn execution(operation: &Operation) -> ExecutionContractV3 {
    let evidence = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current typed loweringを確認".into()
        } else {
            "canonical exact routeを未確認".into()
        },
        owner: AUDIT.into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、ABI、engine evidenceが変化する".into(),
    };
    ExecutionContractV3 {
        surface_key: operation.key(),
        route: ExecutionRouteV3::CustomLlvm {
            id: operation.lowering_id(),
            abi_keys: vec![operation.abi_key()],
        },
        availability: AvailabilityContract {
            engines: [
                (
                    Engine::Frontend,
                    Availability::Supported,
                    "compiler/frontend",
                ),
                (Engine::PublicMir, Availability::NotAudited, ""),
                (Engine::DirectRuntime, Availability::NotAudited, ""),
                (Engine::FixedPipeline, Availability::NotAudited, ""),
                (
                    Engine::LlvmAot,
                    Availability::Supported,
                    "compiler/backend/llvm",
                ),
                (Engine::Jit, Availability::NotAudited, ""),
                (Engine::Interpreter, Availability::NotAudited, ""),
                (Engine::Wasm, Availability::NotAudited, ""),
            ]
            .into_iter()
            .map(|(engine, status, source)| EngineAvailability {
                engine,
                availability: evidence(status, source),
            })
            .collect(),
            targets: vec![TargetAvailability {
                target: "native".into(),
                availability: evidence(Availability::Supported, "runtime"),
            }],
            required_features: Vec::new(),
        },
        evidence_policy: EvidencePolicy {
            fixtures: vec![
                operation.runtime_source().into(),
                "compiler/backend/llvm/src/codegen.rs".into(),
            ],
            required_engines: vec![Engine::DirectRuntime, Engine::LlvmAot],
            owner: AUDIT.into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: BACKEND.into(),
    }
}

fn abi(operation: &Operation) -> ArtifactAbiContractV3 {
    let value = || AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    };
    ArtifactAbiContractV3 {
        abi_key: operation.abi_key(),
        owner: AbiOwnerKey::Surface {
            key: operation.key(),
        },
        logical_operation: operation.path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters: operation
                .abi
                .iter()
                .map(|(name, ownership)| AbiParameter {
                    name: (*name).into(),
                    ty: value(),
                    ownership: ownership.clone(),
                })
                .collect(),
            result: value(),
            result_ownership: Ownership::Owned,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: operation.symbol(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: "std-errors-adt-v1".into(),
            source_owner: operation.runtime_source().into(),
            implementation_hook: None,
        }],
        runtime_owner: operation.runtime_source().into(),
        native_owner: operation.runtime_source().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_operation_has_a_signature_a_lowering_and_a_symbol() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 13);
        assert_eq!(contract.frontend.len(), 13);
        assert_eq!(contract.execution.len(), 13);
        assert_eq!(contract.artifact_abis.len(), 13);
    }
}
