//! 標準チャネルの受信、終端とキューの所有。
use super::super::*;
use crate::value::channel::{ChannelDirection, ChannelEndpoint};

impl Machine<'_> {
    pub(in crate::eval) fn open_channel(&mut self, capacity: usize) -> MirValue {
        let (sender, receiver) = ChannelEndpoint::pair(capacity);
        if self.channel_owners.len() == self.channel_owners.capacity() {
            self.channel_owners
                .retain(|channel| channel.strong_count() != 0);
        }
        self.channel_owners.push(Rc::downgrade(&sender.channel));
        MirValue::Tuple(vec![
            MirValue::ChannelEndpoint(sender),
            MirValue::ChannelEndpoint(receiver),
        ])
    }

    pub(in crate::eval) fn call_concurrency_channel_operation(
        &mut self,
        function: usize,
        expr: &MirWireExpr,
        name: &str,
        args: Vec<MirValue>,
    ) -> Result<MirValue, MirDiagnostic> {
        let output = match (name, args.as_slice()) {
            ("std.concurrency.channel.bounded", [MirValue::Int(capacity)]) if *capacity > 0 => {
                self.open_channel(usize::try_from(*capacity).unwrap_or(usize::MAX))
            }
            ("std.concurrency.channel.capacity", [MirValue::ChannelEndpoint(sender)])
                if sender.direction == ChannelDirection::Sender =>
            {
                MirValue::Int(sender.channel.capacity as i128)
            }
            ("std.concurrency.channel.close", [MirValue::ChannelEndpoint(sender)])
                if sender.direction == ChannelDirection::Sender =>
            {
                sender.channel.closed.set(true);
                MirValue::Unit
            }
            ("std.concurrency.channel.is_closed", [MirValue::ChannelEndpoint(receiver)])
                if receiver.direction == ChannelDirection::Receiver =>
            {
                MirValue::Bool(receiver.channel.closed.get())
            }
            (
                "std.concurrency.channel.receive",
                [MirValue::ChannelEndpoint(receiver), MirValue::TaskCancellation(cancellation)],
            ) if receiver.direction == ChannelDirection::Receiver => {
                let started = self.scheduler_now();
                if !Self::channel_receive_is_ready(receiver, cancellation) {
                    return Self::value_from_flow(Ok(Flow::Suspended(Suspension::new(
                        SuspensionRequest::ChannelReceive {
                            receiver: receiver.clone(),
                            cancellation: cancellation.clone(),
                            started,
                        },
                    ))));
                }
                return self.finish_channel_receive(receiver, cancellation, started);
            }
            ("std.concurrency.channel.try_receive", [MirValue::ChannelEndpoint(receiver)])
                if receiver.direction == ChannelDirection::Receiver =>
            {
                let channel = &receiver.channel;
                let now = self.scheduler_now();
                let state = match channel.dequeue(now, now) {
                    Some(item) => adt("TryReceiveState::Item", vec![item]),
                    None if channel.closed.get() => adt("TryReceiveState::Closed", Vec::new()),
                    None => adt("TryReceiveState::Pending", Vec::new()),
                };
                adt("Ok", vec![state])
            }
            (
                "std.concurrency.channel.send",
                [MirValue::ChannelEndpoint(sender), value, MirValue::TaskCancellation(cancellation)],
            ) if sender.direction == ChannelDirection::Sender => {
                if cancellation.get() {
                    channel_send_error("Cancelled", "チャネル送信を取り消しました", value.clone())
                } else {
                    try_channel_send(sender, value.clone(), self.scheduler_now())
                }
            }
            ("std.concurrency.channel.try_send", [MirValue::ChannelEndpoint(sender), value])
                if sender.direction == ChannelDirection::Sender =>
            {
                try_channel_send(sender, value.clone(), self.scheduler_now())
            }
            _ => {
                return Err(at_expr(
                    &self.program.functions[function].wire.name,
                    expr,
                    "execution.mir.type_contract_missing",
                    "チャネル操作の引数が無効です",
                ))
            }
        };
        self.allocate(output)
    }

    pub(in crate::eval) fn channel_receive_is_ready(
        receiver: &ChannelEndpoint,
        cancellation: &Cell<bool>,
    ) -> bool {
        cancellation.get()
            || receiver.channel.closed.get()
            || !receiver.channel.queue.borrow().is_empty()
    }

    pub(in crate::eval) fn finish_channel_receive(
        &mut self,
        receiver: &ChannelEndpoint,
        cancellation: &Cell<bool>,
        started: i128,
    ) -> Result<MirValue, MirDiagnostic> {
        if cancellation.get() {
            return self.allocate(mir_async_error(
                "Cancelled",
                "チャネル受信を取り消しました",
                "channel",
            ));
        }
        let option = match receiver.channel.dequeue(started, self.scheduler_now()) {
            Some(item) => adt("Some", vec![item]),
            None => adt("None", Vec::new()),
        };
        self.allocate(adt("Ok", vec![option]))
    }
}

fn try_channel_send(sender: &ChannelEndpoint, value: MirValue, now: i128) -> MirValue {
    let channel = &sender.channel;
    if channel.closed.get() {
        channel_send_error("ChannelClosed", "チャネルは閉じています", value)
    } else if channel.queue.borrow().len() >= channel.capacity {
        channel_send_error("Backpressure", "チャネルは満杯です", value)
    } else {
        channel.enqueue(value, now);
        adt("Ok", vec![MirValue::Unit])
    }
}

fn channel_send_error(kind: &str, message: &str, value: MirValue) -> MirValue {
    let error = mir_async_error(kind, message, "channel");
    let Some(Some(error)) = adt_payload(&error, "Err") else {
        unreachable!("AsyncError is returned as Err");
    };
    adt(
        "Err",
        vec![MirValue::Record(BTreeMap::from([
            ("error".into(), error),
            ("value".into(), value),
        ]))],
    )
}
