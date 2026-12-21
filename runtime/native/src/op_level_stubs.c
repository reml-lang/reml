/**
 * @file op_level_stubs.c
 * @brief Operator errors and optional fiber audit hooks for configurations without the Rust provider.
 *
 * Operator APIs fail immediately without their provider. Audit hooks are no-ops
 * in native-only builds and use the strong Rust definitions when linked.
 */

#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

#if defined(__GNUC__) || defined(__clang__)

static void reml_missing_op_level_provider(const char* symbol) {
    fprintf(stderr, "Reml runtime: missing Rust operator-level provider: %s\n", symbol);
    abort();
}

/** @brief Fallback that reports the missing Rust provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_op_level_add_prefix(void* builder, void* parser) {
    (void)builder;
    (void)parser;
    reml_missing_op_level_provider("reml_op_level_add_prefix");
}
#endif

/** @brief Fallback that reports the missing Rust provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_op_level_add_postfix(void* builder, void* parser) {
    (void)builder;
    (void)parser;
    reml_missing_op_level_provider("reml_op_level_add_postfix");
}
#endif

/** @brief Fallback that reports the missing Rust provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_op_level_add_infixl(void* builder, void* parser) {
    (void)builder;
    (void)parser;
    reml_missing_op_level_provider("reml_op_level_add_infixl");
}
#endif

/** @brief Fallback that reports the missing Rust provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_op_level_add_infixr(void* builder, void* parser) {
    (void)builder;
    (void)parser;
    reml_missing_op_level_provider("reml_op_level_add_infixr");
}
#endif

/** @brief Fallback that reports the missing Rust provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_op_level_add_infixn(void* builder, void* parser) {
    (void)builder;
    (void)parser;
    reml_missing_op_level_provider("reml_op_level_add_infixn");
}
#endif

/** @brief Fallback that reports the missing Rust provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_op_level_add_ternary(void* builder, void* record) {
    (void)builder;
    (void)record;
    reml_missing_op_level_provider("reml_op_level_add_ternary");
}
#endif

#endif  // weak-symbol toolchain

/*
 * Native-only consumers do not link the Rust runtime object that owns the
 * strong Fiber audit hooks.  ELF/Mach-O toolchains can therefore use weak
 * no-op definitions as an optional-hook boundary; a linked Rust definition
 * overrides them.  MSVC uses windows_rust_hook_fallbacks.c alternatename
 * aliases instead and must not receive duplicate strong definitions here.
 */
#if defined(__GNUC__) || defined(__clang__)

/** @brief No-op fallback for the fiber completion audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_completed(uint64_t fiber_id,
                                          uint64_t scheduler_id,
                                          uint64_t resume_id,
                                          int32_t status,
                                          uint32_t result_kind) {
    (void)fiber_id;
    (void)scheduler_id;
    (void)resume_id;
    (void)status;
    (void)result_kind;
}
#endif

/** @brief No-op fallback for the fiber queue depth audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_queue_depth(size_t depth, uint64_t scheduler_id) {
    (void)depth;
    (void)scheduler_id;
}
#endif

/** @brief No-op fallback for the fiber start hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_fiber_mark_started(uint64_t fiber_id) {
    (void)fiber_id;
}
#endif

/** @brief No-op fallback for the fiber creation audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_spawned(uint64_t fiber_id,
                                        uint64_t parent_id,
                                        uint64_t scheduler_id,
                                        uint64_t resume_id,
                                        uint64_t effect_stack) {
    (void)fiber_id;
    (void)parent_id;
    (void)scheduler_id;
    (void)resume_id;
    (void)effect_stack;
}
#endif

/** @brief No-op fallback for the fiber yield audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_yielded(uint64_t fiber_id,
                                        uint64_t scheduler_id,
                                        uint64_t resume_id,
                                        size_t queue_depth) {
    (void)fiber_id;
    (void)scheduler_id;
    (void)resume_id;
    (void)queue_depth;
}
#endif

/** @brief No-op fallback for the fiber park audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_parked(uint64_t fiber_id,
                                       uint64_t scheduler_id,
                                       uint64_t resume_id,
                                       uint64_t join_target_id,
                                       size_t queue_depth) {
    (void)fiber_id;
    (void)scheduler_id;
    (void)resume_id;
    (void)join_target_id;
    (void)queue_depth;
}
#endif

/** @brief No-op fallback for the fiber wake audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_woken(uint64_t fiber_id,
                                      uint64_t scheduler_id,
                                      uint64_t resume_id,
                                      uint64_t join_target_id,
                                      size_t queue_depth) {
    (void)fiber_id;
    (void)scheduler_id;
    (void)resume_id;
    (void)join_target_id;
    (void)queue_depth;
}
#endif

/** @brief No-op fallback for the fiber disposal audit hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK void reml_std_system_audit_fiber_dropped(uint64_t fiber_id,
                                        uint64_t scheduler_id,
                                        uint64_t resume_id,
                                        uint32_t result_kind) {
    (void)fiber_id;
    (void)scheduler_id;
    (void)resume_id;
    (void)result_kind;
}
#endif

#endif  // defined(__GNUC__) || defined(__clang__)
