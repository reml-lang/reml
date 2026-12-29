//! LLVM backend CLI for generating LLVM IR from MIR JSON.
//!
//! `reml_backend` reads MIR and emits LLVM IR for the selected target triple.
//! It can write to a file or to standard output.

use reml_contracts::worker_stack::run_on_compiler_stack;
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
    /// Optional directory to emit split CGU `.ll` files (Phase 3a prototype).
    emit_cgu_dir: Option<PathBuf>,
    /// Optional content-addressed object cache directory for CGU `.o` reuse (Phase 3b).
    cgu_cache_dir: Option<PathBuf>,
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
    let mut emit_cgu_dir = None;
    let mut cgu_cache_dir = None;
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
            "--emit-cgu-dir" => {
                let value = args
                    .next()
                    .ok_or("--emit-cgu-dir には出力ディレクトリが必要です")?;
                emit_cgu_dir = Some(PathBuf::from(value));
            }
            "--cgu-cache-dir" => {
                let value = args
                    .next()
                    .ok_or("--cgu-cache-dir にはキャッシュディレクトリが必要です")?;
                cgu_cache_dir = Some(PathBuf::from(value));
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
        emit_cgu_dir,
        cgu_cache_dir,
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
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stage == "cgu_llc" {
        // The caller reads the assembler's errors from these lines.
        return Err(format!(
            "native.llvm.verification_failed stage={stage} status={}\n{stderr}",
            output.status,
        ));
    }
    let stderr = stderr.lines().take(8).collect::<Vec<_>>().join(" | ");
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

fn cgu_name_for_function(name: &str) -> String {
    if let Some(rest) = name.strip_prefix("root.") {
        if let Some((module_path, _func)) = rest.rsplit_once('.') {
            if !module_path.is_empty() {
                return module_path.to_string();
            }
        }
    }
    "__entry".to_string()
}

fn sanitize_cgu_filename(cgu: &str) -> String {
    cgu.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.') {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

fn define_line_to_declare(define_line: &str) -> Option<String> {
    let trimmed = define_line.trim();
    let after_define = trimmed.strip_prefix("define ")?;
    let sig = after_define.split('{').next()?.trim();
    // Strip linkage/visibility keywords commonly emitted before the return type.
    let mut rest = sig;
    for kw in [
        "private ",
        "internal ",
        "available_externally ",
        "linkonce ",
        "weak ",
        "common ",
        "appending ",
        "extern_weak ",
        "linkonce_odr ",
        "weak_odr ",
        "dso_local ",
    ] {
        while let Some(stripped) = rest.strip_prefix(kw) {
            rest = stripped.trim_start();
        }
    }
    if let Some(pos) = rest.find(" !dbg ") {
        rest = rest[..pos].trim_end();
    }
    Some(format!("declare {rest}"))
}

fn strip_dbg_from_function_ir(ir: &str) -> String {
    let mut out = String::with_capacity(ir.len());
    for line in ir.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("call void @llvm.dbg.") {
            continue;
        }
        if trimmed.starts_with("define ") {
            if let Some(pos) = line.find(" !dbg !") {
                let prefix = line[..pos].trim_end();
                if line.trim_end().ends_with('{') {
                    out.push_str(prefix);
                    out.push_str(" {\n");
                } else {
                    out.push_str(prefix);
                    out.push('\n');
                }
                continue;
            }
        }
        let cleaned = if let Some(pos) = line.find(", !dbg !") {
            &line[..pos]
        } else if let Some(pos) = line.find(" !dbg !") {
            &line[..pos]
        } else {
            line
        };
        out.push_str(cleaned);
        out.push('\n');
    }
    out
}

fn is_metadata_line(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with('!')
}

fn global_line_to_external(global_line: &str) -> Option<(String, String)> {
    let trimmed = global_line.trim();
    let (lhs, rhs) = trimmed.split_once('=')?;
    let lhs = lhs.trim();
    if lhs.is_empty() {
        return None;
    }
    let rhs = rhs.trim();
    let after_kw = if let Some(pos) = rhs.find("constant ") {
        &rhs[pos + "constant ".len()..]
    } else if let Some(pos) = rhs.find("global ") {
        &rhs[pos + "global ".len()..]
    } else {
        return None;
    };
    let after_kw = after_kw.trim_start();
    let ty = if after_kw.starts_with('[') {
        let end = after_kw.find(']')?;
        after_kw[..=end].to_string()
    } else if after_kw.starts_with('{') {
        let end = after_kw.find('}')?;
        after_kw[..=end].to_string()
    } else {
        after_kw.split_whitespace().next()?.to_string()
    };
    Some((lhs.to_string(), format!("{lhs} = external global {ty}")))
}

fn sha256_hex(chunks: &[&[u8]]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let compress = |state: &mut [u32; 8], block: &[u8; 64]| {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let j = i * 4;
            w[i] = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    };

    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut block = [0u8; 64];
    let mut block_len = 0usize;
    let mut total_bytes = 0u64;
    for chunk in chunks {
        total_bytes = total_bytes.wrapping_add(chunk.len() as u64);
        let mut offset = 0;
        while offset < chunk.len() {
            let take = (64 - block_len).min(chunk.len() - offset);
            block[block_len..block_len + take].copy_from_slice(&chunk[offset..offset + take]);
            block_len += take;
            offset += take;
            if block_len == 64 {
                compress(&mut state, &block);
                block_len = 0;
            }
        }
    }
    block[block_len] = 0x80;
    block_len += 1;
    if block_len > 56 {
        block[block_len..64].fill(0);
        compress(&mut state, &block);
        block_len = 0;
    }
    block[block_len..56].fill(0);
    block[56..64].copy_from_slice(&(total_bytes * 8).to_be_bytes());
    compress(&mut state, &block);
    format!(
        "{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
        state[0], state[1], state[2], state[3], state[4], state[5], state[6], state[7]
    )
}

fn cgu_cache_key(
    target_triple: &str,
    data_layout: &str,
    opt_level: OptimizationLevel,
    ir: &[u8],
) -> String {
    let opt = format!("{opt_level:?}");
    sha256_hex(&[
        b"reml-cgu-v2\0",
        target_triple.as_bytes(),
        b"\0",
        data_layout.as_bytes(),
        b"\0",
        opt.as_bytes(),
        b"\0",
        ir,
    ])
}

fn compile_cgu_object_cached(
    ll_path: &Path,
    cache_dir: &Path,
    key: &str,
    opt_level: OptimizationLevel,
) -> Result<(PathBuf, bool), String> {
    let entry_dir = cache_dir.join("cgu").join("v1").join(key);
    let unit_obj = entry_dir.join("unit.o");
    let complete = entry_dir.join("complete.json");
    if unit_obj.is_file() && complete.is_file() {
        let manifest_ok = fs::read_to_string(&complete)
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
            .is_some_and(|manifest| {
                let key_ok = manifest.get("cgu_key").and_then(|v| v.as_str()) == Some(key);
                let obj_ok = match manifest.get("obj_sha256").and_then(|v| v.as_str()) {
                    Some(expected) => fs::read(&unit_obj)
                        .ok()
                        .is_some_and(|bytes| sha256_hex(&[&bytes]) == expected),
                    None => false,
                };
                key_ok && obj_ok
            });
        if manifest_ok {
            return Ok((unit_obj, true));
        }
        let _ = fs::remove_dir_all(&entry_dir);
    }

    fs::create_dir_all(entry_dir.parent().expect("cgu cache parent"))
        .map_err(|e| format!("create cgu cache dir: {e}"))?;
    let tmp_dir = env::temp_dir().join(format!("reml_cgu_{}_{}", std::process::id(), key));
    fs::create_dir_all(&tmp_dir).map_err(|e| format!("create tmp cgu dir: {e}"))?;
    let opt_ll = tmp_dir.join("opt.ll");
    let tmp_obj = tmp_dir.join("unit.o");

    let (pipeline, llc_opt) = match opt_level {
        OptimizationLevel::O0 => ("default<O0>", "-O0"),
        OptimizationLevel::O1 => ("default<O1>", "-O1"),
        OptimizationLevel::O2 => ("default<O2>", "-O2"),
        OptimizationLevel::O3 => ("default<O3>", "-O3"),
        OptimizationLevel::Os => ("default<Os>", "-O2"),
    };
    let opt = llvm_tool("opt", "REML_LLVM_OPT");
    let llc = llvm_tool("llc", "REML_LLC");

    let compile_res = (|| {
        let mut opt_cmd = Command::new(&opt);
        opt_cmd
            .arg(format!("-passes=verify,{pipeline},verify"))
            .arg("-S")
            .arg(ll_path)
            .arg("-o")
            .arg(&opt_ll);
        run_llvm_gate_command(opt_cmd, "cgu_opt", None)?;

        let mut llc_cmd = Command::new(&llc);
        llc_cmd
            .arg(llc_opt)
            .arg("-filetype=obj")
            .arg(&opt_ll)
            .arg("-o")
            .arg(&tmp_obj);
        run_llvm_gate_command(llc_cmd, "cgu_llc", None)?;

        let obj_bytes = fs::read(&tmp_obj).map_err(|e| format!("read tmp unit.o: {e}"))?;
        let obj_sha256 = sha256_hex(&[&obj_bytes]);
        let manifest = format!(
            "{{\"format_version\":2,\"cgu_key\":\"{key}\",\"obj_sha256\":\"{obj_sha256}\"}}\n"
        );
        let tmp_entry = entry_dir.with_extension(format!("tmp-{}", std::process::id()));
        fs::create_dir_all(&tmp_entry).map_err(|e| format!("create tmp entry: {e}"))?;
        let dest_obj = tmp_entry.join("unit.o");
        fs::write(&dest_obj, &obj_bytes).map_err(|e| format!("write unit.o: {e}"))?;
        fs::write(tmp_entry.join("complete.json"), manifest)
            .map_err(|e| format!("write complete.json: {e}"))?;
        match fs::rename(&tmp_entry, &entry_dir) {
            Ok(()) => {}
            Err(_) if unit_obj.is_file() && complete.is_file() => {
                let _ = fs::remove_dir_all(&tmp_entry);
            }
            Err(e) => {
                let _ = fs::remove_dir_all(&tmp_entry);
                return Err(format!("publish cgu cache entry: {e}"));
            }
        }
        Ok(())
    })();
    let _ = fs::remove_dir_all(&tmp_dir);
    compile_res?;
    Ok((unit_obj, false))
}

fn extract_referenced_symbols(body: &str) -> std::collections::HashSet<&str> {
    let mut refs = std::collections::HashSet::new();
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'@' {
            let start = i;
            i += 1;
            if i < len && bytes[i] == b'"' {
                i += 1;
                while i < len && bytes[i] != b'"' {
                    i += 1;
                }
                if i < len {
                    i += 1;
                    refs.insert(&body[start..i]);
                }
            } else {
                while i < len
                    && (bytes[i].is_ascii_alphanumeric()
                        || matches!(bytes[i], b'_' | b'$' | b'.' | b'-'))
                {
                    i += 1;
                }
                if i > start + 1 {
                    refs.insert(&body[start..i]);
                }
            }
        } else {
            i += 1;
        }
    }
    refs
}

/// 宣言と一緒にどの単位にも入る定義を、リンクするときに1つにまとめられる形にする。
fn mergeable_definition(decl: &str) -> std::borrow::Cow<'_, str> {
    let linkages = [
        "available_externally ",
        "internal ",
        "private ",
        "linkonce_odr ",
    ];
    match decl.strip_prefix("define ") {
        Some(rest) if !linkages.iter().any(|linkage| rest.starts_with(linkage)) => {
            format!("define linkonce_odr {rest}").into()
        }
        _ => decl.into(),
    }
}

fn emit_cgu_units(
    snapshot: &reml_llvm_backend::BackendDiffSnapshot,
    cgu_dir: &Path,
    opt_level: OptimizationLevel,
    cgu_cache_dir: Option<&Path>,
) -> Result<(), String> {
    use std::collections::{BTreeMap, BTreeSet};

    let emit_started = Instant::now();
    fs::create_dir_all(cgu_dir).map_err(|e| format!("create_dir_all: {e}"))?;
    let mut groups: BTreeMap<String, Vec<&reml_llvm_backend::BackendFunctionRecord>> =
        BTreeMap::new();
    let mut function_decls: BTreeMap<String, String> = BTreeMap::new();
    let mut function_owner: BTreeMap<String, String> = BTreeMap::new();

    for function in &snapshot.functions {
        let cgu = cgu_name_for_function(&function.name);
        groups.entry(cgu.clone()).or_default().push(function);
        if let Some(define_line) = function
            .llvm_ir
            .lines()
            .find(|line| line.trim_start().starts_with("define "))
        {
            if let Some(decl) = define_line_to_declare(define_line) {
                if let Some(at_pos) = decl.find('@') {
                    let sym = decl[at_pos..]
                        .split('(')
                        .next()
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    function_decls.insert(sym.clone(), decl);
                    function_owner.insert(sym, cgu);
                }
            }
        }
    }

    // 別の単位から呼ぶ補助関数や総称関数の実体は、`internal` のままではリンクできない。
    let shared_functions = snapshot
        .functions
        .iter()
        .flat_map(|function| {
            let owners = &function_owner;
            let user = cgu_name_for_function(&function.name);
            extract_referenced_symbols(&function.llvm_ir)
                .into_iter()
                .filter(move |symbol| owners.get(*symbol).is_some_and(|owner| *owner != user))
        })
        .collect::<BTreeSet<_>>();
    // 直和型の構築関数のように、宣言と一緒に渡される定義も大域変数を参照する。
    let shared_definitions = snapshot
        .llvm_decls
        .iter()
        .filter(|decl| decl.trim_start().starts_with("define "))
        .flat_map(|decl| extract_referenced_symbols(decl))
        .collect::<BTreeSet<_>>();

    let external_globals: Vec<(String, String)> = snapshot
        .llvm_globals
        .iter()
        .filter_map(|global| global_line_to_external(global))
        .collect();

    let mut written = Vec::new();
    let mut cache_inputs: Vec<(PathBuf, String)> = Vec::new();
    if !snapshot.llvm_globals.is_empty() {
        let mut buf = String::new();
        buf.push_str("; ModuleID = \"__globals\"\n");
        buf.push_str(&format!("target triple = \"{}\"\n", snapshot.target_triple));
        buf.push_str(&format!(
            "target datalayout = \"{}\"\n\n",
            snapshot.data_layout
        ));
        for global in &snapshot.llvm_globals {
            if is_metadata_line(global) {
                continue;
            }
            // Promote private/internal linkage to external in __globals.ll so other CGUs can link against them.
            let exported = if let Some((lhs, rhs)) = global.split_once('=') {
                let rhs = rhs.trim_start();
                let rhs = rhs
                    .strip_prefix("private ")
                    .or_else(|| rhs.strip_prefix("internal "))
                    .unwrap_or(rhs);
                format!("{}= {rhs}", lhs)
            } else {
                global.clone()
            };
            buf.push_str(&exported);
            buf.push('\n');
        }
        let path = cgu_dir.join("__globals.ll");
        fs::write(&path, buf.as_bytes()).map_err(|e| format!("write {}: {e}", path.display()))?;
        if cgu_cache_dir.is_some() {
            let key = cgu_cache_key(
                &snapshot.target_triple,
                &snapshot.data_layout,
                opt_level,
                buf.as_bytes(),
            );
            cache_inputs.push((path, key));
        }
        written.push("__globals.ll".to_string());
    }

    for (cgu, functions) in &groups {
        let mut buf = String::new();
        buf.push_str(&format!("; ModuleID = \"{cgu}\"\n"));
        buf.push_str(&format!("target triple = \"{}\"\n", snapshot.target_triple));
        buf.push_str(&format!(
            "target datalayout = \"{}\"\n\n",
            snapshot.data_layout
        ));
        for decl in &snapshot.llvm_decls {
            buf.push_str(&mergeable_definition(decl));
            buf.push('\n');
        }
        if !snapshot.llvm_decls.is_empty() {
            buf.push('\n');
        }
        let mut body = String::new();
        for function in functions {
            let ir = strip_dbg_from_function_ir(&function.llvm_ir);
            let shared = extract_referenced_symbols(ir.lines().next().unwrap_or_default())
                .iter()
                .any(|symbol| shared_functions.contains(symbol));
            if shared {
                body.push_str(&ir.replacen("define internal ", "define ", 1));
            } else {
                body.push_str(&ir);
            }
            body.push('\n');
        }
        let refs = extract_referenced_symbols(&body);
        let mut wrote_global = false;
        for (sym, ext) in &external_globals {
            if refs.contains(sym.as_str()) || shared_definitions.contains(sym.as_str()) {
                buf.push_str(ext);
                buf.push('\n');
                wrote_global = true;
            }
        }
        if wrote_global {
            buf.push('\n');
        }

        let mut referenced_externs = BTreeSet::new();
        for sym in &refs {
            if let Some(owner) = function_owner.get(*sym) {
                if owner != cgu {
                    referenced_externs.insert(*sym);
                }
            }
        }
        for sym in referenced_externs {
            if let Some(decl) = function_decls.get(sym) {
                buf.push_str(decl);
                buf.push('\n');
            }
        }
        buf.push('\n');
        buf.push_str(&body);

        let filename = format!("{}.ll", sanitize_cgu_filename(cgu));
        let path = cgu_dir.join(&filename);
        fs::write(&path, buf.as_bytes()).map_err(|e| format!("write {}: {e}", path.display()))?;
        if cgu_cache_dir.is_some() {
            let key = cgu_cache_key(
                &snapshot.target_triple,
                &snapshot.data_layout,
                opt_level,
                buf.as_bytes(),
            );
            cache_inputs.push((path, key));
        }
        written.push(filename);
    }
    let emit_ms = emit_started.elapsed().as_secs_f64() * 1000.0;

    let mut objects = Vec::new();
    let mut cache_hits = 0usize;
    let mut cache_misses = 0usize;
    let codegen_started = Instant::now();
    if let Some(cache_dir) = cgu_cache_dir {
        let compiled = std::thread::scope(|scope| {
            let handles = cache_inputs
                .iter()
                .map(|(ll_path, key)| {
                    scope.spawn(|| compile_cgu_object_cached(ll_path, cache_dir, key, opt_level))
                })
                .collect::<Vec<_>>();
            handles
                .into_iter()
                .map(|h| h.join().expect("cgu compile thread panicked"))
                .collect::<Result<Vec<_>, String>>()
        })?;
        for (obj_path, hit) in compiled {
            if hit {
                cache_hits += 1;
            } else {
                cache_misses += 1;
            }
            objects.push(obj_path.to_string_lossy().into_owned());
        }
        if env::var_os("REML_CGU_CACHE_STATS").is_some() {
            eprintln!(
                "[CGUCACHE] units={} hit={} miss={} emit_ms={:.2} codegen_ms={:.2}",
                written.len(),
                cache_hits,
                cache_misses,
                emit_ms,
                codegen_started.elapsed().as_secs_f64() * 1000.0
            );
        }
    }

    let units_json = written
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(",");
    let objects_json = objects
        .iter()
        .map(|path| format!("\"{}\"", path.replace('\\', "\\\\").replace('"', "\\\"")))
        .collect::<Vec<_>>()
        .join(",");
    let manifest = format!("{{\"units\":[{units_json}],\"objects\":[{objects_json}]}}\n");
    fs::write(cgu_dir.join("manifest.json"), manifest)
        .map_err(|e| format!("write manifest.json: {e}"))?;
    Ok(())
}

/// Entry point for `reml_backend`.
fn main() {
    if let Err(error) = run_on_compiler_stack("reml-backend", run) {
        eprintln!("コード生成用のスレッドを起動できません: {error}");
        std::process::exit(1);
    }
}

fn run() {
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
    let snapshot_started = Instant::now();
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
    let snapshot_ms = snapshot_started.elapsed().as_secs_f64() * 1000.0;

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
    let skip_monolithic_verify = args.emit_cgu_dir.is_some()
        && args.cgu_cache_dir.is_some()
        && args.emit_llvm.is_none()
        && args.emit_optimized_llvm.is_none()
        && !args.emit_on_error;
    if !skip_monolithic_verify {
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
    }
    let cgu_started = Instant::now();
    if let Some(cgu_dir) = args.emit_cgu_dir.as_deref() {
        if let Err(err) =
            emit_cgu_units(&snapshot, cgu_dir, args.opt_level, args.cgu_cache_dir.as_deref())
        {
            eprintln!("CGU の出力に失敗しました: {err}");
            std::process::exit(2);
        }
    }
    if env::var_os("REML_CGU_CACHE_STATS").is_some() {
        eprintln!(
            "[BACKEND-PROFILE] snapshot_ms={:.2} cgu_total_ms={:.2} skip_monolith={}",
            snapshot_ms,
            cgu_started.elapsed().as_secs_f64() * 1000.0,
            skip_monolithic_verify
        );
    }
    if !snapshot.passed {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::sha256_hex;

    #[test]
    fn sha256_hex_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(&[b""]),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(&[b"abc"]),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(&[b"a", b"b", b"c"]),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
