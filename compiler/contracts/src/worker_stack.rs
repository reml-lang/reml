//! Runs compiler stages on a stack large enough for deeply nested expressions.

/// Type checking and code generation recurse once per nested expression, and an unoptimized
/// build spends tens of KiB on each level. The default main-thread stack is 8 MiB on macOS
/// and Linux and 1 MiB on Windows, which some 150 nested calls exhaust. This matches the
/// stack of the MIR interpreter.
const COMPILER_STACK_BYTES: usize = 64 * 1024 * 1024;

/// Runs `run` on a dedicated thread and returns its result. A panic resumes on the caller.
pub fn run_on_compiler_stack<T: Send>(
    name: &str,
    run: impl FnOnce() -> T + Send,
) -> std::io::Result<T> {
    std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .name(name.to_owned())
            .stack_size(COMPILER_STACK_BYTES)
            .spawn_scoped(scope, run)?;
        Ok(worker
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
    })
}

#[cfg(test)]
mod tests {
    use super::run_on_compiler_stack;

    #[test]
    fn returns_the_result_and_resumes_panics() {
        let base = 40;
        assert_eq!(run_on_compiler_stack("sum", || base + 2).unwrap(), 42);
        let panic = std::panic::catch_unwind(|| run_on_compiler_stack("panic", || panic!("停止")));
        assert_eq!(panic.unwrap_err().downcast_ref::<&str>(), Some(&"停止"));
    }
}
