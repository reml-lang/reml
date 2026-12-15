//! Concurrent stream operations. The shared entry point handles events and capability checks.
use super::super::*;

impl Machine<'_> {
    pub(in crate::eval) fn call_concurrency_stream_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.concurrency.stream.from_iter" => match args.as_slice() {
                [MirValue::Array(values)] => {
                    self.next_stream_id = self.next_stream_id.saturating_add(1);
                    let stream_id = self.next_stream_id;
                    self.streams.insert(
                        stream_id,
                        MirStreamState {
                            source: values.clone().into(),
                            buffer: VecDeque::new(),
                            policy: MirStreamPolicy::Block,
                            dropped: 0,
                            max_buffered: 0,
                            closed: false,
                            memory_limit_bytes: Ok(None),
                        },
                    );
                    self.allocate(adt("@AsyncStream", vec![MirValue::UInt(stream_id as u128)]))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.from_iter requires a List",
                )),
            },
            "std.concurrency.stream.with_plan" => match args.as_slice() {
                [stream, MirValue::Record(plan)]
                    if mir_opaque_id(stream, "@AsyncStream").is_some() =>
                {
                    let stream_id =
                        mir_opaque_id(stream, "@AsyncStream").expect("stream shape was checked");
                    let policy = plan.get("backpressure").and_then(mir_stream_policy);
                    let Some(state) = self.streams.get_mut(&stream_id) else {
                        return self.allocate(mir_async_error(
                            "InvalidStreamState",
                            "stream handle is unknown",
                            "stream",
                        ));
                    };
                    if let Some(policy) = policy {
                        state.policy = policy;
                    }
                    self.allocate(stream.clone())
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.with_plan requires an AsyncStream and ExecutionPlan",
                )),
            },
            "std.concurrency.stream.with_resource_limits" => match args.as_slice() {
                [stream, MirValue::Record(limits)]
                    if mir_opaque_id(stream, "@AsyncStream").is_some() =>
                {
                    let stream_id =
                        mir_opaque_id(stream, "@AsyncStream").expect("stream shape was checked");
                    let memory_limit = limits.get("memory").ok_or_else(|| {
                        at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "resource limit set requires memory",
                        )
                    })?;
                    let memory_limit = super::concurrency_resource::stream_memory_limit(
                        memory_limit,
                        self.options.resource_baselines.memory,
                    );
                    let Some(state) = self.streams.get_mut(&stream_id) else {
                        return self.allocate(mir_async_error(
                            "InvalidStreamState",
                            "stream handle is unknown",
                            "stream",
                        ));
                    };
                    state.memory_limit_bytes = memory_limit;
                    self.allocate(stream.clone())
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.with_resource_limits requires an AsyncStream and ResourceLimitSet",
                )),
            },
            "std.concurrency.stream.request" | "std.concurrency.stream.prefetch" => {
                match (name, args.as_slice()) {
                    (
                        "std.concurrency.stream.request",
                        [stream, MirValue::Int(demand), MirValue::Int(capacity)],
                    ) if mir_opaque_id(stream, "@AsyncStream").is_some() => {
                        let stream_id = mir_opaque_id(stream, "@AsyncStream")
                            .expect("stream shape was checked");
                        self.finite_stream_batch(stream_id, *capacity, Some(*demand))
                    }
                    ("std.concurrency.stream.prefetch", [stream, MirValue::Int(capacity)])
                        if mir_opaque_id(stream, "@AsyncStream").is_some() =>
                    {
                        let stream_id = mir_opaque_id(stream, "@AsyncStream")
                            .expect("stream shape was checked");
                        self.finite_stream_batch(stream_id, *capacity, None)
                    }
                    _ => Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        if name == "std.concurrency.stream.request" {
                            "stream.request requires an AsyncStream, demand, and capacity"
                        } else {
                            "stream.prefetch requires an AsyncStream and capacity"
                        },
                    )),
                }
            }
            "std.concurrency.stream.close" => match args.as_slice() {
                [stream] if mir_opaque_id(stream, "@AsyncStream").is_some() => {
                    let stream_id =
                        mir_opaque_id(stream, "@AsyncStream").expect("stream shape was checked");
                    let output = match self.streams.get_mut(&stream_id) {
                        Some(state) if !state.closed => {
                            state.source.clear();
                            state.buffer.clear();
                            state.closed = true;
                            adt("Ok", vec![MirValue::Unit])
                        }
                        Some(_) => mir_async_error(
                            "InvalidStreamState",
                            "stream is already closed",
                            "stream",
                        ),
                        None => mir_async_error(
                            "InvalidStreamState",
                            "stream handle is unknown",
                            "stream",
                        ),
                    };
                    self.allocate(output)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "stream.close requires an AsyncStream",
                )),
            },
            "std.concurrency.stream.stream_batch.items"
            | "std.concurrency.stream.stream_batch.dropped"
            | "std.concurrency.stream.stream_batch.pending"
            | "std.concurrency.stream.stream_batch.completed"
            | "std.concurrency.stream.stream_batch.max_buffered"
            | "std.concurrency.stream.StreamBatch.items"
            | "std.concurrency.stream.StreamBatch.dropped"
            | "std.concurrency.stream.StreamBatch.pending"
            | "std.concurrency.stream.StreamBatch.completed"
            | "std.concurrency.stream.StreamBatch.max_buffered" => match args.as_slice() {
                [MirValue::Record(batch)] => {
                    let field = name.rsplit('.').next().expect("operation has a member");
                    batch
                        .get(field)
                        .cloned()
                        .ok_or_else(|| {
                            at_expr(
                                &self.program.functions[function].wire.name,
                                expr,
                                "execution.mir.type_contract_missing",
                                format!("stream batch field is missing: {field}"),
                            )
                        })
                        .and_then(|value| self.allocate(value))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "StreamBatch accessor requires a batch",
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

    fn finite_stream_batch(
        &mut self,
        stream_id: u64,
        capacity: i128,
        demand: Option<i128>,
    ) -> Result<MirValue, MirDiagnostic> {
        if capacity <= 0 || demand.is_some_and(|demand| demand < 0) {
            return self.allocate(mir_async_error(
                "Backpressure",
                "stream demand must be non-negative and capacity positive",
                "stream",
            ));
        }
        let Some(state) = self.streams.get_mut(&stream_id) else {
            return self.allocate(mir_async_error(
                "InvalidStreamState",
                "stream handle is unknown",
                "stream",
            ));
        };
        if state.closed {
            return self.allocate(mir_async_error(
                "InvalidStreamState",
                "stream is closed",
                "stream",
            ));
        }
        let memory_limit = match &state.memory_limit_bytes {
            Ok(bytes) => *bytes,
            Err(error) => {
                let name = error.name();
                return self.allocate(mir_async_error("InvalidConfiguration", name, "stream"));
            }
        };

        // 需要0は状態照会、需要の指定がない場合は明示的な先読み。
        if demand != Some(0) {
            let capacity = usize::try_from(capacity).unwrap_or(usize::MAX);
            if let Err(error) = fill_finite_stream(state, capacity, memory_limit) {
                return self.allocate(error);
            }
        }
        let items = match demand {
            Some(demand) if demand > 0 => {
                let demand = usize::try_from(demand).unwrap_or(usize::MAX);
                let take = demand.min(state.buffer.len());
                state.buffer.drain(..take).collect()
            }
            _ => Vec::new(),
        };
        let pending = state.source.len().saturating_add(state.buffer.len());
        let batch = MirValue::Record(BTreeMap::from([
            ("items".into(), MirValue::Array(items)),
            ("dropped".into(), MirValue::Int(state.dropped as i128)),
            ("pending".into(), MirValue::Int(pending as i128)),
            ("completed".into(), MirValue::Bool(pending == 0)),
            (
                "max_buffered".into(),
                MirValue::Int(state.max_buffered as i128),
            ),
        ]));
        self.allocate(adt("Ok", vec![batch]))
    }
}

fn fill_finite_stream(
    state: &mut MirStreamState,
    capacity: usize,
    memory_limit: Option<u64>,
) -> Result<(), MirValue> {
    while let Some(value) = state.source.pop_front() {
        if state.buffer.len() >= capacity {
            match state.policy {
                MirStreamPolicy::Block => {
                    state.source.push_front(value);
                    break;
                }
                MirStreamPolicy::DropNewest => {
                    state.dropped = state.dropped.saturating_add(1);
                    continue;
                }
                MirStreamPolicy::DropOldest => {
                    state.buffer.pop_front();
                    state.dropped = state.dropped.saturating_add(1);
                }
            }
        }
        if let Some(limit) = memory_limit {
            let bytes = state
                .buffer
                .iter()
                .fold(value.display().len(), |total, item| {
                    total.saturating_add(item.display().len())
                });
            if bytes as u64 > limit {
                state.source.push_front(value);
                return Err(mir_async_error(
                    "ResourceLimitExceeded",
                    "stream memory limit exceeded",
                    "stream",
                ));
            }
        }
        state.buffer.push_back(value);
        state.max_buffered = state.max_buffered.max(state.buffer.len());
    }
    Ok(())
}
