//! Host operations. The shared entry point handles events and capability checks.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_host_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.time.now" | "std.time.instant_now" => {
                let monotonic = name == "std.time.instant_now";
                self.host_time(monotonic)
                    .map(|value| Self::clock_result(value, monotonic))
                    .map_err(|message| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.capability.denied",
                            message,
                        )
                    })
            }
            "std.time.elapsed" => {
                let [MirValue::Constructor { name, args }] = args.as_slice() else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.time.elapsed requires an Instant",
                    ));
                };
                let since = match (name.as_str(), args.as_slice()) {
                    ("@Instant", [MirValue::Int(seconds), MirValue::Int(nanos)]) => seconds
                        .checked_mul(1_000_000_000)
                        .and_then(|ns| ns.checked_add(*nanos)),
                    _ => None,
                }
                .ok_or_else(|| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "std.time.elapsed requires a valid Instant",
                    )
                })?;
                let now = self.host_time(true).map_err(|message| {
                    at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.capability.denied",
                        message,
                    )
                })?;
                let result = now.checked_sub(since).and_then(|ns| {
                    let seconds = i64::try_from(ns.div_euclid(1_000_000_000)).ok()?;
                    Some((seconds, ns.rem_euclid(1_000_000_000)))
                });
                let elapsed = match result {
                    Some((seconds, nanos)) => adt(
                        "Ok",
                        vec![MirValue::Record(BTreeMap::from([
                            ("seconds".into(), MirValue::Int(seconds.into())),
                            ("nanos".into(), MirValue::Int(nanos)),
                        ]))],
                    ),
                    None => adt(
                        "Err",
                        vec![MirValue::Record(BTreeMap::from([
                            ("kind".into(), adt("TimeErrorKind::TimeOverflow", vec![])),
                            (
                                "message".into(),
                                MirValue::String(
                                    "value exceeded std.time representable range".into(),
                                ),
                            ),
                            ("timestamp".into(), adt("None", vec![])),
                            ("timezone".into(), adt("None", vec![])),
                            ("format_pattern".into(), adt("None", vec![])),
                            ("locale".into(), adt("None", vec![])),
                        ]))],
                    ),
                };
                self.allocate(elapsed)
            }
            "std.time.sleep" | "std.time.sleep_until" => self.call_clock_wait(function, expr, name, &args),
            "std.system.env.get" => {
                let key = match args.as_slice() {
                    [MirValue::String(key)] => key,
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "std.system.env.get argument mismatch",
                        ))
                    }
                };
                let result = match self.host_environment(key) {
                    Ok(value) => adt(
                        "Ok",
                        vec![match value {
                            Some(value) => adt("Some", vec![MirValue::String(value)]),
                            None => adt("None", Vec::new()),
                        }],
                    ),
                    Err((kind, message)) => adt("Err", vec![mir_env_error(kind, key, message)]),
                };
                self.allocate(result)
            }
            "std.random.next_u64" => self.host_random().map(MirValue::UInt).map_err(|message| {
                at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.capability.denied",
                    message,
                )
            }),
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }

    fn call_clock_wait(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: &[MirValue],
    ) -> Result<MirValue, MirDiagnostic> {
        if !self.options.capabilities.contains("runtime.async") {
            return Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.capability.denied",
                "operation requires capability: runtime.async",
            ));
        }
        let [input, MirValue::TaskCancellation(cancellation)] = args else {
            return self.allocate(mir_async_error(
                "InvalidConfiguration", "時計の待機には有効な Cancellation が必要です", "timer",
            ));
        };
        if cancellation.get() {
            return self.allocate(mir_async_error(
                "Cancelled", "時計の待機が取り消されました", "timer",
            ));
        }
        let now = match self.host_time(true) {
            Ok(now) => now,
            Err(message) => return self.allocate(clock_wait_failure(&message)),
        };
        let deadline = match (name, input) {
            ("std.time.sleep", input @ MirValue::Record(_)) => mir_timer_duration(input)
                .and_then(|duration| now.checked_add(duration.as_nanos() as i128)),
            ("std.time.sleep_until", MirValue::Constructor { name, args })
                if name == "@MonotonicDeadline" =>
            {
                match args.as_slice() {
                    [MirValue::Int(deadline)] => Some(*deadline),
                    _ => None,
                }
            }
            _ => None,
        };
        let Some(deadline) = deadline.filter(|deadline| {
            i64::try_from(deadline.div_euclid(1_000_000_000)).is_ok()
        }) else {
            return self.allocate(clock_wait_failure("時計の待機時間または期限が範囲外です"));
        };
        if deadline <= now {
            return self.allocate(adt("Ok", vec![MirValue::Unit]));
        }
        if let HostMode::Deterministic { unix_time_ns, .. } = &self.options.host {
            if unix_time_ns.checked_add(deadline - now)
                .is_none_or(|wall| i64::try_from(wall.div_euclid(1_000_000_000)).is_err())
            {
                return self.allocate(clock_wait_failure("仮想壁時計の範囲を超えました"));
            }
        }
        if self.scheduler.enabled {
            return Self::value_from_flow(Ok(Flow::Suspended(Suspension::new(
                SuspensionRequest::ClockWait { deadline, cancellation: cancellation.clone() },
            ))));
        }
        while self.scheduler_now() < deadline {
            self.advance_scheduler_clock(Some(deadline))?;
        }
        self.allocate(adt("Ok", vec![MirValue::Unit]))
    }
}

fn clock_wait_failure(message: &str) -> MirValue {
    let cause = MirValue::Record(BTreeMap::from([
        ("kind".into(), adt("RuntimeUnavailable", Vec::new())),
        ("message".into(), MirValue::String(message.into())),
        ("origin".into(), adt("Timer", Vec::new())),
        ("span".into(), adt("None", Vec::new())),
        ("metadata".into(), MirValue::Map(Vec::new())),
    ]));
    mir_async_error_with_causes("RuntimeUnavailable", message, "timer", vec![cause])
}
