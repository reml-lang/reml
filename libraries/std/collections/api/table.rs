//! `std.collections.table` の標準契約。

use super::builtin_map_catalog::option_transform;
use super::*;
use crate::stdlib::*;

pub const TABLE_NEW: &str = "std.collections.table.new_table";
pub use reml_api_ids::TABLE_FREEZE;
pub use reml_api_ids::TABLE_INSERT;
pub use reml_api_ids::TABLE_ITER;
pub use reml_api_ids::TABLE_REMOVE;
pub use reml_api_ids::TABLE_SHARE;
pub use reml_api_ids::{TABLE_CONTAINS_KEY, TABLE_GET, TABLE_LEN, TABLE_UPDATE};
const TABLE_CSV: &str = "std.collections.table.from_csv";
const TABLE_CSV_HEADER: &str = "std.collections.table.from_csv_with_header";
const VALUES: &[&str] = &[
    TABLE_NEW,
    TABLE_INSERT,
    TABLE_REMOVE,
    TABLE_GET,
    TABLE_CONTAINS_KEY,
    TABLE_LEN,
    TABLE_UPDATE,
    TABLE_ITER,
    TABLE_FREEZE,
    TABLE_SHARE,
    TABLE_CSV,
    TABLE_CSV_HEADER,
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES.iter().map(|path| surface(path)).collect::<Vec<_>>();
    surfaces.push(type_surface("Table", &["K", "V"]));
    let mut frontend = VALUES.iter().map(|path| frontend(path)).collect::<Vec<_>>();
    frontend.push(type_frontend("Table"));
    let mut execution = VALUES
        .iter()
        .map(|path| execution(path))
        .collect::<Vec<_>>();
    let mut artifact_abis = VALUES
        .iter()
        .filter_map(|path| abi(path))
        .collect::<Vec<_>>();
    surfaces.sort_by(|a, b| a.key.cmp(&b.key));
    frontend.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    execution.sort_by(|a, b| a.surface_key.cmp(&b.surface_key));
    artifact_abis.sort_by(|a, b| a.abi_key.cmp(&b.abi_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution,
        artifact_abis,
    }
}

fn surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: "std.collections.table".into(),
        catalog_family: "collections".into(),
        subfamily: Some("table_mutable".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}
fn type_surface(path: &str, parameters: &[&str]) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: format!("std.collections.{}", path.to_lowercase()),
        catalog_family: "collections".into(),
        subfamily: Some(format!("{}_mutable", path.to_lowercase())),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: parameters.iter().map(|name| tp(name)).collect(),
            declaration: TypeDeclarationKind::Opaque {
                layout_owner: "runtime/src/buffer_abi.rs".into(),
            },
        }),
        specification_owner: "libraries/std/collections/reference.md".into(),
    }
}
fn frontend(path: &str) -> FrontendSemantics {
    let signature = signature(path);
    let binding = if matches!(path, TABLE_GET | TABLE_ITER | TABLE_FREEZE) {
        FrontendBinding::Custom {
            id: CustomSchemeId::new(signature.id.clone()),
        }
    } else {
        FrontendBinding::Generated
    };
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: Some(signature),
        binding,
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/collections.rs"
            .into(),
    }
}
fn type_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::StdlibType,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs".into(),
    }
}
fn signature(path: &str) -> Signature {
    use Ownership::{Borrowed, BorrowedMut, Copy, Owned};

    let k = || TypeExpr::variable("K");
    let v = || TypeExpr::variable("V");
    let table = || TypeExpr::named("Table", vec![k(), v()]);
    let unit = || TypeExpr::primitive(PrimitiveType::Unit);
    let (inputs, output, effects, result): (_, _, &[_], _) = match path {
        TABLE_NEW => (vec![], table(), &["mem", "panic"], Owned),
        TABLE_INSERT => (
            vec![
                ("table", table(), BorrowedMut),
                ("key", k(), Owned),
                ("value", v(), Owned),
            ],
            unit(),
            &["mem", "write", "panic"],
            Copy,
        ),
        TABLE_REMOVE => (
            vec![("table", table(), BorrowedMut), ("key", k(), Owned)],
            TypeExpr::named("Option", vec![v()]),
            &["mem", "write", "panic"],
            Owned,
        ),
        TABLE_GET => (
            vec![("table", table(), Borrowed), ("key", k(), Owned)],
            TypeExpr::named("Option", vec![v()]),
            &["mem", "panic", "read"],
            Owned,
        ),
        TABLE_CONTAINS_KEY => (
            vec![("table", table(), Borrowed), ("key", k(), Owned)],
            TypeExpr::primitive(PrimitiveType::Bool),
            &["panic", "read"],
            Copy,
        ),
        TABLE_LEN => (
            vec![("table", table(), Borrowed)],
            TypeExpr::primitive(PrimitiveType::Int),
            &["panic", "read"],
            Copy,
        ),
        TABLE_UPDATE => (
            vec![
                ("table", table(), BorrowedMut),
                ("key", k(), Owned),
                ("f", option_transform(v()), Borrowed),
            ],
            unit(),
            &["mem", "write", "panic"],
            Copy,
        ),
        TABLE_ITER => (
            vec![("table", table(), Borrowed)],
            TypeExpr::named(
                "Iter",
                vec![TypeExpr::Tuple {
                    elements: vec![k(), v()],
                }],
            ),
            &["mem", "panic", "read"],
            Owned,
        ),
        TABLE_FREEZE => (
            vec![("table", table(), Borrowed)],
            TypeExpr::named("Map", vec![k(), v()]),
            &["mem", "panic", "read"],
            Owned,
        ),
        TABLE_SHARE => (
            vec![("table", table(), BorrowedMut)],
            table(),
            &["panic", "rc"],
            Owned,
        ),
        TABLE_CSV | TABLE_CSV_HEADER => (
            vec![("text", TypeExpr::primitive(PrimitiveType::String), Borrowed)],
            TypeExpr::named(
                "Result",
                vec![
                    TypeExpr::named("Table", vec![TypeExpr::primitive(PrimitiveType::String); 2]),
                    TypeExpr::named("Diagnostic", vec![]),
                ],
            ),
            &["mem", "panic"],
            Owned,
        ),
        _ => unreachable!("固定の table パス"),
    };
    let type_parameters = if is_csv(path) {
        Vec::new()
    } else {
        ["K", "V"]
            .into_iter()
            .map(|name| {
                let mut parameter = tp(name);
                if path == TABLE_ITER || (matches!(path, TABLE_GET | TABLE_FREEZE) && name == "V") {
                    parameter.constraints.push("Immutable".into());
                    parameter.constraints.push("Shareable".into());
                }
                if name == "K"
                    && matches!(
                        path,
                        TABLE_INSERT
                            | TABLE_REMOVE
                            | TABLE_GET
                            | TABLE_CONTAINS_KEY
                            | TABLE_UPDATE
                            | TABLE_FREEZE
                    )
                {
                    parameter.constraints.push("CollectionKey".into());
                }
                parameter
            })
            .collect()
    };
    let ownership = OwnershipContract {
        parameters: inputs.iter().map(|(_, _, mode)| *mode).collect(),
        result,
    };
    Signature {
        id: format!("{}-v2", path.replace('.', "-")),
        type_parameters,
        parameters: inputs
            .into_iter()
            .map(|(name, ty, _)| Parameter {
                name: name.into(),
                ty,
            })
            .collect(),
        result: output,
        effects: EffectSet {
            effects: effects.iter().map(|effect| (*effect).into()).collect(),
            open_row: None,
        },
        ownership,
    }
}
fn tp(name: &str) -> TypeParameter {
    TypeParameter {
        name: name.into(),
        constraints: Vec::new(),
    }
}

fn is_csv(path: &str) -> bool {
    matches!(
        path,
        "std.collections.table.from_csv" | "std.collections.table.from_csv_with_header"
    )
}

fn execution(path: &str) -> ExecutionContractV3 {
    let smoke = if is_csv(path) {
        "tests/examples/runtime_smoke/std-canonical-collections-table-from-csv-smoke.reml"
    } else {
        "tools/reml/tests/fixtures/reliability/collections/table_storage.reml"
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route: ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        availability: availability(smoke),
        evidence_policy: EvidencePolicy {
            fixtures: vec![smoke.into()],
            required_engines: vec![
                Engine::DirectRuntime,
                Engine::LlvmAot,
                Engine::PublicMir,
                Engine::Jit,
            ],
            owner: "SIC2-W5-collections-vec-table-FG5".into(),
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs::resolve_direct_symbol"
            .into(),
    }
}

fn availability(smoke: &str) -> AvailabilityContract {
    let evidence = |status, source: &str| AvailabilityEvidence {
        status,
        reason: match status {
            Availability::Supported => "Table の所有権と借用を公開経路で検証".into(),
            Availability::Unsupported => "対象ターゲットの Table 格納 ABI は未提供".into(),
            _ => "対象経路は未監査".into(),
        },
        owner: "SIC2-W5-collections-vec-table-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "格納 ABI または実行エンジンの対応範囲が変わる".into(),
    };
    let row = |engine, status, source: &str| EngineAvailability {
        engine,
        availability: evidence(status, source),
    };
    use Availability::{NotAudited, Supported, Unsupported};
    AvailabilityContract {
        engines: vec![
            row(Engine::Frontend, Supported, "compiler/frontend"),
            row(Engine::PublicMir, Supported, smoke),
            row(Engine::DirectRuntime, Supported, "runtime"),
            row(Engine::FixedPipeline, NotAudited, ""),
            row(Engine::LlvmAot, Supported, smoke),
            row(Engine::Jit, Supported, smoke),
            row(Engine::Interpreter, NotAudited, ""),
            row(Engine::Wasm, Unsupported, ""),
        ],
        targets: vec![
            TargetAvailability {
                target: "arm64-apple-darwin".into(),
                availability: evidence(Supported, smoke),
            },
            TargetAvailability {
                target: "wasm32-wasip2".into(),
                availability: evidence(Unsupported, ""),
            },
        ],
        required_features: Vec::new(),
    }
}

fn symbol(path: &str) -> Option<&'static str> {
    Some(match path {
        TABLE_NEW => "reml_table_new_checked_v2",
        TABLE_INSERT => "reml_table_insert_checked_v2",
        TABLE_REMOVE => "reml_table_remove_checked_v2",
        TABLE_GET => "reml_table_get_checked_v2",
        TABLE_CONTAINS_KEY => "reml_table_contains_key_checked_v2",
        TABLE_LEN => "reml_table_len_checked_v2",
        TABLE_UPDATE => "reml_table_update_checked_v2",
        TABLE_ITER => "reml_table_iter_checked_v2",
        TABLE_FREEZE => "reml_table_freeze_checked_v2",
        TABLE_SHARE => "reml_table_share_checked_v2",
        TABLE_CSV => "reml_std_collections_table_from_csv_v1",
        TABLE_CSV_HEADER => "reml_std_collections_table_from_csv_with_header_v1",
        _ => return None,
    })
}
fn source(_path: &str) -> &'static str {
    "runtime/src/lib.rs"
}
fn pointer() -> AbiType {
    AbiType::Pointer {
        mutable: true,
        pointee: "reml_value".into(),
    }
}
fn abi(path: &str) -> Option<ArtifactAbiContractV3> {
    let symbol = symbol(path)?;
    let source = source(path);
    let rust = source.ends_with("lib.rs");
    let ptr = |name: &str, ownership| AbiParameter {
        name: name.into(),
        ty: pointer(),
        ownership,
    };
    let parameters = match path {
        TABLE_NEW => vec![],
        TABLE_INSERT => vec![
            ptr("table", Ownership::BorrowedMut),
            ptr("key", Ownership::Owned),
            ptr("value", Ownership::Owned),
        ],
        TABLE_REMOVE => vec![
            ptr("table", Ownership::BorrowedMut),
            ptr("key", Ownership::Owned),
        ],
        TABLE_GET | TABLE_CONTAINS_KEY => vec![
            ptr("table", Ownership::Borrowed),
            ptr("key", Ownership::Borrowed),
        ],
        TABLE_LEN => vec![ptr("table", Ownership::Borrowed)],
        TABLE_UPDATE => vec![
            ptr("table", Ownership::BorrowedMut),
            ptr("key", Ownership::Borrowed),
            ptr("f", Ownership::Borrowed),
        ],
        TABLE_SHARE => vec![ptr("table", Ownership::BorrowedMut)],
        TABLE_ITER | TABLE_FREEZE => vec![ptr("input", Ownership::Borrowed)],
        TABLE_CSV | TABLE_CSV_HEADER => vec![AbiParameter {
            name: "text".into(),
            ty: AbiType::Struct {
                layout_id: "reml_string_t".into(),
            },
            ownership: Ownership::Borrowed,
        }],
        _ => unreachable!("table の直接 ABI"),
    };
    let scalar = match path {
        TABLE_INSERT | TABLE_UPDATE => Some(AbiScalar::Void),
        TABLE_CONTAINS_KEY => Some(AbiScalar::Bool),
        TABLE_LEN => Some(AbiScalar::I64),
        _ => None,
    };
    let (result, result_ownership) = scalar.map_or((pointer(), Ownership::Owned), |scalar| {
        (AbiType::Scalar { scalar }, Ownership::Copy)
    });
    Some(ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result,
            result_ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: if rust {
                ArtifactKind::RustStaticlib
            } else {
                ArtifactKind::NativeArchive
            },
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: if rust {
                ArtifactProviderStrength::StrongRust
            } else {
                ArtifactProviderStrength::WeakC
            },
            abi_variant: "std-collections-table-v2".into(),
            source_owner: source.into(),
            implementation_hook: None,
        }],
        runtime_owner: if rust {
            source.into()
        } else {
            "not-applicable".into()
        },
        native_owner: if rust {
            "not-applicable".into()
        } else {
            source.into()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_contract_has_twelve_native_operations() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 13);
        assert_eq!(contract.artifact_abis.len(), 12);
        assert!(contract
            .execution
            .iter()
            .all(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. })));
        let table = contract
            .surfaces
            .iter()
            .find(|entry| entry.key.as_str() == "type:Table")
            .expect("Table の型宣言");
        let SurfaceDeclaration::Type(declaration) = &table.declaration else {
            panic!("Table の型宣言が必要です");
        };
        assert_eq!(
            declaration
                .type_parameters
                .iter()
                .map(|parameter| parameter.name.as_str())
                .collect::<Vec<_>>(),
            ["K", "V"]
        );
    }
}
