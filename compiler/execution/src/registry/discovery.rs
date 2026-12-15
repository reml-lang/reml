//! リリースの公開区分と、検索時点の環境適合を扱う。

use reml_contracts::{build::RunArtifactMetadata, cli::CanonicalTarget};
use reml_runtime_core::config::Manifest;
use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::env::consts::{ARCH, OS};

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub enum CompatibilityLevel {
    Experimental,
    Preview,
    Stable,
}

impl CompatibilityLevel {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "Stable" => Ok(Self::Stable),
            "Preview" => Ok(Self::Preview),
            "Experimental" => Ok(Self::Experimental),
            _ => Err("publish.compatibility_level.invalid: Stable、Preview、Experimental を指定してください".into()),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Preview => "Preview",
            Self::Experimental => "Experimental",
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum ReleaseTarget {
    Native { os: String, arch: String },
    Wasm { target: CanonicalTarget },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct Discovery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) compatibility_level: Option<CompatibilityLevel>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) runtime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) targets: Option<Vec<ReleaseTarget>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) required_capabilities: Option<BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) features: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) dsl_capabilities: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub(crate) effects: BTreeSet<String>,
}

impl Discovery {
    pub(crate) fn for_publication(
        level: CompatibilityLevel,
        built: &RunArtifactMetadata,
        manifest: &Manifest,
    ) -> Self {
        let target = match built.target {
            CanonicalTarget::Native => ReleaseTarget::Native {
                os: OS.into(),
                arch: ARCH.into(),
            },
            target => ReleaseTarget::Wasm { target },
        };
        let dsl_capabilities: BTreeSet<_> = manifest
            .dsl
            .values()
            .flat_map(|entry| entry.capabilities.iter().map(|id| id.0.clone()))
            .collect();
        let required_capabilities = manifest
            .project
            .capabilities
            .iter()
            .map(|id| id.0.clone())
            .chain(
                manifest
                    .run
                    .target
                    .capabilities
                    .iter()
                    .map(|entry| entry.id.0.clone()),
            )
            .chain(dsl_capabilities.iter().cloned())
            .collect();
        let features = manifest
            .dsl
            .keys()
            .cloned()
            .chain(
                manifest
                    .dsl
                    .values()
                    .flat_map(|entry| entry.exports.iter().map(|export| export.name.clone())),
            )
            .chain(manifest.plugin.entrypoints.iter().cloned())
            .collect();
        let effects = manifest
            .dsl
            .values()
            .flat_map(|entry| entry.expect_effects.iter().flatten().cloned())
            .collect();
        Self {
            compatibility_level: Some(level),
            runtime: Some(format!("={}", built.compiler_version)),
            targets: Some(vec![target]),
            required_capabilities: Some(required_capabilities),
            features,
            dsl_capabilities,
            effects,
        }
    }
}

#[derive(Deserialize)]
struct Index {
    packages: BTreeMap<String, Vec<Release>>,
}

#[derive(Deserialize)]
struct Release {
    version: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    discovery: Option<serde_json::Value>,
    #[serde(default)]
    downloads_last_30d: Option<u64>,
    #[serde(default)]
    yanked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Compatible,
    RequiresApproval,
    Unverified,
    Excluded,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compatible => "条件に適合",
            Self::RequiresApproval => "要承認",
            Self::Unverified => "未確認",
            Self::Excluded => "対象外",
        }
    }
}

#[derive(Serialize)]
pub struct Environment {
    pub runtime: Version,
    os: &'static str,
    arch: &'static str,
    wasm: bool,
    approved_capabilities: BTreeSet<String>,
}

impl Environment {
    pub fn current(
        runtime: Version,
        allow_wasm: bool,
        approved_capabilities: BTreeSet<String>,
    ) -> Self {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        Self {
            runtime,
            os: OS,
            arch: ARCH,
            wasm: allow_wasm && wasmtime::Engine::new(&config).is_ok(),
            approved_capabilities,
        }
    }
}

#[derive(Serialize)]
pub struct ResultRow {
    pub package: String,
    pub version: String,
    pub compatibility_level: Option<CompatibilityLevel>,
    pub status: Status,
    pub reasons: Vec<String>,
    pub matches: Vec<String>,
    pub downloads_last_30d: Option<u64>,
    pub(crate) score: u32,
}

pub fn search(
    index: &[u8],
    query: &str,
    capability: Option<&str>,
    effect: Option<&str>,
    environment: &Environment,
    suggest: bool,
) -> Result<Vec<ResultRow>, String> {
    let index: Index = serde_json::from_slice(index)
        .map_err(|error| format!("registry.search.index_invalid: {error}"))?;
    let terms: BTreeSet<_> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut rows = Vec::new();
    for (package, releases) in index.packages {
        for release in releases {
            let discovery = release
                .discovery
                .as_ref()
                .and_then(|value| Discovery::deserialize(value).ok());
            let Some((score, matches)) = relevance(
                &terms,
                &package,
                release.description.as_deref(),
                discovery.as_ref(),
                capability,
                effect,
            ) else {
                continue;
            };
            let (status, reasons) = assess(&release, discovery.as_ref(), environment);
            if suggest && status != Status::Compatible {
                continue;
            }
            rows.push(ResultRow {
                package: package.clone(),
                version: release.version,
                compatibility_level: release
                    .discovery
                    .as_ref()
                    .and_then(|value| value.get("compatibility_level"))
                    .and_then(|value| CompatibilityLevel::deserialize(value).ok()),
                status,
                reasons,
                matches,
                downloads_last_30d: release.downloads_last_30d,
                score,
            });
        }
    }
    rows.sort_by(|left, right| {
        left.status
            .cmp(&right.status)
            .then_with(|| right.score.cmp(&left.score))
            .then_with(|| right.compatibility_level.cmp(&left.compatibility_level))
            .then_with(|| left.package.cmp(&right.package))
            .then_with(|| {
                Version::parse(&right.version)
                    .ok()
                    .cmp(&Version::parse(&left.version).ok())
            })
            .then_with(|| left.version.cmp(&right.version))
    });
    Ok(rows)
}

fn relevance(
    terms: &BTreeSet<String>,
    package: &str,
    description: Option<&str>,
    discovery: Option<&Discovery>,
    capability: Option<&str>,
    effect: Option<&str>,
) -> Option<(u32, Vec<String>)> {
    let mut score = 0;
    let mut matches = Vec::new();
    if let Some(capability) = capability {
        if !discovery?.dsl_capabilities.contains(capability) {
            return None;
        }
        score += 8;
        matches.push(format!("DSL Capabilityの一致 {capability}"));
    }
    if let Some(effect) = effect {
        if !discovery?.effects.contains(effect) {
            return None;
        }
        score += 8;
        matches.push(format!("効果の一致 {effect}"));
    }
    let name = package.to_lowercase();
    let description = description.unwrap_or_default().to_lowercase();
    for term in terms {
        let feature = discovery.and_then(|item| {
            item.features
                .iter()
                .chain(&item.dsl_capabilities)
                .chain(&item.effects)
                .find(|feature| feature.to_lowercase() == *term)
        });
        let (weight, explanation) = if let Some(feature) = feature {
            (8, format!("機能の一致 {feature}"))
        } else if name == *term {
            (6, format!("パッケージ名の一致 {package}"))
        } else if name.contains(term) {
            (3, format!("パッケージ名に含む語 {term}"))
        } else if description.contains(term) {
            (1, format!("説明に含む語 {term}"))
        } else {
            return None;
        };
        score += weight;
        matches.push(explanation);
    }
    Some((score, matches))
}

fn assess(
    release: &Release,
    metadata: Option<&Discovery>,
    environment: &Environment,
) -> (Status, Vec<String>) {
    let reason = |status, message| (status, vec![message]);
    if release.yanked {
        return reason(Status::Excluded, "公開取り下げ済み".into());
    }
    if Version::parse(&release.version).is_err() {
        return reason(Status::Unverified, "リリースの版を確認できません".into());
    }
    let Some(metadata) = metadata else {
        return reason(
            Status::Unverified,
            "適合判定に必要な配布情報がありません".into(),
        );
    };
    let Some(runtime) = metadata
        .runtime
        .as_deref()
        .and_then(|value| VersionReq::parse(value).ok())
    else {
        return reason(
            Status::Unverified,
            "対応するRemlランタイムの版を確認できません".into(),
        );
    };
    if !runtime.matches(&environment.runtime) {
        return reason(
            Status::Excluded,
            format!(
                "Reml {} は対応範囲 {} の対象外です",
                environment.runtime, runtime
            ),
        );
    }
    let Some(targets) = metadata
        .targets
        .as_ref()
        .filter(|targets| !targets.is_empty())
    else {
        return reason(
            Status::Unverified,
            "成果物の対応ターゲットを確認できません".into(),
        );
    };
    let target = targets.iter().find_map(|target| match target {
        ReleaseTarget::Native { os, arch } if os == environment.os && arch == environment.arch => {
            Some(format!("{arch}-{os} のネイティブ成果物に対応"))
        }
        ReleaseTarget::Wasm { target }
            if environment.wasm && *target != CanonicalTarget::Native =>
        {
            Some(format!("Wasm成果物 {} に対応", target.as_str()))
        }
        _ => None,
    });
    let Some(target) = target else {
        return reason(
            Status::Excluded,
            format!(
                "{}-{} とWasm実行可否（{}）に合う成果物がありません",
                environment.arch,
                environment.os,
                if environment.wasm { "対応" } else { "無効" }
            ),
        );
    };
    let Some(required) = &metadata.required_capabilities else {
        return reason(
            Status::Unverified,
            "必要なCapabilityを確認できません".into(),
        );
    };
    if required
        .iter()
        .any(|id| !reml_mir::is_canonical_capability_id(id))
    {
        return reason(
            Status::Unverified,
            "宣言されたCapabilityの識別子を確認できません".into(),
        );
    }
    let missing: Vec<_> = required
        .difference(&environment.approved_capabilities)
        .cloned()
        .collect();
    if !missing.is_empty() {
        return (
            Status::RequiresApproval,
            vec![
                target,
                format!("承認が必要なCapability {}", missing.join(", ")),
            ],
        );
    }
    (
        Status::Compatible,
        vec![target, "必要なCapabilityは承認済み".into()],
    )
}
