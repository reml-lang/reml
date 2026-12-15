//! Owns plan, receipt, and unused arguments and runs capability checks, audit, transport, receipt handling, audit, and output in order.
mod arguments;
mod output;
mod request;
use super::{command_failed, fail, registry_audit};
use reml_execution::registry::{
    auth,
    license_policy::{LicenseDecision, LicenseDecisionStatus, LicensePolicy},
    ownership, prepare_publication, preview_registry_licenses, PreparedPublication,
};
use std::path::Path;

pub(super) fn run(args: &[String]) -> ! {
    let arguments::Arguments {
        plan:
            arguments::PlanOptions {
                project,
                metadata,
                signing_key,
                compatibility,
            },
        transport:
            arguments::TransportOptions {
                registry,
                registry_config,
                registry_dir,
                token,
                network_capability,
            },
        persistence:
            arguments::PersistenceOptions {
                receipt_path,
                audit_log,
            },
        dry_run,
        output,
        license,
        release,
    } = arguments::parse(args);
    if registry.is_some() && registry_dir.is_some() {
        fail("publish.registry.ambiguous".into());
    }
    let destination = registry
        .as_deref()
        .map(|registry| auth::destination(registry, registry_config.as_deref()))
        .transpose()
        .unwrap_or_else(|error| command_failed(error));
    let registry = destination.as_ref().map(|url| url.as_str().to_owned());
    if license.check_registry && (!dry_run || (registry.is_none() && registry_dir.is_none())) {
        fail("publish.license.check_registry_requires_dry_run_and_registry".into());
    }
    let previous = license.previous_check.as_deref().map(read_previous_check);
    let signing_key = signing_key.unwrap_or_else(|| fail("publish.signing_key.missing".into()));
    let mut publication = prepare_publication(
        &project.unwrap_or_else(|| fail("publish.project.missing".into())),
        &metadata.unwrap_or_else(|| fail("publish.metadata.missing".into())),
        &signing_key,
        compatibility,
    )
    .unwrap_or_else(|error| command_failed(error));
    check_release_evidence(release, &publication, audit_log.as_deref())
        .unwrap_or_else(|error| command_failed(error));
    let scope = registry.clone().or_else(|| {
        registry_dir
            .as_deref()
            .map(|root| ownership::file_scope(root).unwrap_or_else(|error| command_failed(error)))
    });
    if let Some(scope) = scope {
        publication
            .bind_destination(&scope, &signing_key)
            .unwrap_or_else(|error| command_failed(error));
    }
    if dry_run {
        let mut decision =
            if let (true, Some(registry)) = (license.check_registry, registry.as_deref()) {
                if !network_capability {
                    command_failed("registry.network.capability_required".into());
                }
                let token = token.or_else(|| destination.as_ref().and_then(auth::credential));
                preview_registry_licenses(
                    registry,
                    token.as_deref(),
                    &publication.plan,
                    &publication.artifact_sha256,
                )
            } else {
                evaluate_offline(
                    &publication,
                    &license,
                    registry.as_deref(),
                    registry_dir.as_deref(),
                )
            }
            .unwrap_or_else(|error| command_failed(error));
        if let Some(previous) = &previous {
            decision.compare_with(previous);
        }
        let code = match decision.status {
            LicenseDecisionStatus::Allowed | LicenseDecisionStatus::Unverified => 0,
            _ => 1,
        };
        publication.plan.license_decision = Some(decision);
        output::plan(&publication.plan, output);
        std::process::exit(code);
    }
    let receipt_registry = registry.clone();
    let mut receipt = if let Some(root) = registry_dir {
        ownership::publish(&root, token.as_deref().unwrap_or_default(), &publication)
            .unwrap_or_else(|error| command_failed(error))
    } else {
        if !network_capability {
            command_failed("registry.network.capability_required".into());
        }
        let audit = audit_log
            .as_deref()
            .unwrap_or_else(|| fail("registry.audit_log.missing".into()));
        let token = token.or_else(|| destination.as_ref().and_then(auth::credential));
        request::send(registry, token, &publication.plan, audit)
    };
    if let Some(decision) = receipt.license_decision.as_mut() {
        if decision.registry.is_none() {
            decision.registry = receipt_registry;
        }
        if let Some(previous) = &previous {
            decision.compare_with(previous);
        }
    }
    request::persist(receipt_path, &receipt);
    if let Some(audit_path) = audit_log {
        let action = match receipt.status.as_str() {
            "rejected" => "publish.rejected",
            "review_required" => "publish.review_required",
            _ => "publish",
        };
        registry_audit::append(
            &audit_path,
            action,
            &receipt.package,
            &receipt.idempotency_key,
        );
    }
    output::receipt(&receipt, output);
    std::process::exit(
        if matches!(receipt.status.as_str(), "published" | "unchanged") {
            0
        } else {
            1
        },
    );
}

fn check_release_evidence(
    options: arguments::ReleaseOptions,
    publication: &PreparedPublication,
    audit: Option<&Path>,
) -> Result<(), String> {
    let (policy, evidence) = match (options.policy, options.evidence) {
        (None, None) => return Ok(()),
        (Some(policy), Some(evidence)) => (policy, evidence),
        _ => return Err("publish.release.inputs_required: --release-policy と --release-evidence を指定してください".into()),
    };
    let policy =
        std::fs::read(policy).map_err(|error| format!("promotion.policy.unavailable: {error}"))?;
    let evidence =
        std::fs::read(evidence).map_err(|error| format!("promotion.input_unavailable: {error}"))?;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|error| error.to_string())?
        .as_secs();
    let decision =
        crate::release_evidence::verify(&evidence, &policy, &publication.artifact_sha256, now)?;
    let document = serde_json::to_value(&decision).map_err(|error| error.to_string())?;
    if let Some(audit) = audit {
        let status = document["status"].as_str().expect("公開判定の状態");
        registry_audit::record_operation(
            audit,
            "publish.release_verify",
            &publication.plan.package,
            status,
            document.clone(),
        );
    }
    if decision.permits_release() {
        Ok(())
    } else {
        Err(format!("publish.release.rejected: {document}"))
    }
}

fn evaluate_offline(
    publication: &PreparedPublication,
    options: &arguments::LicenseOptions,
    registry: Option<&str>,
    registry_dir: Option<&Path>,
) -> Result<LicenseDecision, String> {
    let plan = &publication.plan;
    let unverified = |registry, cause| {
        LicenseDecision::unverified(plan, &publication.artifact_sha256, registry, cause)
    };
    if !options.check_registry && (options.saved_policy.is_some() || options.trust.is_some()) {
        let (Some(policy), Some(trust)) =
            (options.saved_policy.as_deref(), options.trust.as_deref())
        else {
            return unverified(registry, "保存版と検証鍵の両方を指定してください");
        };
        return match LicensePolicy::load_saved(policy, trust, registry) {
            Ok(policy) => {
                let mut decision = policy.evaluate(plan, &publication.artifact_sha256)?;
                decision.policy_source = Some("saved".into());
                Ok(decision)
            }
            Err(error) => unverified(registry, &error),
        };
    }
    if let Some(root) = registry_dir {
        let registry = root.display().to_string();
        return match LicensePolicy::load(Some(root)) {
            Ok(policy) => {
                let mut decision = policy.evaluate(plan, &publication.artifact_sha256)?;
                decision.policy_source = Some("registry".into());
                if decision.registry.is_none() {
                    decision.registry = Some(registry);
                }
                Ok(decision)
            }
            Err(error) => LicenseDecision::unverified(
                plan,
                &publication.artifact_sha256,
                Some(&registry),
                &error,
            ),
        };
    }
    unverified(registry, "検証済みの保存版がありません")
}

fn read_previous_check(path: &Path) -> LicenseDecision {
    let raw = std::fs::read(path).unwrap_or_else(|error| {
        command_failed(format!(
            "publish.license.previous_check_unavailable: {error}"
        ))
    });
    let mut json: serde_json::Value = serde_json::from_slice(&raw).unwrap_or_else(|error| {
        command_failed(format!("publish.license.previous_check_invalid: {error}"))
    });
    if let Some(decision) = json.get_mut("license_decision") {
        json = decision.take();
    }
    serde_json::from_value(json).unwrap_or_else(|error| {
        command_failed(format!("publish.license.previous_check_invalid: {error}"))
    })
}
