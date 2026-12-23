//! Builds frontend `Scheme` values from shared standard library contracts.

use std::collections::BTreeMap;

use reml_contracts::stdlib::{
    self, EffectSet, FrontendBinding, Ownership, PrimitiveType, Signature, TypeExpr,
};

use super::*;

/// The sole entry point for the driver to register standard library values.
pub(in super::super::super) fn apply_stdlib_contract_all(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    super::apply_prelude_option_result_early(env, var_gen)?;
    apply_stdlib_contract_errors(env, var_gen)?;
    super::apply_prelude_result_late(env, var_gen)?;
    super::apply_prelude_generator_from_fn(env, var_gen)?;
    super::apply_prelude_parse_int(env, var_gen)?;
    apply_stdlib_contract_text(env, var_gen)?;
    apply_stdlib_contract_math(env, var_gen)?;
    apply_stdlib_contract_time(env, var_gen)?;
    apply_stdlib_contract_testing(env, var_gen)?;
    apply_stdlib_contract_list(env, var_gen)?;
    apply_stdlib_contract_iter(env, var_gen)?;
    super::apply_prelude_box_helpers(env, var_gen)?;
    apply_stdlib_contract_collection_containers(env, var_gen)?;
    apply_stdlib_contract_system_audit(env, var_gen)?;
    apply_stdlib_contract_system_config(env, var_gen)?;
    apply_stdlib_contract_system_cli(env, var_gen)?;
    apply_stdlib_contract_net(env, var_gen)?;
    apply_stdlib_contract_observability(env, var_gen)?;
    apply_stdlib_contract_encode(env, var_gen)?;
    apply_stdlib_contract_db(env, var_gen)?;
    apply_stdlib_contract_random_crypto_identity(env, var_gen)?;
    apply_stdlib_contract_system_runtime(env, var_gen)?;
    apply_stdlib_contract_interop(env, var_gen)?;
    apply_stdlib_contract_path(env, var_gen)?;
    apply_stdlib_contract_platform(env, var_gen)?;
    apply_stdlib_contract_io(env, var_gen)?;
    super::apply_async_internal_helpers(env, var_gen)?;
    apply_stdlib_contract_system_inspect(env, var_gen)?;
    apply_stdlib_contract_concurrency(env, var_gen)?;
    apply_stdlib_contract_parse(env, var_gen)?;
    apply_stdlib_contract_tools(env, var_gen)
}

pub(in super::super::super) fn apply_official_db_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::official_db_catalog_contract();
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("official DB frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("official DB package value signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
                if constraint == "DbResource" {
                    scheme.trait_obligations.push(TraitObligation {
                        trait_identity: super::super::super::official_db_resource_trait_identity(
                            registry.env,
                        ),
                        target_ty: Type::var(*variable),
                        arguments: Vec::new(),
                        associated_types: Default::default(),
                        span: Span::default(),
                    });
                }
            }
        }
        registry.register_package_public(
            &surface.canonical_path,
            stdlib::v3::OFFICIAL_DB_PACKAGE_NAMESPACE,
            scheme,
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_official_archive_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_archive_catalog_contract(),
        stdlib::v3::OFFICIAL_ARCHIVE_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_encode_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_encode_catalog_contract(),
        stdlib::v3::OFFICIAL_ENCODE_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_locale_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_locale_catalog_contract(),
        stdlib::v3::OFFICIAL_LOCALE_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_math_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_math_catalog_contract(),
        stdlib::v3::OFFICIAL_MATH_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_parse_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_parse_catalog_contract(),
        stdlib::v3::OFFICIAL_PARSE_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_testing_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_testing_catalog_contract(),
        stdlib::v3::OFFICIAL_TESTING_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_text_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_text_catalog_contract(),
        stdlib::v3::OFFICIAL_TEXT_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_time_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_time_catalog_contract(),
        stdlib::v3::OFFICIAL_TIME_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_net_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_net_catalog_contract(),
        stdlib::v3::OFFICIAL_NET_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_official_observe_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_official_package_contract(
        env,
        var_gen,
        stdlib::v3::official_observe_catalog_contract(),
        stdlib::v3::OFFICIAL_OBSERVE_PACKAGE_NAMESPACE,
    )
}

fn apply_official_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    contract: stdlib::v3::StdlibContractV3,
    namespace: &str,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("official encoding frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("official encoding package value signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let path = surface.canonical_path.as_str();
        let secure_filter_render = matches!(
            path,
            stdlib::v3::OFFICIAL_TEXT_RENDER_WITH_CAPABILITIES
                | stdlib::v3::OFFICIAL_TEXT_RENDER_TO_SINK_WITH_CAPABILITIES
        );
        let streams_output = matches!(
            path,
            stdlib::v3::OFFICIAL_TEXT_RENDER_TO_SINK
                | stdlib::v3::OFFICIAL_TEXT_RENDER_TO_SINK_WITH_CAPABILITIES
        );
        let runs_doctests = path == "official.testing.doctest.run_cases";
        if secure_filter_render || streams_output || runs_doctests {
            unconstrained.effects.open_row = None;
        }
        let callback_index = if streams_output || runs_doctests {
            Some(3)
        } else {
            (path == stdlib::v3::OFFICIAL_TEXT_REGISTER_SECURE_FILTER).then_some(2)
        };
        if let Some(index) = callback_index {
            let TypeExpr::Function { effects, .. } = &mut unconstrained.parameters[index].ty else {
                unreachable!("official package callback signature");
            };
            // その場で実行するコールバックの効果は呼び出し側で調べる。
            effects.open_row = None;
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        if secure_filter_render {
            scheme.set_effects(signature.effects.effects.iter().cloned().collect(), true);
        }
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
            }
        }
        registry.register_package_public(&surface.canonical_path, namespace, scheme)?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_profile_host_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::profile_host_catalog_contract();
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("profile host frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("profile host value signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
            }
        }
        registry.register_package_public(
            &surface.canonical_path,
            stdlib::v3::PROFILE_HOST_NAMESPACE,
            scheme,
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_profile_net_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::profile_net_catalog_contract();
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("profile net frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("profile net value signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        if matches!(
            surface.canonical_path.as_str(),
            "profile.net.tcp.close"
                | "profile.net.udp.close"
                | "profile.net.tcp.local_address"
                | "profile.net.udp.local_address"
        ) {
            let Type::Arrow { parameters, .. } = &mut scheme.ty else {
                unreachable!("ソケットを借用する公開契約は関数")
            };
            parameters[0] = Type::reference(parameters[0].clone(), false);
        }
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
                let trait_identity = registry
                    .env
                    .trait_identity(constraint)
                    .cloned()
                    .unwrap_or_else(|| {
                        TraitIdentity::local(stdlib::v3::PROFILE_NET_NAMESPACE, constraint)
                    });
                scheme.trait_obligations.push(TraitObligation {
                    trait_identity,
                    target_ty: Type::var(*variable),
                    arguments: Vec::new(),
                    associated_types: Default::default(),
                    span: Span::default(),
                });
            }
        }
        registry.register_package_public(
            &surface.canonical_path,
            stdlib::v3::PROFILE_NET_NAMESPACE,
            scheme,
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_profile_gpu_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_runtime_profile_contract(
        env,
        var_gen,
        stdlib::v3::profile_gpu_catalog_contract(),
        stdlib::v3::PROFILE_GPU_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_profile_package_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_runtime_profile_contract(
        env,
        var_gen,
        stdlib::v3::profile_package_catalog_contract(),
        stdlib::v3::PROFILE_PACKAGE_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_profile_service_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::profile_service_catalog_contract();
    for frontend in contract
        .frontend
        .iter()
        .filter(|item| item.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("profile service frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("profile service signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
            }
        }
        if surface.canonical_path == stdlib::v3::RESPONSE_STATUS_FROM_INT {
            registry.register_package_public_name(
                "ResponseStatus.from_int",
                &surface.canonical_path,
                stdlib::v3::PROFILE_SERVICE_NAMESPACE,
                scheme.clone(),
            )?;
        }
        registry.register_package_public(
            &surface.canonical_path,
            stdlib::v3::PROFILE_SERVICE_NAMESPACE,
            scheme,
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_profile_system_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_runtime_profile_contract(
        env,
        var_gen,
        stdlib::v3::profile_system_catalog_contract(),
        stdlib::v3::PROFILE_SYSTEM_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_profile_gui_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_runtime_profile_contract(
        env,
        var_gen,
        stdlib::v3::profile_gui_catalog_contract(),
        stdlib::v3::PROFILE_GUI_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_profile_audio_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_runtime_profile_contract(
        env,
        var_gen,
        stdlib::v3::profile_audio_catalog_contract(),
        stdlib::v3::PROFILE_AUDIO_NAMESPACE,
    )
}

pub(in super::super::super) fn apply_profile_media_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_runtime_profile_contract(
        env,
        var_gen,
        stdlib::v3::profile_media_catalog_contract(),
        stdlib::v3::PROFILE_MEDIA_NAMESPACE,
    )
}

fn apply_runtime_profile_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    contract: stdlib::v3::StdlibContractV3,
    namespace: &str,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("runtime profile frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("runtime profile value signature");
        let mut scoped_device = None;
        if matches!(surface.canonical_path.as_str(), "profile.gpu.with_device" | "profile.gui.with_frame") {
            let mut signature = signature.clone();
            signature.effects.open_row = None;
            let TypeExpr::Function { effects, .. } = &mut signature.parameters.last_mut().expect("描画本体").ty else {
                unreachable!("描画資源を借用する本体の署名");
            };
            // その場で実行する本体の効果は、他のスコープ付きAPIと同じく呼び出し側で集約する。
            effects.open_row = None;
            scoped_device = Some(signature);
        }
        let signature = scoped_device.as_ref().unwrap_or(signature);
        let mut scheme = scheme_from_signature_with_ownership(signature, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        if matches!(
            namespace,
            stdlib::v3::PROFILE_GUI_NAMESPACE | stdlib::v3::PROFILE_MEDIA_NAMESPACE
                | stdlib::v3::PROFILE_AUDIO_NAMESPACE
        ) || matches!(
            surface.canonical_path.as_str(),
            "profile.gpu.affine_into" | "profile.gpu.download" | "profile.gpu.upload" | "profile.gpu.zeros"
        ) {
            if let Type::Arrow { parameters, .. } = &mut scheme.ty {
                for (parameter, ownership) in
                    parameters.iter_mut().zip(&signature.ownership.parameters)
                {
                    if *ownership == Ownership::Borrowed && !matches!(parameter,Type::Arrow{..}) {
                        *parameter = Type::reference(parameter.clone(), false);
                    }
                }
            }
        }
        registry.register_package_public(&surface.canonical_path, namespace, scheme)?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_profile_platform_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::profile_platform_catalog_contract();
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("profile platform frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("profile platform value signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
            }
        }
        registry.register_package_public(
            &surface.canonical_path,
            stdlib::v3::PROFILE_PLATFORM_NAMESPACE,
            scheme,
        )?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_profile_web_contract(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::profile_web_catalog_contract();
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| frontend.signature.is_some())
    {
        let surface = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("profile web frontend surface");
        let signature = frontend
            .signature
            .as_ref()
            .expect("profile web value signature");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        let mut scheme = scheme_from_signature_with_ownership(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", surface.canonical_path));
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
            }
        }
        registry.register_package_public(
            &surface.canonical_path,
            stdlib::v3::PROFILE_WEB_NAMESPACE,
            scheme,
        )?;
    }
    Ok(())
}
use crate::typeck::driver::stdlib_surface::generated::v3_registrations;

pub(in super::super::super) fn apply_stdlib_contract_math(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| path.starts_with("std.math."))
}

pub(in super::super::super) fn apply_stdlib_contract_observability(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.observability.log.")
    })
}

pub(in super::super::super) fn apply_stdlib_contract_list(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.collections.list.")
    })
}

pub(in super::super::super) fn apply_stdlib_contract_iter(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.collections.iter.")
    })
}

pub(in super::super::super) fn apply_stdlib_contract_collection_containers(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        ["map", "set", "vec", "table", "slot", "buffer", "queue", "read_view", "array"]
            .iter()
            .any(|family| path.starts_with(&format!("std.collections.{family}.")))
    })
}

pub(in super::super::super) fn apply_stdlib_contract_io(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.io.")
            && !matches!(
                path,
                "std.io.buffered"
                    | "std.io.read_line"
                    | "std.io.stream.copy"
                    | "std.io.stream.flush"
                    | "std.io.stream.read"
                    | "std.io.stream.read_exact"
                    | "std.io.stream.write"
                    | "std.io.stream.write_all"
                    | "std.io.stream.close"
                    | "std.io.fs.metadata"
                    | "std.io.fs.remove"
            )
    })?;
    apply_stdlib_contract_io_aliases(env, var_gen)?;
    super::apply_std_io_public_boundaries(env, var_gen)
}

fn apply_stdlib_contract_io_aliases(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::catalog_ref(stdlib::v3::io_catalog_contract);
    for frontend in contract
        .frontend
        .iter()
        .filter(|frontend| !frontend.aliases.is_empty())
    {
        let canonical_path = contract
            .surfaces
            .iter()
            .find(|surface| surface.key == frontend.surface_key)
            .expect("I/O alias frontend surface")
            .canonical_path
            .as_str();
        let scheme = env
            .lookup(canonical_path)
            .unwrap_or_else(|| panic!("I/O alias canonical binding missing: {canonical_path}"))
            .scheme
            .clone();
        let mut registry = ValueRegistryContext::new(env, var_gen);
        for alias in &frontend.aliases {
            if matches!(alias.path.as_str(), "print" | "println") {
                registry.register_prelude_alias(&alias.path, canonical_path, scheme.clone())?;
            } else {
                registry.register_public_alias(&alias.path, canonical_path, scheme.clone())?;
            }
        }
    }
    Ok(())
}

pub(in super::super::super) fn apply_stdlib_contract_path(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.path.")
            && !matches!(
                path,
                "std.path.is_absolute"
                    | "std.path.is_absolute_str"
                    | "std.path.normalize"
                    | "std.path.normalize_lexically"
                    | "std.path.normalize_path_str"
            )
    })?;
    super::apply_std_path_public_boundaries(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_time(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| path.starts_with("std.time."))
}

pub(in super::super::super) fn apply_stdlib_contract_testing(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| path.starts_with("std.testing."))
}

pub(in super::super::super) fn apply_stdlib_contract_db(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| path.starts_with("std.db."))
}

pub(in super::super::super) fn apply_stdlib_contract_random_crypto_identity(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.crypto.digest.")
            || path.starts_with("std.identity.uuid.")
            || path.starts_with("std.random.")
    })
}

/// `std.text` の生成登録とファミリー固有の登録を適用する。
pub(in super::super::super) fn apply_stdlib_contract_text(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    apply_entries(env, var_gen, |path| path == stdlib::v3::TEXT_GENERATE)?;
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| {
            path.starts_with("std.text.") && *path != stdlib::v3::TEXT_GENERATE
        })
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        105,
        "std.text contract projection drift"
    );
    for (_, canonical_path, signature_id, binding, _) in registrations {
        let position_operation = stdlib::v3::is_text_position_operation(canonical_path);
        let is_portable_conversion = position_operation
            || matches!(
                canonical_path,
                "std.text.append"
                    | "std.text.builder.finish"
                    | "std.text.builder.new"
                    | "std.text.builder.push_str"
                    | "std.text.byte_len"
                    | "std.text.bytes.from_list"
                    | "std.text.bytes.slice_by_byte"
                    | "std.text.char.is_alphabetic"
                    | "std.text.char.is_alphanumeric"
                    | "std.text.char.is_digit"
                    | "std.text.char.is_numeric"
                    | "std.text.char.is_punctuation"
                    | "std.text.char.is_symbol"
                    | "std.text.char.is_whitespace"
                    | "std.text.char.is_xid_continue"
                    | "std.text.char.is_xid_start"
                    | "std.text.char.utf8_len"
                    | "std.text.char_at"
                    | "std.text.contains"
                    | "std.text.ends_with"
                    | "std.text.convert.format_bool"
                    | "std.text.convert.format_float"
                    | "std.text.convert.format_int"
                    | "std.text.convert.parse_bool"
                    | "std.text.convert.parse_float"
                    | "std.text.convert.parse_finite_float"
                    | "std.text.convert.parse_int"
                    | "std.text.display_width"
                    | "std.text.doc.extract"
                    | "std.text.doc.render_html"
                    | "std.text.doc.render_markdown"
                    | "std.text.join"
                    | "std.text.lines"
                    | "std.text.pretty.concat"
                    | "std.text.pretty.cst_doc"
                    | "std.text.pretty.cst_printer"
                    | "std.text.pretty.group"
                    | "std.text.pretty.line"
                    | "std.text.pretty.nest"
                    | "std.text.pretty.render"
                    | "std.text.pretty.softline"
                    | "std.text.pretty.text"
                    | "std.text.regex.run"
                    | "std.text.replace"
                    | "std.text.split"
                    | "std.text.split_once"
                    | "std.text.split_whitespace"
                    | "std.text.starts_with"
                    | "std.text.string.all"
                    | "std.text.string.char_at"
                    | "std.text.string.char_len"
                    | "std.text.string.repeat"
                    | "std.text.string.slice_by_scalar"
                    | "std.text.string.slice_from_scalar"
                    | "std.text.string.to_lowercase"
                    | "std.text.string.to_uppercase"
                    | "std.text.template.filter_registry.empty"
                    | "std.text.trim"
                    | "std.text.unicode.chars"
                    | "std.text.unicode.eq_bytes"
                    | "std.text.unicode.eq_canonical"
                    | "std.text.unicode.eq_codepoint"
                    | "std.text.unicode.find_canonical"
                    | "std.text.unicode.grapheme.display_width"
                    | "std.text.unicode.grapheme.graphemes"
                    | "std.text.unicode.grapheme.slice_by_grapheme"
                    | "std.text.unicode.graphemes"
                    | "std.text.unicode.normalize"
                    | "std.text.unicode.prepare_identifier"
                    | "std.text.unicode.to_casefold"
                    | "std.text.utf8.decode"
                    | "std.text.utf8.decode_lossy"
                    | "std.text.utf8.decoder"
                    | "std.text.utf8.decoder_lossy"
                    | "std.text.utf8.encode"
                    | "std.text.utf8.feed"
                    | "std.text.utf8.finish"
            );
        if is_portable_conversion {
            let version = if matches!(
                canonical_path,
                "std.text.slice_by_byte" | "std.text.slice_from_byte"
            ) {
                "std-text-byte-slice-v2"
            } else {
                "p50-text-portable-v1"
            };
            assert_eq!(signature_id, format!("{version}:{canonical_path}"));
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let canonical_surface_key = reml_contracts::stdlib::v3::SurfaceKey::from_category_path(
            reml_contracts::stdlib::StdlibCategory::Value,
            canonical_path,
        );
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key == canonical_surface_key)
            .unwrap_or_else(|| panic!("v3 text frontend semantics missing: {canonical_path}"));
        assert_eq!(
            frontend.signature.is_some(),
            is_portable_conversion,
            "{canonical_path}"
        );
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.text.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("text surface is not owned by family custom hook: {canonical_path}"),
        }
        if position_operation {
            let signature = frontend
                .signature
                .as_ref()
                .expect("text position signature");
            let mut registry = ValueRegistryContext::new(env, var_gen);
            let scheme = scheme_from_signature_with_ownership(signature, &mut registry)
                .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}"));
            registry.register(canonical_path, scheme)?;
        }
    }

    super::apply_text_base(env, var_gen)?;
    super::apply_std_text_grapheme(env, var_gen)?;
    super::apply_text_char_slicing(env, var_gen)?;
    super::apply_std_text_pretty_doc(env, var_gen)?;
    super::apply_text_extensions(env, var_gen)?;
    super::apply_std_text_unicode(env, var_gen)?;
    super::apply_text_bytes(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_encode(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.encode."))
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        contract
            .surfaces
            .iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.encode.")
            })
            .count(),
        "std.encode contract projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 encode frontend semantics missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.encode.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("encode surface is not owned by family custom hook: {canonical_path}"),
        }
        match &frontend.signature {
            Some(signature) => assert_eq!(signature.id, signature_id, "{canonical_path}"),
            None => assert!(signature_id.is_empty(), "{canonical_path}"),
        }
    }
    super::apply_std_encode_manifest(env, var_gen)?;
    super::apply_std_encode_codecs(env, var_gen)?;
    super::apply_std_encode_schema_build_quality(env, var_gen)?;
    super::apply_std_data_json(env, var_gen)?;
    super::apply_std_encode_schema_stats_advanced(env, var_gen)?;
    let _ = super::apply_std_encode_schema_diff_patch(env, var_gen)?;
    Ok(())
}

pub(in super::super::super) fn apply_stdlib_contract_errors(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.errors."))
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        37,
        "std.errors contract projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if canonical_path.starts_with("std.errors.availability.")
            || matches!(
                canonical_path,
                "std.errors.diagnostic.from_error"
                    | "std.errors.diagnostic.redact"
                    | "std.errors.diagnostic.render"
                    | "std.errors.diagnostic.with_cause"
                    | "std.errors.diagnostic.with_context"
                    | "std.errors.diagnostic.with_source"
                    | "std.errors.diagnostic.add_hint"
                    | "std.errors.diagnostic.attach_audit"
                    | "std.errors.diagnostic.builder"
                    | "std.errors.diagnostic.emit"
                    | "std.errors.diagnostic.finish"
                    | "std.errors.diagnostic.hint_text"
                    | "std.errors.diagnostic.new_uuid"
                    | "std.errors.diagnostic.with_code"
                    | "std.errors.diagnostic.with_domain"
                    | "std.errors.diagnostic.with_severity"
                    | "std.errors.diagnostic.with_span"
                    | "std.errors.ensure"
                    | "std.errors.ensure_not_null"
            )
            || canonical_path.starts_with("std.errors.option.")
            || canonical_path.starts_with("std.errors.result.")
        {
            assert!(!signature_id.is_empty(), "{canonical_path}");
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 errors frontend semantics missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.errors.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("errors surface is not owned by family custom hook: {canonical_path}"),
        }
    }
    super::apply_std_errors_base(env, var_gen)?;
    super::apply_std_errors_diagnostic(env, var_gen)?;
    let mut registry = ValueRegistryContext::new(env, var_gen);
    for frontend in contract.frontend.iter().filter(|entry| {
        entry.surface_key.as_str().starts_with("value:std.errors.")
            && entry.signature.is_some()
            && entry.surface_key.as_str() != "value:std.errors.diagnostic.from_error"
    }) {
        let signature = frontend.signature.as_ref().expect("checked signature");
        let scheme = scheme_from_signature(signature, &mut registry)
            .unwrap_or_else(|reason| panic!("{}: {reason}", frontend.surface_key.as_str()));
        let canonical = frontend
            .surface_key
            .as_str()
            .strip_prefix("value:")
            .expect("errors value key");
        registry.register(canonical, scheme)?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_stdlib_contract_system_audit(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| {
            path.starts_with("std.system.audit.") || path.starts_with("std.system.diagnostics.")
        })
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        8,
        "std.system audit contract projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if canonical_path == "std.system.diagnostics.emit" {
            assert!(signature_id.is_empty(), "{canonical_path}");
        } else {
            assert_eq!(
                signature_id,
                format!("{}-v2", canonical_path.replace('.', "-")),
                "{canonical_path}"
            );
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| {
                panic!("v3 system audit frontend semantics missing: {canonical_path}")
            });
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.system.audit-family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("system audit surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::apply_std_system_diagnostics_emit(env, var_gen)?;
    super::apply_std_system_audit(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_system_config(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.system.config."))
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        14,
        "std.system config contract projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if matches!(
            canonical_path,
            "std.system.config.apply_diff"
                | "std.system.config.compare"
                | "std.system.config.decode_patch"
                | "std.system.config.encode_patch"
                | "std.system.config.patch_changes"
                | "std.system.config.compatibility_profile"
                | "std.system.config.compatibility_profile_for_stage"
                | "std.system.config.config_compatibility.default"
                | "std.system.config.config_compatibility.stable"
                | "std.system.config.load"
                | "std.system.config.parse_yaml_stream"
                | "std.system.config.resolve_compat"
                | "std.system.config.validate"
                | "std.system.config.with_compat"
        ) {
            assert_eq!(
                signature_id,
                format!("{}-v1", canonical_path.replace('.', "-")),
                "{canonical_path}"
            );
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| {
                panic!("v3 system config frontend semantics missing: {canonical_path}")
            });
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.system.config-family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("system config surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::apply_std_system_environment(env, var_gen)?;
    super::apply_std_system_config_profile(env, var_gen)?;
    super::apply_std_system_config_runtime(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_system_cli(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, binding, _)| {
            path.starts_with("std.system.cli.") && *binding == "custom"
        })
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        8,
        "std.system CLI contract projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        assert!(signature_id.is_empty(), "{canonical_path}");
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| {
                panic!("v3 system flags frontend semantics missing: {canonical_path}")
            });
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.system.cli-family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("system flags surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::flags_cli::apply_std_system_cli(env, var_gen)?;
    apply_entries(env, var_gen, |path| {
        matches!(
            path,
            "std.system.cli.zip" | "std.system.cli.map" | "std.system.cli.subcommands"
        )
    })
}

pub(in super::super::super) fn apply_stdlib_contract_system_runtime(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.system.runtime."))
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        28,
        "std.system runtime projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if canonical_path.starts_with("std.system.runtime.realtime.")
            || matches!(
                canonical_path,
                "std.system.runtime.describe" | "std.system.runtime.check_capability"
            )
        {
            assert_eq!(
                signature_id,
                format!("{}-v1", canonical_path.replace('.', "-"))
            );
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 system runtime frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.system.runtime-family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("system runtime surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::apply_std_system_runtime_platform_bridge(env, var_gen)?;
    super::apply_std_system_runtime_execution_scope(env, var_gen)?;
    super::apply_std_system_runtime_accessors(env, var_gen)?;
    let mut registry = ValueRegistryContext::new(env, var_gen);
    for (path, signature) in contract.frontend.iter().filter_map(|entry| {
        let path = entry.surface_key.as_str().strip_prefix("value:")?;
        path.starts_with("std.system.runtime.")
            .then_some((path, entry.signature.as_ref()?))
    }) {
        let scheme = scheme_from_signature(signature, &mut registry)
            .unwrap_or_else(|reason| panic!("{path}: {reason}"));
        registry.register(path, scheme)?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_stdlib_contract_system_inspect(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.system.inspect."))
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        3,
        "std.system inspect projection drift"
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        assert!(signature_id.is_empty(), "{canonical_path}");
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 system inspect frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.system.inspect-family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("system inspect surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::apply_std_system_inspect(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_tools(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    const P50_TOOLS_TEST_ONLY_001: &[&str] = &[
        "std.tools.lsp.diagnostic_related",
        "std.tools.lsp.encode_publish",
        "std.tools.lsp.encode_publish_versioned",
        "std.tools.lsp.position",
        "std.tools.lsp.range",
        "std.tools.lsp.server",
        "std.tools.lsp.utf16_character",
        "std.tools.syntax.apply_standard_capabilities",
    ];
    const P50_TOOLS_TEST_ONLY_002: &[&str] = &[
        "std.tools.syntax.collect",
        "std.tools.syntax.collect_with_source",
        "std.tools.syntax.standard_capabilities",
        "std.tools.test.assert_eq_case",
        "std.tools.test.assert_round_trip_case",
        "std.tools.test.assert_snapshot",
        "std.tools.test.at.offset",
        "std.tools.test.case",
    ];
    const P50_TOOLS_TEST_ONLY_003: &[&str] = &[
        "std.tools.test.check",
        "std.tools.test.error_expectation",
        "std.tools.test.expectation.ast",
        "std.tools.test.expectation.ast_rest",
        "std.tools.test.expectation.ast_span",
        "std.tools.test.expectation.error",
        "std.tools.test.expectation.golden",
        "std.tools.test.expectation.metrics",
    ];
    const P50_TOOLS_TEST_ONLY_006: &[&str] = &[
        "std.tools.test.expectation.recovered",
        "std.tools.test.fail",
        "std.tools.test.fuzz_bytes",
        "std.tools.test.golden_case",
        "std.tools.test.matcher.any",
        "std.tools.test.matcher.exact",
        "std.tools.test.matcher.list",
        "std.tools.test.matcher.pattern",
    ];
    const P50_TOOLS_TEST_ONLY_004: &[&str] = &[
        "std.tools.test.matcher.record",
        "std.tools.test.table_test",
        "std.tools.test.test_parser",
    ];
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.tools."))
        .collect::<Vec<_>>();
    assert_eq!(registrations.len(), 42, "std.tools projection drift");
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if P50_TOOLS_TEST_ONLY_001.contains(&canonical_path) {
            assert!(
                signature_id.starts_with("p50-tools-test-only-001-v1:"),
                "{canonical_path}"
            );
        } else if P50_TOOLS_TEST_ONLY_002.contains(&canonical_path) {
            assert!(
                signature_id.starts_with("p50-tools-test-only-002-v1:"),
                "{canonical_path}"
            );
        } else if P50_TOOLS_TEST_ONLY_003.contains(&canonical_path) {
            assert!(
                signature_id.starts_with("p50-tools-test-only-003-v1:"),
                "{canonical_path}"
            );
        } else if P50_TOOLS_TEST_ONLY_006.contains(&canonical_path) {
            assert!(
                signature_id.starts_with("p50-tools-test-only-006-v1:"),
                "{canonical_path}"
            );
        } else if P50_TOOLS_TEST_ONLY_004.contains(&canonical_path) {
            assert!(
                signature_id.starts_with("p50-tools-test-only-004-v1:"),
                "{canonical_path}"
            );
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 tools frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.tools.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("tools surface is not owned by family hook: {canonical_path}"),
        }
        assert_eq!(
            frontend.signature.is_some(),
            P50_TOOLS_TEST_ONLY_001.contains(&canonical_path)
                || P50_TOOLS_TEST_ONLY_002.contains(&canonical_path)
                || P50_TOOLS_TEST_ONLY_003.contains(&canonical_path)
                || P50_TOOLS_TEST_ONLY_006.contains(&canonical_path)
                || P50_TOOLS_TEST_ONLY_004.contains(&canonical_path),
            "{canonical_path}"
        );
    }
    super::tools::apply_std_tools_and_embedded(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_net(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.net."))
        .collect::<Vec<_>>();
    assert_eq!(registrations.len(), 26, "std.net projection drift");
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if !signature_id.is_empty() {
            assert_eq!(binding, "generated", "{canonical_path}");
            continue;
        }
        assert!(signature_id.is_empty(), "{canonical_path}");
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 net frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.net.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("net surface is not owned by family hook: {canonical_path}"),
        }
    }
    apply_entries(env, var_gen, |path| {
        matches!(
            path,
            "std.net.addr.format_socket"
                | "std.net.addr.parse_ip"
                | "std.net.addr.parse_socket"
                | "std.net.http.try_client"
                | "std.net.naming.error_kind"
                | "std.net.naming.resolve"
                | "std.net.naming.resolve_async"
                | "std.net.naming.reverse"
                | "std.net.socket.udp.close"
                | "std.net.url.build"
                | "std.net.url.parse"
                | "std.net.url.resolve"
                | "std.net.url.to_text"
        )
    })?;
    super::net::apply_std_net(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_interop(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let scoped = |path: &str| {
        path.starts_with("std.interop.c.string.") || path == "std.interop.c.memory.with_output"
            || path.starts_with("std.interop.c.pointer.")
    };
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.interop."))
        .collect::<Vec<_>>();
    assert_eq!(registrations.len(), 62, "std.interop projection drift");
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if scoped(canonical_path) {
            assert!(signature_id.starts_with("c-string-v1:") || signature_id.starts_with("c-output-v1:") || signature_id.starts_with("c-pointer-v1:"), "{canonical_path}");
            assert_eq!(binding, "generated", "{canonical_path}");
            continue;
        }
        if canonical_path.starts_with("std.interop.ffi.")
            || canonical_path.starts_with("std.interop.resource.")
        {
            assert!(
                signature_id.starts_with("p50-interop-platform-v1:"),
                "{canonical_path}"
            );
        } else if matches!(
            canonical_path,
            "std.interop.c.bind_library"
                | "std.interop.c.call_ffi"
                | "std.interop.c.call_with_capability"
                | "std.interop.c.get_function"
                | "std.interop.c.dsl.const_ptr"
                | "std.interop.c.dsl.double"
                | "std.interop.c.dsl.fn_sig"
                | "std.interop.c.dsl.ptr"
                | "std.interop.c.dsl.void"
                | "std.interop.c.dsl.wrap"
                | "std.interop.c.dsl.bind_library"
                | "std.interop.c.dsl.bind_verified"
                | "std.interop.c.dsl.ffi_library.bind_fn"
                | "std.interop.c.raw.addr_of"
                | "std.interop.c.raw.bounds_check"
                | "std.interop.c.raw.check_alignment"
                | "std.interop.c.raw.debug_repr"
                | "std.interop.c.raw.require_non_null"
                | "std.interop.c.raw.span_from_raw_parts"
                | "std.interop.c.raw.span_split_at"
                | "std.interop.c.raw.read"
                | "std.interop.c.raw.read_unaligned"
                | "std.interop.c.raw.write"
                | "std.interop.c.raw.write_unaligned"
                | "std.interop.c.raw.copy_to"
                | "std.interop.c.raw.copy_nonoverlapping"
                | "std.interop.c.raw.fill"
        ) {
            assert!(
                signature_id.starts_with("p31-ffi-boundary-v1:"),
                "{canonical_path}"
            );
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 interop frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id }
                if canonical_path.starts_with("std.interop.ffi.")
                    || canonical_path.starts_with("std.interop.resource.") =>
            {
                assert!(
                    id.0.starts_with("std.interop-platform.family-schemes-v1:"),
                    "{canonical_path}"
                )
            }
            FrontendBinding::Custom { id } => {
                assert!(
                    id.0.starts_with("std.interop.family-schemes-v1:"),
                    "{canonical_path}"
                )
            }
            _ => panic!("interop surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::ffi::apply_std_interop_c(env, var_gen)?;
    super::unsafe_memory::apply_std_interop_c_raw(env, var_gen)?;
    apply_entries(env, var_gen, scoped)?;

    let mut registry = ValueRegistryContext::new(env, var_gen);
    for frontend in contract.frontend.iter().filter(|entry| {
        entry
            .signature
            .as_ref()
            .is_some_and(|signature| signature.id.starts_with("p50-interop-platform-v1:"))
    }) {
        let signature = frontend.signature.as_ref().expect("filtered signature");
        let canonical_path = frontend.surface_key.as_str().trim_start_matches("value:");
        let mut unconstrained = signature.clone();
        for parameter in &mut unconstrained.type_parameters {
            parameter.constraints.clear();
        }
        // The current frontend Type::Arrow has no nested effect rows. In the owned case,
        // the family hook projects only the release callback as a pure arrow. The enclosing
        // unsafe effect stays on Scheme.effects and the contract IR holds the complete signature.
        if canonical_path == "std.interop.resource.owned" {
            let release = unconstrained
                .parameters
                .iter_mut()
                .find(|parameter| parameter.name == "release")
                .expect("owned release parameter");
            if let TypeExpr::Function { effects, .. } = &mut release.ty {
                *effects = EffectSet {
                    effects: Vec::new(),
                    open_row: None,
                };
            }
        }
        let mut scheme = scheme_from_signature(&unconstrained, &mut registry)
            .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}"));
        for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
            for constraint in &parameter.constraints {
                scheme
                    .constraints
                    .insert(constraint.clone().into(), Type::var(*variable));
            }
        }
        registry.register(canonical_path, scheme)?;
    }
    Ok(())
}

pub(in super::super::super) fn apply_stdlib_contract_platform(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    const P50_PLATFORM_TEST_ONLY_001: &[&str] = &[
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
        "std.platform.posix.process.kill",
        "std.platform.posix.process.spawn_handle",
        "std.platform.system.daemon.daemonize",
        "std.platform.system.daemon.write_pid_file",
        "std.platform.system.env.has_capability",
        "std.platform.system.env.platform_info",
        "std.platform.system.env.remove_env",
        "std.platform.system.env.set_env",
        "std.platform.system.signal.from_runtime_info",
        "std.platform.system.signal.raise",
        "std.platform.system.signal.send",
        "std.platform.system.signal.wait",
    ];
    let generated_platform_value = |path: &str| {
        P50_PLATFORM_TEST_ONLY_001.contains(&path)
            || super::system_process::GENERATED_PLATFORM_PROCESS_VALUES.contains(&path)
            || path.starts_with("std.platform.system.memory.")
    };
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.platform."))
        .collect::<Vec<_>>();
    assert_eq!(registrations.len(), 43, "std.platform projection drift");
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 platform frontend missing: {canonical_path}"));
        if generated_platform_value(canonical_path) {
            let signature = frontend
                .signature
                .as_ref()
                .unwrap_or_else(|| panic!("platform authored signature missing: {canonical_path}"));
            assert_eq!(signature.id, signature_id, "{canonical_path}");
            assert_eq!(binding, "generated", "{canonical_path}");
            assert!(matches!(frontend.binding, FrontendBinding::Generated));
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
            assert_eq!(binding, "custom", "{canonical_path}");
            match &frontend.binding {
                FrontendBinding::Custom { id } => assert!(
                    id.0.starts_with("std.platform.family-schemes-v1:"),
                    "{canonical_path}"
                ),
                _ => panic!("platform surface is not owned by family hook: {canonical_path}"),
            }
        }
    }
    apply_entries(env, var_gen, generated_platform_value)?;
    super::apply_std_platform_scalar(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_concurrency(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.concurrency."))
        .collect::<Vec<_>>();
    assert_eq!(
        registrations.len(),
        contract
            .surfaces
            .iter()
            .filter(|entry| entry.canonical_path.starts_with("std.concurrency."))
            .count(),
        "std.concurrency projection drift",
    );
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        if !signature_id.is_empty() {
            if canonical_path == "std.concurrency.plan.fail_on_error" {
                assert_eq!(binding, "custom", "{canonical_path}");
            } else {
                assert_eq!(binding, "generated", "{canonical_path}");
            }
            continue;
        }
        assert!(signature_id.is_empty(), "{canonical_path}");
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 concurrency frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.concurrency.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("concurrency surface is not owned by family hook: {canonical_path}"),
        }
    }
    apply_entries(env, var_gen, |path| {
        path.starts_with("std.concurrency.atomic.")
            || path.starts_with("std.concurrency.channel.")
            || path.starts_with("std.concurrency.plan.")
            || path.starts_with("std.concurrency.parallel.")
            || path.starts_with("std.concurrency.sync.")
            || matches!(
                path,
                "std.concurrency.stream.buffer"
                    | "std.concurrency.stream.cancel"
                    | "std.concurrency.stream.collect"
                    | "std.concurrency.stream.filter"
                    | "std.concurrency.stream.from_receiver"
                    | "std.concurrency.stream.map"
                    | "std.concurrency.stream.next"
                    | "std.concurrency.stream.pipe"
                    | "std.concurrency.task.cancel"
                    | "std.concurrency.task.cancellation"
                    | "std.concurrency.task.race"
                    | "std.concurrency.task.race_index"
                    | "std.concurrency.task.try_race"
                    | "std.concurrency.task.race_cancel_remaining"
                    | "std.concurrency.task.select"
                    | "std.concurrency.task.select_cancel_remaining"
                    | "std.concurrency.task.first_success"
                    | "std.concurrency.task.with_deadline"
                    | "std.concurrency.task.yield_now"
                    | "std.concurrency.actor.ask"
                    | "std.concurrency.actor.ask_with"
                    | "std.concurrency.actor.channel_metrics"
                    | "std.concurrency.actor.close_channel"
                    | "std.concurrency.actor.create_channel"
                    | "std.concurrency.actor.in_memory_system"
                    | "std.concurrency.actor.receive"
                    | "std.concurrency.actor.send"
                    | "std.concurrency.actor.snapshot_channel_metrics"
                    | "std.concurrency.actor.spawn_actor"
                    | "std.concurrency.actor.tell"
                    | "std.concurrency.actor.reply"
                    | "std.concurrency.actor.stop"
                    | "std.concurrency.resource.cpu_quota.cores"
                    | "std.concurrency.resource.cpu_quota.fraction"
                    | "std.concurrency.resource.cpu_quota.milli_cores"
                    | "std.concurrency.resource.cpu_quota.normalize"
                    | "std.concurrency.resource.memory_limit.hard"
                    | "std.concurrency.resource.memory_limit.mebibytes"
                    | "std.concurrency.resource.memory_limit.relative"
                    | "std.concurrency.resource.memory_limit.relative_effective"
                    | "std.concurrency.resource.memory_limit.resolve"
                    | "std.concurrency.resource.memory_limit.resolve_with_environment"
                    | "std.concurrency.resource.resource_limit_set.new"
                    | "std.concurrency.stream.close"
                    | "std.concurrency.stream.from_iter"
                    | "std.concurrency.stream.prefetch"
                    | "std.concurrency.stream.request"
                    | "std.concurrency.stream.stream_batch.completed"
                    | "std.concurrency.stream.stream_batch.dropped"
                    | "std.concurrency.stream.stream_batch.items"
                    | "std.concurrency.stream.stream_batch.max_buffered"
                    | "std.concurrency.stream.stream_batch.pending"
                    | "std.concurrency.stream.with_plan"
                    | "std.concurrency.stream.with_resource_limits"
                    | "std.concurrency.task.future.map"
                    | "std.concurrency.task.join_task"
                    | "std.concurrency.task.restart_strategy.permanent"
                    | "std.concurrency.task.sleep_async"
                    | "std.concurrency.task.spawn"
                    | "std.concurrency.task.spawn_supervised"
                    | "std.concurrency.task.task_scope.cancel_all"
                    | "std.concurrency.task.task_scope.join_all"
                    | "std.concurrency.task.task_scope.spawn"
                    | "std.concurrency.task.timeout"
                    | "std.concurrency.task.with_task_scope"
                    | "std.concurrency.task.with_task_scope_options"
            )
    })?;
    super::apply_std_concurrency_actor_early(env, var_gen)?;
    super::apply_std_concurrency_stream(env, var_gen)?;
    super::apply_std_concurrency_task_future(env, var_gen)?;
    super::apply_std_concurrency_actor_late(env, var_gen)?;
    super::apply_std_concurrency_task_spawn(env, var_gen)?;
    super::apply_internal_resource_limits(env, var_gen)?;
    super::apply_std_concurrency_task_restart(env, var_gen)?;
    super::apply_std_concurrency_task_scope(env, var_gen)
}

pub(in super::super::super) fn apply_stdlib_contract_parse(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let contract = stdlib::v3::authored_contract_ref();
    let registrations = v3_registrations()
        .filter(|(_, path, _, _, _)| path.starts_with("std.parse."))
        .collect::<Vec<_>>();
    assert_eq!(registrations.len(), 215, "std.parse projection drift");
    for (surface_key, canonical_path, signature_id, binding, _) in registrations {
        let p50_test_only_owner = match canonical_path {
            "std.parse.whitespace" => Some("p50-parse-test-only-019"),
            "std.parse.trace"
            | "std.parse.trim"
            | "std.parse.trim_with"
            | "std.parse.unicode_category"
            | "std.parse.unicode_property"
            | "std.parse.unicode_script"
            | "std.parse.vspace0"
            | "std.parse.warn_confusable" => Some("p50-parse-test-only-026"),
            "std.parse.token_decode"
            | "std.parse.token_kind"
            | "std.parse.token_lexeme"
            | "std.parse.token_position"
            | "std.parse.token_view_any"
            | "std.parse.token_view_kind"
            | "std.parse.token_view_lexeme"
            | "std.parse.tokenize" => Some("p50-parse-test-only-025"),
            "std.parse.take_while"
            | "std.parse.take_while1"
            | "std.parse.terminated"
            | "std.parse.then"
            | "std.parse.then_with"
            | "std.parse.till"
            | "std.parse.token"
            | "std.parse.token_any" => Some("p50-parse-test-only-024"),
            "std.parse.string_lit"
            | "std.parse.string_multiline"
            | "std.parse.string_raw"
            | "std.parse.string_raw_hash"
            | "std.parse.symbol"
            | "std.parse.symbol_with"
            | "std.parse.take"
            | "std.parse.take_codepoints" => Some("p50-parse-test-only-023"),
            "std.parse.stream.run_stream"
            | "std.parse.stream.run_stream_v2"
            | "std.parse.stream.state"
            | "std.parse.stream.state_v2"
            | "std.parse.stream.take_continuation"
            | "std.parse.stream.take_continuation_v2"
            | "std.parse.stream.status"
            | "std.parse.stream.status_v2"
            | "std.parse.stream.to_result"
            | "std.parse.stream.to_result_v2"
            | "std.parse.string"
            | "std.parse.string_case_insensitive" => Some("p50-parse-test-only-022"),
            "std.parse.stream.finish_v2"
            | "std.parse.stream.received_bytes_v2"
            | "std.parse.stream.reclaimed_bytes_v2"
            | "std.parse.stream.rest_v2"
            | "std.parse.stream.resume"
            | "std.parse.stream.resume_bytes"
            | "std.parse.stream.resume_bytes_v2"
            | "std.parse.stream.resume_v2" => Some("p50-parse-test-only-021"),
            "std.parse.stream.config"
            | "std.parse.stream.config_v2"
            | "std.parse.stream.with_lex"
            | "std.parse.stream.feeder"
            | "std.parse.stream.feeder_bytes"
            | "std.parse.stream.feeder_error_v2"
            | "std.parse.stream.finish" => Some("p50-parse-test-only-020"),
            "std.parse.spaces0"
            | "std.parse.span"
            | "std.parse.span.empty"
            | "std.parse.spanned"
            | "std.parse.stream.DemandHint"
            | "std.parse.stream.StreamOutcome"
            | "std.parse.stream.cancel"
            | "std.parse.stream.cancel_v2" => Some("p50-parse-test-only-017"),
            "std.parse.sep_by"
            | "std.parse.sep_by1"
            | "std.parse.skip_l"
            | "std.parse.skip_l_with"
            | "std.parse.skip_many"
            | "std.parse.skip_r"
            | "std.parse.skip_r_with"
            | "std.parse.space" => Some("p50-parse-test-only-018"),
            "std.parse.run_config.builder"
            | "std.parse.run_config.default"
            | "std.parse.run_config.with_lex"
            | "std.parse.run_config.with_limits"
            | "std.parse.run_config.with_recovery"
            | "std.parse.run_partial"
            | "std.parse.run_tokens"
            | "std.parse.satisfy" => Some("p50-parse-test-only-014"),
            "std.parse.recovery_profile.with_sync_token"
            | "std.parse.recursive"
            | "std.parse.repeat"
            | "std.parse.require_nfc"
            | "std.parse.rule"
            | "std.parse.rule_with"
            | "std.parse.run"
            | "std.parse.run_bytes" => Some("p50-parse-test-only-016"),
            "std.parse.recover_with_insert"
            | "std.parse.recovery.panic_block"
            | "std.parse.recovery.panic_until"
            | "std.parse.recovery.recover_missing"
            | "std.parse.recovery.sync_to"
            | "std.parse.recovery_mode.collect"
            | "std.parse.recovery_mode.fail_fast"
            | "std.parse.recovery_profile.new" => Some("p50-parse-test-only-015"),
            "std.parse.and_then"
            | "std.parse.attempt"
            | "std.parse.between"
            | "std.parse.bol"
            | "std.parse.bytes.any"
            | "std.parse.bytes.bit_fields"
            | "std.parse.bytes.bit_pattern"
            | "std.parse.bytes.byte" => Some("p50-parse-test-only-001"),
            "std.parse.bytes.byte_range"
            | "std.parse.bytes.crc32"
            | "std.parse.bytes.length_prefixed_u16_be"
            | "std.parse.bytes.length_prefixed_u16_le"
            | "std.parse.bytes.length_prefixed_u8"
            | "std.parse.bytes.magic"
            | "std.parse.bytes.remaining"
            | "std.parse.bytes.signed" => Some("p50-parse-test-only-002"),
            "std.parse.bytes.take"
            | "std.parse.bytes.u16_be"
            | "std.parse.bytes.u16_le"
            | "std.parse.bytes.u32_be"
            | "std.parse.bytes.u32_le"
            | "std.parse.bytes.u8"
            | "std.parse.bytes.unsigned_wide"
            | "std.parse.bytes.varint" => Some("p50-parse-test-only-003"),
            "std.parse.bytes.varint_wide"
            | "std.parse.bytes.zigzag"
            | "std.parse.chainl1"
            | "std.parse.chainr1"
            | "std.parse.char"
            | "std.parse.char_lit"
            | "std.parse.char_where"
            | "std.parse.choice" => Some("p50-parse-test-only-004"),
            "std.parse.column"
            | "std.parse.comment_block"
            | "std.parse.comment_line"
            | "std.parse.config_lexeme"
            | "std.parse.config_symbol"
            | "std.parse.config_trivia"
            | "std.parse.cst.run_with_cst"
            | "std.parse.cst.run_with_cst_shared" => Some("p50-parse-test-only-005"),
            "std.parse.cut"
            | "std.parse.cut_here"
            | "std.parse.delimited"
            | "std.parse.diagnostics_first_message"
            | "std.parse.do_notation"
            | "std.parse.eof"
            | "std.parse.eol"
            | "std.parse.expect_keyword" => Some("p50-parse-test-only-006"),
            "std.parse.expect_symbol"
            | "std.parse.fail"
            | "std.parse.fail_error"
            | "std.parse.fail_with_expectations"
            | "std.parse.float"
            | "std.parse.forbid_bidi_controls"
            | "std.parse.grapheme"
            | "std.parse.hspace0" => Some("p50-parse-test-only-007"),
            "std.parse.hspace1"
            | "std.parse.identifier"
            | "std.parse.identifier_profile.ascii_compat"
            | "std.parse.identifier_profile.unicode"
            | "std.parse.indent_eq"
            | "std.parse.indent_gt"
            | "std.parse.int"
            | "std.parse.int10" => Some("p50-parse-test-only-008"),
            "std.parse.int_auto"
            | "std.parse.keyword"
            | "std.parse.keyword_with"
            | "std.parse.label"
            | "std.parse.label_with"
            | "std.parse.layout"
            | "std.parse.layout_token"
            | "std.parse.leading" => Some("p50-parse-test-only-009"),
            "std.parse.lex_profile.new"
            | "std.parse.lexeme"
            | "std.parse.lexeme_with"
            | "std.parse.lexer_output.to_json"
            | "std.parse.lexer_spec.decode"
            | "std.parse.line_ending"
            | "std.parse.located"
            | "std.parse.location.map" => Some("p50-parse-test-only-010"),
            "std.parse.location.merge"
            | "std.parse.lookahead"
            | "std.parse.many"
            | "std.parse.many1"
            | "std.parse.many_till"
            | "std.parse.map"
            | "std.parse.map_with"
            | "std.parse.none_of" => Some("p50-parse-test-only-011"),
            "std.parse.not_followed_by"
            | "std.parse.numeric_overflow_error"
            | "std.parse.numeric_parse_error"
            | "std.parse.observe"
            | "std.parse.observe_bytes"
            | "std.parse.ok"
            | "std.parse.one_of"
            | "std.parse.op.op_builder.new" => Some("p50-parse-test-only-012"),
            "std.parse.op.precedence"
            | "std.parse.opt"
            | "std.parse.or"
            | "std.parse.or_with"
            | "std.parse.padded"
            | "std.parse.parse_f64"
            | "std.parse.parse_i64"
            | "std.parse.parse_limits.default"
            | "std.parse.parse_limits.new" => Some("p50-parse-test-only-013"),
            "std.parse.parse_u64"
            | "std.parse.peek"
            | "std.parse.position"
            | "std.parse.preceded"
            | "std.parse.recover"
            | "std.parse.recover_until"
            | "std.parse.recover_with_context"
            | "std.parse.recover_with_default" => Some("p50-parse-test-only-028"),
            _ => None,
        };
        if let Some(owner) = p50_test_only_owner {
            assert_eq!(
                signature_id,
                format!("{owner}:{canonical_path}"),
                "{canonical_path}"
            );
        } else {
            assert!(signature_id.is_empty(), "{canonical_path}");
        }
        assert_eq!(binding, "custom", "{canonical_path}");
        let frontend = contract
            .frontend
            .iter()
            .find(|entry| entry.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 parse frontend missing: {canonical_path}"));
        match &frontend.binding {
            FrontendBinding::Custom { id } => assert!(
                id.0.starts_with("std.parse.family-schemes-v1:"),
                "{canonical_path}"
            ),
            _ => panic!("parse surface is not owned by family hook: {canonical_path}"),
        }
    }
    super::apply_std_parse_early_core(env, var_gen)?;
    super::apply_std_parse_cut_here(env, var_gen)?;
    super::apply_std_parse_span_empty(env, var_gen)?;
    super::apply_std_parse_control_recovery(env, var_gen)?;
    super::apply_std_parse_composition(env, var_gen)?;
    super::apply_std_parse_position_tokens(env, var_gen)?;
    super::apply_std_parse_execution(env, var_gen)?;
    super::apply_std_parse_bytes(env, var_gen)?;
    super::apply_std_parse_layout(env, var_gen, "std.parse.layout_token")?;
    super::apply_std_parse_character_primitives(env, var_gen)?;
    super::apply_std_parse_layout(env, var_gen, "std.parse.layout")?;
    super::apply_std_parse_trivia(env, var_gen)?;
    super::apply_std_parse_config(env, var_gen)?;
    super::apply_std_parse_skip_many(env, var_gen)?;
    super::apply_std_parse_token_wrappers(env, var_gen)?;
    super::apply_std_parse_identifier_security(env, var_gen)?;
    super::apply_std_parse_lexer_literals(env, var_gen)?;
    super::apply_std_parse_run_config(env, var_gen)?;
    super::apply_std_parse_parser_namespace_aliases(env, var_gen)
}

fn apply_entries(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
    selected: impl Fn(&str) -> bool,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let contract = stdlib::v3::authored_contract_ref();
    for (surface_key, canonical_path, signature_id, binding, _phase) in
        v3_registrations().filter(|(key, path, _, _, _)| key.starts_with("value:") && selected(path))
    {
        let frontend = contract
            .frontend
            .iter()
            .find(|frontend| frontend.surface_key.as_str() == surface_key)
            .unwrap_or_else(|| panic!("v3 frontend semantics missing: {canonical_path}"));
        let signature = frontend
            .signature
            .as_ref()
            .expect("validated generated frontend binding has a signature");
        assert_eq!(signature.id, signature_id, "{canonical_path}");
        let angle_constant = stdlib::v3::math_angle_constant(canonical_path);
        let mut scheme = match &frontend.binding {
            FrontendBinding::Generated => {
                assert_eq!(binding, "generated", "{canonical_path}");
                scheme_from_signature(signature, &mut registry)
                    .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}"))
            }
            FrontendBinding::Custom { .. } if canonical_path == stdlib::v3::ARRAY_MAP => {
                scheme_from_signature(signature, &mut registry)
                    .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}"))
            }
            FrontendBinding::Custom { id } if canonical_path == "std.collections.iter.collect" => {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0, "std.collections.iter.collect.static-witness-scheme-v1",
                    "{canonical_path}"
                );
                iter_collect_static_witness_scheme(&mut registry)
            }
            FrontendBinding::Custom { id }
                if canonical_path == "std.collections.iter.try_collect" =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0, "std.collections.iter.try_collect.static-witness-scheme-v1",
                    "{canonical_path}"
                );
                iter_try_collect_static_witness_scheme(&mut registry)
            }
            FrontendBinding::Custom { id }
                if matches!(
                    canonical_path,
                    stdlib::v3::SLOT_GET
                        | stdlib::v3::BUFFER_GET
                        | stdlib::v3::BUFFER_READ_AT
                        | stdlib::v3::BUFFER_MAX_BY_KEY
                        | stdlib::v3::SLOT_FREEZE
                        | stdlib::v3::BUFFER_FREEZE
                        | stdlib::v3::READ_VIEW_GET
                        | stdlib::v3::TABLE_ITER
                        | stdlib::v3::TABLE_FREEZE
                ) =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(id.0, signature.id, "{canonical_path}");
                let mut unconstrained = signature.clone();
                for parameter in &mut unconstrained.type_parameters {
                    parameter.constraints.clear();
                }
                let mut scheme = scheme_from_signature(&unconstrained, &mut registry)
                    .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}"));
                for (parameter, quantified) in
                    signature.type_parameters.iter().zip(&scheme.quantifiers)
                {
                    let element = Type::var(*quantified);
                    for bound in &parameter.constraints {
                        scheme
                            .constraints
                            .entry(bound.as_str().into())
                            .or_insert_with(|| element.clone());
                        scheme.trait_obligations.push(TraitObligation {
                            trait_identity: TraitIdentity::local(
                                "language.prelude",
                                bound.as_str(),
                            ),
                            target_ty: element.clone(),
                            arguments: Vec::new(),
                            associated_types: Default::default(),
                            span: Span::default(),
                        });
                    }
                }
                scheme
            }
            FrontendBinding::Custom { id } if canonical_path == "std.collections.list.contains" => {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(id.0, format!("{canonical_path}.eq-scheme-v1"));
                list_contains_eq_scheme(&mut registry)
            }
            FrontendBinding::Custom { id }
                if matches!(
                    canonical_path,
                    "std.testing.assert_equal"
                        | "std.testing.assert_error"
                        | "std.testing.assert_match"
                ) =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0,
                    format!("{canonical_path}.constraint-scheme-v1"),
                    "{canonical_path}"
                );
                testing_constraint_scheme(signature, &mut registry)
            }
            FrontendBinding::Custom { id }
                if angle_constant.is_none() && canonical_path.starts_with("std.math.") =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0,
                    format!("{canonical_path}.portable-numeric-scheme-v1"),
                    "{canonical_path}"
                );
                portable_math_scheme(canonical_path, &mut registry)
            }
            FrontendBinding::Custom { id }
                if canonical_path == "std.concurrency.plan.fail_on_error" =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0, "std.concurrency.plan.fail_on_error.show-scheme-v1",
                    "{canonical_path}"
                );
                testing_constraint_scheme(signature, &mut registry)
            }
            FrontendBinding::Custom { id }
                if canonical_path.starts_with("std.observability.log.") =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0,
                    format!("{canonical_path}.portable-log-v1"),
                    "{canonical_path}"
                );
                let mut unconstrained = signature.clone();
                for parameter in &mut unconstrained.type_parameters {
                    parameter.constraints.clear();
                }
                let mut scheme =
                    scheme_from_signature_with_ownership(&unconstrained, &mut registry)
                        .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}"));
                for (parameter, variable) in
                    signature.type_parameters.iter().zip(&scheme.quantifiers)
                {
                    for constraint in &parameter.constraints {
                        scheme
                            .constraints
                            .insert(constraint.clone().into(), Type::var(*variable));
                        let module = match constraint.as_str() {
                            "IntoDiagnostic" => "std.errors",
                            "LogValue" => "std.observability",
                            _ => unreachable!("closed portable observability constraint"),
                        };
                        let trait_identity = TraitIdentity {
                            definition_package: "stdlib".into(),
                            module_path: module.into(),
                            declaration_name: constraint.clone(),
                            declaration_id: format!("{module}::{constraint}"),
                            schema_version: 1,
                        };
                        scheme.trait_obligations.push(TraitObligation {
                            trait_identity,
                            target_ty: Type::var(*variable),
                            arguments: vec![Type::var(*variable)],
                            associated_types: Default::default(),
                            span: Span::default(),
                        });
                    }
                }
                scheme
            }
            FrontendBinding::Custom { id }
                if angle_constant.is_some()
                    || matches!(
                        canonical_path,
                        "std.path.NATIVE" | "std.path.POSIX" | "std.path.WINDOWS"
                    ) =>
            {
                assert_eq!(binding, "custom", "{canonical_path}");
                assert_eq!(
                    id.0,
                    format!("{canonical_path}.constant-scheme-v1"),
                    "{canonical_path}"
                );
                assert!(signature.parameters.is_empty(), "{canonical_path}");
                Scheme::simple(
                    type_from_expr(&signature.result, &BTreeMap::new())
                        .unwrap_or_else(|reason| panic!("{canonical_path}: {reason}")),
                )
            }
            _ => panic!("unhandled stdlib contract frontend hook: {canonical_path}"),
        };
        if matches!(
            canonical_path,
            stdlib::v3::SLOT_GET
                | stdlib::v3::SLOT_SET
                | stdlib::v3::SLOT_SHARE
                | stdlib::v3::BUFFER_GET
                | stdlib::v3::BUFFER_READ_AT
                | stdlib::v3::BUFFER_MAX_BY_KEY
                | stdlib::v3::BUFFER_SET
                | stdlib::v3::BUFFER_SWAP
                | stdlib::v3::BUFFER_LEN
                | stdlib::v3::BUFFER_PUSH
                | stdlib::v3::BUFFER_POP
                | stdlib::v3::QUEUE_LEN
                | stdlib::v3::QUEUE_PUSH_BACK
                | stdlib::v3::QUEUE_POP_FRONT
                | stdlib::v3::BUFFER_RESERVE
                | stdlib::v3::BUFFER_SHRINK_TO_FIT
                | stdlib::v3::BUFFER_SHARE
                | stdlib::v3::SLOT_FREEZE
                | stdlib::v3::BUFFER_FREEZE
                | stdlib::v3::BUFFER_VIEW
                | stdlib::v3::READ_VIEW_GET
                | stdlib::v3::READ_VIEW_LEN
                | stdlib::v3::TABLE_INSERT
                | stdlib::v3::TABLE_REMOVE
                | stdlib::v3::TABLE_ITER
                | stdlib::v3::TABLE_FREEZE
                | stdlib::v3::TABLE_SHARE
        ) {
            if let Type::Arrow { parameters, .. } = &mut scheme.ty {
                let mutable = signature.ownership.parameters[0] == Ownership::BorrowedMut;
                parameters[0] = Type::reference(parameters[0].clone(), mutable);
            }
        }
        if canonical_path == "std.random.shuffle" {
            if let Type::Arrow { parameters, .. } = &mut scheme.ty {
                parameters[1] = Type::reference(parameters[1].clone(), true);
            }
        }
        if stdlib::v3::STORAGE_PROJECTIONS.contains(&canonical_path) {
            if let Type::Arrow {
                parameters, result, ..
            } = &mut scheme.ty
            {
                parameters[0] = Type::reference(parameters[0].clone(), false);
                **result = Type::reference((**result).clone(), false);
            }
        }
        if trusted_no_alloc_stdlib_value(canonical_path) {
            scheme.allocation_summary = reml_mir::MirAllocationSummary::NoAlloc;
        }
        let future_contract =
            super::super::super::future_effects::standard_contract(canonical_path);
        if !future_contract.is_empty() {
            scheme.update_future_contract(&future_contract);
        }
        registry.register(canonical_path, scheme.clone())?;
        if let Some(value) = angle_constant {
            let literal = typed::TypedExpr {
                span: Span::default(),
                kind: typed::TypedExprKind::Literal(Literal {
                    value: LiteralKind::Float {
                        raw: value.to_string(),
                    },
                }),
                ty: scheme.ty.to_string(),
                std_api_id: None,
                runtime_call_id: None,
                factory_layout: None,
                dict_ref_ids: Vec::new(),
            };
            registry.env.set_comptime_value(canonical_path, std::sync::Arc::new(literal));
        }
        for alias in &frontend.aliases {
            registry.register_prelude_alias(&alias.path, canonical_path, scheme.clone())?;
        }
    }
    Ok(())
}

/// Registers constrained generic signatures for portable `std.math`.
///
/// `Scheme::constraints` retains the declaration fingerprint. The driver's call validator
/// rejects concrete built-in arguments that fail the constraint.
fn portable_math_scheme(canonical_path: &str, registry: &mut ValueRegistryContext<'_>) -> Scheme {
    let fresh = |registry: &mut ValueRegistryContext<'_>| {
        let variable = registry.next_type_var();
        (variable, Type::var(variable))
    };
    let (quantifiers, constraints, parameters, result) = match canonical_path {
        "std.math.abs" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Signed".into(), ty.clone())]),
                vec![ty.clone()],
                ty,
            )
        }
        "std.math.checked.clamp" => (
            vec![],
            IndexMap::new(),
            vec![Type::Builtin(BuiltinType::Float); 3],
            Type::app(
                "Result",
                vec![
                    Type::Builtin(BuiltinType::Float),
                    Type::app("ClampError", Vec::new()),
                ],
            ),
        ),
        "std.math.checked.add"
        | "std.math.checked.mul"
        | "std.math.checked.sub"
        | "std.math.checked.div" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Integer".into(), ty.clone())]),
                vec![ty.clone(), ty.clone()],
                Type::app("Result", vec![ty, Type::app("ArithmeticError", Vec::new())]),
            )
        }
        "std.math.checked.pow"
        | "std.math.checked.shl"
        | "std.math.checked.shr"
        | "std.math.bits.logical_shift_right" => {
            let (variable, ty) = fresh(registry);
            let result = if canonical_path == "std.math.bits.logical_shift_right" {
                ty.clone()
            } else {
                Type::app(
                    "Result",
                    vec![ty.clone(), Type::app("ArithmeticError", Vec::new())],
                )
            };
            (
                vec![variable],
                IndexMap::from([("Integer".into(), ty.clone())]),
                vec![ty, Type::builtin(BuiltinType::Int)],
                result,
            )
        }
        "std.math.bits.lowest_one_mask" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Integer".into(), ty.clone())]),
                vec![ty.clone()],
                ty,
            )
        }
        "std.math.bits.count_ones" | "std.math.bits.trailing_zeros" | "std.math.bits.is_set" => {
            let (variable, ty) = fresh(registry);
            let (parameters, result) = if canonical_path == "std.math.bits.is_set" {
                (vec![ty.clone(), Type::builtin(BuiltinType::Int)], BuiltinType::Bool)
            } else {
                (vec![ty.clone()], BuiltinType::Int)
            };
            (
                vec![variable],
                IndexMap::from([("Integer".into(), ty)]),
                parameters,
                Type::builtin(result),
            )
        }
        "std.math.modular.mul" | "std.math.modular.pow" => (
            Vec::new(),
            IndexMap::new(),
            vec![Type::builtin(BuiltinType::UInt); 3],
            Type::builtin(BuiltinType::UInt),
        ),
        "std.math.div_ceil" => (
            Vec::new(),
            IndexMap::new(),
            vec![Type::builtin(BuiltinType::Int); 2],
            Type::builtin(BuiltinType::Int),
        ),
        "std.math.convert.try_into" => {
            let (source_variable, source) = fresh(registry);
            let (target_variable, target) = fresh(registry);
            (
                vec![source_variable, target_variable],
                IndexMap::from([("TryFrom".into(), target.clone())]),
                vec![source],
                Type::app(
                    "Result",
                    vec![target, Type::app("NumericConversionError", Vec::new())],
                ),
            )
        }
        "std.math.convert.round_into" => {
            let (variable, target) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Integer".into(), target.clone())]),
                vec![
                    Type::builtin(BuiltinType::Float),
                    Type::app("RoundingMode", Vec::new()),
                ],
                Type::app(
                    "Result",
                    vec![target, Type::app("NumericConversionError", Vec::new())],
                ),
            )
        }
        "std.math.cos" => (
            Vec::new(),
            IndexMap::new(),
            vec![Type::builtin(BuiltinType::Float)],
            Type::builtin(BuiltinType::Float),
        ),
        "std.math.exp" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Float".into(), ty.clone())]),
                vec![ty.clone()],
                ty,
            )
        }
        "std.math.log" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Float".into(), ty.clone())]),
                vec![ty.clone(), ty.clone()],
                Type::app("Result", vec![ty, Type::app("DomainError", Vec::new())]),
            )
        }
        "std.math.max" | "std.math.min" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Ord".into(), ty.clone())]),
                vec![ty.clone(), ty.clone()],
                ty,
            )
        }
        "std.math.pow" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Number".into(), ty.clone())]),
                vec![ty.clone(), ty.clone()],
                ty,
            )
        }
        "std.math.saturating.add" | "std.math.saturating.sub" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Integer".into(), ty.clone())]),
                vec![ty.clone(), ty.clone()],
                ty,
            )
        }
        "std.math.sign" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Signed".into(), ty.clone())]),
                vec![ty],
                Type::app("Ordering", Vec::new()),
            )
        }
        "std.math.sin" | "std.math.tan" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Float".into(), ty.clone())]),
                vec![ty.clone()],
                ty,
            )
        }
        "std.math.sqrt" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Float".into(), ty.clone())]),
                vec![ty.clone()],
                Type::app("Result", vec![ty, Type::app("DomainError", Vec::new())]),
            )
        }
        "std.math.wrapping.add" => {
            let (variable, ty) = fresh(registry);
            (
                vec![variable],
                IndexMap::from([("Integer".into(), ty.clone())]),
                vec![ty.clone(), ty.clone()],
                ty,
            )
        }
        _ => unreachable!("fixed portable math path"),
    };
    Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers,
        constraints,
        trait_obligations: Vec::new(),
        effects: if matches!(
            canonical_path,
            "std.math.bits.logical_shift_right" | "std.math.bits.is_set"
                | "std.math.modular.mul" | "std.math.modular.pow" | "std.math.div_ceil"
        ) {
            BTreeSet::from(["panic".into()])
        } else {
            BTreeSet::new()
        },
        ty: Type::arrow(parameters, result),
    }
}

/// Attaches `Eq` constraint metadata to the element type of `List.contains`.
fn list_contains_eq_scheme(registry: &mut ValueRegistryContext<'_>) -> Scheme {
    let item = registry.next_type_var();
    let item_ty = Type::var(item);
    Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::NoAlloc,
        quantifiers: vec![item],
        constraints: IndexMap::from([("Eq".into(), item_ty.clone())]),
        trait_obligations: Vec::new(),
        effects: BTreeSet::new(),
        ty: Type::arrow(
            vec![Type::app("List", vec![item_ty.clone()]), item_ty],
            Type::builtin(BuiltinType::Bool),
        ),
    }
}

/// Preserves the declared Eq and Debug constraints for portable testing in type scheme metadata.
fn testing_constraint_scheme(
    signature: &Signature,
    registry: &mut ValueRegistryContext<'_>,
) -> Scheme {
    let mut unconstrained = signature.clone();
    for parameter in &mut unconstrained.type_parameters {
        parameter.constraints.clear();
    }
    let mut scheme = scheme_from_signature_with_ownership(&unconstrained, registry)
        .unwrap_or_else(|reason| panic!("{}: {reason}", signature.id));
    for (parameter, variable) in signature.type_parameters.iter().zip(&scheme.quantifiers) {
        for constraint in &parameter.constraints {
            scheme
                .constraints
                .insert(constraint.clone().into(), Type::var(*variable));
        }
    }
    scheme
}

/// Registers `Iter.collect` as a static obligation on the concrete builder type.
fn iter_collect_static_witness_scheme(registry: &mut ValueRegistryContext<'_>) -> Scheme {
    let item = registry.next_type_var();
    let value = registry.next_type_var();
    let collector = registry.next_type_var();
    let item_ty = Type::var(item);
    let value_ty = Type::var(value);
    let collector_ty = Type::var(collector);
    let outcome_ty = Type::app("CollectOutcome", vec![value_ty.clone()]);
    let collector_trait = registry
        .env
        .trait_identity("Collector")
        .cloned()
        .unwrap_or_else(|| TraitIdentity::local("std.collections.iter", "Collector"));

    Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![item, value, collector],
        constraints: IndexMap::from([("Collector".into(), collector_ty.clone())]),
        trait_obligations: vec![TraitObligation {
            trait_identity: collector_trait,
            target_ty: collector_ty.clone(),
            arguments: vec![item_ty.clone(), outcome_ty.clone()],
            associated_types: Default::default(),
            span: Span::new(0, 0),
        }],
        effects: BTreeSet::new(),
        ty: Type::arrow(
            vec![
                Type::app("Iter", vec![item_ty]),
                collector_ty,
                Type::builtin(BuiltinType::Int),
            ],
            Type::app(
                "Result",
                vec![outcome_ty, Type::app("CollectError", Vec::new())],
            ),
        ),
    }
}

/// Types `Iter.try_collect` with a static witness for the concrete collector.
fn iter_try_collect_static_witness_scheme(registry: &mut ValueRegistryContext<'_>) -> Scheme {
    let item = registry.next_type_var();
    let value = registry.next_type_var();
    let item_error = registry.next_type_var();
    let collector_error = registry.next_type_var();
    let collector = registry.next_type_var();
    let item_ty = Type::var(item);
    let value_ty = Type::var(value);
    let item_error_ty = Type::var(item_error);
    let collector_error_ty = Type::var(collector_error);
    let collector_ty = Type::var(collector);
    let outcome_ty = Type::app("CollectOutcome", vec![value_ty.clone()]);
    let collector_trait = registry
        .env
        .trait_identity("Collector")
        .cloned()
        .unwrap_or_else(|| TraitIdentity::local("std.collections.iter", "Collector"));

    Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![item, value, item_error, collector_error, collector],
        constraints: IndexMap::from([("Collector".into(), collector_ty.clone())]),
        trait_obligations: vec![TraitObligation {
            trait_identity: collector_trait,
            target_ty: collector_ty.clone(),
            arguments: vec![item_ty.clone(), outcome_ty.clone()],
            associated_types: [("Error".into(), collector_error_ty.clone())].into(),
            span: Span::new(0, 0),
        }],
        effects: BTreeSet::new(),
        ty: Type::arrow(
            vec![
                Type::app(
                    "Iter",
                    vec![Type::app("Result", vec![item_ty, item_error_ty.clone()])],
                ),
                collector_ty,
            ],
            Type::app(
                "Result",
                vec![
                    outcome_ty,
                    Type::app(
                        "CollectFailure",
                        vec![Type::app(
                            "TryCollectError",
                            vec![item_error_ty, collector_error_ty],
                        )],
                    ),
                ],
            ),
        ),
    }
}

/// Standard library subset verified to be allocation-free.
///
/// Includes only values whose scalar-only ABI and runtime implementation were verified.
/// Keep APIs that return a collection or Option, and feature bridges, at Unknown until separately proven.
fn trusted_no_alloc_stdlib_value(canonical_path: &str) -> bool {
    matches!(
        canonical_path,
        "std.math.clamp" | "std.math.round_to" | "std.math.truncate_to"
    )
}

pub(super) fn scheme_from_signature(
    signature: &Signature,
    registry: &mut ValueRegistryContext<'_>,
) -> Result<Scheme, String> {
    if signature.effects.open_row.is_some() {
        return Err("open effect row requires a custom scheme hook".into());
    }
    let mut variables = BTreeMap::new();
    let mut quantifiers = Vec::new();
    for parameter in &signature.type_parameters {
        let variable = registry.next_type_var();
        variables.insert(parameter.name.as_str(), variable);
        quantifiers.push(variable);
    }
    let parameters = signature
        .parameters
        .iter()
        .map(|parameter| type_from_expr(&parameter.ty, &variables))
        .collect::<Result<Vec<_>, _>>()?;
    let result = type_from_expr(&signature.result, &variables)?;
    let mut scheme = Scheme::simple(Type::arrow(parameters, result))
        .with_effects(signature.effects.effects.iter().cloned());
    for parameter in &signature.type_parameters {
        for bound in &parameter.constraints {
            let trait_identity = match bound.as_str() {
                "Immutable" => crate::typeck::driver::immutable::identity(),
                "Shareable" => crate::typeck::driver::immutable::shareable_identity(),
                "CollectionKey" => crate::typeck::driver::immutable::collection_key_identity(),
                _ => return Err("constrained type parameter requires a custom scheme hook".into()),
            };
            let target_ty = Type::var(variables[parameter.name.as_str()]);
            scheme
                .constraints
                .insert(bound.as_str().into(), target_ty.clone());
            scheme.trait_obligations.push(TraitObligation {
                trait_identity,
                target_ty,
                arguments: Vec::new(),
                associated_types: Default::default(),
                span: Span::default(),
            });
        }
    }
    scheme.quantifiers = quantifiers;
    Ok(scheme)
}

/// In package contracts, `BorrowedMut` represents `&write` in a public Reml signature.
/// Core standard library contracts historically separate ownership from the source type. Apply
/// this projection only at official package boundaries enabled by an explicit artifact.
fn scheme_from_signature_with_ownership(
    signature: &Signature,
    registry: &mut ValueRegistryContext<'_>,
) -> Result<Scheme, String> {
    let mut scheme = scheme_from_signature(signature, registry)?;
    if let Type::Arrow { parameters, .. } = &mut scheme.ty {
        for (parameter, ownership) in parameters.iter_mut().zip(&signature.ownership.parameters) {
            if *ownership == Ownership::BorrowedMut {
                *parameter = Type::reference(parameter.clone(), true);
            }
        }
    }
    Ok(scheme)
}

fn type_from_expr(
    expression: &TypeExpr,
    variables: &BTreeMap<&str, TypeVariable>,
) -> Result<Type, String> {
    match expression {
        TypeExpr::Primitive { primitive } => Ok(Type::builtin(match primitive {
            PrimitiveType::Unit => BuiltinType::Unit,
            PrimitiveType::Bool => BuiltinType::Bool,
            PrimitiveType::Int => BuiltinType::Int,
            PrimitiveType::Float => BuiltinType::Float,
            PrimitiveType::Char => BuiltinType::Char,
            PrimitiveType::String => BuiltinType::Str,
            PrimitiveType::Bytes => BuiltinType::Bytes,
            PrimitiveType::Never | PrimitiveType::Any => {
                return Err(format!(
                    "primitive {primitive:?} requires a custom scheme hook"
                ));
            }
        })),
        TypeExpr::Variable { name } => variables
            .get(name.as_str())
            .copied()
            .map(Type::var)
            .ok_or_else(|| format!("unknown type variable: {name}")),
        TypeExpr::Named { path, arguments } if path == "ReadOnlySlice" && arguments.len() == 1 => {
            Ok(Type::reference(Type::slice(type_from_expr(&arguments[0], variables)?), false))
        }
        TypeExpr::Named { path, arguments } if path == "WriteRef" && arguments.len() == 1 => {
            Ok(Type::reference(type_from_expr(&arguments[0], variables)?, true))
        }
        TypeExpr::Named { path, arguments } if path == "Slice" && arguments.len() == 1 => {
            Ok(Type::slice(type_from_expr(&arguments[0], variables)?))
        }
        // UInt is a built-in language type and has no dedicated PrimitiveType case in the contract IR.
        // Normalize it to the same identity as UInt in a record annotation.
        TypeExpr::Named { path, arguments }
            if matches!(path.as_str(), "UInt" | "USize") && arguments.is_empty() =>
        {
            Ok(Type::builtin(BuiltinType::UInt))
        }
        TypeExpr::Named { path, arguments }
            if matches!(path.as_str(), "UInt32" | "U32" | "u32") && arguments.is_empty() =>
        {
            Ok(Type::builtin(BuiltinType::UInt32))
        }
        TypeExpr::Named { path, arguments }
            if matches!(path.as_str(), "Int32" | "I32" | "i32") && arguments.is_empty() =>
        {
            Ok(Type::builtin(BuiltinType::Int32))
        }
        TypeExpr::Named { path, arguments }
            if matches!(path.as_str(), "Str" | "String" | "Text") && arguments.is_empty() =>
        {
            Ok(Type::builtin(BuiltinType::Str))
        }
        TypeExpr::Named { path, arguments } if arguments.is_empty() && path == "u8" => {
            Ok(Type::builtin(BuiltinType::UInt8))
        }
        TypeExpr::Named { path, arguments } if arguments.is_empty() && path == "f32" => {
            Ok(Type::builtin(BuiltinType::Float32))
        }
        TypeExpr::Named { path, arguments }
            if arguments.is_empty() && path.starts_with("std.interop.c.types.")
                && super::super::super::builtin_c_integer(path).is_some() =>
        {
            Ok(Type::builtin(super::super::super::builtin_c_integer(path)
                .expect("C ABI 整数型")))
        }
        TypeExpr::Named { path, arguments } => Ok(Type::app(
            super::super::contract_type_name(path),
            arguments
                .iter()
                .map(|argument| type_from_expr(argument, variables))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        TypeExpr::Tuple { elements } => Ok(Type::app(
            "Tuple",
            elements
                .iter()
                .map(|element| type_from_expr(element, variables))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        TypeExpr::Record { fields } => Ok(Type::record(
            fields
                .iter()
                .map(|field| {
                    type_from_expr(&field.ty, variables).map(|ty| (field.name.clone(), ty))
                })
                .collect::<Result<Vec<_>, _>>()?,
        )),
        TypeExpr::Function {
            parameters,
            result,
            effects,
        } => {
            if effects.open_row.is_some() {
                return Err("open nested function effect row requires a custom scheme hook".into());
            }
            Ok(Type::arrow_with_effects(
                parameters
                    .iter()
                    .map(|parameter| type_from_expr(parameter, variables))
                    .collect::<Result<Vec<_>, _>>()?,
                type_from_expr(result, variables)?,
                (!effects.effects.is_empty()).then(|| effects.effects.clone()),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::typeck::driver::stdlib_surface::generated::v3_registrations;

    #[test]
    fn authored_statistics_entries_are_convertible() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        let authored = stdlib::v3::math_values_catalog_contract();
        let selected = authored
            .surfaces
            .iter()
            .filter(|entry| {
                matches!(
                    entry.canonical_path.as_str(),
                    "std.math.clamp"
                        | "std.math.correlation"
                        | "std.math.histogram"
                        | "std.math.linear_regression"
                        | "std.math.mean"
                        | "std.math.percentile"
                        | "std.math.quantiles"
                        | "std.math.rolling_average"
                        | "std.math.round_to"
                        | "std.math.truncate_to"
                        | "std.math.variance"
                        | "std.math.z_score"
                )
            })
            .map(|entry| entry.canonical_path.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        apply_entries(&mut env, &mut var_gen, |path| selected.contains(path))
            .expect("statistics entries convert");
        assert_eq!(selected.len(), 12);
        for path in selected {
            assert!(env.lookup(path).is_some(), "{path}");
        }
    }

    #[test]
    fn audited_scalar_math_subset_carries_no_alloc_summary() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_math(&mut env, &mut var_gen).expect("std.math entries");
        for name in [
            "std.math.clamp",
            "std.math.round_to",
            "std.math.truncate_to",
        ] {
            assert_eq!(
                env.lookup(name).expect(name).scheme.allocation_summary,
                reml_mir::MirAllocationSummary::NoAlloc,
                "{name}"
            );
        }
        assert_eq!(
            env.lookup("std.math.z_score")
                .expect("unselected math entry")
                .scheme
                .allocation_summary,
            reml_mir::MirAllocationSummary::Unknown
        );
    }

    #[test]
    fn unsupported_shared_type_fails_closed() {
        let expression = TypeExpr::primitive(PrimitiveType::Any);
        assert!(type_from_expr(&expression, &BTreeMap::new()).is_err());
    }

    #[test]
    fn text_family_hook_registers_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_text(&mut env, &mut var_gen).expect("std.text family hook");
        let contract = stdlib::v3::text_catalog_contract();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
                .count(),
            106
        );
        for surface in contract
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
        {
            assert!(
                env.lookup(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn encode_family_hook_registers_all_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_encode(&mut env, &mut var_gen).expect("std.encode family hook");
        let contract = stdlib::v3::encode_catalog_contract();
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
                .count(),
            52
        );
        for surface in contract
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
        {
            assert!(
                env.lookup(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn errors_family_hook_registers_37_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_errors(&mut env, &mut var_gen).expect("std.errors family hook");
        let contract = stdlib::v3::errors_catalog_contract();
        let values = contract
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 37);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn system_audit_family_hook_registers_eight_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_system_audit(&mut env, &mut var_gen)
            .expect("std.system audit family hook");
        let contract = stdlib::v3::system_audit_catalog_contract();
        let values = contract
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 8);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn system_config_family_hook_registers_14_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_system_config(&mut env, &mut var_gen)
            .expect("std.system config family hook");
        let contract = stdlib::v3::system_config_catalog_contract();
        let values = contract
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 14);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn system_cli_family_hook_registers_eleven_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_system_cli(&mut env, &mut var_gen)
            .expect("std.system CLI family hook");
        let contract = stdlib::v3::system_flags_catalog_contract();
        let values = contract
            .surfaces
            .into_iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.system.cli.")
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 11);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn system_runtime_family_hook_registers_27_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_system_runtime(&mut env, &mut var_gen)
            .expect("std.system runtime family hook");
        let contract = stdlib::v3::system_runtime_catalog_contract();
        let values = contract
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 27);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn system_inspect_family_hook_registers_three_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_system_inspect(&mut env, &mut var_gen)
            .expect("std.system inspect family hook");
        let contract = stdlib::v3::system_inspect_catalog_contract();
        assert_eq!(contract.execution.len(), 3);
        assert!(contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn tools_family_hook_registers_42_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_tools(&mut env, &mut var_gen).expect("std.tools family hook");
        let values = stdlib::v3::authored_contract()
            .surfaces
            .into_iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.tools.")
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 42);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn net_family_hook_registers_26_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_net(&mut env, &mut var_gen).expect("std.net family hook");
        let values = stdlib::v3::authored_contract()
            .surfaces
            .into_iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.net.")
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 26);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn interop_family_hook_registers_projected_values() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_interop(&mut env, &mut var_gen).expect("std.interop family hook");
        let values = stdlib::v3::authored_contract()
            .surfaces
            .into_iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.interop.")
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 50);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn platform_family_hook_registers_43_projected_entries() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_platform(&mut env, &mut var_gen).expect("std.platform family hook");
        let values = stdlib::v3::authored_contract()
            .surfaces
            .into_iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.platform.")
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 43);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn v3_binding_projection_matches_contract_consumer() {
        let contract = stdlib::v3::math_values_catalog_contract();
        let mut entries = contract
            .frontend
            .iter()
            .filter(|entry| entry.binding == stdlib::FrontendBinding::Generated)
            .collect::<Vec<_>>();
        entries.sort_by_key(|entry| &entry.surface_key);
        let selected = entries
            .iter()
            .map(|entry| entry.surface_key.as_str().trim_start_matches("value:"))
            .collect::<std::collections::BTreeSet<_>>();
        let v3 = v3_registrations()
            .filter(|(_, path, _, _, _)| selected.contains(path))
            .collect::<Vec<_>>();
        assert_eq!(v3.len(), entries.len());
        for ((_, path, signature_id, binding, phase), entry) in v3.iter().zip(entries.iter()) {
            assert_eq!(
                *path,
                entry.surface_key.as_str().trim_start_matches("value:")
            );
            assert_eq!(
                *signature_id,
                entry.signature.as_ref().expect("authored signature").id
            );
            assert_eq!(*binding, "generated");
            assert_eq!(*phase, "base_value", "{path}");
        }
    }

    #[test]
    fn io_v3_frontend_projection_registers_all_41_values_and_aliases() {
        let mut current = TypeEnv::new();
        let mut current_vars = TypeVarGen::default();
        apply_stdlib_contract_io(&mut current, &mut current_vars).expect("v3 io");
        let values = stdlib::v3::io_catalog_contract()
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 41);
        assert!(values
            .iter()
            .all(|surface| current.lookup(&surface.canonical_path).is_some()));
        assert_eq!(
            current
                .lookup_surface_metadata("println")
                .and_then(|metadata| metadata.canonical_name.as_deref()),
            Some("std.io.println")
        );
    }

    #[test]
    fn path_v3_frontend_projection_registers_exactly_23_values() {
        let mut current = TypeEnv::new();
        let mut current_vars = TypeVarGen::default();
        apply_stdlib_contract_path(&mut current, &mut current_vars).expect("v3 path");
        let values = stdlib::v3::path_catalog_contract()
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 23);
        assert!(values
            .iter()
            .all(|surface| current.lookup(&surface.canonical_path).is_some()));
        assert_eq!(
            current
                .lookup("std.path.NATIVE")
                .expect("NATIVE constant")
                .scheme
                .ty,
            Type::app("PathStyle", Vec::new())
        );
    }

    #[test]
    fn time_v3_frontend_projection_registers_nine_functions() {
        let mut env = TypeEnv::new();
        let mut vars = TypeVarGen::default();
        apply_stdlib_contract_time(&mut env, &mut vars).expect("v3 time");
        for surface in stdlib::v3::time_catalog_contract()
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
        {
            assert!(
                env.lookup(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn concurrency_v3_frontend_projection_registers_87_functions() {
        let mut env = TypeEnv::new();
        let mut vars = TypeVarGen::default();
        apply_stdlib_contract_concurrency(&mut env, &mut vars).expect("v3 concurrency");
        let values = stdlib::v3::authored_contract()
            .surfaces
            .into_iter()
            .filter(|surface| {
                surface.category == stdlib::StdlibCategory::Value
                    && surface.canonical_path.starts_with("std.concurrency.")
            })
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 87);
        assert!(values
            .iter()
            .all(|surface| env.lookup(&surface.canonical_path).is_some()));
    }

    #[test]
    fn db_v3_frontend_projection_registers_seven_functions() {
        let mut env = TypeEnv::new();
        let mut vars = TypeVarGen::default();
        apply_stdlib_contract_db(&mut env, &mut vars).expect("v3 db");
        let values = stdlib::v3::db_catalog_contract()
            .surfaces
            .into_iter()
            .filter(|surface| surface.category == stdlib::StdlibCategory::Value)
            .collect::<Vec<_>>();
        assert_eq!(values.len(), 7);
        for surface in values {
            assert!(
                env.lookup(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }
}
