//! 明示選択したテストから候補を作り、承認した候補を適用する。

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use reml_contracts::testing::TestReportV2;
use reml_runtime_core::snapshot_review::{
    require_review_allowed, Candidate, Error, Observation, Scope, CAPTURE_NAME, MIR_CAPTURE,
    NATIVE_CAPTURE,
};
use serde_json::json;

use super::super::test_error;
use super::arguments::{ExecutionArguments, ModeArguments, SelectionArguments};
use reml_contracts::testing::summary::TestRunErrorStage::Setup;

pub(in super::super) struct Proposal {
    destination: PathBuf,
    case_id: String,
    name: String,
}

pub(super) fn prepare(
    mode: &ModeArguments,
    selection: &SelectionArguments,
    execution: &mut ExecutionArguments,
    retry: u32,
) -> Option<Proposal> {
    for key in [CAPTURE_NAME, MIR_CAPTURE, NATIVE_CAPTURE] {
        execution.environment.remove(key);
    }
    let errors = test_error::Context {
        report: &mode.report,
        inputs: &mode.inputs,
        test_id: selection.exact_id.as_deref(),
        compat_main: mode.compat_main,
    };
    if !mode.update_snapshots {
        if mode.snapshot_name.is_some() || mode.candidate.is_some() {
            errors.abort(
                Setup,
                "snapshot.proposal_required",
                "--snapshot-name と --candidate には --update-snapshots が必要です",
            );
        }
        return None;
    }
    require_review_allowed().unwrap_or_else(|error| errors.abort(Setup, error.code, error.message));
    let (Some(case_id), Some(name), Some(destination)) = (
        selection.exact_id.as_deref(),
        mode.snapshot_name.as_deref(),
        mode.candidate.as_deref(),
    ) else {
        errors.abort(
            Setup,
            "snapshot.proposal.selection_required",
            "--id、--snapshot-name、--candidate を指定してください",
        );
    };
    if mode.list
        || mode.compat_main
        || mode.inputs.len() != 1
        || retry > 0
        || !matches!(execution.engine.as_str(), "mir" | "aot")
    {
        errors.abort(
            Setup,
            "snapshot.proposal.invalid_run",
            "候補生成には再試行のない第一級MIRまたはLLVM AOTテスト1件が必要です",
        );
    }
    Scope::Tools
        .filename(name)
        .unwrap_or_else(|error| errors.abort(Setup, error.code, error.message));
    Some(Proposal {
        destination: PathBuf::from(destination),
        case_id: case_id.into(),
        name: name.into(),
    })
}

impl Proposal {
    pub(in super::super) fn start(
        &self,
        environment: &mut BTreeMap<String, String>,
    ) -> Result<tempfile::TempDir, Error> {
        let capture_error =
            |error: std::io::Error| Error::new("snapshot.capture_failed", error.to_string());
        let capture = tempfile::Builder::new()
            .prefix("reml-snapshot-")
            .tempdir()
            .map_err(capture_error)?;
        let absolute = capture.path().canonicalize().map_err(capture_error)?;
        for (key, basename) in [(MIR_CAPTURE, "mir.json"), (NATIVE_CAPTURE, "native.json")] {
            let path = absolute.join(basename);
            let path = path.to_str().ok_or_else(|| {
                Error::new("snapshot.path_invalid", "作業用パスがUTF-8ではありません")
            })?;
            environment.insert(key.into(), path.to_owned());
        }
        environment.insert(CAPTURE_NAME.into(), self.name.clone());
        Ok(capture)
    }

    pub(in super::super) fn finish(
        &self,
        capture: &Path,
        engine: &str,
        report: &TestReportV2,
    ) -> Result<(), Error> {
        let case = report
            .tests
            .iter()
            .find(|case| case.test_id == self.case_id)
            .ok_or_else(|| {
                Error::new("snapshot.capture_missing", "selected case was not reported")
            })?;
        if case.attempts.is_empty()
            || case.diagnostic_code.as_deref().is_some_and(|code| {
                code.starts_with("test.execution.") || code == "test.selection.no_match"
            })
        {
            return Err(Error::new(
                "snapshot.capture_invalid",
                "selected case did not finish a verifiable attempt",
            ));
        }
        let observed = Observation::load(&capture.join("mir.json"))?;
        if engine == "aot" {
            let native = Observation::load(&capture.join("native.json"))?;
            if native != observed {
                return Err(Error::new(
                    "snapshot.capture_divergence",
                    "MIR and LLVM AOT observed different snapshots",
                ));
            }
        }
        let candidate = Candidate::new(&self.case_id, observed)?;
        let digest = candidate.save(&self.destination)?;
        eprintln!(
            "snapshot.candidate_ready: {} sha256={digest}",
            self.destination.display()
        );
        Ok(())
    }
}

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
