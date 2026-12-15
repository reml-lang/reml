use super::*;
use serde_json::json;

fn function(name: &str, target: Option<&str>) -> Value {
    let mut exprs = json!([
        {"id":0,"ty":"f64","kind":{"kind":"identifier","ident":{"name":"a"}}},
        {"id":1,"ty":"f64","kind":{"kind":"identifier","ident":{"name":"b"}}}
    ]);
    if let Some(target) = target {
        exprs.as_array_mut().unwrap().extend([
            json!({"id":2,"ty":"(f64, f64) -> f64","kind":{"kind":"identifier","ident":{"name":target}}}),
            json!({"id":3,"ty":"f64","kind":{"kind":"call","callee":2,"args":[0,1]}})
        ]);
    } else {
        exprs.as_array_mut().unwrap().push(
            json!({"id":2,"ty":"f64","kind":{"kind":"binary","operator":"*","left":0,"right":1}}),
        );
    }
    json!({"name":name,"params":[{"name":"a","ty":"f64"},{"name":"b","ty":"f64"}],
        "body":exprs.as_array().unwrap().len()-1,"return_type":"f64","exprs":exprs,"attributes":["no_alloc"],
        "allocation_summary_schema":"reml.allocation-summary/1","allocation_summary":"no_alloc",
        "call_effects":{"complete":true,"effects":[]}})
}

fn module(mut functions: Vec<Value>) -> Value {
    for f in &mut functions {
        f["allocation_body_sha256"] = json!(mir_function_allocation_body_sha256(f).unwrap());
    }
    json!({"functions":functions})
}

#[test]
fn trace_transitive_calls_and_reject_unknowns() {
    let entry = function("render", Some("scale"));
    let scale = function("scale", None);
    let verified = module(vec![entry.clone(), scale.clone()]);
    assert_eq!(inspect(&verified, "render"), Ok(9));
    for op in [
        "await", "loop", "defer", "list", "lambda", "unsafe", "spawn", "while", "join", "unknown",
    ] {
        let mut bad = scale.clone();
        bad["exprs"][2]["kind"]["kind"] = json!(op);
        let direct = module(vec![bad.clone()]);
        assert!(inspect(&direct, "scale").is_err());
        let err = inspect(&module(vec![entry.clone(), bad]), "render").unwrap_err();
        assert_eq!(err.path, ["render", "scale"]);
        assert!(err.to_string().contains("render → scale"));
    }
    for name in ["std.io.read", "ffi.read", "sleep", "render"] {
        let err = inspect(
            &module(vec![entry.clone(), function("scale", Some(name))]),
            "render",
        )
        .unwrap_err();
        assert_eq!(err.path, ["render", "scale", name]);
    }
    let mut stale = verified;
    stale["functions"][1]["exprs"][2]["kind"]["operator"] = json!("+");
    assert!(inspect(&stale, "render")
        .unwrap_err()
        .reason
        .contains("不一致"));
    for (key, value) in [
        ("allocation_summary", json!("unknown")),
        ("is_async", json!(true)),
        ("effects", json!(["io"])),
        ("call_effects", json!({"complete":false})),
    ] {
        let mut bad = scale.clone();
        bad[key] = value;
        assert!(inspect(&module(vec![entry.clone(), bad]), "render").is_err());
    }
}

#[test]
fn reject_unbounded_work_and_implicit_cleanup() {
    let mut bad = function("scale", None);
    bad["params"][0]["ty"] = json!("AudioSession");
    assert!(inspect(&module(vec![bad]), "scale")
        .unwrap_err()
        .reason
        .contains("破棄"));
    let chain = (0..18)
        .map(|n| function(&format!("f{n}"), Some(&format!("f{}", n + 1))))
        .collect();
    assert!(inspect(&module(chain), "f0")
        .unwrap_err()
        .reason
        .contains("段数"));
    let mut bad = function("scale", None);
    bad["exprs"] = json!(vec![Value::Null; 257]);
    assert!(inspect(&module(vec![bad]), "scale")
        .unwrap_err()
        .reason
        .contains("操作上限"));
}
