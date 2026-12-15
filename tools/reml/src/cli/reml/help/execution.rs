//! Existing run and build help text, including feature conditions.
pub(in super::super) fn detailed_execution_usage() -> String {
    let orc = if cfg!(feature = "orc-jit") {
        "available"
    } else {
        "not compiled (enable feature orc-jit)"
    };
    format!(
        "usage: reml engine inspect --output json\n       reml build [--engine aot] [--profile dev|release|custom:NAME] [--target TARGET|--target-json PATH] [--entry reactor|command] [options] <source>\n       reml run [--engine aot|llvm_jit|mir] [--profile normal|deterministic|debug|const] \
         [--jit-driver orc|lli] [--jit-isolation executor|in_process] [--jit-materialization eager|lazy] [--timeout-ms N] [--stage-timeout-ms N] [--env KEY=VALUE] \
         [--inherit-env] [--allow-jit-symbol NAME] [--keep-artifacts DIR] [--cache-dir DIR] \
         [--config-format json|toml] [--config-compat PROFILE] [--config-override KEY=VALUE] \
         [--trait-lock PATH] [--trait-artifact PATH] [--trait-code-artifact PATH] \
         [--target native|wasm32-unknown-unknown|wasm32-wasip2|profile:NAME] [--target-json PATH] [--entry reactor|command] [--host wasmtime] \
         [--wasi-preopen HOST::GUEST] [--wasi-stdin TEXT] [--experimental-effects] \
         [--backend llvm|qbe|cranelift] [--llvm-route direct|mlir] [--mlir-passes conversion|optimize] [--linker default|lld|mold] [--optimization LEVEL] [--dependency PATH] [--capability NAME] [--require-feature ID[@VERSION]] [--outcome PATH] [--event-stream PATH] \
         [--memory-limit BYTES|NMiB|N%physical|N%effective] [--cpu-quota N%] \
         [--mir-max-steps N] [--mir-max-call-depth N] [--mir-max-allocation-bytes N] \
         [--mir-trace] [--mir-max-trace-events N] [--mir-break-expr ID] [--mir-break-source PATH:LINE] [--mir-step continue|into|over|out] \
         [--mir-step-reference-depth N] [--mir-seed N] (<source>|-c <code>|--code <code>) [-- <args...>]\n\nDEFAULTS: --target native --engine aot --profile normal --llvm-route direct\n  MLIR は macOS arm64 と GNU/Linux x86-64 の LLVM AOT で実験提供。既定の変換は conversion\n  wasm32-unknown-unknown: reactor\n  wasm32-wasip2: choose --entry command or --entry reactor, or set [execution].entry in reml.toml\n\nENGINE AVAILABILITY:\n  aot       available when native/target toolchain is installed\n  mir       available\n  llvm_jit  lli requires an external LLVM toolchain; orc: {orc}"
    )
}
