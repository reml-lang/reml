//! Test execution operations. The shared entry point handles events and capability checks.
use super::super::*;
use reml_contracts::testing::assertion::{
    equality_failure, AssertionDisplay, ASSERTION_FAILURE_CODE,
};
use reml_contracts::testing::{GeneratedCaseKind, TestStatus};
use reml_runtime_core::golden_reference::{self, Root, ROOT_ENV};
use std::path::Path;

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
            "std.tools.test.check" => match args.as_slice() {
                [MirValue::Bool(condition), MirValue::String(case)] => {
                    self.record_test_event(
                        case,
                        *condition,
                        Some(condition.to_string()),
                        Some("true".into()),
                    );
                    if !condition {
                        self.stdout.extend_from_slice(case.as_bytes());
                        self.stdout.push(b'\n');
                    }
                    self.allocate(MirValue::Bool(*condition))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.check argument mismatch",
                )),
            },
            "std.tools.test.fail" => match args.as_slice() {
                [MirValue::String(case)] => {
                    self.record_test_event(case, false, None, None);
                    self.stdout.extend_from_slice(case.as_bytes());
                    self.stdout.push(b'\n');
                    self.allocate(MirValue::Int(1))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.fail argument mismatch",
                )),
            },
            "std.tools.test.assert_eq" => match args.as_slice() {
                [actual, expected] => self.allocate(mir_assert_eq_result(actual, expected)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.assert_eq argument mismatch",
                )),
            },
            "std.tools.test.assert_eq_case" => match args.as_slice() {
                [MirValue::String(case), actual, expected] => {
                    let passed = actual == expected;
                    let actual = actual.display();
                    let expected = expected.display();
                    self.record_test_event(
                        case,
                        passed,
                        Some(actual.clone()),
                        Some(expected.clone()),
                    );
                    self.allocate(if passed {
                        MirValue::Constructor {
                            name: "Ok".into(),
                            args: vec![MirValue::Unit],
                        }
                    } else {
                        mir_equality_test_failure(actual, expected)
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.assert_eq_case argument mismatch",
                )),
            },
            "std.tools.test.assert_round_trip_case" => match args.as_slice() {
                [MirValue::String(case), original, reparsed] => {
                    let passed = original == reparsed;
                    self.record_test_event(
                        case,
                        passed,
                        Some(original.display()),
                        Some(reparsed.display()),
                    );
                    self.allocate(if passed {
                        MirValue::Constructor {
                            name: "Ok".into(),
                            args: vec![MirValue::Unit],
                        }
                    } else {
                        mir_test_failure(format!(
                            "round trip failed: original={} reparsed={}",
                            original.display(),
                            reparsed.display()
                        ))
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.assert_round_trip_case argument mismatch",
                )),
            },
            "std.tools.test.assert_snapshot" => match args.as_slice() {
                [MirValue::String(name), MirValue::String(actual)] => {
                    let environment = match &self.options.host {
                        HostMode::Normal { environment }
                        | HostMode::Deterministic { environment, .. } => Some(environment),
                        HostMode::Deny => None,
                    };
                    let result = mir_assert_snapshot(name, actual, environment);
                    let (passed, expected, details, error) = match result {
                        Ok(snapshot) => (true, Some(actual.clone()), snapshot, None),
                        Err((message, expected, details)) => {
                            (false, expected, details, Some(message))
                        }
                    };
                    self.record_test_event_with_details(
                        name,
                        passed,
                        Some(actual.clone()),
                        expected,
                        details,
                    );
                    self.allocate(if let Some(message) = error {
                        mir_test_failure(match message.as_str() {
                            "snapshot.missing" => "snapshot missing",
                            "snapshot.mismatch" => "snapshot mismatch",
                            _ => &message,
                        })
                    } else {
                        MirValue::Constructor {
                            name: "Ok".into(),
                            args: vec![MirValue::Unit],
                        }
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.assert_snapshot argument mismatch",
                )),
            },
            "std.tools.test.table_test" => match args.as_slice() {
                [MirValue::Array(cases), renderer] => {
                    const OPERATION: &str = "std.tools.test.table_test";
                    let mut failure = None;
                    let group = self.next_generated_test_group(GeneratedCaseKind::Table);
                    for (index, case) in cases.iter().enumerate() {
                        let row_id = GeneratedCaseKind::Table.case_id(group, index);
                        if !self.admit_generated_test_case(&row_id, OPERATION, failure.is_some()) {
                            continue;
                        }
                        let fields = match case {
                            MirValue::Record(fields) => {
                                fields.get("input").zip(fields.get("expected"))
                            }
                            _ => None,
                        };
                        let Some((input, expected)) = fields else {
                            self.record_generated_test_case(
                                &row_id,
                                TestStatus::Failed,
                                OPERATION,
                                None,
                                Some("table.case.invalid"),
                            );
                            failure =
                                Some("table case must have input and expected fields".to_string());
                            if !self.report_child_cases {
                                break;
                            }
                            continue;
                        };
                        let actual = match self.invoke_callable(
                            function,
                            expr,
                            renderer.clone(),
                            vec![input.clone()],
                        ) {
                            Ok(actual) => actual,
                            Err(error) => {
                                self.interrupt_generated_test_case(
                                    GeneratedCaseKind::Table,
                                    group,
                                    index,
                                    cases.len(),
                                    OPERATION,
                                    &error,
                                );
                                return Err(error);
                            }
                        };
                        let passed = actual == *expected;
                        self.record_test_event_with_details(
                            &row_id,
                            passed,
                            Some(actual.display()),
                            Some(expected.display()),
                            serde_json::json!({
                                "operation": OPERATION,
                                "row_id": row_id,
                                "row_index": index,
                                "input": input.display()
                            }),
                        );
                        self.mark_generated_test_case((!passed).then_some(ASSERTION_FAILURE_CODE));
                        if !passed {
                            failure = Some(format!(
                                "table_test mismatch: row={row_id} actual={} expected={}",
                                actual.display(),
                                expected.display()
                            ));
                            if !self.report_child_cases {
                                break;
                            }
                        }
                    }
                    self.allocate(if let Some(message) = failure {
                        mir_test_failure(message)
                    } else {
                        MirValue::Constructor {
                            name: "Ok".into(),
                            args: vec![MirValue::Unit],
                        }
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.table_test argument mismatch",
                )),
            },
            "std.tools.test.fuzz_bytes" => match args.as_slice() {
                [MirValue::Record(config), MirValue::Closure(callback)] => {
                    let seed = config
                        .get("seed")
                        .and_then(|seed| mir_bytes_input(seed).ok());
                    let max_cases = mir_usize_field(config.get("max_cases"));
                    let max_bytes = mir_usize_field(config.get("max_bytes"));
                    let config_summary = format!(
                        "seed={} max_cases={max_cases:?} max_bytes={max_bytes:?}",
                        seed.as_ref().map_or(0, |seed| seed.len())
                    );
                    let result = match (seed, max_cases, max_bytes) {
                        (Some(seed), Some(max_cases), Some(max_bytes))
                            if mir_fuzz_config_valid(&seed, max_cases, max_bytes) =>
                        {
                            self.mir_fuzz_bytes(callback.clone(), seed, max_cases, max_bytes)?
                        }
                        _ => {
                            self.record_test_event_with_details(
                                "fuzz-config",
                                false,
                                Some(config_summary),
                                Some("seed>0 max_cases=1..10000 max_bytes=1..1048576".into()),
                                serde_json::json!({
                                    "operation": "std.tools.test.fuzz_bytes",
                                    "code": "fuzz.config.invalid"
                                }),
                            );
                            Err("fuzz.config.invalid: seed and exact budgets are required".into())
                        }
                    };
                    self.allocate(match result {
                        Ok(()) => MirValue::Constructor {
                            name: "Ok".into(),
                            args: vec![MirValue::Unit],
                        },
                        Err(message) => mir_test_failure(message),
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.fuzz_bytes argument mismatch",
                )),
            },
            "std.tools.test.test_parser" => match args.as_slice() {
                [MirValue::Parser(parser), MirValue::Array(cases)] => {
                    for (index, case) in cases.iter().enumerate() {
                        let MirValue::Record(fields) = case else {
                            return Err(at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "test_parser case must be a record",
                            ));
                        };
                        let Some(MirValue::String(source)) = fields.get("source") else {
                            return Err(at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "test_parser source must be Str",
                            ));
                        };
                        let Some(expectation) = fields.get("expect") else {
                            return Err(at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "test_parser expectation is missing",
                            ));
                        };
                        if let MirValue::Constructor { name, args } = expectation {
                            if let ("Golden", [MirValue::Record(fixture)]) =
                                (mir_constructor_leaf(name), args.as_slice())
                            {
                                if let Err(error) = self.mir_verify_golden(parser, fixture)? {
                                    return self.allocate(mir_test_failure(error.to_string()));
                                }
                                continue;
                            }
                        }
                        if has_negative_error_offset(expectation) {
                            return self.allocate(mir_test_failure(
                                "test_parser offset must be non-negative",
                            ));
                        }
                        let parsed = self.parse_parser_reply(parser, source)?;
                        if !mir_test_expectation_matches(&parsed, expectation, source) {
                            return self.allocate(mir_test_failure(format!(
                                "test_parser case {index} failed"
                            )));
                        }
                    }
                    self.allocate(MirValue::Constructor {
                        name: "Ok".into(),
                        args: vec![MirValue::Unit],
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.tools.test.test_parser argument mismatch",
                )),
            },
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }

    fn mir_verify_golden(
        &mut self,
        parser: &ParserValue,
        fixture: &BTreeMap<String, MirValue>,
    ) -> Result<Result<(), reml_runtime_core::snapshot_review::Error>, MirDiagnostic> {
        use reml_runtime_core::snapshot_review::Error;

        let path = |field| match fixture.get(field) {
            Some(MirValue::String(path)) => Ok(Path::new(path)),
            _ => Err(Error::new(
                "golden.path_invalid",
                format!("{field} must be Str"),
            )),
        };
        let configured = match &self.options.host {
            HostMode::Normal { environment } | HostMode::Deterministic { environment, .. } => {
                environment.get(ROOT_ENV).map(Path::new)
            }
            HostMode::Deny => None,
        };
        let paths = Root::open(configured).and_then(|root| {
            let input_path = path("input_path")?;
            let input = root.read(input_path)?;
            Ok((root, input_path, input))
        });
        let (root, input_path, input) = match paths {
            Ok(paths) => paths,
            Err(error) => return Ok(Err(error)),
        };
        let parsed = self.parse_parser_reply(parser, &input)?;
        let diagnostics = mir_golden_diagnostics(&parsed, &input);
        let verified = (|| {
            if diagnostics.is_empty() {
                let value = parsed.value.as_ref().ok_or_else(|| {
                    Error::new(
                        "golden.mismatch",
                        "golden case expected value but parser returned none",
                    )
                })?;
                root.verify(
                    path("expected_ast_path")?,
                    &mir_source_projection(value),
                    true,
                )?;
            }
            let error_json = golden_reference::diagnostics_json(input_path, diagnostics);
            root.verify(path("expected_error_path")?, &error_json, true)
        })();
        Ok(verified)
    }

    pub(in crate::eval) fn next_generated_test_group(&mut self, kind: GeneratedCaseKind) -> usize {
        let group = &mut self.generated_test_groups[kind as usize];
        let index = *group;
        *group += 1;
        index
    }

    pub(in crate::eval) fn admit_generated_test_case(
        &mut self,
        id: &str,
        operation: &str,
        stopped: bool,
    ) -> bool {
        let omission = if self
            .options
            .test_case_id
            .as_deref()
            .is_some_and(|selected| selected != id)
        {
            (TestStatus::Excluded, "selection")
        } else if stopped {
            (TestStatus::NotRun, "earlier_case_failed")
        } else {
            if let Some(on_start) = self.on_child_test_start.as_deref_mut() {
                on_start(id);
            }
            return true;
        };
        self.record_generated_test_case(id, omission.0, operation, Some(omission.1), None);
        false
    }

    pub(in crate::eval) fn mark_generated_test_case(&mut self, diagnostic_code: Option<&str>) {
        if self.report_child_cases {
            let event = self
                .advanced_test_events
                .last_mut()
                .expect("実行した子ケースの結果");
            event["child_case"] = serde_json::json!(true);
            event["diagnostic_code"] = serde_json::json!(diagnostic_code);
        }
    }

    pub(in crate::eval) fn record_generated_test_case(
        &mut self,
        id: &str,
        status: TestStatus,
        operation: &str,
        reason: Option<&str>,
        diagnostic_code: Option<&str>,
    ) {
        if self.report_child_cases {
            self.advanced_test_events.push(serde_json::json!({
                "child_case": true,
                "case": id,
                "status": status,
                "reason": reason,
                "diagnostic_code": diagnostic_code,
                "details": { "operation": operation },
            }));
        }
    }

    pub(in crate::eval) fn interrupt_generated_test_case(
        &mut self,
        kind: GeneratedCaseKind,
        group: usize,
        index: usize,
        count: usize,
        operation: &str,
        error: &MirDiagnostic,
    ) {
        let id = kind.case_id(group, index);
        self.record_generated_test_case(
            &id,
            TestStatus::Failed,
            operation,
            None,
            Some(error.code.as_ref()),
        );
        for rest in index + 1..count {
            self.admit_generated_test_case(&kind.case_id(group, rest), operation, true);
        }
    }
}

fn mir_golden_diagnostics(parsed: &ParserReplyValue, source: &str) -> Vec<serde_json::Value> {
    use reml_parse_plan::{lexer::SourcePosition, render_diagnostics_human};

    let position = |byte| {
        let SourcePosition { line, column, .. } = SourcePosition::at(source, byte);
        serde_json::json!({"byte": byte, "line": line, "column": column})
    };
    if !parsed.structured_diagnostics.is_empty() {
        return parsed
            .structured_diagnostics
            .iter()
            .map(|diagnostic| {
                let byte = diagnostic
                    .primary_span
                    .as_ref()
                    .map_or(parsed.offset, |span| span.start);
                let mut extensions = serde_json::json!({
                    "parser.position": position(byte),
                    "parse.plan.diagnostic": diagnostic,
                });
                let mut audit = serde_json::json!({});
                if !diagnostic.expected.is_empty() {
                    extensions["parser.syntax.expected_tokens"] = serde_json::json!(diagnostic.expected);
                    audit["parser.syntax.expected_tokens.count"] = diagnostic.expected.len().into();
                }
                serde_json::json!({
                    "code": diagnostic.code,
                    "domain": "parser",
                    "severity": "error",
                    "message": render_diagnostics_human(std::slice::from_ref(diagnostic)),
                    "notes": diagnostic.notes.iter().map(|message| serde_json::json!({ "message": message })).collect::<Vec<_>>(),
                    "extensions": extensions,
                    "audit": audit,
                })
            })
            .collect();
    }
    if let Some(recovery) = &parsed.recovery {
        return vec![serde_json::json!({
            "code": "parse.recovered",
            "domain": "parser",
            "severity": "error",
            "message": recovery.message,
            "notes": [],
            "extensions": {"parser.position": position(recovery.offset)},
            "audit": {},
        })];
    }
    if parsed.value.is_some() {
        return Vec::new();
    }
    let message = if parsed.expected.is_empty() {
        "parse failed".to_owned()
    } else {
        parsed.expected.join(" or ")
    };
    vec![serde_json::json!({
        "code": "parser.syntax.error",
        "domain": "parser",
        "severity": "error",
        "message": message,
        "notes": [],
        "extensions": {"parser.position": position(parsed.offset)},
        "audit": {},
    })]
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

fn has_negative_error_offset(expectation: &MirValue) -> bool {
    let MirValue::Constructor { name, args } = expectation else {
        return false;
    };
    let ("Error", [MirValue::Record(fields)]) = (mir_constructor_leaf(name), args.as_slice())
    else {
        return false;
    };
    let Some(MirValue::Constructor { name, args }) = fields.get("at") else {
        return false;
    };
    matches!((mir_constructor_leaf(name), args.as_slice()),
        ("Some", [MirValue::Constructor { name, args }])
            if mir_constructor_leaf(name) == "Offset"
                && matches!(args.as_slice(), [MirValue::Int(offset)] if *offset < 0))
}
