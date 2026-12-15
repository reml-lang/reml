//! Takes only a boolean flag and a label for trace output. The caller controls timing, configuration, and ordering.
pub(super) fn trace_log(enabled: bool, phase: &str, status: &str) {
    if enabled {
        eprintln!("[TRACE] {phase}.{status}");
    }
}
