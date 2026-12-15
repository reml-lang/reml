//! Writes architecture JSON or a stdout summary and reports problems on stderr.
use reml_syntax::architecture::ArchitectureReport;

pub(super) fn emit(report: &ArchitectureReport, output: &str) {
    if output == "json" {
        println!(
            "{}",
            serde_json::to_string_pretty(report).expect("architecture report must serialize")
        );
    } else {
        println!(
            "architecture {:?}: {} modules, {} dependencies, {} problems",
            report.status,
            report.module_count,
            report.dependency_count,
            report.problems.len()
        );
        for problem in &report.problems {
            let location = problem
                .path
                .as_deref()
                .map(|path| {
                    format!(
                        "{path}:{}:{}: ",
                        problem.line.unwrap_or(0),
                        problem.column.unwrap_or(0)
                    )
                })
                .unwrap_or_default();
            eprintln!("{location}{}: {}", problem.code, problem.message);
        }
    }
}
