//! Type variable recovery from the type tokens that reach the backend.
use crate::codegen::infer_type_variable_binding;

#[test]
fn record_fields_bind_type_variables_at_any_depth() {
    for (template, actual) in [
        ("{v: 't1}", "{v: 't2}"),
        ("List<{value: 't1}>", "List<{value: 't2}>"),
        ("{v: List<{value: 't1}>}", "{v: List<{value: 't2}>}"),
        ("{n: i64, v: 't1}", "{n: i64, v: 't2}"),
        ("{f: (i64) -> 't1, v: 't1}", "{f: (i64) -> 't2, v: 't2}"),
    ] {
        assert_eq!(
            infer_type_variable_binding(template, actual, "'t1").as_deref(),
            Some("'t2"),
            "{template} / {actual}"
        );
    }
}

#[test]
fn records_with_different_labels_do_not_bind() {
    assert_eq!(
        infer_type_variable_binding("{v: 't1}", "{w: i64}", "'t1"),
        None
    );
}
