//! Versioned registry contract for the canonical Reml language profile.
//!
//! Separates accepted compatibility forms from canonical output so the parser, formatter,
//! diagnostics, and LSP can refer to the same identity.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

pub const CANONICAL_LANGUAGE_PROFILE_SCHEMA: &str = "reml.canonical-language-profile/1";
pub const CANONICAL_LANGUAGE_PROFILE_ID: &str = "reml.canonical";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SemanticRole {
    ProfileMode,
    FormatterResultStatus,
    AssignmentOperator,
    LambdaBodySeparator,
    LambdaForm,
    RecordLiteralFieldSeparator,
    EffectInvocationKeyword,
    MatchGuardKeyword,
    AttributeName,
    AttributeArgumentName,
    BuiltinTypeName,
    PathAnchor,
    ModuleDescendSeparator,
    StaticSlotSeparator,
    RuntimeMemberSeparator,
    WitnessOwner,
    GenericTypeOwner,
    EffectOperationSeparator,
    StaticItemImport,
    DeclarationOwnership,
    TraitMethodCall,
    TraitAssociatedFunctionCall,
    InherentMethodCall,
    InherentAssociatedFunctionCall,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AliasStability {
    Compatibility,
    EditionGated,
    Rejected,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FixKind {
    TokenRewrite,
    SyntaxRewrite,
    SemanticEdit,
    Manual,
}

/// Stages at which compatibility forms can produce diagnostics.
///
/// When no registry is supplied, `ProvenanceOnly` records observed forms without
/// triggering warnings, strict errors, or FixIts.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticLifecycle {
    #[default]
    ProvenanceOnly,
    Warning,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanonicalEntry {
    pub id: String,
    pub construct: String,
    pub role: SemanticRole,
    pub canonical_spelling: String,
    pub owners: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CompatibilityAlias {
    pub id: String,
    pub construct: String,
    pub role: SemanticRole,
    pub spelling: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_id: Option<String>,
    pub stability: AliasStability,
    pub diagnostic_code: String,
    pub fix_kind: FixKind,
    #[serde(default)]
    pub diagnostic_lifecycle: DiagnosticLifecycle,
    pub since_profile_version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remove_after_profile_version: Option<u32>,
    #[serde(default)]
    pub removal_authorized: bool,
    pub owners: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanonicalLanguageProfile {
    pub schema: String,
    pub profile_id: String,
    pub version: u32,
    pub edition: String,
    pub entries: Vec<CanonicalEntry>,
    pub aliases: Vec<CompatibilityAlias>,
    #[serde(default)]
    pub imports: Vec<RegistryImport>,
    #[serde(default)]
    pub decision_bindings: Vec<DecisionBinding>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RegistryImport {
    pub id: String,
    pub schema: String,
    pub source: String,
    pub classification_source: String,
    pub expected_entries: u32,
    pub owner: String,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DecisionBinding {
    pub decision_id: String,
    #[serde(default)]
    pub entry_ids: Vec<String>,
    #[serde(default)]
    pub alias_ids: Vec<String>,
    #[serde(default)]
    pub import_ids: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistryValidationError {
    pub code: &'static str,
    pub path: String,
    pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactAlias {
    pub spelling: String,
    pub stability: AliasStability,
    pub diagnostic_code: String,
    pub fix_kind: FixKind,
    pub diagnostic_lifecycle: DiagnosticLifecycle,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactCanonicalEntry {
    pub id: String,
    pub role: SemanticRole,
    pub canonical_spelling: String,
    pub aliases: Vec<CompactAlias>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactCanonicalProfile {
    pub schema: String,
    pub profile_id: String,
    pub version: u32,
    pub edition: String,
    pub entries: Vec<CompactCanonicalEntry>,
    pub manual_migrations: Vec<CompactManualMigration>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactManualMigration {
    pub id: String,
    pub construct: String,
    pub role: SemanticRole,
    pub spelling: String,
    pub diagnostic_code: String,
    pub diagnostic_lifecycle: DiagnosticLifecycle,
}

impl RegistryValidationError {
    fn new(code: &'static str, path: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            code,
            path: path.into(),
            detail: detail.into(),
        }
    }
}

pub fn registry() -> CanonicalLanguageProfile {
    CanonicalLanguageProfile::decode_and_validate(include_str!(
        "../data/canonical_language_profile_v1.json"
    ))
    .expect("checked-in canonical language profileは有効であること")
}

/// 解決済みの基本型を、ソースに書く正準名で表示する。
pub fn builtin_type_source_name(label: &str) -> Option<&'static str> {
    Some(match label {
        "Int8" => "i8",
        "Int16" => "i16",
        "Int32" => "i32",
        "Int64" => "i64",
        "UInt8" => "u8",
        "UInt16" => "u16",
        "UInt32" => "u32",
        "UInt64" => "u64",
        "Float32" => "f32",
        "Float64" => "f64",
        "Int" => "int",
        "UInt" => "uint",
        "Float" => "float",
        "Bool" => "bool",
        "Char" => "char",
        "Str" => "string",
        "Bytes" => "bytes",
        _ => return None,
    })
}

impl CanonicalLanguageProfile {
    pub fn decode_and_validate(input: &str) -> Result<Self, Vec<RegistryValidationError>> {
        let profile = serde_json::from_str::<Self>(input).map_err(|error| {
            vec![RegistryValidationError::new(
                "language.canonical.decode_failed",
                "$",
                error.to_string(),
            )]
        })?;
        profile.validate()?;
        Ok(profile)
    }

    pub fn validate(&self) -> Result<(), Vec<RegistryValidationError>> {
        let mut errors = Vec::new();
        if self.schema != CANONICAL_LANGUAGE_PROFILE_SCHEMA {
            errors.push(RegistryValidationError::new(
                "language.canonical.schema_unsupported",
                "$.schema",
                &self.schema,
            ));
        }
        if self.profile_id != CANONICAL_LANGUAGE_PROFILE_ID {
            errors.push(RegistryValidationError::new(
                "language.canonical.profile_mismatch",
                "$.profileId",
                &self.profile_id,
            ));
        }
        if self.version == 0 || self.edition.trim().is_empty() {
            errors.push(RegistryValidationError::new(
                "language.canonical.profile_identity_invalid",
                "$",
                "versionは1以上、editionは非空である必要があります",
            ));
        }

        let mut ids = BTreeSet::new();
        let mut canonical_keys = BTreeSet::new();
        let mut entries = BTreeMap::new();
        for (index, entry) in self.entries.iter().enumerate() {
            let path = format!("$.entries[{index}]");
            if !ids.insert(entry.id.as_str()) {
                errors.push(RegistryValidationError::new(
                    "language.canonical.duplicate_id",
                    format!("{path}.id"),
                    &entry.id,
                ));
            }
            let key = (entry.construct.as_str(), entry.role);
            if !canonical_keys.insert(key) {
                errors.push(RegistryValidationError::new(
                    "language.canonical.multiple_writer",
                    path.clone(),
                    format!("{} / {:?}", entry.construct, entry.role),
                ));
            }
            if entry.id.trim().is_empty()
                || entry.construct.trim().is_empty()
                || entry.canonical_spelling.trim().is_empty()
                || entry.owners.is_empty()
                || entry.owners.iter().any(|owner| owner.trim().is_empty())
            {
                errors.push(RegistryValidationError::new(
                    "language.canonical.entry_incomplete",
                    path,
                    &entry.id,
                ));
            }
            entries.insert(entry.id.as_str(), entry);
        }

        let mut aliases = BTreeMap::new();
        for (index, alias) in self.aliases.iter().enumerate() {
            let path = format!("$.aliases[{index}]");
            if !ids.insert(alias.id.as_str()) {
                errors.push(RegistryValidationError::new(
                    "language.canonical.duplicate_id",
                    format!("{path}.id"),
                    &alias.id,
                ));
            }
            if alias.id.trim().is_empty()
                || alias.construct.trim().is_empty()
                || alias.spelling.trim().is_empty()
                || alias.diagnostic_code.trim().is_empty()
                || alias.owners.is_empty()
                || alias.owners.iter().any(|owner| owner.trim().is_empty())
            {
                errors.push(RegistryValidationError::new(
                    "language.canonical.alias_incomplete",
                    path.clone(),
                    &alias.id,
                ));
            }
            if alias
                .remove_after_profile_version
                .is_some_and(|remove_after| remove_after <= alias.since_profile_version)
            {
                errors.push(RegistryValidationError::new(
                    "language.canonical.lifecycle_inverted",
                    format!("{path}.removeAfterProfileVersion"),
                    &alias.id,
                ));
            }
            if alias.removal_authorized
                && (alias.remove_after_profile_version.is_none()
                    || alias.stability != AliasStability::Rejected)
            {
                errors.push(RegistryValidationError::new(
                    "language.canonical.removal_not_ready",
                    format!("{path}.removalAuthorized"),
                    "削除承認にはrejected状態とremoveAfterProfileVersionが必要です",
                ));
            }
            if alias.fix_kind == FixKind::Manual && alias.redirect_id.is_some() {
                errors.push(RegistryValidationError::new(
                    "language.canonical.manual_redirect_forbidden",
                    format!("{path}.redirectId"),
                    &alias.id,
                ));
            }
            if alias.fix_kind != FixKind::Manual && alias.redirect_id.is_none() {
                errors.push(RegistryValidationError::new(
                    "language.canonical.redirect_required",
                    format!("{path}.redirectId"),
                    &alias.id,
                ));
            }
            aliases.insert(alias.id.as_str(), alias);
        }

        let mut import_ids = BTreeSet::new();
        for (index, import) in self.imports.iter().enumerate() {
            if import.id.trim().is_empty()
                || import.schema.trim().is_empty()
                || import.source.trim().is_empty()
                || import.classification_source.trim().is_empty()
                || import.expected_entries == 0
                || import.owner.trim().is_empty()
                || !import_ids.insert(import.id.as_str())
            {
                errors.push(RegistryValidationError::new(
                    "language.canonical.import_invalid",
                    format!("$.imports[{index}]"),
                    &import.id,
                ));
            }
        }

        if !self.decision_bindings.is_empty() {
            let expected_decisions = (1..=13)
                .map(|number| format!("RCLP-D{number:03}"))
                .collect::<BTreeSet<_>>();
            let mut actual_decisions = BTreeSet::new();
            let mut covered_ids = BTreeSet::new();
            for (index, binding) in self.decision_bindings.iter().enumerate() {
                let path = format!("$.decisionBindings[{index}]");
                if !actual_decisions.insert(binding.decision_id.clone()) {
                    errors.push(RegistryValidationError::new(
                        "language.canonical.duplicate_decision_binding",
                        format!("{path}.decisionId"),
                        &binding.decision_id,
                    ));
                }
                if binding.entry_ids.is_empty()
                    && binding.alias_ids.is_empty()
                    && binding.import_ids.is_empty()
                {
                    errors.push(RegistryValidationError::new(
                        "language.canonical.empty_decision_binding",
                        path.clone(),
                        &binding.decision_id,
                    ));
                }
                for id in binding.entry_ids.iter().chain(&binding.alias_ids) {
                    if !ids.contains(id.as_str()) {
                        errors.push(RegistryValidationError::new(
                            "language.canonical.unknown_decision_reference",
                            path.clone(),
                            id,
                        ));
                    }
                    covered_ids.insert(id.as_str());
                }
                for id in &binding.import_ids {
                    if !import_ids.contains(id.as_str()) {
                        errors.push(RegistryValidationError::new(
                            "language.canonical.unknown_decision_reference",
                            path.clone(),
                            id,
                        ));
                    }
                    covered_ids.insert(id.as_str());
                }
            }
            if actual_decisions != expected_decisions {
                errors.push(RegistryValidationError::new(
                    "language.canonical.decision_coverage_mismatch",
                    "$.decisionBindings",
                    format!("expected {expected_decisions:?}, actual {actual_decisions:?}"),
                ));
            }
            for id in ids.iter().chain(import_ids.iter()) {
                if !covered_ids.contains(id) {
                    errors.push(RegistryValidationError::new(
                        "language.canonical.unbound_registry_entry",
                        "$.decisionBindings",
                        *id,
                    ));
                }
            }
        }

        let mut spelling_targets = BTreeMap::new();
        for (index, alias) in self.aliases.iter().enumerate() {
            let Some(target) = resolve_alias_target(alias, &entries, &aliases, &mut errors) else {
                continue;
            };
            if target.construct != alias.construct || target.role != alias.role {
                errors.push(RegistryValidationError::new(
                    "language.canonical.role_conflict",
                    format!("$.aliases[{index}].redirectId"),
                    format!("{} -> {}", alias.id, target.id),
                ));
            }
            let spelling_key = (alias.role, alias.spelling.as_str());
            if let Some(previous) = spelling_targets.insert(spelling_key, target.id.as_str()) {
                if previous != target.id {
                    errors.push(RegistryValidationError::new(
                        "language.canonical.role_conflict",
                        format!("$.aliases[{index}].spelling"),
                        format!(
                            "{} resolves to both {previous} and {}",
                            alias.spelling, target.id
                        ),
                    ));
                }
            }
        }

        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// Generates a compact, deterministic projection for AI tools, the CLI, and documentation generators.
    pub fn compact_projection(&self) -> CompactCanonicalProfile {
        let canonical_ids = self
            .entries
            .iter()
            .map(|entry| (entry.id.as_str(), entry.id.as_str()))
            .collect::<BTreeMap<_, _>>();
        let alias_redirects = self
            .aliases
            .iter()
            .filter_map(|alias| {
                alias
                    .redirect_id
                    .as_deref()
                    .map(|target| (alias.id.as_str(), target))
            })
            .collect::<BTreeMap<_, _>>();
        let mut entries = self
            .entries
            .iter()
            .map(|entry| {
                let mut aliases = self
                    .aliases
                    .iter()
                    .filter(|alias| {
                        ultimate_redirect_id(alias, &canonical_ids, &alias_redirects)
                            == Some(entry.id.as_str())
                    })
                    .map(|alias| CompactAlias {
                        spelling: alias.spelling.clone(),
                        stability: alias.stability,
                        diagnostic_code: alias.diagnostic_code.clone(),
                        fix_kind: alias.fix_kind,
                        diagnostic_lifecycle: alias.diagnostic_lifecycle,
                    })
                    .collect::<Vec<_>>();
                aliases.sort_by(|left, right| left.spelling.cmp(&right.spelling));
                CompactCanonicalEntry {
                    id: entry.id.clone(),
                    role: entry.role,
                    canonical_spelling: entry.canonical_spelling.clone(),
                    aliases,
                }
            })
            .collect::<Vec<_>>();
        entries.sort_by(|left, right| left.id.cmp(&right.id));
        let mut manual_migrations = self
            .aliases
            .iter()
            .filter(|alias| alias.fix_kind == FixKind::Manual)
            .map(|alias| CompactManualMigration {
                id: alias.id.clone(),
                construct: alias.construct.clone(),
                role: alias.role,
                spelling: alias.spelling.clone(),
                diagnostic_code: alias.diagnostic_code.clone(),
                diagnostic_lifecycle: alias.diagnostic_lifecycle,
            })
            .collect::<Vec<_>>();
        manual_migrations.sort_by(|left, right| left.id.cmp(&right.id));
        CompactCanonicalProfile {
            schema: self.schema.clone(),
            profile_id: self.profile_id.clone(),
            version: self.version,
            edition: self.edition.clone(),
            entries,
            manual_migrations,
        }
    }

    /// Generates a human-readable Markdown table for review from the same registry.
    pub fn human_projection(&self) -> String {
        let mut output = format!(
            "# {} / {}\n\n| entry | role | canonical | compatibility |\n| --- | --- | --- | --- |\n",
            self.profile_id, self.version
        );
        let projection = self.compact_projection();
        for entry in projection.entries {
            let aliases = entry
                .aliases
                .iter()
                // 表の区切りと取り違えないように、綴りの縦棒を避ける。
                .map(|alias| alias.spelling.replace('|', "\\|"))
                .collect::<Vec<_>>()
                .join(", ");
            output.push_str(&format!(
                "| `{}` | `{:?}` | `{}` | {} |\n",
                entry.id, entry.role, entry.canonical_spelling, aliases
            ));
        }
        if !projection.manual_migrations.is_empty() {
            output.push_str("\n## manual / semantic migration\n\n");
            for migration in projection.manual_migrations {
                output.push_str(&format!(
                    "- `{}` (`{:?}`): `{}`\n",
                    migration.id, migration.role, migration.spelling
                ));
            }
        }
        output
    }
}

fn ultimate_redirect_id<'a>(
    alias: &'a CompatibilityAlias,
    canonical_ids: &BTreeMap<&'a str, &'a str>,
    alias_redirects: &BTreeMap<&'a str, &'a str>,
) -> Option<&'a str> {
    let mut target = alias.redirect_id.as_deref()?;
    let mut visited = BTreeSet::new();
    while visited.insert(target) {
        if let Some(canonical) = canonical_ids.get(target) {
            return Some(*canonical);
        }
        target = *alias_redirects.get(target)?;
    }
    None
}

fn resolve_alias_target<'a>(
    alias: &'a CompatibilityAlias,
    entries: &BTreeMap<&str, &'a CanonicalEntry>,
    aliases: &BTreeMap<&str, &'a CompatibilityAlias>,
    errors: &mut Vec<RegistryValidationError>,
) -> Option<&'a CanonicalEntry> {
    let mut target_id = alias.redirect_id.as_deref()?;
    let mut visited = BTreeSet::from([alias.id.as_str()]);
    loop {
        if let Some(entry) = entries.get(target_id) {
            return Some(*entry);
        }
        let Some(next_alias) = aliases.get(target_id) else {
            errors.push(RegistryValidationError::new(
                "language.canonical.unknown_redirect",
                format!("$.aliases[{}].redirectId", alias.id),
                target_id,
            ));
            return None;
        };
        if !visited.insert(next_alias.id.as_str()) {
            errors.push(RegistryValidationError::new(
                "language.canonical.alias_cycle",
                format!("$.aliases[{}].redirectId", alias.id),
                next_alias.id.as_str(),
            ));
            return None;
        }
        let Some(next_target) = next_alias.redirect_id.as_deref() else {
            errors.push(RegistryValidationError::new(
                "language.canonical.redirect_ends_at_manual_alias",
                format!("$.aliases[{}].redirectId", alias.id),
                next_alias.id.as_str(),
            ));
            return None;
        };
        target_id = next_target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error_codes(input: &str) -> BTreeSet<&'static str> {
        CanonicalLanguageProfile::decode_and_validate(input)
            .expect_err("invalid fixture must fail")
            .into_iter()
            .map(|error| error.code)
            .collect()
    }

    #[test]
    fn checked_registry_is_valid() {
        let profile = registry();
        assert_eq!(profile.schema, CANONICAL_LANGUAGE_PROFILE_SCHEMA);
        assert_eq!(profile.version, 7);
        assert!(profile.entries.len() >= 30);
        assert_eq!(
            profile
                .aliases
                .iter()
                .filter(|alias| alias.role != SemanticRole::BuiltinTypeName)
                .map(|alias| alias.id.as_str())
                .collect::<Vec<_>>(),
            [
                "compat.declaration.conductor",
                "compat.lambda.arrow",
                "compat.lambda.bar",
                "compat.path.root-anchor",
                "compat.path.builtin-anchor",
                "compat.path.leading-colons",
                "compat.path.implicit-domain",
                "compat.path.module-leading-colons",
                "compat.path.module-import-anchor",
                "compat.path.import-slot",
                "compat.path.selection-separator",
                "compat.path.generic-type-owner-separator",
            ]
        );
    }

    #[test]
    fn public_schema_fixture_is_valid() {
        let profile = CanonicalLanguageProfile::decode_and_validate(include_str!(
            "../../../tests/examples/schema/canonical-language-profile-v1.json"
        ))
        .expect("public fixture valid");
        assert_eq!(
            profile.aliases[0].diagnostic_lifecycle,
            DiagnosticLifecycle::Warning
        );
    }

    #[test]
    fn diagnostic_lifecycle_defaults_fail_closed() {
        let input =
            include_str!("../../../tests/examples/schema/canonical-language-profile-v1.json")
                .replace("\n      \"diagnosticLifecycle\": \"warning\",", "");
        let profile = CanonicalLanguageProfile::decode_and_validate(&input)
            .expect("legacy registry without lifecycle remains readable");
        assert_eq!(
            profile.aliases[0].diagnostic_lifecycle,
            DiagnosticLifecycle::ProvenanceOnly
        );
    }

    #[test]
    fn alias_cycle_is_rejected() {
        assert!(error_codes(include_str!(
            "../../../tests/examples/schema/canonical-language-profile-v1.invalid-alias-cycle.json"
        ))
        .contains("language.canonical.alias_cycle"));
    }

    #[test]
    fn multiple_writer_is_rejected() {
        assert!(error_codes(include_str!(
            "../../../tests/examples/schema/canonical-language-profile-v1.invalid-multiple-writer.json"
        ))
        .contains("language.canonical.multiple_writer"));
    }

    #[test]
    fn lifecycle_inversion_is_rejected() {
        assert!(error_codes(include_str!(
            "../../../tests/examples/schema/canonical-language-profile-v1.invalid-lifecycle.json"
        ))
        .contains("language.canonical.lifecycle_inverted"));
    }

    #[test]
    fn removal_requires_rejected_state_and_explicit_deadline() {
        let mut profile = registry();
        profile.aliases[0].stability = AliasStability::Compatibility;
        profile.aliases[0].removal_authorized = true;
        let errors = profile.validate().expect_err("premature removal must fail");
        assert!(errors
            .iter()
            .any(|error| error.code == "language.canonical.removal_not_ready"));
        let registry = registry();
        assert!(registry.aliases.iter().any(|alias| {
            alias.id == "compat.declaration.conductor" && alias.removal_authorized
        }));
    }

    #[test]
    fn unknown_role_is_rejected_during_decode() {
        assert!(error_codes(include_str!(
            "../../../tests/examples/schema/canonical-language-profile-v1.invalid-unknown-role.json"
        ))
        .contains("language.canonical.decode_failed"));
    }

    #[test]
    fn compact_and_human_projections_are_deterministic() {
        let profile = registry();
        let first = serde_json::to_string(&profile.compact_projection()).unwrap();
        let second = serde_json::to_string(&profile.compact_projection()).unwrap();
        assert_eq!(first, second);
        assert!(first.contains("\"canonicalSpelling\":\"string\""));

        let human = profile.human_projection();
        assert!(human.contains("| `type.str` | `BuiltinTypeName` | `string` |"));
        assert!(profile.aliases.iter().all(|alias| !alias.id.starts_with("compat.type.")));
        assert!(human
            .contains("| `syntax.lambda.expression-body` | `LambdaBodySeparator` | `=` | => |"));
        assert!(human.contains(
            r"| `syntax.lambda.untyped-form` | `LambdaForm` | `(params) => body` | \|params\| body |"
        ));
        // 既存の構文や用途付き型の登録は過去のスナップショットと照合する。
        let migrated_ids = profile
            .aliases
            .iter()
            .filter(|alias| {
                matches!(
                    alias.role,
                    SemanticRole::BuiltinTypeName
                        | SemanticRole::LambdaBodySeparator
                        | SemanticRole::LambdaForm
                )
            })
            .filter_map(|alias| alias.redirect_id.as_deref())
            // 旧型名を廃止した行は、旧スナップショットと正準名が異なる。
            .chain(
                profile
                    .entries
                    .iter()
                    .filter(|entry| {
                        entry.role == SemanticRole::BuiltinTypeName
                            && entry
                                .canonical_spelling
                                .starts_with(|ch: char| ch.is_ascii_lowercase())
                    })
                    .map(|entry| entry.id.as_str()),
            )
            .collect::<BTreeSet<_>>();
        let unaffected_rows = |text: &str| {
            text.lines()
                .filter(|line| {
                    !line
                        .strip_prefix("| `")
                        .and_then(|row| row.split_once('`'))
                        .is_some_and(|(id, _)| migrated_ids.contains(id))
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        let mut previous = include_str!("../tests/fixtures/profiles/RPME-canonical-profile-v5.md")
            .replacen("# reml.canonical / 5", "# reml.canonical / 7", 1);
        // size_t と ptrdiff_t は std.interop の型で、旧名は組み込みから外れた。
        for (id, name) in [("type.c-size", "CSize"), ("type.c-ptr-diff", "CPtrDiff")] {
            let row = format!("| `{id}` | `BuiltinTypeName` | `{name}` |  |\n");
            assert_eq!(previous.matches(&row).count(), 1);
            assert!(!human.contains(&format!("`{name}`")));
            assert!(builtin_type_source_name(name).is_none());
            previous = previous.replacen(&row, "", 1);
        }
        assert_eq!(unaffected_rows(&human), unaffected_rows(&previous));
    }

    #[test]
    fn retired_stdlib_compatibility_catalog_is_empty_and_not_imported() {
        let profile = registry();
        let catalog: serde_json::Value = serde_json::from_str(include_str!(
            "../data/stdlib/logical/compatibility-catalog.json"
        ))
        .unwrap();
        assert!(profile
            .imports
            .iter()
            .all(|entry| entry.id != "stdlib.compatibility"));
        assert_eq!(catalog["entries"].as_array().map(Vec::len), Some(0));
    }
}
