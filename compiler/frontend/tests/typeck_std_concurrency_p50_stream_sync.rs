use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn typecheck(source: &str) -> Vec<String> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
        .violations
        .into_iter()
        .map(|violation| format!("{}:{}", violation.code, violation.message))
        .collect()
}

#[test]
fn eight_stream_and_sync_bindings_typecheck() {
    let violations = typecheck(
        r#"
use std.concurrency.stream as Stream
use std.concurrency.sync as Sync

fn stream_ops(
  stream: AsyncStream<Int>,
  sender: Sender<Int>,
  cancellation: Cancellation,
) -> Result<(), StreamError> {
  let _: Result<Option<Int>, StreamError> = Stream.next(stream, cancellation)
  Stream.pipe(stream, sender, cancellation)
}

fn acquire(semaphore: Semaphore, deadline: Option<Deadline>) -> Result<Permit, LockError> {
  Sync.acquire(semaphore, 1, deadline)
}

fn barrier() -> Barrier {
  Sync.barrier(2)
}

fn mutex_ops(mutex: Mutex<Int>, deadline: Option<Deadline>) -> Result<MutexGuard<Int>, LockError> {
  Sync.lock(mutex, deadline)
}

fn make_mutex(value: Int) -> Mutex<Int> {
  Sync.mutex(value)
}

fn make_once(init: fn() -> Int) -> Once<Int> {
  Sync.once(init)
}

fn read(lock: RwLock<Int>, deadline: Option<Deadline>) -> Result<ReadGuard<Int>, LockError> {
  Sync.read(lock, deadline)
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn sync_operations_reject_the_wrong_permit_count_type() {
    let violations = typecheck(
        r#"
use std.concurrency.sync as Sync

fn wrong(semaphore: Semaphore, deadline: Option<Deadline>) -> Result<Permit, LockError> {
  Sync.acquire(semaphore, true, deadline)
}
"#,
    );
    assert!(!violations.is_empty());
}
