//! MIR のロックとセマフォの操作を実行する。
use super::*;
use crate::value::sync::{Claim, State};

impl Machine<'_> {
    pub(super) fn call_concurrency_sync_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let operation = name.strip_prefix("std.concurrency.sync.").unwrap_or(name);
        let mut args = args.into_iter();
        let malformed = |machine: &Self| {
            machine.expr_error(
                function,
                expr.id,
                "execution.mir.type_contract_missing",
                "同期 API の引数が宣言された型と一致しません",
            )
        };
        let first = args.next().ok_or_else(|| malformed(self))?;
        let invalid = |message| mir_async_error("InvalidConfiguration", message, "scheduler");
        match operation {
            "mutex" | "rw_lock" | "semaphore" => {
                if args.next().is_some() {
                    return Err(malformed(self));
                }
                let value = match operation {
                    "mutex" => {
                        MirValue::SyncResource(SyncResource::new(State::Mutex(false), first))
                    }
                    "rw_lock" => MirValue::SyncResource(SyncResource::new(
                        State::RwLock {
                            readers: 0,
                            writer: false,
                        },
                        first,
                    )),
                    _ => match permits(&first) {
                        Some(count) => adt(
                            "Ok",
                            vec![MirValue::SyncResource(SyncResource::new(
                                State::Semaphore(count),
                                MirValue::Unit,
                            ))],
                        ),
                        None => invalid("セマフォの初期 permit 数が範囲外です"),
                    },
                };
                return self.allocate(value);
            }
            _ => {}
        }

        let claim = match operation {
            "lock" | "try_lock" | "with_lock" => Claim::Mutex,
            "read" | "try_read" => Claim::Read,
            "write" | "try_write" => Claim::Write,
            "acquire" | "try_acquire" | "with_permit" => {
                let Some(count) = args
                    .next()
                    .as_ref()
                    .and_then(permits)
                    .filter(|count| *count > 0)
                else {
                    return self.allocate(invalid("取得する permit 数には正の整数が必要です"));
                };
                Claim::Permits(count)
            }
            _ => return Err(malformed(self)),
        };
        let immediate = operation.starts_with("try_");
        let deadline = if immediate {
            None
        } else {
            match args.next() {
                Some(MirValue::Constructor { name, args })
                    if constructor_leaf(&name) == "None" && args.is_empty() =>
                {
                    None
                }
                Some(MirValue::Constructor { name, args }) if constructor_leaf(&name) == "Some" => {
                    let [MirValue::Constructor { name, args }] = args.as_slice() else {
                        return self.allocate(invalid("不正な期限です"));
                    };
                    match (name.as_str(), args.as_slice()) {
                        ("@MonotonicDeadline", [MirValue::Int(target)]) => Some(*target),
                        _ => return self.allocate(invalid("不正な期限です")),
                    }
                }
                _ => return Err(malformed(self)),
            }
        };
        let callback = if operation.starts_with("with_") {
            Some(args.next().ok_or_else(|| malformed(self))?)
        } else {
            None
        };
        if args.next().is_some() {
            return Err(malformed(self));
        }
        if let Some(deadline) = deadline {
            if self.host_time(true).map_err(|_| malformed(self))? >= deadline {
                return self.allocate(mir_async_error(
                    "Timeout",
                    "同期資源の取得期限が過ぎました",
                    "scheduler",
                ));
            }
        }
        let MirValue::SyncResource(resource) = first else {
            return self.allocate(invalid("不正な同期資源です"));
        };
        match resource.try_claim(claim) {
            Ok(Some(guard)) if immediate => self.allocate(adt(
                "Ok",
                vec![adt("Some", vec![MirValue::SyncGuard(guard)])],
            )),
            Ok(None) if immediate => self.allocate(adt("Ok", vec![adt("None", Vec::new())])),
            Ok(Some(guard)) => self.finish_sync_acquisition(
                function,
                expr.id,
                adt("Ok", vec![MirValue::SyncGuard(guard)]),
                callback,
            ),
            Ok(None) if self.scheduler.enabled => {
                let expression = expr.id;
                let wait = Suspension::new(SuspensionRequest::Sync {
                    request: resource.enqueue(claim),
                    deadline,
                });
                let result = self.after_value(Ok(Flow::Suspended(wait)), move |machine, value| {
                    if callback.is_none() {
                        Ok(Flow::Continue(value))
                    } else {
                        machine
                            .finish_sync_acquisition(function, expression, value, callback)
                            .map(Flow::Continue)
                    }
                });
                Self::value_from_flow(result)
            }
            Ok(None) => self.wait_for_contended_sync(function, expr, deadline),
            Err(()) => self.allocate(invalid("取得操作と同期資源の型が一致しません")),
        }
    }

    fn finish_sync_acquisition(
        &mut self,
        function: usize,
        expression: usize,
        value: MirValue,
        callback: Option<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some(callback) = callback else {
            return self.allocate(value);
        };
        let Some(Some(MirValue::SyncGuard(guard))) = adt_payload(&value, "Ok") else {
            return Ok(value);
        };
        drop(value);
        let expr = self.expr(function, expression)?.clone();
        let result = self.invoke_callable(
            function,
            &expr,
            callback,
            vec![MirValue::SyncGuard(guard.borrow())],
        );
        let result = self.after_evaluation(result.map(Flow::Continue), move |_, result| {
            drop(guard);
            result
        });
        Self::value_from_flow(result)
    }

    fn wait_for_contended_sync(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        deadline: Option<i128>,
    ) -> Result<MirValue, MirDiagnostic> {
        let Some(deadline) = deadline.filter(|_| self.pending_tasks.is_empty()) else {
            return Err(self.expr_error(
                function,
                expr.id,
                "execution.mir.sync_wait_pending",
                "競合した同期資源の取得には、MIR タスクの中断と再開が必要です",
            ));
        };
        if let HostMode::Deterministic { monotonic_ns, .. } = &mut self.options.host {
            *monotonic_ns = (*monotonic_ns).max(deadline);
        } else {
            loop {
                self.safe_point()?;
                let now = self.host_time(true).map_err(|message| {
                    self.expr_error(
                        function,
                        expr.id,
                        "execution.mir.clock_unavailable",
                        message,
                    )
                })?;
                if now >= deadline {
                    break;
                }
                let interval = (deadline - now).min(5_000_000) as u64;
                std::thread::sleep(Duration::from_nanos(interval));
            }
        }
        self.allocate(mir_async_error(
            "Timeout",
            "同期資源の取得期限が過ぎました",
            "scheduler",
        ))
    }

    pub(super) fn call_deadline_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        let [duration] = args else {
            return Err(self.expr_error(
                function,
                expr.id,
                "execution.mir.type_contract_missing",
                "期限の生成には Duration が必要です",
            ));
        };
        let result = match self.host_time(true) {
            Ok(now) => match mir_timer_duration(duration)
                .and_then(|duration| now.checked_add(duration.as_nanos() as i128))
            {
                Some(target) => adt(
                    "Ok",
                    vec![adt("@MonotonicDeadline", vec![MirValue::Int(target)])],
                ),
                None => time_error("TimeOverflow", "期限が値の範囲を超えました"),
            },
            Err(message) => time_error("SystemClockUnavailable", &message),
        };
        self.allocate(result)
    }
}

fn permits(value: &MirValue) -> Option<usize> {
    match value {
        MirValue::Int(value) => (*value).try_into().ok(),
        MirValue::UInt(value) => (*value).try_into().ok(),
        _ => None,
    }
}

fn time_error(kind: &str, message: &str) -> MirValue {
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            ("kind".into(), adt(kind, Vec::new())),
            ("message".into(), MirValue::String(message.into())),
            ("timestamp".into(), adt("None", Vec::new())),
            ("timezone".into(), adt("None", Vec::new())),
            ("format_pattern".into(), adt("None", Vec::new())),
            ("locale".into(), adt("None", Vec::new())),
        ]))],
    )
}
