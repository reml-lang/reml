//! Iterator collection operations. The shared entry point handles events and capability checks.
use super::super::{iteration::IterVisit, *};
use super::collections_storage::{immutable_value, reserve_items, take_operands};
use reml_contracts::stdlib::v3::{BUFFER_FROM_ITER, ITER_COLLECT_BUFFER, ITER_MAX_WITH_KEY};
use reml_contracts::stdlib::PairCollectorKind;
use std::ops::ControlFlow;

fn table_csv_diagnostic(error: std::io::Error) -> MirValue {
    use reml_runtime_core::prelude::collectors::table_load_csv_io_to_diagnostic;

    let diagnostic = table_load_csv_io_to_diagnostic(error);
    let MirValue::Record(mut fields) = mir_diagnostic_from_string(diagnostic.message) else {
        unreachable!("Diagnostic is a record");
    };
    let code = MirValue::String(diagnostic.code.into());
    fields.insert("code".into(), mir_some(code.clone()));
    fields.insert("codes".into(), MirValue::Array(vec![code]));
    fields.insert(
        "domain".into(),
        mir_some(adt("DiagnosticDomain.Runtime", Vec::new())),
    );
    for (name, metadata) in [
        ("extensions", diagnostic.extensions),
        ("audit_metadata", diagnostic.audit_metadata),
    ] {
        let metadata = metadata
            .into_iter()
            .map(|(key, value)| (MirValue::String(key), mir_json_from_serde(value)))
            .collect();
        fields.insert(name.into(), MirValue::Map(metadata));
    }
    MirValue::Record(fields)
}

fn try_collect_error(variant: &str, value: MirValue) -> MirValue {
    adt(&format!("TryCollectError::{variant}"), vec![value])
}

fn try_collect_result(
    iter: Option<&IterValue>,
    accepted: u64,
    value: Result<MirValue, MirValue>,
) -> MirValue {
    let mut audit = iter.map_or_else(Default::default, |iter| {
        iter.collector_audit.borrow().clone()
    });
    audit.set_items_accepted(accepted);
    let (tag, field, value) = match value {
        Ok(value) => ("Ok", "value", value),
        Err(error) => ("Err", "error", error),
    };
    adt(
        tag,
        vec![MirValue::Record(BTreeMap::from([
            (field.into(), value),
            ("audit".into(), mir_iterator_collector_audit(audit)),
        ]))],
    )
}

fn try_collect_iter_error(message: &str) -> MirValue {
    let diagnostic = collect_error_record("IteratorFailure", message, mir_none());
    try_collect_error("Iter", diagnostic)
}

fn try_collect_outcome_value(iter: &IterValue, outcome: MirValue) -> Option<MirValue> {
    let MirValue::Record(mut fields) = outcome else {
        return None;
    };
    let value = fields.remove("value")?;
    if let Some(audit) = fields
        .get("audit")
        .and_then(mir_read_iterator_collector_audit)
    {
        iter.collector_audit.borrow_mut().merge(audit);
    }
    Some(value)
}

fn try_collect_push_error(iter: &IterValue, error: MirValue, standard_error: bool) -> MirValue {
    let audit = match (standard_error, &error) {
        (true, MirValue::Record(fields)) => fields
            .get("audit")
            .and_then(mir_read_iterator_collector_audit),
        _ => None,
    };
    if let Some(audit) = audit {
        iter.collector_audit.borrow_mut().merge(audit);
    }
    try_collect_error("Collector", error)
}

impl Machine<'_> {
    pub(super) fn is_iter_callback(&self, value: &MirValue) -> bool {
        match value {
            MirValue::Closure(_) => true,
            MirValue::String(name) => name
                .strip_prefix("@callable:")
                .is_some_and(|name| self.program.function_indices.contains_key(name)),
            _ => false,
        }
    }

    pub(super) fn fold_iter(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        iter: &IterValue,
        initial: MirValue,
        folder: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        let callback_expr = expr.clone();
        self.drain_iter(
            function,
            expr,
            iter,
            initial,
            move |machine, accumulator, value| {
                let result = machine.invoke_callable(
                    function,
                    &callback_expr,
                    folder.clone(),
                    vec![accumulator, value],
                );
                machine.iter_callback(result, |_, value| Ok(ControlFlow::Continue(value)))
            },
            |machine, accumulator| machine.allocate(accumulator),
        )
    }

    pub(in crate::eval) fn call_collections_iter_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "Generator.from_fn" => match args.as_slice() {
                [callback] if self.is_iter_callback(callback) => self.allocate(
                    MirValue::Generator(GeneratorValue(Rc::new(GeneratorState {
                        callback: callback.clone(),
                        done: Cell::new(false),
                        suspended_body: None,
                    }))),
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Generator.from_fn requires a callable",
                )),
            },
            "std.collections.iter.from_generator" => match args.as_slice() {
                [MirValue::Generator(generator)] => self.allocate(MirValue::Iter(IterValue::new(
                    IterSource::Generator(generator.clone()),
                ))),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.from_generator requires a Generator",
                )),
            },
            "std.collections.iter.empty" if args.is_empty() => {
                self.allocate(MirValue::Iter(IterValue::from_values(args)))
            }
            "std.collections.iter.once" if args.len() == 1 => {
                self.allocate(MirValue::Iter(IterValue::from_values(args)))
            }
            "std.collections.iter.range" => {
                use reml_analysis_model::fixed_integer_semantics::{SteppedRange, INVALID_RANGE_STEP_MESSAGE};
                let [MirValue::Int(start), MirValue::Int(end), MirValue::Int(step)] = args.as_slice()
                else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "Iter.range は整数の始端・終端・刻みを受け取ります",
                    ));
                };
                let Some(range) = SteppedRange::new(*start as i64, *end as i64, *step as i64) else {
                    return Self::value_from_flow(
                        self.panicked(function, expr.id, INVALID_RANGE_STEP_MESSAGE.into()),
                    );
                };
                self.allocate(MirValue::Iter(IterValue::new(IterSource::Range(
                    Rc::new(RefCell::new(range)),
                ))))
            }
            "std.collections.iter.unfold" | "std.collections.iter.try_unfold" => match <[MirValue; 2]>::try_from(args) {
                Ok([state, callback]) if self.is_iter_callback(&callback) => {
                    self.allocate(MirValue::Iter(IterValue::new(IterSource::Unfold(
                        Rc::new(UnfoldState {
                            callback,
                            next_state: RefCell::new(Some(state)),
                            fallible: name == "std.collections.iter.try_unfold",
                        }),
                    ))))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} requires a state and a callable"),
                )),
            },
            "std.collections.iter.enumerate" => match args.as_slice() {
                [MirValue::Iter(iter)] => self.allocate(MirValue::Iter(
                    iter.with_stage(IterStage::Enumerate(Rc::new(Cell::new(0)))),
                )),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.enumerate requires an iterator",
                )),
            },
            "std.collections.iter.map" => match args.as_slice() {
                [MirValue::Iter(iter), mapper] if self.is_iter_callback(mapper) => self.allocate(
                    MirValue::Iter(iter.with_stage(IterStage::Map(mapper.clone()))),
                ),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.map argument mismatch",
                )),
            },
            "std.collections.iter.filter" => match args.as_slice() {
                [MirValue::Iter(iter), predicate] if self.is_iter_callback(predicate) => self
                    .allocate(MirValue::Iter(
                        iter.with_stage(IterStage::Filter(predicate.clone())),
                    )),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.filter argument mismatch",
                )),
            },
            "std.collections.iter.take" => match args.as_slice() {
                [MirValue::Iter(iter), MirValue::Int(count)] => {
                    let count = usize::try_from((*count).max(0)).unwrap_or(usize::MAX);
                    let stage = match &iter.source {
                        IterSource::Values(_) => IterStage::Take(count),
                        IterSource::Range(_)
                        | IterSource::Generator(_)
                        | IterSource::Unfold(_)
                        | IterSource::ScopedLines(_)
                        | IterSource::ForCursor(_) => {
                            IterStage::TakeGenerator(Rc::new(Cell::new(count)))
                        }
                    };
                    self.allocate(MirValue::Iter(iter.with_stage(stage)))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.take requires an Int count",
                )),
            },
            "std.collections.iter.all" => match args.as_slice() {
                [MirValue::Iter(iter), predicate] if self.is_iter_callback(predicate) => {
                    let predicate = predicate.clone();
                    let callback_expr = expr.clone();
                    let expression = expr.id;
                    self.drain_iter(
                        function,
                        expr,
                        iter,
                        true,
                        move |machine, _, value| {
                            let result = machine.invoke_callable(
                                function,
                                &callback_expr,
                                predicate.clone(),
                                vec![value],
                            );
                            machine.iter_callback(result, move |machine, value| match value {
                                MirValue::Bool(true) => Ok(ControlFlow::Continue(true)),
                                MirValue::Bool(false) => Ok(ControlFlow::Break(false)),
                                _ => Err(machine.expr_error(
                                    function,
                                    expression,
                                    "execution.mir.type_contract_missing",
                                    "std.collections.iter.all callback must return bool",
                                )),
                            })
                        },
                        |_, all| Ok(MirValue::Bool(all)),
                    )
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.all argument mismatch",
                )),
            },
            "std.collections.iter.find" => match args.as_slice() {
                [MirValue::Iter(iter), predicate] if self.is_iter_callback(predicate) => {
                    let predicate = predicate.clone();
                    let callback_expr = expr.clone();
                    let expression = expr.id;
                    self.drain_iter(
                        function,
                        expr,
                        iter,
                        None,
                        move |machine, _, item| {
                            let result = machine.invoke_callable(
                                function, &callback_expr, predicate.clone(), vec![item.clone()],
                            );
                            machine.iter_callback(result, move |machine, value| match value {
                                MirValue::Bool(true) => Ok(ControlFlow::Break(Some(item))),
                                MirValue::Bool(false) => Ok(ControlFlow::Continue(None)),
                                _ => Err(machine.expr_error(
                                    function,
                                    expression,
                                    "execution.mir.type_contract_missing",
                                    "std.collections.iter.find callback must return bool",
                                )),
                            })
                        },
                        |machine, found| machine.allocate(mir_option(found)),
                    )
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.find argument mismatch",
                )),
            },
            ITER_MAX_WITH_KEY => match args.as_slice() {
                [MirValue::Iter(iter), key] if self.is_iter_callback(key) => {
                    let key = key.clone();
                    let callback_expr = expr.clone();
                    self.drain_iter(
                        function,
                        expr,
                        iter,
                        None,
                        move |machine, best: Option<(MirValue, MirValue)>, item| {
                            let result = machine.invoke_callable(
                                function, &callback_expr, key.clone(), vec![item.clone()],
                            );
                            machine.iter_callback(result, move |_, score| {
                                let best = match best {
                                    Some((_, ref previous)) if !mir_collection_value_cmp(&score, previous).is_gt() => best,
                                    _ => Some((item, score)),
                                };
                                Ok(ControlFlow::Continue(best))
                            })
                        },
                        |machine, best| machine.allocate(mir_option(
                            best.map(|(item, key)| MirValue::Tuple(vec![item, key])),
                        )),
                    )
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "Iter.max_with_key requires an iterator and a key function",
                )),
            },
            "std.collections.iter.fold" => match args.as_slice() {
                [MirValue::Iter(iter), initial, folder] if self.is_iter_callback(folder) => {
                    self.fold_iter(function, expr, iter, initial.clone(), folder.clone())
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.fold argument mismatch",
                )),
            },
            "std.collections.iter.try_fold" => match args.as_slice() {
                [MirValue::Iter(iter), initial, folder] if self.is_iter_callback(folder) => {
                    let folder = folder.clone();
                    let callback_expr = expr.clone();
                    let expression = expr.id;
                    self.drain_iter(
                        function,
                        expr,
                        iter,
                        Ok(initial.clone()),
                        move |machine, accumulator, value| {
                            let result = machine.invoke_callable(
                                function,
                                &callback_expr,
                                folder.clone(),
                                vec![accumulator.expect("走査中の蓄積値"), value],
                            );
                            machine.iter_callback(result, move |machine, result| match result {
                                MirValue::Constructor { name, mut args }
                                    if constructor_leaf(&name) == "Ok" && args.len() == 1 =>
                                {
                                    Ok(ControlFlow::Continue(Ok(args.pop().unwrap())))
                                }
                                MirValue::Constructor { ref name, ref args }
                                    if constructor_leaf(name) == "Err" && args.len() == 1 =>
                                {
                                    Ok(ControlFlow::Break(Err(result)))
                                }
                                _ => Err(machine.expr_error(
                                    function,
                                    expression,
                                    "execution.mir.type_contract_missing",
                                    "std.collections.iter.try_fold callback must return Result",
                                )),
                            })
                        },
                        |machine, outcome| match outcome {
                            Ok(accumulator) => machine.allocate(adt("Ok", vec![accumulator])),
                            Err(result) => Ok(result),
                        },
                    )
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.try_fold argument mismatch",
                )),
            },
            "std.collections.iter.try_collect" => match args.as_slice() {
                [MirValue::Iter(iter), builder, push, finish, audit_mode @ ..]
                    if self.is_iter_callback(push)
                        && self.is_iter_callback(finish)
                        && matches!(audit_mode, [] | [MirValue::Int(0 | 1)]) =>
                {
                    let standard_error = matches!(audit_mode, [MirValue::Int(1)]);
                    let (builder, push, finish) = (builder.clone(), push.clone(), finish.clone());
                    let push_builder = builder.clone();
                    let callback_expr = expr.clone();
                    let finish_expr = expr.clone();
                    let audit = iter.clone();
                    let finish_audit = iter.clone();
                    self.drain_iter(
                        function,
                        expr,
                        iter,
                        (0u64, None),
                        move |machine, (accepted, _), item| {
                            if let Some(Some(error)) = adt_payload(&item, "Err") {
                                return IterVisit::Complete(Ok(ControlFlow::Break((accepted, Some(
                                    try_collect_error("Item", error),
                                )))));
                            }
                            let Some(Some(value)) = adt_payload(&item, "Ok") else {
                                return IterVisit::Complete(Ok(ControlFlow::Break((accepted, Some(
                                    try_collect_iter_error("Iter.try_collect item is not a Result value"),
                                )))));
                            };
                            let result = machine.invoke_callable(
                                function, &callback_expr, push.clone(), vec![push_builder.clone(), value],
                            );
                            let audit = audit.clone();
                            machine.iter_callback(result, move |_, pushed| {
                                if let Some(Some(error)) = adt_payload(&pushed, "Err") {
                                    Ok(ControlFlow::Break((accepted, Some(try_collect_push_error(
                                        &audit, error, standard_error,
                                    )))))
                                } else if adt_payload(&pushed, "Ok").is_some() {
                                    Ok(ControlFlow::Continue((accepted.saturating_add(1), None)))
                                } else {
                                    Ok(ControlFlow::Break((accepted, Some(try_collect_iter_error(
                                        "Iter.try_collect push callback returned a non-Result value",
                                    )))))
                                }
                            })
                        },
                        move |machine, (accepted, failure)| {
                            if let Some(error) = failure {
                                return machine.allocate(try_collect_result(Some(&finish_audit), accepted, Err(error)));
                            }
                            let result = machine.invoke_callable(
                                function, &finish_expr, finish, vec![builder],
                            );
                            let result = machine.after_value(result.map(Flow::Continue), move |machine, outcome| {
                                let result = match try_collect_outcome_value(&finish_audit, outcome) {
                                    Some(value) => Ok(value),
                                    None => Err(try_collect_iter_error(
                                        "Iter.try_collect finish callback returned an invalid outcome",
                                    )),
                                };
                                machine.allocate(try_collect_result(Some(&finish_audit), accepted, result)).map(Flow::Continue)
                            });
                            Self::value_from_flow(result)
                        },
                    )
                }
                _ => self.allocate(try_collect_result(
                    None,
                    0,
                    Err(try_collect_iter_error(
                        "Iter.try_collect requires builder push/finish callbacks",
                    )),
                )),
            },
            BUFFER_FROM_ITER | ITER_COLLECT_BUFFER => match args.as_slice() {
                [MirValue::Iter(iter)] => {
                    let audited = name == ITER_COLLECT_BUFFER;
                    let source = iter.clone();
                    self.drain_iter(
                        function,
                        expr,
                        iter,
                        Ok(Vec::new()),
                        |machine, values, value| {
                            let mut values: Vec<MirValue> =
                                values.expect("収集失敗時は走査を終了する");
                            let result = if values.len() == values.capacity() {
                                let growth = values.len().max(4);
                                reserve_items(
                                    &mut values,
                                    growth,
                                    &mut machine.usage,
                                    machine.options.budget.max_allocation_bytes,
                                )
                            } else {
                                Ok(Ok(()))
                            };
                            IterVisit::Complete(result.map(|reserved| match reserved {
                                Ok(()) => {
                                    values.push(value);
                                    ControlFlow::Continue(Ok(values))
                                }
                                Err(error) => ControlFlow::Break(Err((error, values.len()))),
                            }))
                        },
                        move |machine, result| {
                            let audit = audited.then(|| {
                                let accepted = match &result {
                                    Ok(values) => values.len(),
                                    Err((_, accepted)) => *accepted,
                                };
                                let mut audit = source.collector_audit.borrow().clone();
                                audit.set_items_accepted(accepted as u64);
                                mir_iterator_collector_audit(audit)
                            });
                            machine.allocate(match result {
                                Ok(values) => {
                                    let buffer = MirValue::Buffer(MirStorage::new(values));
                                    match audit {
                                        Some(audit) => collect_success_with_audit(buffer, audit),
                                        None => adt("Ok", vec![buffer]),
                                    }
                                }
                                Err((error, _)) => match audit {
                                    Some(audit) => {
                                        let (kind, message) = error.collect_failure();
                                        adt(
                                            "Err",
                                            vec![collect_error_with_audit(
                                                kind,
                                                message,
                                                mir_none(),
                                                audit,
                                            )],
                                        )
                                    }
                                    None => error.collect_result(),
                                },
                            })
                        },
                    )
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} argument mismatch"),
                )),
            },
            "std.collections.iter.collect_list" | "std.collections.list.from_iter" => {
                match args.as_slice() {
                    [MirValue::Iter(iter)] => {
                        let simplified = name == "std.collections.list.from_iter";
                        self.evaluate_iter(function, expr, iter, move |machine, values| {
                            let collection = MirValue::Array(values);
                            let result = if simplified {
                                adt("Ok", vec![collection])
                            } else {
                                collect_success(collection)
                            };
                            machine.allocate(result)
                        })
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.collections.iter.collect_list argument mismatch",
                    )),
                }
            }
            "std.collections.iter.collect_set" => match args.as_slice() {
                [MirValue::Iter(iter)] => {
                    self.evaluate_iter(function, expr, iter, |machine, values| {
                        machine
                            .allocate(collect_success(MirValue::Set(mir_set_from_values(values))))
                    })
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.iter.collect_set argument mismatch",
                )),
            },
            "std.collections.iter.collect_map" | "std.collections.iter.collect_table" => {
                match args.as_slice() {
                    [MirValue::Iter(iter)] => {
                        let kind = if name == "std.collections.iter.collect_table" {
                            PairCollectorKind::Table
                        } else {
                            PairCollectorKind::Map
                        };
                        let operation = name.to_owned();
                        let expression = expr.id;
                        self.drain_iter(
                            function,
                            expr,
                            iter,
                            Ok(Vec::new()),
                            move |machine, entries, value| {
                                let pair = match value {
                                    MirValue::Tuple(pair) => <[_; 2]>::try_from(pair).ok(),
                                    _ => None,
                                };
                                let Some([key, value]) = pair else {
                                    return IterVisit::Complete(Err(machine.expr_error(
                                        function,
                                        expression,
                                        "execution.mir.type_contract_missing",
                                        format!("{operation} requires pairs"),
                                    )));
                                };
                                let mut entries = entries.expect("走査中のキーと値の組");
                                if entries
                                    .iter()
                                    .any(|(current, _)| mir_collection_value_eq(current, &key))
                                {
                                    return IterVisit::Complete(Ok(ControlFlow::Break(Err(
                                        collect_duplicate_key(
                                            &key,
                                            kind,
                                            "collector rejected duplicate key",
                                        ),
                                    ))));
                                }
                                entries.push((key, value));
                                IterVisit::Complete(Ok(ControlFlow::Continue(Ok(entries))))
                            },
                            move |machine, outcome| {
                                machine.allocate(match outcome {
                                    Ok(entries) if matches!(kind, PairCollectorKind::Table) => {
                                        collect_pair_success(
                                            MirValue::Table(MirStorage::new(entries)),
                                            kind,
                                        )
                                    }
                                    Ok(mut entries) => {
                                        entries.sort_by(|(left, _), (right, _)| {
                                            mir_collection_value_cmp(left, right)
                                        });
                                        collect_pair_success(MirValue::Map(entries), kind)
                                    }
                                    Err(error) => error,
                                })
                            },
                        )
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} argument mismatch"),
                    )),
                }
            }
            "std.collections.table.new_table" if args.is_empty() => {
                self.allocate(MirValue::Table(MirStorage::new(Vec::new())))
            }
            "std.collections.table.insert" => match take_operands(args) {
                [Some(MirValue::Table(table)), Some(key), Some(value)] => {
                    let value_bytes = value.estimated_bytes();
                    let key_bytes = key.estimated_bytes();
                    let result = table.write(|entries| {
                        let current = entries
                            .iter_mut()
                            .find(|(current, _)| mir_collection_value_eq(current, &key));
                        resource::charge_allocation(
                            &mut self.usage,
                            self.options.budget.max_allocation_bytes,
                            if current.is_some() {
                                value_bytes
                            } else {
                                key_bytes.saturating_add(value_bytes)
                            },
                        )?;
                        if let Some((_, stored)) = current {
                            *stored = value;
                        } else {
                            entries.try_reserve(1).map_err(|_| {
                                MirDiagnostic::new(
                                    "execution.program.panic",
                                    "Table の項目を追加する領域を確保できません",
                                )
                            })?;
                            entries.push((key, value));
                        }
                        Ok(MirValue::Unit)
                    });
                    result
                        .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error))?
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.table.insert argument mismatch",
                )),
            },
            "std.collections.table.remove" => match args.as_slice() {
                [MirValue::Table(table), key] => table
                    .write(|entries| {
                        let index = entries
                            .iter()
                            .position(|(current, _)| mir_collection_value_eq(current, key));
                        index.map_or_else(mir_none, |index| mir_some(entries.remove(index).1))
                    })
                    .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.table.remove argument mismatch",
                )),
            },
            reml_contracts::stdlib::v3::TABLE_GET
            | reml_contracts::stdlib::v3::TABLE_CONTAINS_KEY => match args.as_slice() {
                [MirValue::Table(table), key] => {
                    let found = table
                        .read(|entries| {
                            entries
                                .iter()
                                .find(|(current, _)| mir_collection_value_eq(current, key))
                                .map(|(_, value)| value.clone())
                        })
                        .map_err(|error| {
                            self.storage_borrow_diagnostic(function, expr.id, error)
                        })?;
                    if name == reml_contracts::stdlib::v3::TABLE_CONTAINS_KEY {
                        return Ok(MirValue::Bool(found.is_some()));
                    }
                    self.allocate(mir_option(found))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    format!("{name} argument mismatch"),
                )),
            },
            reml_contracts::stdlib::v3::TABLE_LEN => match args.as_slice() {
                [MirValue::Table(table)] => table
                    .read(|entries| MirValue::Int(entries.len() as i128))
                    .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.table.len argument mismatch",
                )),
            },
            "std.collections.table.load_csv" | "std.collections.table.load_csv_with_header" => {
                use reml_runtime_core::collections::mutable::Table;
                use std::io::{Cursor, Error, ErrorKind};

                let [path] = args.as_slice() else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} argument mismatch"),
                    ));
                };
                if mir_path_style(path).is_some_and(|style| style != EffectiveStyle::native()) {
                    let error = Error::new(ErrorKind::InvalidInput, "path style does not match the host");
                    return self.allocate(adt("Err", vec![table_csv_diagnostic(error)]));
                }
                let Some(path) = mir_any_path_text(path) else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} requires Path"),
                    ));
                };
                let has_header = name.ends_with("_with_header");
                let result = match &self.options.host {
                    HostMode::Deterministic { files, .. } => files
                        .get(path)
                        .ok_or_else(|| Error::new(ErrorKind::NotFound, "virtual file not found"))
                        .and_then(|data| Table::from_csv_reader(Cursor::new(data), has_header)),
                    HostMode::Normal { .. }
                        if self.options.profile != ExecutionProfileId::Const =>
                    {
                        if has_header {
                            Table::load_csv_with_header(path)
                        } else {
                            Table::load_csv(path)
                        }
                    }
                    HostMode::Normal { .. } | HostMode::Deny => Err(Error::new(
                        ErrorKind::PermissionDenied,
                        "filesystem access is denied",
                    )),
                };
                let result = match result {
                    Ok(table) => {
                        let entries = table
                            .into_entries()
                            .into_iter()
                            .map(|(key, value)| (MirValue::String(key), MirValue::String(value)))
                            .collect();
                        adt("Ok", vec![MirValue::Table(MirStorage::new(entries))])
                    }
                    Err(error) => adt("Err", vec![table_csv_diagnostic(error)]),
                };
                self.allocate(result)
            }
            "std.collections.table.share" => match args.as_slice() {
                [MirValue::Table(table)] => table
                    .share()
                    .map(MirValue::Table)
                    .map_err(|error| self.storage_borrow_diagnostic(function, expr.id, error)),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "std.collections.table.share argument mismatch",
                )),
            },
            "std.collections.table.iter" | "std.collections.table.freeze" => {
                match args.as_slice() {
                    [MirValue::Table(entries)] => {
                        let mut entries = entries
                            .read(|entries| {
                                entries
                                    .iter()
                                    .all(|(key, value)| {
                                        immutable_value(key) && immutable_value(value)
                                    })
                                    .then(|| entries.clone())
                            })
                            .map_err(|error| {
                                self.storage_borrow_diagnostic(function, expr.id, error)
                            })?
                            .ok_or_else(|| {
                                at_expr(
                                    &self.program.functions[function].wire.name,
                                    expr,
                                    "execution.mir.type_contract_missing",
                                    "Table のスナップショットには不変のキーと要素が必要です",
                                )
                            })?;
                        let result = if name == "std.collections.table.iter" {
                            let pairs = entries
                                .into_iter()
                                .map(|(key, value)| MirValue::Tuple(vec![key, value]))
                                .collect();
                            MirValue::Iter(IterValue::from_values(pairs))
                        } else {
                            entries.sort_by(|(left, _), (right, _)| {
                                mir_collection_value_cmp(left, right)
                            });
                            MirValue::Map(entries)
                        };
                        self.allocate(result)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        format!("{name} argument mismatch"),
                    )),
                }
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

#[cfg(test)]
mod try_collect_audit_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn collector_error_merges_the_audit_only_for_the_selected_standard_type() {
        let iter = IterValue::from_values(Vec::new());
        let before = iter.with_stage(IterStage::Take(0));
        let error = collect_duplicate_key(
            &MirValue::String("a".into()),
            PairCollectorKind::Map,
            "push rejected",
        );
        let Some(Some(error)) = adt_payload(&error, "Err") else {
            panic!("試験用の Collector 失敗が必要");
        };
        let expected = try_collect_error("Collector", error.clone());
        assert_eq!(
            try_collect_push_error(&iter, error.clone(), false),
            expected
        );
        assert!(iter.collector_audit.borrow().is_empty());
        assert_eq!(try_collect_push_error(&iter, error, true), expected);
        assert!(before.collector_audit.borrow().is_empty());
        let after = iter.with_stage(IterStage::Take(0));
        drop(iter);
        assert_eq!(
            after.collector_audit.borrow().metadata["collections.conflict_key"],
            json!("a")
        );
    }

    #[test]
    fn finish_merges_an_owned_audit_and_returns_only_the_value() {
        let iter = IterValue::from_values(Vec::new());
        let alias = iter.clone();
        let earlier = iter.with_stage(IterStage::Take(0));
        for (id, bytes, mem) in [("first", 16, true), ("second", 32, false)] {
            let audit = MirValue::Record(BTreeMap::from([
                ("audit_id".into(), mir_some(MirValue::String(id.into()))),
                (
                    "change_set".into(),
                    mir_some(mir_json_string(id)),
                ),
                ("capability".into(), mir_none()),
                (
                    "metadata".into(),
                    MirValue::Map(vec![
                        (
                            MirValue::String("collector.effect.mem".into()),
                            MirValue::Json(Json::bool(mem).into()),
                        ),
                        (
                            MirValue::String("collector.effect.mem_bytes".into()),
                            MirValue::Json(Json::integer(bytes).into()),
                        ),
                        (
                            MirValue::String("batch".into()),
                            mir_json_string(id),
                        ),
                    ]),
                ),
            ]));
            let outcome = MirValue::Record(BTreeMap::from([
                ("value".into(), MirValue::Int(42)),
                ("audit".into(), audit),
            ]));
            assert_eq!(
                try_collect_outcome_value(&iter, outcome),
                Some(MirValue::Int(42))
            );
        }
        let later = alias.with_stage(IterStage::Take(0));
        assert!(earlier.collector_audit.borrow().is_empty());
        drop(alias);
        drop(iter);
        let audit = later.collector_audit.borrow();
        assert_eq!(audit.audit_id.as_deref(), Some("first"));
        assert_eq!(audit.change_set, Some(json!("first")));
        assert_eq!(audit.metadata["collector.effect.mem"], json!(true));
        assert_eq!(audit.metadata["collector.effect.mem_bytes"], json!(48));
        assert_eq!(audit.metadata["batch"], json!("second"));
    }
}
