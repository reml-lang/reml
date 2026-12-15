//! Owns the release input, bytes, and decision and preserves read, verify, output, and exit order.
mod arguments;
mod output;
mod performance;
use super::fail;
use reml_contracts::promotion::verify_promotion_document;
use std::fs;

pub(super) fn run(args: &[String]) -> ! {
    if args.first().is_some_and(|argument| argument == "kpi") {
        kpi(&args[1..]);
    }
    if args
        .first()
        .is_some_and(|argument| argument == "performance")
    {
        performance::run(&args[1..]);
    }
    let arguments::Arguments {
        input,
        now,
        policy,
        artifact,
    } = arguments::parse(args);
    let bytes = fs::read(&input).unwrap_or_else(|error| {
        fail(format!(
            "promotion.input_unavailable: {}: {error}",
            input.display()
        ))
    });
    let v3 = serde_json::from_slice::<serde_json::Value>(&bytes)
        .is_ok_and(|value| value["schema"] == crate::release_evidence::REQUEST_SCHEMA);
    if v3 {
        let (Some(policy), Some(artifact)) = (policy, artifact) else {
            fail(
                "promotion.policy_and_artifact_required: v3では --policy と --artifact が必要です"
                    .into(),
            );
        };
        let policy = fs::read(policy)
            .unwrap_or_else(|error| fail(format!("promotion.policy.unavailable: {error}")));
        let actual = reml_execution::cache::sha256_file(&artifact)
            .unwrap_or_else(|error| fail(format!("promotion.artifact.unavailable: {error}")));
        let report = crate::release_evidence::verify(&bytes, &policy, &actual, now)
            .unwrap_or_else(|error| fail(error));
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("公開判定のJSON")
        );
        std::process::exit(i32::from(!report.permits_release()));
    }
    if policy.is_some() || artifact.is_some() {
        fail("promotion.v3_required: --policy と --artifact はv3の公開判定で使用します".into());
    }
    let decision = verify_promotion_document(&bytes, now).unwrap_or_else(|error| fail(error));
    output::emit(&decision);
    std::process::exit(if decision.passed() { 0 } else { 1 });
}

fn kpi(args: &[String]) -> ! {
    if args
        .iter()
        .any(|argument| matches!(argument.as_str(), "--help" | "-h"))
    {
        println!("使用法 reml release kpi REQUEST.json");
        std::process::exit(0);
    }
    let [path] = args else {
        fail("kpi.input.required: 集計対象と観測記録のJSONを指定してください".into());
    };
    let bytes =
        fs::read(path).unwrap_or_else(|error| fail(format!("kpi.input.unavailable: {error}")));
    let request: crate::roadmap_kpi::Request = serde_json::from_slice(&bytes)
        .unwrap_or_else(|error| fail(format!("kpi.input.invalid: {error}")));
    let report = request.evaluate().unwrap_or_else(|error| fail(error));
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("KPI集計結果をJSON形式へ変換")
    );
    std::process::exit(0)
}
