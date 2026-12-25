//! ネイティブランタイムの C ABI。実行ファイルを減らすため、複数の試験ファイルをまとめる。

#[path = "../async_task_scope_runtime.rs"]
mod async_task_scope_runtime;
#[path = "../effect_resume_value_semantics.rs"]
mod effect_resume_value_semantics;
#[path = "../prelude_parse_int.rs"]
mod prelude_parse_int;
#[path = "../resume_frame_smoke.rs"]
mod resume_frame_smoke;
#[path = "../std_system_diagnostics_exports.rs"]
mod std_system_diagnostics_exports;
#[path = "../std_tools_test_exports.rs"]
mod std_tools_test_exports;
#[path = "../../src/test_threads.rs"]
mod test_threads;
#[path = "../text_internal_cache.rs"]
mod text_internal_cache;
#[path = "../unsafe_ops.rs"]
mod unsafe_ops;
