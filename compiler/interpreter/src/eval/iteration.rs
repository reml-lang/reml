use super::*;
use std::ops::ControlFlow;

type VisitResult<T> = Result<ControlFlow<T, T>, MirDiagnostic>;
type FinishVisit<T> = Box<dyn FnOnce(&mut Machine<'_>, MirValue) -> VisitResult<T>>;
type VisitItem<T> = Box<dyn FnMut(&mut Machine<'_>, T, MirValue) -> IterVisit<T>>;
type FinishIteration<T> = Box<dyn FnOnce(&mut Machine<'_>, T) -> Result<MirValue, MirDiagnostic>>;

pub(super) enum IterVisit<T> {
    Complete(VisitResult<T>),
    Suspended(Suspension, FinishVisit<T>),
}

enum IterStep {
    Pull,
    ApplyStage(usize, MirValue),
}

struct IterDrain<T> {
    cursor: Rc<RefCell<IterCursor>>,
    visit: VisitItem<T>,
    finish: FinishIteration<T>,
}

impl Machine<'_> {
    pub(super) fn scoped_lines_iter(reader: MirValue) -> MirValue {
        MirValue::Iter(IterValue::new(IterSource::ScopedLines(Rc::new(
            ScopedLinesState {
                reader,
                done: Cell::new(false),
            },
        ))))
    }

    pub(super) fn open_for_cursor(function: usize, expression: usize, iter: IterValue) -> MirValue {
        MirValue::Iter(IterValue::new(IterSource::ForCursor(ForIterCursor(
            Self::iter_cursor(function, expression, iter),
        ))))
    }

    pub(super) fn pull_for_cursor(&mut self, cursor: ForIterCursor) -> Evaluation {
        self.advance_iter(cursor.0, IterStep::Pull)
    }

    fn iter_cursor(function: usize, expression: usize, iter: IterValue) -> Rc<RefCell<IterCursor>> {
        Rc::new(RefCell::new(IterCursor {
            function,
            expression,
            position: 0,
            take_counts: vec![0; iter.stages.len()],
            averages: iter
                .stages
                .iter()
                .map(|stage| match stage {
                    IterStage::RollingAverage(average) => Some(average.clone()),
                    _ => None,
                })
                .collect(),
            iter,
        }))
    }

    pub(super) fn iter_callback<T>(
        &mut self,
        result: Result<MirValue, MirDiagnostic>,
        finish: impl FnOnce(&mut Machine<'_>, MirValue) -> VisitResult<T> + 'static,
    ) -> IterVisit<T> {
        match Self::normalize_flow(result.map(Flow::Continue)) {
            Ok(Flow::Continue(value)) => IterVisit::Complete(finish(self, value)),
            Ok(Flow::Suspended(suspension)) => IterVisit::Suspended(suspension, Box::new(finish)),
            flow => IterVisit::Complete(
                Self::value_from_flow(flow).map(|_| unreachable!("コールバックの値は処理済み")),
            ),
        }
    }

    pub(super) fn evaluate_iter(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        iter: &IterValue,
        finish: impl FnOnce(&mut Machine<'_>, Vec<MirValue>) -> Result<MirValue, MirDiagnostic>
            + 'static,
    ) -> Result<MirValue, MirDiagnostic> {
        self.drain_iter(
            function,
            expr,
            iter,
            Vec::new(),
            |_, mut output, value| {
                output.push(value);
                IterVisit::Complete(Ok(ControlFlow::Continue(output)))
            },
            finish,
        )
    }

    pub(super) fn drain_iter<T: 'static>(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        iter: &IterValue,
        initial: T,
        visit: impl FnMut(&mut Machine<'_>, T, MirValue) -> IterVisit<T> + 'static,
        finish: impl FnOnce(&mut Machine<'_>, T) -> Result<MirValue, MirDiagnostic> + 'static,
    ) -> Result<MirValue, MirDiagnostic> {
        let drain = IterDrain {
            cursor: Self::iter_cursor(function, expr.id, iter.clone()),
            visit: Box::new(visit),
            finish: Box::new(finish),
        };
        let result = self.continue_iter(drain, initial, None);
        Self::value_from_flow(result)
    }

    fn continue_iter<T: 'static>(
        &mut self,
        mut drain: IterDrain<T>,
        mut accumulator: T,
        mut resumed_item: Option<MirValue>,
    ) -> Evaluation {
        loop {
            let result = match resumed_item.take() {
                Some(item) => Ok(Flow::Continue(item)),
                None => self.advance_iter(drain.cursor.clone(), IterStep::Pull),
            };
            let item = match result {
                Ok(Flow::Continue(item)) => item,
                result => {
                    return self.after_value(result, move |machine, item| {
                        machine.continue_iter(drain, accumulator, Some(item))
                    })
                }
            };
            let Some(item) = iter_option_payload(item) else {
                return (drain.finish)(self, accumulator).map(Flow::Continue);
            };
            match (drain.visit)(self, accumulator, item) {
                IterVisit::Complete(Ok(ControlFlow::Continue(next))) => accumulator = next,
                IterVisit::Complete(Ok(ControlFlow::Break(result))) => {
                    return (drain.finish)(self, result).map(Flow::Continue);
                }
                IterVisit::Complete(Err(error)) => return Err(error),
                IterVisit::Suspended(suspension, finish) => {
                    return self.after_value(
                        Ok(Flow::Suspended(suspension)),
                        move |machine, result| match finish(machine, result)? {
                            ControlFlow::Continue(next) => machine.continue_iter(drain, next, None),
                            ControlFlow::Break(result) => {
                                (drain.finish)(machine, result).map(Flow::Continue)
                            }
                        },
                    );
                }
            }
        }
    }

    fn advance_iter(&mut self, cursor: Rc<RefCell<IterCursor>>, mut next: IterStep) -> Evaluation {
        let (function, expression) = {
            let cursor = cursor.borrow();
            (cursor.function, cursor.expression)
        };
        loop {
            next = match next {
                IterStep::Pull => {
                    let source = {
                        let mut cursor = cursor.borrow_mut();
                        let exhausted = cursor.iter.stages.iter().enumerate().any(
                            |(index, stage)| match stage {
                                IterStage::Take(limit) => cursor.take_counts[index] >= *limit,
                                IterStage::TakeGenerator(remaining) => remaining.get() == 0,
                                _ => false,
                            },
                        );
                        if exhausted {
                            return Ok(Flow::Continue(mir_none()));
                        }
                        match &cursor.iter.source {
                            IterSource::Values(values) => {
                                let Some(value) = values.get(cursor.position).cloned() else {
                                    return Ok(Flow::Continue(mir_none()));
                                };
                                cursor.position += 1;
                                next = IterStep::ApplyStage(0, value);
                                continue;
                            }
                            IterSource::Range(range) => {
                                let Some(value) = range.borrow_mut().next() else {
                                    return Ok(Flow::Continue(mir_none()));
                                };
                                next = IterStep::ApplyStage(0, MirValue::Int(i128::from(value)));
                                continue;
                            }
                            source => source.clone(),
                        }
                    };
                    let expr = self.expr(function, expression)?.clone();
                    let pulled = match source {
                        IterSource::Generator(generator) => {
                            self.pull_generator(function, &expr, &generator)
                        }
                        IterSource::Unfold(unfold) => {
                            self.pull_unfold(function, &expr, unfold)
                        }
                        IterSource::ScopedLines(lines) => {
                            if lines.done.get() {
                                return Ok(Flow::Continue(mir_none()));
                            }
                            let result =
                                self.read_scoped_line(function, expression, lines.reader.clone());
                            self.after_value(result, move |machine, result| {
                                if adt_payload(&result, "Err").is_some() {
                                    lines.done.set(true);
                                    return machine.allocate(mir_some(result)).map(Flow::Continue);
                                }
                                let line = adt_payload(&result, "Ok")
                                    .flatten()
                                    .and_then(|option| adt_payload(&option, "Some").flatten());
                                if let Some(line) = line {
                                    machine
                                        .allocate(mir_some(adt("Ok", vec![line])))
                                        .map(Flow::Continue)
                                } else {
                                    lines.done.set(true);
                                    Ok(Flow::Continue(mir_none()))
                                }
                            })
                        }
                        IterSource::ForCursor(_) => Err(self.expr_error(
                            function,
                            expression,
                            "execution.mir.type_contract_missing",
                            "for の内部カーソルは列として再利用できません",
                        )),
                        IterSource::Values(_) | IterSource::Range(_) => {
                            unreachable!("単純な列は先に処理済み")
                        }
                    };
                    match pulled {
                        Ok(Flow::Continue(value)) => match iter_option_payload(value) {
                            Some(value) => IterStep::ApplyStage(0, value),
                            None => return Ok(Flow::Continue(mir_none())),
                        },
                        result => {
                            return self.after_value(result, move |machine, value| {
                                match iter_option_payload(value) {
                                    Some(value) => {
                                        machine.advance_iter(cursor, IterStep::ApplyStage(0, value))
                                    }
                                    None => Ok(Flow::Continue(mir_none())),
                                }
                            })
                        }
                    }
                }
                IterStep::ApplyStage(index, value) => {
                    let stage = cursor.borrow().iter.stages.get(index).cloned();
                    match stage {
                        None => return Ok(Flow::Continue(mir_some(value))),
                        Some(IterStage::Map(mapper)) => {
                            let expr = self.expr(function, expression)?.clone();
                            match Self::normalize_flow(
                                self.invoke_callable(function, &expr, mapper, vec![value])
                                    .map(Flow::Continue),
                            ) {
                                Ok(Flow::Continue(value)) => IterStep::ApplyStage(index + 1, value),
                                result => {
                                    return self.after_value(result, move |machine, value| {
                                        machine.advance_iter(
                                            cursor,
                                            IterStep::ApplyStage(index + 1, value),
                                        )
                                    })
                                }
                            }
                        }
                        Some(IterStage::Filter(predicate)) => {
                            let expr = self.expr(function, expression)?.clone();
                            match Self::normalize_flow(
                                self.invoke_callable(
                                    function,
                                    &expr,
                                    predicate,
                                    vec![value.clone()],
                                )
                                .map(Flow::Continue),
                            ) {
                                Ok(Flow::Continue(decision)) => {
                                    self.after_filter(function, expression, index, value, decision)?
                                }
                                result => {
                                    return self.after_value(result, move |machine, decision| {
                                        let step = machine.after_filter(
                                            function, expression, index, value, decision,
                                        )?;
                                        machine.advance_iter(cursor, step)
                                    })
                                }
                            }
                        }
                        Some(IterStage::Enumerate(count)) => {
                            let current = count.get();
                            let Ok(position) = i64::try_from(current) else {
                                return Err(self.expr_error(
                                    function,
                                    expression,
                                    "execution.program.panic",
                                    "iterator index out of int range",
                                ));
                            };
                            count.set(current + 1);
                            let pair = self.allocate(MirValue::Tuple(vec![
                                MirValue::Int(i128::from(position)),
                                value,
                            ]))?;
                            IterStep::ApplyStage(index + 1, pair)
                        }
                        Some(IterStage::Take(limit)) => {
                            let count = &mut cursor.borrow_mut().take_counts[index];
                            if *count >= limit {
                                return Ok(Flow::Continue(mir_none()));
                            }
                            *count += 1;
                            IterStep::ApplyStage(index + 1, value)
                        }
                        Some(IterStage::TakeGenerator(remaining)) => {
                            let Some(next) = remaining.get().checked_sub(1) else {
                                return Ok(Flow::Continue(mir_none()));
                            };
                            remaining.set(next);
                            IterStep::ApplyStage(index + 1, value)
                        }
                        Some(IterStage::RollingAverage(_)) => {
                            let average = match (&mut cursor.borrow_mut().averages[index], value) {
                                (Some(average), MirValue::Float(value)) => average.push(value),
                                _ => {
                                    return Err(self.expr_error(
                                        function,
                                        expression,
                                        "execution.mir.type_contract_missing",
                                        "rolling_average requires Float values",
                                    ))
                                }
                            };
                            match average {
                                Some(average) => {
                                    IterStep::ApplyStage(index + 1, MirValue::Float(average))
                                }
                                None => IterStep::Pull,
                            }
                        }
                    }
                }
            };
        }
    }

    fn pull_unfold(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        unfold: Rc<UnfoldState>,
    ) -> Evaluation {
        let Some(state) = unfold.next_state.borrow_mut().take() else {
            return Ok(Flow::Continue(mir_none()));
        };
        let result = Self::normalize_flow(
            self.invoke_callable(function, expr, unfold.callback.clone(), vec![state])
                .map(Flow::Continue),
        );
        let expression = expr.id;
        self.after_value(result, move |machine, result| {
            let invalid_step = || {
                machine.expr_error(
                    function,
                    expression,
                    "execution.mir.type_contract_missing",
                    if unfold.fallible {
                        "std.collections.iter.try_unfold callback must return Result<Option<(T, S)>, E>"
                    } else {
                        "std.collections.iter.unfold callback must return Option<(T, S)>"
                    },
                )
            };
            let option = if unfold.fallible {
                let MirValue::Constructor { name, mut args } = result else {
                    return Err(invalid_step());
                };
                match (constructor_leaf(&name), args.len()) {
                    ("Err", 1) => {
                        return Ok(Flow::Continue(mir_some(MirValue::Constructor { name, args })));
                    }
                    ("Ok", 1) => args.pop().ok_or_else(invalid_step)?,
                    _ => return Err(invalid_step()),
                }
            } else {
                result
            };
            let MirValue::Constructor { name, mut args } = option else {
                return Err(invalid_step());
            };
            let item = match (constructor_leaf(&name), args.len()) {
                ("None", 0) => mir_none(),
                ("Some", 1) => {
                    let Some(MirValue::Tuple(fields)) = args.pop() else {
                        return Err(invalid_step());
                    };
                    let Ok([value, next_state]) = <[MirValue; 2]>::try_from(fields) else {
                        return Err(invalid_step());
                    };
                    unfold.next_state.replace(Some(next_state));
                    let value = if unfold.fallible {
                        adt("Ok", vec![value])
                    } else {
                        value
                    };
                    mir_some(value)
                }
                _ => return Err(invalid_step()),
            };
            Ok(Flow::Continue(item))
        })
    }

    fn after_filter(
        &self,
        function: usize,
        expression: usize,
        index: usize,
        value: MirValue,
        decision: MirValue,
    ) -> Result<IterStep, MirDiagnostic> {
        match decision {
            MirValue::Bool(true) => Ok(IterStep::ApplyStage(index + 1, value)),
            MirValue::Bool(false) => Ok(IterStep::Pull),
            _ => Err(self.expr_error(
                function,
                expression,
                "execution.mir.type_contract_missing",
                "std.collections.iter.filter predicate must return Bool",
            )),
        }
    }

    fn pull_generator(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        generator: &GeneratorValue,
    ) -> Evaluation {
        let GeneratorState {
            callback,
            done,
            suspended_body,
        } = generator.0.as_ref();
        if done.get() {
            return Ok(Flow::Continue(mir_none()));
        }
        if let Some(body) = suspended_body {
            done.set(true);
            let suspended = body.take();
            return self.run_source_generator(generator.clone(), |machine| match suspended {
                Some(suspension) => suspension.resume(machine, Ok(Flow::Continue(MirValue::Unit))),
                None => machine
                    .invoke_callable(function, expr, callback.clone(), Vec::new())
                    .map(Flow::Continue),
            });
        }
        let result = self.invoke_callable(function, expr, callback.clone(), Vec::new());
        let generator = generator.clone();
        let expression = expr.id;
        self.after_value(
            result.map(Flow::Continue),
            move |machine, result| match &result {
                MirValue::Constructor { name, args }
                    if constructor_leaf(name) == "None" && args.is_empty() =>
                {
                    generator.0.done.set(true);
                    Ok(Flow::Continue(result))
                }
                MirValue::Constructor { name, args }
                    if constructor_leaf(name) == "Some" && args.len() == 1 =>
                {
                    Ok(Flow::Continue(result))
                }
                _ => Err(machine.expr_error(
                    function,
                    expression,
                    "execution.mir.type_contract_missing",
                    "Generator.from_fn callback must return Option",
                )),
            },
        )
    }

    fn run_source_generator(
        &mut self,
        generator: GeneratorValue,
        run: impl FnOnce(&mut Self) -> Evaluation,
    ) -> Evaluation {
        self.source_generator_depth += 1;
        let result = run(self);
        self.source_generator_depth -= 1;
        self.finish_source_generator(generator, result)
    }

    fn finish_source_generator(
        &mut self,
        generator: GeneratorValue,
        result: Evaluation,
    ) -> Evaluation {
        match Self::normalize_flow(result)? {
            Flow::Suspended(mut suspension) => {
                if let SuspensionRequest::Yield(value) = &mut suspension.request {
                    let value = std::mem::replace(value, MirValue::Unit);
                    generator
                        .0
                        .suspended_body
                        .as_ref()
                        .expect("ソース生成器の中断位置がある")
                        .replace(Some(suspension));
                    generator.0.done.set(false);
                    Ok(Flow::Continue(mir_some(value)))
                } else {
                    Ok(Flow::Suspended(suspension.wrap(
                        move |machine, resume, input| {
                            machine
                                .run_source_generator(generator, |machine| resume(machine, input))
                        },
                    )))
                }
            }
            Flow::Continue(_) => Ok(Flow::Continue(mir_none())),
            flow => Ok(flow),
        }
    }
}

fn iter_option_payload(option: MirValue) -> Option<MirValue> {
    match option {
        MirValue::Constructor { mut args, .. } => args.pop(),
        _ => unreachable!("イテレータは Option を返す"),
    }
}
