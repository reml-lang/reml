//! Emits JSON benchmarks for ORC startup, sessions, and module size.

#[cfg(feature = "orc-jit")]
use reml_execution::orc::{run_ir_lazy, OrcSession};
#[cfg(feature = "orc-jit")]
use std::time::Instant;

#[cfg(feature = "orc-jit")]
fn module(functions: usize) -> String {
    let mut ir = String::new();
    for index in 0..functions {
        ir.push_str(&format!(
            "define internal i32 @f{index}() {{ ret i32 {} }}\n",
            index % 127
        ));
    }
    ir.push_str("define i32 @main(i32 %argc, ptr %argv) { %v = call i32 @f0() ret i32 %v }\n");
    ir
}

#[cfg(feature = "orc-jit")]
fn percentile(mut values: Vec<u64>, percentile: usize) -> u64 {
    values.sort_unstable();
    let index = ((values.len() - 1) * percentile).div_ceil(100);
    values[index]
}

#[cfg(all(feature = "orc-jit", unix))]
fn peak_rss_bytes() -> u64 {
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
    // SAFETY: getrusage receives a correctly sized writable C struct.
    if unsafe { getrusage(0, &mut usage) } != 0 {
        return 0;
    }
    if cfg!(target_os = "macos") {
        usage.max_rss as u64
    } else {
        (usage.max_rss as u64).saturating_mul(1024)
    }
}

#[cfg(all(feature = "orc-jit", not(unix)))]
fn peak_rss_bytes() -> u64 {
    0
}

#[cfg(feature = "orc-jit")]
fn main() {
    let samples = 20;
    let mut results = Vec::new();
    for function_count in [10, 100, 1000] {
        let ir = module(function_count);
        let mut elapsed = Vec::new();
        for _ in 0..samples {
            let started = Instant::now();
            let mut session = OrcSession::new().expect("session create");
            let (_, exit) = session.add_and_run(&ir, "main", &[]).expect("JIT run");
            assert_eq!(exit, 0);
            elapsed.push(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX));
        }
        let mut lazy_elapsed = Vec::new();
        for _ in 0..samples {
            let started = Instant::now();
            assert_eq!(run_ir_lazy(&ir, "main", &[]).expect("lazy JIT run"), 0);
            lazy_elapsed.push(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX));
        }
        results.push(serde_json::json!({
            "function_count": function_count,
            "samples": samples,
            "cold_p50_ns": percentile(elapsed.clone(), 50),
            "cold_p95_ns": percentile(elapsed, 95),
            "lazy_first_call_p50_ns": percentile(lazy_elapsed.clone(), 50),
            "lazy_first_call_p95_ns": percentile(lazy_elapsed, 95),
        }));
    }
    let ir = module(100);
    let mut session = OrcSession::new().expect("session create");
    let mut generations = Vec::new();
    for _ in 0..samples {
        let started = Instant::now();
        let (_, exit) = session.add_and_run(&ir, "main", &[]).expect("session run");
        assert_eq!(exit, 0);
        generations.push(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX));
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "schema": "reml.execution.jit-benchmark/1",
            "llvm": "19.1+",
            "default_materialization": "eager_module",
            "lazy_materialization": "available_opt_in_and_measured",
            "module_sizes": results,
            "session_generation_p50_ns": percentile(generations.clone(), 50),
            "session_generation_p95_ns": percentile(generations, 95),
            "peak_rss_bytes": peak_rss_bytes(),
        }))
        .unwrap()
    );
}

#[cfg(not(feature = "orc-jit"))]
fn main() {
    eprintln!("execution.jit.orc_unavailable: build with --features orc-jit");
    std::process::exit(1);
}
