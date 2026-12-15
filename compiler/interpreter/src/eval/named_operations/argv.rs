//! Operations that use argument vector state.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_argv_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "argv" => match args.as_slice() {
                [] => self.allocate(MirValue::Array(
                    self.options
                        .program_args
                        .iter()
                        .cloned()
                        .map(MirValue::String)
                        .collect(),
                )),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "argv argument mismatch",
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
