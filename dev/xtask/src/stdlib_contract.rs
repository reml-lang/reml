use std::{
    collections::{BTreeMap, BTreeSet},
    error::Error,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use reml_api_ids::StdApiId;
use reml_contracts::{
    execution::direct_native_symbol,
    stdlib::v3::{
        authored_contract, hard_family_representative_contract, runtime_type_lifecycle_catalog,
        type_semantic_contract_catalog, validate_catalog_v3, validate_contract_v3,
        validate_frontend_contract_v3, validate_runtime_type_lifecycle_catalog,
        validate_type_semantic_contract_catalog, AbiKey, AbiOwnerKey, AbiShape,
        ArtifactProviderStrength, ExecutionRouteV3, ProviderRole, RegistrationDependency,
        RegistrationPhase, RuntimeTypeLifecycleCatalog, StdlibContractV3, SurfaceDeclaration,
        TypeSemanticContractCatalog, STDLIB_CONTRACT_V3_SCHEMA_VERSION,
    },
    stdlib::{NativeFallbackPolicyV2, StdlibCategory},
    stdlib_api::{
        validate_manifest, StdApiCategory, StdApiEntry, StdApiManifest, StdApiManifestCounts,
        STDLIB_API_MANIFEST_SCHEMA_VERSION,
    },
    stdlib_consolidation_control::{
        build_migration_ledger, build_parse_migration_units, build_scope_delta_projection,
        build_type_assignment_queue, validate_migration_ledger, validate_parse_migration_units,
        validate_scope_delta, validate_type_assignment_queue,
    },
    stdlib_implementation_inventory::{
        validate_inventory_against_manifest, BackendObservation, BackendRouteObservation,
        ImplementationInventoryCounts, ImplementationInventoryEntry,
        ImplementationInventoryFinding, InventoryCategory, LayerObservation, ObservationStatus,
        RuntimeObservation, StdlibImplementationInventory,
        STDLIB_IMPLEMENTATION_INVENTORY_SCHEMA_VERSION,
    },
    stdlib_symbol_inventory::{
        counts_for as source_symbol_counts, validate_source_symbol_inventory, ProviderStrength,
        SourceSymbolEntry, SourceSymbolKind, StdlibSourceSymbolInventory,
        SymbolScopeClassification, STDLIB_SYMBOL_INVENTORY_SCHEMA_VERSION,
    },
};
use serde::Serialize;

const DEFAULT_INVENTORY: &str = "compiler/contracts/data/stdlib_implementation_inventory.json";
const STDLIB_API_MANIFEST: &str = "compiler/contracts/data/stdlib_api_manifest.json";
const BACKEND_ROUTES: &str = "compiler/backend/llvm/src/builtin_api_routes.rs";
const RUNTIME_RUST_ROOTS: &str = include_str!("../../../runtime/rust-sources.txt");
const RUNTIME_NATIVE_SOURCE_ROOT: &str = "runtime/native/src";
const RUNTIME_NATIVE_HEADER_ROOT: &str = "runtime/native/include";
const MIGRATION_LEDGER_PROJECTION: &str = "compiler/contracts/data/stdlib_migration_ledger.json";
const SCOPE_DELTA_PROJECTION: &str = "compiler/contracts/data/stdlib_scope_delta.json";
const TYPE_ASSIGNMENT_PROJECTION: &str =
    "compiler/contracts/data/stdlib_type_constructor_assignments.json";
const PARSE_MIGRATION_UNITS_PROJECTION: &str =
    "compiler/contracts/data/stdlib_parse_migration_units.json";
const SOURCE_SYMBOL_INVENTORY_PROJECTION: &str =
    "compiler/contracts/data/stdlib_source_symbol_inventory.json";
const V3_HARD_FAMILY_PROJECTION: &str =
    "compiler/contracts/data/stdlib_contract_v3_hard_family_representatives.json";
const V3_FAMILY_INDEX_PROJECTION: &str = "compiler/contracts/data/stdlib/v3/index.json";
const V3_HOOK_REGISTRY_PROJECTION: &str = "compiler/contracts/data/stdlib/v3/hook-registry.json";
const V3_SHADOW_INDEX_PROJECTION: &str =
    "compiler/contracts/data/stdlib/v3/shadow-projections.json";
const V3_TYPE_SEMANTICS_PROJECTION: &str = "compiler/contracts/data/stdlib/v3/type-semantics.json";
const V3_RUNTIME_TYPE_LIFECYCLES_PROJECTION: &str =
    "compiler/contracts/data/stdlib/v3/runtime-type-lifecycles.json";
const V3_FRONTEND_ROOT: &str = "compiler/analysis/src/typeck/driver/stdlib_surface/generated/v3";
const V3_BACKEND_ROOT: &str = "compiler/backend/llvm/src/generated/stdlib_v3";
const V3_RUNTIME_ROOT: &str = "runtime/src/stdlib/generated/v3";
const V3_NATIVE_HEADER_ROOT: &str = "runtime/native/include/reml/stdlib/v3";
const V3_NATIVE_GENERATED_ROOT: &str = "runtime/native/generated/v3";
const V3_NATIVE_ALL_HEADER: &str = "runtime/native/include/reml/stdlib/v3/all.h";
const V3_NATIVE_CMAKE_AGGREGATE: &str = "runtime/native/generated/v3/sources.cmake";
const V3_NATIVE_MAKE_AGGREGATE: &str = "runtime/native/generated/v3/sources.mk";

pub(super) fn run<I>(args: I) -> Result<(), Box<dyn Error>>
where
    I: Iterator<Item = String>,
{
    let mut args = args.peekable();
    let Some(action) = args.next() else {
        return Err("stdlib-contractにはgenerate、check、artifact-scanのいずれかが必要です".into());
    };
    if action == "artifact-scan" {
        return run_artifact_scan(args);
    }
    let mut inventory_path = PathBuf::from(DEFAULT_INVENTORY);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--inventory" => {
                let Some(value) = args.next() else {
                    return Err("--inventoryにパスが必要です".into());
                };
                inventory_path = PathBuf::from(value);
            }
            other => return Err(format!("stdlib-contractの未対応引数: {other}").into()),
        }
    }

    let repository_root = repository_root()?;
    let outputs = generated_outputs(&repository_root, &inventory_path)?;
    ensure_no_orphan_v3_outputs(&repository_root, &outputs)?;

    match action.as_str() {
        "generate" => {
            for output in &outputs {
                if let Some(parent) = output.path.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&output.path, &output.content)?;
                println!("generated: {}", output.path.display());
            }
        }
        "check" => {
            for output in &outputs {
                let checked_in = fs::read_to_string(&output.path)?;
                ensure_content_matches(&output.path, &checked_in, &output.content)?;
            }
            println!("stdlib contract projections: OK ({} files)", outputs.len());
        }
        other => return Err(format!("stdlib-contractの未対応action: {other}").into()),
    }
    Ok(())
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct ArtifactSymbol {
    raw_name: String,
    normalized_name: String,
    kind: String,
    defined: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ArtifactSymbolInventory {
    schema_version: &'static str,
    artifact: String,
    tool: String,
    target_os: &'static str,
    symbols: Vec<ArtifactSymbol>,
}

fn run_artifact_scan<I>(mut args: I) -> Result<(), Box<dyn Error>>
where
    I: Iterator<Item = String>,
{
    let mut artifact = None;
    let mut output_path = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--artifact" => artifact = args.next().map(PathBuf::from),
            "--output" => output_path = args.next().map(PathBuf::from),
            other => return Err(format!("artifact-scanの未対応引数: {other}").into()),
        }
    }
    let artifact = artifact.ok_or("artifact-scanには--artifactが必要です")?;
    if !artifact.is_file() {
        return Err(format!("artifactが存在しません: {}", artifact.display()).into());
    }
    let inventory = scan_artifact_symbols(&artifact)?;
    let json = format!("{}\n", serde_json::to_string_pretty(&inventory)?);
    if let Some(output_path) = output_path {
        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&output_path, json)?;
        println!("artifact inventory: {}", output_path.display());
    } else {
        print!("{json}");
    }
    Ok(())
}

fn scan_artifact_symbols(artifact: &Path) -> Result<ArtifactSymbolInventory, Box<dyn Error>> {
    let tool = select_symbol_tool()?;
    let output = Command::new(&tool).arg("-g").arg(artifact).output()?;
    if !output.status.success() {
        return Err(format!(
            "symbol tool失敗 ({tool}): {}",
            String::from_utf8_lossy(&output.stderr).trim()
        )
        .into());
    }
    let mut symbols = parse_nm_symbols(
        &String::from_utf8(output.stdout)?,
        cfg!(target_os = "macos"),
    );
    symbols.sort_by(|left, right| {
        left.raw_name
            .cmp(&right.raw_name)
            .then_with(|| left.kind.cmp(&right.kind))
    });
    symbols.dedup();
    Ok(ArtifactSymbolInventory {
        schema_version: "reml.stdlib-artifact-symbol-inventory/1",
        artifact: artifact.to_string_lossy().replace('\\', "/"),
        tool,
        target_os: std::env::consts::OS,
        symbols,
    })
}

fn select_symbol_tool() -> Result<String, Box<dyn Error>> {
    for tool in ["llvm-nm", "nm"] {
        if Command::new(tool).arg("--version").output().is_ok() {
            return Ok(tool.into());
        }
    }
    Err("llvm-nm/nmが見つかりません".into())
}

fn parse_nm_symbols(text: &str, strip_macho_decoration: bool) -> Vec<ArtifactSymbol> {
    text.lines()
        .filter_map(|line| {
            let columns = line.split_whitespace().collect::<Vec<_>>();
            if columns.len() < 2 || line.trim_end().ends_with(':') {
                return None;
            }
            let raw_name = columns.last()?.to_string();
            let kind = columns.get(columns.len().saturating_sub(2))?.to_string();
            if kind.len() != 1 {
                return None;
            }
            let kind_char = kind.chars().next()?;
            let normalized_name = if strip_macho_decoration {
                raw_name.strip_prefix('_').unwrap_or(&raw_name).to_string()
            } else {
                raw_name.clone()
            };
            Some(ArtifactSymbol {
                raw_name,
                normalized_name,
                kind,
                defined: !matches!(kind_char, 'U' | 'u'),
            })
        })
        .collect()
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct GeneratedOutput {
    path: PathBuf,
    content: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct V3PilotProjection {
    schema_version: &'static str,
    generated_by: &'static str,
    contract: StdlibContractV3,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct V3FamilyProjection {
    schema_version: &'static str,
    generated_by: &'static str,
    family: String,
    contract: StdlibContractV3,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct V3FamilyIndex {
    schema_version: &'static str,
    generated_by: &'static str,
    families: BTreeMap<String, String>,
    surface_counts: BTreeMap<String, usize>,
    migration_stages: BTreeMap<String, &'static str>,
    total_surfaces: usize,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
enum HookKind {
    CustomScheme,
    BuiltinLowering,
    AbiAdapter,
    NativeFallback,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum HookStatus {
    Registered,
}

#[derive(Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct HookRegistryEntry {
    kind: HookKind,
    id: String,
    family: String,
    owner: String,
    status: HookStatus,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HookRegistryProjection {
    schema_version: &'static str,
    generated_by: &'static str,
    entries: Vec<HookRegistryEntry>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShadowProjectionIndex {
    schema_version: &'static str,
    generated_by: &'static str,
    families: BTreeMap<String, ShadowFamilyProjection>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShadowFamilyProjection {
    surface_count: usize,
    migration_stage: &'static str,
    frontend: String,
    backend: String,
    runtime: String,
    native_header: String,
    native_sources: String,
    native_make_sources: String,
}

fn generated_outputs(
    repository_root: &Path,
    inventory_path: &Path,
) -> Result<Vec<GeneratedOutput>, Box<dyn Error>> {
    let authored_contract = authored_contract();
    validate_catalog_v3(&authored_contract).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let canonical_manifest = canonical_manifest_from_authored(&authored_contract)?;
    let inventory = build_inventory(repository_root, &canonical_manifest, &authored_contract)?;
    validate_inventory_against_manifest(&inventory, &canonical_manifest)?;
    let migration_ledger = build_migration_ledger();
    validate_migration_ledger(&migration_ledger)?;
    let scope_delta = build_scope_delta_projection();
    validate_scope_delta(&scope_delta)?;
    let type_assignments = build_type_assignment_queue();
    validate_type_assignment_queue(&type_assignments)?;
    let parse_migration_units = build_parse_migration_units()?;
    validate_parse_migration_units(&parse_migration_units)?;
    let source_symbol_inventory =
        build_source_symbol_inventory(repository_root, &authored_contract)?;
    validate_source_symbol_inventory(&source_symbol_inventory)?;
    let type_semantics = type_semantic_contract_catalog();
    validate_type_semantic_contract_catalog(&type_semantics, &authored_contract)
        .map_err(|errors| errors.join("\n"))?;
    let runtime_type_lifecycles = runtime_type_lifecycle_catalog();
    validate_runtime_type_lifecycle_catalog(&runtime_type_lifecycles, &authored_contract)
        .map_err(|errors| errors.join("\n"))?;
    let hard_family_contract = hard_family_representative_contract();
    validate_contract_v3(&hard_family_contract).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| error.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    let family_shards = build_v3_family_shards(&authored_contract)?;
    let family_index = build_v3_family_index(&family_shards, authored_contract.surfaces.len())?;
    let hook_registry = build_hook_registry(&family_shards)?;
    let shadow_index = build_shadow_projection_index(&family_shards);

    let inventory_json = format!("{}\n", serde_json::to_string_pretty(&inventory)?);
    let mut outputs = vec![
        output(
            repository_root,
            Path::new(STDLIB_API_MANIFEST),
            format!("{}\n", serde_json::to_string_pretty(&canonical_manifest)?),
        ),
        output(repository_root, inventory_path, inventory_json),
        output(
            repository_root,
            Path::new(MIGRATION_LEDGER_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&migration_ledger)?),
        ),
        output(
            repository_root,
            Path::new(SCOPE_DELTA_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&scope_delta)?),
        ),
        output(
            repository_root,
            Path::new(TYPE_ASSIGNMENT_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&type_assignments)?),
        ),
        output(
            repository_root,
            Path::new(PARSE_MIGRATION_UNITS_PROJECTION),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&parse_migration_units)?
            ),
        ),
        output(
            repository_root,
            Path::new(SOURCE_SYMBOL_INVENTORY_PROJECTION),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&source_symbol_inventory)?
            ),
        ),
        output(
            repository_root,
            Path::new(V3_FAMILY_INDEX_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&family_index)?),
        ),
        output(
            repository_root,
            Path::new(V3_HOOK_REGISTRY_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&hook_registry)?),
        ),
        output(
            repository_root,
            Path::new(V3_SHADOW_INDEX_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&shadow_index)?),
        ),
        output(
            repository_root,
            Path::new(V3_TYPE_SEMANTICS_PROJECTION),
            format!("{}\n", serde_json::to_string_pretty(&type_semantics)?),
        ),
        output(
            repository_root,
            Path::new(V3_RUNTIME_TYPE_LIFECYCLES_PROJECTION),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&runtime_type_lifecycles)?
            ),
        ),
        output(
            repository_root,
            Path::new(V3_HARD_FAMILY_PROJECTION),
            format!(
                "{}\n",
                serde_json::to_string_pretty(&V3PilotProjection {
                    schema_version: STDLIB_CONTRACT_V3_SCHEMA_VERSION,
                    generated_by: "cargo xtask stdlib-contract generate",
                    contract: hard_family_contract,
                })?
            ),
        ),
    ];
    for family in family_shards.keys() {
        outputs.push(output(
            repository_root,
            &PathBuf::from(format!(
                "compiler/contracts/data/stdlib/v3/families/{family}.json"
            )),
            render_v3_family_projection(family, &family_shards)?,
        ));
    }
    outputs.extend(render_v3_shadow_outputs(
        repository_root,
        &family_shards,
        &type_semantics,
        &runtime_type_lifecycles,
    )?);
    Ok(outputs)
}

fn output(repository_root: &Path, path: &Path, content: String) -> GeneratedOutput {
    GeneratedOutput {
        path: repository_root.join(path),
        content,
    }
}

fn build_v3_family_shards(
    aggregate: &StdlibContractV3,
) -> Result<BTreeMap<String, StdlibContractV3>, Box<dyn Error>> {
    let families = aggregate
        .surfaces
        .iter()
        .map(|surface| surface.catalog_family.clone())
        .collect::<BTreeSet<_>>();
    let mut shards = BTreeMap::new();
    let mut projected_keys = BTreeSet::new();
    for family in families {
        let keys = aggregate
            .surfaces
            .iter()
            .filter(|surface| surface.catalog_family == family)
            .map(|surface| surface.key.clone())
            .collect::<BTreeSet<_>>();
        if keys.is_empty() {
            return Err(format!("empty v3 family shard: {family}").into());
        }
        for key in &keys {
            if !projected_keys.insert(key.clone()) {
                return Err(format!("v3 family shard surface重複: {}", key.0).into());
            }
        }
        let shard = StdlibContractV3 {
            surfaces: aggregate
                .surfaces
                .iter()
                .filter(|entry| keys.contains(&entry.key))
                .cloned()
                .collect(),
            frontend: aggregate
                .frontend
                .iter()
                .filter(|entry| keys.contains(&entry.surface_key))
                .cloned()
                .collect(),
            execution: aggregate
                .execution
                .iter()
                .filter(|entry| keys.contains(&entry.surface_key))
                .cloned()
                .collect(),
            artifact_abis: aggregate
                .artifact_abis
                .iter()
                .filter(|entry| match &entry.owner {
                    AbiOwnerKey::Surface { key } => keys.contains(key),
                    AbiOwnerKey::InternalOperation { key } => {
                        key.0 == family || key.0.starts_with(&format!("{family}."))
                    }
                })
                .cloned()
                .collect(),
        };
        validate_catalog_v3(&shard).map_err(|errors| {
            format!(
                "v3 family shard invalid ({family}): {}",
                errors
                    .into_iter()
                    .map(|error| error.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            )
        })?;
        let stage = family_migration_stage(&shard);
        if stage == "frontend_plane" {
            validate_frontend_contract_v3(&shard).map_err(|errors| {
                format!(
                    "v3 frontend-plane family shard invalid ({family}): {}",
                    errors
                        .into_iter()
                        .map(|error| error.to_string())
                        .collect::<Vec<_>>()
                        .join("; ")
                )
            })?;
        } else if stage == "execution_plane" {
            reml_contracts::stdlib::v3::validate_execution_contract_v3(&shard).map_err(
                |errors| {
                    format!(
                        "v3 execution-plane family shard invalid ({family}): {}",
                        errors
                            .into_iter()
                            .map(|error| error.to_string())
                            .collect::<Vec<_>>()
                            .join("; ")
                    )
                },
            )?;
        } else if stage == "full_plane" {
            validate_contract_v3(&shard).map_err(|errors| {
                format!(
                    "v3 full-plane family shard invalid ({family}): {}",
                    errors
                        .into_iter()
                        .map(|error| error.to_string())
                        .collect::<Vec<_>>()
                        .join("; ")
                )
            })?;
        }
        shards.insert(family, shard);
    }
    let aggregate_keys = aggregate
        .surfaces
        .iter()
        .map(|surface| surface.key.clone())
        .collect::<BTreeSet<_>>();
    if projected_keys != aggregate_keys {
        return Err("v3 family shardがaggregate surfaceを完全被覆していません".into());
    }
    Ok(shards)
}

fn build_v3_family_index(
    shards: &BTreeMap<String, StdlibContractV3>,
    expected_total: usize,
) -> Result<V3FamilyIndex, Box<dyn Error>> {
    let families = shards
        .keys()
        .map(|family| (family.clone(), format!("families/{family}.json")))
        .collect::<BTreeMap<_, _>>();
    if shards.keys().cloned().collect::<BTreeSet<_>>()
        != families.keys().cloned().collect::<BTreeSet<_>>()
    {
        return Err("v3 family indexとgenerated shard集合が一致しません".into());
    }
    let surface_counts = shards
        .iter()
        .map(|(family, contract)| (family.clone(), contract.surfaces.len()))
        .collect::<BTreeMap<_, _>>();
    let migration_stages = shards
        .iter()
        .map(|(family, contract)| (family.clone(), family_migration_stage(contract)))
        .collect::<BTreeMap<_, _>>();
    if surface_counts.values().sum::<usize>() != expected_total {
        return Err("v3 family index countがaggregateと一致しません".into());
    }
    Ok(V3FamilyIndex {
        schema_version: "reml.stdlib-contract-family-index/3",
        generated_by: "cargo xtask stdlib-contract generate",
        families,
        surface_counts,
        migration_stages,
        total_surfaces: expected_total,
    })
}

fn build_hook_registry(
    shards: &BTreeMap<String, StdlibContractV3>,
) -> Result<HookRegistryProjection, Box<dyn Error>> {
    let mut entries = Vec::new();
    let mut keys = BTreeSet::new();
    for (family, contract) in shards {
        for frontend in &contract.frontend {
            if let reml_contracts::stdlib::FrontendBinding::Custom { id } = &frontend.binding {
                register_hook(
                    &mut entries,
                    &mut keys,
                    HookKind::CustomScheme,
                    &id.0,
                    family,
                    &frontend.source_owner,
                    true,
                )?;
            }
        }
        for execution in &contract.execution {
            if let ExecutionRouteV3::CustomLlvm { id, .. } = &execution.route {
                register_hook(
                    &mut entries,
                    &mut keys,
                    HookKind::BuiltinLowering,
                    &id.0,
                    family,
                    &execution.backend_owner,
                    true,
                )?;
            }
            let fallback = match &execution.native_fallback {
                NativeFallbackPolicyV2::None => None,
                NativeFallbackPolicyV2::ComputesCheckedResult { id }
                | NativeFallbackPolicyV2::FeatureUnavailable { id }
                | NativeFallbackPolicyV2::PlatformSpecific { id } => Some(&id.0),
            };
            if let Some(id) = fallback {
                let owner = contract
                    .artifact_abis
                    .iter()
                    .find(|abi| {
                        matches!(&abi.owner, AbiOwnerKey::Surface { key } if key == &execution.surface_key)
                    })
                    .map(|abi| abi.native_owner.as_str())
                    .unwrap_or("");
                register_hook(
                    &mut entries,
                    &mut keys,
                    HookKind::NativeFallback,
                    id,
                    family,
                    owner,
                    !owner.is_empty() && owner != "not-applicable",
                )?;
            }
        }
        for abi in &contract.artifact_abis {
            if let AbiShape::SignatureDerived {
                adapter: Some(id), ..
            } = &abi.shape
            {
                register_hook(
                    &mut entries,
                    &mut keys,
                    HookKind::AbiAdapter,
                    &id.0,
                    family,
                    &abi.native_owner,
                    custom_abi_c_prototype(&id.0).is_some(),
                )?;
            }
        }
    }
    entries.sort_by(|left, right| {
        left.kind
            .cmp(&right.kind)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(HookRegistryProjection {
        schema_version: "reml.stdlib-hook-registry/3",
        generated_by: "cargo xtask stdlib-contract generate",
        entries,
    })
}

fn register_hook(
    entries: &mut Vec<HookRegistryEntry>,
    keys: &mut BTreeSet<(HookKind, String)>,
    kind: HookKind,
    id: &str,
    family: &str,
    owner: &str,
    registered: bool,
) -> Result<(), Box<dyn Error>> {
    if id.trim().is_empty() || owner.trim().is_empty() || !registered {
        return Err(
            format!("hook registry completeness failure: {kind:?}:{id} owner={owner:?}").into(),
        );
    }
    if !keys.insert((kind, id.into())) {
        return Err(format!("hook registry duplicate: {kind:?}:{id}").into());
    }
    entries.push(HookRegistryEntry {
        kind,
        id: id.into(),
        family: family.into(),
        owner: owner.into(),
        status: HookStatus::Registered,
    });
    Ok(())
}

fn build_shadow_projection_index(
    shards: &BTreeMap<String, StdlibContractV3>,
) -> ShadowProjectionIndex {
    let families = shards
        .iter()
        .map(|(family, contract)| {
            (
                family.clone(),
                ShadowFamilyProjection {
                    surface_count: contract.surfaces.len(),
                    migration_stage: family_migration_stage(contract),
                    frontend: format!("{V3_FRONTEND_ROOT}/{family}.rs"),
                    backend: format!("{V3_BACKEND_ROOT}/{family}.rs"),
                    runtime: format!("{V3_RUNTIME_ROOT}/{family}.rs"),
                    native_header: format!("{V3_NATIVE_HEADER_ROOT}/{family}.h"),
                    native_sources: format!("{V3_NATIVE_GENERATED_ROOT}/{family}.cmake"),
                    native_make_sources: format!("{V3_NATIVE_GENERATED_ROOT}/{family}.mk"),
                },
            )
        })
        .collect();
    ShadowProjectionIndex {
        schema_version: "reml.stdlib-shadow-projection-index/3",
        generated_by: "cargo xtask stdlib-contract generate",
        families,
    }
}

fn family_migration_stage(contract: &StdlibContractV3) -> &'static str {
    let value_count = contract
        .surfaces
        .iter()
        .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Value)
        .count();
    if contract.frontend.len() != contract.surfaces.len() {
        "catalog_only"
    } else if contract.execution.len() != value_count {
        "frontend_plane"
    } else if reml_contracts::stdlib::v3::validate_contract_v3(contract).is_err() {
        "execution_plane"
    } else {
        "full_plane"
    }
}

fn render_v3_shadow_outputs(
    repository_root: &Path,
    shards: &BTreeMap<String, StdlibContractV3>,
    type_semantics: &TypeSemanticContractCatalog,
    runtime_type_lifecycles: &RuntimeTypeLifecycleCatalog,
) -> Result<Vec<GeneratedOutput>, Box<dyn Error>> {
    let mut outputs = Vec::new();
    for (family, contract) in shards {
        outputs.push(output(
            repository_root,
            Path::new(&format!("{V3_FRONTEND_ROOT}/{family}.rs")),
            render_v3_frontend_shadow(family, contract),
        ));
        outputs.push(output(
            repository_root,
            Path::new(&format!("{V3_BACKEND_ROOT}/{family}.rs")),
            render_v3_backend_shadow(family, contract, type_semantics, runtime_type_lifecycles),
        ));
        outputs.push(output(
            repository_root,
            Path::new(&format!("{V3_RUNTIME_ROOT}/{family}.rs")),
            render_v3_runtime_shadow(family, contract),
        ));
        outputs.push(output(
            repository_root,
            Path::new(&format!("{V3_NATIVE_HEADER_ROOT}/{family}.h")),
            render_v3_native_header_shadow(family, contract)?,
        ));
        outputs.push(output(
            repository_root,
            Path::new(&format!("{V3_NATIVE_GENERATED_ROOT}/{family}.cmake")),
            render_v3_native_sources_shadow(family, contract),
        ));
        outputs.push(output(
            repository_root,
            Path::new(&format!("{V3_NATIVE_GENERATED_ROOT}/{family}.mk")),
            render_v3_native_make_sources_shadow(family, contract),
        ));
    }
    outputs.push(output(
        repository_root,
        Path::new(V3_NATIVE_ALL_HEADER),
        render_v3_native_all_header(shards),
    ));
    outputs.push(output(
        repository_root,
        Path::new(V3_NATIVE_CMAKE_AGGREGATE),
        render_v3_native_cmake_aggregate(shards),
    ));
    outputs.push(output(
        repository_root,
        Path::new(V3_NATIVE_MAKE_AGGREGATE),
        render_v3_native_make_aggregate(shards),
    ));
    Ok(outputs)
}

fn render_v3_frontend_shadow(family: &str, contract: &StdlibContractV3) -> String {
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface))
        .collect::<BTreeMap<_, _>>();
    let mut rendered = v3_rust_header(&format!("frontend registration shadow: {family}"));
    rendered.push_str(
        "#[derive(Clone, Copy, Debug, Eq, PartialEq)]\n\
         pub(crate) struct GeneratedV3Registration {\n\
         \x20   pub surface_key: &'static str,\n\
         \x20   pub canonical_path: &'static str,\n\
         \x20   pub category: &'static str,\n\
         \x20   pub type_parameters: &'static [&'static str],\n\
         \x20   pub signature_id: &'static str,\n\
         \x20   pub binding: &'static str,\n\
         \x20   pub phase: &'static str,\n\
         \x20   pub dependencies: &'static [&'static str],\n\
         \x20   pub produces: &'static [&'static str],\n\
         }\n\n\
         #[rustfmt::skip]\n\
         pub(crate) const REGISTRATIONS: &[GeneratedV3Registration] = &[\n",
    );
    for frontend in &contract.frontend {
        let surface = surfaces[&frontend.surface_key];
        let type_parameters = match &surface.declaration {
            SurfaceDeclaration::Type(declaration) => declaration
                .type_parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        };
        let dependencies = frontend
            .depends_on
            .iter()
            .map(|dependency| match dependency {
                RegistrationDependency::Surface { key } => key.0.clone(),
                RegistrationDependency::HookOutput { key } => format!("hook:{}", key.0),
            })
            .collect::<Vec<_>>();
        let produces = frontend
            .produces
            .iter()
            .map(|key| key.0.clone())
            .collect::<Vec<_>>();
        rendered.push_str(&format!(
            "    GeneratedV3Registration {{ surface_key: {:?}, canonical_path: {:?}, category: {:?}, type_parameters: {}, signature_id: {:?}, binding: {:?}, phase: {:?}, dependencies: {}, produces: {} }},\n",
            frontend.surface_key.0,
            surface.canonical_path,
            match surface.category {
                reml_contracts::stdlib::StdlibCategory::Value => "value",
                reml_contracts::stdlib::StdlibCategory::Type => "type",
                reml_contracts::stdlib::StdlibCategory::Constructor => "constructor",
            },
            rust_str_slice(&type_parameters),
            frontend
                .signature
                .as_ref()
                .map(|signature| signature.id.as_str())
                .unwrap_or(""),
            frontend_binding_name(&frontend.binding),
            registration_phase_name(frontend.registration_phase),
            rust_str_slice(&dependencies),
            rust_str_slice(&produces),
        ));
    }
    rendered.push_str("];\n");
    rendered
}

fn render_v3_backend_shadow(
    family: &str,
    contract: &StdlibContractV3,
    type_semantics: &TypeSemanticContractCatalog,
    runtime_type_lifecycles: &RuntimeTypeLifecycleCatalog,
) -> String {
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.canonical_path.as_str()))
        .collect::<BTreeMap<_, _>>();
    let surface_families = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.catalog_family.as_str()))
        .collect::<BTreeMap<_, _>>();
    let mut rendered = v3_rust_header(&format!("backend route/hook shadow: {family}"));
    rendered.push_str(
        "#[derive(Clone, Copy, Debug, Eq, PartialEq)]\n\
         pub(crate) struct GeneratedV3Route {\n\
         \x20   pub id: u64,\n\
         \x20   pub surface_key: &'static str,\n\
         \x20   pub canonical_path: &'static str,\n\
         \x20   pub route: &'static str,\n\
         \x20   pub abi_key: Option<&'static str>,\n\
         \x20   pub symbol: Option<&'static str>,\n\
         \x20   pub hook_key: Option<&'static str>,\n\
         }\n\n\
         #[rustfmt::skip]\n\
         pub(crate) const ROUTES: &[GeneratedV3Route] = &[\n",
    );
    for execution in &contract.execution {
        let (route, abi, hook) = v3_route_projection(&execution.route);
        let symbol = abi.and_then(|abi_key| {
            contract
                .artifact_abis
                .iter()
                .find(|contract| contract.abi_key.as_str() == abi_key)
                .and_then(|contract| {
                    contract
                        .providers
                        .iter()
                        .find(|provider| {
                            provider.role == ProviderRole::Canonical
                                && provider.strength == ArtifactProviderStrength::StrongRust
                        })
                        .or_else(|| {
                            contract
                                .providers
                                .iter()
                                .find(|provider| provider.role == ProviderRole::Canonical)
                        })
                })
                .map(|provider| provider.symbol.as_str())
        });
        rendered.push_str(&format!(
            "    GeneratedV3Route {{ id: {}, surface_key: {:?}, canonical_path: {:?}, route: {route:?}, abi_key: {}, symbol: {}, hook_key: {} }},\n",
            StdApiId::from_canonical_path(surfaces[&execution.surface_key]).0,
            execution.surface_key.0,
            surfaces[&execution.surface_key],
            rust_option(abi),
            rust_option(symbol),
            rust_option(hook),
        ));
    }
    rendered.push_str(
        "];\n\n\
         pub(crate) fn resolve_direct_symbol(id: u64) -> Option<&'static str> {\n\
         \x20   ROUTES.iter().find_map(|entry| {\n\
         \x20       (entry.id == id && entry.route == \"direct_native\")\n\
         \x20           .then_some(entry.symbol)\n\
         \x20           .flatten()\n\
         \x20   })\n\
         }\n\n\
         pub(crate) fn resolve_custom_hook(id: u64) -> Option<&'static str> {\n\
         \x20   ROUTES.iter().find_map(|entry| {\n\
         \x20       (entry.id == id && entry.route == \"custom_llvm\")\n\
         \x20           .then_some(entry.hook_key)\n\
         \x20           .flatten()\n\
         \x20   })\n\
         }\n\n\
         #[derive(Clone, Copy, Debug, Eq, PartialEq)]\n\
         pub(crate) struct GeneratedV3TypeLifecycle {\n\
         \x20   pub canonical_name: &'static str,\n\
         \x20   pub source_name: &'static str,\n\
         \x20   pub carrier: &'static str,\n\
         \x20   pub clone_strategy: &'static str,\n\
         \x20   pub drop_strategy: &'static str,\n\
         \x20   pub retain_symbol: Option<&'static str>,\n\
         \x20   pub release_symbol: Option<&'static str>,\n\
         \x20   pub backend_lowering_status: &'static str,\n\
         }\n\n\
         #[rustfmt::skip]\n\
         pub(crate) const TYPE_LIFECYCLES: &[GeneratedV3TypeLifecycle] = &[\n",
    );
    for entry in type_semantics
        .entries
        .iter()
        .filter(|entry| entry.family == family)
        .filter(|entry| {
            !runtime_type_lifecycles
                .entries
                .iter()
                .any(|runtime| runtime.surface_key == entry.surface_key)
        })
        .filter_map(|entry| {
            entry
                .lifecycle_abi
                .as_ref()
                .map(|lifecycle| (entry, lifecycle))
        })
    {
        let (entry, lifecycle) = entry;
        let SurfaceDeclaration::Type(_) = &entry.source_declaration else {
            unreachable!("validated type semantics entries are type declarations");
        };
        let source_name = entry
            .surface_key
            .0
            .strip_prefix("type:")
            .expect("validated type surface key");
        rendered.push_str(&format!(
            "    GeneratedV3TypeLifecycle {{ canonical_name: {:?}, source_name: {:?}, carrier: {:?}, clone_strategy: {:?}, drop_strategy: {:?}, retain_symbol: {}, release_symbol: {}, backend_lowering_status: {:?} }},\n",
            entry.canonical_name,
            source_name,
            lifecycle.carrier,
            backend_clone_strategy(&lifecycle.clone_strategy),
            backend_drop_strategy(&lifecycle.drop_strategy),
            rust_option(lifecycle.retain_symbol.as_deref()),
            rust_option(lifecycle.release_symbol.as_deref()),
            lifecycle.backend_lowering_status,
        ));
    }
    for entry in runtime_type_lifecycles.entries.iter().filter(|entry| {
        surface_families
            .get(&entry.surface_key)
            .is_some_and(|entry_family| *entry_family == family)
    }) {
        let lifecycle = &entry.lifecycle;
        rendered.push_str(&format!(
            "    GeneratedV3TypeLifecycle {{ canonical_name: {:?}, source_name: {:?}, carrier: {:?}, clone_strategy: {:?}, drop_strategy: {:?}, retain_symbol: {}, release_symbol: {}, backend_lowering_status: {:?} }},\n",
            entry.canonical_name,
            entry.type_token,
            lifecycle.carrier,
            lifecycle.clone_strategy,
            lifecycle.drop_strategy,
            rust_option(lifecycle.retain_symbol.as_deref()),
            rust_option(lifecycle.release_symbol.as_deref()),
            lifecycle.backend_lowering_status,
        ));
    }
    rendered.push_str(
        "];\n\n\
         pub(crate) fn resolve_type_lifecycle(\n\
         \x20   canonical_name: &str,\n\
         ) -> Option<&'static GeneratedV3TypeLifecycle> {\n\
         \x20   TYPE_LIFECYCLES\n\
         \x20       .iter()\n\
         \x20       .find(|entry| entry.canonical_name == canonical_name || entry.source_name == canonical_name)\n\
         }\n",
    );
    rendered
}

fn backend_clone_strategy(strategy: &str) -> &str {
    match strategy {
        "inc-ref" => "retain",
        strategy => strategy,
    }
}

fn backend_drop_strategy(strategy: &str) -> &str {
    match strategy {
        "dec-ref-last-owner" | "dec-ref-last-owner-recursive" => "last-owner-release",
        strategy => strategy,
    }
}

fn render_v3_runtime_shadow(family: &str, contract: &StdlibContractV3) -> String {
    let surfaces = contract
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.canonical_path.as_str()))
        .collect::<BTreeMap<_, _>>();
    let mut rendered = v3_rust_header(&format!("runtime provider shadow: {family}"));
    rendered.push_str(
        "#[derive(Clone, Copy, Debug, Eq, PartialEq)]\n\
         pub(crate) struct GeneratedV3ExpectedExport {\n\
         \x20   pub canonical_path: &'static str,\n\
         \x20   pub symbol: &'static str,\n\
         \x20   pub abi_kind: &'static str,\n\
         \x20   pub checked_symbol: Option<&'static str>,\n\
         }\n\n\
         #[rustfmt::skip]\n\
         pub(crate) const EXPORTS: &[GeneratedV3ExpectedExport] = &[\n",
    );
    for abi in &contract.artifact_abis {
        let AbiOwnerKey::Surface { key } = &abi.owner else {
            continue;
        };
        let canonical = abi
            .providers
            .iter()
            .find(|provider| {
                provider.role == ProviderRole::Canonical
                    && provider.strength == ArtifactProviderStrength::StrongRust
            })
            .or_else(|| {
                abi.providers
                    .iter()
                    .find(|provider| provider.role == ProviderRole::Canonical)
            })
            .expect("validated ABI has canonical provider");
        let checked = abi
            .providers
            .iter()
            .find(|provider| provider.role == ProviderRole::CheckedCompanion)
            .map(|provider| provider.symbol.as_str());
        let abi_kind = match &abi.shape {
            AbiShape::SignatureDerived { adapter: None, .. } => "simple",
            AbiShape::SignatureDerived {
                adapter: Some(_), ..
            } => "custom",
            AbiShape::Explicit { .. } => "explicit",
        };
        rendered.push_str(&format!(
            "    GeneratedV3ExpectedExport {{ canonical_path: {:?}, symbol: {:?}, abi_kind: {abi_kind:?}, checked_symbol: {} }},\n",
            surfaces[key],
            canonical.symbol,
            rust_option(checked),
        ));
    }
    rendered.push_str("];\n\n");
    rendered.push_str(
        "#[derive(Clone, Copy, Debug, Eq, PartialEq)]\n\
         pub(crate) struct GeneratedV3Provider {\n\
         \x20   pub abi_key: &'static str,\n\
         \x20   pub logical_operation: &'static str,\n\
         \x20   pub symbol: &'static str,\n\
         \x20   pub role: &'static str,\n\
         \x20   pub strength: &'static str,\n\
         \x20   pub target: &'static str,\n\
         \x20   pub features: &'static [&'static str],\n\
         }\n\n\
         #[rustfmt::skip]\n\
         pub(crate) const PROVIDERS: &[GeneratedV3Provider] = &[\n",
    );
    for abi in &contract.artifact_abis {
        for provider in &abi.providers {
            rendered.push_str(&format!(
                "    GeneratedV3Provider {{ abi_key: {:?}, logical_operation: {:?}, symbol: {:?}, role: {:?}, strength: {:?}, target: {:?}, features: {} }},\n",
                abi.abi_key.0,
                abi.logical_operation,
                provider.symbol,
                provider_role_name(provider.role),
                provider_strength_name(provider.strength),
                provider.target,
                rust_str_slice(&provider.feature_condition),
            ));
        }
    }
    rendered.push_str("];\n");
    rendered
}

fn render_v3_native_header_shadow(
    family: &str,
    contract: &StdlibContractV3,
) -> Result<String, Box<dyn Error>> {
    let guard = format!("REML_STDLIB_V3_{}_H", c_macro_name(family));
    let mut rendered = format!(
        "/* @generated by cargo xtask stdlib-contract generate. DO NOT EDIT. */\n#ifndef {guard}\n#define {guard}\n\n#include <stdbool.h>\n#include <stddef.h>\n#include <stdint.h>\n\n"
    );
    for abi in &contract.artifact_abis {
        for (index, provider) in abi.providers.iter().enumerate() {
            rendered.push_str(&format!(
                "#define REML_V3_SYMBOL_{}_{}_{} {:?}\n",
                c_macro_name(family),
                c_macro_name(&abi.abi_key.0),
                index,
                provider.symbol,
            ));
        }
        match &abi.shape {
            AbiShape::SignatureDerived {
                adapter: Some(id), ..
            } => {
                let prototype = custom_abi_c_prototype(&id.0)
                    .ok_or_else(|| format!("custom ABI prototype missing: {}", id.0))?;
                rendered.push_str(prototype);
                rendered.push('\n');
            }
            AbiShape::Explicit {
                parameters, result, ..
            } => {
                let provider = abi
                    .providers
                    .iter()
                    .find(|provider| {
                        provider.role == ProviderRole::Canonical
                            && provider.strength == ArtifactProviderStrength::StrongRust
                    })
                    .or_else(|| {
                        abi.providers
                            .iter()
                            .find(|provider| provider.role == ProviderRole::Canonical)
                    })
                    .or_else(|| {
                        abi.providers
                            .iter()
                            .find(|provider| provider.role == ProviderRole::Internal)
                    })
                    .ok_or_else(|| format!("canonical ABI provider missing: {}", abi.abi_key.0))?;
                rendered.push_str(&render_explicit_abi_prototype(
                    &provider.symbol,
                    parameters,
                    result,
                )?);
                rendered.push('\n');
            }
            AbiShape::SignatureDerived { adapter: None, .. } => {}
        }
    }
    rendered.push_str(&format!("\n#endif /* {guard} */\n"));
    Ok(rendered)
}

fn render_v3_native_sources_shadow(family: &str, contract: &StdlibContractV3) -> String {
    let sources = v3_native_sources(contract);
    let mut rendered = format!(
        "# @generated by cargo xtask stdlib-contract generate. DO NOT EDIT.\nset(REML_STDLIB_V3_{}_NATIVE_SOURCES\n",
        c_macro_name(family)
    );
    for source in sources {
        rendered.push_str(&format!("  ${{CMAKE_CURRENT_LIST_DIR}}/../../{source}\n"));
    }
    rendered.push_str(")\n");
    rendered
}

fn render_v3_native_make_sources_shadow(family: &str, contract: &StdlibContractV3) -> String {
    let mut rendered = format!(
        "# @generated by cargo xtask stdlib-contract generate. DO NOT EDIT.\nREML_STDLIB_V3_{}_NATIVE_SOURCES :=",
        c_macro_name(family)
    );
    for source in v3_native_sources(contract) {
        rendered.push(' ');
        rendered.push_str(source);
    }
    rendered.push('\n');
    rendered
}

fn v3_native_sources(contract: &StdlibContractV3) -> BTreeSet<&str> {
    contract
        .artifact_abis
        .iter()
        .flat_map(|abi| abi.providers.iter())
        .filter_map(|provider| {
            provider
                .source_owner
                .strip_prefix("runtime/native/")
                .filter(|source| source.ends_with(".c"))
        })
        .collect()
}

fn render_v3_native_all_header(shards: &BTreeMap<String, StdlibContractV3>) -> String {
    let mut rendered = String::from(
        "/* @generated by cargo xtask stdlib-contract generate. DO NOT EDIT. */\n#ifndef REML_STDLIB_V3_ALL_H\n#define REML_STDLIB_V3_ALL_H\n\n",
    );
    for family in shards.keys() {
        rendered.push_str(&format!("#include \"{family}.h\"\n"));
    }
    rendered.push_str("\n#endif /* REML_STDLIB_V3_ALL_H */\n");
    rendered
}

fn render_v3_native_cmake_aggregate(shards: &BTreeMap<String, StdlibContractV3>) -> String {
    let mut rendered =
        String::from("# @generated by cargo xtask stdlib-contract generate. DO NOT EDIT.\n");
    for family in shards.keys() {
        rendered.push_str(&format!(
            "include(${{CMAKE_CURRENT_LIST_DIR}}/{family}.cmake)\n"
        ));
    }
    rendered.push_str("set(REML_STDLIB_V3_NATIVE_SOURCES\n");
    for family in shards.keys() {
        rendered.push_str(&format!(
            "  ${{REML_STDLIB_V3_{}_NATIVE_SOURCES}}\n",
            c_macro_name(family)
        ));
    }
    rendered.push_str(")\n");
    rendered
}

fn render_v3_native_make_aggregate(shards: &BTreeMap<String, StdlibContractV3>) -> String {
    let mut rendered =
        String::from("# @generated by cargo xtask stdlib-contract generate. DO NOT EDIT.\n");
    for family in shards.keys() {
        rendered.push_str(&format!("include generated/v3/{family}.mk\n"));
    }
    rendered.push_str("REML_STDLIB_V3_NATIVE_SOURCES :=");
    for family in shards.keys() {
        rendered.push_str(&format!(
            " $(REML_STDLIB_V3_{}_NATIVE_SOURCES)",
            c_macro_name(family)
        ));
    }
    rendered.push('\n');
    rendered
}

fn v3_rust_header(description: &str) -> String {
    format!(
        "// @generated by cargo xtask stdlib-contract generate. DO NOT EDIT.\n// {description}; contract schema {STDLIB_CONTRACT_V3_SCHEMA_VERSION}.\n#![allow(dead_code)]\n\n"
    )
}

fn frontend_binding_name(binding: &reml_contracts::stdlib::FrontendBinding) -> &'static str {
    match binding {
        reml_contracts::stdlib::FrontendBinding::Generated => "generated",
        reml_contracts::stdlib::FrontendBinding::Custom { .. } => "custom",
        reml_contracts::stdlib::FrontendBinding::None => "none",
    }
}

fn registration_phase_name(phase: RegistrationPhase) -> &'static str {
    match phase {
        RegistrationPhase::BuiltinPreludeType => "builtin_prelude_type",
        RegistrationPhase::StdlibType => "stdlib_type",
        RegistrationPhase::Constructor => "constructor",
        RegistrationPhase::BaseValue => "base_value",
        RegistrationPhase::DependentValue => "dependent_value",
        RegistrationPhase::InternalHelper => "internal_helper",
    }
}

fn v3_route_projection(route: &ExecutionRouteV3) -> (&'static str, Option<&str>, Option<&str>) {
    match route {
        ExecutionRouteV3::FrontendOnly => ("frontend_only", None, None),
        ExecutionRouteV3::DirectNative { abi_key } => {
            ("direct_native", Some(abi_key.as_str()), None)
        }
        ExecutionRouteV3::CustomLlvm { id, abi_keys } => (
            "custom_llvm",
            abi_keys.first().map(|key| key.as_str()),
            Some(id.0.as_str()),
        ),
        ExecutionRouteV3::RuntimeOperation { key, abi_key } => (
            "runtime_operation",
            Some(abi_key.as_str()),
            Some(key.as_str()),
        ),
        ExecutionRouteV3::InterpreterOnly { id } => ("interpreter_only", None, Some(id.as_str())),
        ExecutionRouteV3::Unsupported { .. } => ("unsupported", None, None),
        ExecutionRouteV3::NotClassified { .. } => ("not_classified", None, None),
    }
}

fn provider_role_name(role: ProviderRole) -> &'static str {
    match role {
        ProviderRole::Canonical => "canonical",
        ProviderRole::CheckedCompanion => "checked_companion",
        ProviderRole::Internal => "internal",
        ProviderRole::HostImport => "host_import",
    }
}

fn provider_strength_name(strength: ArtifactProviderStrength) -> &'static str {
    match strength {
        ArtifactProviderStrength::StrongRust => "strong_rust",
        ArtifactProviderStrength::WeakC => "weak_c",
        ArtifactProviderStrength::StrongC => "strong_c",
        ArtifactProviderStrength::PlatformSpecific => "platform_specific",
        ArtifactProviderStrength::Imported => "imported",
    }
}

fn rust_str_slice(values: &[String]) -> String {
    format!(
        "&[{}]",
        values
            .iter()
            .map(|value| format!("{value:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

fn render_v3_family_projection(
    family: &str,
    shards: &BTreeMap<String, StdlibContractV3>,
) -> Result<String, Box<dyn Error>> {
    let contract = shards
        .get(family)
        .ok_or_else(|| format!("v3 family shard missing: {family}"))?
        .clone();
    Ok(format!(
        "{}\n",
        serde_json::to_string_pretty(&V3FamilyProjection {
            schema_version: STDLIB_CONTRACT_V3_SCHEMA_VERSION,
            generated_by: "cargo xtask stdlib-contract generate",
            family: family.into(),
            contract,
        })?
    ))
}

fn ensure_no_orphan_v3_outputs(
    repository_root: &Path,
    outputs: &[GeneratedOutput],
) -> Result<(), Box<dyn Error>> {
    let roots = [
        "compiler/contracts/data/stdlib/v3",
        V3_FRONTEND_ROOT,
        V3_BACKEND_ROOT,
        V3_RUNTIME_ROOT,
        V3_NATIVE_HEADER_ROOT,
        V3_NATIVE_GENERATED_ROOT,
    ]
    .map(|root| repository_root.join(root));
    let expected = outputs
        .iter()
        .filter(|output| roots.iter().any(|root| output.path.starts_with(root)))
        .map(|output| output.path.clone())
        .collect::<BTreeSet<_>>();
    let mut actual = BTreeSet::new();
    for root in &roots {
        collect_files_recursively(root, &mut actual)?;
    }
    let orphans = actual.difference(&expected).collect::<Vec<_>>();
    if !orphans.is_empty() {
        return Err(format!(
            "orphan v3 generated output: {}",
            orphans
                .iter()
                .map(|path| path.display().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        )
        .into());
    }
    Ok(())
}

fn collect_files_recursively(
    directory: &Path,
    files: &mut BTreeSet<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    if !directory.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_files_recursively(&path, files)?;
        } else if path.is_file() {
            files.insert(path);
        }
    }
    Ok(())
}

fn ensure_content_matches(path: &Path, checked_in: &str, expected: &str) -> Result<(), String> {
    if checked_in == expected {
        Ok(())
    } else {
        Err(format!("generated outputがstaleです: {}", path.display()))
    }
}

fn repository_root() -> Result<PathBuf, Box<dyn Error>> {
    crate::find_repo_root()
}

fn canonical_manifest_from_authored(
    authored: &StdlibContractV3,
) -> Result<StdApiManifest, Box<dyn Error>> {
    let mut entries = Vec::with_capacity(authored.surfaces.len());
    let mut keys = BTreeSet::new();
    for surface in &authored.surfaces {
        let category = match surface.category {
            StdlibCategory::Value => StdApiCategory::Value,
            StdlibCategory::Type => StdApiCategory::Type,
            StdlibCategory::Constructor => StdApiCategory::Constructor,
        };
        let source_path = surface.source_path().into_owned();
        if !keys.insert((category, source_path.clone())) {
            return Err(format!("公開ソース名が重複しています: {source_path}").into());
        }
        let runtime_owner = if category == StdApiCategory::Value {
            surface
                .canonical_path
                .split('.')
                .take(3)
                .collect::<Vec<_>>()
                .join(".")
        } else {
            "language.prelude".into()
        };
        let identity_path =
            (source_path != surface.canonical_path).then(|| surface.canonical_path.clone());
        entries.push(StdApiEntry {
            category,
            source_path,
            identity_path,
            owner_namespace: surface.namespace.clone(),
            runtime_owner,
        });
    }
    let category_name = |category| match category {
        StdApiCategory::Constructor => "constructor",
        StdApiCategory::Type => "type",
        StdApiCategory::Value => "value",
    };
    entries.sort_by(|left, right| {
        (category_name(left.category), &left.source_path)
            .cmp(&(category_name(right.category), &right.source_path))
    });
    let counts = StdApiManifestCounts {
        values: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Value)
            .count(),
        types: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Type)
            .count(),
        constructors: entries
            .iter()
            .filter(|entry| entry.category == StdApiCategory::Constructor)
            .count(),
        total: entries.len(),
    };
    let canonical = StdApiManifest {
        schema_version: STDLIB_API_MANIFEST_SCHEMA_VERSION.into(),
        source: "compiler/contracts/src/stdlib/v3::authored_contract".into(),
        counts,
        entries,
    };
    validate_manifest(&canonical)?;
    Ok(canonical)
}

fn build_inventory(
    repository_root: &Path,
    canonical: &StdApiManifest,
    authored: &StdlibContractV3,
) -> Result<StdlibImplementationInventory, Box<dyn Error>> {
    let surfaces = authored
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.canonical_path.as_str()))
        .collect::<BTreeMap<_, _>>();
    let surface_keys = authored
        .surfaces
        .iter()
        .map(|surface| ((surface.category, surface.source_path()), &surface.key))
        .collect::<BTreeMap<_, _>>();
    let authored_direct_symbols = authored
        .artifact_abis
        .iter()
        .filter_map(|abi| {
            let AbiOwnerKey::Surface { key } = &abi.owner else {
                return None;
            };
            abi.providers
                .iter()
                .find(|provider| provider.role == ProviderRole::Canonical)
                .map(|provider| (key, provider.symbol.as_str()))
        })
        .collect::<BTreeMap<_, _>>();
    let backend_route_ids = authored
        .execution
        .iter()
        .filter(|execution| matches!(execution.route, ExecutionRouteV3::CustomLlvm { .. }))
        .map(|execution| {
            surfaces
                .get(&execution.surface_key)
                .copied()
                .map(|path| StdApiId::from_canonical_path(path).0)
                .ok_or_else(|| {
                    format!(
                        "custom LLVM routeのsurfaceが見つかりません: {}",
                        execution.surface_key.0
                    )
                })
        })
        .collect::<Result<BTreeSet<_>, _>>()?;
    let frontend_only_surfaces = authored
        .execution
        .iter()
        .filter(|execution| execution.route == ExecutionRouteV3::FrontendOnly)
        .map(|execution| &execution.surface_key)
        .collect::<BTreeSet<_>>();
    let canonical_value_ids = canonical
        .entries
        .iter()
        .filter_map(|entry| entry.id().map(|id| id.0))
        .collect::<BTreeSet<_>>();
    let unmatched_backend_route_ids = backend_route_ids
        .difference(&canonical_value_ids)
        .copied()
        .collect::<Vec<_>>();
    let rust_files = runtime_rust_files(repository_root)?;
    let native_c_files = source_files(&repository_root.join(RUNTIME_NATIVE_SOURCE_ROOT), &["c"])?;
    let native_header_files = source_files_excluding(
        &repository_root.join(RUNTIME_NATIVE_HEADER_ROOT),
        &["h"],
        &[repository_root.join(V3_NATIVE_HEADER_ROOT)],
    )?;

    let mut entries = Vec::with_capacity(canonical.entries.len());
    let mut findings = Vec::<ImplementationInventoryFinding>::new();
    for entry in canonical.entries.iter().cloned() {
        let category = match entry.category {
            StdApiCategory::Value => InventoryCategory::Value,
            StdApiCategory::Type => InventoryCategory::Type,
            StdApiCategory::Constructor => InventoryCategory::Constructor,
        };
        let id = entry.id();
        let contract_category = match entry.category {
            StdApiCategory::Value => StdlibCategory::Value,
            StdApiCategory::Type => StdlibCategory::Type,
            StdApiCategory::Constructor => StdlibCategory::Constructor,
        };
        let surface_key = surface_keys.get(&(
            contract_category,
            std::borrow::Cow::Borrowed(entry.source_path.as_str()),
        ));
        let generated_direct_symbol = surface_key
            .and_then(|key| authored_direct_symbols.get(key))
            .copied();
        let direct_symbol = generated_direct_symbol.or_else(|| id.and_then(direct_native_symbol));
        let custom_llvm = id.is_some_and(|id| backend_route_ids.contains(&id.0));
        let route = match (direct_symbol.is_some(), custom_llvm, id.is_some()) {
            (true, true, _) => BackendRouteObservation::DirectNativeAndCustomLlvm,
            (true, false, _) => BackendRouteObservation::DirectNative,
            (false, true, _) => BackendRouteObservation::CustomLlvm,
            (false, false, true)
                if surface_key.is_some_and(|key| frontend_only_surfaces.contains(key)) =>
            {
                BackendRouteObservation::FrontendOnlyCandidate
            }
            (false, false, true) => BackendRouteObservation::Unclassified,
            (false, false, false) => BackendRouteObservation::NotApplicable,
        };
        let mut candidates = direct_symbol
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        candidates.sort();

        let rust = observe_rust_exports(repository_root, &rust_files, &candidates)?;
        let native_c = observe_text_symbols(repository_root, &native_c_files, &candidates)?;
        let native_header =
            observe_text_symbols(repository_root, &native_header_files, &candidates)?;
        let generated_route_evidence = generated_direct_symbol
            .map(|_| {
                let family = entry
                    .source_path
                    .split('.')
                    .nth(1)
                    .expect("std.* canonical family");
                format!("{V3_BACKEND_ROOT}/{family}.rs")
            })
            .into_iter()
            .collect::<Vec<_>>();
        let backend_evidence = match route {
            BackendRouteObservation::DirectNative if generated_direct_symbol.is_some() => {
                generated_route_evidence
            }
            BackendRouteObservation::DirectNative => {
                vec!["compiler/contracts/src/stdlib/v3 authored ABI providers".into()]
            }
            BackendRouteObservation::CustomLlvm => vec![BACKEND_ROUTES.into()],
            BackendRouteObservation::DirectNativeAndCustomLlvm => vec![
                "compiler/contracts/src/stdlib/v3 authored ABI providers".into(),
                BACKEND_ROUTES.into(),
            ],
            BackendRouteObservation::FrontendOnlyCandidate => {
                vec!["compiler/contracts/src/stdlib/v3 authored frontend-only route".into()]
            }
            BackendRouteObservation::UnsupportedCandidate
            | BackendRouteObservation::Unclassified
            | BackendRouteObservation::NotApplicable => Vec::new(),
        };

        if route == BackendRouteObservation::Unclassified {
            findings.push(ImplementationInventoryFinding {
                finding_id: String::new(),
                source_path: entry.source_path.clone(),
                kind: "execution_route_unclassified".into(),
                summary: "canonical valueにdirect/custom routeの観測がなく、execution route判断が必要です"
                    .into(),
                owner: "SIC2-I/route-classification".into(),
                reopen_condition: "family FG3までにfrontend_only/unsupported/custom/direct/internalのいずれかへ分類する"
                    .into(),
            });
        }

        entries.push(ImplementationInventoryEntry {
            category,
            source_path: entry.source_path,
            std_api_id: id.map(|id| id.0),
            owner_namespace: entry.owner_namespace,
            runtime_owner: entry.runtime_owner,
            frontend: LayerObservation {
                status: ObservationStatus::Observed,
                evidence: vec!["compiler/contracts/data/stdlib_api_manifest.json".into()],
            },
            backend: BackendObservation {
                route,
                direct_symbol: direct_symbol.map(str::to_string),
                evidence: backend_evidence,
            },
            runtime: RuntimeObservation {
                candidate_symbols: candidates,
                rust,
                native_c,
                native_header,
            },
        });
    }

    entries.sort_by(|left, right| {
        left.source_path
            .cmp(&right.source_path)
            .then_with(|| format!("{:?}", left.category).cmp(&format!("{:?}", right.category)))
    });
    findings.sort_by(|left, right| left.source_path.cmp(&right.source_path));
    for (index, finding) in findings.iter_mut().enumerate() {
        finding.finding_id = format!("SIC-G0-{:03}", index + 1);
    }

    let counts = ImplementationInventoryCounts {
        values: entries
            .iter()
            .filter(|entry| entry.category == InventoryCategory::Value)
            .count(),
        types: entries
            .iter()
            .filter(|entry| entry.category == InventoryCategory::Type)
            .count(),
        constructors: entries
            .iter()
            .filter(|entry| entry.category == InventoryCategory::Constructor)
            .count(),
        total: entries.len(),
        frontend_observed: entries
            .iter()
            .filter(|entry| entry.frontend.status == ObservationStatus::Observed)
            .count(),
        backend_direct_native: entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.backend.route,
                    BackendRouteObservation::DirectNative
                        | BackendRouteObservation::DirectNativeAndCustomLlvm
                )
            })
            .count(),
        backend_custom_llvm: entries
            .iter()
            .filter(|entry| {
                matches!(
                    entry.backend.route,
                    BackendRouteObservation::CustomLlvm
                        | BackendRouteObservation::DirectNativeAndCustomLlvm
                )
            })
            .count(),
        backend_unclassified: entries
            .iter()
            .filter(|entry| entry.backend.route == BackendRouteObservation::Unclassified)
            .count(),
        backend_unmatched_route_ids: unmatched_backend_route_ids.len(),
        runtime_rust_observed: entries
            .iter()
            .filter(|entry| entry.runtime.rust.status == ObservationStatus::Observed)
            .count(),
        runtime_native_c_observed: entries
            .iter()
            .filter(|entry| entry.runtime.native_c.status == ObservationStatus::Observed)
            .count(),
        runtime_native_header_observed: entries
            .iter()
            .filter(|entry| entry.runtime.native_header.status == ObservationStatus::Observed)
            .count(),
        findings: findings.len(),
    };

    Ok(StdlibImplementationInventory {
        schema_version: STDLIB_IMPLEMENTATION_INVENTORY_SCHEMA_VERSION.into(),
        source: [
            STDLIB_API_MANIFEST,
            "compiler/contracts/src/execution.rs",
            BACKEND_ROUTES,
        ]
        .into_iter()
        .map(String::from)
        .chain(runtime_source_roots())
        .collect(),
        generated_by: "cargo xtask stdlib-contract generate".into(),
        counts,
        entries,
        unmatched_backend_route_ids,
        findings,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct RawSourceSymbol {
    raw_symbol: String,
    kind: SourceSymbolKind,
    strength: ProviderStrength,
    source_path: String,
    line: usize,
    cfg_conditions: Vec<String>,
}

fn build_source_symbol_inventory(
    repository_root: &Path,
    authored: &StdlibContractV3,
) -> Result<StdlibSourceSymbolInventory, Box<dyn Error>> {
    let mut providers = BTreeMap::<String, (SymbolScopeClassification, BTreeSet<String>)>::new();
    let surface_paths = authored
        .surfaces
        .iter()
        .map(|surface| (&surface.key, surface.canonical_path.as_str()))
        .collect::<BTreeMap<_, _>>();
    let mut abi_paths = BTreeMap::<&AbiKey, BTreeSet<String>>::new();
    for execution in &authored.execution {
        let Some(path) = surface_paths.get(&execution.surface_key) else {
            continue;
        };
        let abi_keys = match &execution.route {
            ExecutionRouteV3::DirectNative { abi_key }
            | ExecutionRouteV3::RuntimeOperation { abi_key, .. } => vec![abi_key],
            ExecutionRouteV3::CustomLlvm { abi_keys, .. } => abi_keys.iter().collect(),
            _ => Vec::new(),
        };
        for abi_key in abi_keys {
            abi_paths.entry(abi_key).or_default().insert((*path).into());
        }
    }
    for abi in &authored.artifact_abis {
        let Some(paths) = abi_paths.get(&abi.abi_key) else {
            continue;
        };
        for provider_contract in &abi.providers {
            let symbol = provider_contract.symbol.as_str();
            let provider = providers
                .entry(symbol.into())
                .or_insert_with(|| (SymbolScopeClassification::ContractProvider, BTreeSet::new()));
            provider.0 = SymbolScopeClassification::ContractProvider;
            provider.1.extend(paths.iter().cloned());
        }
    }

    let rust_files = runtime_rust_files(repository_root)?;
    let native_files = source_files(
        &repository_root.join(RUNTIME_NATIVE_SOURCE_ROOT),
        &["c", "cc", "cpp", "cxx", "m", "mm"],
    )?;
    let header_files = source_files_excluding(
        &repository_root.join(RUNTIME_NATIVE_HEADER_ROOT),
        &["h", "hh", "hpp"],
        &[repository_root.join(V3_NATIVE_HEADER_ROOT)],
    )?;

    let mut raw_entries = Vec::new();
    for file in rust_files {
        let path = relative_path(repository_root, &file);
        let text = fs::read_to_string(&file)?;
        raw_entries.extend(
            parse_rust_source_exports(&text)
                .into_iter()
                .map(|mut entry| {
                    entry.source_path.clone_from(&path);
                    entry
                }),
        );
    }
    for (files, header) in [(native_files, false), (header_files, true)] {
        for file in files {
            let path = relative_path(repository_root, &file);
            let text = fs::read_to_string(&file)?;
            raw_entries.extend(parse_c_source_symbols(&text, header).into_iter().map(
                |mut entry| {
                    entry.source_path.clone_from(&path);
                    entry
                },
            ));
        }
    }

    let mut entries = raw_entries
        .into_iter()
        .map(|entry| classify_source_symbol(entry, &providers))
        .collect::<Vec<_>>();
    entries.sort_by(|left, right| {
        left.source_path
            .cmp(&right.source_path)
            .then_with(|| left.line.cmp(&right.line))
            .then_with(|| left.kind.cmp(&right.kind))
            .then_with(|| left.raw_symbol.cmp(&right.raw_symbol))
    });
    entries.dedup_by(|left, right| {
        left.source_path == right.source_path
            && left.line == right.line
            && left.kind == right.kind
            && left.raw_symbol == right.raw_symbol
    });
    let counts = source_symbol_counts(&entries);
    Ok(StdlibSourceSymbolInventory {
        schema_version: STDLIB_SYMBOL_INVENTORY_SCHEMA_VERSION.into(),
        source_roots: runtime_source_roots().collect(),
        generated_by: "cargo xtask stdlib-contract generate".into(),
        counts,
        entries,
    })
}

fn classify_source_symbol(
    entry: RawSourceSymbol,
    providers: &BTreeMap<String, (SymbolScopeClassification, BTreeSet<String>)>,
) -> SourceSymbolEntry {
    let (classification, reason, canonical_paths) = if let Some((classification, paths)) =
        providers.get(&entry.raw_symbol)
    {
        (
            *classification,
            match classification {
                SymbolScopeClassification::ContractProvider => "four-plane pilot contract provider",
                _ => "legacy direct route provider",
            },
            paths.iter().cloned().collect(),
        )
    } else if is_stdlib_symbol_candidate(&entry.raw_symbol, &entry.source_path) {
        (
            SymbolScopeClassification::LegacyStdlibCandidate,
            "stdlib-like symbolまたはknown stdlib source owner",
            Vec::new(),
        )
    } else if is_runtime_primitive(&entry.raw_symbol) {
        (
            SymbolScopeClassification::RuntimePrimitive,
            "core runtime ABI prefix; stdlib logical operationへのjoinなし",
            Vec::new(),
        )
    } else {
        (
            SymbolScopeClassification::OutOfStdlibScope,
            "stdlib候補条件に該当しないruntime/native source symbol",
            Vec::new(),
        )
    };
    SourceSymbolEntry {
        raw_symbol: entry.raw_symbol,
        kind: entry.kind,
        strength: entry.strength,
        source_path: entry.source_path,
        line: entry.line,
        cfg_conditions: entry.cfg_conditions,
        classification,
        classification_reason: reason.into(),
        canonical_paths,
    }
}

fn is_stdlib_symbol_candidate(symbol: &str, source_path: &str) -> bool {
    symbol.starts_with("reml_std_")
        || symbol.contains("_std_")
        || symbol.contains("u002E")
        // 実行基盤の組み込み関数は同じファイルの標準 API と分けて記録する。
        || (source_path.contains("/stdlib/") && !is_runtime_primitive(symbol))
        || source_path.ends_with("/parse/ffi.rs")
        || source_path.contains("/parse/ffi/")
        || source_path
            .rsplit('/')
            .next()
            .is_some_and(|name| name.starts_with("std_"))
}

fn is_runtime_primitive(symbol: &str) -> bool {
    [
        "reml_rt_",
        "reml_runtime_",
        "reml_abi_",
        "reml_gc_",
        "reml_alloc_",
    ]
    .iter()
    .any(|prefix| symbol.starts_with(prefix))
}

fn parse_rust_source_exports(text: &str) -> Vec<RawSourceSymbol> {
    let mut entries = Vec::new();
    let mut cfg_conditions = Vec::new();
    let mut export_name = None;
    let mut exported = false;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.starts_with("#[cfg(") {
            cfg_conditions.push(trimmed.into());
            continue;
        }
        if trimmed.starts_with("#[") {
            if trimmed.contains("export_name") {
                export_name = quoted_attribute_value(trimmed).map(str::to_string);
                exported = export_name.is_some();
            } else if matches!(trimmed, "#[no_mangle]" | "#[unsafe(no_mangle)]") {
                exported = true;
            }
            continue;
        }
        if exported {
            if let Some(function) = extern_function_name(trimmed) {
                entries.push(RawSourceSymbol {
                    raw_symbol: export_name.take().unwrap_or_else(|| function.into()),
                    kind: SourceSymbolKind::RustExport,
                    strength: ProviderStrength::Strong,
                    source_path: String::new(),
                    line: index + 1,
                    cfg_conditions: std::mem::take(&mut cfg_conditions),
                });
                exported = false;
                continue;
            }
        }
        if !trimmed.is_empty() && !trimmed.starts_with("///") && !trimmed.starts_with("//") {
            cfg_conditions.clear();
            export_name = None;
            exported = false;
        }
    }
    entries
}

fn quoted_attribute_value(attribute: &str) -> Option<&str> {
    let (_, value) = attribute.split_once('=')?;
    let start = value.find('"')? + 1;
    let rest = value.get(start..)?;
    let end = rest.find('"')?;
    rest.get(..end)
}

fn parse_c_source_symbols(text: &str, header: bool) -> Vec<RawSourceSymbol> {
    let mut entries = Vec::new();
    let mut cfg_stack = Vec::<String>::new();
    let mut statement = String::new();
    let mut statement_line = 0;
    let mut statement_cfg = Vec::new();
    let mut brace_depth = 0isize;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if update_preprocessor_stack(trimmed, &mut cfg_stack) {
            if let Some(name) = function_like_macro_name(trimmed) {
                entries.push(RawSourceSymbol {
                    raw_symbol: name.into(),
                    kind: SourceSymbolKind::FunctionLikeMacro,
                    strength: ProviderStrength::Unknown,
                    source_path: String::new(),
                    line: index + 1,
                    cfg_conditions: cfg_stack.clone(),
                });
            }
            continue;
        }
        if brace_depth == 0 && statement.is_empty() && is_c_declaration_start(trimmed) {
            statement_line = index + 1;
            statement_cfg.clone_from(&cfg_stack);
        }
        if !statement.is_empty() || (brace_depth == 0 && is_c_declaration_start(trimmed)) {
            if !statement.is_empty() {
                statement.push(' ');
            }
            statement.push_str(trimmed);
            if let Some(terminator) = declaration_terminator(&statement) {
                if let Some(symbol) = c_function_name(&statement) {
                    let kind = if header {
                        SourceSymbolKind::HeaderPrototype
                    } else if terminator == '{' {
                        SourceSymbolKind::NativeDefinition
                    } else {
                        SourceSymbolKind::NativePrototype
                    };
                    entries.push(RawSourceSymbol {
                        raw_symbol: symbol.into(),
                        kind,
                        strength: if statement.contains("REML_WEAK")
                            || statement.contains("__attribute__((weak))")
                            || statement.contains("__attribute__((weak,")
                        {
                            ProviderStrength::Weak
                        } else if kind == SourceSymbolKind::NativeDefinition {
                            ProviderStrength::Strong
                        } else {
                            ProviderStrength::Unknown
                        },
                        source_path: String::new(),
                        line: statement_line,
                        cfg_conditions: statement_cfg.clone(),
                    });
                }
                statement.clear();
            }
        }
        brace_depth += trimmed
            .chars()
            .filter(|character| *character == '{')
            .count() as isize;
        brace_depth -= trimmed
            .chars()
            .filter(|character| *character == '}')
            .count() as isize;
        brace_depth = brace_depth.max(0);
    }
    entries
}

fn update_preprocessor_stack(line: &str, stack: &mut Vec<String>) -> bool {
    if line.starts_with("#if ") || line.starts_with("#ifdef ") || line.starts_with("#ifndef ") {
        stack.push(line.into());
        true
    } else if line.starts_with("#elif ") || line == "#else" {
        if let Some(current) = stack.last_mut() {
            *current = line.into();
        }
        true
    } else if line == "#endif" || line.starts_with("#endif ") {
        stack.pop();
        true
    } else {
        line.starts_with('#')
    }
}

fn function_like_macro_name(line: &str) -> Option<&str> {
    let rest = line.strip_prefix("#define ")?;
    let open = rest.find('(')?;
    let name = rest.get(..open)?.trim();
    (!name.is_empty() && !name.contains(char::is_whitespace)).then_some(name)
}

fn is_c_declaration_start(line: &str) -> bool {
    !line.is_empty()
        && !line.starts_with("//")
        && !line.starts_with("/*")
        && !line.starts_with('*')
        && !line.starts_with('#')
        && !line.starts_with("typedef ")
        && !line.starts_with("static ")
        && line.contains('(')
}

fn declaration_terminator(statement: &str) -> Option<char> {
    let semicolon = statement.find(';');
    let brace = statement.find('{');
    match (semicolon, brace) {
        (Some(left), Some(right)) => Some(if left < right { ';' } else { '{' }),
        (Some(_), None) => Some(';'),
        (None, Some(_)) => Some('{'),
        (None, None) => None,
    }
}

fn c_function_name(statement: &str) -> Option<&str> {
    if statement.contains("typedef ") || statement.contains("(*") {
        return None;
    }
    let open = statement.find('(')?;
    let prefix = statement.get(..open)?.trim_end();
    let start = prefix
        .rfind(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .map_or(0, |index| index + 1);
    let name = prefix.get(start..)?;
    (!name.is_empty()
        && name
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_alphabetic() || character == '_'))
    .then_some(name)
}

fn custom_abi_c_prototype(id: &str) -> Option<&'static str> {
    match id {
        "std.collections.iter.collect_list.abi-v1" => {
            Some("void* reml_std_collections_iter_collect_list(void* iter_ptr);")
        }
        _ => None,
    }
}

fn render_explicit_abi_prototype(
    symbol: &str,
    parameters: &[reml_contracts::stdlib::v3::AbiParameter],
    result: &reml_contracts::stdlib::v3::AbiType,
) -> Result<String, Box<dyn Error>> {
    let parameters = if parameters.is_empty() {
        "void".into()
    } else {
        parameters
            .iter()
            .map(|parameter| {
                Ok(format!(
                    "{} {}",
                    render_explicit_c_type(&parameter.ty)?,
                    parameter.name
                ))
            })
            .collect::<Result<Vec<_>, Box<dyn Error>>>()?
            .join(", ")
    };
    Ok(format!(
        "{} {}({parameters});",
        render_explicit_c_type(result)?,
        symbol
    ))
}

fn render_explicit_c_type(
    ty: &reml_contracts::stdlib::v3::AbiType,
) -> Result<&str, Box<dyn Error>> {
    use reml_contracts::stdlib::v3::{AbiScalar, AbiType};
    let rendered = match ty {
        AbiType::Scalar { scalar } => match scalar {
            AbiScalar::Void => "void",
            AbiScalar::Bool => "bool",
            AbiScalar::I8 => "int8_t",
            AbiScalar::U8 => "uint8_t",
            AbiScalar::I16 => "int16_t",
            AbiScalar::U16 => "uint16_t",
            AbiScalar::I32 => "int32_t",
            AbiScalar::U32 => "uint32_t",
            AbiScalar::I64 => "int64_t",
            AbiScalar::U64 => "uint64_t",
            AbiScalar::F32 => "float",
            AbiScalar::F64 => "double",
            AbiScalar::Usize => "size_t",
            AbiScalar::Isize => "ptrdiff_t",
        },
        AbiType::Pointer { mutable: true, .. } | AbiType::OpaqueHandle { .. } => "void*",
        AbiType::Pointer { mutable: false, .. } => "const void*",
        AbiType::Struct { layout_id } if layout_id == "reml_string_t" => "reml_string_t",
        AbiType::Struct { layout_id } if layout_id == "c_string" => "const char*",
        AbiType::Struct { layout_id } => {
            return Err(format!("explicit ABI C layout未登録: {layout_id}").into());
        }
    };
    Ok(rendered)
}

fn rust_option(value: Option<&str>) -> String {
    value
        .map(|value| format!("Some({value:?})"))
        .unwrap_or_else(|| "None".into())
}

fn c_macro_name(path: &str) -> String {
    path.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() {
                character.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn runtime_source_roots() -> impl Iterator<Item = String> {
    RUNTIME_RUST_ROOTS
        .lines()
        .chain([RUNTIME_NATIVE_SOURCE_ROOT, RUNTIME_NATIVE_HEADER_ROOT])
        .map(String::from)
}

// 実装の確認と公開シンボルの抽出で、同じ Rust ソースを使う。
fn runtime_rust_files(repository_root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files = Vec::new();
    let excluded = [repository_root.join(V3_RUNTIME_ROOT)];
    for root in RUNTIME_RUST_ROOTS.lines() {
        files.extend(source_files_excluding(
            &repository_root.join(root),
            &["rs"],
            &excluded,
        )?);
    }
    Ok(files)
}

fn source_files(root: &Path, extensions: &[&str]) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files = Vec::new();
    collect_source_files(root, extensions, &mut files)?;
    files.sort();
    Ok(files)
}

fn source_files_excluding(
    root: &Path,
    extensions: &[&str],
    excluded_roots: &[PathBuf],
) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files = source_files(root, extensions)?;
    files.retain(|file| {
        !excluded_roots
            .iter()
            .any(|excluded| file.starts_with(excluded))
    });
    Ok(files)
}

fn collect_source_files(
    root: &Path,
    extensions: &[&str],
    files: &mut Vec<PathBuf>,
) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().and_then(|name| name.to_str()) == Some("generated") {
                continue;
            }
            collect_source_files(&path, extensions, files)?;
        } else if path.file_name().and_then(|name| name.to_str()) == Some("reml_stdlib_generated.h")
        {
            continue;
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extensions.contains(&extension))
        {
            files.push(path);
        }
    }
    Ok(())
}

fn observe_rust_exports(
    repository_root: &Path,
    files: &[PathBuf],
    candidates: &[String],
) -> Result<LayerObservation, Box<dyn Error>> {
    if candidates.is_empty() {
        return Ok(not_audited());
    }
    let mut evidence = Vec::new();
    for file in files {
        let text = fs::read_to_string(file)?;
        let exports = rust_export_names(&text);
        if candidates
            .iter()
            .any(|candidate| exports.contains(candidate))
        {
            evidence.push(relative_path(repository_root, file));
        }
    }
    Ok(observation_from_evidence(evidence))
}

fn rust_export_names(text: &str) -> BTreeSet<String> {
    let mut exports = BTreeSet::new();
    let mut no_mangle = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("#[export_name = \"") {
            if let Some((symbol, _)) = rest.split_once('"') {
                exports.insert(symbol.to_string());
            }
        }
        if matches!(trimmed, "#[no_mangle]" | "#[unsafe(no_mangle)]") {
            no_mangle = true;
            continue;
        }
        if no_mangle {
            if let Some(function) = extern_function_name(trimmed) {
                exports.insert(function.to_string());
                no_mangle = false;
            } else if trimmed.starts_with("#[") {
                continue;
            } else if !trimmed.is_empty() && !trimmed.starts_with("///") {
                no_mangle = false;
            }
        }
    }
    exports
}

fn extern_function_name(line: &str) -> Option<&str> {
    let function = line
        .split(" fn ")
        .nth(1)
        .or_else(|| line.strip_prefix("pub fn "))?;
    function.split('(').next().map(str::trim)
}

fn observe_text_symbols(
    repository_root: &Path,
    files: &[PathBuf],
    candidates: &[String],
) -> Result<LayerObservation, Box<dyn Error>> {
    if candidates.is_empty() {
        return Ok(not_audited());
    }
    let mut evidence = Vec::new();
    for file in files {
        let text = fs::read_to_string(file)?;
        if candidates
            .iter()
            .any(|candidate| text.contains(&format!("{candidate}(")))
        {
            evidence.push(relative_path(repository_root, file));
        }
    }
    Ok(observation_from_evidence(evidence))
}

fn observation_from_evidence(evidence: Vec<String>) -> LayerObservation {
    LayerObservation {
        status: if evidence.is_empty() {
            ObservationStatus::MissingExpected
        } else {
            ObservationStatus::Observed
        },
        evidence,
    }
}

fn not_audited() -> LayerObservation {
    LayerObservation {
        status: ObservationStatus::NotAudited,
        evidence: Vec::new(),
    }
}

fn relative_path(repository_root: &Path, path: &Path) -> String {
    path.strip_prefix(repository_root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rust_export_scannerはexport_nameとno_mangleを区別する() {
        let source = r#"
            #[export_name = "reml_std_example"]
            pub extern "C" fn wrapper() {}
            #[no_mangle]
            pub extern "C" fn Direct_u002Ecall() {}
            #[cfg(feature = "example")]
            #[unsafe(no_mangle)]
            pub extern "C" fn reml_std_cfg_export() {}
            pub extern "C" fn not_exported() {}
        "#;
        let exports = rust_export_names(source);
        assert!(exports.contains("reml_std_example"));
        assert!(exports.contains("Direct_u002Ecall"));
        assert!(exports.contains("reml_std_cfg_export"));
        assert!(!exports.contains("wrapper"));
        assert!(!exports.contains("not_exported"));
    }

    #[test]
    fn source_symbol_scannerはrust_cfgとc_role_strengthを保持する() {
        let rust = r#"
            #[cfg(feature = "io")]
            #[unsafe(export_name = "reml_std_io_read")]
            pub extern "C" fn read_impl() {}
        "#;
        let rust_entries = parse_rust_source_exports(rust);
        assert_eq!(rust_entries.len(), 1);
        assert_eq!(rust_entries[0].raw_symbol, "reml_std_io_read");
        assert_eq!(rust_entries[0].cfg_conditions, ["#[cfg(feature = \"io\")]"]);

        let c = r#"
            #ifdef REML_FEATURE_IO
            REML_WEAK void* reml_std_io_read(void* handle);
            REML_WEAK void* reml_std_io_read(void* handle) { return handle; }
            #endif
            #define REML_CALL(value) value
        "#;
        let c_entries = parse_c_source_symbols(c, false);
        assert_eq!(c_entries.len(), 3);
        assert_eq!(c_entries[0].kind, SourceSymbolKind::NativePrototype);
        assert_eq!(c_entries[0].strength, ProviderStrength::Weak);
        assert_eq!(c_entries[1].kind, SourceSymbolKind::NativeDefinition);
        assert_eq!(c_entries[2].kind, SourceSymbolKind::FunctionLikeMacro);
    }

    #[test]
    fn time_effectの組み込み関数は提供先の移動で標準api候補にならない() {
        let path = "runtime/src/stdlib/time/portable.rs";
        let symbol = "reml_runtime_time_effect_now";
        assert!(is_runtime_primitive(symbol));
        assert!(!is_stdlib_symbol_candidate(symbol, path));
        assert!(is_stdlib_symbol_candidate("reml_std_time_now", path));
        assert!(is_stdlib_symbol_candidate("auxiliary", path));
    }

    #[test]
    fn parse_ffi補助exportは分割後も元担当の分類を保持する() {
        let providers = BTreeMap::new();
        for (owner, symbol) in [
            ("lexer_output.rs", "reml_parse_lexer_output_observe"),
            ("lexer_output.rs", "reml_parse_lexer_output_release"),
            ("native_strings.rs", "reml_parse_string_release"),
            ("character_parsers.rs", "reml_option_is_none_value"),
        ] {
            let original = RawSourceSymbol {
                raw_symbol: symbol.into(),
                kind: SourceSymbolKind::RustExport,
                strength: ProviderStrength::Strong,
                source_path: "runtime/src/parse/ffi.rs".into(),
                line: 1,
                cfg_conditions: Vec::new(),
            };
            let mut moved = original.clone();
            moved.source_path = format!("runtime/src/parse/ffi/{owner}");
            let before = classify_source_symbol(original, &providers);
            let after = classify_source_symbol(moved, &providers);
            assert_eq!(before.classification, after.classification, "{symbol}");
            assert_eq!(before.classification_reason, after.classification_reason);
            assert_eq!(before.canonical_paths, after.canonical_paths);
        }
        for path in [
            "runtime/src/parse/ffi_other/helper.rs",
            "runtime/src/parse/ffi.rs.backup",
            "runtime/src/other/helper.rs",
        ] {
            assert!(!is_stdlib_symbol_candidate("reml_parse_auxiliary", path));
        }
    }

    #[test]
    fn generated_outputsは同じ入力からbyte一致する() {
        let root = repository_root().expect("repository root");
        let first = generated_outputs(&root, Path::new(DEFAULT_INVENTORY)).expect("first render");
        let second = generated_outputs(&root, Path::new(DEFAULT_INVENTORY)).expect("second render");
        assert_eq!(first, second);
        assert!(!first.is_empty());
        assert_eq!(
            first
                .iter()
                .map(|output| output.path.as_path())
                .collect::<BTreeSet<_>>()
                .len(),
            first.len(),
            "生成先pathは一意であること"
        );
        assert!(first.iter().all(|output| output.content.ends_with('\n')));
    }

    #[test]
    fn v3_hook_registryは必要なadapterとfallbackを全件登録する() {
        let contract = authored_contract();
        let shards = build_v3_family_shards(&contract).expect("family shards");
        let registry = build_hook_registry(&shards).expect("hook registry");
        assert!(!registry.entries.is_empty());
        assert!(registry
            .entries
            .iter()
            .all(|entry| { entry.status == HookStatus::Registered && !entry.owner.is_empty() }));
    }

    #[test]
    fn v3_native識別子はhyphenをunderscoreへ正規化する() {
        let contract = StdlibContractV3::default();
        let header =
            render_v3_native_header_shadow("interop-platform", &contract).expect("native header");
        assert!(header.contains("REML_STDLIB_V3_INTEROP_PLATFORM_H"));
        assert!(!header.contains("INTEROP-PLATFORM"));
        assert!(
            render_v3_native_sources_shadow("interop-platform", &contract)
                .contains("REML_STDLIB_V3_INTEROP_PLATFORM_NATIVE_SOURCES")
        );
        assert!(
            render_v3_native_make_sources_shadow("interop-platform", &contract)
                .contains("REML_STDLIB_V3_INTEROP_PLATFORM_NATIVE_SOURCES")
        );
    }

    #[test]
    fn stale_contentをfail_closedにする() {
        let path = Path::new("generated.fixture");
        assert!(ensure_content_matches(path, "stale\n", "current\n").is_err());
        assert!(ensure_content_matches(path, "current\n", "current\n").is_ok());
    }

    #[test]
    fn nm_symbol_parserはraw名とtarget装飾除去名を分離する() {
        let symbols = parse_nm_symbols(
            "0000000000001000 T _reml_std_example\n                 U _malloc\n",
            true,
        );
        assert_eq!(symbols.len(), 2);
        assert_eq!(symbols[0].raw_name, "_reml_std_example");
        assert_eq!(symbols[0].normalized_name, "reml_std_example");
        assert!(symbols[0].defined);
        assert!(!symbols[1].defined);
    }

    #[test]
    fn authored_v3のcustom_abiは全てc_prototype_hookを持つ() {
        let contract = authored_contract();
        let custom_ids = contract
            .artifact_abis
            .iter()
            .filter_map(|abi| match &abi.shape {
                AbiShape::SignatureDerived {
                    adapter: Some(id), ..
                } => Some(id.0.as_str()),
                _ => None,
            });

        for id in custom_ids {
            assert!(
                custom_abi_c_prototype(id).is_some(),
                "custom ABI C prototype hookがありません: {id}"
            );
        }
    }
}
