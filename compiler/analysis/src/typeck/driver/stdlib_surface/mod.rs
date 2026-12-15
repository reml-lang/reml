//! Registers frontend standard library surfaces for the type inference driver.

pub(super) mod generated;
pub(super) mod types;
pub(super) mod values;

pub(super) const TEST_FAILURE_TYPE: &str = "std.testing.TestFailure";

/// Resolves a contract's short name to the type identity of its standard declaration.
fn contract_type_name(path: &str) -> &str {
    match path {
        "AuditEnvelope" => reml_contracts::stdlib::v3::AUDIT_ENVELOPE_TYPE,
        "TestFailure" => TEST_FAILURE_TYPE,
        "Text" => "Str",
        _ => path,
    }
}
