//! Registers prelude and standard library type declarations.

use super::super::*;

fn type_annot_from_contract(
    expression: &reml_contracts::stdlib::TypeExpr,
    span: Span,
) -> TypeAnnot {
    let ident = |name: &str| Ident {
        name: name.to_string(),
        span,
    };
    let kind = match expression {
        reml_contracts::stdlib::TypeExpr::Primitive { primitive } => {
            let name = match primitive {
                reml_contracts::stdlib::PrimitiveType::Unit => "Unit",
                reml_contracts::stdlib::PrimitiveType::Bool => "Bool",
                reml_contracts::stdlib::PrimitiveType::Int => "Int",
                reml_contracts::stdlib::PrimitiveType::Float => "Float",
                reml_contracts::stdlib::PrimitiveType::Char => "Char",
                reml_contracts::stdlib::PrimitiveType::String => "Str",
                reml_contracts::stdlib::PrimitiveType::Bytes => "Bytes",
                reml_contracts::stdlib::PrimitiveType::Never => "Never",
                reml_contracts::stdlib::PrimitiveType::Any => "Any",
            };
            TypeKind::Ident { name: ident(name) }
        }
        reml_contracts::stdlib::TypeExpr::Variable { name } => {
            TypeKind::Ident { name: ident(name) }
        }
        reml_contracts::stdlib::TypeExpr::Named { path, arguments } if arguments.is_empty() => {
            TypeKind::Ident {
                name: ident(super::contract_type_name(path)),
            }
        }
        reml_contracts::stdlib::TypeExpr::Named { path, arguments } => TypeKind::App {
            callee: ident(path),
            args: arguments
                .iter()
                .map(|argument| type_annot_from_contract(argument, span))
                .collect(),
        },
        reml_contracts::stdlib::TypeExpr::Record { fields } => TypeKind::Record {
            fields: fields
                .iter()
                .map(|field| TypeRecordField {
                    label: ident(&field.name),
                    ty: type_annot_from_contract(&field.ty, span),
                    default_expr: None,
                })
                .collect(),
        },
        reml_contracts::stdlib::TypeExpr::Function {
            parameters,
            result,
            effects,
        } => {
            assert!(
                effects.effects.is_empty() && effects.open_row.is_none(),
                "nested stdlib function type must have closed pure effects"
            );
            TypeKind::Fn {
                requires_unsafe: false,
                generics: Vec::new(),
                params: parameters
                    .iter()
                    .map(|parameter| type_annot_from_contract(parameter, span))
                    .collect(),
                param_labels: Vec::new(),
                ret: Box::new(type_annot_from_contract(result, span)),
            }
        }
        unsupported => panic!("unsupported structural stdlib type expression: {unsupported:?}"),
    };
    TypeAnnot {
        kind,
        annotation_kind: None,
        span,
    }
}

fn constructor_payload_from_contract(
    canonical_path: &str,
    parameters: &[reml_contracts::stdlib::TypeExpr],
    span: Span,
) -> Option<TypeDeclVariantPayload> {
    let record_labels: Option<&[&str]> = if canonical_path.ends_with("BackoffStrategy::Exponential")
        || canonical_path.ends_with("BackoffStrategy.Exponential")
    {
        Some(&["base", "max"])
    } else if canonical_path.ends_with("ExecutionStrategy::Parallel")
        || canonical_path.ends_with("ExecutionStrategy.Parallel")
    {
        Some(&["max_concurrency"])
    } else if canonical_path.ends_with("ResourceLimitError::PercentageOutOfRange") {
        Some(&["min", "max"])
    } else if canonical_path.ends_with("ResourceLimitError::ExceedsPhysicalMemory")
        || canonical_path.ends_with("ResourceLimitError::SchedulingOverflow")
    {
        Some(&["requested", "available"])
    } else {
        None
    };
    if let Some(labels) = record_labels {
        assert_eq!(parameters.len(), labels.len(), "{canonical_path} payload");
        return Some(TypeDeclVariantPayload::Record {
            fields: labels
                .iter()
                .zip(parameters)
                .map(|(label, parameter)| TypeRecordField {
                    label: Ident {
                        name: (*label).to_string(),
                        span,
                    },
                    ty: type_annot_from_contract(parameter, span),
                    default_expr: None,
                })
                .collect(),
            has_rest: false,
        });
    }
    (!parameters.is_empty()).then(|| TypeDeclVariantPayload::Tuple {
        elements: parameters
            .iter()
            .map(|parameter| TypeTupleElement {
                label: None,
                ty: type_annot_from_contract(parameter, span),
            })
            .collect(),
    })
}

pub(in crate::typeck::driver) fn apply_contract_types(
    env: &mut TypeEnv,
    span: Span,
    contract: &reml_contracts::stdlib::v3::StdlibContractV3,
) {
    use reml_contracts::stdlib::v3::{
        ConstructorTagPolicy, SurfaceDeclaration, TypeDeclarationKind,
    };

    let mut qualified_types = HashMap::new();
    for surface in contract
        .surfaces
        .iter()
        .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
    {
        let SurfaceDeclaration::Type(declaration) = &surface.declaration else {
            unreachable!("type surface declaration")
        };
        if matches!(&declaration.declaration, TypeDeclarationKind::Trait { .. }) {
            let (module, name) = surface
                .canonical_path
                .rsplit_once('.')
                .filter(|(module, _)| module.starts_with("std."))
                .map(|(module, name)| (module.to_string(), name.to_string()))
                .unwrap_or_else(|| {
                    (
                        format!("std.{}", surface.catalog_family),
                        surface.canonical_path.clone(),
                    )
                });
            let qualified = format!("{module}.{name}");
            let identity = TraitIdentity {
                definition_package: "stdlib".into(),
                module_path: module.clone(),
                declaration_name: name.clone(),
                declaration_id: format!("{module}::{name}"),
                schema_version: 1,
            };
            env.insert_trait_identity(name, identity.clone());
            env.insert_trait_identity(qualified.replace('.', "::"), identity.clone());
            env.insert_trait_identity(qualified.clone(), identity);
            env.insert_trait_arity(qualified, declaration.type_parameters.len());
        }
        let (kind, body) = match &declaration.declaration {
            TypeDeclarationKind::Opaque { .. }
            | TypeDeclarationKind::Builtin { .. }
            | TypeDeclarationKind::Trait { .. } => (TypeDeclKind::Opaque, None),
            TypeDeclarationKind::Alias { target } => (
                TypeDeclKind::Alias,
                Some(TypeDeclBody::Alias {
                    ty: type_annot_from_contract(target, span),
                }),
            ),
            TypeDeclarationKind::Record { fields } => {
                let mut fields = fields.iter().collect::<Vec<_>>();
                fields.sort_by_key(|field| field.layout_index);
                if surface.canonical_path == "LayoutProfile" {
                    // The backend and runtime record ABI uses layout_index, ordered by field label.
                    // Source record annotations are checked in the declaration order used by the public specification.
                    // Keep field labels distinct from physical layout indices.
                    const SOURCE_ORDER: [&str; 5] = [
                        "indent_token",
                        "dedent_token",
                        "newline_token",
                        "offside",
                        "allow_mixed_tabs",
                    ];
                    fields.sort_by_key(|field| {
                        SOURCE_ORDER
                            .iter()
                            .position(|name| *name == field.name)
                            .unwrap_or(SOURCE_ORDER.len())
                    });
                }
                let nominal_readonly = matches!(
                    surface.canonical_path.as_str(),
                    "Span"
                        | "CstOutput"
                        | "Located"
                        | "LexDiagnostic"
                        | "ParseResult"
                        | "ParseResultWithRest"
                        | "ParserProfile"
                        | "TokenView"
                        | "TypedToken"
                        | "Field"
                        | "FieldChange"
                        | "MetricPoint"
                        | "SchemaDiff"
                        | "ProcessError"
                        | "DaemonError"
                        | "EnvError"
                        | "SignalError"
                        | "ResolvedConfigCompatibility"
                        | "CliError"
                        | "ExecutionMetricsScope"
                        | "CapabilityError"
                        | "CapabilityDescriptor"
                        | "CapabilityCheckError"
                        | "PluginInvokeError"
                        | "RealTimeError"
                        | "TimerEvent"
                        | "RuntimeBridgeHandle"
                        | "CapabilityRegistry"
                        | "AuditContext"
                        | "FileMetadata"
                        | "IoError"
                        | "PathSecurityError"
                        | "CollectOutcome"
                        | "CollectFailure"
                        | "CollectError"
                        | "BoundsError"
                        | "GeneratorError"
                        | "GraphemeStats"
                        | "StringError"
                        | "UnicodeError"
                        | "HistogramBucketState"
                        | "LinearModel"
                        | reml_contracts::float_math::complex::TYPE_NAME
                        | "Duration"
                        | "TimeError"
                        | "Timezone"
                        | "OffsetDateTime"
                        | "TimeZoneError"
                        | "DateTimeParseError"
                        | "LocalDateTime"
                        | "LocalTimeError"
                        | "LocalizedDateTimeError"
                        | "Datagram"
                        | "HttpError"
                        | "NetError"
                        | "Response"
                        | "Url"
                        | "UrlAuthority"
                        | "UrlError"
                        | "AsyncError"
                        | "AsyncErrorLink"
                        | "CpuQuotaNormalized"
                        | "MemoryLimitResolved"
                        | "BinaryUInt"
                        | "AudioRender"
                        | "AudioNotice"
                        | "AudioError"
                        | "MediaDecoderInfo"
                        | "MediaFrame"
                        | "AccessibilityTree"
                        | "GuiError"
                ) || surface.catalog_family == "official-db"
                    && matches!(surface.canonical_path.as_str(), "DbError" | "ExecuteResult");
                let record_ty = TypeAnnot {
                    kind: TypeKind::Record {
                        fields: fields
                            .into_iter()
                            .map(|field| TypeRecordField {
                                label: Ident {
                                    name: field.name.clone(),
                                    span,
                                },
                                ty: type_annot_from_contract(&field.ty, span),
                                default_expr: None,
                            })
                            .collect(),
                    },
                    annotation_kind: None,
                    span,
                };
                (
                    if nominal_readonly {
                        TypeDeclKind::Newtype
                    } else {
                        TypeDeclKind::Alias
                    },
                    Some(if nominal_readonly {
                        // Fields are readable. Values must be constructed by the corresponding parser
                        // or runtime operation so structural literals cannot bypass validation.
                        TypeDeclBody::Newtype { ty: record_ty }
                    } else {
                        TypeDeclBody::Alias { ty: record_ty }
                    }),
                )
            }
            TypeDeclarationKind::Sum { constructors } => {
                let mut variants_by_tag = std::collections::BTreeMap::new();
                for key in constructors {
                    let surface = contract
                        .surfaces
                        .iter()
                        .find(|surface| &surface.key == key)
                        .unwrap_or_else(|| panic!("constructor surface missing: {}", key.as_str()));
                    let SurfaceDeclaration::Constructor(constructor) = &surface.declaration else {
                        panic!(
                            "sum member is not a constructor: {}",
                            surface.canonical_path
                        )
                    };
                    let tag = match constructor.tag_policy {
                        ConstructorTagPolicy::Explicit => {
                            constructor.explicit_tag.expect("explicit constructor tag")
                        }
                        _ => continue,
                    };
                    let name = surface
                        .canonical_path
                        .rsplit([':', '.'])
                        .next()
                        .expect("constructor name");
                    variants_by_tag
                        .entry(tag)
                        .or_insert_with(|| TypeDeclVariant {
                            name: Ident {
                                name: name.to_string(),
                                span,
                            },
                            payload: constructor_payload_from_contract(
                                &surface.canonical_path,
                                &constructor.parameters,
                                span,
                            ),
                            span,
                        });
                }
                (
                    TypeDeclKind::Sum,
                    Some(TypeDeclBody::Sum {
                        variants: variants_by_tag.into_values().collect(),
                    }),
                )
            }
        };
        let name = super::contract_type_name(&surface.canonical_path);
        let mut binding = TypeDeclBinding::new(
            name,
            declaration
                .type_parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect(),
            kind,
            body,
            span,
            None,
        );
        binding.generic_constraints = declaration
            .type_parameters
            .iter()
            .map(|parameter| {
                parameter
                    .constraints
                    .iter()
                    .map(|bound| {
                        contract.surfaces.iter().find(|candidate| {
                        candidate.canonical_path == *bound
                            && matches!(&candidate.declaration, SurfaceDeclaration::Type(decl)
                                if matches!(&decl.declaration, TypeDeclarationKind::Trait { .. }))
                    }).map(|declaration| {
                        if declaration.canonical_path.starts_with("std.") {
                            declaration.canonical_path.clone()
                        } else {
                            format!("std.{}.{}", declaration.catalog_family, bound)
                        }
                    })
                        .unwrap_or_else(|| bound.clone())
                    })
                    .collect()
            })
            .collect();
        env.insert_type_decl(binding);
        if surface.namespace.starts_with("std.") && !surface.canonical_path.contains('.') {
            qualified_types.insert(format!("{}.{}", surface.namespace, name), name.to_owned());
        }
        if name != surface.canonical_path {
            let target = reml_contracts::stdlib::TypeExpr::named(name, Vec::new());
            env.insert_type_decl_alias(
                TypeDeclBinding::new(
                    &surface.canonical_path,
                    Vec::new(),
                    TypeDeclKind::Alias,
                    Some(TypeDeclBody::Alias {
                        ty: type_annot_from_contract(&target, span),
                    }),
                    span,
                    None,
                ),
                name,
            );
        }
    }
    env.import_type_reexports(&qualified_types);
    for surface in contract
        .surfaces
        .iter()
        .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Constructor)
    {
        let SurfaceDeclaration::Constructor(constructor) = &surface.declaration else {
            unreachable!("constructor surface declaration")
        };
        let owner_surface = contract
            .surfaces
            .iter()
            .find(|candidate| candidate.key == constructor.owner_type)
            .unwrap_or_else(|| {
                panic!(
                    "constructor owner type missing: {}",
                    constructor.owner_type.as_str()
                )
            });
        let owner_path = owner_surface.canonical_path.as_str();
        let SurfaceDeclaration::Type(owner_declaration) = &owner_surface.declaration else {
            panic!("constructor owner is not a type: {owner_path}")
        };
        let binding = TypeConstructorBinding::new(
            surface.canonical_path.clone(),
            owner_path,
            owner_declaration
                .type_parameters
                .iter()
                .map(|parameter| parameter.name.clone())
                .collect(),
            constructor_payload_from_contract(
                &surface.canonical_path,
                &constructor.parameters,
                span,
            ),
            span,
        );
        env.insert_stdlib_type_constructor(&surface.source_path(), binding.clone());
        for alias in &surface.aliases {
            env.insert_type_constructor_alias(
                alias.path.clone(),
                binding.clone(),
                alias.owner.clone(),
            );
        }
    }
}

pub(in super::super) fn apply_official_db_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_db_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_archive_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_archive_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_encode_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_encode_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_locale_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_locale_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_math_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_math_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_parse_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_parse_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_testing_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_testing_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_text_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_text_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_time_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_time_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_net_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_net_catalog_contract(),
    );
}

pub(in super::super) fn apply_official_observe_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::official_observe_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_host_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_host_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_net_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_net_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_gpu_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_gpu_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_package_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_package_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_service_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_service_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_system_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_system_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_gui_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_gui_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_audio_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_audio_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_media_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_media_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_platform_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_platform_catalog_contract(),
    );
}

pub(in super::super) fn apply_profile_web_types(env: &mut TypeEnv) {
    apply_contract_types(
        env,
        Span::default(),
        &reml_contracts::stdlib::v3::profile_web_catalog_contract(),
    );
}

/// Projects traits published by the authoring contract into the same AST representation as imported traits.
///
/// Pass complete declarations to trait processing. An opaque name in `TypeEnv` alone would omit
/// implementation coherence, associated types, and method resolution.
pub(in super::super) fn stdlib_trait_declarations_ref() -> &'static [TraitDecl] {
    static STDLIB_TRAIT_DECLARATIONS: std::sync::LazyLock<Vec<TraitDecl>> =
        std::sync::LazyLock::new(build_stdlib_trait_declarations);
    STDLIB_TRAIT_DECLARATIONS.as_slice()
}

pub(in super::super) fn prelude_type_env() -> TypeEnv {
    thread_local! {
        static PRELUDE_TYPE_ENV: TypeEnv = {
            let mut env = TypeEnv::new();
            apply_prelude_types(&mut env);
            env
        };
    }
    PRELUDE_TYPE_ENV.with(TypeEnv::clone)
}

fn build_stdlib_trait_declarations() -> Vec<TraitDecl> {
    use reml_contracts::stdlib::v3::{SurfaceDeclaration, TypeDeclarationKind};

    let span = Span::default();
    let ident = |name: &str| Ident {
        name: name.to_string(),
        span,
    };
    reml_contracts::stdlib::v3::authored_contract_ref()
        .surfaces
        .iter()
        .filter(|surface| matches!(surface.declaration, SurfaceDeclaration::Type(_)))
        .cloned()
        .filter_map(|surface| {
            let SurfaceDeclaration::Type(declaration) = surface.declaration else {
                return None;
            };
            let TypeDeclarationKind::Trait {
                associated_types,
                methods,
            } = declaration.declaration
            else {
                return None;
            };
            let mut items = associated_types
                .into_iter()
                .map(|associated| TraitItem {
                    attrs: Vec::new(),
                    kind: TraitItemKind::AssociatedType {
                        name: ident(&associated.name),
                        bounds: associated
                            .constraints
                            .into_iter()
                            .map(|constraint| TraitRef {
                                name: ident(&constraint),
                                args: Vec::new(),
                                span,
                            })
                            .collect(),
                        default: None,
                    },
                    span,
                })
                .collect::<Vec<_>>();
            items.extend(methods.into_iter().map(|method| {
                let method_name = method.id.rsplit('.').next().unwrap_or(method.id.as_str());
                TraitItem {
                    attrs: Vec::new(),
                    kind: TraitItemKind::Function {
                        signature: Box::new(FunctionSignature {
                            name: ident(method_name),
                            qualified_name: None,
                            generics: method
                                .type_parameters
                                .iter()
                                .map(|parameter| ident(&parameter.name))
                                .collect(),
                            params: method
                                .parameters
                                .iter()
                                .map(|parameter| {
                                    let mut ty = type_annot_from_contract(&parameter.ty, span);
                                    if method.id == "Reader.read" && parameter.name == "buf" {
                                        ty = TypeAnnot {
                                            kind: TypeKind::Ref {
                                                target: Box::new(ty),
                                                mutable: true,
                                            },
                                            annotation_kind: None,
                                            span,
                                        };
                                    }
                                    Param {
                                        external_label: None,
                                        pattern: Pattern {
                                            kind: PatternKind::Var(ident(&parameter.name)),
                                            span,
                                        },
                                        type_annotation: (method.id != "IntoIter.into_iter"
                                            || parameter.name != "self")
                                            .then_some(ty),
                                        default: None,
                                        span,
                                    }
                                })
                                .collect(),
                            varargs: false,
                            ret_type: Some(type_annot_from_contract(&method.result, span)),
                            where_clause: Vec::new(),
                            effect: (!method.effects.effects.is_empty()).then(|| {
                                EffectAnnotation {
                                    tags: method
                                        .effects
                                        .effects
                                        .iter()
                                        .map(|effect| ident(effect))
                                        .collect(),
                                    span,
                                }
                            }),
                            is_async: false,
                            is_unsafe: false,
                            is_prop: false,
                            span,
                        }),
                        default_body: None,
                    },
                    span,
                }
            }));
            Some(TraitDecl {
                name: ident(&surface.canonical_path),
                generics: declaration
                    .type_parameters
                    .iter()
                    .map(|parameter| ident(&parameter.name))
                    .collect(),
                where_clause: Vec::new(),
                items,
                span,
            })
        })
        .collect()
}

/// 型の導入名と標準トレイトの宣言を同じ同一性に結び付ける。
pub(in super::super) fn stdlib_trait_aliases(
    declarations: &[TraitDecl],
    env: &TypeEnv,
) -> Vec<TraitDecl> {
    let canonical = declarations
        .iter()
        .filter_map(|declaration| {
            let name = &declaration.name.name;
            if !name.starts_with("std.") {
                return None;
            }
            let identity = env.trait_identity(name)?;
            (identity.definition_package == "stdlib").then_some((identity, declaration))
        })
        .collect::<HashMap<_, _>>();
    let existing = declarations
        .iter()
        .map(|declaration| declaration.name.name.as_str())
        .collect::<HashSet<_>>();
    let mut aliases = env
        .trait_export_names()
        .into_iter()
        .filter_map(|(name, identity)| {
            if existing.contains(name.as_str()) {
                return None;
            }
            let mut alias = (*canonical.get(&identity)?).clone();
            alias.name.name = name;
            Some(alias)
        })
        .collect::<Vec<_>>();
    aliases.sort_by(|left, right| left.name.name.cmp(&right.name.name));
    aliases
}

pub(in super::super) fn apply_prelude_types(env: &mut TypeEnv) {
    use reml_contracts::stdlib::v3::{self as v3, catalog_ref};

    let span = Span::default();
    static AUTHORED_TYPE_KEYS: std::sync::LazyLock<std::collections::BTreeSet<String>> =
        std::sync::LazyLock::new(|| {
            reml_contracts::stdlib::v3::authored_contract_ref()
                .surfaces
                .iter()
                .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
                .map(|surface| surface.canonical_path.clone())
                .collect()
        });
    let authored_type_keys = &*AUTHORED_TYPE_KEYS;
    let entries: &[(&str, &[&str])] = &[
        ("Parser", &["T"]),
        ("Located", &["T"]),
        ("ParseResult", &["T"]),
        ("ParseResultWithRest", &["T"]),
        ("Reply", &["T"]),
        ("PrecedenceBuilder", &["T"]),
        ("OpLevel", &["T"]),
        ("OpBuilder", &[]),
        ("RunConfig", &[]),
        ("IdentifierProfile", &[]),
        ("RecoveryMode", &[]),
        ("LexProfile", &[]),
        ("LexerOutput", &[]),
        ("LexerSpec", &[]),
        ("LexDiagnostic", &[]),
        ("RecoveryProfile", &[]),
        ("ParseLimits", &[]),
        ("ParserId", &[]),
        ("ParserProfile", &[]),
        ("LayoutProfile", &[]),
        ("ConfigTriviaProfile", &[]),
        ("CommentPair", &[]),
        ("RunConfigBuilder", &[]),
        ("StreamingConfig", &[]),
        ("TokenView", &[]),
        ("BinaryUInt", &[]),
        ("TypedToken", &["T"]),
        ("DemandHint", &[]),
        ("Feeder", &[]),
        ("Continuation", &["T"]),
        ("StreamOutcome", &["T"]),
        ("Span", &[]),
        ("Input", &[]),
        ("InputPosition", &[]),
        ("ParseError", &[]),
        ("ParseFixIt", &[]),
        ("CstOutput", &["T"]),
        ("CstNode", &[]),
        ("Tuple", &[]),
        ("Record", &[]),
        ("Never", &[]),
        ("Option", &["T"]),
        ("Result", &["T", "E"]),
        ("Stage", &[]),
        ("StageId", &[]),
        ("SourceSpan", &[]),
        ("EffectTag", &[]),
        ("DslExportSignature", &["T"]),
        ("ValidationError", &[]),
        ("OutputFormat", &[]),
        ("MemoryError", &[]),
        ("UnsafeError", &[]),
        ("StringError", &[]),
        ("UnicodeErrorKind", &[]),
        ("Grapheme", &[]),
        ("GraphemeSeq", &[]),
        ("LocaleId", &[]),
        ("AsyncStream", &["T"]),
        ("StreamBatch", &["T"]),
        ("Future", &["T"]),
        ("Task", &["T"]),
        ("TaskScope", &[]),
        ("AsyncError", &[]),
        ("AsyncErrorKind", &[]),
        ("ExecutionStrategy", &[]),
        ("ErrorPropagationPolicy", &[]),
        ("SchedulingPolicy", &[]),
        ("BackpressurePolicy", &[]),
        ("AdaptiveStrategy", &[]),
        ("ExecutionPlan", &[]),
        ("ExecutionPlanDigest", &[]),
        ("ResourceLimitSet", &[]),
        ("MemoryLimit", &[]),
        ("MemoryLimitResolved", &[]),
        ("CpuQuota", &[]),
        ("CpuQuotaNormalized", &[]),
        ("ResourceLimitError", &[]),
        ("ChannelId", &[]),
        ("ChannelMetricOptions", &[]),
        ("ChannelMetricsSample", &[]),
        ("CapabilityRegistry", &[]),
        ("SchedulerHandle", &[]),
        ("DslSender", &["T"]),
        ("DslReceiver", &["T"]),
        ("Codec", &["S", "R"]),
        ("ChannelMetricsHandle", &[]),
        ("RestartStrategy", &[]),
        ("ActorSystem", &[]),
        ("ActorContext", &[]),
        ("ActorRef", &["T"]),
        ("Range", &["T"]),
        ("Histogram", &[]),
        ("ContextBridge", &[]),
        ("EmbeddedMode", &[]),
        ("EmbeddedNode", &["T"]),
    ];
    for (name, generics) in entries {
        if authored_type_keys.contains(*name) {
            continue;
        }
        let generics = generics.iter().map(|value| (*value).to_string()).collect();
        env.insert_type_decl(TypeDeclBinding::new(
            *name,
            generics,
            TypeDeclKind::Opaque,
            None,
            span,
            None,
        ));
    }
    let io_contract = catalog_ref(v3::io_catalog_contract);
    debug_assert_eq!(
        crate::typeck::driver::stdlib_surface::generated::v3_io_type_registrations().count(),
        io_contract
            .surfaces
            .iter()
            .filter(|surface| { surface.category == reml_contracts::stdlib::StdlibCategory::Type })
            .count()
    );
    apply_contract_types(env, span, &io_contract);
    let path_contract = catalog_ref(v3::path_catalog_contract);
    debug_assert_eq!(
        crate::typeck::driver::stdlib_surface::generated::v3_path_type_registrations().count(),
        path_contract
            .surfaces
            .iter()
            .filter(|surface| { surface.category == reml_contracts::stdlib::StdlibCategory::Type })
            .count()
    );
    apply_contract_types(env, span, &path_contract);
    let random_crypto_identity_contract =
        catalog_ref(v3::random_crypto_identity_catalog_contract);
    debug_assert_eq!(
        crate::typeck::driver::stdlib_surface::generated::v3_random_crypto_identity_type_registrations(
        )
        .count(),
        random_crypto_identity_contract
            .surfaces
            .iter()
            .filter(|surface| { surface.category == reml_contracts::stdlib::StdlibCategory::Type })
            .count()
    );
    apply_contract_types(env, span, &random_crypto_identity_contract);
    let testing_contract = catalog_ref(v3::testing_catalog_contract);
    apply_contract_types(env, span, &testing_contract);
    for (alias, canonical) in [
        ("SecurityError", "PathSecurityError"),
        ("SecurityErrorKind", "PathSecurityErrorKind"),
    ] {
        env.insert_type_decl_alias(
            TypeDeclBinding::new(
                alias,
                Vec::new(),
                TypeDeclKind::Alias,
                Some(TypeDeclBody::Alias {
                    ty: TypeAnnot {
                        kind: TypeKind::Ident {
                            name: Ident {
                                name: canonical.to_string(),
                                span,
                            },
                        },
                        annotation_kind: None,
                        span,
                    },
                }),
                span,
                None,
            ),
            canonical,
        );
    }
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::collections_list_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::collections_iter_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::collections_map_set_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::collections_ref_box_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::collections_storage_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::collections_vec_table_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::time_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::db_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::text_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::encode_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::errors_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::system_audit_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::system_config_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::system_flags_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::system_runtime_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::interop_platform_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::system_inspect_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::concurrency_declarations_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::concurrency_channel_atomic_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::declaration_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::tools_syntax_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::tools_lsp_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::tools_test_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::observability_catalog_contract),
    );

    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::platform_declarations_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::interop_declarations_catalog_contract),
    );
    apply_contract_types(
        env,
        span,
        &catalog_ref(v3::net_declarations_catalog_contract),
    );
    env.import_type_constructor_reexports(&HashMap::from([("Stage".into(), "StageId".into())]));
    env.mark_local_types_as_stdlib_prelude();
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verify canonical identity, owner, and payload, and catch any retained registrations or metadata for retired spellings.
    fn assert_canonical_constructors_and_retired_spellings(cases: &[(&str, &[&str], &[&str])]) {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let surfaces = env.audit_local_type_constructor_surfaces();
        for (canonical, expected_payload, retired) in cases {
            let source_path = canonical.replace("::", ".");
            let binding = env
                .lookup_type_constructor(&source_path)
                .expect(&source_path);
            assert_eq!(binding.name, *canonical);
            assert_eq!(
                env.lookup_type_constructor(canonical).unwrap().name,
                binding.name
            );
            assert_eq!(binding.parent, canonical.rsplit_once("::").unwrap().0);
            assert_eq!(
                binding.payload.is_none(),
                expected_payload.is_empty(),
                "{canonical}"
            );
            let payload = match binding.payload.as_ref() {
                None => Vec::new(),
                Some(TypeDeclVariantPayload::Tuple { elements }) => elements
                    .iter()
                    .map(|element| {
                        assert!(element.label.is_none(), "{canonical}");
                        element.ty.render()
                    })
                    .collect::<Vec<_>>(),
                Some(_) => panic!("{canonical}: tuple payloadを期待"),
            };
            assert_eq!(payload, *expected_payload, "{canonical}");
            let metadata = surfaces
                .iter()
                .find(|surface| surface.name == source_path)
                .unwrap_or_else(|| panic!("{canonical}: metadataなし"));
            assert_eq!(metadata.metadata.role, SurfaceRole::PreludeBuiltin);
            assert_eq!(
                metadata.metadata.owner_namespace,
                "frontend.stdlib.type_registry"
            );
            assert_eq!(
                metadata.metadata.canonical_name.as_deref(),
                Some(source_path.as_str())
            );
            for old in *retired {
                assert!(
                    env.lookup_type_constructor(old).is_none(),
                    "廃止表記: {old}"
                );
                assert!(
                    !surfaces.iter().any(|surface| surface.name == *old),
                    "廃止metadata: {old}"
                );
            }
        }
    }

    #[test]
    fn p20b_001_checks_async_stop_backpressure_cancel_and_channel_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("AsyncErrorKind::ActorStopped", &[], &["ActorStopped"]),
            ("AsyncErrorKind::Backpressure", &[], &["Backpressure"]),
            ("AsyncErrorKind::Cancelled", &[], &["Cancelled"]),
            ("AsyncErrorKind::ChannelClosed", &[], &["ChannelClosed"]),
        ]);
    }

    #[test]
    fn p20b_002_checks_async_channel_cleanup_and_codec_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("AsyncErrorKind::ChannelEmpty", &[], &["ChannelEmpty"]),
            (
                "AsyncErrorKind::CleanupIncomplete",
                &[],
                &["CleanupIncomplete"],
            ),
            ("AsyncErrorKind::CodecFailure", &[], &["CodecFailure"]),
            (
                "AsyncErrorKind::InvalidChannelState",
                &[],
                &["InvalidChannelState"],
            ),
        ]);
    }

    #[test]
    fn p20b_003_checks_async_invalid_state_and_resource_limit_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "AsyncErrorKind::InvalidConfiguration",
                &[],
                &["InvalidConfiguration"],
            ),
            (
                "AsyncErrorKind::InvalidStreamState",
                &[],
                &["InvalidStreamState"],
            ),
            (
                "AsyncErrorKind::InvalidTaskState",
                &[],
                &["InvalidTaskState"],
            ),
            (
                "AsyncErrorKind::ResourceLimitExceeded",
                &[],
                &["ResourceLimitExceeded"],
            ),
        ]);
    }

    #[test]
    fn p20b_004_checks_runtime_task_timeout_and_block_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "AsyncErrorKind::RuntimeUnavailable",
                &[],
                &["RuntimeUnavailable"],
            ),
            ("AsyncErrorKind::TaskFailure", &[], &["TaskFailure"]),
            ("AsyncErrorKind::Timeout", &[], &[]),
            ("BackpressurePolicy::Block", &[], &["Block"]),
        ]);
    }

    #[test]
    fn p20b_005_checks_drop_fail_fast_and_isolate_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("BackpressurePolicy::Drop", &[], &["Drop"]),
            ("BackpressurePolicy::DropOldest", &[], &["DropOldest"]),
            ("ErrorPropagationPolicy::FailFast", &[], &["FailFast"]),
            (
                "ErrorPropagationPolicy::Isolate",
                &["Option<Duration>"],
                &["Isolate"],
            ),
        ]);
    }

    #[test]
    fn p20b_006_checks_retry_execution_strategy_and_auto_scheduling_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "ErrorPropagationPolicy::Retry",
                &["RetryPolicy"],
                &["Retry"],
            ),
            ("ExecutionStrategy::Serial", &[], &["Serial"]),
            ("ExecutionStrategy::Streaming", &[], &["Streaming"]),
            ("SchedulingPolicy::Auto", &[], &["Auto"]),
        ]);
    }

    #[test]
    fn p20b_007_checks_explicit_scheduling_constructor() {
        assert_canonical_constructors_and_retired_spellings(&[(
            "SchedulingPolicy::Explicit",
            &["SchedulerHandle"],
            &["Explicit"],
        )]);
    }

    #[test]
    fn p20b_008_checks_http_body_connection_response_and_url_error_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("HttpErrorKind::BodyTooLarge", &[], &["BodyTooLarge"]),
            ("HttpErrorKind::ConnectionFailed", &[], &[]),
            ("HttpErrorKind::InvalidResponse", &[], &["InvalidResponse"]),
            ("HttpErrorKind::InvalidUrl", &[], &["InvalidUrl"]),
        ]);
    }

    #[test]
    fn p20b_009_checks_http_protocol_redirect_timeout_and_tls_error_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "HttpErrorKind::ProtocolViolation",
                &[],
                &["ProtocolViolation"],
            ),
            ("HttpErrorKind::RedirectLoop", &[], &["RedirectLoop"]),
            ("HttpErrorKind::Timeout", &[], &[]),
            ("HttpErrorKind::TlsUnavailable", &[], &["TlsUnavailable"]),
        ]);
    }

    #[test]
    fn p20b_010_checks_delete_get_head_and_options_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("HttpMethod::Delete", &[], &["Delete"]),
            ("HttpMethod::Get", &[], &["Get"]),
            ("HttpMethod::Head", &[], &["Head"]),
            ("HttpMethod::Options", &[], &["Options"]),
        ]);
    }

    #[test]
    fn p20b_011_checks_patch_post_put_and_bind_error_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("HttpMethod::Patch", &[], &["Patch"]),
            ("HttpMethod::Post", &[], &["Post"]),
            ("HttpMethod::Put", &[], &["Put"]),
            (
                "NetErrorKind::InvalidAddress",
                &[],
                &[
                    "BindFailed",
                    "NetErrorKind.BindFailed",
                    "NetErrorKind::BindFailed",
                ],
            ),
        ]);
    }

    #[test]
    fn p20b_012_checks_network_connection_address_and_io_error_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "NetErrorKind::ConnectionReset",
                &[],
                &["ConnectionClosed", "NetErrorKind.ConnectionClosed"],
            ),
            (
                "NetErrorKind::ConnectionRefused",
                &[],
                &["ConnectionFailed", "NetErrorKind.ConnectionFailed"],
            ),
            ("NetErrorKind::InvalidAddress", &[], &["InvalidAddress"]),
            (
                "NetErrorKind::Unsupported",
                &[],
                &["IoError", "NetErrorKind.IoError"],
            ),
        ]);
    }

    #[test]
    fn p20b_013_checks_network_listen_permission_timeout_and_tls_error_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "NetErrorKind::InvalidAddress",
                &[],
                &["ListenFailed", "NetErrorKind.ListenFailed"],
            ),
            ("NetErrorKind::PermissionDenied", &[], &["PermissionDenied"]),
            ("NetErrorKind::Timeout", &[], &["Timeout"]),
            (
                "NetErrorKind::Unsupported",
                &[],
                &["TlsRequired", "NetErrorKind.TlsRequired"],
            ),
        ]);
    }

    #[test]
    fn p20b_014_checks_unsupported_protocol_and_shutdown_mode_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "NetErrorKind::Unsupported",
                &[],
                &["UnsupportedProtocol", "NetErrorKind.UnsupportedProtocol"],
            ),
            ("ShutdownMode::Both", &[], &["Both"]),
            ("ShutdownMode::Read", &[], &["Read"]),
            ("ShutdownMode::Write", &[], &["Write"]),
        ]);
    }

    #[test]
    fn p20b_015_checks_url_validation_error_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("UrlErrorKind::InvalidEncoding", &[], &["InvalidEncoding"]),
            ("UrlErrorKind::InvalidFragment", &[], &["InvalidFragment"]),
            ("UrlErrorKind::InvalidHost", &[], &["InvalidHost"]),
            ("UrlErrorKind::InvalidPath", &[], &["InvalidPath"]),
            ("UrlErrorKind::InvalidPort", &[], &["InvalidPort"]),
            ("UrlErrorKind::InvalidQuery", &[], &["InvalidQuery"]),
            ("UrlErrorKind::InvalidScheme", &[], &["InvalidScheme"]),
            ("UrlErrorKind::MissingAuthority", &[], &["MissingAuthority"]),
        ]);
    }

    #[test]
    fn p20b_016_checks_unsupported_url_scheme_constructor() {
        assert_canonical_constructors_and_retired_spellings(&[(
            "UrlErrorKind::UnsupportedScheme",
            &[],
            &["UnsupportedScheme"],
        )]);
    }

    #[test]
    fn p20b_017_checks_embedded_mode_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("EmbeddedMode::Exclusive", &[], &["Exclusive"]),
            ("EmbeddedMode::ParallelSafe", &[], &["ParallelSafe"]),
            ("EmbeddedMode::SequentialOnly", &[], &["SequentialOnly"]),
        ]);
    }

    #[test]
    fn p20b_018_checks_stage_ids_and_at_least_constructor() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("StageId::Experimental", &[], &["Experimental"]),
            ("StageId::Beta", &[], &["Beta"]),
            ("StageId::Stable", &[], &["Stable"]),
            ("StageRequirement::AtLeast", &["StageId"], &["AtLeast"]),
        ]);
    }

    #[test]
    fn p20b_019_checks_exact_stage_requirement_constructor() {
        assert_canonical_constructors_and_retired_spellings(&[(
            "StageRequirement::Exact",
            &["StageId"],
            &["Exact"],
        )]);
    }

    fn record_field_names<'a>(env: &'a TypeEnv, path: &str) -> Vec<&'a str> {
        let Some(TypeDeclBody::Alias { ty } | TypeDeclBody::Newtype { ty }) = env
            .lookup_type_decl(path)
            .unwrap_or_else(|| panic!("{path} declaration"))
            .body
            .as_ref()
        else {
            panic!("{path} must have a structural body")
        };
        let TypeKind::Record { fields } = &ty.kind else {
            panic!("{path} must be a record")
        };
        fields
            .iter()
            .map(|field| field.label.name.as_str())
            .collect()
    }

    #[test]
    fn parse_span_registers_a_readonly_record_with_input_position_bounds() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        assert_eq!(
            record_field_names(&env, "InputPosition"),
            ["byte", "line", "column"]
        );
        assert_eq!(record_field_names(&env, "Span"), ["start", "end"]);

        let Some(TypeDeclBody::Newtype { ty }) = env
            .lookup_type_decl("Span")
            .expect("Span declaration")
            .body
            .as_ref()
        else {
            panic!("Span must be a nominal readonly record")
        };
        let TypeKind::Record { fields } = &ty.kind else {
            panic!("Span must be a record")
        };
        assert!(fields.iter().all(|field| matches!(
            &field.ty.kind,
            TypeKind::Ident { name } if name.name == "InputPosition"
        )));
        assert!(env.lookup_type_decl("Position").is_none());
    }

    #[test]
    fn platform_contract_registers_24_types_and_29_constructors() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::platform_declarations_catalog_contract();
        assert_eq!(contract.surfaces.len(), 53);
        assert!(contract
            .surfaces
            .iter()
            .filter(|surface| { surface.category == reml_contracts::stdlib::StdlibCategory::Type })
            .all(|surface| env.lookup_type_decl(&surface.canonical_path).is_some()));
        let Some(TypeDeclBody::Alias { ty }) = env
            .lookup_type_decl("DaemonOptions")
            .expect("DaemonOptions")
            .body
            .as_ref()
        else {
            panic!("DaemonOptions must remain structural")
        };
        let TypeKind::Record { fields } = &ty.kind else {
            panic!("DaemonOptions must remain record")
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.label.name.as_str())
                .collect::<Vec<_>>(),
            ["name", "pid_file", "working_dir"]
        );
    }

    #[test]
    fn interop_contract_registers_types_and_constructors() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::interop_declarations_catalog_contract();
        assert!(contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .all(|surface| env.lookup_type_decl(&surface.canonical_path).is_some()));
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| {
                    surface.category == reml_contracts::stdlib::StdlibCategory::Constructor
                })
                .count(),
            12
        );
        assert_eq!(env.lookup_type_decl("Ptr").expect("Ptr").generics, ["T"]);
        let Some(TypeDeclBody::Alias { ty }) = env
            .lookup_type_decl("FfiWrapSpec")
            .expect("FfiWrapSpec")
            .body
            .as_ref()
        else {
            panic!("FfiWrapSpec must remain structural");
        };
        let TypeKind::Record { fields } = &ty.kind else {
            panic!("FfiWrapSpec must remain a record");
        };
        assert_eq!(fields.len(), 4);
        assert_eq!(fields[2].label.name.as_str(), "ownership_mode");
    }

    #[test]
    fn interop_and_platform_qualified_types_keep_distinct_identities() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::interop_platform_catalog_contract();
        assert!(contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .all(|surface| env.lookup_type_decl(&surface.canonical_path).is_some()));
        assert_eq!(
            env.lookup_type_decl("std.interop.ffi.ForeignFunction")
                .expect("high-level ForeignFunction")
                .generics,
            ["Args", "Ret"]
        );
        assert_eq!(
            env.lookup_type_decl("ForeignFunction")
                .expect("low-level ForeignFunction")
                .generics,
            Vec::<String>::new()
        );
    }

    #[test]
    fn net_contract_registers_types_and_canonical_constructors() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::net_declarations_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        let constructors = contract
            .surfaces
            .iter()
            .filter(|surface| {
                surface.category == reml_contracts::stdlib::StdlibCategory::Constructor
            })
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 26);
        assert_eq!(constructors.len(), 41);
        assert!(types
            .iter()
            .all(|surface| env.lookup_type_decl(&surface.canonical_path).is_some()));
        assert!(constructors.iter().all(|surface| env
            .lookup_type_constructor(&surface.canonical_path)
            .is_some()));

        for (name, expected_variants) in [
            ("HttpErrorKind", 8),
            ("NetErrorKind", 10),
            ("HttpRequestProgress", 4),
        ] {
            let declaration = env.lookup_type_decl(name).expect(name);
            let Some(TypeDeclBody::Sum { variants }) = declaration.body.as_ref() else {
                panic!("{name} must remain a sum declaration");
            };
            assert_eq!(variants.len(), expected_variants, "{name}");
        }
        for old in ["Timeout", "NetErrorKind::ConnectionFailed"] {
            assert!(
                env.lookup_type_constructor(old).is_none(),
                "廃止表記: {old}"
            );
            assert!(!env
                .audit_local_type_constructor_surfaces()
                .iter()
                .any(|surface| surface.name == old));
        }
        assert_eq!(
            env.lookup_type_constructor("NetErrorKind::Timeout")
                .expect("正準net timeout")
                .parent,
            "NetErrorKind"
        );
        assert_eq!(
            env.lookup_type_constructor("HttpErrorKind::Timeout")
                .expect("qualified HTTP Timeout")
                .parent,
            "HttpErrorKind"
        );
        assert_eq!(
            env.lookup_type_constructor("NetErrorKind::DnsFailure")
                .expect("canonical DnsFailure")
                .parent,
            "NetErrorKind"
        );
        assert_eq!(
            env.lookup_type_constructor("NetErrorKind::ConnectionRefused")
                .expect("正準ConnectionRefused")
                .parent,
            "NetErrorKind"
        );
    }

    #[test]
    fn text_contract_registers_11_types_and_10_canonical_constructors() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::text_catalog_contract();
        for surface in contract
            .surfaces
            .iter()
            .filter(|surface| surface.category != reml_contracts::stdlib::StdlibCategory::Value)
        {
            match surface.category {
                reml_contracts::stdlib::StdlibCategory::Type => assert!(
                    env.lookup_type_decl(&surface.canonical_path).is_some(),
                    "{}",
                    surface.canonical_path
                ),
                reml_contracts::stdlib::StdlibCategory::Constructor => assert!(
                    env.lookup_type_constructor(&surface.canonical_path)
                        .is_some(),
                    "{}",
                    surface.canonical_path
                ),
                reml_contracts::stdlib::StdlibCategory::Value => unreachable!(),
            }
        }
        for (canonical, aliases) in [
            (
                "NormalizationForm::Nfc",
                [
                    "Nfc",
                    "NFC",
                    "NormalizationForm.NFC",
                    "NormalizationForm::NFC",
                ],
            ),
            (
                "NormalizationForm::Nfd",
                [
                    "Nfd",
                    "NFD",
                    "NormalizationForm.NFD",
                    "NormalizationForm::NFD",
                ],
            ),
            (
                "NormalizationForm::Nfkc",
                [
                    "Nfkc",
                    "NFKC",
                    "NormalizationForm.NFKC",
                    "NormalizationForm::NFKC",
                ],
            ),
            (
                "NormalizationForm::Nfkd",
                [
                    "Nfkd",
                    "NFKD",
                    "NormalizationForm.NFKD",
                    "NormalizationForm::NFKD",
                ],
            ),
        ] {
            assert_canonical_constructors_and_retired_spellings(&[(canonical, &[], &aliases)]);
        }
        assert_eq!(
            record_field_names(&env, "GraphemeStats"),
            [
                "grapheme_count",
                "total_bytes",
                "total_display_width",
                "avg_width",
                "emoji_ratio",
                "primary_script",
                "primary_ratio",
                "script_mix_ratio",
                "rtl_ratio",
                "cache_hits",
                "cache_miss",
                "cache_generation",
                "cache_version",
                "unicode_version",
                "version_mismatch_evictions",
            ]
        );
        assert_eq!(
            record_field_names(&env, "StringError"),
            ["offset", "byte", "detail"]
        );
        assert_eq!(
            record_field_names(&env, "UnicodeError"),
            ["kind", "message", "offset", "phase"]
        );
        for name in ["GraphemeStats", "StringError", "UnicodeError"] {
            assert!(matches!(
                env.lookup_type_decl(name).expect(name).body.as_ref(),
                Some(TypeDeclBody::Newtype { .. })
            ));
        }
    }

    #[test]
    fn p20b_020_checks_nfc_constructor_and_rejects_retired_spellings() {
        assert_canonical_constructors_and_retired_spellings(&[(
            "NormalizationForm::Nfc",
            &[],
            &[
                "NFC",
                "Nfc",
                "NormalizationForm.NFC",
                "NormalizationForm::NFC",
            ],
        )]);
    }

    #[test]
    fn p20b_021_checks_nfd_constructor_and_rejects_retired_spellings() {
        assert_canonical_constructors_and_retired_spellings(&[(
            "NormalizationForm::Nfd",
            &[],
            &[
                "NFD",
                "Nfd",
                "NormalizationForm.NFD",
                "NormalizationForm::NFD",
            ],
        )]);
    }

    #[test]
    fn p20b_022_checks_nfkc_constructor_and_rejects_retired_spellings() {
        assert_canonical_constructors_and_retired_spellings(&[(
            "NormalizationForm::Nfkc",
            &[],
            &[
                "NFKC",
                "Nfkc",
                "NormalizationForm.NFKC",
                "NormalizationForm::NFKC",
            ],
        )]);
    }

    #[test]
    fn p20b_023_checks_nfkd_constructor_and_retains_grapheme_seq_aliases() {
        assert_canonical_constructors_and_retired_spellings(&[
            (
                "NormalizationForm::Nfkd",
                &[],
                &[
                    "NFKD",
                    "Nfkd",
                    "NormalizationForm.NFKD",
                    "NormalizationForm::NFKD",
                ],
            ),
            ("TextPattern::GraphemeSeq", &["GraphemeSeq"], &[]),
        ]);
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let canonical = env
            .lookup_type_constructor("TextPattern.GraphemeSeq")
            .unwrap();
        for current in ["GraphemeSeq", "TextPattern::GraphemeSeq"] {
            let binding = env.lookup_type_constructor(current).expect(current);
            assert_eq!(binding.name, canonical.name);
            assert_eq!(binding.parent, canonical.parent);
            assert_eq!(
                format!("{:?}", binding.payload),
                format!("{:?}", canonical.payload)
            );
            let surfaces = env.audit_local_type_constructor_surfaces();
            let metadata = surfaces.iter().find(|s| s.name == current).unwrap();
            let expected_role = if current == "GraphemeSeq" {
                SurfaceRole::CompatibilityAlias
            } else {
                SurfaceRole::InternalHelper
            };
            assert_eq!(metadata.metadata.role, expected_role);
            assert_eq!(
                metadata.metadata.canonical_name.as_deref(),
                Some("TextPattern.GraphemeSeq")
            );
        }
    }

    #[test]
    fn p20b_024_resolves_literal_spellings_to_the_same_constructor() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let surfaces = env.audit_local_type_constructor_surfaces();
        let canonical = "TextPattern.Literal";
        let canonical_binding = env.lookup_type_constructor(canonical).expect(canonical);
        for (alias, role) in [
            ("Literal", SurfaceRole::CompatibilityAlias),
            ("TextPattern::Literal", SurfaceRole::InternalHelper),
        ] {
            let binding = env.lookup_type_constructor(alias).expect(alias);
            assert_eq!(binding.name, canonical_binding.name, "alias={alias}");
            assert_eq!(binding.parent, canonical_binding.parent, "alias={alias}");
            assert_eq!(
                format!("{:?}", binding.payload),
                format!("{:?}", canonical_binding.payload)
            );
            let metadata = surfaces
                .iter()
                .find(|surface| surface.name == alias)
                .unwrap_or_else(|| panic!("{alias} metadata"));
            assert_eq!(metadata.metadata.role, role);
            assert_eq!(metadata.metadata.canonical_name.as_deref(), Some(canonical));
        }
    }

    #[test]
    fn p20b_025_checks_time_format_and_custom_backoff_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("TimeFormat::Custom", &["Str"], &[]),
            ("TimeFormat::Rfc3339", &[], &[]),
            ("TimeFormat::Unix", &[], &[]),
        ]);
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let surfaces = env.audit_local_type_constructor_surfaces();
        for variant in ["Custom", "Rfc3339", "Unix"] {
            let canonical = format!("TimeFormat::{variant}");
            let binding = env.lookup_type_constructor(variant).expect(variant);
            assert_eq!(binding.name, canonical);
            assert_eq!(binding.parent, "TimeFormat");
            let metadata = surfaces
                .iter()
                .find(|surface| surface.name == variant)
                .expect(variant);
            assert_eq!(metadata.metadata.role, SurfaceRole::CompatibilityAlias);
            assert_eq!(metadata.metadata.owner_namespace, "P20b-025");
        }
        let backoff = env
            .lookup_type_constructor("BackoffStrategy::Custom")
            .expect("正準backoff");
        let time = env
            .lookup_type_constructor("TimeFormat::Custom")
            .expect("正準time");
        assert_eq!(backoff.name, "BackoffStrategy::Custom");
        assert_eq!(backoff.parent, "BackoffStrategy");
        assert!(backoff.payload.is_some());
        assert_ne!(backoff.name, time.name);
        assert_eq!(
            env.lookup_type_constructor("BackoffStrategy.Custom")
                .unwrap()
                .name,
            backoff.name
        );
    }

    #[test]
    fn p20b_026_checks_output_format_constructors() {
        assert_canonical_constructors_and_retired_spellings(&[
            ("OutputFormat::Human", &[], &["Human"]),
            ("OutputFormat::Json", &[], &["Json"]),
            ("OutputFormat::Markdown", &[], &["Markdown"]),
        ]);
    }

    #[test]
    fn encode_contract_registers_43_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::encode_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 43);
        for surface in types {
            assert!(
                env.lookup_type_decl(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn errors_contract_registers_24_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::errors_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 24);
        for surface in types {
            assert!(
                env.lookup_type_decl(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn system_audit_contract_registers_8_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::system_audit_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 8);
        for surface in types {
            assert!(
                env.lookup_type_decl(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn system_config_contract_registers_10_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::system_config_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 10);
        for surface in types {
            assert!(
                env.lookup_type_decl(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn system_flags_contract_registers_17_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::system_flags_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 17);
        for surface in types {
            assert!(
                env.lookup_type_decl(&surface.canonical_path).is_some(),
                "{}",
                surface.canonical_path
            );
        }
    }

    #[test]
    fn system_runtime_contract_registers_24_types_and_45_constructors() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::system_runtime_catalog_contract();
        for surface in &contract.surfaces {
            match surface.category {
                reml_contracts::stdlib::StdlibCategory::Type => assert!(
                    env.lookup_type_decl(&surface.canonical_path).is_some(),
                    "{}",
                    surface.canonical_path
                ),
                reml_contracts::stdlib::StdlibCategory::Constructor => assert!(
                    env.lookup_type_constructor(&surface.canonical_path)
                        .is_some(),
                    "{}",
                    surface.canonical_path
                ),
                reml_contracts::stdlib::StdlibCategory::Value => {}
            }
        }
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
                .count(),
            24
        );
        assert_eq!(
            contract
                .surfaces
                .iter()
                .filter(|surface| surface.category
                    == reml_contracts::stdlib::StdlibCategory::Constructor)
                .count(),
            45
        );
    }

    #[test]
    fn system_inspect_contract_registers_3_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::system_inspect_catalog_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| surface.category == reml_contracts::stdlib::StdlibCategory::Type)
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 3);
        assert!(types
            .iter()
            .all(|surface| env.lookup_type_decl(&surface.canonical_path).is_some()));
    }

    #[test]
    fn tools_contract_registers_17_types() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let contract = reml_contracts::stdlib::v3::authored_contract();
        let types = contract
            .surfaces
            .iter()
            .filter(|surface| {
                surface.category == reml_contracts::stdlib::StdlibCategory::Type
                    && surface.catalog_family == "tools"
            })
            .collect::<Vec<_>>();
        assert_eq!(types.len(), 17);
        assert!(types
            .iter()
            .all(|surface| env.lookup_type_decl(&surface.canonical_path).is_some()));
    }

    #[test]
    fn canonical_type_declarations_and_constructors_are_registered() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        assert!(env.lookup_type_decl("String").is_none());
        assert!(env.lookup_type_decl("Text").is_none());

        for (name, arity) in [
            ("Parser", 1),
            ("Never", 0),
            ("Option", 1),
            ("Range", 1),
            ("Record", 0),
            ("Result", 2),
            ("Str", 0),
            ("Tuple", 0),
            ("Map", 2),
            ("CapabilityRequirementSet", 0),
        ] {
            let binding = env
                .lookup_type_decl(name)
                .unwrap_or_else(|| panic!("type declaration missing: {name}"));
            assert_eq!(binding.generics.len(), arity, "type={name}");
        }
    }

    #[test]
    fn io_registers_types_from_the_v3_projection() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        for (name, arity) in [
            ("File", 0),
            ("FileOptions", 0),
            ("FileMetadata", 0),
            ("Permissions", 0),
            ("IoError", 0),
            ("IoErrorKind", 0),
            ("Reader", 0),
            ("Writer", 0),
            ("BufferedReader", 1),
            ("TextDecodeOptions", 0),
            ("TextEncodeOptions", 0),
        ] {
            let binding = env
                .lookup_type_decl(name)
                .unwrap_or_else(|| panic!("io type declaration missing: {name}"));
            assert_eq!(binding.generics.len(), arity, "type={name}");
        }
    }

    #[test]
    fn applying_type_registry_twice_is_idempotent_for_canonical_shape() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let before = env.lookup_type_decl("Result").unwrap().generics.clone();
        apply_prelude_types(&mut env);
        let after = env.lookup_type_decl("Result").unwrap().generics.clone();
        assert_eq!(after, before);
        assert_eq!(after, vec!["T".to_string(), "E".to_string()]);
    }

    #[test]
    fn security_policy_matches_the_std_path_record_contract() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);
        let binding = env
            .lookup_type_decl("SecurityPolicy")
            .expect("SecurityPolicy declaration missing");
        let Some(TypeDeclBody::Alias {
            ty:
                TypeAnnot {
                    kind: TypeKind::Record { fields },
                    ..
                },
        }) = &binding.body
        else {
            panic!("SecurityPolicy must be a structural record alias");
        };
        let labels = fields
            .iter()
            .map(|field| field.label.name.as_str())
            .collect::<Vec<_>>();
        assert_eq!(
            labels,
            vec!["allowed_roots", "allow_relative", "allow_symlinks"]
        );
    }

    #[test]
    fn path_security_error_and_kind_follow_the_contract() {
        let mut env = TypeEnv::new();
        apply_prelude_types(&mut env);

        let error = env
            .lookup_type_decl("PathSecurityError")
            .expect("PathSecurityError declaration missing");
        assert_eq!(error.kind, TypeDeclKind::Newtype);
        let Some(TypeDeclBody::Newtype {
            ty:
                TypeAnnot {
                    kind: TypeKind::Record { fields },
                    ..
                },
        }) = &error.body
        else {
            panic!("PathSecurityError must be a nominal readonly record");
        };
        assert_eq!(
            fields
                .iter()
                .map(|field| field.label.name.as_str())
                .collect::<Vec<_>>(),
            vec!["kind", "message", "path", "reason"]
        );

        let kind = env
            .lookup_type_decl("PathSecurityErrorKind")
            .expect("PathSecurityErrorKind declaration missing");
        let Some(TypeDeclBody::Sum { variants }) = &kind.body else {
            panic!("PathSecurityErrorKind must be a closed sum");
        };
        assert_eq!(
            variants
                .iter()
                .map(|variant| variant.name.name.as_str())
                .collect::<Vec<_>>(),
            vec![
                "InvalidInput",
                "SandboxViolation",
                "SymlinkViolation",
                "CapabilityDenied",
                "Io",
            ]
        );
        for (alias, canonical) in [
            ("SecurityError", "PathSecurityError"),
            ("SecurityErrorKind", "PathSecurityErrorKind"),
        ] {
            let binding = env
                .lookup_type_decl(alias)
                .unwrap_or_else(|| panic!("{alias} compatibility alias missing"));
            let Some(TypeDeclBody::Alias {
                ty:
                    TypeAnnot {
                        kind: TypeKind::Ident { name },
                        ..
                    },
            }) = &binding.body
            else {
                panic!("{alias} must be a type alias");
            };
            assert_eq!(name.name, canonical);
        }
    }
}
