//! Thread-local audit metadata queue shared by text processing and collectors.

use serde_json::{Map, Value};
use std::{cell::RefCell, collections::VecDeque};

thread_local! {
    static TEXT_AUDIT_METADATA: RefCell<VecDeque<Map<String, Value>>> =
        const { RefCell::new(VecDeque::new()) };
}

pub fn push(metadata: Map<String, Value>) {
    TEXT_AUDIT_METADATA.with(|slot| slot.borrow_mut().push_back(metadata));
}

pub fn take() -> Option<Map<String, Value>> {
    TEXT_AUDIT_METADATA.with(|slot| {
        let mut queue = slot.borrow_mut();
        if queue.is_empty() {
            return None;
        }
        let mut merged = Map::new();
        while let Some(payload) = queue.pop_front() {
            merged.extend(payload);
        }
        Some(merged)
    })
}

pub fn drain() {
    TEXT_AUDIT_METADATA.with(|slot| slot.borrow_mut().clear());
}
