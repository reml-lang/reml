//! LLVM backend CLI for generating LLVM IR from MIR JSON.
//!
//! `reml_backend` reads MIR and emits LLVM IR for the selected target triple.
//! It can write to a file or to standard output.

use reml_llvm_backend::{
    generate_snapshot_from_mir_json, OptimizationLevel, TargetMachineBuilder, Triple,
};
use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// Command-line arguments for `reml_backend`.
struct CliArgs {
    /// Path to the input MIR JSON.
    mir_path: PathBuf,
    /// Destination for the LLVM IR, or standard output when omitted.
    emit_llvm: Option<PathBuf>,
    /// Destination for the IR after the `--opt-level` pipeline, for object generation.
    emit_optimized_llvm: Option<PathBuf>,
    c_abi_source: Option<PathBuf>,
    /// Name of the generated LLVM module.
    module_name: Option<String>,
    /// Requested target triple.
    target: Option<String>,
    /// Optimization level passed to the backend target machine.
    opt_level: OptimizationLevel,
    /// Whether to emit LLVM IR for inspection even when verification fails.
    emit_on_error: bool,
    experimental_mlir: bool,
    mlir_options: reml_llvm_backend::integration::mlir::Options,
    mlir_opt: Option<String>,
    mlir_translate: Option<String>,
    mlir_optimize: bool,
    emit_mlir: Option<PathBuf>,
}

/// Prints CLI usage to standard error.
fn print_usage() {
    eprintln!(
        "usage: reml_backend --mir <path> [--emit-llvm <path|->] [--emit-optimized-llvm <path>] [--emit-c-abi-source <path>] [--emit-on-error] [--module <name>] [--target <triple|native>] [--opt-level <0|1|2|3|s>] [--experimental-mlir [--emit-mlir <path>] [--mlir-poll-cancellation] [--mlir-reuse-slice-check] [--mlir-optimize] [--mlir-debug-lines] [--mlir-opt <path>] [--mlir-translate <path>]]"
    );
}

/// Parses the command-line arguments into a configuration.
fn parse_args() -> Result<CliArgs, String> {
    let mut args = env::args().skip(1);
    let mut mir_path = None;
    let mut emit_llvm = None;
    let mut emit_optimized_llvm = None;
    let mut c_abi_source = None;
    let mut module_name = None;
    let mut target = None;
    let mut opt_level = OptimizationLevel::O2;
    let mut emit_on_error = false;
    let mut experimental_mlir = false;
    let mut mlir_options = reml_llvm_backend::integration::mlir::Options::default();
    let mut mlir_opt = None;
    let mut mlir_translate = None;
    let mut mlir_optimize = false;
    let mut emit_mlir = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--mir" => {
                let value = args.next().ok_or("--mir には入力パスが必要です")?;
                mir_path = Some(PathBuf::from(value));
            }
            "--emit-optimized-llvm" => {
                let value = args
                    .next()
                    .ok_or("--emit-optimized-llvm には出力パスが必要です")?;
                emit_optimized_llvm = Some(PathBuf::from(value));
            }
            "--emit-llvm" => {
                let value = args.next().ok_or("--emit-llvm には出力パスが必要です")?;
                emit_llvm = Some(PathBuf::from(value));
            }
            "--emit-c-abi-source" => {
                let value = args
                    .next()
                    .ok_or("--emit-c-abi-source には出力パスが必要です")?;
                c_abi_source = Some(PathBuf::from(value));
            }
            "--emit-on-error" => emit_on_error = true,
            "--experimental-mlir" => experimental_mlir = true,
            "--mlir-poll-cancellation" => mlir_options.poll_cancellation = true,
            "--mlir-reuse-slice-check" => mlir_options.reuse_slice_check = true,
            "--mlir-optimize" => mlir_optimize = true,
            "--mlir-debug-lines" => mlir_options.debug_lines = true,
            "--mlir-opt" => mlir_opt = Some(args.next().ok_or("--mlir-opt にはパスが必要です")?),
            "--mlir-translate" => {
                mlir_translate = Some(args.next().ok_or("--mlir-translate にはパスが必要です")?)
            }
            "--emit-mlir" => {
                let value = args.next().ok_or("--emit-mlir には出力パスが必要です")?;
                emit_mlir = Some(PathBuf::from(value));
            }
            "--module" => {
                let value = args.next().ok_or("--module にはモジュール名が必要です")?;
                module_name = Some(value);
            }
            "--target" => {
                let value = args
                    .next()
                    .ok_or("--target には triple 名か native が必要です")?;
                target = Some(value);
            }
            "--opt-level" => {
                let value = args.next().ok_or("--opt-level には値が必要です")?;
                opt_level = match value.as_str() {
                    "0" => OptimizationLevel::O0,
                    "1" => OptimizationLevel::O1,
                    "2" => OptimizationLevel::O2,
                    "3" => OptimizationLevel::O3,
                    "s" => OptimizationLevel::Os,
                    _ => return Err(format!("未知の最適化レベル: {value}")),
                };
            }
            "--help" | "-h" => {
                print_usage();
                std::process::exit(0);
            }
            other => return Err(format!("未知のオプション: {other}")),
        }
    }
    let mir_path = mir_path.ok_or("--mir を指定してください")?;
    if emit_mlir.is_some() && !experimental_mlir {
        return Err("--emit-mlir には --experimental-mlir が必要です".into());
    }
    if (mlir_optimize
        || mlir_opt.is_some()
        || mlir_translate.is_some()
        || mlir_options.debug_lines
        || mlir_options.poll_cancellation
        || mlir_options.reuse_slice_check)
        && !experimental_mlir
    {
        return Err("MLIR の比較オプションには --experimental-mlir が必要です".into());
    }
    if experimental_mlir && (module_name.is_some() || emit_on_error) {
        return Err("--experimental-mlir では --module と --emit-on-error は未対応です".into());
    }
    Ok(CliArgs {
        mir_path,
        emit_llvm,
        emit_optimized_llvm,
        c_abi_source,
        module_name,
        target,
        opt_level,
        emit_on_error,
        experimental_mlir,
        mlir_options,
        mlir_opt,
        mlir_translate,
        mlir_optimize,
        emit_mlir,
    })
}

/// Converts a target triple string into its internal representation.
fn parse_target(value: &str) -> Result<Triple, String> {
    if value == "native" {
        return Ok(Triple::native());
    }
    match value.to_ascii_lowercase().as_str() {
        "x86_64-unknown-linux-gnu" | "x86_64-linux-gnu" | "x86_64-linux" => Ok(Triple::LinuxGNU),
        "aarch64-unknown-linux-gnu" | "aarch64-linux-gnu" | "aarch64-linux" => {
            Ok(Triple::LinuxGNUArm64)
        }
        "x86_64-apple-darwin" => Ok(Triple::AppleDarwin),
        "arm64-apple-darwin" | "aarch64-apple-darwin" => Ok(Triple::AppleDarwinArm64),
        "x86_64-pc-windows-gnu" | "x86_64-windows-gnu" | "x86_64-pc-windows-gcc" => {
            Ok(Triple::WindowsGNU)
        }
        "x86_64-pc-windows-msvc" | "x86_64-windows-msvc" => Ok(Triple::WindowsMSVC),
        "wasm32-unknown-unknown" => Ok(Triple::Wasm32UnknownUnknown),
        "wasm32-wasip2" | "wasm32-unknown-wasip2" => Ok(Triple::Wasm32WasiP2),
        other => Err(format!("未知の target triple: {other}")),
    }
}

/// Builds an LLVM IR string from the backend snapshot.
fn render_module_ir(snapshot: &reml_llvm_backend::BackendDiffSnapshot) -> String {
    let mut buf = String::new();
    buf.push_str(&format!("; ModuleID = \"{}\"\n", snapshot.module_name));
    if !snapshot.passed {
        buf.push_str("; reml.backend.publishable = false\n");
        for diagnostic in &snapshot.lowering_diagnostics {
            buf.push_str(&format!(
                "; lowering diagnostic: {} publish_blocking={}\n",
                diagnostic.code, diagnostic.publish_blocking
            ));
        }
    }
    buf.push_str(&format!("target triple = \"{}\"\n", snapshot.target_triple));
    buf.push_str(&format!(
        "target datalayout = \"{}\"\n\n",
        snapshot.data_layout
    ));
    for decl in &snapshot.llvm_decls {
        buf.push_str(decl);
        buf.push('\n');
    }
    if !snapshot.llvm_decls.is_empty() {
        buf.push('\n');
    }
    for global in &snapshot.llvm_globals {
        buf.push_str(global);
        buf.push('\n');
    }
    if !snapshot.llvm_globals.is_empty() {
        buf.push('\n');
    }
    for function in &snapshot.functions {
        buf.push_str(&function.llvm_ir);
        buf.push('\n');
    }
    buf
}

/// Writes LLVM IR to the selected destination.
fn write_output(dest: Option<PathBuf>, content: &str) -> io::Result<()> {
    match dest.as_deref() {
        None => {
            let mut stdout = io::stdout();
            stdout.write_all(content.as_bytes())?;
        }
        Some(path) if path == std::path::Path::new("-") => {
            let mut stdout = io::stdout();
            stdout.write_all(content.as_bytes())?;
        }
        Some(path) => {
            fs::write(path, content)?;
        }
    }
    Ok(())
}

fn run_with_timeout(mut command: Command, timeout: Duration) -> Result<Output, String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let started = Instant::now();
    loop {
        match child.try_wait().map_err(|error| error.to_string())? {
            Some(_) => return child.wait_with_output().map_err(|error| error.to_string()),
            None if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timeout".to_string());
            }
            None => std::thread::sleep(Duration::from_millis(1)),
        }
    }
}

fn llvm_tool(name: &str, env_name: &str) -> String {
    env::var(env_name).unwrap_or_else(|_| name.to_string())
}

fn verify_llvm_tool_version(program: &str, label: &str) -> Result<(), String> {
    let mut command = Command::new(program);
    command.arg("--version");
    let output = run_with_timeout(command, Duration::from_secs(10))
        .map_err(|error| format!("native.llvm.toolchain.missing tool={label} error={error}"))?;
    let version = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    if !output.status.success() {
        return Err(format!(
            "native.llvm.toolchain.missing tool={label} status={}",
            output.status
        ));
    }
    if !version.contains("version 19.") {
        return Err(format!(
            "native.llvm.toolchain.version_unsupported tool={label} required=19"
        ));
    }
    Ok(())
}

fn llvm_source_marker(stderr: &str, source_ir: Option<&str>) -> Option<String> {
    let source_ir = source_ir?;
    let line_number = stderr.lines().find_map(|line| {
        let parts = line.split(':').collect::<Vec<_>>();
        parts.windows(2).find_map(|pair| {
            pair[0]
                .ends_with(".ll")
                .then(|| pair[1].parse::<usize>().ok())
                .flatten()
        })
    })?;
    let lines = source_ir.lines().take(line_number).collect::<Vec<_>>();
    lines
        .into_iter()
        .rev()
        .find(|line| line.trim_start().starts_with("; reml.native "))
        .map(|line| line.trim().trim_start_matches(';').trim().to_string())
}

fn run_llvm_gate_command(
    command: Command,
    stage: &str,
    source_ir: Option<&str>,
) -> Result<(), String> {
    let output = run_with_timeout(command, Duration::from_secs(30))
        .map_err(|error| format!("native.llvm.verification_failed stage={stage} error={error}"))?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr)
        .lines()
        .take(8)
        .collect::<Vec<_>>()
        .join(" | ");
    let source = llvm_source_marker(&stderr, source_ir)
        .map(|marker| format!(" source={marker}"))
        .unwrap_or_default();
    Err(format!(
        "native.llvm.verification_failed stage={stage} status={} detail={stderr}{source}",
        output.status,
    ))
}

/// Verifies `module_ir` with `opt`. When `optimized_out` is given, the IR produced by the
/// `opt_level` pipeline is also written there so `llc` can compile optimized code.
fn verify_module_with_llvm(
    module_ir: &str,
    opt_level: OptimizationLevel,
    optimized_out: Option<&Path>,
) -> Result<(), String> {
    let opt = llvm_tool("opt", "REML_LLVM_OPT");

    let work = env::temp_dir().join(format!("reml_backend_llvm_gate_{}", std::process::id()));
    fs::create_dir_all(&work)
        .map_err(|error| format!("native.llvm.verification_failed stage=prepare error={error}"))?;
    let input = work.join("input.ll");
    let optimized = work.join("optimized.ll");
    let result = (|| {
        fs::write(&input, module_ir).map_err(|error| {
            format!("native.llvm.verification_failed stage=prepare error={error}")
        })?;

        let pipeline = match opt_level {
            OptimizationLevel::O0 => "default<O0>",
            OptimizationLevel::O1 => "default<O1>",
            OptimizationLevel::O2 => "default<O2>",
            OptimizationLevel::O3 => "default<O3>",
            OptimizationLevel::Os => "default<Os>",
        };
        // Verify, optimize and verify again in a single `opt` process, and check the tool
        // version in parallel: each `opt` launch costs 12-14 ms.
        let mut gate = Command::new(&opt);
        gate.arg(format!("-passes=verify,{pipeline},verify"))
            .arg("-S")
            .arg(&input)
            .arg("-o")
            .arg(&optimized);
        let (version, gated) = std::thread::scope(|scope| {
            let version = scope.spawn(|| verify_llvm_tool_version(&opt, "opt"));
            let gated = run_llvm_gate_command(gate, "optimize", Some(module_ir));
            (version.join().expect("opt version check panicked"), gated)
        });
        version?;
        if let Err(error) = gated {
            // Report which stage failed, as the separate invocations used to.
            let mut pre_verify = Command::new(&opt);
            pre_verify
                .arg("-passes=verify")
                .arg("-disable-output")
                .arg(&input);
            run_llvm_gate_command(pre_verify, "pre_opt_verify", Some(module_ir))?;
            return Err(error);
        }

        if let Some(path) = optimized_out {
            fs::copy(&optimized, path).map_err(|error| {
                format!(
                    "native.llvm.verification_failed stage=emit_optimized error={error} path={}",
                    path.display()
                )
            })?;
        }

        Ok(())
    })();
    let _ = fs::remove_dir_all(&work);
    result
}

fn run_mlir_backend(
    args: CliArgs,
    target: &reml_llvm_backend::TargetMachine,
) -> Result<(), String> {
    let mlir = reml_llvm_backend::integration::mlir::emit_module_with_options(
        &args.mir_path,
        target,
        args.mlir_options,
    )?;
    let opt = args
        .mlir_opt
        .unwrap_or_else(|| llvm_tool("mlir-opt", "REML_MLIR_OPT"));
    let translate = args
        .mlir_translate
        .unwrap_or_else(|| llvm_tool("mlir-translate", "REML_MLIR_TRANSLATE"));
    let pipeline = reml_llvm_backend::integration::mlir::pipeline(
        args.mlir_optimize,
        args.mlir_options.debug_lines,
    );
    verify_llvm_tool_version(&opt, "mlir-opt")?;
    verify_llvm_tool_version(&translate, "mlir-translate")?;

    let work = env::temp_dir().join(format!("reml_backend_mlir_{}", std::process::id()));
    fs::create_dir(&work).map_err(|error| format!("MLIR 作業領域を作成できません: {error}"))?;
    let result = (|| {
        let input = work.join("module.mlir");
        let lowered = work.join("lowered.mlir");
        let llvm = work.join("module.ll");
        fs::write(&input, &mlir).map_err(|error| format!("MLIR を書き込めません: {error}"))?;
        let mut lower = Command::new(opt);
        if args.mlir_options.debug_lines {
            lower.arg("--mlir-print-debuginfo");
        }
        lower
            .arg("--verify-each")
            .arg(format!("--pass-pipeline={pipeline}"))
            .arg(&input)
            .arg("-o")
            .arg(&lowered);
        run_llvm_gate_command(lower, "mlir_opt", None)?;

        let mut translate = Command::new(translate);
        translate
            .arg("--mlir-to-llvmir")
            .arg(&lowered)
            .arg("-o")
            .arg(&llvm);
        run_llvm_gate_command(translate, "mlir_translate", None)?;
        fs::read_to_string(&llvm).map_err(|error| format!("LLVM IR を読み込めません: {error}"))
    })();
    let _ = fs::remove_dir_all(&work);
    let module_ir = result?;
    verify_module_with_llvm(
        &module_ir,
        args.opt_level,
        args.emit_optimized_llvm.as_deref(),
    )?;

    if let Some(path) = args.emit_mlir {
        fs::write(&path, mlir)
            .map_err(|error| format!("{} に MLIR を書き込めません: {error}", path.display()))?;
    }
    if let Some(path) = args.c_abi_source {
        fs::write(&path, "").map_err(|error| {
            format!(
                "{} に C ABI 境界ソースを書き込めません: {error}",
                path.display()
            )
        })?;
    }
    write_output(args.emit_llvm, &module_ir)
        .map_err(|error| format!("LLVM IR を出力できません: {error}"))
}

/// Entry point for `reml_backend`.
fn main() {
    let args = match parse_args() {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{err}");
            print_usage();
            std::process::exit(2);
        }
    };

    let target = match args.target.as_deref() {
        Some(value) => match parse_target(value) {
            Ok(triple) => triple,
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(2);
            }
        },
        None => Triple::native(),
    };

    let target_machine = TargetMachineBuilder::for_triple(target)
        .with_optimization_level(args.opt_level)
        .build();
    if args.experimental_mlir {
        if let Err(error) = run_mlir_backend(args, &target_machine) {
            eprintln!("backend.mlir: {error}");
            std::process::exit(1);
        }
        return;
    }
    let module_name = args
        .module_name
        .clone()
        .unwrap_or_else(|| "reml_module".to_string());
    let snapshot = match generate_snapshot_from_mir_json(
        &args.mir_path,
        target_machine,
        Vec::new(),
        Vec::new(),
        module_name,
    ) {
        Ok(snapshot) => snapshot,
        Err(err) => {
            eprintln!("MIR の読み込みに失敗しました: {err}");
            std::process::exit(2);
        }
    };

    if !snapshot.passed {
        eprintln!("backend verification failed");
        for diag in &snapshot.diagnostics {
            eprintln!("  - {}", diag);
        }
        if !args.emit_on_error {
            std::process::exit(1);
        }
    }

    if let Some(path) = args.c_abi_source {
        if let Err(error) = fs::write(path, snapshot.c_abi_source.as_deref().unwrap_or_default()) {
            eprintln!("C ABI 境界ソースの出力に失敗しました: {error}");
            std::process::exit(2);
        }
    } else if snapshot.c_abi_source.is_some() {
        eprintln!("backend.mir.extern.struct_by_value_output_required: C ABI 境界ソースの出力先を指定してください");
        std::process::exit(1);
    }
    let module_ir = render_module_ir(&snapshot);
    // `--emit-on-error` is also useful when the LLVM verifier fails.
    // Emit the invalid IR before verification so it remains available for inspection.
    if args.emit_on_error {
        if let Err(err) = write_output(args.emit_llvm.clone(), &module_ir) {
            eprintln!("LLVM IR の出力に失敗しました: {err}");
            std::process::exit(2);
        }
    }
    // `--emit-llvm` verifies LLVM IR with `opt`, but deliberately does not
    // require `llc` to have a backend for the requested target. Object
    // emission belongs to the AOT/object pipeline and is tested separately.
    if let Err(error) = verify_module_with_llvm(
        &module_ir,
        args.opt_level,
        args.emit_optimized_llvm.as_deref(),
    ) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    if !args.emit_on_error {
        if let Err(err) = write_output(args.emit_llvm, &module_ir) {
            eprintln!("LLVM IR の出力に失敗しました: {err}");
            std::process::exit(2);
        }
    }
    if !snapshot.passed {
        std::process::exit(1);
    }
}
