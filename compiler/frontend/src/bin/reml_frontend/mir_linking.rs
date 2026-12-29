//! Merges trait code environments, checks for duplicates, links MIR, adjusts dictionary IDs, and reseals the result.
use reml_contracts::trait_environment::{
    trait_artifact_sha256, PackageCodeKind, PackageCodeReference, PackageIdentity,
    TraitCodeArtifact, TraitEnvironmentArtifact,
};
use reml_frontend::{
    semantics::mir::{MirModule, MirModuleBinding},
    span::Span,
    typeck::LockedPackageArtifact,
};
use serde::Deserialize;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

pub(super) fn load_verified_trait_code_artifacts(
    environment_paths: &[PathBuf],
    code_paths: &[PathBuf],
    package_link_order: Option<&[LockedPackageArtifact]>,
) -> Result<Vec<TraitCodeArtifact>, Box<dyn std::error::Error>> {
    if code_paths.is_empty() {
        return Ok(Vec::new());
    }
    let environments = read_trait_environments(environment_paths)?;
    let mut seen = std::collections::BTreeSet::new();
    let artifacts = code_paths
        .iter()
        .map(|path| {
            let (code, package_id) = read_unique_trait_code(path, &mut seen)?;
            let environment = find_code_environment(&environments, &code.package, &package_id)?;
            let actual = verify_code_environment(&code, environment, &package_id)?;
            Ok((package_id, (actual, code)))
        })
        .collect::<Result<Vec<_>, io::Error>>()?;
    let Some(order) = package_link_order else {
        return Ok(artifacts.into_iter().map(|(_, (_, code))| code).collect());
    };
    let mut artifacts = artifacts.into_iter().collect::<BTreeMap<_, _>>();
    let mut ordered = Vec::with_capacity(artifacts.len());
    for locked in order {
        let Some((actual, code)) = artifacts.remove(&locked.package_id) else {
            continue;
        };
        if actual != locked.environment_sha256 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "language.package.code_lock_mismatch: 実行コードの依存環境がロックと一致しません: {}",
                locked.package_id,
            )).into());
        }
        ordered.push(code);
    }
    if let Some(id) = artifacts.keys().next() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("language.package.code_outside_lock: 実行コードのパッケージ `{id}` は依存ロックのルートから到達できません。"),
        ).into());
    }
    Ok(ordered)
}

pub(super) fn verify_package_code_requirements(
    root_references: &BTreeMap<String, PackageCodeReference>,
    codes: &[TraitCodeArtifact],
) -> io::Result<()> {
    let packages = codes
        .iter()
        .map(|code| (code.package.canonical_id(), code))
        .collect::<BTreeMap<_, _>>();
    let references = root_references
        .iter()
        .chain(codes.iter().flat_map(|code| &code.required_package_code));
    for (symbol, reference) in references {
        let package_id = &reference.package_id;
        let label = match reference.kind {
            PackageCodeKind::Function => "関数",
            PackageCodeKind::ModuleValue => "値",
        };
        let present = packages.get(package_id).is_some_and(|code| {
            let has_function = |name: &str| {
                code.module["functions"]
                    .as_array()
                    .is_some_and(|functions| {
                        functions
                            .iter()
                            .any(|function| function["name"].as_str() == Some(name))
                    })
            };
            match reference.kind {
                PackageCodeKind::Function => has_function(symbol),
                PackageCodeKind::ModuleValue => code.module["module_bindings"]
                    .as_array()
                    .is_some_and(|bindings| {
                        bindings.iter().any(|binding| {
                            binding["name"].as_str() == Some(symbol)
                                && binding["function"].as_str().is_some_and(has_function)
                        })
                    }),
            }
        });
        if !present {
            return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
                "language.package.code_missing: パッケージ `{package_id}` の{label} `{symbol}` の実行コードを解決できません。",
            )));
        }
    }
    Ok(())
}

pub(super) fn merge_trait_code_artifacts(
    root: &mut Value,
    artifacts: &[TraitCodeArtifact],
) -> Result<(), Box<dyn std::error::Error>> {
    let root_bindings = root["module_bindings"].as_array().map_or(0, Vec::len);
    for artifact in artifacts {
        let mut dependency = artifact.module.clone();
        let dict_offset = root
            .get("dict_refs")
            .and_then(Value::as_array)
            .map(Vec::len)
            .unwrap_or_default();
        offset_dict_ref_ids(&mut dependency, dict_offset)?;
        merge_type_declarations(root, &dependency, "sum_types")?;
        merge_type_declarations(root, &dependency, "c_structs")?;
        if let Some(types) = dependency.get("sync_owner_types") {
            let mut merged = std::collections::BTreeSet::new();
            if let Some(current) = root.get("sync_owner_types") {
                merged.extend(Vec::<String>::deserialize(current)?);
            }
            merged.extend(Vec::<String>::deserialize(types)?);
            root["sync_owner_types"] = serde_json::to_value(merged)?;
        }
        append_dependency_arrays(root, &mut dependency)?;
        merge_dependency_objects(root, &mut dependency)?;
        append_dependency_metadata(root, &mut dependency)?;
    }
    if let Some(bindings) = root
        .get_mut("module_bindings")
        .and_then(Value::as_array_mut)
    {
        if bindings.len() > root_bindings {
            bindings.rotate_left(root_bindings);
            rebuild_linked_module_init(root)?;
        }
    }
    Ok(())
}

fn merge_type_declarations(root: &mut Value, dependency: &Value, key: &str) -> io::Result<()> {
    let Some(incoming) = dependency.get(key) else {
        return Ok(());
    };
    let array_required = || io::Error::new(io::ErrorKind::InvalidData, format!("MIR {key} must be an array"));
    let incoming = incoming.as_array().ok_or_else(array_required)?;
    if incoming.is_empty() {
        return Ok(());
    }
    let types = root
        .as_object_mut()
        .and_then(|root| {
            root.entry(key)
                .or_insert_with(|| Value::Array(Vec::new()))
                .as_array_mut()
        })
        .ok_or_else(array_required)?;
    for layout in incoming {
        let name = layout["name"].as_str().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, format!("MIR {key} type name is missing"))
        })?;
        if let Some(existing) = types
            .iter()
            .find(|entry| entry["name"].as_str() == Some(name))
        {
            if existing != layout {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("conflicting MIR {key} layout: {name}"),
                ));
            }
        } else {
            types.push(layout.clone());
        }
    }
    Ok(())
}

pub(super) fn rebuild_linked_module_init(root: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    let bindings =
        Vec::<reml_mir::MirModuleBinding>::deserialize(&root["module_bindings"])?;
    let mut module = MirModule::default();
    module.module_bindings = bindings
        .into_iter()
        .map(|binding| MirModuleBinding {
            name: binding.name,
            span: Span::new(binding.span.start, binding.span.end),
            ty: binding.ty,
            function: binding.function,
        })
        .collect();
    module.rebuild_module_init();
    let functions = root["functions"].as_array_mut().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidData, "MIR functions must be an array")
    })?;
    functions.retain(|function| {
        function["name"] != "__reml_module_init" || !function["definition"].is_null()
    });
    functions.extend(
        module
            .functions
            .iter()
            .map(serde_json::to_value)
            .collect::<Result<Vec<_>, _>>()?,
    );
    Ok(())
}

/// Reseals the final MIR for the allocation contract after the CLI fills in capabilities and links trait code.
pub(super) fn refresh_mir_allocation_body_digests(
    root: &mut Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let functions = root
        .get_mut("functions")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "MIR functions must be an array")
        })?;
    for function in functions {
        let digest = reml_mir::mir_function_allocation_body_sha256(function)?;
        let object = function.as_object_mut().ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidData, "MIR function must be an object")
        })?;
        object.insert("allocation_body_sha256".to_string(), Value::String(digest));
    }
    Ok(())
}

fn offset_dict_ref_ids(value: &mut Value, offset: usize) -> Result<(), Box<dyn std::error::Error>> {
    match value {
        Value::Array(items) => {
            for item in items {
                offset_dict_ref_ids(item, offset)?;
            }
        }
        Value::Object(object) => {
            offset_object_dict_ids(object, offset)?;
            for nested in object.values_mut() {
                offset_dict_ref_ids(nested, offset)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn append_mir_array(
    root: &mut Value,
    dependency: &mut Value,
    field: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(values) = dependency.get_mut(field).and_then(Value::as_array_mut) else {
        return Ok(());
    };
    if values.is_empty() {
        return Ok(());
    }
    let root = root
        .as_object_mut()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "root MIR must be an object"))?;
    let root_values = root
        .entry(field.to_owned())
        .or_insert_with(|| Value::Array(Vec::new()))
        .as_array_mut()
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("root MIR field is not an array: {field}"),
            )
        })?;
    root_values.append(values);
    Ok(())
}

fn append_unique_mir_array(
    root: &mut Value,
    dependency: &mut Value,
    field: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(values) = dependency.get_mut(field).and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let root_values = root
        .get_mut(field)
        .and_then(Value::as_array_mut)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("root MIR field is not an array: {field}"),
            )
        })?;
    for value in values.drain(..) {
        if !root_values.contains(&value) {
            root_values.push(value);
        }
    }
    Ok(())
}

fn merge_mir_object(
    root: &mut Value,
    dependency: &mut Value,
    field: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(values) = dependency.get_mut(field).and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let root_values = root
        .get_mut(field)
        .and_then(Value::as_object_mut)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("root MIR field is not an object: {field}"),
            )
        })?;
    for (key, value) in std::mem::take(values) {
        insert_mir_identity(root_values, field, key, value)?;
    }
    Ok(())
}

fn read_trait_environments(paths: &[PathBuf]) -> io::Result<Vec<TraitEnvironmentArtifact>> {
    paths
        .iter()
        .map(|path| {
            TraitEnvironmentArtifact::from_json(&fs::read(path)?)
                .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))
        })
        .collect::<Result<Vec<_>, io::Error>>()
}

fn read_unique_trait_code(
    path: &Path,
    seen: &mut BTreeSet<String>,
) -> io::Result<(TraitCodeArtifact, String)> {
    let code = TraitCodeArtifact::from_json(&fs::read(path)?)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    let package_id = code.package.canonical_id();
    if !seen.insert(package_id.clone()) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("duplicate trait code package: {package_id}"),
        ));
    }
    Ok((code, package_id))
}

fn find_code_environment<'a>(
    environments: &'a [TraitEnvironmentArtifact],
    package: &PackageIdentity,
    package_id: &str,
) -> io::Result<&'a TraitEnvironmentArtifact> {
    environments
        .iter()
        .find(|environment| environment.package == *package)
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("trait code environment missing: {package_id}"),
            )
        })
}

fn verify_code_environment(
    code: &TraitCodeArtifact,
    environment: &TraitEnvironmentArtifact,
    package_id: &str,
) -> io::Result<String> {
    let actual = trait_artifact_sha256(environment)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
    if actual != code.trait_environment_sha256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("trait code environment hash mismatch: {package_id}"),
        ));
    }
    code.verify_returned_callable_code(environment)
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("language.package.returned_callable_code_mismatch: {package_id}: {error}"),
            )
        })?;
    code.verify_scoped_io_code(environment).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("language.package.scoped_io_code_mismatch: {package_id}: {error}"),
        )
    })?;
    code.verify_sync_ownership_code(environment)
        .map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("language.package.sync_ownership_code_mismatch: {package_id}: {error}"),
            )
        })?;
    if let Some(reference) = code.required_package_code.values().find(|reference| {
        !environment
            .dependency_package_identities
            .contains(&reference.package_id)
    }) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, format!(
            "language.package.code_dependency_undeclared: パッケージ `{package_id}` の依存環境に `{}` がありません。",
            reference.package_id,
        )));
    }
    Ok(actual)
}

fn append_dependency_arrays(
    root: &mut Value,
    dependency: &mut Value,
) -> Result<(), Box<dyn std::error::Error>> {
    for field in [
        "functions",
        "active_patterns",
        "module_bindings",
        "externs",
        "plugin_bootstrap",
        "dsl_exports",
        "effect_declarations",
    ] {
        append_mir_array(root, dependency, field)?;
    }
    append_mir_array(root, dependency, "dict_refs")?;
    Ok(())
}

fn merge_dependency_objects(
    root: &mut Value,
    dependency: &mut Value,
) -> Result<(), Box<dyn std::error::Error>> {
    for field in ["impls", "qualified_calls"] {
        merge_mir_object(root, dependency, field)?;
    }
    Ok(())
}

fn append_dependency_metadata(
    root: &mut Value,
    dependency: &mut Value,
) -> Result<(), Box<dyn std::error::Error>> {
    for field in ["metadata", "runtime_symbols"] {
        append_unique_mir_array(root, dependency, field)?;
    }
    Ok(())
}

fn offset_object_dict_ids(
    object: &mut Map<String, Value>,
    offset: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(ids) = object.get_mut("dict_ref_ids").and_then(Value::as_array_mut) {
        for id in ids {
            offset_unsigned_id(id, offset, "dict_ref_id must be unsigned")?;
        }
    }
    if object.contains_key("impl_id") && object.contains_key("requirements") {
        if let Some(id) = object.get_mut("id") {
            offset_unsigned_id(id, offset, "dict ref id must be unsigned")?;
        }
    }
    Ok(())
}

fn offset_unsigned_id(
    id: &mut Value,
    offset: usize,
    message: &'static str,
) -> Result<(), Box<dyn std::error::Error>> {
    let old = id
        .as_u64()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, message))?;
    *id = Value::from(old.saturating_add(offset as u64));
    Ok(())
}

fn insert_mir_identity(
    root_values: &mut Map<String, Value>,
    field: &str,
    key: String,
    value: Value,
) -> Result<(), Box<dyn std::error::Error>> {
    if field == "impls" && root_values.contains_key(&key) {
        return Ok(());
    }
    if root_values.insert(key.clone(), value).is_some() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("duplicate linked MIR identity: {field}.{key}"),
        )
        .into());
    }
    Ok(())
}

#[cfg(test)]
#[path = "mir_linking_tests.rs"]
mod tests;
