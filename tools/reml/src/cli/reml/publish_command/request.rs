//! Uses the existing transport temporary files and receipt transaction, borrowing the plan and receipt from the entry point.
use super::super::{command_failed, fail, registry_audit};
use reml_execution::registry::{
    publish_with_retries, write_json_transaction, PublishPlan, PublishReceipt,
};
use std::path::{Path, PathBuf};

pub(super) fn send(
    registry: Option<String>,
    token: Option<String>,
    plan: &PublishPlan,
    audit: &Path,
) -> PublishReceipt {
    publish_with_retries(
        &registry.unwrap_or_else(|| fail("registry.url.missing".into())),
        &token.unwrap_or_else(|| command_failed("registry.auth.login_required".into())),
        plan,
        |attempt, result, elapsed_micros| registry_audit::record_operation(
            audit, "registry.publish.attempt", &plan.package, result,
            serde_json::json!({"attempt":attempt, "idempotency_key":plan.idempotency_key, "elapsed_micros":elapsed_micros}),
        ),
    )
    .unwrap_or_else(|error| command_failed(error))
}

pub(super) fn persist(receipt_path: Option<PathBuf>, receipt: &PublishReceipt) {
    if let Some(path) = receipt_path {
        write_json_transaction(&path, receipt).unwrap_or_else(|error| command_failed(error));
    }
}
