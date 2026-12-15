//! Renders the borrowed plan and receipt using the existing human-readable or JSON bytes.
use reml_execution::registry::{license_policy::LicenseDecision, PublishPlan, PublishReceipt};

pub(super) fn plan(plan: &PublishPlan, output: &str) {
    if output == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(plan).expect("publish plan")
        );
    } else {
        if plan
            .license_decision
            .as_ref()
            .is_none_or(LicenseDecision::allows_publication)
        {
            println!("would publish {} ({})", plan.package, plan.idempotency_key);
        } else {
            println!("公開判定を停止しました {}", plan.package);
        }
        if let Some(decision) = &plan.license_decision {
            license(decision);
        }
        if plan.revalidation.reused_binary {
            println!("照合済みのバイナリを再利用します。");
        }
        if plan.revalidation.regenerated_distribution {
            println!(
                "配布物を再生成し署名しました。変更した入力は {} です。",
                plan.revalidation.changed_distribution_inputs.join("、")
            );
        }
    }
}

pub(super) fn receipt(receipt: &PublishReceipt, output: &str) {
    if output == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(receipt).expect("receipt")
        );
    } else {
        println!("{} {}", receipt.status, receipt.package);
        if let Some(release) = &receipt.release {
            println!("公開版 {}", release.version);
        }
        for artifact in &receipt.reused_artifacts {
            println!("再利用した成果物 SHA-256 {artifact}");
        }
        if let Some(decision) = &receipt.license_decision {
            license(decision);
        }
    }
}

fn license(decision: &LicenseDecision) {
    if decision.status
        == reml_execution::registry::license_policy::LicenseDecisionStatus::Unverified
    {
        println!("ライセンスポリシーは未確認です");
    } else {
        println!(
            "ライセンスポリシー {}  適用開始 {} (UNIX秒)",
            decision.policy_version, decision.effective_from_unix
        );
    }
    if decision.policy_source.as_deref() == Some("saved") {
        println!("署名を照合した保存版を使用しました");
    }
    if let Some(registry) = &decision.registry {
        println!("公開先 {registry}");
    }
    for finding in &decision.findings {
        println!(
            "  {} [{}] {}",
            finding.component, finding.rule, finding.message
        );
    }
    for exception in &decision.exceptions {
        println!("  承認済みの例外 {exception}");
    }
    if let Some(change) = &decision.change {
        println!("事前検査に使った版 {} からの変更", change.previous_policy);
        for reason in &change.reasons {
            println!("  {reason}");
        }
    }
}
