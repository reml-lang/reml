use crate::{MirValue, Rc, RefCell};
use std::{cell::Cell, collections::VecDeque, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ChannelDirection {
    Sender,
    Receiver,
}

pub(crate) struct Channel {
    pub(crate) capacity: usize,
    pub(crate) queue: RefCell<VecDeque<MirValue>>,
    pub(crate) closed: Cell<bool>,
}

impl Channel {
    pub(crate) fn enqueue(&self, value: MirValue) {
        self.queue.borrow_mut().push_back(value);
    }

    pub(crate) fn dequeue(&self) -> Option<MirValue> {
        self.queue.borrow_mut().pop_front()
    }
}

pub struct ChannelEndpoint {
    pub(crate) channel: Rc<Channel>,
    pub(crate) direction: ChannelDirection,
}

impl ChannelEndpoint {
    pub(crate) fn pair(capacity: usize) -> (Rc<Self>, Rc<Self>) {
        let channel = Rc::new(Channel {
            capacity,
            queue: RefCell::new(VecDeque::new()),
            closed: Cell::new(false),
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
            self.channel.queue.borrow_mut().clear();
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
