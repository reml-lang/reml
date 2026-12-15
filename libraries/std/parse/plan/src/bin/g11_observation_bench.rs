use reml_parse_plan::{
    execute, execute_observed, verify, CallbackError, CallbackHost, CallbackRef, ExecutionLimits,
    NodeId, ObservationConfig, ParserPlan, PlanNode, PlanValue, VerifyLimits, PLAN_FORMAT_VERSION,
};
use serde::Serialize;
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::BTreeMap;
use std::hint::black_box;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

struct CountingAllocator;

static ALLOCATION_CALLS: AtomicU64 = AtomicU64::new(0);
static ALLOCATED_BYTES: AtomicU64 = AtomicU64::new(0);

// SAFETY: all operations are delegated unchanged to `System`; the atomics only collect counters.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATION_CALLS.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(layout.size() as u64, Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOCATION_CALLS.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(new_size as u64, Ordering::Relaxed);
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

#[derive(Default)]
struct Host;

impl CallbackHost for Host {
    fn invoke(
        &mut self,
        _callback: &CallbackRef,
        _value: PlanValue,
    ) -> Result<PlanValue, CallbackError> {
        unreachable!("callback-free benchmark")
    }
}

#[derive(Serialize)]
struct Report {
    schema: &'static str,
    iterations: usize,
    input_bytes: usize,
    plan_serialized_bytes: usize,
    compile_verify_nanos: u128,
    baseline_elapsed_nanos: u128,
    observed_elapsed_nanos: u128,
    baseline_throughput_bytes_per_second: f64,
    observed_throughput_bytes_per_second: f64,
    observation_overhead_ratio: f64,
    observed_allocation_calls: u64,
    observed_allocated_bytes: u64,
    retained_values: u64,
    retained_owned_bytes: u64,
    trace_events: usize,
    dropped_trace_events: u64,
    backtrack_count: u64,
}

fn main() {
    let iterations = std::env::args()
        .nth(1)
        .and_then(|value| value.parse().ok())
        .unwrap_or(20);
    let block = "a".repeat(1_024);
    let input = block.repeat(1_024);
    let plan = ParserPlan {
        version: PLAN_FORMAT_VERSION,
        root: NodeId(3),
        nodes: vec![
            PlanNode::Literal { text: block },
            PlanNode::Repeat {
                child: NodeId(0),
                min: 1_024,
                max: Some(1_024),
                discard: false,
            },
            PlanNode::Eof,
            PlanNode::SkipRight {
                left: NodeId(1),
                right: NodeId(2),
            },
        ],
        constants: Vec::new(),
        source_map: Vec::new(),
        declared_limits: None,
        metadata: BTreeMap::new(),
    };
    let verify_limits = VerifyLimits::default();
    let execution_limits = ExecutionLimits {
        max_input_bytes: input.len(),
        max_steps: 10_000_000,
        max_call_depth: 256,
        max_diagnostics: 16,
        max_repeat_items: 2_048,
        max_expected_items: 128,
        max_context_depth: 64,
        max_recovery_scan: 1 << 20,
        recovery_enabled: true,
        ascii_whitespace_only: false,
        ..Default::default()
    };

    let compile_started = Instant::now();
    verify(&plan, &verify_limits).expect("valid benchmark plan");
    let plan_serialized_bytes = serde_json::to_vec(&plan).unwrap().len();
    let compile_verify_nanos = compile_started.elapsed().as_nanos();

    for _ in 0..2 {
        black_box(execute(
            &plan,
            &input,
            &verify_limits,
            &execution_limits,
            &mut Host,
        ));
    }
    let baseline_started = Instant::now();
    for _ in 0..iterations {
        black_box(execute(
            &plan,
            &input,
            &verify_limits,
            &execution_limits,
            &mut Host,
        ));
    }
    let baseline_elapsed_nanos = baseline_started.elapsed().as_nanos();

    ALLOCATION_CALLS.store(0, Ordering::Relaxed);
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);
    let observed_started = Instant::now();
    let mut last = None;
    for _ in 0..iterations {
        last = Some(
            execute_observed(
                &plan,
                &input,
                &verify_limits,
                &execution_limits,
                ObservationConfig {
                    trace: true,
                    rule_timing: true,
                    max_trace_events: 10_000,
                },
                &mut Host,
            )
            .unwrap(),
        );
        black_box(&last);
    }
    let observed_elapsed_nanos = observed_started.elapsed().as_nanos();
    let observed_allocation_calls = ALLOCATION_CALLS.load(Ordering::Relaxed);
    let observed_allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    let last = last.unwrap();
    let total_bytes = input.len().saturating_mul(iterations) as f64;
    let per_second = |nanos: u128| total_bytes / (nanos as f64 / 1_000_000_000.0);
    let report = Report {
        schema: "reml.std-parse-g11-benchmark/1",
        iterations,
        input_bytes: input.len(),
        plan_serialized_bytes,
        compile_verify_nanos,
        baseline_elapsed_nanos,
        observed_elapsed_nanos,
        baseline_throughput_bytes_per_second: per_second(baseline_elapsed_nanos),
        observed_throughput_bytes_per_second: per_second(observed_elapsed_nanos),
        observation_overhead_ratio: observed_elapsed_nanos as f64 / baseline_elapsed_nanos as f64,
        observed_allocation_calls,
        observed_allocated_bytes,
        retained_values: last.retained_allocations.values,
        retained_owned_bytes: last.retained_allocations.owned_bytes,
        trace_events: last.trace.len(),
        dropped_trace_events: last.dropped_trace_events,
        backtrack_count: last.execution.metrics.backtrack_count,
    };
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
