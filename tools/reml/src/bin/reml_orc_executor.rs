//! Isolates crashes and timeouts in ORC-generated code from the parent CLI.

use reml_execution::orc::{run_ir_lazy_with_symbols, run_ir_with_symbols};
use std::fs;

fn main() {
    if std::env::var_os(reml_execution::orc::ORC_INTERNAL_SANITIZE_MALLOC_ENV).is_some() {
        std::env::remove_var(reml_execution::orc::ORC_INTERNAL_SANITIZE_MALLOC_ENV);
    }
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.as_slice() == ["--pcre2-version"] {
        #[cfg(feature = "orc-jit")]
        {
            unsafe extern "C" {
                fn reml_write_pcre2_versions() -> std::ffi::c_int;
            }
            // この照会はプロセスにリンクされたPCRE2の設定を標準出力へ書き込む。
            let result = unsafe { reml_write_pcre2_versions() };
            if result != 0 {
                eprintln!("PCRE2の設定を読み取れませんでした");
                std::process::exit(result);
            }
            return;
        }
        #[cfg(not(feature = "orc-jit"))]
        {
            eprintln!("この実行器はORC JITを含んでいません");
            std::process::exit(125);
        }
    }
    if raw.as_slice() == ["--self-check"] {
        if cfg!(feature = "orc-jit") {
            println!(
                "{}",
                serde_json::json!({
                    "schema": reml_execution::orc::ORC_EXECUTOR_HEALTH_SCHEMA,
                    "orc_jit": true,
                    "llvm_version": reml_execution::orc::linked_llvm_version(),
                })
            );
            return;
        }
        eprintln!("execution.jit.orc_unavailable: build with --features orc-jit");
        std::process::exit(125);
    }
    let mut index = 0;
    let mut allowed = Vec::new();
    let mut lazy = false;
    loop {
        match raw.get(index).map(String::as_str) {
            Some("--lazy") => {
                lazy = true;
                index += 1;
            }
            Some("--allow-symbol") => {
                let Some(symbol) = raw.get(index + 1) else {
                    eprintln!(
                        "execution.jit.executor_invalid_request: --allow-symbol requires a value"
                    );
                    std::process::exit(125);
                };
                allowed.push(symbol.as_str());
                index += 2;
            }
            _ => break,
        }
    }
    if raw.get(index).map(String::as_str) == Some("--") {
        index += 1;
    }
    let mut args = raw[index..].iter().cloned();
    let Some(module) = args.next() else {
        eprintln!("execution.jit.executor_invalid_request: module path is required");
        std::process::exit(125);
    };
    let Some(entry) = args.next() else {
        eprintln!("execution.jit.executor_invalid_request: entry is required");
        std::process::exit(125);
    };
    let ir = match fs::read_to_string(&module) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("execution.jit.materialization_failed: {error}");
            std::process::exit(125);
        }
    };
    let program_args: Vec<String> = args.collect();
    let result = if lazy {
        run_ir_lazy_with_symbols(&ir, &entry, &program_args, &allowed)
    } else {
        run_ir_with_symbols(&ir, &entry, &program_args, &allowed)
    };
    match result {
        Ok(status) => std::process::exit(status),
        Err(error) => {
            eprintln!("execution.jit.materialization_failed: {error}");
            std::process::exit(125);
        }
    }
}
