use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use reml_interpreter::{
    debug_session_channel, DebugResumeAction, ExecutableMirProgram, InterpreterOptions,
    SourceBreakpoint,
};

fn fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/examples/runtime_smoke/typed-execution-graph.reml")
}

fn builder_fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/examples/runtime_smoke/typed-execution-graph-builder.reml")
}

fn compile_program(source: &str) -> ExecutableMirProgram {
    let repository = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(std::path::Path::parent)
        .unwrap();
    let frontend = repository
        .join("compiler/frontend/target/debug")
        .join(format!("reml_frontend{}", std::env::consts::EXE_SUFFIX));
    let temporary = tempfile::tempdir().unwrap();
    let source_path = temporary.path().join("graph.reml");
    let mir_path = temporary.path().join("graph.mir.json");
    std::fs::write(&source_path, source).unwrap();
    let output = Command::new(frontend)
        .args(["--output", "json", "--emit-mir"])
        .arg(&mir_path)
        .arg(&source_path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    ExecutableMirProgram::load_json(&std::fs::read(mir_path).unwrap()).unwrap()
}

#[test]
fn public_mir_entry_executes_typed_graph_to_42() {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "mir"])
        .arg(fixture())
        .output()
        .expect("run typed execution graph through public CLI");
    assert_eq!(
        output.status.code(),
        Some(42),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn public_mir_entry_executes_dynamic_builder_through_shared_validator() {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "mir"])
        .arg(builder_fixture())
        .output()
        .expect("run dynamic typed execution graph through public CLI");
    assert_eq!(
        output.status.code(),
        Some(42),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn unsupported_engine_rejects_typed_graph_before_node_execution() {
    let output = Command::new(env!("CARGO_BIN_EXE_reml"))
        .args(["run", "--engine", "aot"])
        .arg(fixture())
        .output()
        .expect("reject typed execution graph on unsupported engine");
    assert_ne!(output.status.code(), Some(42));
    assert!(
        output.stdout.is_empty(),
        "nodes must not emit before rejection"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("execution")
            && (stderr.contains("unsupported")
                || stderr.contains("frontend_failed")
                || stderr.contains("backend")),
        "{stderr}"
    );
}

#[test]
fn public_mir_entry_releases_graph_resources_on_node_failure_and_cancel() {
    let baseline = std::fs::read_to_string(fixture()).unwrap();
    let failed_source = baseline.replace("fn source() -> int = 40", "fn source() -> int = 1 / 0");
    let failed =
        compile_program(&failed_source).run("main", Vec::new(), InterpreterOptions::default());
    assert_eq!(failed.value.as_deref(), Some("1"));
    assert!(failed.resource_leaks.is_empty());
    assert!(failed
        .operations
        .iter()
        .any(|event| event.status == "failed"));

    let cancelled_source = baseline.replace(
        "fn source() -> int = 40",
        "fn source() -> int = {\n  let value = 40\n  value\n}",
    );
    let program = compile_program(&cancelled_source);
    let mut options = InterpreterOptions::default();
    let signal = Arc::clone(&options.cancellation);
    let (controller, stops) = debug_session_channel();
    options.debug.controller = Some(controller.clone());
    options.debug.source_breakpoints.push(SourceBreakpoint {
        path: "graph.reml".into(),
        line: 2,
        condition: None,
    });
    let worker = std::thread::spawn(move || {
        let stopped = stops.recv_timeout(Duration::from_secs(10));
        signal.store(true, Ordering::Relaxed);
        controller.resume(DebugResumeAction::Continue);
        stopped
    });
    let cancelled = program.run("main", Vec::new(), options);
    let stopped = worker.join().unwrap().expect("source ノードの停止イベント");
    assert_eq!(stopped.snapshot.function, "source");
    assert!(cancelled.resource_leaks.is_empty());
    assert!(
        cancelled.operations.iter().any(|event| {
            event.status == "failed"
                && event.reason.as_deref() == Some("execution.mir.budget_exhausted")
        }),
        "{cancelled:?}"
    );
}
