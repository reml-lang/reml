//! Test execution operations. The shared entry point handles events and capability checks.
use super::super::*;
use reml_contracts::testing::assertion::{
    equality_failure, AssertionDisplay, ASSERTION_FAILURE_CODE,
};

impl Machine<'_> {
    pub(in crate::eval) fn call_test_execution_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            ASSERTION_MISMATCH_KEY
            | "std.testing.assert"
            | "std.testing.assert_equal"
            | "std.testing.assert_error" => {
                let result = typed_assertion(name, args).ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} argument mismatch"),
                    )
                })?;
                self.allocate(result)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }
}

fn typed_assertion(operation: &str, mut args: Vec<MirValue>) -> Option<MirValue> {
    let result = match (operation, args.as_mut_slice()) {
        ("std.testing.assert", [MirValue::Bool(condition), message]) => {
            let message = message.as_str()?;
            if *condition {
                Ok(MirValue::Unit)
            } else {
                let message = if message.is_empty() {
                    "assertion failed"
                } else {
                    message
                };
                Err(typed_assertion_failure(message.into(), None))
            }
        }
        ("std.testing.assert_equal", [actual, expected]) => {
            if mir_values_equal(actual, expected, false) {
                Ok(MirValue::Unit)
            } else {
                Err(assertion_mismatch(
                    assertion_display(actual),
                    assertion_display(expected),
                ))
            }
        }
        (ASSERTION_MISMATCH_KEY, [actual, expected]) => Err(assertion_mismatch(
            Some(AssertionDisplay::new(actual.as_str()?)),
            Some(AssertionDisplay::new(expected.as_str()?)),
        )),
        ("std.testing.assert_error", [MirValue::Constructor { name, args }]) if args.len() == 1 => {
            match constructor_leaf(name) {
                "Err" => Ok(args.pop()?),
                "Ok" => Err(typed_assertion_failure(
                    "expected Err, received Ok".into(),
                    None,
                )),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(match result {
        Ok(value) => adt("Ok", vec![value]),
        Err(failure) => adt("Err", vec![failure]),
    })
}

fn assertion_mismatch(
    actual: Option<AssertionDisplay>,
    expected: Option<AssertionDisplay>,
) -> MirValue {
    let (message, details) = equality_failure(actual, expected);
    let diagnostic = testing_diagnostic(ASSERTION_FAILURE_CODE, message.clone(), details);
    typed_assertion_failure(message, Some(diagnostic))
}

pub(super) fn testing_diagnostic(
    code: &str,
    message: String,
    details: serde_json::Map<String, serde_json::Value>,
) -> MirValue {
    let MirValue::Record(mut diagnostic) = mir_diagnostic_from_string(message) else {
        unreachable!("Diagnostic は公開レコード")
    };
    let code = MirValue::String(code.into());
    diagnostic.insert("code".into(), mir_some(code.clone()));
    diagnostic.insert("codes".into(), MirValue::Array(vec![code]));
    diagnostic.insert(
        "domain".into(),
        mir_some(adt("DiagnosticDomain::Runtime", vec![])),
    );
    diagnostic.insert(
        "extensions".into(),
        MirValue::Map(
            details
                .into_iter()
                .map(|(key, value)| (MirValue::String(key), mir_json_from_serde(value)))
                .collect(),
        ),
    );
    MirValue::Record(diagnostic)
}

fn typed_assertion_failure(message: String, diagnostic: Option<MirValue>) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (
            "code".into(),
            MirValue::String(ASSERTION_FAILURE_CODE.into()),
        ),
        ("message".into(), MirValue::String(message)),
        (
            "diagnostic".into(),
            diagnostic.map_or_else(mir_none, mir_some),
        ),
    ]))
}

fn assertion_display(value: &MirValue) -> Option<AssertionDisplay> {
    if let Some(text) = value.as_str() {
        return Some(AssertionDisplay::new(text));
    }
    let text = match value {
        MirValue::Unit => return Some(AssertionDisplay::new("()")),
        MirValue::Bool(value) => value.to_string(),
        MirValue::Char(value) => format!("{value:?}"),
        MirValue::Int(value) => value.to_string(),
        MirValue::UInt(value) => value.to_string(),
        MirValue::Float(value) => format!("{value:?}"),
        _ => return None,
    };
    Some(AssertionDisplay::new(&text))
}
