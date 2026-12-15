use reml_contracts::std_parse_evidence::StdParseEvidence;
use std::{env, fs, process};

fn run() -> Result<(), String> {
    let args = env::args_os().skip(1).collect::<Vec<_>>();
    if args.len() != 1 {
        return Err("usage: std_parse_evidence_check EVIDENCE.json".into());
    }
    let path = &args[0];
    let input =
        fs::read_to_string(path).map_err(|error| format!("evidenceを読み込めません: {error}"))?;
    let evidence = StdParseEvidence::decode_and_validate(&input).map_err(|errors| {
        errors
            .into_iter()
            .map(|error| format!("{}: {}", error.code, error.path))
            .collect::<Vec<_>>()
            .join("\n")
    })?;
    println!(
        "std.parse evidence: run={} commands={} surfaces={} status={:?}",
        evidence.run_id,
        evidence.commands.len(),
        evidence.surface_evidence.len(),
        evidence.status
    );
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        process::exit(1);
    }
}
