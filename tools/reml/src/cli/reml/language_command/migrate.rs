//! Owns source, parse results, occurrences, profile, hash, and report and preserves return and drop order.
mod arguments;
mod compatibility;
mod normalize;
mod path_occurrences;
mod report;
use super::super::fail;
use sha2::{Digest, Sha256};
use std::fs;

pub(super) fn run(args: &[String]) {
    let Some(source_path) = arguments::parse(args) else {
        return;
    };
    let source = fs::read_to_string(&source_path).unwrap_or_else(|error| {
        fail(format!(
            "cli.language.migrate.source_unavailable: {}: {error}",
            source_path.display()
        ))
    });
    let parsed = reml_syntax::parser::ParserDriver::parse(&source);
    let mut occurrences = compatibility::collect(&parsed.compatibility_syntax);
    path_occurrences::append(&parsed.path_syntax, &source, &mut occurrences);
    normalize::sort_and_dedup(&mut occurrences);
    let profile = reml_contracts::canonical_language_profile::registry();
    let fixit_safe = normalize::fixit_safe(&occurrences);
    let source_sha256 = format!("{:x}", Sha256::digest(source.as_bytes()));
    let parse_complete = parsed.value.is_some()
        && !parsed.recovered
        && parsed.diagnostics.iter().all(|diagnostic| {
            !matches!(
                diagnostic.severity,
                Some(reml_syntax::diagnostic::DiagnosticSeverity::Error)
            )
        });
    let report = report::build(
        &source_path,
        &source_sha256,
        &profile.profile_id,
        profile.version,
        parse_complete,
        &occurrences,
        fixit_safe,
    );
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_else(|error| fail(format!(
            "cli.language.migrate.serialize_failed: {error}"
        )))
    );
}
