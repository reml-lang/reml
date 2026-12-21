#include "../include/reml_runtime.h"

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

static reml_abi_string_ref_t checked_feature_unavailable_code(void) {
    static const char code_text[] = "runtime.feature.unavailable";
    reml_abi_string_ref_t code = {
        .data = (const uint8_t*)code_text,
        .length = (int64_t)(sizeof(code_text) - 1),
    };
    return code;
}

static reml_abi_result_t checked_unavailable_result(void) {
    reml_abi_result_t result = {
        .abi_version = 1,
        .status = 1,
        .value = NULL,
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_owned_handle_result_t reml_runtime_collections_iter_checked_from_v1(
    void* iter_ptr
) {
    (void)iter_ptr;
    reml_abi_owned_handle_result_t result = {
        .abi_version = 1,
        .status = 1,
        .handle = { .pointer = NULL, .generation = 0 },
        .error_code = checked_feature_unavailable_code(),
    };
    return result;
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_collections_iter_collect_checked_v1(
    reml_abi_owned_handle_t handle
) {
    (void)handle;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_collections_iter_release_v1(
    reml_abi_owned_handle_t handle
) {
    (void)handle;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_diagnostics_builder_checked_v1(
    reml_string_t message
) {
    (void)message;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_diagnostics_with_code_checked_v1(
    void* builder,
    reml_string_t code
) {
    (void)builder;
    (void)code;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_diagnostics_finish_checked_v1(void* builder) {
    (void)builder;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_diagnostics_builder_release_v1(void* builder) {
    (void)builder;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_diagnostics_emit_checked_v1(void* diagnostic) {
    (void)diagnostic;
    return checked_unavailable_result();
}
#endif

#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK reml_abi_result_t reml_runtime_diagnostics_release_v1(void* diagnostic) {
    (void)diagnostic;
    return checked_unavailable_result();
}
#endif
