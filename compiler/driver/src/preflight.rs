//! MIR の機能を指定されたエンジンで使用できるか、コード生成に入る前に判定する。
use reml_api_ids::StdApiId;
use reml_contracts::execution::ExecutionDiagnostic;
use reml_contracts::stdlib_api::{canonical_value_path, is_pointer_intrinsic};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

pub fn unsupported_mir_engine_diagnostic(mir: &Path, engine: &str) -> Option<ExecutionDiagnostic> {
    let source = std::fs::read(mir).ok()?;
    let module: Value = serde_json::from_slice(&source).ok()?;
    let (feature, message, supported_engine) = if uses_execution_graph(&module) {
        ("execution_graph", "型付き実行グラフを実行できません", "mir")
    } else if matches!(engine, "orc" | "lli" | "wasi" | "wasm")
        && module["c_structs"]
            .as_array()
            .is_some_and(|declarations| !declarations.is_empty())
    {
        ("c_struct", "C 構造体を実行できません", "aot")
    } else if matches!(engine, "orc" | "lli" | "wasi" | "wasm")
        && uses_standard_operation(&module, is_pointer_intrinsic)
    {
        (
            "c_pointer",
            "C オブジェクトポインタ操作を実行できません",
            "aot",
        )
    } else if matches!(engine, "wasi" | "wasm")
        && uses_standard_namespace(&module, "base.intrinsics.atomic.")
    {
        ("shared_atomic", "アトミック操作を実行できません", "aot")
    } else {
        return None;
    };
    Some(ExecutionDiagnostic {
        code: "execution.engine.unsupported".into(),
        message: format!("{engine} では{message}"),
        stage: Some("feature_preflight".into()),
        details: BTreeMap::from([
            ("engine".into(), engine.into()),
            ("feature".into(), feature.into()),
            ("supported_engine".into(), supported_engine.into()),
        ]),
    })
}

fn uses_execution_graph(module: &Value) -> bool {
    module
        .get("execution_graphs")
        .and_then(Value::as_array)
        .is_some_and(|graphs| !graphs.is_empty())
        || uses_standard_namespace(module, "std.concurrency.plan.")
}

fn uses_standard_namespace(module: &Value, prefix: &str) -> bool {
    uses_standard_operation(module, |path| path.starts_with(prefix))
}

fn uses_standard_operation(module: &Value, matches: impl Fn(&str) -> bool) -> bool {
    module
        .get("functions")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|function| function.get("exprs").and_then(Value::as_array))
        .flatten()
        .filter_map(|expr| expr.get("std_api_id").and_then(Value::as_u64))
        .any(|id| canonical_value_path(StdApiId(id)).is_some_and(|path| matches(&path)))
}

#[cfg(test)]
#[test]
fn c_structs_are_rejected_before_jit_and_wasm_codegen() {
    let mir = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(mir.path(), r#"{"c_structs":[{"name":"Reading"}]}"#).unwrap();

    for engine in ["orc", "lli", "wasi", "wasm"] {
        let diagnostic = unsupported_mir_engine_diagnostic(mir.path(), engine).unwrap();
        assert_eq!(diagnostic.code, "execution.engine.unsupported");
        assert_eq!(diagnostic.stage.as_deref(), Some("feature_preflight"));
        assert_eq!(diagnostic.details["feature"], "c_struct");
    }
    assert!(unsupported_mir_engine_diagnostic(mir.path(), "mir").is_none());
}

#[cfg(test)]
#[test]
fn graph_feature_is_detected_from_artifacts_and_canonical_operations() {
    let artifact = serde_json::json!({"execution_graphs": [{}]});
    assert!(uses_execution_graph(&artifact));

    let operation = serde_json::json!({"functions": [{"exprs": [{
        "std_api_id": StdApiId::from_canonical_path("std.concurrency.plan.run")
    }]}]});
    assert!(uses_execution_graph(&operation));

    let name_only = serde_json::json!({"functions": [{"exprs": [{
        "kind":{"kind":"identifier","ident":{"name":"std.concurrency.plan.run"}}
    }]}]});
    assert!(!uses_execution_graph(&name_only));
}

#[cfg(test)]
#[test]
fn shared_atomics_are_rejected_before_wasm_codegen() {
    let mir = tempfile::NamedTempFile::new().unwrap();
    let operation = serde_json::json!({"functions": [{"exprs": [{
        "std_api_id": StdApiId::from_canonical_path("base.intrinsics.atomic.load")
    }]}]});
    std::fs::write(mir.path(), operation.to_string()).unwrap();

    for engine in ["wasi", "wasm"] {
        let diagnostic = unsupported_mir_engine_diagnostic(mir.path(), engine).unwrap();
        assert_eq!(diagnostic.details["feature"], "shared_atomic");
        assert_eq!(diagnostic.details["supported_engine"], "aot");
    }
    assert!(unsupported_mir_engine_diagnostic(mir.path(), "mir").is_none());
}
