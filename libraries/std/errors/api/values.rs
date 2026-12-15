//! Source for `std.errors` values, declarations, execution, and ABI.

use super::*;
use crate::stdlib::*;

pub const VALUES: &[&str] = &[
    "std.errors.availability.denied",
    "std.errors.availability.require",
    "std.errors.availability.unavailable",
    "std.errors.availability.unsupported",
    "std.errors.diagnostic.add_hint",
    "std.errors.diagnostic.attach_audit",
    "std.errors.diagnostic.builder",
    "std.errors.diagnostic.emit",
    "std.errors.diagnostic.finish",
    "std.errors.diagnostic.from_error",
    "std.errors.diagnostic.from_str",
    "std.errors.diagnostic.hint_text",
    "std.errors.diagnostic.new_uuid",
    "std.errors.diagnostic.redact",
    "std.errors.diagnostic.render",
    "std.errors.diagnostic.with_cause",
    "std.errors.diagnostic.with_context",
    "std.errors.diagnostic.with_code",
    "std.errors.diagnostic.with_domain",
    "std.errors.diagnostic.with_severity",
    "std.errors.diagnostic.with_source",
    "std.errors.diagnostic.with_span",
    "std.errors.ensure",
    "std.errors.ensure_not_null",
    OPTION_AND_THEN,
    "std.errors.option.map",
    "std.errors.option.none",
    "std.errors.option.ok_or",
    "std.errors.option.some",
    "std.errors.result.and_then",
    "std.errors.result.err",
    "std.errors.result.is_err",
    "std.errors.result.is_ok",
    "std.errors.result.map",
    "std.errors.result.map_error",
    "std.errors.result.ok",
    "std.errors.result.unwrap_or",
];

const TYPES: &[&str] = &[
    "AvailabilityError",
    "CapabilityInfo",
    "DenialReason",
    "Diagnostic",
    "DiagnosticBuilder",
    "DiagnosticDomain",
    "DiagnosticNote",
    "ExpectationSummary",
    "ExpectedToken",
    "FixIt",
    "Hint",
    "IntoDiagnostic",
    "Location",
    "ProfileId",
    "Recoverability",
    "RedactionPolicy",
    "Severity",
    "SeverityHint",
    "SpanLabel",
    "StructuredHint",
    "TraceFrame",
    "UnavailableReason",
    "Uuid",
    "DiagnosticStyle",
];

const SEVERITY_VARIANTS: &[&str] = &["Error", "Warning", "Info", "Hint"];
const DIAGNOSTIC_DOMAIN_VARIANTS: &[&str] = &[
    "Parser", "Effect", "Runtime", "Time", "Text", "Template", "Io", "Path", "Net", "Config",
    "Data", "Type", "Target", "Bridge",
];
const SEVERITY_HINT_VARIANTS: &[&str] = &["Rollback", "Retry", "Ignore", "Escalate"];
const FIX_IT_VARIANTS: &[&str] = &["Insert", "Replace", "Delete"];
const RECOVERABILITY_VARIANTS: &[&str] = &["Recoverable", "Fatal"];
const DENIAL_REASON_VARIANTS: &[&str] = &["MissingGrant", "PolicyDenied", "StageMismatch"];
const UNAVAILABLE_REASON_VARIANTS: &[&str] = &[
    "ProviderMissing",
    "FeatureDisabled",
    "TemporarilyUnavailable",
    "Indeterminate",
];
const REDACTION_POLICY_VARIANTS: &[&str] = &["None", "Secrets", "Strict"];
const DIAGNOSTIC_STYLE_VARIANTS: &[&str] = &["Human", "Compact", "Json"];

const P50_ERRORS_FIRST_VALUES: &[&str] = &[
    "std.errors.availability.denied",
    "std.errors.availability.require",
    "std.errors.availability.unavailable",
    "std.errors.availability.unsupported",
    "std.errors.diagnostic.from_error",
    "std.errors.diagnostic.redact",
    "std.errors.diagnostic.render",
    "std.errors.diagnostic.with_cause",
];

const OPTION_AND_THEN: &str = "std.errors.option.and_then";

const P50_ERRORS_FIRST_DIRECT_VALUES: &[&str] = &[
    "std.errors.availability.denied",
    "std.errors.availability.require",
    "std.errors.availability.unavailable",
    "std.errors.availability.unsupported",
    "std.errors.diagnostic.redact",
    "std.errors.diagnostic.render",
    "std.errors.diagnostic.with_cause",
];

const P50_ERRORS_SECOND_VALUES: &[&str] = &[
    "std.errors.diagnostic.with_context",
    "std.errors.diagnostic.with_source",
    "std.errors.option.map",
    "std.errors.option.none",
    "std.errors.option.ok_or",
    "std.errors.option.some",
    "std.errors.result.and_then",
    "std.errors.result.err",
];

const P50_ERRORS_SECOND_DIRECT_VALUES: &[&str] = &[
    "std.errors.diagnostic.with_context",
    "std.errors.diagnostic.with_source",
];

const P50_ERRORS_THIRD_VALUES: &[&str] = &[
    "std.errors.result.is_err",
    "std.errors.result.is_ok",
    "std.errors.result.map",
    "std.errors.result.map_error",
    "std.errors.result.ok",
    "std.errors.result.unwrap_or",
];

const P50_ERRORS_TEST_ONLY_FIRST_VALUES: &[&str] = &[
    "std.errors.diagnostic.add_hint",
    "std.errors.diagnostic.attach_audit",
    "std.errors.diagnostic.builder",
    "std.errors.diagnostic.emit",
    "std.errors.diagnostic.finish",
    "std.errors.diagnostic.hint_text",
    "std.errors.diagnostic.new_uuid",
    "std.errors.diagnostic.with_code",
];

const P50_ERRORS_TEST_ONLY_SECOND_VALUES: &[&str] = &[
    "std.errors.diagnostic.with_domain",
    "std.errors.diagnostic.with_severity",
    "std.errors.diagnostic.with_span",
    "std.errors.ensure",
    "std.errors.ensure_not_null",
];

const CUSTOM_ROUTES: &[(&str, &str)] = &[
    (OPTION_AND_THEN, "std-errors-option-and-then.lowering-v1"),
    ("std.errors.option.map", "std-errors-option-map.lowering-v1"),
    (
        "std.errors.option.none",
        "std-errors-option-none.lowering-v1",
    ),
    (
        "std.errors.option.ok_or",
        "std-errors-option-ok-or.lowering-v1",
    ),
    (
        "std.errors.option.some",
        "std-errors-option-some.lowering-v1",
    ),
    (
        "std.errors.result.and_then",
        "std-errors-result-and-then.lowering-v1",
    ),
    ("std.errors.result.err", "std-errors-result-err.lowering-v1"),
    (
        "std.errors.result.is_err",
        "std-errors-result-is-err.lowering-v1",
    ),
    (
        "std.errors.result.is_ok",
        "std-errors-result-is-ok.lowering-v1",
    ),
    ("std.errors.result.map", "std-errors-result-map.lowering-v1"),
    (
        "std.errors.result.map_error",
        "std-errors-result-map-error.lowering-v1",
    ),
    ("std.errors.result.ok", "std-errors-result-ok.lowering-v1"),
    (
        "std.errors.result.unwrap_or",
        "std-errors-result-unwrap-or.lowering-v1",
    ),
    (
        "std.errors.diagnostic.from_error",
        "std-errors-diagnostic-from-error.lowering-v1",
    ),
    (
        "std.errors.diagnostic.add_hint",
        "std-errors-diagnostic-add-hint.lowering-v1",
    ),
    (
        "std.errors.diagnostic.attach_audit",
        "std-errors-diagnostic-attach-audit.lowering-v1",
    ),
    (
        "std.errors.diagnostic.builder",
        "std-errors-diagnostic-builder.lowering-v1",
    ),
    (
        "std.errors.diagnostic.emit",
        "std-errors-diagnostic-emit.lowering-v1",
    ),
    (
        "std.errors.diagnostic.finish",
        "std-errors-diagnostic-finish.lowering-v1",
    ),
    (
        "std.errors.diagnostic.hint_text",
        "std-errors-diagnostic-hint-text.lowering-v1",
    ),
    (
        "std.errors.diagnostic.new_uuid",
        "std-errors-diagnostic-new-uuid.lowering-v1",
    ),
    (
        "std.errors.diagnostic.with_code",
        "std-errors-diagnostic-with-code.lowering-v1",
    ),
    (
        "std.errors.diagnostic.with_domain",
        "std-errors-diagnostic-with-domain.lowering-v1",
    ),
    (
        "std.errors.diagnostic.with_severity",
        "std-errors-diagnostic-with-severity.lowering-v1",
    ),
    (
        "std.errors.diagnostic.with_span",
        "std-errors-diagnostic-with-span.lowering-v1",
    ),
    ("std.errors.ensure", "std-errors-ensure.lowering-v1"),
    (
        "std.errors.ensure_not_null",
        "std-errors-ensure-not-null.lowering-v1",
    ),
];

const ABI_PROVIDERS: &[(&str, &str)] = &[
    (
        "std.errors.availability.denied",
        "reml_std_errors_availability_denied_v1",
    ),
    (
        "std.errors.availability.require",
        "reml_std_errors_availability_require_v1",
    ),
    (
        "std.errors.availability.unavailable",
        "reml_std_errors_availability_unavailable_v1",
    ),
    (
        "std.errors.availability.unsupported",
        "reml_std_errors_availability_unsupported_v1",
    ),
    (
        "std.errors.diagnostic.add_hint",
        "reml_std_errors_diagnostic_add_hint_v1",
    ),
    (
        "std.errors.diagnostic.attach_audit",
        "reml_std_errors_diagnostic_attach_audit_v1",
    ),
    (
        "std.errors.diagnostic.builder",
        "reml_std_errors_diagnostic_builder_v1",
    ),
    (
        "std.errors.diagnostic.emit",
        "reml_std_errors_diagnostic_emit_v1",
    ),
    (
        "std.errors.diagnostic.finish",
        "reml_std_errors_diagnostic_finish_v1",
    ),
    (
        "std.errors.diagnostic.new_uuid",
        "reml_std_errors_diagnostic_new_uuid_v1",
    ),
    (
        "std.errors.diagnostic.from_error",
        "reml_std_errors_diagnostic_from_error_v1",
    ),
    (
        "std.errors.diagnostic.redact",
        "reml_std_errors_diagnostic_redact_v1",
    ),
    (
        "std.errors.diagnostic.render",
        "reml_std_errors_diagnostic_render_v1",
    ),
    (
        "std.errors.diagnostic.with_cause",
        "reml_std_errors_diagnostic_with_cause_v1",
    ),
    (
        "std.errors.diagnostic.with_context",
        "reml_std_errors_diagnostic_with_context_v1",
    ),
    (
        "std.errors.diagnostic.with_source",
        "reml_std_errors_diagnostic_with_source_v1",
    ),
    (OPTION_AND_THEN, "reml_std_errors_option_and_then_v1"),
    ("std.errors.option.map", "reml_std_errors_option_map_v1"),
    ("std.errors.option.none", "reml_std_errors_option_none_v1"),
    ("std.errors.option.ok_or", "reml_std_errors_option_ok_or_v1"),
    ("std.errors.option.some", "reml_std_errors_option_some_v1"),
    (
        "std.errors.result.and_then",
        "reml_std_errors_result_and_then_v1",
    ),
    ("std.errors.result.err", "reml_std_errors_result_err_v1"),
    (
        "std.errors.result.is_err",
        "reml_std_errors_result_is_err_v1",
    ),
    ("std.errors.result.is_ok", "reml_std_errors_result_is_ok_v1"),
    ("std.errors.result.map", "reml_std_errors_result_map_v1"),
    (
        "std.errors.result.map_error",
        "reml_std_errors_result_map_error_v1",
    ),
    ("std.errors.result.ok", "reml_std_errors_result_ok_v1"),
    (
        "std.errors.result.unwrap_or",
        "reml_std_errors_result_unwrap_or_v1",
    ),
    (
        "std.errors.diagnostic.with_code",
        "reml_std_errors_diagnostic_with_code_v1",
    ),
    (
        "std.errors.diagnostic.with_domain",
        "reml_std_errors_diagnostic_with_domain_v1",
    ),
    (
        "std.errors.diagnostic.with_severity",
        "reml_std_errors_diagnostic_with_severity_v1",
    ),
    (
        "std.errors.diagnostic.with_span",
        "reml_std_errors_diagnostic_with_span_v1",
    ),
    ("std.errors.ensure", "reml_std_errors_ensure_v1"),
    (
        "std.errors.ensure_not_null",
        "reml_std_errors_ensure_not_null_v1",
    ),
];

pub fn catalog_contract() -> StdlibContractV3 {
    let mut surfaces = VALUES
        .iter()
        .map(|path| value_surface(path))
        .collect::<Vec<_>>();
    surfaces.extend(TYPES.iter().map(|path| type_surface(path)));
    surfaces.extend(constructor_surfaces());
    surfaces.sort_by(|left, right| left.key.cmp(&right.key));
    let mut frontend = VALUES
        .iter()
        .map(|path| value_frontend(path))
        .collect::<Vec<_>>();
    frontend.extend(TYPES.iter().map(|path| type_frontend(path)));
    frontend.extend(constructor_surfaces().iter().map(constructor_frontend));
    frontend.sort_by(|left, right| left.surface_key.cmp(&right.surface_key));
    StdlibContractV3 {
        surfaces,
        frontend,
        execution: VALUES.iter().map(|path| execution(path)).collect(),
        artifact_abis: ABI_PROVIDERS
            .iter()
            .map(|(path, symbol)| abi(path, symbol))
            .collect(),
    }
}

fn value_surface(path: &str) -> SurfaceCatalogEntry {
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        canonical_path: path.into(),
        category: StdlibCategory::Value,
        stability: Stability::Stable,
        namespace: path.rsplit_once('.').expect("errors path").0.into(),
        catalog_family: "errors".into(),
        subfamily: Some(
            if path.starts_with("std.errors.diagnostic.") {
                "diagnostic"
            } else {
                "guard"
            }
            .into(),
        ),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::ValueIdentity,
        specification_owner: "libraries/std/errors/reference.md".into(),
    }
}

fn type_surface(path: &str) -> SurfaceCatalogEntry {
    let named = |path: &str, arguments| TypeExpr::named(path, arguments);
    let string = || TypeExpr::primitive(PrimitiveType::String);
    let option = |ty| named("Option", vec![ty]);
    let list = |ty| named("List", vec![ty]);
    let map = |key, value| named("Map", vec![key, value]);
    let record = |fields: Vec<(&str, TypeExpr)>| TypeDeclarationKind::Record {
        fields: fields
            .into_iter()
            .enumerate()
            .map(|(layout_index, (name, ty))| RecordField {
                name: name.into(),
                ty,
                layout_index,
            })
            .collect(),
    };
    let sum = |owner: &str, variants: &[&str]| TypeDeclarationKind::Sum {
        constructors: variants
            .iter()
            .map(|variant| {
                SurfaceKey::from_category_path(
                    StdlibCategory::Constructor,
                    &format!("{owner}::{variant}"),
                )
            })
            .collect(),
    };
    let declaration = match path {
        "Diagnostic" => record(vec![
            ("schema_version", string()),
            ("id", option(named("Uuid", vec![]))),
            ("message", string()),
            ("severity", named("Severity", vec![])),
            ("severity_hint", option(named("SeverityHint", vec![]))),
            ("domain", option(named("DiagnosticDomain", vec![]))),
            ("source_dsl", option(string())),
            ("code", option(string())),
            ("codes", list(string())),
            ("primary", named("Span", vec![])),
            ("location", option(named("Location", vec![]))),
            ("span_trace", list(named("TraceFrame", vec![]))),
            ("secondary", list(named("SpanLabel", vec![]))),
            ("notes", list(named("DiagnosticNote", vec![]))),
            ("hints", list(named("Hint", vec![]))),
            ("structured_hints", list(named("StructuredHint", vec![]))),
            ("fixits", list(named("FixIt", vec![]))),
            ("expected", option(named("ExpectationSummary", vec![]))),
            ("recoverability", named("Recoverability", vec![])),
            ("extensions", map(string(), named("Json", vec![]))),
            ("audit_metadata", map(string(), named("Json", vec![]))),
            ("audit", named("AuditEnvelope", vec![])),
            ("timestamp", named("Timestamp", vec![])),
        ]),
        "DiagnosticNote" => record(vec![
            ("label", string()),
            ("message", string()),
            ("span", option(named("Span", vec![]))),
        ]),
        "ExpectationSummary" => record(vec![
            ("message", option(string())),
            ("expected_tokens", list(named("ExpectedToken", vec![]))),
        ]),
        "ExpectedToken" => record(vec![
            ("kind", string()),
            ("label", string()),
            ("token", string()),
            ("hint", option(string())),
        ]),
        "Location" => record(vec![
            ("file", named("Path", vec![])),
            ("line", named("Int", vec![])),
            ("column", named("Int", vec![])),
            ("end_line", named("Int", vec![])),
            ("end_column", named("Int", vec![])),
        ]),
        "SpanLabel" => record(vec![
            ("span", named("Span", vec![])),
            ("message", option(string())),
        ]),
        "StructuredHint" => record(vec![
            ("id", string()),
            ("title", string()),
            ("kind", string()),
            ("span", option(named("Location", vec![]))),
            ("payload", option(named("Json", vec![]))),
            ("actions", list(named("FixIt", vec![]))),
        ]),
        "TraceFrame" => record(vec![
            ("label", option(string())),
            ("span", named("Span", vec![])),
        ]),
        "AvailabilityError" => record(vec![
            ("code", string()),
            ("capability", named("CapabilityId", vec![])),
            ("profile", option(named("ProfileId", vec![]))),
            ("message", string()),
            ("denial_reason", option(named("DenialReason", vec![]))),
            (
                "unavailable_reason",
                option(named("UnavailableReason", vec![])),
            ),
        ]),
        "CapabilityInfo" => record(vec![
            ("id", named("CapabilityId", vec![])),
            ("profile", named("ProfileId", vec![])),
            ("provider", string()),
        ]),
        "Hint" | "ProfileId" | "Uuid" => TypeDeclarationKind::Alias { target: string() },
        "IntoDiagnostic" => TypeDeclarationKind::Trait {
            associated_types: Vec::new(),
            methods: vec![Signature {
                id: "IntoDiagnostic.into_diagnostic".into(),
                type_parameters: Vec::new(),
                parameters: vec![Parameter {
                    name: "self".into(),
                    ty: TypeExpr::variable("T"),
                }],
                result: named("Diagnostic", vec![]),
                effects: EffectSet {
                    effects: Vec::new(),
                    open_row: None,
                },
                ownership: OwnershipContract {
                    parameters: vec![Ownership::Owned],
                    result: Ownership::Owned,
                },
            }],
        },
        "Severity" => sum("Severity", SEVERITY_VARIANTS),
        "DiagnosticDomain" => sum("DiagnosticDomain", DIAGNOSTIC_DOMAIN_VARIANTS),
        "SeverityHint" => sum("SeverityHint", SEVERITY_HINT_VARIANTS),
        "FixIt" => sum("FixIt", FIX_IT_VARIANTS),
        "Recoverability" => sum("Recoverability", RECOVERABILITY_VARIANTS),
        "DenialReason" => sum("DenialReason", DENIAL_REASON_VARIANTS),
        "UnavailableReason" => sum("UnavailableReason", UNAVAILABLE_REASON_VARIANTS),
        "RedactionPolicy" => sum("RedactionPolicy", REDACTION_POLICY_VARIANTS),
        "DiagnosticStyle" => sum("DiagnosticStyle", DIAGNOSTIC_STYLE_VARIANTS),
        "DiagnosticBuilder" => TypeDeclarationKind::Opaque {
            layout_owner: "runtime/src/diagnostics/errors_api.rs::DiagnosticBuilder".into(),
        },
        _ => unreachable!("fixed errors type: {path}"),
    };
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Type, path),
        canonical_path: path.into(),
        category: StdlibCategory::Type,
        stability: Stability::Stable,
        namespace: if path == "IntoDiagnostic" {
            "std.errors"
        } else if matches!(
            path,
            "AvailabilityError"
                | "CapabilityInfo"
                | "DenialReason"
                | "ProfileId"
                | "UnavailableReason"
        ) {
            "std.errors.availability"
        } else {
            "std.errors.diagnostic"
        }
        .into(),
        catalog_family: "errors".into(),
        subfamily: Some("diagnostic".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Type(TypeDeclaration {
            type_parameters: if path == "IntoDiagnostic" {
                vec![TypeParameter {
                    name: "T".into(),
                    constraints: Vec::new(),
                }]
            } else {
                Vec::new()
            },
            declaration,
        }),
        specification_owner: "libraries/std/errors/reference.md".into(),
    }
}

fn constructor_surfaces() -> Vec<SurfaceCatalogEntry> {
    let groups = [
        ("Severity", SEVERITY_VARIANTS),
        ("DiagnosticDomain", DIAGNOSTIC_DOMAIN_VARIANTS),
        ("SeverityHint", SEVERITY_HINT_VARIANTS),
        ("FixIt", FIX_IT_VARIANTS),
        ("Recoverability", RECOVERABILITY_VARIANTS),
        ("DenialReason", DENIAL_REASON_VARIANTS),
        ("UnavailableReason", UNAVAILABLE_REASON_VARIANTS),
        ("RedactionPolicy", REDACTION_POLICY_VARIANTS),
        ("DiagnosticStyle", DIAGNOSTIC_STYLE_VARIANTS),
    ];
    groups
        .into_iter()
        .flat_map(|(owner, variants)| {
            variants
                .iter()
                .enumerate()
                .map(move |(tag, variant)| constructor_surface(owner, variant, tag as u32))
        })
        .collect()
}

fn constructor_surface(owner: &str, variant: &str, tag: u32) -> SurfaceCatalogEntry {
    let parameters = match (owner, variant) {
        ("FixIt", "Insert" | "Replace") => vec![
            TypeExpr::named("Span", vec![]),
            TypeExpr::primitive(PrimitiveType::String),
        ],
        ("FixIt", "Delete") => vec![TypeExpr::named("Span", vec![])],
        _ => Vec::new(),
    };
    let path = format!("{owner}::{variant}");
    SurfaceCatalogEntry {
        key: SurfaceKey::from_category_path(StdlibCategory::Constructor, &path),
        canonical_path: path,
        category: StdlibCategory::Constructor,
        stability: Stability::Stable,
        namespace: if matches!(owner, "DenialReason" | "UnavailableReason") {
            "std.errors.availability"
        } else {
            "std.errors.diagnostic"
        }
        .into(),
        catalog_family: "errors".into(),
        subfamily: Some("diagnostic".into()),
        aliases: Vec::new(),
        declaration: SurfaceDeclaration::Constructor(ConstructorDeclaration {
            owner_type: SurfaceKey::from_category_path(StdlibCategory::Type, owner),
            parameters,
            tag_policy: ConstructorTagPolicy::Explicit,
            explicit_tag: Some(tag),
        }),
        specification_owner: "libraries/std/errors/reference.md".into(),
    }
}

fn value_frontend(path: &str) -> FrontendSemantics {
    FrontendSemantics {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        signature: (path == OPTION_AND_THEN
            || P50_ERRORS_FIRST_VALUES.contains(&path)
            || P50_ERRORS_SECOND_VALUES.contains(&path)
            || P50_ERRORS_THIRD_VALUES.contains(&path)
            || P50_ERRORS_TEST_ONLY_FIRST_VALUES.contains(&path)
            || P50_ERRORS_TEST_ONLY_SECOND_VALUES.contains(&path))
            .then(|| value_signature(path)),
        binding: FrontendBinding::Custom {
            id: CustomSchemeId(format!("std.errors.family-schemes-v1:{path}")),
        },
        registration_phase: RegistrationPhase::DependentValue,
        depends_on: Vec::new(),
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::CustomScheme,
        source_owner: "compiler/analysis/src/typeck/driver/stdlib_surface/values/contract.rs::apply_stdlib_contract_errors".into(),
    }
}

fn value_signature(path: &str) -> Signature {
    let named = |path: &str| TypeExpr::named(path, vec![]);
    let named_with = |path: &str, arguments| TypeExpr::named(path, arguments);
    let variable = |name: &str| TypeExpr::variable(name);
    let function = |parameters, output| TypeExpr::Function {
        parameters,
        result: Box::new(output),
        effects: EffectSet::default(),
    };
    let parameter = |name: &str, ty| Parameter {
        name: name.into(),
        ty,
    };
    let result = |ok, error| TypeExpr::named("Result", vec![ok, error]);
    let (type_parameters, parameters, output, effects, ownership) = match path {
        "std.errors.availability.denied" => (
            Vec::new(),
            vec![
                parameter("capability", named("CapabilityId")),
                parameter("reason", named("DenialReason")),
            ],
            named("AvailabilityError"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.errors.availability.require" => (
            Vec::new(),
            vec![parameter("capability", named("CapabilityId"))],
            result(named("CapabilityInfo"), named("AvailabilityError")),
            vec!["runtime".into()],
            vec![Ownership::Borrowed],
        ),
        "std.errors.availability.unavailable" => (
            Vec::new(),
            vec![
                parameter("capability", named("CapabilityId")),
                parameter("reason", named("UnavailableReason")),
            ],
            named("AvailabilityError"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.errors.availability.unsupported" => (
            Vec::new(),
            vec![
                parameter("capability", named("CapabilityId")),
                parameter("profile", named("ProfileId")),
            ],
            named("AvailabilityError"),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.from_error" => (
            vec![TypeParameter {
                name: "E".into(),
                constraints: vec!["IntoDiagnostic".into()],
            }],
            vec![parameter("error", TypeExpr::variable("E"))],
            named("Diagnostic"),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "std.errors.diagnostic.redact" => (
            Vec::new(),
            vec![
                parameter("diagnostic", named("Diagnostic")),
                parameter("policy", named("RedactionPolicy")),
            ],
            named("Diagnostic"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Copy],
        ),
        "std.errors.diagnostic.render" => (
            Vec::new(),
            vec![
                parameter("diagnostic", named("Diagnostic")),
                parameter("style", named("DiagnosticStyle")),
            ],
            TypeExpr::primitive(PrimitiveType::String),
            Vec::new(),
            vec![Ownership::Borrowed, Ownership::Copy],
        ),
        "std.errors.diagnostic.with_cause" => (
            Vec::new(),
            vec![
                parameter("diagnostic", named("Diagnostic")),
                parameter("cause", named("Diagnostic")),
            ],
            named("Diagnostic"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Owned],
        ),
        "std.errors.diagnostic.with_context" => (
            Vec::new(),
            vec![
                parameter("diagnostic", named("Diagnostic")),
                parameter("key", TypeExpr::primitive(PrimitiveType::String)),
                parameter("value", named("Json")),
            ],
            named("Diagnostic"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.with_source" => (
            Vec::new(),
            vec![
                parameter("diagnostic", named("Diagnostic")),
                parameter("span", named("Span")),
            ],
            named("Diagnostic"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.builder" => (
            Vec::new(),
            vec![parameter(
                "message",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "std.errors.diagnostic.with_code" => (
            Vec::new(),
            vec![
                parameter("builder", named("DiagnosticBuilder")),
                parameter("code", TypeExpr::primitive(PrimitiveType::String)),
            ],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.with_domain" => (
            Vec::new(),
            vec![
                parameter("builder", named("DiagnosticBuilder")),
                parameter("domain", named("DiagnosticDomain")),
            ],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Copy],
        ),
        "std.errors.diagnostic.with_severity" => (
            Vec::new(),
            vec![
                parameter("builder", named("DiagnosticBuilder")),
                parameter("severity", named("Severity")),
            ],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Copy],
        ),
        "std.errors.diagnostic.with_span" => (
            Vec::new(),
            vec![
                parameter("builder", named("DiagnosticBuilder")),
                parameter("span", named("Span")),
            ],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.add_hint" => (
            Vec::new(),
            vec![
                parameter("builder", named("DiagnosticBuilder")),
                parameter("hint", named("Hint")),
            ],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.attach_audit" => (
            Vec::new(),
            vec![
                parameter("builder", named("DiagnosticBuilder")),
                parameter("audit", named("AuditEnvelope")),
            ],
            named("DiagnosticBuilder"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.diagnostic.finish" => (
            Vec::new(),
            vec![parameter("builder", named("DiagnosticBuilder"))],
            named("Diagnostic"),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "std.errors.diagnostic.hint_text" => (
            Vec::new(),
            vec![parameter(
                "text",
                TypeExpr::primitive(PrimitiveType::String),
            )],
            named("Hint"),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "std.errors.diagnostic.new_uuid" => (
            Vec::new(),
            Vec::new(),
            named("Uuid"),
            vec!["runtime".into()],
            Vec::new(),
        ),
        "std.errors.diagnostic.emit" => (
            Vec::new(),
            vec![parameter("diagnostic", named("Diagnostic"))],
            TypeExpr::primitive(PrimitiveType::Unit),
            vec!["io".into()],
            vec![Ownership::Borrowed],
        ),
        "std.errors.ensure" => (
            vec![TypeParameter {
                name: "E".into(),
                constraints: Vec::new(),
            }],
            vec![
                parameter("cond", TypeExpr::primitive(PrimitiveType::Bool)),
                parameter("err", function(Vec::new(), variable("E"))),
            ],
            result(TypeExpr::primitive(PrimitiveType::Unit), variable("E")),
            Vec::new(),
            vec![Ownership::Copy, Ownership::Borrowed],
        ),
        "std.errors.ensure_not_null" => (
            vec!["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter("value", named_with("Option", vec![variable("T")])),
                parameter("err", function(Vec::new(), variable("E"))),
            ],
            result(variable("T"), variable("E")),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        OPTION_AND_THEN | "std.errors.option.map" => (
            vec!["T", "U"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter("option", named_with("Option", vec![variable("T")])),
                parameter(
                    "f",
                    function(
                        vec![variable("T")],
                        if path == OPTION_AND_THEN {
                            named_with("Option", vec![variable("U")])
                        } else {
                            variable("U")
                        },
                    ),
                ),
            ],
            named_with("Option", vec![variable("U")]),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.option.none" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            Vec::new(),
            named_with("Option", vec![variable("T")]),
            Vec::new(),
            Vec::new(),
        ),
        "std.errors.option.ok_or" => (
            vec!["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter("option", named_with("Option", vec![variable("T")])),
                parameter("err", function(Vec::new(), variable("E"))),
            ],
            named_with("Result", vec![variable("T"), variable("E")]),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.option.some" => (
            vec![TypeParameter {
                name: "T".into(),
                constraints: Vec::new(),
            }],
            vec![parameter("value", variable("T"))],
            named_with("Option", vec![variable("T")]),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "std.errors.result.and_then" => (
            vec!["T", "U", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter(
                    "result",
                    named_with("Result", vec![variable("T"), variable("E")]),
                ),
                parameter(
                    "f",
                    function(
                        vec![variable("T")],
                        named_with("Result", vec![variable("U"), variable("E")]),
                    ),
                ),
            ],
            named_with("Result", vec![variable("U"), variable("E")]),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.result.err" => (
            vec!["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![parameter("error", variable("E"))],
            named_with("Result", vec![variable("T"), variable("E")]),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "std.errors.result.is_err" | "std.errors.result.is_ok" => (
            vec!["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![parameter(
                "result",
                named_with("Result", vec![variable("T"), variable("E")]),
            )],
            TypeExpr::primitive(PrimitiveType::Bool),
            Vec::new(),
            vec![Ownership::Borrowed],
        ),
        "std.errors.result.map" => (
            vec!["T", "U", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter(
                    "result",
                    named_with("Result", vec![variable("T"), variable("E")]),
                ),
                parameter("f", function(vec![variable("T")], variable("U"))),
            ],
            named_with("Result", vec![variable("U"), variable("E")]),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.result.map_error" => (
            vec!["T", "E", "F"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter(
                    "result",
                    named_with("Result", vec![variable("T"), variable("E")]),
                ),
                parameter("f", function(vec![variable("E")], variable("F"))),
            ],
            named_with("Result", vec![variable("T"), variable("F")]),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Borrowed],
        ),
        "std.errors.result.ok" => (
            vec!["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![parameter("value", variable("T"))],
            named_with("Result", vec![variable("T"), variable("E")]),
            Vec::new(),
            vec![Ownership::Owned],
        ),
        "std.errors.result.unwrap_or" => (
            vec!["T", "E"]
                .into_iter()
                .map(|name| TypeParameter {
                    name: name.into(),
                    constraints: Vec::new(),
                })
                .collect(),
            vec![
                parameter(
                    "result",
                    named_with("Result", vec![variable("T"), variable("E")]),
                ),
                parameter("fallback", variable("T")),
            ],
            variable("T"),
            Vec::new(),
            vec![Ownership::Owned, Ownership::Owned],
        ),
        _ => unreachable!("fixed P50 errors signature: {path}"),
    };
    Signature {
        id: format!("{}-v1", path.replace('.', "-")),
        type_parameters,
        parameters,
        result: output,
        effects: EffectSet {
            effects,
            open_row: None,
        },
        ownership: OwnershipContract {
            parameters: ownership,
            result: Ownership::Owned,
        },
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
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn constructor_frontend(surface: &SurfaceCatalogEntry) -> FrontendSemantics {
    let SurfaceDeclaration::Constructor(declaration) = &surface.declaration else {
        unreachable!("constructor surface")
    };
    FrontendSemantics {
        surface_key: surface.key.clone(),
        signature: None,
        binding: FrontendBinding::None,
        registration_phase: RegistrationPhase::Constructor,
        depends_on: vec![RegistrationDependency::Surface {
            key: declaration.owner_type.clone(),
        }],
        produces: Vec::new(),
        aliases: Vec::new(),
        fingerprint_policy: FingerprintPolicy::Exact,
        source_owner:
            "compiler/analysis/src/typeck/driver/stdlib_surface/types.rs::apply_contract_types"
                .into(),
    }
}

fn execution(path: &str) -> ExecutionContractV3 {
    let custom = CUSTOM_ROUTES
        .iter()
        .find(|(candidate, _)| candidate == &path);
    let direct = P50_ERRORS_FIRST_DIRECT_VALUES.contains(&path)
        || P50_ERRORS_SECOND_DIRECT_VALUES.contains(&path);
    let route = match custom {
        Some((_, id)) => ExecutionRouteV3::CustomLlvm {
            id: BuiltinLoweringId((*id).into()),
            abi_keys: ABI_PROVIDERS
                .iter()
                .any(|(candidate, _)| candidate == &path)
                .then(|| AbiKey::new(format!("abi:value:{path}")))
                .into_iter()
                .collect(),
        },
        None if direct => ExecutionRouteV3::DirectNative {
            abi_key: AbiKey::new(format!("abi:value:{path}")),
        },
        None => ExecutionRouteV3::Unsupported {
            reason: "canonical pathへjoin済みのtyped loweringまたはexact ABI providerがない".into(),
            owner: "compiler/backend/llvm/src/builtin_api_routes.rs".into(),
            reopen_condition: "canonical signatureを満たすproviderとfamily fixtureを追加する"
                .into(),
        },
    };
    ExecutionContractV3 {
        surface_key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        route,
        availability: availability(custom.is_some() || direct),
        evidence_policy: EvidencePolicy {
            fixtures: if path == OPTION_AND_THEN {
                vec![
                    "runtime/src/errors_adt_abi.rs".into(),
                    "docs/plans/reml-spec-design-review-20261201/implementation-progress.md".into(),
                ]
            } else if P50_ERRORS_FIRST_VALUES.contains(&path)
                || P50_ERRORS_SECOND_VALUES.contains(&path)
                || P50_ERRORS_THIRD_VALUES.contains(&path)
                || P50_ERRORS_TEST_ONLY_FIRST_VALUES.contains(&path)
                || P50_ERRORS_TEST_ONLY_SECOND_VALUES.contains(&path)
            {
                vec![
                    "runtime/src/lib.rs".into(),
                    "compiler/backend/llvm/src/codegen.rs".into(),
                ]
            } else {
                vec![
                    "runtime/src/diagnostics/diagnostic_api.rs".into(),
                    "compiler/backend/llvm/src/codegen.rs".into(),
                ]
            },
            required_engines: if path == OPTION_AND_THEN
                || P50_ERRORS_FIRST_VALUES.contains(&path)
                || P50_ERRORS_SECOND_VALUES.contains(&path)
                || P50_ERRORS_THIRD_VALUES.contains(&path)
                || P50_ERRORS_TEST_ONLY_FIRST_VALUES.contains(&path)
                || P50_ERRORS_TEST_ONLY_SECOND_VALUES.contains(&path)
            {
                vec![Engine::DirectRuntime, Engine::LlvmAot]
            } else {
                Vec::new()
            },
            owner: if path == OPTION_AND_THEN {
                "D13".into()
            } else if P50_ERRORS_TEST_ONLY_SECOND_VALUES.contains(&path) {
                "P50-errors-portable-std-test-only-002".into()
            } else if P50_ERRORS_TEST_ONLY_FIRST_VALUES.contains(&path) {
                "P50-errors-portable-std-test-only-001".into()
            } else if P50_ERRORS_THIRD_VALUES.contains(&path) {
                "P50-errors-portable-std-multi-layer-gap-003".into()
            } else if P50_ERRORS_SECOND_VALUES.contains(&path) {
                "P50-errors-portable-std-multi-layer-gap-002".into()
            } else if P50_ERRORS_FIRST_VALUES.contains(&path) {
                "P50-errors-portable-std-multi-layer-gap-001".into()
            } else {
                "SIC2-W8-errors-FG5".into()
            },
        },
        native_fallback: NativeFallbackPolicyV2::None,
        backend_owner: "compiler/backend/llvm/src/builtin_api_routes.rs".into(),
    }
}

fn availability(implemented: bool) -> AvailabilityContract {
    let ev = |status, source: &str| AvailabilityEvidence {
        status,
        reason: if status == Availability::Supported {
            "current typed loweringを確認".into()
        } else {
            "canonical exact routeを未確認".into()
        },
        owner: "SIC2-W8-errors-FG5".into(),
        evidence: (status == Availability::Supported)
            .then(|| source.into())
            .into_iter()
            .collect(),
        reopen_condition: "provider、ABI、engine evidenceが変化する".into(),
    };
    let row = |engine, status, source: &str| EngineAvailability {
        engine,
        availability: ev(status, source),
    };
    AvailabilityContract {
        engines: vec![
            row(
                Engine::Frontend,
                Availability::Supported,
                "compiler/frontend",
            ),
            row(Engine::PublicMir, Availability::NotAudited, "SIC2-W8"),
            row(Engine::DirectRuntime, Availability::NotAudited, "runtime"),
            row(Engine::FixedPipeline, Availability::NotAudited, "SIC2-W8"),
            row(
                Engine::LlvmAot,
                if implemented {
                    Availability::Supported
                } else {
                    Availability::Unsupported
                },
                "compiler/backend/llvm",
            ),
            row(Engine::Jit, Availability::NotAudited, "SIC2-W8"),
            row(Engine::Interpreter, Availability::NotAudited, "SIC2-W8"),
            row(Engine::Wasm, Availability::NotAudited, "SIC2-W8"),
        ],
        targets: vec![TargetAvailability {
            target: "native".into(),
            availability: ev(
                if implemented {
                    Availability::Supported
                } else {
                    Availability::NotAudited
                },
                "runtime",
            ),
        }],
        required_features: Vec::new(),
    }
}

fn abi(path: &str, symbol: &str) -> ArtifactAbiContractV3 {
    let pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Borrowed,
    };
    let string = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Struct {
            layout_id: "reml_string_t".into(),
        },
        ownership: Ownership::Copy,
    };
    let copy_pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Copy,
    };
    let owned_pointer = |name: &str| AbiParameter {
        name: name.into(),
        ty: AbiType::Pointer {
            mutable: true,
            pointee: "reml_value".into(),
        },
        ownership: Ownership::Owned,
    };
    let (parameters, result_ownership) = match path {
        "std.errors.availability.denied" | "std.errors.availability.unavailable" => (
            vec![string("capability"), copy_pointer("reason")],
            Ownership::Owned,
        ),
        "std.errors.availability.require" => (vec![string("capability")], Ownership::Owned),
        "std.errors.availability.unsupported" => (
            vec![string("capability"), string("profile")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.builder" => (vec![string("message")], Ownership::Owned),
        "std.errors.diagnostic.with_code" => (
            vec![owned_pointer("builder"), string("code")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.with_domain" => (
            vec![owned_pointer("builder"), copy_pointer("domain")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.with_severity" => (
            vec![owned_pointer("builder"), copy_pointer("severity")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.with_span" => (
            vec![owned_pointer("builder"), pointer("span")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.add_hint" => (
            vec![owned_pointer("builder"), string("hint")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.attach_audit" => (
            vec![owned_pointer("builder"), pointer("audit")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.finish" => (vec![owned_pointer("builder")], Ownership::Owned),
        "std.errors.diagnostic.emit" => (vec![pointer("diagnostic")], Ownership::Owned),
        "std.errors.diagnostic.new_uuid" => (Vec::new(), Ownership::Owned),
        "std.errors.diagnostic.from_error" => (
            vec![
                owned_pointer("error"),
                AbiParameter {
                    name: "into_diagnostic_dictionary".into(),
                    ty: AbiType::Scalar {
                        scalar: AbiScalar::I64,
                    },
                    ownership: Ownership::Copy,
                },
            ],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.redact" => (
            vec![owned_pointer("diagnostic"), copy_pointer("policy")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.render" => (
            vec![pointer("diagnostic"), copy_pointer("style")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.with_cause" => (
            vec![owned_pointer("diagnostic"), owned_pointer("cause")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.with_context" => (
            vec![owned_pointer("diagnostic"), string("key"), pointer("value")],
            Ownership::Owned,
        ),
        "std.errors.diagnostic.with_source" => (
            vec![owned_pointer("diagnostic"), pointer("span")],
            Ownership::Owned,
        ),
        "std.errors.ensure" => (vec![copy_pointer("cond"), pointer("err")], Ownership::Owned),
        "std.errors.ensure_not_null" => (
            vec![owned_pointer("value"), pointer("err")],
            Ownership::Owned,
        ),
        "std.errors.option.none" => (Vec::new(), Ownership::Owned),
        "std.errors.option.some" | "std.errors.result.err" | "std.errors.result.ok" => {
            (vec![owned_pointer("value")], Ownership::Owned)
        }
        "std.errors.result.is_err" | "std.errors.result.is_ok" => {
            (vec![pointer("result")], Ownership::Owned)
        }
        OPTION_AND_THEN
        | "std.errors.option.map"
        | "std.errors.option.ok_or"
        | "std.errors.result.and_then"
        | "std.errors.result.map"
        | "std.errors.result.map_error" => (
            vec![owned_pointer("value"), pointer("closure")],
            Ownership::Owned,
        ),
        "std.errors.result.unwrap_or" => (
            vec![owned_pointer("result"), owned_pointer("fallback")],
            Ownership::Owned,
        ),
        _ => unreachable!("fixed errors ABI"),
    };
    ArtifactAbiContractV3 {
        abi_key: AbiKey::new(format!("abi:value:{path}")),
        owner: AbiOwnerKey::Surface {
            key: SurfaceKey::from_category_path(StdlibCategory::Value, path),
        },
        logical_operation: path.into(),
        calling_convention: CallingConvention::C,
        shape: AbiShape::Explicit {
            parameters,
            result: if matches!(
                path,
                "std.errors.diagnostic.render" | "std.errors.diagnostic.new_uuid"
            ) {
                AbiType::Struct {
                    layout_id: "reml_string_t".into(),
                }
            } else {
                AbiType::Pointer {
                    mutable: true,
                    pointee: "reml_value".into(),
                }
            },
            result_ownership,
            failure: FailureEnvelope::None,
        },
        providers: vec![ArtifactProvider {
            artifact: ArtifactKind::RustStaticlib,
            target: "native".into(),
            feature_condition: Vec::new(),
            symbol: symbol.into(),
            role: ProviderRole::Canonical,
            strength: ArtifactProviderStrength::StrongRust,
            abi_variant: if path == OPTION_AND_THEN {
                "std-errors-adt-v1".into()
            } else if P50_ERRORS_FIRST_VALUES.contains(&path)
                || P50_ERRORS_SECOND_VALUES.contains(&path)
                || P50_ERRORS_THIRD_VALUES.contains(&path)
                || P50_ERRORS_TEST_ONLY_FIRST_VALUES.contains(&path)
                || P50_ERRORS_TEST_ONLY_SECOND_VALUES.contains(&path)
            {
                "std-errors-p50-v1".into()
            } else {
                "std-errors-diagnostic-v1".into()
            },
            source_owner: if path == OPTION_AND_THEN {
                "runtime/src/errors_adt_abi.rs".into()
            } else if path.starts_with("std.errors.ensure")
                || P50_ERRORS_FIRST_VALUES.contains(&path)
                || P50_ERRORS_SECOND_VALUES.contains(&path)
                || P50_ERRORS_THIRD_VALUES.contains(&path)
            {
                "runtime/src/lib.rs".into()
            } else {
                "runtime/src/diagnostics/diagnostic_api.rs".into()
            },
            implementation_hook: None,
        }],
        runtime_owner: if path == OPTION_AND_THEN {
            "runtime/src/errors_adt_abi.rs".into()
        } else {
            "runtime/src/diagnostics".into()
        },
        native_owner: if path == OPTION_AND_THEN {
            "runtime/src/errors_adt_abi.rs".into()
        } else if path.starts_with("std.errors.ensure")
            || P50_ERRORS_FIRST_VALUES.contains(&path)
            || P50_ERRORS_SECOND_VALUES.contains(&path)
            || P50_ERRORS_THIRD_VALUES.contains(&path)
        {
            "runtime/src/lib.rs".into()
        } else {
            "runtime/src/diagnostics/diagnostic_api.rs".into()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_contract_classifies_37_values_24_types_and_40_constructors() {
        let contract = catalog_contract();
        validate_contract_v3(&contract).unwrap();
        assert_eq!(contract.surfaces.len(), 101);
        assert_eq!(contract.frontend.len(), 101);
        assert_eq!(contract.execution.len(), 37);
        assert_eq!(contract.artifact_abis.len(), 35);
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::CustomLlvm { .. }))
                .count(),
            27
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::DirectNative { .. }))
                .count(),
            9
        );
        assert_eq!(
            contract
                .execution
                .iter()
                .filter(|entry| matches!(entry.route, ExecutionRouteV3::Unsupported { .. }))
                .count(),
            1
        );
        assert!(!contract
            .execution
            .iter()
            .any(|entry| matches!(entry.route, ExecutionRouteV3::NotClassified { .. })));
        let diagnostic = contract
            .surfaces
            .iter()
            .find(|surface| surface.key.as_str() == "type:Diagnostic")
            .expect("Diagnostic type");
        let SurfaceDeclaration::Type(TypeDeclaration {
            declaration: TypeDeclarationKind::Record { fields },
            ..
        }) = &diagnostic.declaration
        else {
            panic!("Diagnostic must be a record")
        };
        assert_eq!(fields.len(), 23);
        assert!(fields.iter().any(|field| field.name == "structured_hints"));
        let into_diagnostic = contract
            .surfaces
            .iter()
            .find(|surface| surface.key.as_str() == "type:IntoDiagnostic")
            .expect("IntoDiagnostic trait");
        assert!(matches!(
            &into_diagnostic.declaration,
            SurfaceDeclaration::Type(TypeDeclaration {
                declaration: TypeDeclarationKind::Trait { methods, .. },
                ..
            }) if methods.len() == 1 && methods[0].id == "IntoDiagnostic.into_diagnostic"
        ));
    }
}
