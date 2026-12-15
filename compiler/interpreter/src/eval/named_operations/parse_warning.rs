//! Operations that use parser warning state.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_parse_warning_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.parse.warn_confusable" => match args.as_slice() {
                [MirValue::String(value)] => {
                    let scripts = confusable_scripts(value);
                    if scripts_are_confusable(&scripts) {
                        self.emitted_diagnostics.push(serde_json::json!({
                            "code": "unicode.confusable",
                            "severity": "warning",
                            "message": "identifier mixes visually confusable Unicode scripts",
                            "extensions": {
                                "identifier": value,
                                "scripts": scripts,
                            }
                        }));
                    }
                    self.allocate(MirValue::Unit)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.warn_confusable argument mismatch",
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
