//! Formats the borrowed request and resolved dependency as the existing human-readable or JSON output.
use reml_execution::project::{AddDependencyRequest, DependencyPlan};
use reml_runtime_core::package_resolution::ChangeReason;

pub(super) fn emit(
    request: &AddDependencyRequest,
    plan: &DependencyPlan,
    command: &str,
    replaced: Option<&str>,
    status: &str,
    elapsed_micros: Option<u128>,
    output: &str,
) {
    let resolved = &plan.dependency;
    let notice = plan.notice.as_ref();
    let dry_run = status == "planned";
    if output == "json" {
        let mut report = serde_json::json!({
            "schema":"reml.project-change/1",
            "command":command,
            "project":request.project_root,
            "dependency":resolved,
            "applied":!dry_run,
            "status":status,
            "changes":plan.resolution.changes,
            "lock":plan.resolution.lock
        });
        if let Some(notice) = notice {
            report["migration"] = serde_json::json!(notice);
        }
        if let Some(replaced) = replaced {
            report["replaced"] = serde_json::json!(replaced);
        }
        if let Some(elapsed_micros) = elapsed_micros {
            report["timings"] = serde_json::json!({
                "index_bytes":plan.index_bytes,
                "index_load_micros":plan.index_load_micros,
                "resolve_micros":plan.resolve_micros,
                "elapsed_micros":elapsed_micros,
                "search":plan.resolution.search,
            });
        }
        println!("{report}");
    } else if status == "unchanged" {
        println!("変更なし {}@{}", resolved.name, resolved.version);
    } else if command == "update" {
        if plan.resolution.changes.is_empty() {
            println!(
                "{} は {} です。依存の版に変更はありません。",
                resolved.name, resolved.version
            );
        }
        for change in &plan.resolution.changes {
            let reason = match change.reason {
                ChangeReason::Added => "新規依存",
                ChangeReason::Removed => "依存から除外",
                ChangeReason::ExplicitUpdate => "更新対象として指定",
                ChangeReason::Constraints => "依存条件",
                ChangeReason::AvailableReleases => "利用可能な版",
            };
            println!(
                "{} {} → {}（{}{}）",
                change.package,
                change.before.as_deref().unwrap_or("なし"),
                change.after.as_deref().unwrap_or("なし"),
                if dry_run { "予定・" } else { "" },
                reason,
            );
            for requirement in &change.requirements {
                println!("  {requirement}");
            }
        }
    } else if dry_run {
        println!(
            "would add {}@{} ({})",
            resolved.name, resolved.requirement, resolved.version
        );
    } else {
        println!(
            "added {}@{} ({})",
            resolved.name, resolved.requirement, resolved.version
        );
    }
    if output != "json" {
        if let Some(elapsed_micros) = elapsed_micros {
            let search = &plan.resolution.search;
            println!(
                "索引 {} バイト、読み込みと解析 {} μs、依存解決 {} μs、候補 {}/{}, バックトラック {}/{}、処理全体 {} μs",
                plan.index_bytes, plan.index_load_micros, plan.resolve_micros,
                search.candidates_attempted, search.max_candidates, search.backtracks,
                search.max_backtracks, elapsed_micros,
            );
        }
        if let Some(old) = replaced {
            println!("移行元: {old}");
        }
        if let Some(migration) = notice {
            println!(
                "{} の移行先は {} です。移行期間は UNIX 秒 {} から {} までです。",
                resolved.name, migration.destination, migration.since_unix, migration.until_unix
            );
        }
    }
}
