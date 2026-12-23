//! Regression tests for propagation.
use super::*;

#[test]
fn propagate_rejects_non_option_result_operand_and_blocks_mir_publication() {
    let report = typecheck_source("fn main() -> int { try 42 }");
    assert_eq!(
        violation_codes(&report),
        BTreeSet::from(["type.propagate.operand_invalid"]),
        "violations={:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());
    assert_eq!(
        diagnostic_extension(&report, "type.propagate.operand_invalid", "type.propagate")
            ["operand"],
        "Int"
    );
}

#[test]
fn propagate_rejects_outer_container_mismatch() {
    let report = typecheck_source(
        "fn source() -> Option<int> { Some(1) }\n\
         fn main() -> Result<int, string> {\n\
           let value = try source()\n\
           Ok(value)\n\
         }",
    );
    assert!(
        violation_codes(&report).contains("type.propagate.return_container_incompatible"),
        "violations={:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());
    let extension = diagnostic_extension(
        &report,
        "type.propagate.return_container_incompatible",
        "type.propagate",
    );
    assert_eq!(extension["required_container"], "Option");
    assert_eq!(extension["actual_return"], "Result<Int, Str>");
}

#[test]
fn propagate_rejects_result_error_type_mismatch() {
    let report = typecheck_source(
        "fn source() -> Result<int, int> { Err(1) }\n\
         fn main() -> Result<int, string> {\n\
           let value = try source()\n\
           Ok(value)\n\
         }",
    );
    assert!(
        violation_codes(&report).contains("type.propagate.error_type_incompatible"),
        "violations={:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());
    let extension = diagnostic_extension(
        &report,
        "type.propagate.error_type_incompatible",
        "type.propagate",
    );
    assert_eq!(extension["required_error"], "Int");
    assert_eq!(extension["actual_error"], "Str");
}

#[test]
fn propagate_accepts_equivalent_record_error_aliases() {
    let report = typecheck_source(
        "type ErrorShape = { message: string }\n\
         fn source() -> Result<int, ErrorShape> { Err(ErrorShape { message: \"bad\" }) }\n\
         fn main() -> Result<int, ErrorShape> {\n\
           let value = try source()\n\
           Ok(value)\n\
         }",
    );
    assert!(
        violation_codes(&report)
            .iter()
            .all(|code| !code.starts_with("type.propagate.")),
        "violations={:?}",
        report.violations
    );
}

#[test]
fn propagate_allows_unannotated_result_return_inference() {
    let report = typecheck_source(
        "fn source() -> Result<int, string> { Ok(1) }\n\
         fn inferred() {\n\
           let value = try source()\n\
           Ok(value)\n\
         }",
    );
    assert!(
        violation_codes(&report)
            .iter()
            .all(|code| !code.starts_with("type.propagate.")),
        "violations={:?}",
        report.violations
    );
}

#[test]
fn propagate_uses_lambda_boundary_instead_of_outer_function() {
    let report = typecheck_source(
        "fn source() -> Result<int, string> { Ok(1) }\n\
         fn main() -> int {\n\
           let parse = fn() -> Result<int, string> {\n\
             let value = try source()\n\
             Ok(value)\n\
           }\n\
           0\n\
         }",
    );
    assert!(
        violation_codes(&report)
            .iter()
            .all(|code| !code.starts_with("type.propagate.")),
        "violations={:?}",
        report.violations
    );
}

#[test]
fn propagate_preserves_generic_result_error_type() {
    let report = typecheck_source(
        "fn unwrap_once<T, E>(input: Result<T, E>) -> Result<T, E> {\n\
           let value = try input\n\
           Ok(value)\n\
         }",
    );
    assert!(
        violation_codes(&report)
            .iter()
            .all(|code| !code.starts_with("type.propagate.")),
        "violations={:?}",
        report.violations
    );
}

#[test]
fn propagate_rejects_default_argument_without_propagation_boundary() {
    let report = typecheck_source(
        "fn source() -> Option<int> { Some(1) }\n\
         fn main(value: int = try source()) -> int { value }",
    );
    assert!(
        violation_codes(&report).contains("type.propagate.outside_boundary"),
        "violations={:?}",
        report.violations
    );
    assert!(!report.can_publish_mir());
}
