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
fn eight_sync_and_task_bindings_typecheck() {
    let violations = typecheck(
        r#"
use std.concurrency.sync as Sync
use std.concurrency.task as Task

fn sync_ops(
  barrier: Barrier,
  lock: RwLock<int>,
  deadline: Option<Deadline>,
) -> Result<WriteGuard<int>, LockError> {
  let _: RwLock<int> = Sync.rw_lock(42)
  let _: Result<Semaphore, LockError> = Sync.semaphore(4)
  let _: Result<int, LockError> = Sync.wait(barrier, deadline)
  Sync.write(lock, deadline)
}

fn task_ops(
  task: Task<int>,
  scope: TaskScope,
  tasks: List<Task<int>>,
  cancellation: Cancellation,
  deadline: Deadline,
  reason: CancelReason,
) -> Result<int, AsyncError> {
  let _: () = Task.cancel(task, reason)
  let _: Cancellation = Task.cancellation(scope)
  let _: Result<int, AsyncError> = Task.race(tasks, cancellation)
  Task.with_deadline(deadline, _ => Ok(7))
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn semaphore_rejects_the_wrong_permit_count_type() {
    let violations = typecheck(
        r#"
use std.concurrency.sync as Sync

fn wrong() -> Result<Semaphore, LockError> {
  Sync.semaphore(true)
}
"#,
    );
    assert!(!violations.is_empty());
}

#[test]
fn generic_copy_checks_concrete_sync_ownership() {
    let generic_functions = r#"
fn duplicate<T>(value: T) -> (T, T) { (value, value) }
fn copy_through<T>(value: T) -> (T, T) { duplicate(value) }
fn apply<T>(operation: (T) -> (T, T), value: T) -> (T, T) { operation(value) }
fn choose<T>(left: bool, value: T) -> T { if left { value } else { value } }
"#;
    let ordinary = typecheck(&format!(
        "{generic_functions}\nfn copies() -> (int, int) {{ apply(duplicate, 1) }}\n\
         fn moves(value: Permit) -> Permit {{ choose(true, value) }}"
    ));
    assert!(ordinary.is_empty(), "violations: {ordinary:?}");

    let unique = typecheck(&format!(
        "{generic_functions}\nfn copies(value: Permit) -> (Permit, Permit) {{ copy_through(value) }}"
    ));
    assert_eq!(unique.len(), 1, "violations: {unique:?}");
    assert!(unique[0].starts_with("ownership.unique.use_after_move:"));

    let aliased = typecheck(&format!(
        "{generic_functions}\nfn copies(value: Permit) -> (Permit, Permit) {{\n\
         let copier: (Permit) -> (Permit, Permit) = duplicate\n\
         copier(value)\n}}"
    ));
    assert_eq!(aliased.len(), 1, "violations: {aliased:?}");
    assert!(aliased[0].starts_with("ownership.unique.use_after_move:"));

    let higher_order = typecheck(&format!(
        "{generic_functions}\nfn copies(value: Permit) -> (Permit, Permit) {{ apply(duplicate, value) }}"
    ));
    assert_eq!(higher_order.len(), 1, "violations: {higher_order:?}");
    assert!(higher_order[0].starts_with("ownership.unique.use_after_move:"));
}

#[test]
fn match_patterns_commit_sync_ownership_once() {
    let definitions =
        "enum Holder = Full(Permit) | Empty\nfn consume(_permit: Permit) -> bool { false }\n";
    let valid = typecheck(&format!(
        "{definitions}fn check(value: Holder, selected: bool) -> bool {{\n\
         match value with\n | Full(item) when selected -> true\n | Full(item) -> consume(item)\n | _ -> false\n}}"
    ));
    assert!(valid.is_empty(), "violations: {valid:?}");
    for (arm, code) in [
        (
            "Full(item) when consume(item)",
            "ownership.unique.pattern_guard_moves:",
        ),
        (
            "Full(item) as whole",
            "ownership.unique.overlapping_pattern:",
        ),
    ] {
        let source = format!(
            "{definitions}fn check(value: Holder) -> bool {{\n\
             match value with\n | {arm} -> true\n | _ -> false\n}}"
        );
        let violations = typecheck(&source);
        assert!(
            violations
                .iter()
                .any(|violation| violation.starts_with(code)),
            "{violations:?}"
        );
    }
}
