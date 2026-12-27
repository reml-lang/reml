//! Compares compiler-generated names and capture sets independently of source positions.

use serde_json::Value;
use std::collections::HashMap;

/// Prefixes of generated names that embed source offsets, with the separator between offsets.
///
/// Names without a separator embed a single offset.
const POSITIONAL_PREFIXES: &[(&str, Option<u8>)] = &[
    ("$binding$", None),
    ("__reml_assert_aggregate$", None),
    ("__reml_assert_arg$", None),
    ("__reml_assert_value$", None),
    ("__reml_eq_actual$", None),
    ("__reml_eq_expected$", None),
    ("__reml_complex_left$", Some(b'$')),
    ("__reml_complex_right$", Some(b'$')),
    ("#builder:", Some(b'-')),
    ("#plan:", Some(b'-')),
];

/// Removes source positions from the generated names in typed results and MIR.
///
/// Offsets become numbers in order of first appearance. Different offsets keep different
/// numbers, so a change in which value or graph node a name refers to remains visible.
/// Text written by the user is compared exactly in the AST.
pub(crate) fn canonicalize(value: &mut Value) {
    canonicalize_value(value, &mut HashMap::new());
}

type Ordinals = HashMap<&'static str, HashMap<String, usize>>;

fn canonicalize_value(value: &mut Value, ordinals: &mut Ordinals) {
    match value {
        Value::Object(object) => {
            // The type checker collects captures in a hash map, so their order is arbitrary.
            if let Some(Value::Array(captures)) = object.get_mut("captures") {
                captures.sort_by_cached_key(Value::to_string);
            }
            for value in object.values_mut() {
                canonicalize_value(value, ordinals);
            }
        }
        Value::Array(values) => {
            for value in values {
                canonicalize_value(value, ordinals);
            }
        }
        Value::String(text) => {
            for &(prefix, separator) in POSITIONAL_PREFIXES {
                if text.contains(prefix) {
                    let ordinals = ordinals.entry(prefix).or_default();
                    *text = canonicalize_text(text, prefix, separator, ordinals);
                }
            }
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn canonicalize_text(
    text: &str,
    prefix: &str,
    separator: Option<u8>,
    ordinals: &mut HashMap<String, usize>,
) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(index) = rest.find(prefix) {
        let (before, after) = rest.split_at(index + prefix.len());
        output.push_str(before);
        let length = offsets_len(after.as_bytes(), separator);
        if length > 0 {
            let next = ordinals.len();
            let ordinal = *ordinals.entry(after[..length].to_string()).or_insert(next);
            output.push_str(&ordinal.to_string());
        }
        rest = &after[length..];
    }
    output.push_str(rest);
    output
}

/// Returns the length of the leading offsets, or zero if they are incomplete.
fn offsets_len(text: &[u8], separator: Option<u8>) -> usize {
    let digits = |text: &[u8]| text.iter().take_while(|byte| byte.is_ascii_digit()).count();
    let first = digits(text);
    let Some(separator) = separator else {
        return first;
    };
    if first == 0 || text.get(first) != Some(&separator) {
        return 0;
    }
    match digits(&text[first + 1..]) {
        0 => 0,
        second => first + 1 + second,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{format_document, semantic_equivalent, typed_mir_fingerprint};
    use serde_json::json;

    fn canonical(mut value: Value) -> Value {
        canonicalize(&mut value);
        value
    }

    const COMPLEX: &str = "use std.math.complex.{Complex}
fn f(a: Complex, b: float) -> Complex = a * b + b
";
    const BINDINGS: &str = "module M
let (a, b) = (1, 2)
let (c, d) = (3, 4)
fn f(x: int) -> int = x + a + d
";
    const ASSERTIONS: &str = "use std.testing as Testing
fn pick() -> fn(int, int) -> Result<Unit, Testing.TestFailure> = Testing.assert_equal
fn make() -> (fn(int, int) -> Result<Unit, Testing.TestFailure>, int) = {
  let p = (Testing.assert_equal, 1)
  p
}
";
    const CAPTURES: &str = "fn apply(g: fn(int) -> int) -> int = g(1)
fn f(a: int, b: int, c: int, d: int, e: int) -> int = apply(x => x + a + b + c + d + e)
";
    const GRAPH: &str =
        include_str!("../../../tests/examples/runtime_smoke/typed-execution-graph.reml");
    const ARGUMENT_PRINCIPLE: &str =
        include_str!("../../../docs/examples/numerics/argument_principle/main.reml");

    #[test]
    fn moved_sources_have_the_same_typed_results() {
        for source in [
            COMPLEX,
            BINDINGS,
            ASSERTIONS,
            CAPTURES,
            GRAPH,
            ARGUMENT_PRINCIPLE,
        ] {
            let original = crate::analysis::analyze_source(source);
            assert!(typed_mir_fingerprint(&original).is_some(), "{source}");
            // Shifts that change the number of digits also cover ordering by name.
            for offset in [0, 1, 10, 100, 1000] {
                let moved = format!("{}{source}", "\n".repeat(offset));
                let moved = crate::analysis::analyze_source(&moved);
                assert!(semantic_equivalent(&original, &moved), "{offset}: {source}");
            }
        }
    }

    #[test]
    fn generated_names_do_not_block_formatting() {
        for source in [
            COMPLEX,
            BINDINGS,
            ASSERTIONS,
            CAPTURES,
            GRAPH,
            ARGUMENT_PRINCIPLE,
        ] {
            let function = source.find("\nfn ").map_or(0, |index| index + 1);
            let (before, after) = source.split_at(function);
            let outcome = format_document(&format!("{before}fn zz(a:int)->int=a\n{after}"));
            assert!(outcome.semantic_preserved, "{source}");
            assert!(
                outcome.formatted.contains("fn zz(a: int) -> int = a\n"),
                "{source}"
            );
        }
    }

    #[test]
    fn capture_order_does_not_affect_the_comparison() {
        let original = crate::analysis::analyze_source(CAPTURES);
        for _ in 0..16 {
            let repeated = crate::analysis::analyze_source(CAPTURES);
            assert!(semantic_equivalent(&original, &repeated));
        }
    }

    #[test]
    fn changed_references_remain_visible() {
        let names = |names: &[&str]| canonical(json!(names));
        let original = names(&[
            "__reml_complex_left$10$20",
            "__reml_complex_left$10$15",
            "__reml_complex_left$10$20",
        ]);
        assert_eq!(
            original,
            names(&[
                "__reml_complex_left$90$101",
                "__reml_complex_left$90$95",
                "__reml_complex_left$90$101",
            ])
        );
        for changed in [
            // A reference to the other binding.
            [
                "__reml_complex_left$10$20",
                "__reml_complex_left$10$15",
                "__reml_complex_left$10$15",
            ],
            // A reference to the other operand.
            [
                "__reml_complex_left$10$20",
                "__reml_complex_left$10$15",
                "__reml_complex_right$10$20",
            ],
            // Two bindings merged into one.
            [
                "__reml_complex_left$10$20",
                "__reml_complex_left$10$20",
                "__reml_complex_left$10$20",
            ],
        ] {
            assert_ne!(original, names(&changed), "{changed:?}");
        }
    }

    #[test]
    fn changed_graphs_and_captures_remain_visible() {
        let graph = |source: &str, target: &str| {
            canonical(json!({
                "graph_id": "M::f#plan:10-90",
                "edges": [{ "source": source, "target": target }],
            }))
        };
        let original = graph("M::f#plan:10-90:node:0:out", "M::f#plan:10-90:node:1:in");
        for (source, target) in [
            ("M::f#plan:10-90:node:0:out", "M::f#plan:10-90:node:2:in"),
            ("M::f#plan:10-91:node:0:out", "M::f#plan:10-90:node:1:in"),
            ("M::g#plan:10-90:node:0:out", "M::f#plan:10-90:node:1:in"),
            ("M::f#builder:10-90:node:0:out", "M::f#plan:10-90:node:1:in"),
        ] {
            assert_ne!(original, graph(source, target), "{source} -> {target}");
        }

        let captures = |captures: Value| canonical(json!({ "captures": captures }));
        let a = json!({ "name": "a", "ty": "int" });
        let b = json!({ "name": "b", "ty": "string" });
        let original = captures(json!([a, b]));
        assert_eq!(original, captures(json!([b, a])));
        assert_ne!(original, captures(json!([a])));
        assert_ne!(original, captures(json!([a, { "name": "b", "ty": "int" }])));
        assert_ne!(
            original,
            captures(json!([a, { "name": "c", "ty": "string" }]))
        );
    }

    #[test]
    fn unrelated_names_are_kept() {
        for name in [
            "f",
            "$binding$",
            "$binding$x",
            "M::f#plan:",
            "M::f#plan:10",
            "M::f#plan:10-",
            "__reml_complex_left$10",
            "__reml_with$3",
        ] {
            assert_eq!(canonical(json!(name)), json!(name));
        }
    }
}
