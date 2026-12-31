//! 承認した候補を適用する。候補は公式の試験パッケージが作る。

use std::path::Path;

use reml_runtime_core::snapshot_review::{Candidate, Error};
use serde_json::json;

pub(super) fn apply(args: &[String]) -> ! {
    let [_, path, approve, digest] = args else {
        super::super::fail("usage: reml test --apply-snapshot FILE --approve-digest SHA256".into());
    };
    if approve != "--approve-digest" {
        super::super::fail("usage: reml test --apply-snapshot FILE --approve-digest SHA256".into());
    }
    let result = Candidate::load_approved(Path::new(path), digest);
    let (record, success) = match result {
        Ok(candidate) => {
            let result = candidate.apply();
            let (status, diagnostic, success) = match result {
                Ok(status) => (json!(status), None, true),
                Err(error) => (json!("rejected"), Some(error_record(error)), false),
            };
            (
                json!({
                    "status": status, "diagnostic": diagnostic,
                    "case_id": candidate.case_id,
                    "root": candidate.snapshot.root,
                    "name": candidate.snapshot.name,
                    "diff": candidate.diff,
                    "candidate_sha256": digest,
                }),
                success,
            )
        }
        Err(error) => (
            json!({
                "status": "rejected", "diagnostic": error_record(error),
            }),
            false,
        ),
    };
    println!("{record}");
    std::process::exit(if success { 0 } else { 1 });
}

fn error_record(error: Error) -> serde_json::Value {
    json!({"code": error.code, "message": error.message})
}
