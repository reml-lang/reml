//! List operations. The shared entry point handles events and capability checks.
use super::super::*;
use std::ops::ControlFlow;

impl Machine<'_> {
    pub(in crate::eval) fn call_collections_list_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "base.builtin.list.empty" => self.allocate(MirValue::Array(Vec::new())),
            "base.builtin.list.singleton" => self.allocate(MirValue::Array(args)),
            "base.builtin.list.push_front" => match args.as_slice() {
                [MirValue::Array(values), value] => {
                    let mut result = Vec::with_capacity(values.len() + 1);
                    result.push(value.clone());
                    result.extend(values.iter().cloned());
                    self.allocate(MirValue::Array(result))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "base.builtin.list.push_front argument mismatch",
                )),
            },
            "base.builtin.list.push_back" => match args.as_slice() {
                [MirValue::Array(values), value] => {
                    let mut result = values.clone();
                    result.push(value.clone());
                    self.allocate(MirValue::Array(result))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "base.builtin.list.push_back argument mismatch",
                )),
            },
            "base.builtin.list.append" => {
                let mut args = args.into_iter();
                match (args.next(), args.next(), args.next()) {
                    (Some(MirValue::Array(mut left)), Some(MirValue::Array(right)), None) => {
                        left.extend(right);
                        self.allocate(MirValue::Array(left))
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "base.builtin.list.append argument mismatch",
                    )),
                }
            }
            "base.builtin.list.fold" => match args.as_slice() {
                [MirValue::Array(values), initial, folder] if self.is_iter_callback(folder) => {
                    let iter = IterValue::from_values(values.clone());
                    self.fold_iter(function, expr, &iter, initial.clone(), folder.clone())
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "List.fold の引数が型契約に一致しません。",
                )),
            },
            "base.builtin.list.filter" => {
                match args.as_slice() {
                    [MirValue::Array(values), MirValue::Closure(predicate)] => {
                        let iter = IterValue::from_values(values.clone());
                        let predicate = predicate.clone();
                        let expression = expr.id;
                        self.drain_iter(
                            function,
                            expr,
                            &iter,
                            Vec::new(),
                            move |machine, mut filtered, value| {
                                let result =
                                    machine.call_closure(predicate.clone(), vec![value.clone()]);
                                machine.iter_callback(result, move |machine, decision| {
                                    match decision {
                                        MirValue::Bool(true) => filtered.push(value),
                                        MirValue::Bool(false) => {}
                                        _ => return Err(machine.expr_error(
                                            function,
                                            expression,
                                            "execution.mir.type_contract_missing",
                                            "base.builtin.list.filter predicate must return Bool",
                                        )),
                                    }
                                    Ok(ControlFlow::Continue(filtered))
                                })
                            },
                            |machine, filtered| machine.allocate(MirValue::Array(filtered)),
                        )
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "base.builtin.list.filter argument mismatch",
                    )),
                }
            }
            "base.builtin.list.is_empty" => match args.as_slice() {
                [MirValue::Array(values)] => Ok(MirValue::Bool(values.is_empty())),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "base.builtin.list.is_empty argument mismatch",
                )),
            },
            "base.builtin.list.length" | "base.builtin.list.len" => match args.as_slice() {
                [MirValue::Array(values)] => Ok(MirValue::Int(values.len() as i128)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "base.builtin.list.length の引数が型契約に一致しません。",
                )),
            },
            "base.builtin.list.get" => {
                let mut args = args.into_iter();
                let (Some(MirValue::Array(values)), Some(MirValue::Int(index)), None) =
                    (args.next(), args.next(), args.next())
                else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "base.builtin.list.get の引数が型契約に一致しません。",
                    ));
                };
                let item = usize::try_from(index)
                    .ok()
                    .and_then(|index| values.into_iter().nth(index));
                self.allocate(match item {
                    Some(item) => adt("Some", vec![item]),
                    None => adt("None", Vec::new()),
                })
            }
            "base.builtin.list.pop_front" => match args.as_slice() {
                [MirValue::Array(values)] => {
                    self.allocate(if let Some((head, tail)) = values.split_first() {
                        MirValue::Constructor {
                            name: "Some".into(),
                            args: vec![MirValue::Tuple(vec![
                                head.clone(),
                                MirValue::Array(tail.to_vec()),
                            ])],
                        }
                    } else {
                        MirValue::Constructor {
                            name: "None".into(),
                            args: Vec::new(),
                        }
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "base.builtin.list.pop_front argument mismatch",
                )),
            },
            "base.builtin.list.iter" | "base.builtin.list.to_iter" => match args.as_slice() {
                [MirValue::Array(values)] => {
                    self.allocate(MirValue::Iter(IterValue::from_values(values.clone())))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} argument mismatch"),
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
