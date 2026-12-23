//! Registers prelude and standard library value bindings.

use super::super::*;
use crate::typeck::env::{SurfaceMetadata, SurfaceRole, SurfaceVisibility};

mod concurrency;
mod concurrency_internal;
mod contract;
mod diagnostics_audit;
mod encode;
mod ffi;
mod flags_cli;
mod generator;
mod json;
mod net;
mod parse;
mod prelude;
mod resource;
mod span;
mod system_config;
mod system_process;
mod text;
mod tools;
mod unsafe_memory;

pub(in super::super) use concurrency::{
    apply_std_concurrency_actor_early, apply_std_concurrency_actor_late,
    apply_std_concurrency_stream, apply_std_concurrency_task_future,
    apply_std_concurrency_task_restart, apply_std_concurrency_task_scope,
    apply_std_concurrency_task_spawn,
};
pub(in super::super) use concurrency_internal::apply_async_internal_helpers;
pub(in super::super) use contract::{
    apply_official_archive_package_contract, apply_official_db_package_contract,
    apply_official_encode_package_contract, apply_official_locale_package_contract,
    apply_official_math_package_contract, apply_official_net_package_contract,
    apply_official_observe_package_contract, apply_official_parse_package_contract,
    apply_official_testing_package_contract, apply_official_text_package_contract,
    apply_official_time_package_contract, apply_profile_gpu_contract, apply_profile_gui_contract,
    apply_profile_audio_contract, apply_profile_host_contract, apply_profile_media_contract, apply_profile_net_contract,
    apply_profile_package_contract, apply_profile_platform_contract,
    apply_profile_service_contract, apply_profile_system_contract, apply_profile_web_contract,
    apply_stdlib_contract_all,
};
#[cfg(test)]
use contract::{apply_stdlib_contract_io, apply_stdlib_contract_path, apply_stdlib_contract_time};
pub(in super::super) use diagnostics_audit::{
    apply_std_system_audit, apply_std_system_diagnostics_emit,
};
pub(in super::super) use encode::{
    apply_std_encode_codecs, apply_std_encode_manifest, apply_std_encode_schema_build_quality,
    apply_std_encode_schema_diff_patch, apply_std_encode_schema_stats_advanced,
};
pub(in super::super) use generator::apply_prelude_generator_from_fn;
pub(in super::super) use json::apply_std_data_json;
pub(in super::super) use parse::{
    apply_std_parse_bytes, apply_std_parse_character_primitives, apply_std_parse_composition,
    apply_std_parse_config, apply_std_parse_control_recovery, apply_std_parse_cut_here,
    apply_std_parse_execution, apply_std_parse_identifier_security, apply_std_parse_layout,
    apply_std_parse_lexer_literals, apply_std_parse_parser_namespace_aliases,
    apply_std_parse_position_tokens, apply_std_parse_run_config, apply_std_parse_skip_many,
    apply_std_parse_token_wrappers, apply_std_parse_trivia,
};
pub(in super::super) use prelude::{
    apply_prelude_option_result_early, apply_prelude_parse_int, apply_prelude_result_late,
};
pub(in super::super) use resource::apply_internal_resource_limits;
pub(in super::super) use span::apply_std_parse_span_empty;
pub(in super::super) use system_config::{
    apply_std_system_config_profile, apply_std_system_config_runtime, apply_std_system_environment,
};
pub(in super::super) use text::{
    apply_text_base, apply_text_bytes, apply_text_char_slicing, apply_text_extensions,
};

pub(in super::super) fn apply_prelude_box_helpers(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let box_of = |ty| Type::app("Box", vec![ty]);

    let t = registry.next_type_var();
    registry.register_poly(
        "Box.of",
        vec![t],
        Type::arrow(vec![Type::var(t)], box_of(Type::var(t))),
    )?;

    let t = registry.next_type_var();
    registry.register_poly(
        "Box.unbox",
        vec![t],
        Type::arrow(vec![box_of(Type::var(t))], Type::var(t)),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in super::super) enum ValueRegistryError {
    CanonicalCollision { name: String },
}

pub(in super::super) struct ValueRegistryContext<'a> {
    env: &'a mut TypeEnv,
    var_gen: &'a mut TypeVarGen,
}

impl<'a> ValueRegistryContext<'a> {
    pub(in super::super) fn new(env: &'a mut TypeEnv, var_gen: &'a mut TypeVarGen) -> Self {
        Self { env, var_gen }
    }

    fn register(&mut self, identity: &str, scheme: Scheme) -> Result<(), ValueRegistryError> {
        let spelling = if identity.starts_with("std.") {
            reml_contracts::stdlib::v3::source_spelling(identity)
        } else {
            std::borrow::Cow::Borrowed(identity)
        };
        let canonical = spelling.as_ref();
        if self.env.lookup(canonical).is_some() {
            return Err(ValueRegistryError::CanonicalCollision {
                name: canonical.to_string(),
            });
        }
        let (role, visibility) = if canonical.starts_with("std.") {
            (SurfaceRole::CanonicalPublic, SurfaceVisibility::Public)
        } else if Self::is_prelude_builtin(canonical) {
            (SurfaceRole::PreludeBuiltin, SurfaceVisibility::Prelude)
        } else {
            (SurfaceRole::InternalHelper, SurfaceVisibility::Internal)
        };
        let mut metadata = SurfaceMetadata::stdlib(
            Self::owner_namespace(canonical),
            role,
            visibility,
            Some(canonical),
        );
        if canonical != identity {
            if self.env.lookup(identity).is_some() {
                return Err(ValueRegistryError::CanonicalCollision {
                    name: identity.to_string(),
                });
            }
            metadata.api_identity_path = Some(identity.to_string());
            let mut compatibility = metadata.clone();
            compatibility.role = SurfaceRole::CompatibilityAlias;
            self.env
                .insert_with_surface(identity, scheme.clone(), compatibility);
        }
        self.env.insert_with_surface(canonical, scheme, metadata);
        Ok(())
    }

    /// Registers a public canonical surface provided by a resolved package artifact.
    ///
    /// The ordinary register path treats non-stdlib names as internal helpers. After package
    /// activation, use this entry point to declare ownership of the package namespace explicitly.
    fn register_package_public(
        &mut self,
        canonical: &str,
        owner_namespace: &str,
        scheme: Scheme,
    ) -> Result<(), ValueRegistryError> {
        self.register_package_public_name(canonical, canonical, owner_namespace, scheme)
    }

    fn register_package_public_name(
        &mut self,
        name: &str,
        canonical: &str,
        owner_namespace: &str,
        scheme: Scheme,
    ) -> Result<(), ValueRegistryError> {
        if self.env.lookup(name).is_some() {
            return Err(ValueRegistryError::CanonicalCollision {
                name: name.to_string(),
            });
        }
        let mut metadata = SurfaceMetadata::stdlib(
            owner_namespace,
            SurfaceRole::CanonicalPublic,
            SurfaceVisibility::Public,
            Some(canonical),
        );
        if name != canonical {
            metadata.api_identity_path = Some(canonical.to_string());
        }
        self.env.insert_with_surface(name, scheme, metadata);
        Ok(())
    }

    /// Keeps a typed binding for compiler and runtime use and hides it from source code.
    fn register_internal(
        &mut self,
        canonical: &str,
        scheme: Scheme,
    ) -> Result<(), ValueRegistryError> {
        if self.env.lookup(canonical).is_some() {
            return Err(ValueRegistryError::CanonicalCollision {
                name: canonical.to_string(),
            });
        }
        self.env.insert_with_surface(
            canonical,
            scheme,
            SurfaceMetadata::stdlib(
                Self::owner_namespace(canonical),
                SurfaceRole::InternalHelper,
                SurfaceVisibility::Internal,
                Some(canonical),
            ),
        );
        Ok(())
    }

    fn register_prelude_alias(
        &mut self,
        alias: &str,
        canonical: &str,
        scheme: Scheme,
    ) -> Result<(), ValueRegistryError> {
        if self.env.lookup(alias).is_some() {
            return Err(ValueRegistryError::CanonicalCollision {
                name: alias.to_string(),
            });
        }
        self.env.insert_with_surface(
            alias,
            scheme,
            SurfaceMetadata::stdlib(
                "language.prelude",
                SurfaceRole::PreludeBuiltin,
                SurfaceVisibility::Prelude,
                Some(canonical),
            ),
        );
        Ok(())
    }

    fn owner_namespace(name: &str) -> String {
        if name.starts_with("std.") {
            let mut segments = name.split('.').collect::<Vec<_>>();
            if segments.len() > 2 {
                segments.pop();
            }
            segments.join(".")
        } else if Self::is_prelude_builtin(name) {
            "language.prelude".to_string()
        } else {
            "frontend.stdlib.unowned".to_string()
        }
    }

    fn is_prelude_builtin(name: &str) -> bool {
        matches!(
            name,
            "println" | "parse_int" | "embedded_dsl" | "panic" | "assert" | "argv"
        ) || matches!(
            name.split_once('.'),
            Some(("Option" | "Result" | "Box" | "Generator", _))
        ) || matches!(
            name.split_once("::"),
            Some(("ContextBridge" | "EmbeddedMode", _))
        )
    }

    fn next_type_var(&mut self) -> TypeVariable {
        self.var_gen.next_type_var()
    }

    fn register_poly(
        &mut self,
        canonical: &str,
        quantifiers: Vec<TypeVariable>,
        ty: Type,
    ) -> Result<(), ValueRegistryError> {
        self.register(
            canonical,
            Scheme {
                unresolved_effects: false,
                future_contract: Default::default(),
                factory_layout_types: Vec::new(),
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                quantifiers,
                constraints: IndexMap::new(),
                trait_obligations: Vec::new(),
                effects: BTreeSet::new(),
                ty,
            },
        )
    }

    fn register_poly_prelude_alias(
        &mut self,
        alias: &str,
        canonical: &str,
        quantifiers: Vec<TypeVariable>,
        ty: Type,
    ) -> Result<(), ValueRegistryError> {
        self.register_prelude_alias(
            alias,
            canonical,
            Scheme {
                unresolved_effects: false,
                future_contract: Default::default(),
                factory_layout_types: Vec::new(),
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                quantifiers,
                constraints: IndexMap::new(),
                trait_obligations: Vec::new(),
                effects: BTreeSet::new(),
                ty,
            },
        )
    }

    fn register_poly_public_alias(
        &mut self,
        alias: &str,
        canonical: &str,
        quantifiers: Vec<TypeVariable>,
        ty: Type,
    ) -> Result<(), ValueRegistryError> {
        self.register_public_alias(
            alias,
            canonical,
            Scheme {
                unresolved_effects: false,
                future_contract: Default::default(),
                factory_layout_types: Vec::new(),
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                quantifiers,
                constraints: IndexMap::new(),
                trait_obligations: Vec::new(),
                effects: BTreeSet::new(),
                ty,
            },
        )
    }

    fn register_poly_public_alias_with_effects(
        &mut self,
        alias: &str,
        canonical: &str,
        quantifiers: Vec<TypeVariable>,
        ty: Type,
        effects: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<(), ValueRegistryError> {
        self.register_public_alias(
            alias,
            canonical,
            Scheme {
                unresolved_effects: false,
                future_contract: Default::default(),
                factory_layout_types: Vec::new(),
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                quantifiers,
                constraints: IndexMap::new(),
                trait_obligations: Vec::new(),
                effects: effects.into_iter().map(Into::into).collect(),
                ty,
            },
        )
    }

    fn register_public_alias(
        &mut self,
        alias: &str,
        canonical: &str,
        scheme: Scheme,
    ) -> Result<(), ValueRegistryError> {
        if self.env.lookup(alias).is_some() {
            return Err(ValueRegistryError::CanonicalCollision {
                name: alias.to_string(),
            });
        }
        let mut metadata = SurfaceMetadata::stdlib(
            Self::owner_namespace(canonical),
            SurfaceRole::CompatibilityAlias,
            SurfaceVisibility::Public,
            Some(canonical),
        );
        metadata.api_identity_path = self
            .env
            .lookup_surface_metadata(canonical)
            .and_then(|target| target.api_identity_path.clone());
        self.env.insert_with_surface(alias, scheme, metadata);
        Ok(())
    }

    /// Publishes a compatibility entry point with signature or ABI translation while keeping its original physical lowering ID.
    ///
    /// The compatibility catalog records the logical destination. Retain the source identity
    /// in the canonical lowering metadata so MIR cannot connect the source ABI to a target
    /// symbol expecting a different ABI.
    fn register_public_compatibility_adapter(
        &mut self,
        source: &str,
        scheme: Scheme,
    ) -> Result<(), ValueRegistryError> {
        if self.env.lookup(source).is_some() {
            return Err(ValueRegistryError::CanonicalCollision {
                name: source.to_string(),
            });
        }
        self.env.insert_with_surface(
            source,
            scheme,
            SurfaceMetadata::stdlib(
                Self::owner_namespace(source),
                SurfaceRole::CompatibilityAlias,
                SurfaceVisibility::Public,
                Some(source),
            ),
        );
        Ok(())
    }

    fn register_poly_with_effects(
        &mut self,
        canonical: &str,
        quantifiers: Vec<TypeVariable>,
        ty: Type,
        effects: impl IntoIterator<Item = impl Into<String>>,
    ) -> Result<(), ValueRegistryError> {
        self.register(
            canonical,
            Scheme {
                unresolved_effects: false,
                future_contract: Default::default(),
                factory_layout_types: Vec::new(),
                allocation_summary: reml_mir::MirAllocationSummary::Unknown,
                quantifiers,
                constraints: IndexMap::new(),
                trait_obligations: Vec::new(),
                effects: effects.into_iter().map(Into::into).collect(),
                ty,
            },
        )
    }
}

pub(in super::super) fn apply_std_errors_base(
    _env: &mut TypeEnv,
    _var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    Ok(())
}

pub(in super::super) fn apply_std_errors_diagnostic(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let diagnostic_ty = Type::app("Diagnostic", Vec::new());

    let error_ty = registry.next_type_var();
    let into_diagnostic = registry
        .env
        .trait_identity("IntoDiagnostic")
        .cloned()
        .unwrap_or_else(|| TraitIdentity::local("std.errors", "IntoDiagnostic"));
    let from_error_scheme = Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![error_ty],
        constraints: IndexMap::from([("IntoDiagnostic".into(), Type::var(error_ty))]),
        trait_obligations: vec![TraitObligation {
            trait_identity: into_diagnostic,
            target_ty: Type::var(error_ty),
            arguments: vec![Type::var(error_ty)],
            associated_types: Default::default(),
            span: Span::new(0, 0),
        }],
        effects: BTreeSet::new(),
        ty: Type::arrow(vec![Type::var(error_ty)], diagnostic_ty.clone()),
    };
    registry.register(
        "std.errors.diagnostic.from_error",
        from_error_scheme.clone(),
    )?;
    registry.register_public_alias(
        "std.errors.diagnostic.from_str",
        "std.errors.diagnostic.from_error",
        from_error_scheme,
    )?;
    Ok(())
}

pub(in super::super) fn apply_std_io_public_boundaries(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let io_error = Type::app("IoError", Vec::new());
    let result_of = |ok| Type::app("Result", vec![ok, io_error.clone()]);

    let reader = registry.next_type_var();
    let writer = registry.next_type_var();
    let reader_trait = registry
        .env
        .trait_identity("Reader")
        .cloned()
        .unwrap_or_else(|| TraitIdentity::local("std.io", "Reader"));
    let writer_trait = registry
        .env
        .trait_identity("Writer")
        .cloned()
        .unwrap_or_else(|| TraitIdentity::local("std.io", "Writer"));
    let boundary_effects = BTreeSet::from(["io".into(), "io.blocking".into()]);
    let buffered_scheme = Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![reader],
        constraints: IndexMap::from([("Reader".into(), Type::var(reader))]),
        trait_obligations: vec![TraitObligation {
            trait_identity: reader_trait.clone(),
            target_ty: Type::var(reader),
            arguments: Vec::new(),
            associated_types: Default::default(),
            span: Span::new(0, 0),
        }],
        effects: BTreeSet::new(),
        ty: Type::arrow(
            vec![Type::var(reader), Type::builtin(BuiltinType::Int)],
            Type::app(
                "Result",
                vec![
                    Type::app("BufferedReader", vec![Type::var(reader)]),
                    Type::record([
                        ("cause".into(), Type::app("IoError", vec![])),
                        ("reader".into(), Type::var(reader)),
                    ]),
                ],
            ),
        ),
    };
    registry.register("std.io.buffered", buffered_scheme)?;

    let line_reader = registry.next_type_var();
    let read_line_scheme = Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![line_reader],
        constraints: IndexMap::from([("Reader".into(), Type::var(line_reader))]),
        trait_obligations: vec![TraitObligation {
            trait_identity: reader_trait.clone(),
            target_ty: Type::var(line_reader),
            arguments: Vec::new(),
            associated_types: Default::default(),
            span: Span::new(0, 0),
        }],
        effects: BTreeSet::from([
            "io".into(),
            "io.blocking".into(),
            "read".into(),
            "write".into(),
            "panic".into(),
        ]),
        ty: Type::arrow(
            vec![Type::app("BufferedReader", vec![Type::var(line_reader)])],
            result_of(Type::app("Option", vec![Type::builtin(BuiltinType::Str)])),
        ),
    };
    registry.register("std.io.read_line", read_line_scheme)?;

    let stream_effects = BTreeSet::from(["io".into(), "write".into()]);
    for (path, is_reader) in [
        ("std.io.stream.flush", false),
        ("std.io.stream.read", true),
        ("std.io.stream.read_exact", true),
        ("std.io.stream.write", false),
        ("std.io.stream.write_all", false),
    ] {
        let resource = registry.next_type_var();
        let resource_ty = Type::var(resource);
        let (trait_name, trait_identity) = if is_reader {
            ("Reader", reader_trait.clone())
        } else {
            ("Writer", writer_trait.clone())
        };
        let mut parameters = vec![resource_ty.clone()];
        let result = match path {
            "std.io.stream.flush" => Type::builtin(BuiltinType::Unit),
            "std.io.stream.read" | "std.io.stream.read_exact" => {
                parameters.push(Type::builtin(BuiltinType::UInt));
                Type::builtin(BuiltinType::Bytes)
            }
            "std.io.stream.write" => {
                parameters.push(Type::builtin(BuiltinType::Bytes));
                Type::builtin(BuiltinType::UInt)
            }
            "std.io.stream.write_all" => {
                parameters.push(Type::builtin(BuiltinType::Bytes));
                Type::builtin(BuiltinType::Unit)
            }
            _ => unreachable!("fixed stream boundary"),
        };
        let scheme = Scheme {
            unresolved_effects: false,
            future_contract: Default::default(),
            factory_layout_types: Vec::new(),
            allocation_summary: reml_mir::MirAllocationSummary::MayAlloc,
            quantifiers: vec![resource],
            constraints: IndexMap::from([(trait_name.into(), resource_ty.clone())]),
            trait_obligations: vec![TraitObligation {
                trait_identity,
                target_ty: resource_ty,
                arguments: Vec::new(),
                associated_types: Default::default(),
                span: Span::new(0, 0),
            }],
            effects: if path == "std.io.stream.read" {
                stream_effects
                    .iter()
                    .cloned()
                    .chain(["read".into(), "panic".into()])
                    .collect()
            } else {
                stream_effects.clone()
            },
            ty: Type::arrow(parameters, result_of(result)),
        };
        registry.register(path, scheme)?;
    }

    let copy_scheme = Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![reader, writer],
        constraints: IndexMap::from([
            ("Reader".into(), Type::var(reader)),
            ("Writer".into(), Type::var(writer)),
        ]),
        trait_obligations: vec![
            TraitObligation {
                trait_identity: reader_trait.clone(),
                target_ty: Type::var(reader),
                arguments: Vec::new(),
                associated_types: Default::default(),
                span: Span::new(0, 0),
            },
            TraitObligation {
                trait_identity: writer_trait.clone(),
                target_ty: Type::var(writer),
                arguments: Vec::new(),
                associated_types: Default::default(),
                span: Span::new(0, 0),
            },
        ],
        effects: boundary_effects.clone(),
        ty: Type::arrow(
            vec![Type::var(reader), Type::var(writer)],
            result_of(Type::builtin(BuiltinType::UInt)),
        ),
    };
    registry.register("std.io.stream.copy", copy_scheme)?;

    let close_resource = registry.next_type_var();
    let close_trait = registry
        .env
        .trait_identity("Close")
        .cloned()
        .unwrap_or_else(|| TraitIdentity::local("std.io", "Close"));
    let close_scheme = Scheme {
        unresolved_effects: false,
        future_contract: Default::default(),
        factory_layout_types: Vec::new(),
        allocation_summary: reml_mir::MirAllocationSummary::Unknown,
        quantifiers: vec![close_resource],
        constraints: IndexMap::from([("Close".into(), Type::var(close_resource))]),
        trait_obligations: vec![TraitObligation {
            trait_identity: close_trait,
            target_ty: Type::var(close_resource),
            arguments: Vec::new(),
            associated_types: Default::default(),
            span: Span::new(0, 0),
        }],
        effects: BTreeSet::from(["io".into()]),
        ty: Type::arrow(
            vec![Type::var(close_resource)],
            result_of(Type::builtin(BuiltinType::Unit)),
        ),
    };
    registry.register("std.io.stream.close", close_scheme)?;

    let metadata_scheme = Scheme::simple(Type::arrow(
        vec![Type::app("Path", Vec::new())],
        result_of(Type::app("FileMetadata", Vec::new())),
    ))
    .with_effects(boundary_effects.clone());
    registry.register("std.io.fs.metadata", metadata_scheme)?;

    let remove_scheme = Scheme::simple(Type::arrow(
        vec![Type::app("Path", Vec::new())],
        result_of(Type::builtin(BuiltinType::Unit)),
    ))
    .with_effects(boundary_effects);
    registry.register("std.io.fs.remove", remove_scheme)
}

pub(in super::super) fn apply_std_path_public_boundaries(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let path = Type::app("Path", Vec::new());
    let path_buf = Type::app("PathBuf", Vec::new());
    let path_style = Type::app("PathStyle", Vec::new());
    let path_error = Type::app("PathError", Vec::new());
    let str_ty = Type::builtin(BuiltinType::Str);
    let result_of = |ok| Type::app("Result", vec![ok, path_error.clone()]);

    let is_absolute = Scheme::simple(Type::arrow(
        vec![path.clone()],
        Type::builtin(BuiltinType::Bool),
    ));
    registry.register("std.path.is_absolute", is_absolute)?;
    registry.register_public_compatibility_adapter(
        "std.path.is_absolute_str",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), path_style.clone()],
            Type::builtin(BuiltinType::Bool),
        )),
    )?;

    let normalize_lexically = Scheme::simple(Type::arrow(
        vec![path],
        result_of(Type::app("Path", Vec::new())),
    ));
    registry.register("std.path.normalize_lexically", normalize_lexically)?;
    registry.register_public_compatibility_adapter(
        "std.path.normalize",
        Scheme::simple(Type::arrow(vec![path_buf.clone()], path_buf)),
    )?;
    registry.register_public_compatibility_adapter(
        "std.path.normalize_path_str",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), path_style],
            result_of(str_ty),
        )),
    )
}

pub(in super::super) fn apply_std_system_runtime_platform_bridge(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let unit = Type::builtin(BuiltinType::Unit);
    let set_of = |ty| Type::app("Set", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let platform_info_ty = Type::app("PlatformInfo", Vec::new());
    let runtime_capability_ty = Type::app("RuntimeCapability", Vec::new());
    let target_capability_ty = Type::app("TargetCapability", Vec::new());
    let capability_id_ty = Type::app("CapabilityId", Vec::new());
    let capability_handle_ty = Type::app("CapabilityHandle", Vec::new());
    let capability_error_ty = Type::app("CapabilityError", Vec::new());
    let stage_requirement_ty = Type::app("StageRequirement", Vec::new());
    let requirement_set_ty = Type::app("CapabilityRequirementSet", Vec::new());
    let bridge_descriptor_ty = Type::app("RuntimeBridgeDescriptor", Vec::new());
    let bridge_id_ty = Type::app("RuntimeBridgeId", Vec::new());
    let bridge_handle_ty = Type::app("RuntimeBridgeHandle", Vec::new());
    let bridge_error_ty = Type::app("RuntimeBridgeError", Vec::new());
    let bytes_ty = Type::builtin(BuiltinType::Bytes);
    let plugin_invoke_error_ty = Type::app("PluginInvokeError", Vec::new());

    for (canonical, result) in [
        ("std.system.runtime.platform_info", platform_info_ty.clone()),
        (
            "std.system.runtime.platform_features",
            set_of(str_ty.clone()),
        ),
        (
            "std.system.runtime.platform_capabilities",
            set_of(runtime_capability_ty.clone()),
        ),
        (
            "std.system.runtime.runtime_capabilities",
            set_of(runtime_capability_ty.clone()),
        ),
        (
            "std.system.runtime.target_capabilities",
            set_of(target_capability_ty.clone()),
        ),
        (
            "std.system.runtime.platform_variant",
            option_of(str_ty.clone()),
        ),
    ] {
        registry.register(canonical, Scheme::simple(Type::arrow(Vec::new(), result)))?;
    }
    registry.register(
        "std.system.runtime.has_capability",
        Scheme::simple(Type::arrow(vec![runtime_capability_ty], bool_ty.clone())),
    )?;
    registry.register(
        "std.system.runtime.has_target_capability",
        Scheme::simple(Type::arrow(vec![target_capability_ty.clone()], bool_ty)),
    )?;
    registry.register(
        "std.system.runtime.capability_name",
        Scheme::simple(Type::arrow(vec![target_capability_ty], str_ty.clone())),
    )?;
    registry.register_internal(
        "std.system.runtime.family_tag",
        Scheme::simple(Type::arrow(vec![platform_info_ty], str_ty.clone())),
    )?;
    registry.register_internal(
        "std.system.runtime.verify_capability",
        Scheme::simple(Type::arrow(
            vec![capability_id_ty.clone()],
            result_of(capability_handle_ty.clone(), capability_error_ty.clone()),
        )),
    )?;
    registry.register_internal(
        "std.system.runtime.verify_capability_stage",
        Scheme::simple(Type::arrow(
            vec![capability_id_ty, stage_requirement_ty],
            result_of(capability_handle_ty, capability_error_ty.clone()),
        )),
    )?;
    registry.register_internal(
        "std.system.runtime.verify_requirement_set",
        Scheme::simple(Type::arrow(
            vec![requirement_set_ty],
            result_of(unit.clone(), capability_error_ty),
        )),
    )?;
    registry.register_internal(
        "std.system.runtime.register_bridge",
        Scheme::simple(Type::arrow(
            vec![bridge_descriptor_ty.clone()],
            result_of(unit, bridge_error_ty.clone()),
        )),
    )?;
    registry.register(
        "std.system.runtime.describe_bridge",
        Scheme::simple(Type::arrow(
            vec![bridge_id_ty.clone()],
            option_of(bridge_descriptor_ty),
        )),
    )?;
    registry.register_internal(
        "std.system.runtime.acquire_bridge",
        Scheme::simple(Type::arrow(
            vec![bridge_id_ty],
            result_of(bridge_handle_ty, bridge_error_ty),
        )),
    )?;
    let canonical = "std.system.runtime.plugin.invoke";
    let scheme = Scheme::simple(Type::arrow(
        vec![str_ty.clone(), str_ty, bytes_ty.clone()],
        result_of(bytes_ty, plugin_invoke_error_ty),
    ));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias("std.system.runtime.Plugin.invoke", canonical, scheme)
}

pub(in super::super) fn apply_std_system_runtime_execution_scope(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let list_of = |ty| Type::app("List", vec![ty]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let execution_plan_ty = Type::app("ExecutionPlan", Vec::new());
    let resource_limit_set_ty = Type::app("ResourceLimitSet", Vec::new());
    let scope_ty = Type::app("ExecutionMetricsScope", Vec::new());
    let capability_error_ty = Type::app("CapabilityError", Vec::new());

    registry.register_internal(
        "std.system.runtime.execution_scope",
        Scheme::simple(Type::arrow(
            vec![
                str_ty.clone(),
                str_ty.clone(),
                list_of(str_ty.clone()),
                option_of(execution_plan_ty),
                option_of(resource_limit_set_ty),
            ],
            result_of(scope_ty.clone(), capability_error_ty),
        )),
    )
}

pub(in super::super) fn apply_std_system_inspect(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let list_of = |ty| Type::app("List", vec![ty]);
    let scope_ty = Type::app("ExecutionMetricsScope", Vec::new());
    let canonical = "std.system.inspect.execution_metrics_scope.sub_scope";
    let scheme = Scheme::simple(Type::arrow(
        vec![scope_ty.clone(), list_of(str_ty)],
        scope_ty.clone(),
    ));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias(
        "std.system.inspect.ExecutionMetricsScope.sub_scope",
        canonical,
        scheme,
    )?;
    let canonical = "std.system.inspect.execution_metrics_scope.registry";
    let scheme = Scheme::simple(Type::arrow(
        vec![scope_ty.clone()],
        Type::app("MetricsRegistry", Vec::new()),
    ));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias(
        "std.system.inspect.ExecutionMetricsScope.registry",
        canonical,
        scheme,
    )?;
    let canonical = "std.system.inspect.execution_metrics_scope.resolved_limits";
    let scheme = Scheme::simple(Type::arrow(
        vec![scope_ty],
        Type::app("ResourceLimitDigest", Vec::new()),
    ));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias(
        "std.system.inspect.ExecutionMetricsScope.resolved_limits",
        canonical,
        scheme,
    )
}

pub(in super::super) fn apply_std_system_runtime_accessors(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    for (canonical, result) in [
        (
            "std.system.runtime.get_capability_registry",
            Type::app("CapabilityRegistry", Vec::new()),
        ),
        (
            "std.system.runtime.get_default_scheduler",
            Type::app("SchedulerHandle", Vec::new()),
        ),
    ] {
        registry.register_internal(canonical, Scheme::simple(Type::arrow(Vec::new(), result)))?;
    }
    Ok(())
}

pub(in super::super) fn apply_std_text_grapheme(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let canonical = "std.text.unicode.grapheme.graphemes";
    let scheme = Scheme::simple(Type::arrow(
        vec![str_ty.clone()],
        Type::app("GraphemeSeq", Vec::new()),
    ));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias("std.text.unicode.Grapheme.graphemes", canonical, scheme)?;
    let canonical = "std.text.unicode.grapheme.display_width";
    let int_ty = Type::builtin(BuiltinType::Int);
    let scheme = Scheme::simple(Type::arrow(vec![str_ty.clone()], int_ty.clone()));
    registry.register(canonical, scheme.clone())?;
    registry.register_public_alias("std.text.unicode.Grapheme.display_width", canonical, scheme)?;
    registry.register_poly_with_effects(
        "std.text.unicode.grapheme.slice_by_grapheme",
        Vec::new(),
        Type::arrow(
            vec![str_ty.clone(), int_ty.clone(), int_ty],
            Type::app(
                "Result",
                vec![str_ty, Type::app("UnicodeError", Vec::new())],
            ),
        ),
        ["mem", "unicode"],
    )
}

pub(in super::super) fn apply_std_text_pretty_doc(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let unit = Type::builtin(BuiltinType::Unit);
    let doc = Type::app("Doc", Vec::new());
    let cst_printer = Type::app("CstPrinter", Vec::new());
    let cst_node = Type::app("CstNode", Vec::new());
    let page = Type::app("DocPage", Vec::new());
    let error = Type::app("DocError", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let specs = [
        (
            "std.text.log_grapheme_stats",
            vec![str_ty.clone()],
            result_of(
                Type::app("GraphemeStats", Vec::new()),
                Type::app("UnicodeError", Vec::new()),
            ),
        ),
        ("std.text.pretty.text", vec![str_ty.clone()], doc.clone()),
        ("std.text.pretty.line", vec![], doc.clone()),
        ("std.text.pretty.softline", vec![], doc.clone()),
        ("std.text.pretty.group", vec![doc.clone()], doc.clone()),
        (
            "std.text.pretty.nest",
            vec![int_ty.clone(), doc.clone()],
            doc.clone(),
        ),
        (
            "std.text.pretty.concat",
            vec![doc.clone(), doc.clone()],
            doc.clone(),
        ),
        (
            "std.text.pretty.render",
            vec![doc.clone(), int_ty],
            str_ty.clone(),
        ),
        ("std.text.pretty.cst_printer", vec![], cst_printer.clone()),
        ("std.text.pretty.cst_doc", vec![cst_printer, cst_node], doc),
        (
            "std.text.doc.extract",
            vec![str_ty.clone()],
            result_of(page.clone(), error.clone()),
        ),
        (
            "std.text.doc.render_markdown",
            vec![page.clone()],
            str_ty.clone(),
        ),
        ("std.text.doc.render_html", vec![page.clone()], str_ty),
        (
            "std.text.doc.run_doctest",
            vec![page],
            result_of(unit, error),
        ),
    ];
    for (canonical, parameters, result) in specs {
        if matches!(
            canonical,
            "std.platform.mac.cocoa.foundation.nsstring_utf16_len"
                | "std.platform.posix.process.kill"
                | "std.platform.posix.process.spawn_handle"
                | "std.platform.system.env.remove_env"
                | "std.platform.system.env.platform_info"
                | "std.platform.system.env.has_capability"
        ) {
            continue;
        }
        registry.register(canonical, Scheme::simple(Type::arrow(parameters, result)))?;
    }
    Ok(())
}

pub(in super::super) fn apply_std_text_unicode(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let error = Type::app("UnicodeError", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    registry.register(
        "std.text.unicode.prepare_identifier",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone()],
            result_of(str_ty.clone(), error.clone()),
        ))
        .with_effects(["mem", "unicode"]),
    )?;
    registry.register(
        "std.text.unicode.normalize",
        Scheme::simple(Type::arrow(
            vec![str_ty.clone(), Type::app("NormalizationForm", Vec::new())],
            result_of(str_ty, error),
        ))
        .with_effects(["mem", "unicode"]),
    )
}

pub(in super::super) fn apply_std_platform_scalar(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    const GENERATED_PLATFORM_VALUES: &[&str] = &[
        "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
        "std.platform.posix.process.spawn_handle",
        "std.platform.posix.process.kill",
        "std.platform.system.env.remove_env",
        "std.platform.system.env.platform_info",
        "std.platform.system.env.has_capability",
        "std.platform.system.env.set_env",
    ];
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let str_ty = Type::builtin(BuiltinType::Str);
    let int_ty = Type::builtin(BuiltinType::Int);
    let bool_ty = Type::builtin(BuiltinType::Bool);
    let unit = Type::builtin(BuiltinType::Unit);
    let env_error = Type::app("EnvError", Vec::new());
    let path = Type::app("Path", Vec::new());
    let process_handle = Type::app("ProcessHandle", Vec::new());
    let result_of = |ok, err| Type::app("Result", vec![ok, err]);
    let option_of = |ty| Type::app("Option", vec![ty]);
    let specs = [
        (
            "std.platform.system.env.get_env",
            vec![str_ty.clone()],
            result_of(option_of(str_ty.clone()), env_error.clone()),
        ),
        (
            "std.platform.mac.cocoa.foundation.nsstring_utf16_len",
            vec![str_ty.clone()],
            int_ty.clone(),
        ),
        (
            "std.platform.posix.process.spawn",
            vec![str_ty.clone()],
            int_ty.clone(),
        ),
        (
            "std.platform.posix.process.spawn_handle",
            vec![str_ty.clone(), Type::app("List", vec![str_ty.clone()])],
            process_handle.clone(),
        ),
        (
            "std.platform.posix.process.wait",
            vec![process_handle.clone()],
            int_ty.clone(),
        ),
        (
            "std.platform.posix.process.kill",
            vec![process_handle],
            int_ty,
        ),
        (
            "std.platform.system.env.set_env",
            vec![str_ty.clone(), str_ty.clone()],
            result_of(unit.clone(), env_error.clone()),
        ),
        (
            "std.platform.system.env.remove_env",
            vec![str_ty.clone()],
            result_of(unit, env_error.clone()),
        ),
        (
            "std.platform.system.env.get_temp_dir",
            vec![],
            result_of(path.clone(), env_error.clone()),
        ),
        (
            "std.platform.system.env.cache_dir",
            vec![str_ty.clone()],
            result_of(path.clone(), env_error.clone()),
        ),
        (
            "std.platform.system.env.config_dir",
            vec![str_ty],
            result_of(path, env_error),
        ),
        (
            "std.platform.system.env.platform_info",
            vec![],
            Type::app("PlatformInfo", Vec::new()),
        ),
        (
            "std.platform.system.env.has_capability",
            vec![Type::app("CapabilityId", Vec::new())],
            bool_ty,
        ),
    ];
    for (canonical, parameters, result) in specs {
        if GENERATED_PLATFORM_VALUES.contains(&canonical) {
            continue;
        }
        registry.register(canonical, Scheme::simple(Type::arrow(parameters, result)))?;
    }
    Ok(())
}

pub(in super::super) fn apply_std_parse_early_core(
    env: &mut TypeEnv,
    var_gen: &mut TypeVarGen,
) -> Result<(), ValueRegistryError> {
    let mut registry = ValueRegistryContext::new(env, var_gen);
    let unit = Type::builtin(BuiltinType::Unit);
    let str_ty = Type::builtin(BuiltinType::Str);
    let char_ty = Type::builtin(BuiltinType::Char);
    let parser_of = |ty| Type::app("Parser", vec![ty]);
    let list_of = |ty| Type::app("List", vec![ty]);
    let tuple_of = |a, b| Type::app("Tuple", vec![a, b]);
    let t = registry.next_type_var();
    registry.register_poly(
        "std.parse.ok",
        vec![t],
        Type::arrow(vec![Type::var(t)], parser_of(Type::var(t))),
    )?;
    registry.register(
        "std.parse.space",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(unit.clone()))),
    )?;
    let t = registry.next_type_var();
    registry.register_poly(
        "std.parse.fail",
        vec![t],
        Type::arrow(vec![str_ty.clone()], parser_of(Type::var(t))),
    )?;
    let t = registry.next_type_var();
    registry.register_poly(
        "std.parse.fail_with_expectations",
        vec![t],
        Type::arrow(
            vec![str_ty.clone(), list_of(str_ty.clone()), str_ty.clone()],
            parser_of(Type::var(t)),
        ),
    )?;
    let t = registry.next_type_var();
    registry.register_poly(
        "std.parse.fail_error",
        vec![t],
        Type::arrow(
            vec![Type::app("ParseError", Vec::new())],
            parser_of(Type::var(t)),
        ),
    )?;
    registry.register(
        "std.parse.eof",
        Scheme::simple(Type::arrow(Vec::new(), parser_of(unit))),
    )?;

    for (canonical, reversed) in [
        ("std.parse.rule", false),
        ("std.parse.rule_with", true),
        ("std.parse.label", false),
        ("std.parse.label_with", true),
    ] {
        let t = registry.next_type_var();
        let parameters = if reversed {
            vec![parser_of(Type::var(t)), str_ty.clone()]
        } else {
            vec![str_ty.clone(), parser_of(Type::var(t))]
        };
        registry.register_poly(
            canonical,
            vec![t],
            Type::arrow(parameters, parser_of(Type::var(t))),
        )?;
    }
    for canonical in ["std.parse.then", "std.parse.then_with"] {
        let a = registry.next_type_var();
        let b = registry.next_type_var();
        let ty = Type::arrow(
            vec![parser_of(Type::var(a)), parser_of(Type::var(b))],
            parser_of(tuple_of(Type::var(a), Type::var(b))),
        );
        registry.register_poly(canonical, vec![a, b], ty.clone())?;
        if canonical == "std.parse.then" {
            registry.register_poly_public_alias("std.parse.then_", canonical, vec![a, b], ty)?;
        }
    }
    let a = registry.next_type_var();
    let b = registry.next_type_var();
    registry.register_poly(
        "std.parse.and_then",
        vec![a, b],
        Type::arrow(
            vec![
                parser_of(Type::var(a)),
                Type::arrow(vec![Type::var(a)], parser_of(Type::var(b))),
            ],
            parser_of(Type::var(b)),
        ),
    )?;
    for canonical in ["std.parse.or", "std.parse.or_with"] {
        let a = registry.next_type_var();
        registry.register_poly(
            canonical,
            vec![a],
            Type::arrow(
                vec![parser_of(Type::var(a)), parser_of(Type::var(a))],
                parser_of(Type::var(a)),
            ),
        )?;
    }
    let t = registry.next_type_var();
    registry.register_poly(
        "std.parse.choice",
        vec![t],
        Type::arrow(
            vec![Type::slice(parser_of(Type::var(t)))],
            parser_of(Type::var(t)),
        ),
    )?;
    registry.register(
        "std.parse.string",
        Scheme::simple(Type::arrow(vec![str_ty.clone()], parser_of(str_ty))),
    )?;
    registry.register(
        "std.parse.char",
        Scheme::simple(Type::arrow(vec![char_ty.clone()], parser_of(char_ty))),
    )?;
    let t = registry.next_type_var();
    let u = registry.next_type_var();
    registry.register_poly(
        "std.parse.do_notation",
        vec![t, u],
        Type::arrow(
            vec![Type::arrow(
                vec![Type::arrow(vec![parser_of(Type::var(t))], Type::var(t))],
                parser_of(Type::var(u)),
            )],
            parser_of(Type::var(u)),
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_rejects_canonical_collision() {
        let mut env = TypeEnv::new();
        env.insert(
            "std.test.value",
            Scheme::simple(Type::builtin(BuiltinType::Int)),
        );
        let mut var_gen = TypeVarGen::default();
        let mut registry = ValueRegistryContext::new(&mut env, &mut var_gen);
        assert_eq!(
            registry.register(
                "std.test.value",
                Scheme::simple(Type::builtin(BuiltinType::Bool)),
            ),
            Err(ValueRegistryError::CanonicalCollision {
                name: "std.test.value".to_string(),
            })
        );
    }

    #[test]
    fn std_path_v3_exposes_canonical_constants_and_apis_and_rejects_retired_names() {
        let mut current = TypeEnv::new();
        let mut current_vars = TypeVarGen::default();
        apply_stdlib_contract_path(&mut current, &mut current_vars).expect("v3 std.path");
        for canonical in [
            "std.path.NATIVE",
            "std.path.POSIX",
            "std.path.WINDOWS",
            "std.path.normalize_path_str",
            "std.path.join_paths_str",
            "std.path.is_absolute_str",
            "std.path.path",
            "std.path.from_string",
            "std.path.to_string",
            "std.path.normalize",
            "std.path.exists",
            "std.path.validate_path",
            "std.path.sandbox_path",
            "std.path.is_safe_symlink",
        ] {
            assert!(current.lookup(canonical).is_some(), "{canonical}");
        }
        for canonical in ["std.path.NATIVE", "std.path.POSIX", "std.path.WINDOWS"] {
            let metadata = current.lookup_surface_metadata(canonical).expect(canonical);
            assert_eq!(metadata.role, SurfaceRole::CanonicalPublic);
            assert_eq!(metadata.canonical_name.as_deref(), Some(canonical));
        }
        for old in ["std.path.Native", "std.path.Posix", "std.path.Windows"] {
            assert!(current.lookup(old).is_none(), "廃止定数: {old}");
            assert!(
                current.lookup_surface_metadata(old).is_none(),
                "廃止metadata: {old}"
            );
        }
        for source in [
            "std.path.is_absolute_str",
            "std.path.normalize",
            "std.path.normalize_path_str",
        ] {
            let metadata = current
                .lookup_surface_metadata(source)
                .unwrap_or_else(|| panic!("missing metadata: {source}"));
            assert_eq!(metadata.role, SurfaceRole::CompatibilityAlias);
            assert_eq!(metadata.canonical_name.as_deref(), Some(source));
        }
    }

    #[test]
    fn std_time_v3_exposes_nine_contract_entries() {
        let mut current = TypeEnv::new();
        let mut current_vars = TypeVarGen::default();
        apply_stdlib_contract_time(&mut current, &mut current_vars).expect("v3 std.time");
        for canonical in [
            "std.time.now",
            "std.time.instant_now",
            "std.time.duration.seconds",
            "std.time.duration.from_millis",
            "std.time.format",
            "std.time.parse",
            "std.time.local",
            "std.time.timezone",
            "std.time.convert_timezone",
        ] {
            assert!(current.lookup(canonical).is_some(), "{canonical}");
        }
    }

    #[test]
    fn println_prelude_alias_carries_canonical_std_io_metadata() {
        let mut env = TypeEnv::new();
        let mut var_gen = TypeVarGen::default();
        apply_stdlib_contract_io(&mut env, &mut var_gen).expect("std.io contract registry");
        assert_eq!(
            env.lookup_surface_metadata("println")
                .and_then(|metadata| metadata.canonical_name.as_deref()),
            Some("std.io.println")
        );
        assert!(env.lookup_source("println").is_some());
    }
}
