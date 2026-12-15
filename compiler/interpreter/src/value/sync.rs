//! MIR の同期資源と取得済み権限の寿命を管理する。
use crate::MirValue;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
};

#[derive(Clone, Debug)]
pub struct SyncResource(Rc<Resource>);

#[derive(Debug)]
struct Resource {
    state: Cell<State>,
    waiting: RefCell<VecDeque<Weak<Request>>>,
    _initial_value: MirValue,
}

#[derive(Clone, Debug)]
pub(crate) struct SyncRequest(Rc<Request>);

#[derive(Debug)]
struct Request {
    resource: SyncResource,
    claim: Claim,
    pending: Cell<bool>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum State {
    Mutex(bool),
    RwLock { readers: usize, writer: bool },
    Semaphore(usize),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Claim {
    Mutex,
    Read,
    Write,
    Permits(usize),
}

impl SyncResource {
    pub(crate) fn new(state: State, initial_value: MirValue) -> Self {
        Self(Rc::new(Resource {
            state: Cell::new(state),
            waiting: RefCell::new(VecDeque::new()),
            _initial_value: initial_value,
        }))
    }

    pub(crate) fn kind(&self) -> &'static str {
        match self.0.state.get() {
            State::Mutex(_) => "Mutex",
            State::RwLock { .. } => "RwLock",
            State::Semaphore(_) => "Semaphore",
        }
    }

    pub(crate) fn try_claim(&self, claim: Claim) -> Result<Option<SyncGuard>, ()> {
        let next = self.available_state(claim)?;
        if self.queue_head().is_some() {
            return Ok(None);
        }
        Ok(next.map(|state| self.acquire(claim, state)))
    }

    pub(crate) fn enqueue(&self, claim: Claim) -> SyncRequest {
        let request = Rc::new(Request {
            resource: self.clone(),
            claim,
            pending: Cell::new(true),
        });
        self.0
            .waiting
            .borrow_mut()
            .push_back(Rc::downgrade(&request));
        SyncRequest(request)
    }

    fn queue_head(&self) -> Option<Rc<Request>> {
        let mut waiting = self.0.waiting.borrow_mut();
        while let Some(entry) = waiting.front() {
            if let Some(request) = entry.upgrade().filter(|request| request.pending.get()) {
                return Some(request);
            }
            waiting.pop_front();
        }
        None
    }

    fn available_state(&self, claim: Claim) -> Result<Option<State>, ()> {
        let state = match (self.0.state.get(), claim) {
            (State::Mutex(false), Claim::Mutex) => State::Mutex(true),
            (
                State::RwLock {
                    readers,
                    writer: false,
                },
                Claim::Read,
            ) => State::RwLock {
                readers: readers.checked_add(1).ok_or(())?,
                writer: false,
            },
            (
                State::RwLock {
                    readers: 0,
                    writer: false,
                },
                Claim::Write,
            ) => State::RwLock {
                readers: 0,
                writer: true,
            },
            (State::Semaphore(available), Claim::Permits(count)) if available >= count => {
                State::Semaphore(available - count)
            }
            (State::Mutex(_), Claim::Mutex)
            | (State::RwLock { .. }, Claim::Read | Claim::Write)
            | (State::Semaphore(_), Claim::Permits(_)) => return Ok(None),
            _ => return Err(()),
        };
        Ok(Some(state))
    }

    fn acquire(&self, claim: Claim, state: State) -> SyncGuard {
        self.0.state.set(state);
        SyncGuard(GuardRef::Owned(Rc::new(Lease {
            resource: self.clone(),
            claim,
        })))
    }
}

impl SyncRequest {
    pub(crate) fn is_ready(&self) -> bool {
        self.0
            .resource
            .queue_head()
            .is_some_and(|head| Rc::ptr_eq(&head, &self.0))
            && self
                .0
                .resource
                .available_state(self.0.claim)
                .is_ok_and(|state| state.is_some())
    }

    pub(crate) fn claim(&self) -> Option<SyncGuard> {
        if !self.is_ready() {
            return None;
        }
        let state = self.0.resource.available_state(self.0.claim).ok()??;
        self.cancel();
        Some(self.0.resource.acquire(self.0.claim, state))
    }

    pub(crate) fn cancel(&self) {
        self.0.pending.set(false);
        self.0
            .resource
            .0
            .waiting
            .borrow_mut()
            .retain(|entry| entry.upgrade().is_some_and(|request| request.pending.get()));
    }
}

impl PartialEq for SyncResource {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Debug)]
pub struct SyncGuard(GuardRef);

#[derive(Clone, Debug)]
enum GuardRef {
    Owned(Rc<Lease>),
    Borrowed(Weak<Lease>),
}

impl SyncGuard {
    pub(crate) fn is_owned(&self) -> bool {
        matches!(self.0, GuardRef::Owned(_))
    }

    pub(crate) fn borrow(&self) -> SyncGuard {
        match &self.0 {
            GuardRef::Owned(lease) => SyncGuard(GuardRef::Borrowed(Rc::downgrade(lease))),
            GuardRef::Borrowed(_) => self.clone(),
        }
    }

    fn as_ptr(&self) -> *const Lease {
        match &self.0 {
            GuardRef::Owned(lease) => Rc::as_ptr(lease),
            GuardRef::Borrowed(lease) => lease.as_ptr(),
        }
    }
}

impl PartialEq for SyncGuard {
    fn eq(&self, other: &Self) -> bool {
        self.as_ptr() == other.as_ptr()
    }
}

#[derive(Debug)]
struct Lease {
    resource: SyncResource,
    claim: Claim,
}

impl Drop for Lease {
    fn drop(&mut self) {
        let state = &self.resource.0.state;
        state.set(match (state.get(), self.claim) {
            (State::Mutex(true), Claim::Mutex) => State::Mutex(false),
            (
                State::RwLock {
                    readers,
                    writer: false,
                },
                Claim::Read,
            ) => State::RwLock {
                readers: readers - 1,
                writer: false,
            },
            (
                State::RwLock {
                    readers: 0,
                    writer: true,
                },
                Claim::Write,
            ) => State::RwLock {
                readers: 0,
                writer: false,
            },
            (State::Semaphore(available), Claim::Permits(count)) => {
                State::Semaphore(available + count)
            }
            _ => unreachable!("取得済みの同期資源は対応する状態を持つ"),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn borrowed_guard_does_not_extend_the_scope_of_the_lock() {
        let mutex = SyncResource::new(State::Mutex(false), MirValue::Int(7));
        let owner = mutex.try_claim(Claim::Mutex).unwrap().unwrap();
        let borrowed = owner.borrow();
        assert!(mutex.try_claim(Claim::Mutex).unwrap().is_none());
        assert!(!borrowed.is_owned());
        drop(owner);
        assert!(mutex.try_claim(Claim::Mutex).unwrap().is_some());
        drop(borrowed);
    }

    #[test]
    fn cancelling_the_first_request_makes_the_next_request_eligible() {
        let semaphore = SyncResource::new(State::Semaphore(1), MirValue::Unit);
        let large = semaphore.enqueue(Claim::Permits(2));
        let small = semaphore.enqueue(Claim::Permits(1));
        assert!(!large.is_ready());
        assert!(!small.is_ready());
        assert!(semaphore.try_claim(Claim::Permits(1)).unwrap().is_none());
        large.cancel();
        assert!(small.claim().is_some());
    }
}
