//! 実際に参照されたランタイムプロファイルを検証済みMIRから報告する。

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use reml_api_ids::StdApiId;
use reml_contracts::build::RuntimeProfileSelection;
use reml_contracts::execution::ExecutionDiagnostic;
use reml_contracts::stdlib::v3::{runtime_profile_operation, NATIVE_FIXTURE_PROVIDER};
use reml_mir::MirDebugInfo;
use serde_json::{json, Value};

struct Reference<'a> {
    profile: &'static str,
    api: &'static str,
    function: &'a str,
    expression: &'a Value,
}

fn references(module: &Value) -> impl Iterator<Item = Reference<'_>> {
    module["functions"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|function| {
            let name = function["name"].as_str().unwrap_or_default();
            function["exprs"]
                .as_array()
                .into_iter()
                .flatten()
                .rev()
                .filter_map(move |expression| {
                    let id = StdApiId(expression["std_api_id"].as_u64()?);
                    let (profile, api) = runtime_profile_operation(id)?;
                    Some(Reference {
                        profile,
                        api,
                        function: name,
                        expression,
                    })
                })
        })
}

pub(crate) fn selection_audit(mir: &Path, execution_target: &str) -> Option<Value> {
    let module: Value = serde_json::from_slice(&std::fs::read(mir).ok()?).ok()?;
    let profiles = references(&module)
        .map(|reference| reference.profile)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|profile| RuntimeProfileSelection {
            profile: profile.into(),
            provider: NATIVE_FIXTURE_PROVIDER.into(),
            execution_target: execution_target.into(),
        })
        .collect::<Vec<_>>();
    audit_event(&profiles)
}

pub(crate) fn audit_event(profiles: &[RuntimeProfileSelection]) -> Option<Value> {
    (!profiles.is_empty()).then(|| {
        json!({
            "event": "execution.runtime_profiles", "profiles": profiles,
        })
    })
}

pub fn read_audit(audit: &[Value]) -> Vec<RuntimeProfileSelection> {
    audit
        .iter()
        .find(|event| event["event"] == "execution.runtime_profiles")
        .and_then(|event| serde_json::from_value(event["profiles"].clone()).ok())
        .unwrap_or_default()
}

pub(super) fn wasm_diagnostics(mir: &Path, target: &str) -> Vec<ExecutionDiagnostic> {
    let Some(module) = std::fs::read(mir)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
    else {
        return Vec::new();
    };
    let debug: Option<MirDebugInfo> = serde_json::from_value(module["debug"].clone()).ok();
    let mut uses = BTreeMap::new();
    // 式IDを逆順に読み、関数の参照と呼び出しの開始位置が同じときは呼び出し全体を採る。
    for reference in references(&module) {
        let span_start = reference.expression["span"]["start"].as_u64();
        uses.entry((reference.function, span_start, reference.api))
            .or_insert(reference);
    }
    uses.into_values()
        .map(|reference| {
            let provider = NATIVE_FIXTURE_PROVIDER;
            let mut details = BTreeMap::from([
                ("api".into(), json!(reference.api)),
                ("package".into(), json!(reference.profile)),
                ("provider".into(), json!(provider)),
                ("target".into(), json!(target)),
            ]);
            let mut message = format!(
                "対象 `{target}` では `{}` を利用できません。選択した提供元は `{provider}` です。",
                reference.api,
            );
            if let Some((source, range)) = debug.as_ref().and_then(|debug| {
                let expression_id = reference.expression["id"].as_u64()? as usize;
                let location = debug.locations.iter().find(|location| {
                    location.scope.function == reference.function
                        && location.mir_id == Some(expression_id)
                })?;
                let source = debug
                    .sources
                    .iter()
                    .find(|source| source.id == location.source.file_id)?;
                Some((source, location.source))
            }) {
                details.insert(
                    "source".into(),
                    json!({
                        "file": source.path, "line": range.start_line, "column": range.start_column,
                        "start": range.start, "end": range.end,
                    }),
                );
                message = format!(
                    "{}:{}:{}: {message}",
                    source.path, range.start_line, range.start_column
                );
            }
            ExecutionDiagnostic {
                code: "profile.target.unsupported".into(),
                message,
                stage: Some("feature_preflight".into()),
                details,
            }
        })
        .collect()
}
