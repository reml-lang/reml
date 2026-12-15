use std::collections::{BTreeMap, BTreeSet};

use crate::stdlib::{Availability, FrontendBinding, StdlibCategory};

use super::{
    AbiOwnerKey, ArtifactProviderStrength, ExecutionRouteV3, FingerprintPolicy, FrontendSemantics,
    ProviderRole, RegistrationDependency, StdlibContractV3, SurfaceDeclaration, SurfaceKey,
    TypeDeclarationKind,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct V3ValidationError {
    pub code: &'static str,
    pub owner_key: Option<String>,
    pub detail: String,
}

impl std::fmt::Display for V3ValidationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{}: {}", self.code, self.detail)
    }
}

impl std::error::Error for V3ValidationError {}

pub fn validate_contract_v3(contract: &StdlibContractV3) -> Result<(), Vec<V3ValidationError>> {
    let mut errors = Vec::new();
    let surfaces = validate_surfaces(contract, &mut errors);
    let frontend = validate_frontend(contract, &surfaces, &mut errors);
    let execution = validate_execution(contract, &surfaces, &mut errors);
    validate_abis(contract, &surfaces, &execution, &mut errors);
    validate_registration_graph(&frontend, &surfaces, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Validation for FG1 catalog promotion.
///
/// Full validation of the frontend, execution, and ABI begins at FG2.
pub fn validate_catalog_v3(contract: &StdlibContractV3) -> Result<(), Vec<V3ValidationError>> {
    let mut errors = Vec::new();
    validate_surfaces(contract, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Partial validation through the frontend layer for FG2.
pub fn validate_frontend_contract_v3(
    contract: &StdlibContractV3,
) -> Result<(), Vec<V3ValidationError>> {
    let mut errors = Vec::new();
    let surfaces = validate_surfaces(contract, &mut errors);
    let frontend = validate_frontend(contract, &surfaces, &mut errors);
    validate_registration_graph(&frontend, &surfaces, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Partial validation through the execution layer for FG3.
///
/// FG4 checks actual artifact ABIs referenced by `DirectNative` and `RuntimeOperation`.
/// This lets execution routes and ABI providers migrate through separate gates.
pub fn validate_execution_contract_v3(
    contract: &StdlibContractV3,
) -> Result<(), Vec<V3ValidationError>> {
    let mut errors = Vec::new();
    let surfaces = validate_surfaces(contract, &mut errors);
    let frontend = validate_frontend(contract, &surfaces, &mut errors);
    validate_execution(contract, &surfaces, &mut errors);
    validate_registration_graph(&frontend, &surfaces, &mut errors);
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

pub fn registration_order(
    semantics: &[FrontendSemantics],
) -> Result<Vec<SurfaceKey>, V3ValidationError> {
    let by_key = semantics
        .iter()
        .map(|entry| (entry.surface_key.clone(), entry))
        .collect::<BTreeMap<_, _>>();
    let outputs = semantics
        .iter()
        .flat_map(|entry| {
            entry
                .produces
                .iter()
                .map(move |output| (output.clone(), entry.surface_key.clone()))
        })
        .collect::<BTreeMap<_, _>>();
    let mut dependencies = BTreeMap::<SurfaceKey, BTreeSet<SurfaceKey>>::new();
    let mut dependents = BTreeMap::<SurfaceKey, BTreeSet<SurfaceKey>>::new();
    for entry in semantics {
        let current = dependencies.entry(entry.surface_key.clone()).or_default();
        for dependency in &entry.depends_on {
            let dependency_key = match dependency {
                RegistrationDependency::Surface { key } if by_key.contains_key(key) => {
                    Some(key.clone())
                }
                RegistrationDependency::HookOutput { key } => outputs.get(key).cloned(),
                _ => None,
            };
            if let Some(dependency_key) = dependency_key {
                current.insert(dependency_key.clone());
                dependents
                    .entry(dependency_key)
                    .or_default()
                    .insert(entry.surface_key.clone());
            }
        }
    }
    let mut ready = semantics
        .iter()
        .filter(|entry| {
            dependencies
                .get(&entry.surface_key)
                .is_none_or(BTreeSet::is_empty)
        })
        .map(|entry| (entry.registration_phase, entry.surface_key.clone()))
        .collect::<BTreeSet<_>>();
    let mut ordered = Vec::with_capacity(semantics.len());
    while let Some((_, key)) = ready.pop_first() {
        ordered.push(key.clone());
        if let Some(children) = dependents.get(&key) {
            for child in children {
                let child_dependencies = dependencies
                    .get_mut(child)
                    .expect("dependent node has dependency set");
                child_dependencies.remove(&key);
                if child_dependencies.is_empty() {
                    ready.insert((by_key[child].registration_phase, child.clone()));
                }
            }
        }
    }
    if ordered.len() != semantics.len() {
        Err(error(
            "frontend_dependency_cycle",
            None,
            "frontend registration dependencyにcycleがあります",
        ))
    } else {
        Ok(ordered)
    }
}

fn validate_surfaces<'a>(
    contract: &'a StdlibContractV3,
    errors: &mut Vec<V3ValidationError>,
) -> BTreeMap<&'a SurfaceKey, &'a super::SurfaceCatalogEntry> {
    let mut keys = BTreeMap::new();
    let mut paths = BTreeSet::new();
    for surface in &contract.surfaces {
        if keys.insert(&surface.key, surface).is_some() {
            errors.push(error(
                "duplicate_surface_key",
                Some(&surface.key),
                "surface keyが重複しています",
            ));
        }
        if !paths.insert((surface.category, surface.canonical_path.as_str())) {
            errors.push(error(
                "duplicate_canonical_path",
                Some(&surface.key),
                "category内のcanonical pathが重複しています",
            ));
        }
        if surface.key != SurfaceKey::from_category_path(surface.category, &surface.canonical_path)
        {
            errors.push(error(
                "surface_key_mismatch",
                Some(&surface.key),
                "surface keyがcategory/canonical pathから導出した値と一致しません",
            ));
        }
        if surface.canonical_path.trim().is_empty()
            || surface.namespace.trim().is_empty()
            || surface.catalog_family.trim().is_empty()
            || surface.specification_owner.trim().is_empty()
        {
            errors.push(error(
                "surface_metadata_incomplete",
                Some(&surface.key),
                "surface owner/family/namespace/pathが空です",
            ));
        }
        let category_matches = matches!(
            (surface.category, &surface.declaration),
            (StdlibCategory::Value, SurfaceDeclaration::ValueIdentity)
                | (StdlibCategory::Type, SurfaceDeclaration::Type(_))
                | (
                    StdlibCategory::Constructor,
                    SurfaceDeclaration::Constructor(_)
                )
        );
        if !category_matches {
            errors.push(error(
                "declaration_category_mismatch",
                Some(&surface.key),
                "surface categoryとdeclaration kindが一致しません",
            ));
        }
        validate_aliases(surface, errors);
    }
    for surface in &contract.surfaces {
        match &surface.declaration {
            SurfaceDeclaration::Constructor(constructor) => {
                if keys
                    .get(&constructor.owner_type)
                    .is_none_or(|owner| owner.category != StdlibCategory::Type)
                {
                    errors.push(error(
                        "invalid_constructor_owner",
                        Some(&surface.key),
                        "constructor owner typeがcatalogにありません",
                    ));
                }
                if (constructor.tag_policy == super::ConstructorTagPolicy::Explicit)
                    != constructor.explicit_tag.is_some()
                {
                    errors.push(error(
                        "invalid_constructor_tag",
                        Some(&surface.key),
                        "explicit tag policyとtag値が一致しません",
                    ));
                }
            }
            SurfaceDeclaration::Type(declaration) => {
                if let TypeDeclarationKind::Sum { constructors } = &declaration.declaration {
                    for constructor in constructors {
                        if keys.get(constructor).is_none_or(|entry| {
                            !matches!(entry.declaration, SurfaceDeclaration::Constructor(_))
                        }) {
                            errors.push(error(
                                "invalid_sum_constructor",
                                Some(&surface.key),
                                format!("sum constructorがcatalogにありません: {}", constructor.0),
                            ));
                        }
                    }
                }
                if let TypeDeclarationKind::Trait {
                    associated_types,
                    methods,
                } = &declaration.declaration
                {
                    let mut external_type_parameters = declaration
                        .type_parameters
                        .iter()
                        .map(|parameter| parameter.name.clone())
                        .collect::<Vec<_>>();
                    external_type_parameters.push("Self".into());
                    external_type_parameters.extend(
                        associated_types
                            .iter()
                            .map(|associated_type| associated_type.name.clone()),
                    );
                    let mut names = BTreeSet::new();
                    for associated_type in associated_types {
                        if associated_type.name.trim().is_empty()
                            || !names.insert(associated_type.name.as_str())
                        {
                            errors.push(error(
                                "invalid_trait_associated_type",
                                Some(&surface.key),
                                "trait associated type名が空または重複しています",
                            ));
                        }
                    }
                    let mut method_ids = BTreeSet::new();
                    for method in methods {
                        if let Err(message) =
                            method.validate_with_external_type_parameters(&external_type_parameters)
                        {
                            errors.push(error("invalid_trait_method", Some(&surface.key), message));
                        }
                        if !method_ids.insert(method.id.as_str()) {
                            errors.push(error(
                                "duplicate_trait_method",
                                Some(&surface.key),
                                format!("trait method IDが重複しています: {}", method.id),
                            ));
                        }
                    }
                }
            }
            SurfaceDeclaration::ValueIdentity => {}
        }
    }
    keys
}

fn validate_aliases(surface: &super::SurfaceCatalogEntry, errors: &mut Vec<V3ValidationError>) {
    let mut aliases = BTreeSet::new();
    for alias in &surface.aliases {
        if alias.path.trim().is_empty()
            || alias.owner.trim().is_empty()
            || !aliases.insert(alias.path.as_str())
        {
            errors.push(error(
                "invalid_surface_alias",
                Some(&surface.key),
                "aliasが空、重複、またはownerなしです",
            ));
        }
    }
}

fn validate_frontend<'a>(
    contract: &'a StdlibContractV3,
    surfaces: &BTreeMap<&SurfaceKey, &super::SurfaceCatalogEntry>,
    errors: &mut Vec<V3ValidationError>,
) -> BTreeMap<&'a SurfaceKey, &'a FrontendSemantics> {
    let mut entries = BTreeMap::new();
    let mut outputs = BTreeSet::new();
    for frontend in &contract.frontend {
        if entries.insert(&frontend.surface_key, frontend).is_some() {
            errors.push(error(
                "duplicate_frontend_semantics",
                Some(&frontend.surface_key),
                "frontend semanticsが重複しています",
            ));
        }
        let surface = surfaces.get(&frontend.surface_key).copied();
        if surface.is_none() {
            errors.push(error(
                "frontend_surface_missing",
                Some(&frontend.surface_key),
                "frontend semanticsのsurfaceがありません",
            ));
        }
        if matches!(frontend.binding, FrontendBinding::Generated) && frontend.signature.is_none() {
            errors.push(error(
                "generated_binding_missing_signature",
                Some(&frontend.surface_key),
                "generated bindingにsignatureがありません",
            ));
        }
        if matches!(frontend.binding, FrontendBinding::Custom { .. })
            && frontend.signature.is_none()
            && frontend.fingerprint_policy != FingerprintPolicy::CustomScheme
        {
            errors.push(error(
                "custom_binding_missing_fingerprint_policy",
                Some(&frontend.surface_key),
                "signatureを持たないcustom bindingにはCustomScheme fingerprint policyが必要です",
            ));
        }
        if let Some(signature) = &frontend.signature {
            if let Err(detail) = signature.validate() {
                errors.push(error(
                    "invalid_frontend_signature",
                    Some(&frontend.surface_key),
                    detail,
                ));
            }
        }
        if surface.is_some_and(|surface| surface.category != StdlibCategory::Value)
            && (!matches!(frontend.binding, FrontendBinding::None) || frontend.signature.is_some())
        {
            errors.push(error(
                "declaration_frontend_binding_invalid",
                Some(&frontend.surface_key),
                "type/constructor registrationはbinding Noneかつsignatureなしである必要があります",
            ));
        }
        if frontend.source_owner.trim().is_empty() {
            errors.push(error(
                "frontend_owner_missing",
                Some(&frontend.surface_key),
                "frontend source ownerが空です",
            ));
        }
        for output in &frontend.produces {
            if output.0.trim().is_empty() || !outputs.insert(output) {
                errors.push(error(
                    "duplicate_hook_output",
                    Some(&frontend.surface_key),
                    "hook outputが空または重複しています",
                ));
            }
        }
    }
    for surface in &contract.surfaces {
        if !entries.contains_key(&surface.key) {
            errors.push(error(
                "surface_frontend_missing",
                Some(&surface.key),
                "authored surfaceにfrontend registration planeがありません",
            ));
        }
    }
    entries
}

fn validate_execution<'a>(
    contract: &'a StdlibContractV3,
    surfaces: &BTreeMap<&SurfaceKey, &super::SurfaceCatalogEntry>,
    errors: &mut Vec<V3ValidationError>,
) -> BTreeMap<&'a SurfaceKey, &'a super::ExecutionContractV3> {
    let mut entries = BTreeMap::new();
    for execution in &contract.execution {
        if entries.insert(&execution.surface_key, execution).is_some() {
            errors.push(error(
                "duplicate_execution_contract",
                Some(&execution.surface_key),
                "execution contractが重複しています",
            ));
        }
        if surfaces
            .get(&execution.surface_key)
            .is_none_or(|surface| surface.category != StdlibCategory::Value)
        {
            errors.push(error(
                "execution_surface_missing",
                Some(&execution.surface_key),
                "execution contractのvalue surfaceがありません",
            ));
        }
        if execution.backend_owner.trim().is_empty()
            || execution.evidence_policy.owner.trim().is_empty()
        {
            errors.push(error(
                "execution_owner_missing",
                Some(&execution.surface_key),
                "backend/evidence ownerが空です",
            ));
        }
        validate_availability(execution, errors);
        match &execution.route {
            ExecutionRouteV3::CustomLlvm { id, .. } if id.0.trim().is_empty() => {
                errors.push(error(
                    "custom_lowering_hook_missing",
                    Some(&execution.surface_key),
                    "custom LLVM lowering IDが空です",
                ))
            }
            ExecutionRouteV3::Unsupported {
                reason,
                owner,
                reopen_condition,
            } if reason.trim().is_empty()
                || owner.trim().is_empty()
                || reopen_condition.trim().is_empty() =>
            {
                errors.push(error(
                    "unsupported_metadata_missing",
                    Some(&execution.surface_key),
                    "unsupported routeにreason/owner/reopen conditionが必要です",
                ));
            }
            ExecutionRouteV3::NotClassified {
                owner,
                deadline_gate,
                migration_unit,
            } if owner.trim().is_empty()
                || deadline_gate.trim().is_empty()
                || migration_unit.trim().is_empty() =>
            {
                errors.push(error(
                    "unclassified_route_metadata_missing",
                    Some(&execution.surface_key),
                    "NotClassified routeにowner/deadline/migration unitが必要です",
                ));
            }
            _ => {}
        }
    }
    for surface in contract
        .surfaces
        .iter()
        .filter(|surface| surface.category == StdlibCategory::Value)
    {
        if !entries.contains_key(&surface.key) {
            errors.push(error(
                "value_execution_missing",
                Some(&surface.key),
                "authored valueにexecution planeがありません",
            ));
        }
    }
    entries
}

fn validate_availability(
    execution: &super::ExecutionContractV3,
    errors: &mut Vec<V3ValidationError>,
) {
    let mut engines = BTreeSet::new();
    for engine in &execution.availability.engines {
        if !engines.insert(engine.engine)
            || engine.availability.owner.trim().is_empty()
            || engine.availability.reason.trim().is_empty()
            || engine.availability.reopen_condition.trim().is_empty()
            || (engine.availability.status == Availability::Supported
                && engine.availability.evidence.is_empty())
        {
            errors.push(error(
                "invalid_engine_availability",
                Some(&execution.surface_key),
                "engine availabilityが重複または証跡不備です",
            ));
        }
    }
    let mut targets = BTreeSet::new();
    for target in &execution.availability.targets {
        if target.target.trim().is_empty()
            || !targets.insert(target.target.as_str())
            || target.availability.owner.trim().is_empty()
            || target.availability.reopen_condition.trim().is_empty()
            || (target.availability.status == Availability::Supported
                && target.availability.evidence.is_empty())
        {
            errors.push(error(
                "invalid_target_availability",
                Some(&execution.surface_key),
                "target availabilityが重複または証跡不備です",
            ));
        }
    }
}

fn validate_abis(
    contract: &StdlibContractV3,
    surfaces: &BTreeMap<&SurfaceKey, &super::SurfaceCatalogEntry>,
    execution: &BTreeMap<&SurfaceKey, &super::ExecutionContractV3>,
    errors: &mut Vec<V3ValidationError>,
) {
    let mut keys = BTreeMap::new();
    for abi in &contract.artifact_abis {
        if keys.insert(&abi.abi_key, abi).is_some() {
            errors.push(error(
                "duplicate_abi_key",
                None,
                format!("ABI keyが重複しています: {}", abi.abi_key.0),
            ));
        }
        if abi.logical_operation.trim().is_empty()
            || abi.runtime_owner.trim().is_empty()
            || abi.native_owner.trim().is_empty()
            || abi.providers.is_empty()
        {
            errors.push(error(
                "abi_metadata_incomplete",
                None,
                format!("ABI metadata不備: {}", abi.abi_key.0),
            ));
        }
        if let AbiOwnerKey::Surface { key } = &abi.owner {
            if !surfaces.contains_key(key) {
                errors.push(error(
                    "abi_surface_missing",
                    Some(key),
                    "ABI owner surfaceがありません",
                ));
            }
        }
        let mut provider_keys = BTreeSet::new();
        for provider in &abi.providers {
            let provider_key = (
                provider.artifact,
                provider.target.as_str(),
                provider.feature_condition.clone(),
                provider.symbol.as_str(),
            );
            if provider.target.trim().is_empty()
                || provider.symbol.trim().is_empty()
                || provider.abi_variant.trim().is_empty()
                || provider.source_owner.trim().is_empty()
                || !provider_keys.insert(provider_key)
            {
                errors.push(error(
                    "abi_provider_conflict",
                    None,
                    format!("ABI provider重複またはmetadata不備: {}", abi.abi_key.0),
                ));
            }
            if provider.role == ProviderRole::HostImport
                && provider.strength != ArtifactProviderStrength::Imported
            {
                errors.push(error(
                    "host_import_strength_conflict",
                    None,
                    format!(
                        "HostImport providerはImported strengthが必要: {}",
                        abi.abi_key.0
                    ),
                ));
            }
        }
    }
    for (surface_key, route) in execution {
        match &route.route {
            ExecutionRouteV3::DirectNative { abi_key }
            | ExecutionRouteV3::RuntimeOperation { abi_key, .. } => match keys.get(abi_key) {
                Some(abi) if matches!(&abi.owner, AbiOwnerKey::Surface { key } if key == *surface_key) =>
                    {}
                _ => errors.push(error(
                    "direct_route_abi_missing",
                    Some(surface_key),
                    format!("route ABIがないか別surface ownerです: {}", abi_key.0),
                )),
            },
            ExecutionRouteV3::CustomLlvm { abi_keys, .. } => {
                for abi_key in abi_keys {
                    if !keys.contains_key(abi_key) {
                        errors.push(error(
                            "custom_route_abi_missing",
                            Some(surface_key),
                            format!("custom lowering参照ABIがありません: {}", abi_key.0),
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    for abi in &contract.artifact_abis {
        if let AbiOwnerKey::Surface { key } = &abi.owner {
            let referenced = execution.get(key).is_some_and(|route| match &route.route {
                ExecutionRouteV3::DirectNative { abi_key }
                | ExecutionRouteV3::RuntimeOperation { abi_key, .. } => abi_key == &abi.abi_key,
                ExecutionRouteV3::CustomLlvm { abi_keys, .. } => abi_keys.contains(&abi.abi_key),
                _ => false,
            });
            if !referenced {
                errors.push(error(
                    "orphan_surface_abi",
                    Some(key),
                    format!(
                        "surface ABIがexecution routeから参照されません: {}",
                        abi.abi_key.0
                    ),
                ));
            }
        }
    }
}

fn validate_registration_graph(
    frontend: &BTreeMap<&SurfaceKey, &FrontendSemantics>,
    surfaces: &BTreeMap<&SurfaceKey, &super::SurfaceCatalogEntry>,
    errors: &mut Vec<V3ValidationError>,
) {
    let outputs = frontend
        .values()
        .flat_map(|entry| entry.produces.iter())
        .collect::<BTreeSet<_>>();
    for entry in frontend.values() {
        for dependency in &entry.depends_on {
            match dependency {
                RegistrationDependency::Surface { key } => {
                    let Some(_) = surfaces.get(key) else {
                        errors.push(error(
                            "frontend_dependency_missing",
                            Some(&entry.surface_key),
                            format!("surface dependencyがありません: {}", key.0),
                        ));
                        continue;
                    };
                    if let Some(dependency_semantics) = frontend.get(key) {
                        if dependency_semantics.registration_phase > entry.registration_phase {
                            errors.push(error(
                                "frontend_dependency_phase_inversion",
                                Some(&entry.surface_key),
                                format!("後phaseへ依存しています: {}", key.0),
                            ));
                        }
                    }
                }
                RegistrationDependency::HookOutput { key } if !outputs.contains(key) => {
                    errors.push(error(
                        "hook_output_dependency_missing",
                        Some(&entry.surface_key),
                        format!("hook output dependencyがありません: {}", key.0),
                    ));
                }
                RegistrationDependency::HookOutput { .. } => {}
            }
        }
    }
    if let Err(cycle) = registration_order(&frontend.values().cloned().cloned().collect::<Vec<_>>())
    {
        errors.push(cycle);
    }
}

fn error(
    code: &'static str,
    owner_key: Option<&SurfaceKey>,
    detail: impl Into<String>,
) -> V3ValidationError {
    V3ValidationError {
        code,
        owner_key: owner_key.map(|key| key.0.clone()),
        detail: detail.into(),
    }
}
