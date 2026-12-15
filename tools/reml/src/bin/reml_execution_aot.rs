//! Runs the canonical AOT pipeline from a JSON plan and saves the shared outcome as JSON.

use reml_contracts::execution::ExecutionCompatibility;
use reml_execution::{run_aot_lane, AotLanePlan};
use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let mut args = env::args().skip(1);
    let plan_path = args.next().map(PathBuf::from).unwrap_or_else(|| {
        eprintln!("usage: reml_execution_aot <plan.json> <outcome.json> <compiler-version>");
        std::process::exit(2);
    });
    let outcome_path = args.next().map(PathBuf::from).unwrap_or_else(|| {
        eprintln!("outcome path is required");
        std::process::exit(2);
    });
    let compiler_version = args.next().unwrap_or_else(|| {
        eprintln!("compiler version is required");
        std::process::exit(2);
    });
    if args.next().is_some() {
        eprintln!("unexpected extra argument");
        std::process::exit(2);
    }

    let plan_bytes = fs::read(&plan_path).unwrap_or_else(|error| {
        eprintln!("failed to read plan: {error}");
        std::process::exit(2);
    });
    let plan: AotLanePlan = serde_json::from_slice(&plan_bytes).unwrap_or_else(|error| {
        eprintln!("failed to decode plan: {error}");
        std::process::exit(2);
    });
    let expected = ExecutionCompatibility::current(compiler_version);
    let outcome = run_aot_lane(&plan, &expected);
    let encoded = serde_json::to_vec_pretty(&outcome).expect("outcome must be serializable");
    let temporary = outcome_path.with_extension("json.tmp");
    fs::write(&temporary, encoded).unwrap_or_else(|error| {
        eprintln!("failed to write outcome: {error}");
        std::process::exit(2);
    });
    fs::rename(&temporary, &outcome_path).unwrap_or_else(|error| {
        eprintln!("failed to publish outcome: {error}");
        std::process::exit(2);
    });

    if outcome.exit_status != Some(0) {
        std::process::exit(1);
    }
}
