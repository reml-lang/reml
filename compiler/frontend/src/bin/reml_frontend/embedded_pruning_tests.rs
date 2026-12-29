use super::remove_unused_functions;
use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};
use serde_json::{json, Value};

fn function(name: &str, calls: &[&str]) -> Value {
    let expressions = calls
        .iter()
        .enumerate()
        .map(|(id, callee)| {
            json!({"id": id, "dict_ref_ids": [], "kind": {
                "kind": "identifier", "ident": {"name": callee},
            }})
        })
        .collect::<Vec<_>>();
    json!({"name": name, "exprs": expressions, "dict_ref_ids": []})
}

fn names(root: &Value, field: &str) -> Vec<String> {
    root[field]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn keeps_only_the_embedded_functions_that_the_program_reaches() {
    let mut root = json!({
        "functions": [
            function("main", &["root.std.math.linear.first"]),
            function("root.app.unused", &["root.std.math.linear.from_unused"]),
            function("dependency.std.math.linear.kept", &[]),
            function("root.std.math.linear.first", &["root.std.math.linear.second"]),
            function("root.std.math.linear.second", &["root.std.math.linear.first"]),
            function("root.std.math.linear.from_unused", &[]),
            // Two unused functions that call each other, and a name that only starts alike.
            function("root.std.math.linear.lonely", &["root.std.math.linear.pair"]),
            function("root.std.math.linear.pair", &["root.std.math.linear.lonely"]),
            function("root.std.math.linear_extra.own", &[]),
        ],
        "impls": {},
        "dict_refs": [],
        "qualified_calls": {
            "main#0": {}, "root.std.math.linear.second#0": {}, "root.std.math.linear.lonely#0": {},
        },
        "debug": {
            "functions": [{"name": "main"}, {"name": "root.std.math.linear.pair"}],
            "locations": [
                {"scope": {"function": "root.std.math.linear.pair"}},
                {"scope": {"function": "root.std.math.linear.first"}},
            ],
        },
    });
    remove_unused_functions(&mut root).unwrap();
    assert_eq!(
        names(&root, "functions"),
        [
            "main",
            "root.app.unused",
            "dependency.std.math.linear.kept",
            "root.std.math.linear.first",
            "root.std.math.linear.second",
            "root.std.math.linear.from_unused",
            "root.std.math.linear_extra.own",
        ]
    );
    let calls = root["qualified_calls"].as_object().unwrap();
    assert_eq!(calls.keys().collect::<Vec<_>>(), ["main#0", "root.std.math.linear.second#0"]);
    assert_eq!(names(&root["debug"], "functions"), ["main"]);
    assert_eq!(root["debug"]["locations"].as_array().unwrap().len(), 1);
}

#[test]
fn follows_module_bindings_dictionaries_and_other_parts_of_the_module() {
    let binding = |name: &str| {
        json!({
            "name": name, "function": format!("__binding__{name}"),
            "span": {"start": 0, "end": 0}, "ty": "i64",
        })
    };
    let mut caller = function("main", &["root.std.encode.toml.LIMIT"]);
    caller["exprs"][0]["dict_ref_ids"] = json!([1]);
    let mut root = json!({
        "functions": [
            caller,
            function("__binding__root.std.encode.toml.LIMIT", &["root.std.encode.toml.limit"]),
            function("__binding__root.std.encode.toml.UNUSED", &[]),
            function("root.std.encode.toml.limit", &[]),
            function("root.std.encode.data.impl__Encode____Int__encode", &[]),
            function("root.std.encode.data.impl__Encode____Bool__encode", &[]),
            function("root.std.encode.data.active", &[]),
            function("__reml_module_init", &[
                "__binding__root.std.encode.toml.LIMIT", "__binding__root.std.encode.toml.UNUSED",
            ]),
        ],
        "module_bindings": [
            binding("root.std.encode.toml.UNUSED"), binding("root.std.encode.toml.LIMIT"),
        ],
        "debug": {
            "functions": [{"name": "__reml_module_init"}],
            "locations": (0..6)
                .map(|id| json!({"id": id, "mirId": id, "scope": {"function": "__reml_module_init"}}))
                .collect::<Vec<_>>(),
        },
        "active_patterns": [function("Shown", &["root.std.encode.data.active"])],
        "impls": {
            "root.std.encode.data::Encode<>::Int": {"trait": "Encode"},
            "root.std.encode.data::Encode<>::Bool": {"trait": "Encode"},
        },
        "dict_refs": [
            {"id": 0, "witness": {"implementation": "root.std.encode.data.impl__Encode____Bool__encode"}},
            {"id": 1, "witness": {"implementation": "root.std.encode.data.impl__Encode____Int__encode"}},
        ],
        "qualified_calls": {},
    });
    // Only the modules that a program imports are searched for trait declarations.
    let importing = ParserDriver::parse("use std.encode.data\n").value.unwrap();
    TypecheckDriver::infer_module(Some(&importing), &TypecheckConfig::default());
    remove_unused_functions(&mut root).unwrap();
    assert_eq!(
        names(&root, "functions"),
        [
            "main",
            "__binding__root.std.encode.toml.LIMIT",
            "root.std.encode.toml.limit",
            "root.std.encode.data.impl__Encode____Int__encode",
            "root.std.encode.data.active",
            "__reml_module_init",
        ]
    );
    let initializer = root["functions"].as_array().unwrap().last().unwrap().to_string();
    assert!(initializer.contains("toml.LIMIT") && !initializer.contains("toml.UNUSED"));
    assert_eq!(names(&root, "module_bindings"), ["root.std.encode.toml.LIMIT"]);
    let locations = root["debug"]["locations"].as_array().unwrap();
    let numbers = locations.iter().map(|location| {
        (location["id"].as_u64().unwrap(), location["mirId"].as_u64().unwrap())
    });
    assert_eq!(numbers.collect::<Vec<_>>(), [(2, 0), (3, 1), (4, 2), (5, 3)]);
}

#[test]
fn keeps_methods_that_generated_code_can_call_without_naming_them() {
    let methods = [
        "root.std.math.linear.impl__Add__Vec2__Vec2__add",
        "root.std.math.linear.impl__Display__Vec2__fmt",
    ];
    let mut root = json!({
        "functions": [function("main", &[]), function(methods[0], &[]), function(methods[1], &[])],
        "impls": {
            "root.std.math.linear::Add::Vec2": {"trait": "Add"},
            "root.std.math.linear::Display::Vec2": {"trait": "Display"},
        },
        "dict_refs": [],
        "qualified_calls": {},
    });
    remove_unused_functions(&mut root).unwrap();
    assert_eq!(names(&root, "functions"), ["main", methods[1]]);
}
