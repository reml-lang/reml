//! Concurrent task operations. The shared entry point handles events and capability checks.
use super::super::*;
use reml_runtime_core::backoff;

/// 実行中の `Task.retry`。
struct Retry {
    function: usize,
    expr: MirWireExpr,
    work: MirValue,
    backoff: MirValue,
    should_retry: MirValue,
    failures: u128,
    max_attempts: u128,
}

impl Machine<'_> {
    fn run_attempt(&mut self, mut retry: Retry) -> Evaluation {
        let outcome =
            self.invoke_callable(retry.function, &retry.expr, retry.work.clone(), Vec::new());
        self.after_value(outcome.map(Flow::Continue), move |machine, outcome| {
            retry.failures += 1;
            let error = match adt_payload(&outcome, "Err") {
                Some(Some(error)) if retry.failures < retry.max_attempts => error.clone(),
                _ => return Ok(Flow::Continue(outcome)),
            };
            let again = machine.invoke_callable(
                retry.function,
                &retry.expr,
                retry.should_retry.clone(),
                vec![error],
            );
            machine.after_value(again.map(Flow::Continue), move |machine, again| {
                if again != MirValue::Bool(true) {
                    return Ok(Flow::Continue(outcome));
                }
                let delay = machine.retry_delay(&retry);
                machine.after_value(delay, move |machine, delay| {
                    let delay = mir_timer_duration(&delay).unwrap_or_default();
                    let waited = machine.wait_for_timer(delay).map(Flow::Continue);
                    machine.after_value(waited, move |machine, _| machine.run_attempt(retry))
                })
            })
        })
    }

    /// 失敗した回数に応じて、次の試行まで待つ時間を求める。
    fn retry_delay(&mut self, retry: &Retry) -> Evaluation {
        let failures = u32::try_from(retry.failures).unwrap_or(u32::MAX);
        let MirValue::Constructor { name, args } = &retry.backoff else {
            return Err(self.task_arguments_error(retry.function, &retry.expr));
        };
        let delay = match (constructor_leaf(name), args.as_slice()) {
            ("Linear", [step]) => {
                backoff::linear(mir_timer_duration(step).unwrap_or_default(), failures)
            }
            ("Exponential", [MirValue::Record(limits)]) => {
                let limit = |name| {
                    limits
                        .get(name)
                        .and_then(mir_timer_duration)
                        .unwrap_or_default()
                };
                backoff::exponential(limit("base"), limit("max"), failures)
            }
            ("Custom", [delay]) => {
                let arguments = vec![MirValue::UInt(failures.into())];
                return self
                    .invoke_callable(retry.function, &retry.expr, delay.clone(), arguments)
                    .map(Flow::Continue);
            }
            _ => return Err(self.task_arguments_error(retry.function, &retry.expr)),
        };
        Ok(Flow::Continue(MirValue::Record(BTreeMap::from([
            ("seconds".into(), MirValue::Int(delay.as_secs().into())),
            ("nanos".into(), MirValue::Int(delay.subsec_nanos().into())),
        ]))))
    }

    pub(in crate::eval) fn call_concurrency_task_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.concurrency.task.cancellation" => {
                let token = match args.as_slice() {
                    [scope] => mir_opaque_id(scope, "@TaskScope")
                        .and_then(|id| self.task_scope_tokens.get(&id)),
                    _ => None,
                };
                let Some(token) = token.cloned() else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "Cancellation を取得できるタスクスコープが必要です",
                    ));
                };
                self.allocate(MirValue::TaskCancellation(token))
            }
            "std.concurrency.task.race_index"
            | "std.concurrency.task.try_race"
            | "std.concurrency.task.race_cancel_remaining"
            | "std.concurrency.task.first_success" => {
                let (tasks, cancellation, cleanup_timeout) = match args.as_slice() {
                    [MirValue::Array(tasks), MirValue::TaskCancellation(token), timeout]
                        if name == "std.concurrency.task.race_cancel_remaining" =>
                    {
                        let Some(timeout) = mir_timer_duration(timeout) else {
                            return self.allocate(mir_async_error(
                                "InvalidConfiguration",
                                "タスクの回収期限が無効です",
                                "task",
                            ));
                        };
                        (tasks, Some(token.clone()), Some(timeout))
                    }
                    [MirValue::Array(tasks), MirValue::TaskCancellation(token)]
                        if matches!(
                            name,
                            "std.concurrency.task.race_index"
                                | "std.concurrency.task.first_success"
                        ) =>
                    {
                        (tasks, Some(token.clone()), None)
                    }
                    [MirValue::Array(tasks)] if name == "std.concurrency.task.try_race" => {
                        (tasks, None, None)
                    }
                    _ => {
                        return self.allocate(mir_async_error(
                            "InvalidTaskState",
                            "タスクの候補または取消しトークンが無効です",
                            "task",
                        ))
                    }
                };
                let Some(tasks) = tasks
                    .iter()
                    .map(|task| mir_opaque_id(task, "@Task"))
                    .collect()
                else {
                    return self.allocate(mir_async_error(
                        "InvalidTaskState",
                        "タスクの候補が無効です",
                        "task",
                    ));
                };
                if name == "std.concurrency.task.first_success" {
                    self.schedule_first_success(
                        tasks,
                        cancellation.expect("first_success requires Cancellation"),
                    )
                } else if name == "std.concurrency.task.race_index" {
                    self.schedule_race_index(
                        tasks,
                        cancellation.expect("race_index requires Cancellation"),
                    )
                } else {
                    self.schedule_race(tasks, cancellation, cleanup_timeout)
                }
            }
            "std.concurrency.task.sleep" => {
                let duration = args
                    .first()
                    .and_then(mir_timer_duration)
                    .unwrap_or_default();
                self.wait_for_timer(duration)
            }
            "std.concurrency.task.yield_now" => self.yield_to_tasks(),
            "std.concurrency.task.timeout" => {
                let [duration, work] = args.as_slice() else {
                    return Err(self.task_arguments_error(function, expr));
                };
                let Some(limit) = mir_timer_duration(duration) else {
                    return self.allocate(mir_async_error(
                        "InvalidConfiguration",
                        "invalid task timeout",
                        "task",
                    ));
                };
                self.annotate_last_operation(None, None, "deadline_registered", Some("timeout"));
                let expired = || mir_async_error("Timeout", "task timeout expired", "task");
                if limit.is_zero() {
                    return self.allocate(expired());
                }
                let works = vec![work.clone(), adt("@Task.Timer", vec![duration.clone()])];
                let flow =
                    self.race_works(function, expr, works, false, move |raced| match raced {
                        structured::Raced::Finished(0, value) => adt("Ok", vec![value]),
                        _ => expired(),
                    });
                Self::value_from_flow(flow)
            }
            "std.concurrency.task.retry" => {
                let [work, MirValue::Record(policy)] = args.as_slice() else {
                    return Err(self.task_arguments_error(function, expr));
                };
                let (Some(MirValue::UInt(attempts)), Some(backoff), Some(should_retry)) = (
                    policy.get("max_attempts"),
                    policy.get("backoff"),
                    policy.get("should_retry"),
                ) else {
                    return Err(self.task_arguments_error(function, expr));
                };
                if *attempts == 0 {
                    return self.allocate(mir_async_error(
                        "InvalidConfiguration",
                        "retry requires max_attempts >= 1",
                        "task",
                    ));
                }
                let retry = Retry {
                    function,
                    expr: expr.clone(),
                    work: work.clone(),
                    backoff: backoff.clone(),
                    should_retry: should_retry.clone(),
                    failures: 0,
                    max_attempts: *attempts,
                };
                Self::value_from_flow(self.run_attempt(retry))
            }
            "std.concurrency.task.race" | "std.concurrency.task.first_ok" => {
                let [MirValue::Array(works)] = args.as_slice() else {
                    return Err(self.task_arguments_error(function, expr));
                };
                let first_ok = name == "std.concurrency.task.first_ok";
                let works = works.to_vec();
                let flow =
                    self.race_works(function, expr, works, first_ok, move |raced| match raced {
                        structured::Raced::Finished(_, value) if first_ok => value,
                        structured::Raced::Finished(_, value) => adt("Some", vec![value]),
                        structured::Raced::Failed(errors) if first_ok => {
                            adt("Err", vec![MirValue::Array(errors.into())])
                        }
                        structured::Raced::Failed(_) => adt("None", Vec::new()),
                    });
                Self::value_from_flow(flow)
            }
            "std.concurrency.task.result" => match args.as_slice() {
                [MirValue::Constructor { name, args }]
                    if name == "@Task" && matches!(args.as_slice(), [MirValue::UInt(_)]) =>
                {
                    let [MirValue::UInt(task_id)] = args.as_slice() else {
                        unreachable!("task shape was checked")
                    };
                    let task_id = u64::try_from(*task_id).map_err(|_| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "task id is out of range",
                        )
                    })?;
                    self.annotate_last_operation(Some(task_id), None, "join", None);
                    if self.scheduler.enabled {
                        self.schedule_join(task_id)
                    } else if self.joined_task_ids.contains(&task_id) {
                        if let Some(event) = self.operation_events.last_mut() {
                            event.reason = Some("double_join".into());
                        }
                        self.allocate(mir_async_error(
                            "InvalidTaskState",
                            "task was already joined",
                            "task",
                        ))
                    } else if let Some(reason) = self.cancelled_tasks.remove(&task_id) {
                        self.joined_task_ids.insert(task_id);
                        self.allocate(mir_async_error(
                            "Cancelled",
                            reason.as_deref().unwrap_or("task is cancelled"),
                            "task",
                        ))
                    } else if let Some(work) = self.pending_tasks.remove(&task_id) {
                        self.joined_task_ids.insert(task_id);
                        let result = self.join_task_work(function, expr, work)?;
                        self.allocate(result)
                    } else {
                        self.allocate(mir_async_error(
                            "InvalidTaskState",
                            "task handle is unknown",
                            "task",
                        ))
                    }
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "join requires a Task",
                )),
            },
            "std.concurrency.task.cancel" => match args.as_slice() {
                [task, reason] if mir_opaque_id(task, "@Task").is_some() => {
                    let task_id = mir_opaque_id(task, "@Task").expect("task shape was checked");
                    let reason = match (adt_payload(reason, "None"), adt_payload(reason, "Some")) {
                        (Some(None), _) => "task is cancelled".to_owned(),
                        (_, Some(Some(MirValue::String(reason)))) => reason,
                        (_, Some(Some(MirValue::SharedString(reason)))) => reason.as_ref().clone(),
                        _ => {
                            return Err(at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                "task cancellation reason must be an optional string",
                            ));
                        }
                    };
                    self.annotate_last_operation(Some(task_id), None, "cancel", None);
                    self.request_task_cancellation(task_id, Some(reason));
                    self.allocate(MirValue::Unit)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "cancel requires a Task and optional reason",
                )),
            },
            "std.concurrency.task.task_scope.spawn" | "std.concurrency.task.TaskScope.spawn" => {
                match args.as_slice() {
                    [scope, work @ (MirValue::Closure(_) | MirValue::String(_))]
                        if mir_opaque_id(scope, "@TaskScope").is_some() =>
                    {
                        let scope_id =
                            mir_opaque_id(scope, "@TaskScope").expect("scope shape was checked");
                        if let Some(task) = self.spawn_into_scope(function, expr, scope_id, work)? {
                            return Ok(task);
                        }
                        if !self.task_scopes.contains_key(&scope_id) {
                            return self.allocate(mir_async_error(
                                "InvalidTaskState",
                                "タスクスコープは終了しています",
                                "task",
                            ));
                        }
                        let task_id =
                            self.admit_task(function, expr.id, work.clone(), Some(scope_id));
                        self.annotate_last_operation(
                            Some(task_id),
                            Some(scope_id),
                            "scope_admitted",
                            None,
                        );
                        self.allocate(adt("@Task", vec![MirValue::UInt(task_id as u128)]))
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "TaskScope.spawn requires a TaskScope and a callable",
                    )),
                }
            }
            "std.concurrency.task.task_scope.join_all"
            | "std.concurrency.task.TaskScope.join_all" => match args.as_slice() {
                [scope] if mir_opaque_id(scope, "@TaskScope").is_some() => {
                    let scope_id =
                        mir_opaque_id(scope, "@TaskScope").expect("scope shape was checked");
                    self.annotate_last_operation(None, Some(scope_id), "join_all", None);
                    if let Some(wait) = self.wait_scope_children(scope_id) {
                        return Self::value_from_flow(wait);
                    }
                    if self.scheduler.enabled {
                        let wait = self.suspend_scope_join(scope_id, None);
                        let result = self.after_value(wait, move |machine, value| {
                            if adt_payload(&value, "Err").is_some() {
                                machine.cancel_scope_tasks(scope_id);
                            }
                            Ok(Flow::Continue(value))
                        });
                        return Self::value_from_flow(result);
                    }
                    match self.drive_scope_tasks(function, expr, scope_id, None)? {
                        ScopeJoin::Complete => self.allocate(adt("Ok", vec![MirValue::Unit])),
                        ScopeJoin::Failed(error) => {
                            self.cancel_scope_tasks(scope_id);
                            self.allocate(error)
                        }
                        ScopeJoin::TimedOut => unreachable!("join_all has no timeout"),
                    }
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "TaskScope.join_all requires a TaskScope",
                )),
            },
            "std.concurrency.task.task_scope.cancel" | "std.concurrency.task.TaskScope.cancel" => {
                match args.as_slice() {
                    [scope] if mir_opaque_id(scope, "@TaskScope").is_some() => {
                        let scope_id =
                            mir_opaque_id(scope, "@TaskScope").expect("scope shape was checked");
                        self.annotate_last_operation(
                            None,
                            Some(scope_id),
                            "cancel",
                            Some("explicit_cancel"),
                        );
                        if let Some(token) = self.task_scope_tokens.get(&scope_id) {
                            token.set(true);
                        }
                        let tasks = self
                            .task_scopes
                            .get(&scope_id)
                            .map_or_else(|| self.structured.tasks(scope_id), Vec::as_slice)
                            .to_vec();
                        for task_id in tasks {
                            self.request_task_cancellation(task_id, None);
                        }
                        self.allocate(MirValue::Unit)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "TaskScope.cancel requires a TaskScope",
                    )),
                }
            }
            "std.concurrency.task.with_task_scope_options" => {
                let (body, timeout, cancel_on_timeout) = match args.as_slice() {
                    [MirValue::Record(options), body] => {
                        let timeout = options.get("join_timeout").and_then(|value| {
                            if adt_payload(value, "None") == Some(None) {
                                return Some(None);
                            }
                            mir_timer_duration(&adt_payload(value, "Some")??).map(Some)
                        });
                        let origin_valid = options.get("origin").is_some_and(|origin| {
                            adt_payload(origin, "None") == Some(None)
                                || matches!(
                                    adt_payload(origin, "Some"),
                                    Some(Some(MirValue::String(_)))
                                )
                        });
                        let (Some(timeout), Some(MirValue::Bool(cancel))) = (
                            timeout.filter(|_| origin_valid),
                            options.get("cancel_on_timeout"),
                        ) else {
                            return self.allocate(mir_async_error(
                                "InvalidConfiguration",
                                "invalid TaskScopeOptions",
                                "task",
                            ));
                        };
                        (body.clone(), timeout, *cancel)
                    }
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "task scope arguments are invalid",
                        ));
                    }
                };
                self.next_task_scope_id = self.next_task_scope_id.saturating_add(1);
                let scope_id = self.next_task_scope_id;
                self.task_scopes.insert(scope_id, Vec::new());
                self.task_scope_tokens
                    .insert(scope_id, Rc::new(Cell::new(false)));
                self.annotate_last_operation(None, Some(scope_id), "scope_enter", None);
                let scope_event = self.operation_events.len().checked_sub(1);
                let result = self.run_in_task_scope(scope_id, |machine| {
                    machine
                        .invoke_callable(
                            function,
                            expr,
                            body,
                            vec![adt("@TaskScope", vec![MirValue::UInt(scope_id as u128)])],
                        )
                        .map(Flow::Continue)
                });
                let expression = expr.id;
                let result = self.after_evaluation(result, move |machine, flow| {
                    let expr = machine.expr(function, expression)?.clone();
                    machine
                        .finish_concurrency_task_scope(
                            function,
                            &expr,
                            scope_id,
                            scope_event,
                            timeout,
                            cancel_on_timeout,
                            Self::value_from_flow(flow),
                        )
                        .map(Flow::Continue)
                });
                Self::value_from_flow(result)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }

    fn task_arguments_error(&self, function: usize, expr: &MirWireExpr) -> MirDiagnostic {
        at_expr(
            &self.program.functions[function].wire.name,
            expr,
            "execution.mir.type_contract_missing",
            "task operation arguments are invalid",
        )
    }

    fn finish_concurrency_task_scope(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        scope_id: u64,
        scope_event: Option<usize>,
        timeout: Option<Duration>,
        cancel_on_timeout: bool,
        result: Result<MirValue, MirDiagnostic>,
    ) -> Result<MirValue, MirDiagnostic> {
        let result = match result {
            Err(error) => {
                self.cancel_scope_tasks(scope_id);
                Err(error)
            }
            Ok(value) if matches!(&value, MirValue::Constructor { name, .. } if constructor_leaf(name) == "Err") =>
            {
                self.cancel_scope_tasks(scope_id);
                Ok(value)
            }
            Ok(value) if adt_payload(&value, "Ok").is_some() => {
                if self.scheduler.enabled {
                    let wait = self.suspend_scope_join(scope_id, timeout);
                    let result = self.after_evaluation(wait, move |machine, flow| {
                        let joined = Self::value_from_flow(flow).map(|result| match &result {
                            MirValue::Constructor { name, .. } if name == "@ScopeJoin.Timeout" => {
                                ScopeJoin::TimedOut
                            }
                            _ if adt_payload(&result, "Err").is_some() => ScopeJoin::Failed(result),
                            _ => ScopeJoin::Complete,
                        });
                        let result = machine.scope_join_result(
                            scope_id,
                            scope_event,
                            cancel_on_timeout,
                            value,
                            joined,
                        );
                        machine.close_task_scope(scope_id);
                        machine.allocate(result?).map(Flow::Continue)
                    });
                    return Self::value_from_flow(result);
                }
                let joined = self.drive_scope_tasks(function, expr, scope_id, timeout);
                self.scope_join_result(scope_id, scope_event, cancel_on_timeout, value, joined)
            }
            Ok(_) => {
                self.cancel_scope_tasks(scope_id);
                Ok(mir_async_error(
                    "InvalidTaskState",
                    "task scope body did not return a Result",
                    "task",
                ))
            }
        };
        self.close_task_scope(scope_id);
        self.allocate(result?)
    }

    fn scope_join_result(
        &mut self,
        scope_id: u64,
        scope_event: Option<usize>,
        cancel_on_timeout: bool,
        value: MirValue,
        joined: Result<ScopeJoin, MirDiagnostic>,
    ) -> Result<MirValue, MirDiagnostic> {
        match joined {
            Ok(ScopeJoin::Complete) => Ok(value),
            Ok(ScopeJoin::Failed(error)) => {
                self.cancel_scope_tasks(scope_id);
                Ok(error)
            }
            Ok(ScopeJoin::TimedOut) => {
                let (reason, code, message) = if cancel_on_timeout {
                    (
                        "cancelled",
                        "effects.async.task_scope_timeout",
                        "task scope join deadline elapsed and remaining tasks were cancelled",
                    )
                } else {
                    (
                        "leaked",
                        "effects.async.task_scope_leaked",
                        "task scope join deadline elapsed with unjoined tasks",
                    )
                };
                let pending = self.task_scopes[&scope_id]
                    .iter()
                    .filter(|task| self.task_is_pending(**task))
                    .count();
                self.emitted_diagnostics.push(serde_json::json!({
                    "code": code,
                    "severity": "warning",
                    "message": message,
                    "extensions": {"scope_id": scope_id, "pending_count": pending},
                }));
                if let Some(event) =
                    scope_event.and_then(|index| self.operation_events.get_mut(index))
                {
                    event.phase = Some("scope_timeout".into());
                    event.reason = Some(reason.into());
                    event.pending_count = Some(pending);
                }
                if cancel_on_timeout {
                    self.cancel_scope_tasks(scope_id);
                    Ok(value)
                } else {
                    Ok(mir_async_error(
                        "CleanupIncomplete",
                        "task scope cleanup did not complete",
                        "task",
                    ))
                }
            }
            Err(error) => {
                self.cancel_scope_tasks(scope_id);
                Err(error)
            }
        }
    }
}
