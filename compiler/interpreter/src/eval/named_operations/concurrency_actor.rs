//! Actor operations. The shared entry point handles events and capability checks.
use super::super::*;
use crate::value::channel::{ChannelDirection, ChannelEndpoint};
use reml_contracts::channel_metrics::{valid_label, Measurement, MetricOptions};

impl Machine<'_> {
    pub(in crate::eval) fn call_concurrency_actor_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        match name {
            "std.concurrency.actor.create_channel" => match args.as_slice() {
                [MirValue::Int(capacity), MirValue::String(codec)] if *capacity > 0 => {
                    if codec != "identity" {
                        self.allocate(mir_async_error(
                            "CodecFailure",
                            "only the explicit identity codec is supported",
                            "channel",
                        ))
                    } else {
                        let endpoints =
                            self.open_channel(usize::try_from(*capacity).unwrap_or(usize::MAX));
                        self.allocate(adt("Ok", vec![endpoints]))
                    }
                }
                [MirValue::Int(_), _] => self.allocate(mir_async_error(
                    "InvalidConfiguration",
                    "channel capacity must be greater than zero and codec must be identity",
                    "channel",
                )),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "create_channel requires a positive capacity and Codec",
                )),
            },
            "std.concurrency.actor.send" => match args.as_slice() {
                [sender, message]
                    if ChannelEndpoint::from_value(sender, ChannelDirection::Sender).is_some() =>
                {
                    let sender = ChannelEndpoint::from_value(sender, ChannelDirection::Sender)
                        .expect("sender shape was checked");
                    let result = if sender.channel.closed.get() {
                        sender.channel.observations.borrow_mut().discarded(1);
                        mir_async_error("ChannelClosed", "channel is closed", "channel")
                    } else if sender.channel.queue.borrow().len() >= sender.channel.capacity {
                        sender.channel.observations.borrow_mut().discarded(1);
                        mir_async_error(
                            "Backpressure",
                            "channel send is pending because capacity is full",
                            "channel",
                        )
                    } else {
                        sender
                            .channel
                            .enqueue(message.clone(), self.scheduler_now());
                        adt("Ok", vec![MirValue::Unit])
                    };
                    self.allocate(result)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "channel send requires a DslSender and message",
                )),
            },
            "std.concurrency.actor.receive" => match args.as_slice() {
                [receiver]
                    if ChannelEndpoint::from_value(receiver, ChannelDirection::Receiver)
                        .is_some() =>
                {
                    let receiver = ChannelEndpoint::from_value(receiver, ChannelDirection::Receiver)
                        .expect("receiver shape was checked");
                    let now = self.scheduler_now();
                    let result = match receiver.channel.dequeue(now, now) {
                        Some(value) => adt("Ok", vec![value]),
                        None if receiver.channel.closed.get() => mir_async_error(
                            "ChannelClosed",
                            "channel is closed and empty",
                            "channel",
                        ),
                        None => mir_async_error(
                            "ChannelEmpty",
                            "channel receive is pending because the open channel is empty",
                            "channel",
                        ),
                    };
                    self.allocate(result)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "channel receive requires a DslReceiver",
                )),
            },
            "std.concurrency.actor.close_channel" => match args.as_slice() {
                [MirValue::ChannelEndpoint(sender)]
                    if sender.direction == ChannelDirection::Sender =>
                {
                    let output = if sender.channel.closed.replace(true) {
                        mir_async_error(
                            "InvalidChannelState",
                            "channel is already closed",
                            "channel",
                        )
                    } else {
                        adt("Ok", vec![MirValue::Unit])
                    };
                    self.allocate(output)
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "close_channel requires a DslSender",
                )),
            },
            "std.concurrency.actor.channel_metrics" => self.subscribe_channel_metrics(&args),
            "std.concurrency.actor.snapshot_channel_metrics" => {
                self.snapshot_channel_metrics(&args)
            }
            "std.concurrency.actor.in_memory_system" => match args.as_slice() {
                [] => {
                    self.next_actor_system_id = self.next_actor_system_id.saturating_add(1);
                    let system_id = self.next_actor_system_id;
                    self.actor_systems.insert(system_id);
                    self.allocate(adt("@ActorSystem", vec![MirValue::UInt(system_id as u128)]))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "in_memory_system takes no arguments",
                )),
            },
            "std.concurrency.actor.spawn_actor" => match args.as_slice() {
                [system, init, handler]
                    if mir_opaque_id(system, "@ActorSystem")
                        .is_some_and(|id| self.actor_systems.contains(&id))
                        && matches!(init, MirValue::Closure(_) | MirValue::String(_))
                        && matches!(handler, MirValue::Closure(_) | MirValue::String(_)) =>
                {
                    let state = self.invoke_callable(function, expr, init.clone(), Vec::new())?;
                    self.next_actor_id = self.next_actor_id.saturating_add(1);
                    let actor_id = self.next_actor_id;
                    self.actors.insert(
                        actor_id,
                        MirActorState {
                            state,
                            handler: handler.clone(),
                            stopped: false,
                            replies: Vec::new(),
                        },
                    );
                    self.allocate(adt(
                        "Ok",
                        vec![adt("@ActorRef", vec![MirValue::UInt(actor_id as u128)])],
                    ))
                }
                _ => self.allocate(mir_async_error(
                    "RuntimeUnavailable",
                    "actor system or callback is unavailable",
                    "actor",
                )),
            },
            "std.concurrency.actor.tell" => match args.as_slice() {
                [actor, message] if mir_opaque_id(actor, "@ActorRef").is_some() => {
                    let actor_id =
                        mir_opaque_id(actor, "@ActorRef").expect("actor ref shape was checked");
                    if !self
                        .actors
                        .get(&actor_id)
                        .is_some_and(|actor| !actor.stopped)
                    {
                        return self.allocate(mir_async_error(
                            "ActorStopped",
                            "actor is stopped",
                            "actor",
                        ));
                    }
                    self.queue_actor_handler(function, expr.id, actor_id, message.clone());
                    self.allocate(adt("Ok", vec![MirValue::Unit]))
                }
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "tell requires an ActorRef and message",
                )),
            },
            "std.concurrency.actor.reply" => match args.as_slice() {
                [MirValue::ActorReply(target), value] => self.allocate(MirValue::Bool(
                    target.reply(self.scheduler_now(), value.clone()),
                )),
                _ => Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "reply requires a ReplyTo and value",
                )),
            },
            "std.concurrency.actor.stop" => match args.as_slice() {
                [context] => match mir_opaque_id(context, "@ActorContext")
                    .and_then(|id| self.actor_contexts.get(&id).copied())
                {
                    Some(actor_id) => {
                        self.stop_actor(actor_id);
                        self.allocate(adt("Ok", vec![MirValue::Unit]))
                    }
                    None => self.allocate(mir_async_error(
                        "ActorStopped",
                        "actor context is unavailable",
                        "actor",
                    )),
                },
                _ => self.allocate(mir_async_error(
                    "ActorStopped",
                    "actor context is unavailable",
                    "actor",
                )),
            },
            "std.concurrency.actor.ask" | "std.concurrency.actor.ask_with" => {
                let (actor, message, decoder, duration) = match (name, args.as_slice()) {
                    ("std.concurrency.actor.ask", [actor, message, duration]) => (
                        actor.clone(),
                        message.clone(),
                        adt("None", Vec::new()),
                        duration.clone(),
                    ),
                    ("std.concurrency.actor.ask_with", [actor, message, decoder, duration]) => (
                        actor.clone(),
                        message.clone(),
                        adt("Some", vec![decoder.clone()]),
                        duration.clone(),
                    ),
                    _ => {
                        return Err(at_expr(
                            &self.program.functions[function].wire.name,
                            expr,
                            "execution.mir.type_contract_missing",
                            "actor ask arguments are invalid",
                        ));
                    }
                };
                let (Some(actor), Some(duration)) = (
                    mir_opaque_id(&actor, "@ActorRef"),
                    mir_timer_duration(&duration),
                ) else {
                    return Err(at_expr(
                        &self.program.functions[function].wire.name,
                        expr,
                        "execution.mir.type_contract_missing",
                        "actor ask requires an ActorRef and Duration",
                    ));
                };
                self.drive_actor_ask(function, expr, actor, message, decoder, duration)
            }
            _ => Err(at_expr(
                &self.program.functions[function].wire.name,
                expr,
                "execution.mir.operation_unresolved",
                format!("operation is unsupported: {name}"),
            )),
        }
    }

    fn subscribe_channel_metrics(&mut self, args: &[MirValue]) -> Result<MirValue, MirDiagnostic> {
        let [receiver, label, options] = args else {
            return self.allocate(mir_async_error(
                "InvalidConfiguration",
                "invalid channel metrics configuration",
                "channel",
            ));
        };
        let Some(options) =
            metric_options(options).filter(|_| label.as_str().is_some_and(valid_label))
        else {
            return self.allocate(mir_async_error(
                "InvalidConfiguration",
                "invalid channel metrics configuration",
                "channel",
            ));
        };
        let Some(receiver) = ChannelEndpoint::from_value(receiver, ChannelDirection::Receiver)
        else {
            return self.allocate(mir_async_error(
                "InvalidChannelState",
                "invalid channel receiver",
                "channel",
            ));
        };
        let subscription = receiver
            .channel
            .observations
            .borrow_mut()
            .subscribe(options, self.scheduler_now());
        let metrics = ChannelMetricsHandle {
            channel: Rc::downgrade(&receiver.channel),
            subscription,
        };
        self.allocate(adt(
            "Ok",
            vec![MirValue::ChannelMetricsHandle(Rc::new(metrics))],
        ))
    }

    fn snapshot_channel_metrics(&mut self, args: &[MirValue]) -> Result<MirValue, MirDiagnostic> {
        let [MirValue::ChannelMetricsHandle(metrics)] = args else {
            return self.allocate(mir_async_error(
                "InvalidChannelState",
                "invalid metrics handle",
                "channel",
            ));
        };
        let Some(channel) = metrics.channel.upgrade() else {
            return self.allocate(mir_async_error("ChannelClosed", "stale channel", "channel"));
        };
        let Ok(wall_clock) = self.host_time(false) else {
            return self.allocate(mir_async_error(
                "RuntimeUnavailable",
                "channel metrics clock is unavailable",
                "channel",
            ));
        };
        let wall_clock = Self::clock_result(wall_clock, false);
        let observed_at = adt_payload(&wall_clock, "Ok")
            .flatten()
            .expect("wall timestamp");
        let sample = metrics
            .subscription
            .lock()
            .unwrap()
            .snapshot(self.scheduler_now());
        let depth = channel.queue.borrow().len() as i128;
        let sample = MirValue::Record(BTreeMap::from([
            ("queue_depth".into(), MirValue::Int(depth)),
            (
                "dropped_messages".into(),
                measurement(sample.dropped, |count| MirValue::Int(count.into())),
            ),
            (
                "producer_latency_p95".into(),
                measurement(sample.producer_latency_ns, duration),
            ),
            (
                "consumer_latency_p95".into(),
                measurement(sample.consumer_latency_ns, duration),
            ),
            (
                "throughput_per_sec".into(),
                measurement(sample.throughput, MirValue::Float),
            ),
            ("observed_at".into(), observed_at),
        ]));
        self.allocate(adt("Ok", vec![sample]))
    }

    pub(in crate::eval) fn drive_actor_ask(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        actor_id: u64,
        builder: MirValue,
        decoder: MirValue,
        duration: Duration,
    ) -> Result<MirValue, MirDiagnostic> {
        let now = self.scheduler_now();
        let deadline = now.saturating_add(duration.as_nanos() as i128);
        let Some(actor) = self
            .actors
            .get_mut(&actor_id)
            .filter(|actor| !actor.stopped)
        else {
            return self.allocate(mir_async_error("ActorStopped", "actor is stopped", "actor"));
        };
        let reply = Rc::new(ActorReply::new(deadline));
        actor.replies.retain(|slot| {
            slot.upgrade()
                .is_some_and(|slot| now < slot.deadline && !slot.is_ready())
        });
        actor.replies.push(Rc::downgrade(&reply));

        let built = self.invoke_callable(
            function,
            expr,
            builder,
            vec![MirValue::ActorReply(reply.clone())],
        );
        let expression = expr.id;
        let flow = self.after_value(built.map(Flow::Continue), move |machine, message| {
            if machine
                .actors
                .get(&actor_id)
                .is_some_and(|actor| !actor.stopped)
            {
                machine.queue_actor_handler(function, expression, actor_id, message);
            }
            let waiting = Suspension::new(SuspensionRequest::ActorReply(reply));
            machine.after_value(Ok(Flow::Suspended(waiting)), move |machine, result| {
                if let (Some(Some(value)), Some(Some(decoder))) =
                    (adt_payload(&result, "Ok"), adt_payload(&decoder, "Some"))
                {
                    let expr = machine.expr(function, expression)?.clone();
                    return machine
                        .invoke_callable(function, &expr, decoder, vec![value])
                        .map(Flow::Continue);
                }
                Ok(Flow::Continue(result))
            })
        });
        Self::value_from_flow(flow)
    }

    fn queue_actor_handler(
        &mut self,
        function: usize,
        expression: usize,
        actor_id: u64,
        message: MirValue,
    ) {
        self.admit_actor_handler(
            function,
            expression,
            adt(
                "@Task.ActorHandler",
                vec![MirValue::UInt(actor_id as u128), message],
            ),
        );
    }

    pub(in crate::eval) fn drive_actor_handler(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        actor_id: u64,
        message: MirValue,
    ) -> Result<MirValue, MirDiagnostic> {
        self.next_actor_context_id = self.next_actor_context_id.saturating_add(1);
        let context_id = self.next_actor_context_id;
        self.actor_contexts.insert(context_id, actor_id);
        let actor = &self.actors[&actor_id];
        let handler = self.invoke_callable(
            function,
            expr,
            actor.handler.clone(),
            vec![
                message,
                actor.state.clone(),
                adt("@ActorContext", vec![MirValue::UInt(context_id as u128)]),
            ],
        );
        let flow = self.after_evaluation(handler.map(Flow::Continue), move |machine, result| {
            machine.actor_contexts.remove(&context_id);
            if matches!(&result, Err(_) | Ok(Flow::Panic(_))) {
                machine.stop_actor(actor_id);
            }
            result
        });
        Self::value_from_flow(flow)
    }

    fn stop_actor(&mut self, actor_id: u64) {
        let now = self.scheduler_now();
        if let Some(actor) = self.actors.get_mut(&actor_id) {
            actor.stopped = true;
            for reply in actor.replies.drain(..).filter_map(|reply| reply.upgrade()) {
                reply.stop(now);
            }
        }
    }
}

fn metric_options(value: &MirValue) -> Option<MetricOptions> {
    let MirValue::Record(fields) = value else {
        return None;
    };
    if fields.len() != 4 {
        return None;
    }
    let bool_field = |name| match fields.get(name) {
        Some(MirValue::Bool(value)) => Some(*value),
        _ => None,
    };
    Some(MetricOptions {
        dropped: bool_field("collect_dropped_messages")?,
        producer_latency: bool_field("collect_producer_latency")?,
        consumer_latency: bool_field("collect_consumer_latency")?,
        throughput: bool_field("collect_throughput")?,
    })
}

fn measurement<T>(value: Measurement<T>, lower: impl FnOnce(T) -> MirValue) -> MirValue {
    match value {
        Measurement::Measured(value) => adt("Measurement::Measured", vec![lower(value)]),
        Measurement::Disabled => adt("Measurement::Disabled", Vec::new()),
        Measurement::NoSamples => adt("Measurement::NoSamples", Vec::new()),
    }
}

fn duration(nanos: u128) -> MirValue {
    MirValue::Record(BTreeMap::from([
        (
            "seconds".into(),
            MirValue::Int((nanos / 1_000_000_000) as i128),
        ),
        (
            "nanos".into(),
            MirValue::Int((nanos % 1_000_000_000) as i128),
        ),
    ]))
}
