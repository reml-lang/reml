//! Diagnostic operations. The shared entry point handles events and capability checks.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_diagnostics_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.errors.diagnostic.builder" => match args.as_slice() {
                [MirValue::String(message)] if !message.trim().is_empty() => {
                    self.next_diagnostic_builder_id =
                        self.next_diagnostic_builder_id.saturating_add(1);
                    self.allocate(mir_diagnostic_builder(
                        self.next_diagnostic_builder_id,
                        message.clone(),
                    ))
                }
                [MirValue::String(_)] => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.message_invalid",
                    "DiagnosticBuilder message must not be blank",
                )),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.errors.diagnostic.builder argument mismatch",
                )),
            },
            "std.errors.diagnostic.from_error" | "std.errors.diagnostic.from_str" => {
                match args.as_slice() {
                    [MirValue::String(message)] => {
                        self.allocate(mir_diagnostic_from_string(message.clone()))
                    }
                    [MirValue::Record(error)] if name == "std.errors.diagnostic.from_error" => {
                        let diagnostic = match &expr.kind {
                            MirWireExprKind::Call { args, .. } => match args.as_slice() {
                                [arg] => match self.expr(function, *arg)?.ty.as_str() {
                                    "CollectError" => mir_diagnostic_from_collect_error(error),
                                    "StatisticsError" => mir_diagnostic_from_statistics_error(error),
                                    _ => None,
                                },
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(diagnostic) = diagnostic {
                            self.allocate(diagnostic)
                        } else {
                            Err(at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "diagnostic from_error requires a supported IntoDiagnostic value",
                            ))
                        }
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "diagnostic from_error requires a supported IntoDiagnostic value",
                    )),
                }
            }
            "std.errors.diagnostic.hint_text" => match args.as_slice() {
                [MirValue::String(text)] if !text.trim().is_empty() => {
                    self.allocate(MirValue::String(text.clone()))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic hint text must not be blank",
                )),
            },
            "std.errors.diagnostic.with_code" => match args.as_slice() {
                [builder, code] => self.call_diagnostic_builder_method(
                    function,
                    expr,
                    "with_code",
                    builder.clone(),
                    vec![code.clone()],
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic with_code arguments are invalid",
                )),
            },
            "std.errors.diagnostic.with_severity" => match args.as_slice() {
                [builder, severity] => self.call_diagnostic_builder_method(
                    function,
                    expr,
                    "with_severity",
                    builder.clone(),
                    vec![severity.clone()],
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic with_severity arguments are invalid",
                )),
            },
            "std.errors.diagnostic.with_domain" => match args.as_slice() {
                [builder, domain] => self.call_diagnostic_builder_method(
                    function,
                    expr,
                    "with_domain",
                    builder.clone(),
                    vec![domain.clone()],
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic with_domain arguments are invalid",
                )),
            },
            "std.errors.diagnostic.add_hint" => match args.as_slice() {
                [builder, hint] => self.call_diagnostic_builder_method(
                    function,
                    expr,
                    "add_hint",
                    builder.clone(),
                    vec![hint.clone()],
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic add_hint arguments are invalid",
                )),
            },
            "std.errors.diagnostic.attach_audit" => match args.as_slice() {
                [builder, audit] => self.call_diagnostic_builder_method(
                    function,
                    expr,
                    "attach_audit",
                    builder.clone(),
                    vec![audit.clone()],
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic attach_audit arguments are invalid",
                )),
            },
            "std.errors.diagnostic.finish" => match args.as_slice() {
                [builder] => self.call_diagnostic_builder_method(
                    function,
                    expr,
                    "finish",
                    builder.clone(),
                    Vec::new(),
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "diagnostics.builder.argument_invalid",
                    "diagnostic finish arguments are invalid",
                )),
            },
            "std.system.diagnostics.emit" => match args.as_slice() {
                [MirValue::Record(diagnostic)] => {
                    self.emitted_diagnostics
                        .push(mir_record_to_json(diagnostic));
                    self.allocate(MirValue::Unit)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.system.diagnostics.emit requires a finished diagnostic",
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
}
