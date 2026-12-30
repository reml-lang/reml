use reml_mir::{is_canonical_capability_id, CapabilityStage};
use reml_interpreter::{ExecutableMirProgram, HostMode, InterpreterOptions, MirValue};
use std::process::ExitCode;
use std::time::{Duration, Instant};

const USAGE: &str = "usage: reml_mir_run <mir.json> [entry] [--print-main-result | --print-lexer-observation | --print-cst-observation] [--arg-text-file PATH | --arg-bytes-file PATH] [--capability NAME[@STAGE]] [--inherit-env] [--metrics-file PATH] [--max-steps N] [--max-allocation-bytes N] [--max-call-depth N] [--wall-time-ms N]";
const MIR_INTERPRETER_STACK_BYTES: usize = 64 * 1024 * 1024;

#[cfg(target_os = "macos")]
fn current_rss_bytes() -> u64 {
    #[repr(C)]
    struct TimeValue {
        seconds: i32,
        microseconds: i32,
    }
    #[repr(C)]
    struct MachTaskBasicInfo {
        virtual_size: u64,
        resident_size: u64,
        resident_size_max: u64,
        user_time: TimeValue,
        system_time: TimeValue,
        policy: i32,
        suspend_count: i32,
    }
    unsafe extern "C" {
        static mach_task_self_: u32;
        fn task_info(
            target_task: u32,
            flavor: i32,
            task_info_out: *mut i32,
            task_info_count: *mut u32,
        ) -> i32;
    }
    let mut info = MachTaskBasicInfo {
        virtual_size: 0,
        resident_size: 0,
        resident_size_max: 0,
        user_time: TimeValue {
            seconds: 0,
            microseconds: 0,
        },
        system_time: TimeValue {
            seconds: 0,
            microseconds: 0,
        },
        policy: 0,
        suspend_count: 0,
    };
    let mut count = (std::mem::size_of::<MachTaskBasicInfo>() / std::mem::size_of::<i32>()) as u32;
    // SAFETY: `info` is a writable `MACH_TASK_BASIC_INFO` buffer with the matching word count.
    let status = unsafe {
        task_info(
            mach_task_self_,
            20,
            (&mut info as *mut MachTaskBasicInfo).cast::<i32>(),
            &mut count,
        )
    };
    if status == 0 {
        info.resident_size
    } else {
        0
    }
}

#[cfg(target_os = "macos")]
fn release_allocator_pages() {
    unsafe extern "C" {
        fn malloc_default_zone() -> *mut std::ffi::c_void;
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: the default malloc zone is process-owned and pressure relief only asks
    // the allocator to return already-free pages; it does not invalidate live blocks.
    unsafe {
        malloc_zone_pressure_relief(malloc_default_zone(), 0);
    }
}

#[cfg(not(target_os = "macos"))]
fn release_allocator_pages() {}

#[cfg(target_os = "linux")]
fn current_rss_bytes() -> u64 {
    let Ok(statm) = std::fs::read_to_string("/proc/self/statm") else {
        return 0;
    };
    let Some(pages) = statm
        .split_whitespace()
        .nth(1)
        .and_then(|value| value.parse::<u64>().ok())
    else {
        return 0;
    };
    pages.saturating_mul(4096)
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn current_rss_bytes() -> u64 {
    0
}

#[derive(Clone, Copy, Default)]
struct ProcessUsage {
    user_cpu_ns: u64,
    system_cpu_ns: u64,
    peak_rss_bytes: u64,
}

#[cfg(unix)]
fn process_usage() -> ProcessUsage {
    #[repr(C)]
    struct Timeval {
        seconds: i64,
        microseconds: i64,
    }
    #[repr(C)]
    struct Rusage {
        user: Timeval,
        system: Timeval,
        max_rss: i64,
        padding: [i64; 13],
    }
    unsafe extern "C" {
        fn getrusage(who: i32, usage: *mut Rusage) -> i32;
    }
    let mut usage = Rusage {
        user: Timeval {
            seconds: 0,
            microseconds: 0,
        },
        system: Timeval {
            seconds: 0,
            microseconds: 0,
        },
        max_rss: 0,
        padding: [0; 13],
    };
    // SAFETY: `usage` is a writable platform `rusage` prefix with sufficient trailing storage.
    if unsafe { getrusage(0, &mut usage) } != 0 {
        return ProcessUsage::default();
    }
    let peak_rss_bytes = if cfg!(target_os = "macos") {
        usage.max_rss.max(0) as u64
    } else {
        (usage.max_rss.max(0) as u64).saturating_mul(1024)
    };
    let timeval_ns = |value: Timeval| {
        (value.seconds.max(0) as u64)
            .saturating_mul(1_000_000_000)
            .saturating_add((value.microseconds.max(0) as u64).saturating_mul(1_000))
    };
    ProcessUsage {
        user_cpu_ns: timeval_ns(usage.user),
        system_cpu_ns: timeval_ns(usage.system),
        peak_rss_bytes,
    }
}

#[cfg(not(unix))]
fn process_usage() -> ProcessUsage {
    ProcessUsage::default()
}

fn parse_u64(flag: &str, value: Option<String>) -> Result<u64, String> {
    let value = value.ok_or_else(|| format!("{flag} requires a value"))?;
    value
        .parse()
        .map_err(|_| format!("{flag} requires an unsigned integer: {value}"))
}

fn main() -> ExitCode {
    match std::thread::Builder::new()
        .name("reml-mir-run".into())
        .stack_size(MIR_INTERPRETER_STACK_BYTES)
        .spawn(run_cli)
    {
        Ok(thread) => thread.join().unwrap_or_else(|_| {
            eprintln!("execution.mir.internal_failure: MIR interpreter thread panicked");
            ExitCode::from(1)
        }),
        Err(error) => {
            eprintln!("execution.mir.internal_failure: {error}");
            ExitCode::from(1)
        }
    }
}

fn run_cli() -> ExitCode {
    let mut raw = std::env::args().skip(1);
    let mut positional = Vec::new();
    let mut print_main_result = false;
    let mut print_lexer_observation = false;
    let mut print_cst_observation = false;
    let mut arg_text_file = None;
    let mut arg_bytes_file = None;
    let mut metrics_file = None;
    let mut options = InterpreterOptions::default();
    while let Some(arg) = raw.next() {
        let parsed = match arg.as_str() {
            "--print-main-result" => {
                print_main_result = true;
                Ok(())
            }
            "--print-lexer-observation" => {
                print_lexer_observation = true;
                Ok(())
            }
            "--print-cst-observation" => {
                print_cst_observation = true;
                Ok(())
            }
            "--arg-text-file" => {
                arg_text_file = raw.next();
                if arg_text_file.is_none() {
                    Err("--arg-text-file requires a path".into())
                } else {
                    Ok(())
                }
            }
            "--arg-bytes-file" => {
                arg_bytes_file = raw.next();
                if arg_bytes_file.is_none() {
                    Err("--arg-bytes-file requires a path".into())
                } else {
                    Ok(())
                }
            }
            "--metrics-file" => {
                metrics_file = raw.next();
                if metrics_file.is_none() {
                    Err("--metrics-file requires a path".into())
                } else {
                    Ok(())
                }
            }
            "--capability" => raw
                .next()
                .ok_or_else(|| "--capability requires a name".to_string())
                .and_then(|capability| {
                    if let Some((id, stage)) = capability.rsplit_once('@') {
                        let stage = CapabilityStage::parse(stage)
                            .filter(|_| is_canonical_capability_id(id))
                            .ok_or_else(|| format!("--capability {capability} の ID または Stage が不正です"))?;
                        options.grant_capability(id.to_owned(), stage);
                    } else {
                        options.grant_capability(capability, CapabilityStage::Stable);
                    }
                    Ok(())
                }),
            "--inherit-env" => {
                options.host = HostMode::Normal {
                    environment: Default::default(),
                };
                Ok(())
            }
            "--max-steps" => parse_u64(&arg, raw.next()).map(|value| {
                options.budget.max_steps = value;
            }),
            "--max-allocation-bytes" => parse_u64(&arg, raw.next()).map(|value| {
                options.budget.max_allocation_bytes = value;
            }),
            "--max-call-depth" => parse_u64(&arg, raw.next()).and_then(|value| {
                options.budget.max_call_depth = usize::try_from(value)
                    .map_err(|_| format!("--max-call-depth is outside usize: {value}"))?;
                Ok(())
            }),
            "--wall-time-ms" => parse_u64(&arg, raw.next()).map(|value| {
                options.budget.wall_time = Duration::from_millis(value);
            }),
            _ if arg.starts_with("--") => Err(format!("unknown option: {arg}")),
            _ => {
                positional.push(arg);
                Ok(())
            }
        };
        if let Err(message) = parsed {
            eprintln!("{message}\n{USAGE}");
            return ExitCode::from(2);
        }
    }
    let Some(path) = positional.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let entry = positional.get(1).cloned().unwrap_or_else(|| "main".into());
    if positional.len() > 2 {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    let process_start_rss_bytes = metrics_file.as_ref().map(|_| current_rss_bytes());
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("execution.mir.input_read: {path}: {error}");
            return ExitCode::from(2);
        }
    };
    let program = match ExecutableMirProgram::load_json(&bytes) {
        Ok(program) => program,
        Err(diagnostic) => {
            eprintln!("{}: {}", diagnostic.code, diagnostic.message);
            return ExitCode::from(2);
        }
    };
    if arg_text_file.is_some() && arg_bytes_file.is_some() {
        eprintln!("--arg-text-file and --arg-bytes-file are mutually exclusive\n{USAGE}");
        return ExitCode::from(2);
    }
    let arguments = match (arg_text_file, arg_bytes_file) {
        (Some(path), None) => match std::fs::read_to_string(&path) {
            Ok(value) => vec![MirValue::String(value)],
            Err(error) => {
                eprintln!("execution.mir.argument_read: {path}: {error}");
                return ExitCode::from(2);
            }
        },
        (None, Some(path)) => match std::fs::read(&path) {
            Ok(value) => vec![MirValue::ByteBuffer(value.into())],
            Err(error) => {
                eprintln!("execution.mir.argument_read: {path}: {error}");
                return ExitCode::from(2);
            }
        },
        (None, None) => Vec::new(),
        (Some(_), Some(_)) => unreachable!("mutual exclusion checked above"),
    };
    let input_loaded_rss_bytes = metrics_file.as_ref().map(|_| current_rss_bytes());
    let before_workload_rss_bytes = metrics_file.as_ref().map(|_| current_rss_bytes());
    let usage_before_workload = metrics_file.as_ref().map(|_| process_usage());
    let workload_started = Instant::now();
    let outcome = program.run(&entry, arguments, options);
    let workload_elapsed_ns =
        u64::try_from(workload_started.elapsed().as_nanos()).unwrap_or(u64::MAX);
    let after_workload_rss_bytes = metrics_file.as_ref().map(|_| current_rss_bytes());
    let usage_after_workload = metrics_file.as_ref().map(|_| process_usage());
    let usage = outcome.usage.clone();
    print!("{}", outcome.stdout);
    if print_lexer_observation {
        if let Some(observation) = outcome.lexer_observation.as_ref() {
            println!(
                "{}",
                serde_json::to_string(observation).expect("lexer observation is JSON serializable")
            );
        }
    }
    if print_cst_observation {
        if let Some(observation) = outcome.cst_observation.as_ref() {
            println!(
                "{}",
                serde_json::to_string(observation).expect("CST observation is JSON serializable")
            );
        }
    }
    // `main` の文字列は実行器が標準出力へ加える。
    if print_main_result && entry != "main" && program.entry_return_type(&entry) == Some("Str") {
        if let Some(value) = outcome.value.as_deref() {
            println!("{value}");
        }
    }
    eprint!("{}", outcome.stderr);
    let exit = if let Some(diagnostic) = outcome.diagnostic.as_ref() {
        eprintln!("{}: {}", diagnostic.code, diagnostic.message);
        ExitCode::from(1)
    } else {
        let status = outcome.exit_status.unwrap_or(0);
        u8::try_from(status)
            .ok()
            .map(ExitCode::from)
            .unwrap_or_else(|| ExitCode::from(1))
    };
    let correct = outcome.diagnostic.is_none() && outcome.exit_status.unwrap_or(0) == 0;
    drop(outcome);
    if let Some(path) = metrics_file {
        release_allocator_pages();
        let metrics = serde_json::json!({
            "schema": "reml.std.parse.process-memory-sample/1",
            "correct": correct,
            "workload_elapsed_ns": workload_elapsed_ns,
            "workload_user_cpu_ns": usage_after_workload.unwrap_or_default().user_cpu_ns
                .saturating_sub(usage_before_workload.unwrap_or_default().user_cpu_ns),
            "workload_system_cpu_ns": usage_after_workload.unwrap_or_default().system_cpu_ns
                .saturating_sub(usage_before_workload.unwrap_or_default().system_cpu_ns),
            "process_start_rss_bytes": process_start_rss_bytes.unwrap_or(0),
            "input_loaded_rss_bytes": input_loaded_rss_bytes.unwrap_or(0),
            "before_workload_rss_bytes": before_workload_rss_bytes.unwrap_or(0),
            "after_workload_rss_bytes": after_workload_rss_bytes.unwrap_or(0),
            "peak_rss_bytes": usage_after_workload.unwrap_or_default().peak_rss_bytes,
            "after_release_rss_bytes": current_rss_bytes(),
            "allocation_count": usage.allocation_count,
            "allocation_bytes": usage.allocation_bytes,
            "steps": usage.steps,
        });
        if let Err(error) = std::fs::write(
            &path,
            serde_json::to_vec(&metrics).expect("metrics JSON is serializable"),
        ) {
            eprintln!("execution.mir.metrics_write: {path}: {error}");
            return ExitCode::from(2);
        }
    }
    exit
}
