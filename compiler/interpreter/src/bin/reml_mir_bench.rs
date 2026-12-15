//! Emits reproducible typed MIR interpreter microbenchmarks as JSON.

use reml_api_ids::StdApiId;
use reml_contracts::execution::ExecutionProfileId;
use reml_interpreter::{
    DebugOptions, ExecutableMirProgram, HostMode, InterpreterOptions, MirValue,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

fn envelope(functions: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "schema_version":"frontend-mir/0.8",
        "producer":{"name":"reml-frontend","version":"0.0.0"},
        "target_contract":{"name":"reml-backend-mir","version":"0.4"},
        "functions": functions
    }))
    .unwrap()
}

fn literal(id: usize, value: i64) -> Value {
    json!({"id":id,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":value,"raw":value.to_string(),"base":"base10"}}})
}

fn scalar_program(size: usize) -> Vec<u8> {
    let mut exprs = vec![literal(0, 0)];
    let mut current = 0;
    for index in 0..size {
        let literal_id = exprs.len();
        exprs.push(literal(literal_id, (index % 7) as i64));
        let add_id = exprs.len();
        exprs.push(json!({"id":add_id,"ty":"i64","kind":{"kind":"binary","operator":"+","left":current,"right":literal_id}}));
        current = add_id;
    }
    envelope(json!([{"name":"main","return_type":"i64","body":current,"exprs":exprs}]))
}

fn recursion_program(depth: i64) -> Vec<u8> {
    envelope(json!([
        {"name":"count_down","params":[{"name":"value","span":{"start":0,"end":0},"ty":"i64"}],"return_type":"i64","body":11,"exprs":[
            {"id":0,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"value"}}},
            {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
            {"id":2,"ty":"Bool","kind":{"kind":"binary","operator":"==","left":0,"right":1}},
            {"id":3,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":0,"raw":"0","base":"base10"}}},
            {"id":4,"ty":"(i64)->i64","kind":{"kind":"identifier","ident":{"name":"count_down"}}},
            {"id":5,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"value"}}},
            {"id":6,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
            {"id":7,"ty":"i64","kind":{"kind":"binary","operator":"-","left":5,"right":6}},
            {"id":8,"ty":"i64","kind":{"kind":"call","callee":4,"args":[7]}},
            {"id":9,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":1,"raw":"1","base":"base10"}}},
            {"id":10,"ty":"i64","kind":{"kind":"binary","operator":"+","left":8,"right":9}},
            {"id":11,"ty":"i64","kind":{"kind":"if_else","condition":2,"then_branch":3,"else_branch":10}}
        ]},
        {"name":"main","return_type":"i64","body":2,"exprs":[
            {"id":0,"ty":"(i64)->i64","kind":{"kind":"identifier","ident":{"name":"count_down"}}},
            {"id":1,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":depth,"raw":depth.to_string(),"base":"base10"}}},
            {"id":2,"ty":"i64","kind":{"kind":"call","callee":0,"args":[1]}}
        ]}
    ]))
}

fn closure_program() -> Vec<u8> {
    envelope(json!([{"name":"main","return_type":"i64","body":8,"exprs":[
        {"id":0,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":30,"raw":"30","base":"base10"}}},
        {"id":1,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"value"}}},
        {"id":2,"ty":"i64","kind":{"kind":"identifier","ident":{"name":"base"}}},
        {"id":3,"ty":"i64","kind":{"kind":"binary","operator":"+","left":1,"right":2}},
        {"id":4,"ty":"(i64)->i64","kind":{"kind":"lambda","params":[{"name":"value","span":{"start":0,"end":0},"ty":"i64"}],"body":3,"captures":[{"name":"base","span":{"start":0,"end":0},"ty":"i64"}]}},
        {"id":5,"ty":"(i64)->i64","kind":{"kind":"identifier","ident":{"name":"add"}}},
        {"id":6,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":12,"raw":"12","base":"base10"}}},
        {"id":7,"ty":"i64","kind":{"kind":"call","callee":5,"args":[6]}},
        {"id":8,"ty":"i64","kind":{"kind":"block","statements":[
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"base"}},"value":0,"mutable":false}},
            {"kind":{"kind":"let","pattern":{"span":{"start":0,"end":0},"kind":{"kind":"var","name":"add"}},"value":4,"mutable":false}}
        ],"tail":7}}
    ]}]))
}

fn allocation_program(size: usize) -> Vec<u8> {
    let elements: Vec<_> = (0..size).map(|value| json!({"kind":{"kind":"literal","value":{"kind":"int","value":value,"raw":value.to_string(),"base":"base10"}}})).collect();
    envelope(
        json!([{"name":"main","return_type":"[i64]","body":0,"exprs":[
            {"id":0,"ty":"[i64]","kind":{"kind":"literal","value":{"kind":"array","elements":elements}}}
        ]}]),
    )
}

fn pattern_program(arms: usize) -> Vec<u8> {
    let mut exprs = vec![literal(0, (arms - 1) as i64)];
    let mut match_arms = Vec::new();
    for value in 0..arms {
        let body = exprs.len();
        exprs.push(literal(body, value as i64));
        match_arms.push(json!({"pattern":{"span":{"start":0,"end":0},"kind":{"kind":"literal","value":{"kind":"int","value":value,"raw":value.to_string(),"base":"base10"}}},"body":body}));
    }
    let body = exprs.len();
    exprs.push(json!({"id":body,"ty":"i64","kind":{"kind":"match","target":0,"arms":match_arms,"lowering":{"arms":[]}}}));
    envelope(json!([{"name":"main","return_type":"i64","body":body,"exprs":exprs}]))
}

fn std_operation_program() -> Vec<u8> {
    let path = "std.math.round_to";
    let id = StdApiId::from_canonical_path(path).0;
    envelope(json!([{"name":"main","return_type":"i64","body":4,"exprs":[
        {"id":0,"ty":"(Float,i64)->Float","std_api_id":id,"kind":{"kind":"identifier","ident":{"name":path}}},
        {"id":1,"ty":"Float","kind":{"kind":"literal","value":{"kind":"float","raw":"12.345"}}},
        {"id":2,"ty":"i64","kind":{"kind":"literal","value":{"kind":"int","value":2,"raw":"2","base":"base10"}}},
        {"id":3,"ty":"Float","std_api_id":id,"kind":{"kind":"call","callee":0,"args":[1,2]}},
        {"id":4,"ty":"i64","kind":{"kind":"block","statements":[{"kind":{"kind":"expr","expr":3}}],"tail":2}}
    ]}]))
}

fn deterministic_io_program() -> Vec<u8> {
    let path = "std.system.env.get";
    let id = StdApiId::from_canonical_path(path).0;
    envelope(
        json!([{"name":"main","return_type":"Result<Option<String>,EnvError>","body":2,"exprs":[
            {"id":0,"ty":"(String)->Result<Option<String>,EnvError>","std_api_id":id,"kind":{"kind":"identifier","ident":{"name":path}}},
            {"id":1,"ty":"String","kind":{"kind":"literal","value":{"kind":"string","value":"BENCH_KEY","string_kind":"normal"}}},
            {"id":2,"ty":"Result<Option<String>,EnvError>","std_api_id":id,"kind":{"kind":"call","callee":0,"args":[1]}}
        ]}]),
    )
}

fn options(trace: bool, deterministic_io: bool) -> InterpreterOptions {
    InterpreterOptions {
        profile: if deterministic_io {
            ExecutionProfileId::Deterministic
        } else {
            ExecutionProfileId::Normal
        },
        capabilities: if deterministic_io {
            BTreeSet::from(["environment".into()])
        } else {
            BTreeSet::new()
        },
        debug: DebugOptions {
            trace,
            max_trace_events: 100_000,
            ..DebugOptions::default()
        },
        host: if deterministic_io {
            HostMode::Deterministic {
                unix_time_ns: 1,
                monotonic_ns: 2,
                random_state: 3,
                files: BTreeMap::new(),
                environment: BTreeMap::from([("BENCH_KEY".into(), "value".into())]),
                io_fixture: None,
            }
        } else {
            HostMode::Deny
        },
        cancellation: Arc::new(AtomicBool::new(false)),
        ..InterpreterOptions::default()
    }
}

fn percentile(mut values: Vec<u64>, p: usize) -> u64 {
    values.sort_unstable();
    values[((values.len() - 1) * p).div_ceil(100)]
}

fn measure(label: &str, bytes: Vec<u8>, trace: bool, deterministic_io: bool) -> Value {
    let program = ExecutableMirProgram::load_json(&bytes)
        .unwrap_or_else(|error| panic!("{label}: valid benchmark MIR: {error:?}"));
    let mut elapsed = Vec::new();
    let mut usage = None;
    for _ in 0..30 {
        let started = Instant::now();
        let outcome = program.run(
            "main",
            Vec::<MirValue>::new(),
            options(trace, deterministic_io),
        );
        assert!(
            outcome.diagnostic.is_none(),
            "{label}: {:?}",
            outcome.diagnostic
        );
        elapsed.push(u64::try_from(started.elapsed().as_nanos()).unwrap_or(u64::MAX));
        usage = Some(outcome.usage);
    }
    let usage = usage.unwrap();
    json!({"scenario":label,"samples":30,"p50_ns":percentile(elapsed.clone(),50),"p95_ns":percentile(elapsed,95),"steps":usage.steps,"allocation_bytes":usage.allocation_bytes,"trace":trace})
}

fn main() {
    let results = vec![
        measure("scalar_chain", scalar_program(100), false, false),
        measure("recursive_call", recursion_program(20), false, false),
        measure("closure_capture", closure_program(), false, false),
        measure("pattern_heavy", pattern_program(64), false, false),
        measure(
            "string_array_allocation",
            allocation_program(512),
            false,
            false,
        ),
        measure(
            "std_operation_dispatch",
            std_operation_program(),
            false,
            false,
        ),
        measure("deterministic_io", deterministic_io_program(), false, true),
        measure("trace_off", scalar_program(50), false, false),
        measure("trace_on", scalar_program(50), true, false),
    ];
    println!(
        "{}",
        serde_json::to_string_pretty(
            &json!({"schema":"reml.execution.mir-benchmark/1","results":results})
        )
        .unwrap()
    );
}
