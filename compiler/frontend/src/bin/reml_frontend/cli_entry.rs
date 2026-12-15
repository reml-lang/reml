//! CLI host entry point and ordering for initialization, arguments, shared protocol, LSP I/O, and audit completion.
use super::cli_arguments::parse_args_from_cli;
use super::cli_state::CliArgs;
use super::semantic_query_command::try_run_semantic_query_command;
use super::{cli_bootstrap, cli_help, frontend_coordinator};
use reml_frontend::ffi_executor::install_cli_ffi_executor;
use reml_lsp::server::run_stdio_server;
use std::{env, io};

pub(super) fn run_cli() -> Result<(), Box<dyn std::error::Error>> {
    if try_run_semantic_query_command()? {
        return Ok(());
    }
    if let Err(err) = install_cli_ffi_executor() {
        eprintln!("[FFI] 実行エンジンの初期化に失敗しました: {err}");
    }
    if cli_bootstrap::try_secondary_commands() {
        return Ok(());
    }
    validate_public_cli_protocol()?;
    let args = match parse_args() {
        Ok(args) => args,
        Err(error) => {
            if let Some(input) = error.downcast_ref::<super::host_settings::ManifestInputError>() {
                use reml_frontend::output::cli::OutputFormat;
                if matches!(input.output, OutputFormat::Json) {
                    println!("{}", serde_json::json!({"diagnostics": [input.diagnostic]}));
                    std::process::exit(1);
                }
            }
            return Err(error);
        }
    };
    if args.lsp_mode {
        return run_lsp_stdio_mode(args.lsp_stdio);
    }
    let cli_command = args.cli_command();
    let cli_bootstrap::BootstrapState {
        stage_payload_seed,
        mut audit_emitter,
        resolved_cli_compat: _resolved_cli_compat,
        descriptor,
    } = cli_bootstrap::prepare_audit(args.audit_bootstrap(cli_command));
    match frontend_coordinator::run_frontend(&args) {
        Ok(result) => cli_bootstrap::publish_success(
            args.output_format,
            result,
            &mut audit_emitter,
            &descriptor,
        ),
        Err(err) => Err(cli_bootstrap::report_failure(
            err,
            &mut audit_emitter,
            &descriptor,
            &stage_payload_seed,
        )),
    }
}

pub(super) fn validate_public_cli_protocol() -> Result<(), Box<dyn std::error::Error>> {
    if let Ok(actual) = env::var("REML_CLI_SUBSYSTEM_PROTOCOL") {
        if actual != reml_contracts::cli::CLI_SUBSYSTEM_PROTOCOL_SCHEMA {
            return Err(format!("cli.subsystem.protocol_unsupported: {actual}").into());
        }
    }
    Ok(())
}

fn parse_args() -> Result<CliArgs, Box<dyn std::error::Error>> {
    let mut argv = env::args();
    let program_name = argv.next().unwrap_or_else(|| "reml_frontend".to_string());
    let raw_cli_args: Vec<String> = argv.collect();
    if raw_cli_args
        .iter()
        .any(|arg| arg == "--help" || arg == "-h")
    {
        cli_help::print_help(&program_name);
        std::process::exit(0);
    }
    parse_args_from_cli(program_name, raw_cli_args)
}

fn run_lsp_stdio_mode(stdio: bool) -> Result<(), Box<dyn std::error::Error>> {
    if !stdio {
        return Err("--lsp モードでは --stdio を指定してください".into());
    }
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    run_stdio_server(&mut reader, &mut writer)?;
    Ok(())
}
