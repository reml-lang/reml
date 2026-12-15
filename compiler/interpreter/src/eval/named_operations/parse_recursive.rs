//! Operations that use recursive parser state.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_parse_recursive_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.parse.recursive" => match args.as_slice() {
                [MirValue::String(_name), MirValue::Closure(build)] => {
                    let cell = Rc::new(RefCell::new(None));
                    let placeholder = ParserValue::Recursive(Rc::clone(&cell));
                    let built = self
                        .call_closure(build.clone(), vec![MirValue::Parser(placeholder.clone())])?;
                    let MirValue::Parser(parser) = built else {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.parse.recursive builder must return Parser",
                        ));
                    };
                    *cell.borrow_mut() = Some(Box::new(parser));
                    self.allocate(MirValue::Parser(placeholder))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.parse.recursive argument mismatch",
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
