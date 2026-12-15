use crate::{MirValue, Rc, RefCell};
use reml_contracts::channel_metrics::{ChannelObservations, Subscription};
use std::{cell::Cell, collections::VecDeque, fmt, rc::Weak};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChannelDirection {
    Sender,
    Receiver,
}

pub(crate) struct Channel {
    pub(crate) capacity: usize,
    pub(crate) queue: RefCell<VecDeque<MirValue>>,
    pub(crate) closed: Cell<bool>,
    pub(crate) observations: RefCell<ChannelObservations>,
}

impl Channel {
    pub(crate) fn enqueue(&self, value: MirValue, now: i128) {
        self.queue.borrow_mut().push_back(value);
        self.observations.borrow_mut().sent(Some(now), Some(now));
    }

    pub(crate) fn dequeue(&self, started: i128, now: i128) -> Option<MirValue> {
        let value = self.queue.borrow_mut().pop_front()?;
        self.observations
            .borrow_mut()
            .received(Some(started), Some(now));
        Some(value)
    }
}

pub struct ChannelMetricsHandle {
    pub(crate) channel: Weak<Channel>,
    pub(crate) subscription: Subscription,
}

impl fmt::Debug for ChannelMetricsHandle {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ChannelMetricsHandle")
    }
}

impl PartialEq for ChannelMetricsHandle {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

pub struct ChannelEndpoint {
    pub(crate) channel: Rc<Channel>,
    pub(crate) direction: ChannelDirection,
}

impl ChannelEndpoint {
    pub(crate) fn from_value(value: &MirValue, direction: ChannelDirection) -> Option<&Rc<Self>> {
        match value {
            MirValue::ChannelEndpoint(endpoint) if endpoint.direction == direction => {
                Some(endpoint)
            }
            _ => None,
        }
    }

    pub(crate) fn pair(capacity: usize) -> (Rc<Self>, Rc<Self>) {
        let channel = Rc::new(Channel {
            capacity,
            queue: RefCell::new(VecDeque::new()),
            closed: Cell::new(false),
            observations: RefCell::default(),
        });
        let sender = Rc::new(Self {
            channel: channel.clone(),
            direction: ChannelDirection::Sender,
        });
        let receiver = Rc::new(Self {
            channel,
            direction: ChannelDirection::Receiver,
        });
        (sender, receiver)
    }

    pub(crate) fn name(&self) -> &'static str {
        match self.direction {
            ChannelDirection::Sender => "Sender",
            ChannelDirection::Receiver => "Receiver",
        }
    }
}

impl Drop for ChannelEndpoint {
    fn drop(&mut self) {
        self.channel.closed.set(true);
        if self.direction == ChannelDirection::Receiver {
            let discarded = std::mem::take(&mut *self.channel.queue.borrow_mut());
            self.channel
                .observations
                .borrow_mut()
                .discarded(discarded.len());
        }
    }
}

impl fmt::Debug for ChannelEndpoint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

impl PartialEq for ChannelEndpoint {
    fn eq(&self, other: &Self) -> bool {
        self.direction == other.direction && Rc::ptr_eq(&self.channel, &other.channel)
    }
}
