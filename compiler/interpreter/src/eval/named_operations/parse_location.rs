//! Operations that use parser location state.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_parse_location_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.parse.location.map" => match args.as_slice() {
                [MirValue::Record(item), MirValue::Closure(map)] => {
                    let Some(value) = item.get("value") else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "Located.value is missing",
                        ));
                    };
                    let mapped = self.call_closure(map.clone(), vec![value.clone()])?;
                    let mut item = item.clone();
                    item.insert("value".into(), mapped);
                    self.allocate(MirValue::Record(item))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.location.map argument mismatch",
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
