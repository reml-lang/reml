use std::{env, fs, io::Read, process::ExitCode};

use reml_parse_plan::{
    analysis::{analyze_grammar, AnalysisLimits},
    ParserPlan,
};
use serde_json::json;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err((code, detail)) => {
            eprintln!(
                "{}",
                serde_json::to_string(&json!({
                    "schema":"reml.std-parse-grammar-analysis-error/1",
                    "code":code,
                    "detail":detail
                }))
                .expect("error envelope must serialize")
            );
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), (&'static str, String)> {
    let mut pretty = false;
    let mut limits = AnalysisLimits::default();
    let mut input = None;
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--pretty" => pretty = true,
            "--max-nodes" => limits.max_nodes = parse_limit(args.next(), "max_nodes")?,
            "--max-edges" => limits.max_edges = parse_limit(args.next(), "max_edges")?,
            "--max-first-atoms" => {
                limits.max_first_atoms = parse_limit(args.next(), "max_first_atoms")?
            }
            "--max-findings" => limits.max_findings = parse_limit(args.next(), "max_findings")?,
            "--max-cycle-path" => {
                limits.max_cycle_path = parse_limit(args.next(), "max_cycle_path")?
            }
            "-" => input = Some(argument),
            _ if argument.starts_with('-') => {
                return Err(("parse.analysis.cli.unknown_option", argument));
            }
            _ if input.is_none() => input = Some(argument),
            _ => return Err(("parse.analysis.cli.multiple_inputs", argument)),
        }
    }
    let input = input.ok_or_else(|| {
        (
            "parse.analysis.cli.input_required",
            "usage: reml_parse_analyze [limits] [--pretty] <plan.json|->".into(),
        )
    })?;
    let bytes = if input == "-" {
        let mut bytes = Vec::new();
        std::io::stdin()
            .read_to_end(&mut bytes)
            .map_err(|error| ("parse.analysis.cli.read_failed", error.to_string()))?;
        bytes
    } else {
        fs::read(&input).map_err(|error| {
            (
                "parse.analysis.cli.read_failed",
                format!("{input}: {error}"),
            )
        })?
    };
    let plan: ParserPlan = serde_json::from_slice(&bytes)
        .map_err(|error| ("parse.analysis.cli.plan_invalid", error.to_string()))?;
    let report = analyze_grammar(&plan, limits)
        .map_err(|error| (error.code, "grammar analysis rejected the plan".into()))?;
    if pretty {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).expect("analysis report must serialize")
        );
    } else {
        println!(
            "{}",
            serde_json::to_string(&report).expect("analysis report must serialize")
        );
    }
    Ok(())
}

fn parse_limit(value: Option<String>, name: &'static str) -> Result<usize, (&'static str, String)> {
    value
        .ok_or_else(|| {
            (
                "parse.analysis.cli.limit_required",
                format!("{name} requires a value"),
            )
        })?
        .parse::<usize>()
        .map_err(|_| {
            (
                "parse.analysis.cli.limit_invalid",
                format!("{name} must be an unsigned integer"),
            )
        })
}
