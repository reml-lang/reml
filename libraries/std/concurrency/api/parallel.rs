//! 添字付きのデータ並列処理。

use super::*;
use crate::stdlib::*;

pub const PARALLEL_GENERATE: &str = "std.concurrency.parallel.generate";
pub const PARALLEL_REDUCE_CHUNKS: &str = "std.concurrency.parallel.reduce_chunks";
pub const PARALLEL_REDUCE_RANGE: &str = "std.concurrency.parallel.reduce_range";
pub const PARALLEL_GENERATE_SYMBOL: &str = "reml_std_concurrency_parallel_generate_v1";
pub const PARALLEL_REDUCE_CHUNKS_SYMBOL: &str = "reml_std_concurrency_parallel_reduce_chunks_v1";
pub const PARALLEL_REDUCE_RANGE_SYMBOL: &str = "reml_std_concurrency_parallel_reduce_range_v1";

/// 半開区間を、値を生成せずに添字付きの区間へ分ける。
pub struct ParallelRangeChunks {
    start: i128,
    end: i128,
    size: i128,
    count: usize,
}

impl ParallelRangeChunks {
    pub fn new(start: i64, end: i64, chunk_size: i64) -> Option<Self> {
        if chunk_size <= 0 {
            return None;
        }
        let (start, end, size) = (i128::from(start), i128::from(end), i128::from(chunk_size));
        let length = (end - start).max(0);
        let count = usize::try_from((length + size - 1) / size).ok()?;
        Some(Self {
            start,
            end,
            size,
            count,
        })
    }

    pub fn count(&self) -> usize {
        self.count
    }

    pub fn bounds(&self, index: usize) -> (i64, i64) {
        assert!(index < self.count);
        let start = self.start + index as i128 * self.size;
        let end = (start + self.size).min(self.end);
        (start as i64, end as i64)
    }
}

pub(super) const PARALLEL_ERRORS: &[&str] = &["InvalidSize", "OutOfMemory", "RuntimeUnavailable"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ParallelErrorKind {
    InvalidSize = 0,
    OutOfMemory = 1,
    RuntimeUnavailable = 2,
}

impl ParallelErrorKind {
    pub const fn name(self) -> &'static str {
        PARALLEL_ERRORS[self as usize]
    }
}

const PROVIDER: &str = "runtime/src/buffer_abi/parallel.rs";
const FIXTURE: &str =
    "tools/reml/tests/fixtures/reliability/modules/parallel_collections.reml";

fn function(parameters: Vec<TypeExpr>, result: TypeExpr) -> TypeExpr {
    TypeExpr::Function {
        parameters,
        result: Box::new(result),
        effects: EffectSet {
            effects: vec!["read".into(), "mem".into(), "panic".into()],
            open_row: None,
        },
    }
}

pub(super) fn extend(contract: &mut StdlibContractV3) {
    let int = TypeExpr::primitive(PrimitiveType::Int);
    let item = TypeExpr::variable("T");
    let slice = TypeExpr::named("ReadOnlySlice", vec![int.clone()]);
    let engines = [Engine::Frontend, Engine::PublicMir, Engine::LlvmAot];
    let evidence = AvailabilityEvidence {
        status: Availability::Supported,
        reason: "MIR の逐次実行とネイティブ LLVM AOT のワーカー実行".into(),
        owner: PROVIDER.into(),
        evidence: vec![FIXTURE.into()],
        reopen_condition: "型・順序・並列上限・失敗時の回収契約を変更する場合".into(),
    };

    for (path, symbol, signature_id, parameters, result) in [
        (
            PARALLEL_GENERATE,
            PARALLEL_GENERATE_SYMBOL,
            "std-concurrency-parallel-generate-v1",
            vec![
                ("count", int.clone()),
                ("init", function(vec![int.clone()], item.clone())),
            ],
            TypeExpr::named("Buffer", vec![item.clone()]),
        ),
        (
            PARALLEL_REDUCE_CHUNKS,
            PARALLEL_REDUCE_CHUNKS_SYMBOL,
            "std-concurrency-parallel-reduce-chunks-v1",
            vec![
                ("pixels", slice.clone()),
                ("chunk_size", int.clone()),
                ("identity", item.clone()),
                ("map", function(vec![slice.clone()], item.clone())),
                (
                    "merge",
                    function(vec![item.clone(), item.clone()], item.clone()),
                ),
            ],
            item.clone(),
        ),
        (
            PARALLEL_REDUCE_RANGE,
            PARALLEL_REDUCE_RANGE_SYMBOL,
            "std-concurrency-parallel-reduce-range-v1",
            vec![
                ("range", TypeExpr::named("Range", vec![int.clone()])),
                ("chunk_size", int.clone()),
                ("identity", item.clone()),
                (
                    "map",
                    function(vec![int.clone(), int.clone()], item.clone()),
                ),
                (
                    "merge",
                    function(vec![item.clone(), item.clone()], item.clone()),
                ),
            ],
            item.clone(),
        ),
    ] {
        let key = SurfaceKey::from_category_path(StdlibCategory::Value, path);
        let abi_key = AbiKey::new(format!("abi:value:{path}"));
        let ownership = |ty: &TypeExpr| {
            if ty == &int {
                Ownership::Copy
            } else {
                Ownership::Borrowed
            }
        };
        let pointer = || AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        };
        contract.surfaces.push(SurfaceCatalogEntry {
            key: key.clone(),
            canonical_path: path.into(),
            category: StdlibCategory::Value,
            stability: Stability::Stable,
            namespace: "std.concurrency.parallel".into(),
            catalog_family: "concurrency".into(),
            subfamily: Some("parallel".into()),
            aliases: Vec::new(),
            declaration: SurfaceDeclaration::ValueIdentity,
            specification_owner: "libraries/std/concurrency/reference.md".into(),
        });
        contract.frontend.push(FrontendSemantics {
            surface_key: key.clone(),
            signature: Some(Signature {
                id: signature_id.into(),
                type_parameters: vec![TypeParameter {
                    name: "T".into(),
                    constraints: vec!["Immutable".into(), "Shareable".into()],
                }],
                parameters: parameters
                    .iter()
                    .map(|(name, ty)| Parameter {
                        name: (*name).into(),
                        ty: ty.clone(),
                    })
                    .collect(),
                result: TypeExpr::named(
                    "Result",
                    vec![result, TypeExpr::named("ParallelError", vec![])],
                ),
                effects: EffectSet {
                    effects: vec![
                        "mem".into(),
                        "panic".into(),
                        "read".into(),
                        "scheduler".into(),
                    ],
                    open_row: None,
                },
                ownership: OwnershipContract {
                    parameters: parameters.iter().map(|(_, ty)| ownership(ty)).collect(),
                    result: Ownership::Owned,
                },
            }),
            binding: FrontendBinding::Generated,
            registration_phase: RegistrationPhase::DependentValue,
            depends_on: Vec::new(),
            produces: Vec::new(),
            aliases: Vec::new(),
            fingerprint_policy: FingerprintPolicy::Exact,
            source_owner: PROVIDER.into(),
        });
        contract.execution.push(ExecutionContractV3 {
            surface_key: key.clone(),
            route: ExecutionRouteV3::DirectNative {
                abi_key: abi_key.clone(),
            },
            availability: AvailabilityContract {
                engines: engines
                    .iter()
                    .map(|&engine| EngineAvailability {
                        engine,
                        availability: evidence.clone(),
                    })
                    .collect(),
                targets: vec![TargetAvailability {
                    target: "native".into(),
                    availability: evidence.clone(),
                }],
                required_features: Vec::new(),
            },
            evidence_policy: EvidencePolicy {
                fixtures: vec![FIXTURE.into()],
                required_engines: engines.to_vec(),
                owner: PROVIDER.into(),
            },
            native_fallback: NativeFallbackPolicyV2::None,
            backend_owner: PROVIDER.into(),
        });
        contract.artifact_abis.push(ArtifactAbiContractV3 {
            abi_key,
            owner: AbiOwnerKey::Surface { key },
            logical_operation: path.into(),
            calling_convention: CallingConvention::C,
            shape: AbiShape::Explicit {
                parameters: parameters
                    .iter()
                    .map(|(name, ty)| AbiParameter {
                        name: (*name).into(),
                        ty: if ty == &int {
                            AbiType::Scalar {
                                scalar: AbiScalar::I64,
                            }
                        } else {
                            pointer()
                        },
                        ownership: ownership(ty),
                    })
                    .collect(),
                result: pointer(),
                result_ownership: Ownership::Owned,
                failure: FailureEnvelope::None,
            },
            providers: vec![ArtifactProvider {
                artifact: ArtifactKind::RustStaticlib,
                target: "native".into(),
                feature_condition: Vec::new(),
                symbol: symbol.into(),
                role: ProviderRole::Canonical,
                strength: ArtifactProviderStrength::StrongRust,
                abi_variant: signature_id.into(),
                source_owner: PROVIDER.into(),
                implementation_hook: None,
            }],
            runtime_owner: PROVIDER.into(),
            native_owner: PROVIDER.into(),
        });
    }
}
