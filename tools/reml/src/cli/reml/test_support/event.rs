//! Sequence/typed event, byte serialization/budget and stdout write retain their original order.
use super::super::{fail, TestEventKind};
use reml_contracts::testing::{TestEventV2, TEST_EVENT_V2_SCHEMA};
use std::io::{self, Write};

pub(in super::super) struct Identity<'a> {
    pub(in super::super) run_id: &'a str,
    pub(in super::super) engine: &'a str,
    pub(in super::super) profile: &'a str,
    pub(in super::super) target: &'a str,
}

pub(in super::super) fn emit_test_event(
    identity: &Identity<'_>,
    sequence: &mut u64,
    event: TestEventKind,
    test_id: Option<String>,
    attempt: u32,
    payload: serde_json::Value,
) {
    *sequence += 1;
    let event = TestEventV2 {
        schema: TEST_EVENT_V2_SCHEMA.to_string(),
        run_id: identity.run_id.to_string(),
        sequence: *sequence,
        event,
        test_id,
        attempt,
        engine: identity.engine.to_string(),
        profile: identity.profile.to_string(),
        target: identity.target.to_string(),
        payload,
    };
    let bytes = encode(&event);
    write(&bytes);
}

fn encode(event: &TestEventV2) -> Vec<u8> {
    const MAX_EVENT_BYTES: usize = 2 * 1024 * 1024;
    let bytes = serde_json::to_vec(event).unwrap_or_else(|_| {
        fail("test.execution.infrastructure_failure: event serialization failed".into())
    });
    if bytes.len() > MAX_EVENT_BYTES {
        fail("test.execution.infrastructure_failure: event payload exceeded 2 MiB".into());
    }
    bytes
}

fn write(bytes: &[u8]) {
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    if lock
        .write_all(bytes)
        .and_then(|()| lock.write_all(b"\n"))
        .and_then(|()| lock.flush())
        .is_err()
    {
        fail("test.execution.infrastructure_failure: event consumer disconnected".into());
    }
}
