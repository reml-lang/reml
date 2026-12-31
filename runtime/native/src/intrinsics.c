/**
 * @file intrinsics.c
 * @brief Runtime implementations of intrinsics emitted by LLVM lowering.
 *
 * Resolves provisional intrinsics emitted by the backend.
 * Phase 1 provides identity operations and minimal bounds checks.
 */

/** Exposes the GNU declarations used to query Linux stack bounds in this translation unit. */
#if defined(__linux__) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif

#include "../include/reml_runtime.h"
#include <setjmp.h>
#include "../include/reml_os.h"
#include <stdarg.h>
#include <stdatomic.h>
#include <inttypes.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#ifdef REML_PLATFORM_WINDOWS
#include "../include/reml_windows_compat.h"
#else
#include <pthread.h>
#include <unistd.h>
#endif
#include <time.h>

/** Internal wrapper for the operator precedence builder pointer. */
typedef struct {
    void* builder;
} reml_op_level_t;

extern void reml_op_level_add_prefix(void* builder, void* parser);
extern void reml_op_level_add_postfix(void* builder, void* parser);
extern void reml_op_level_add_infixl(void* builder, void* parser);
extern void reml_op_level_add_infixr(void* builder, void* parser);
extern void reml_op_level_add_infixn(void* builder, void* parser);
extern void reml_op_level_add_ternary(void* builder, void* record);
extern void* Lex_u002EparseI64(reml_string_t value, int64_t radix);
extern void* Lex_u002EparseU64(reml_string_t value, int64_t radix);
extern void* Lex_u002EparseF64(reml_string_t value);
extern void* List_u002Eempty(void);
extern void* List_u002Epush_front(void* list_ptr, void* value_ptr);
extern void* Map_u002Eempty_map(void);
extern void* Map_u002Einsert(void* map_ptr, uintptr_t key, uintptr_t value);
extern void* Set_u002Efrom_list(void* values);
static int reml_async_scheduler_is_enabled(void);
bool reml_native_task_workers_enabled_v1(void);
static int reml_async_try_unbox_i64(void* value, int64_t* out);
static int reml_async_try_duration_ms(void* value, int64_t* out_ms);
static void* reml_async_drain_resume_queue(void);
static void* reml_async_resolve_payload(void* payload);
int reml_async_scheduler_enqueue(void* resume_ptr, void* payload);
static int reml_async_e2e_virtual_time_mode(void);
static int reml_async_virtual_timeout_waited_ms(void* future_payload, int64_t* out_waited_ms);
static void* reml_time_now_perform(int monotonic);
static void* reml_time_sleep_perform(void* payload);
static void* reml_async_error_result(int32_t kind_tag, const char* message, bool structural_errors);
#if defined(REML_RUNTIME_RUST_EMBEDDED)
extern void* reml_runtime_time_effect_now(int monotonic);
extern void* reml_std_time_sleep_v1(void* duration, void* cancellation);
#endif
typedef struct reml_async_task reml_async_task_t;
static uint64_t reml_async_task_id_from_value(void* task_value, void** out_value);
#if defined(__GNUC__) || defined(__clang__)
typedef void* (*reml_io_perform_hook_t)(const char* effect, void* payload);
static reml_io_perform_hook_t g_io_perform_hook = NULL;
/** Runtime configuration API for replacing the `IO.perform` hook. */
void reml_runtime_io_perform_set(reml_io_perform_hook_t hook) {
    g_io_perform_hook = hook;
}
#else
typedef void* (*reml_io_perform_hook_t)(const char* effect, void* payload);
static reml_io_perform_hook_t g_io_perform_hook = NULL;
/** Runtime configuration API for replacing the `IO.perform` hook. */
void reml_runtime_io_perform_set(reml_io_perform_hook_t hook) {
    g_io_perform_hook = hook;
}
#endif
#if defined(__APPLE__) && (defined(__GNUC__) || defined(__clang__))
__attribute__((weak_import)) int reml_std_system_runtime_capability_reentrant_resume_allowed(const char* effect);
__attribute__((weak_import)) int reml_runtime_emit_fiber_stage_mismatch(void);
__attribute__((weak_import)) int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id,
    int cancelled,
    void** error_out
);
#if !defined(REML_RUNTIME_IO_HOOK_STRICT)
/** Weak fallback that returns NULL when `IO.perform` is unavailable. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) void* reml_runtime_io_perform(const char* effect, void* payload) {
    (void)effect;
    (void)payload;
    return NULL;
}
#endif
#else
__attribute__((weak_import)) void* reml_runtime_io_perform(const char* effect, void* payload);
#endif
/** Internal weak fallback that returns NULL when the `IO.perform` implementation is unlinked. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) void* reml_runtime_io_perform_impl(const char* effect, void* payload) {
    (void)effect;
    (void)payload;
    return NULL;
}
#endif
#elif defined(__GNUC__) || defined(__clang__)
__attribute__((weak)) int reml_std_system_runtime_capability_reentrant_resume_allowed(const char* effect);
__attribute__((weak)) int reml_runtime_emit_fiber_stage_mismatch(void);
__attribute__((weak)) int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id,
    int cancelled,
    void** error_out
);
#if !defined(REML_RUNTIME_IO_HOOK_STRICT)
/** Weak fallback that returns NULL when `IO.perform` is unavailable. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) void* reml_runtime_io_perform(const char* effect, void* payload) {
    (void)effect;
    (void)payload;
    return NULL;
}
#endif
#else
__attribute__((weak)) void* reml_runtime_io_perform(const char* effect, void* payload);
#endif
/** Internal weak fallback that returns NULL when the `IO.perform` implementation is unlinked. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) void* reml_runtime_io_perform_impl(const char* effect, void* payload) {
    (void)effect;
    (void)payload;
    return NULL;
}
#endif
#else
int reml_std_system_runtime_capability_reentrant_resume_allowed(const char* effect);
int reml_runtime_emit_fiber_stage_mismatch(void);
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
);
void* reml_runtime_io_perform(const char* effect, void* payload);
#endif

/** Passes the first argument to the operator registration function and returns the original environment. */
static void* reml_op_level_call(void* env, int64_t argc, void** argv,
                                void (*register_fn)(void*, void*)) {
    if (env == NULL) {
        panic("op_level env is null");
    }
    reml_op_level_t* level = (reml_op_level_t*)env;
    if (argc > 0 && argv != NULL) {
        register_fn(level->builder, argv[0]);
    }
    return env;
}

/** Operator level method for registering `prefix` operators. */
static void* reml_op_level_prefix(void* env, int64_t argc, void** argv) {
    return reml_op_level_call(env, argc, argv, reml_op_level_add_prefix);
}

/** Operator level method for registering `postfix` operators. */
static void* reml_op_level_postfix(void* env, int64_t argc, void** argv) {
    return reml_op_level_call(env, argc, argv, reml_op_level_add_postfix);
}

/** Operator level method for registering left-associative `infixl` operators. */
static void* reml_op_level_infixl(void* env, int64_t argc, void** argv) {
    return reml_op_level_call(env, argc, argv, reml_op_level_add_infixl);
}

/** Operator level method for registering right-associative `infixr` operators. */
static void* reml_op_level_infixr(void* env, int64_t argc, void** argv) {
    return reml_op_level_call(env, argc, argv, reml_op_level_add_infixr);
}

/** Operator level method for registering non-associative `infixn` operators. */
static void* reml_op_level_infixn(void* env, int64_t argc, void** argv) {
    return reml_op_level_call(env, argc, argv, reml_op_level_add_infixn);
}

#if !defined(REML_RUNTIME_RUST_EMBEDDED)
/** Internal execution modes for reading clocks and waiting. */
typedef enum {
    REML_TIME_MODE_SYSTEM = 0,
    REML_TIME_MODE_VIRTUAL = 1,
    REML_TIME_MODE_MANUAL = 2
} reml_time_mode_t;

/** Tracks initialization of the clock mode and the current virtual clock readings. */
typedef struct {
    int initialized;
    reml_time_mode_t mode;
    int64_t wall_ns;
    int64_t mono_ns;
} reml_time_state_t;

static reml_time_state_t g_time_state = {0};
#endif

/** Attaches the same private diagnostic snapshot as Rust IntoDiagnostic to the clock owner. */
void reml_time_attach_diagnostic(void* record, int32_t kind_tag, const char* message) {
#if defined(_WIN32)
    const char* platform = "windows";
#elif defined(__APPLE__)
    const char* platform = "macos";
#elif defined(__linux__)
    const char* platform = "linux";
#elif defined(__wasi__)
    const char* platform = "wasi";
#else
    const char* platform = "unknown";
#endif
    const char* codes[] = {"time.system_clock_unavailable", "time.invalid_timezone",
                           "time.overflow", "time.invalid_format"};
    if (kind_tag < 0 || kind_tag > 3) {
        panic("invalid TimeErrorKind tag");
    }
    size_t length = strlen(message);
    if (length > (SIZE_MAX - 1024) / 12) {
        panic("time diagnostic too large");
    }
    char* escaped = malloc(length * 6 + 1);
    if (escaped == NULL) panic("time diagnostic allocation failed");
    char* cursor = escaped;
    const char* hex = "0123456789abcdef";
    for (size_t i = 0; i < length; ++i) {
        unsigned char ch = (unsigned char)message[i];
        if (ch == '"' || ch == '\\') {
            *cursor++ = '\\';
            *cursor++ = (char)ch;
        } else if (ch < 0x20) {
            *cursor++ = '\\'; *cursor++ = 'u'; *cursor++ = '0'; *cursor++ = '0';
            *cursor++ = hex[ch >> 4]; *cursor++ = hex[ch & 15];
        } else {
            *cursor++ = (char)ch;
        }
    }
    *cursor = '\0';
    size_t capacity = length * 12 + 1024;
    char* json = malloc(capacity);
    if (json == NULL) panic("time diagnostic allocation failed");
    int written = snprintf(json, capacity,
        "{\"code\":\"%s\",\"domain\":\"runtime\",\"severity\":\"error\","
        "\"message\":\"%s\",\"notes\":[],\"extensions\":{\"time\":{\"platform\":\"%s\"},"
        "\"message\":\"%s\"},\"audit_metadata\":{\"time.platform\":\"%s\"}}",
        codes[kind_tag], escaped, platform, escaped, platform);
    if (written < 0 || (size_t)written >= capacity) panic("time diagnostic encoding failed");
    reml_private_diagnostic_register(record, json, written);
    free(json);
    free(escaped);
}

/** Converts a Time effect failure into an owned Result with the public six-field TimeError. */
static void* reml_time_error_result(int32_t kind_tag, const char* message) {
    if (message == NULL) {
        message = "time error";
    }
    reml_string_t err = {message, (int64_t)strlen(message)};
    /* Shares the explicit TimeErrorKind tag with the authoring contract. */
    void* kind = reml_adt_new(kind_tag, NULL);
    void* boxed_message = reml_box_string(err);
    /* This provider leaves timestamp, timezone, format_pattern, and locale unset.
     * The Rust diagnostic metadata stays separate from the public record. */
    void* fields[6] = {kind, boxed_message, NULL, NULL, NULL, NULL};
    void* record = reml_record_from(6, fields);
    dec_ref(kind);
    dec_ref(boxed_message);
    reml_time_attach_diagnostic(record, kind_tag, message);
    return reml_result_err_payload(record);
}

#if !defined(REML_RUNTIME_RUST_EMBEDDED)
/** Reads an environment variable as an int64 value and returns the fallback on failure. */
static int64_t reml_time_parse_env_i64(const char* key, int64_t fallback) {
    const char* value = getenv(key);
    if (value == NULL || value[0] == '\0') {
        return fallback;
    }
    char* end = NULL;
    long long parsed = strtoll(value, &end, 10);
    if (end == value || *end != '\0') {
        return fallback;
    }
    return (int64_t)parsed;
}
#endif

/** Reads the explicit process environment through the Option<Str> ABI. */
void* reml_std_system_environment_get(reml_string_t key) {
    if (key.data == NULL || key.length < 0) {
        return NULL;
    }
    char* name = (char*)malloc((size_t)key.length + 1);
    if (name == NULL) {
        panic("environment key allocation failed");
    }
    memcpy(name, key.data, (size_t)key.length);
    name[key.length] = '\0';
    const char* value = getenv(name);
    free(name);
    if (value == NULL) {
        return NULL;
    }
    size_t value_length = strlen(value);
    char* owned_value = (char*)mem_alloc(value_length + 1);
    if (owned_value == NULL) {
        panic("environment value allocation failed");
    }
    memcpy(owned_value, value, value_length + 1);
    reml_string_register_owned_data(owned_value);
    reml_string_t result = {owned_value, (int64_t)value_length};
    return reml_box_string(result);
}

#if !defined(REML_RUNTIME_RUST_EMBEDDED)
/** Interprets an environment variable as true only for 1, true, or yes. */
static int reml_time_env_truthy(const char* key) {
    const char* value = getenv(key);
    if (value == NULL || value[0] == '\0') {
        return 0;
    }
    if (strcmp(value, "1") == 0 || strcmp(value, "true") == 0 || strcmp(value, "yes") == 0) {
        return 1;
    }
    return 0;
}

/** Makes clock failure deterministic in debug builds. Inactive in release builds. */
static int reml_time_force_clock_failure(void) {
#ifdef DEBUG
    return reml_time_env_truthy("REML_E2E_TIME_FORCE_CLOCK_FAILURE");
#else
    return 0;
#endif
}

/** Initializes Time effect settings from the environment on first access. */
static void reml_time_init_if_needed(void) {
    if (g_time_state.initialized) {
        return;
    }
    const char* mode = getenv("REML_E2E_TIME_MODE");
    if (mode != NULL) {
        if (strcmp(mode, "virtual") == 0) {
            g_time_state.mode = REML_TIME_MODE_VIRTUAL;
        } else if (strcmp(mode, "manual") == 0) {
            g_time_state.mode = REML_TIME_MODE_MANUAL;
        } else {
            g_time_state.mode = REML_TIME_MODE_SYSTEM;
        }
    } else {
        g_time_state.mode = REML_TIME_MODE_SYSTEM;
    }
    int64_t start_epoch = reml_time_parse_env_i64("REML_E2E_TIME_START_EPOCH", 0);
    int64_t mono_epoch = reml_time_parse_env_i64("REML_E2E_TIME_MONOTONIC_EPOCH", start_epoch);
    g_time_state.wall_ns = start_epoch * 1000000000LL;
    g_time_state.mono_ns = mono_epoch * 1000000000LL;
    g_time_state.initialized = 1;
}

/** Returns the current reading of the given clock in nanoseconds, or `INT64_MIN` on failure. */
static int64_t reml_time_system_now_ns(clockid_t clock_id) {
    struct timespec ts;
    if (clock_gettime(clock_id, &ts) != 0) {
        return INT64_MIN;
    }
    return (int64_t)ts.tv_sec * 1000000000LL + (int64_t)ts.tv_nsec;
}

/** Returns the wall-clock time in nanoseconds, using the stored value in virtual mode. */
static int64_t reml_time_wall_now_ns(void) {
    if (reml_time_force_clock_failure()) {
        return INT64_MIN;
    }
    reml_time_init_if_needed();
    if (g_time_state.mode == REML_TIME_MODE_SYSTEM) {
        return reml_time_system_now_ns(CLOCK_REALTIME);
    }
    return g_time_state.wall_ns;
}

/** Returns the monotonic time in nanoseconds, using the stored value in virtual mode. */
static int64_t reml_time_monotonic_now_ns(void) {
    if (reml_time_force_clock_failure()) {
        return INT64_MIN;
    }
    reml_time_init_if_needed();
    if (g_time_state.mode == REML_TIME_MODE_SYSTEM) {
        return reml_time_system_now_ns(CLOCK_MONOTONIC);
    }
    return g_time_state.mono_ns;
}
#endif

#if !defined(REML_RUNTIME_RUST_EMBEDDED)
/** Converts nanoseconds to the canonical Timestamp or Instant carrier. */
static void* reml_time_point_record_from_ns(int64_t ns, int monotonic) {
    int64_t seconds = ns / 1000000000LL;
    int64_t nanos = ns % 1000000000LL;
    if (nanos < 0) {
        nanos += 1000000000LL;
        seconds -= 1;
    }
    void* values[3] = {reml_box_i64(seconds), reml_box_i64(nanos), NULL};
    const int64_t fields = monotonic ? 2 : 3;
    if (!monotonic) {
        values[2] = reml_box_i64(0);
    }
    void* record = reml_record_from(fields, values);
    for (int64_t i = 0; i < fields; ++i) {
        dec_ref(values[i]);
    }
    return record;
}
#endif

/** Gets an owned clock value for Time.now or Time.instant_now. */
static void* reml_time_now_perform(int monotonic) {
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    return reml_runtime_time_effect_now(monotonic);
#else
    int64_t now_ns = monotonic ? reml_time_monotonic_now_ns() : reml_time_wall_now_ns();
    if (now_ns == INT64_MIN) {
        return reml_time_error_result(0, "system clock unavailable");
    }
    void* record = reml_time_point_record_from_ns(now_ns, monotonic);
    return reml_result_ok_payload(record);
#endif
}

/** Delegates an unhandled Time.sleep pair to the module wait implementation. */
static void* reml_time_sleep_perform(void* payload) {
    if (payload == NULL || reml_get_type_tag(payload) != REML_TAG_TUPLE) {
        return reml_async_error_result(4, "Time.sleep requires (Duration, Cancellation)", true);
    }
    reml_tuple_t* arguments = payload;
    if (arguments->len != 2 || arguments->items == NULL) {
        return reml_async_error_result(4, "Time.sleep requires (Duration, Cancellation)", true);
    }
#if defined(REML_RUNTIME_RUST_EMBEDDED)
    reml_record_t* source_duration = arguments->items[0];
    if (source_duration == NULL || reml_get_type_tag(source_duration) != REML_TAG_RECORD
        || source_duration->field_count != 2 || source_duration->values == NULL) {
        return reml_async_error_result(4, "Time.sleep requires a Duration record", true);
    }
    /* The effect boundary uses the source record order, nanos followed by seconds. */
    void* fields[] = {source_duration->values[1], source_duration->values[0]};
    void* duration = reml_record_from(2, fields);
    void* result = reml_std_time_sleep_v1(duration, arguments->items[1]);
    dec_ref(duration);
    return reml_is_ctor_Err(result) ? reml_native_async_error_to_structural_v1(result) : result;
#else
    return reml_async_error_result(3, "the cancellable clock provider is unavailable", true);
#endif
}

/** Operator level method for registering `ternary` operators. */
static void* reml_op_level_ternary(void* env, int64_t argc, void** argv) {
    return reml_op_level_call(env, argc, argv, reml_op_level_add_ternary);
}

/**
 * @brief Creates an `op_level` value wrapping an operator precedence builder.
 * @param[in] builder_ptr Opaque backend builder pointer.
 * @return New object tagged `REML_TAG_OP_LEVEL`.
 */
void* reml_op_level_new(void* builder_ptr) {
    reml_op_level_t* level = (reml_op_level_t*)mem_alloc(sizeof(reml_op_level_t));
    reml_set_type_tag(level, REML_TAG_OP_LEVEL);
    level->builder = builder_ptr;
    return level;
}

/**
 * @brief Identity intrinsic that returns an `Int` unchanged.
 * @param[in] value Integer input.
 * @return Input integer unchanged.
 */
int64_t reml_value_i64(int64_t value) {
    return value;
}

/**
 * @brief Identity intrinsic that normalizes a `Bool` to zero or one.
 * @param[in] value 8-bit value interpreted as a boolean.
 * @return One if `value` is nonzero, zero otherwise.
 */
uint8_t reml_value_bool(uint8_t value) {
    return value ? 1u : 0u;
}

/**
 * @brief Identity intrinsic that returns a pointer unchanged.
 * @param[in] value Input pointer.
 * @return Input pointer unchanged.
 */
void* reml_value_ptr(void* value) {
    return value;
}

/**
 * @brief Identity intrinsic that returns a string unchanged.
 * @param[in] value Input string structure.
 * @return Input string unchanged.
 */
reml_string_t reml_value_str(reml_string_t value) {
    return value;
}

/** Recursion limit for validation in `reml_match_check`. */
#define REML_MATCH_CHECK_MAX_DEPTH 16

/** Forward declaration for recursive validation of a match target. */
static bool reml_match_check_value(void* target, int depth);

/** Recursively validates the array slots. */
static bool reml_match_check_items(void** items, int64_t len, int depth) {
    if (len < 0) {
        return false;
    }
    if (len == 0) {
        return true;
    }
    if (items == NULL) {
        return false;
    }
    for (int64_t i = 0; i < len; i++) {
        if (items[i] != NULL && !reml_match_check_value(items[i], depth + 1)) {
            return false;
        }
    }
    return true;
}

/** Validates a single value's type tag and structure. */
static bool reml_match_check_value(void* target, int depth) {
    if (target == NULL) {
        return false;
    }
    if (depth > REML_MATCH_CHECK_MAX_DEPTH) {
        return false;
    }

    uint32_t tag = reml_get_type_tag(target);
    if (tag == 0) {
        reml_list_node_t* node = (reml_list_node_t*)target;
        if (node->head != NULL && !reml_match_check_value(node->head, depth + 1)) {
            return false;
        }
        if (node->tail != NULL && !reml_match_check_value((void*)node->tail, depth + 1)) {
            return false;
        }
        return true;
    }
    switch (tag) {
        case REML_TAG_INT:
        case REML_TAG_FLOAT:
        case REML_TAG_BOOL:
        case REML_TAG_CHAR:
            return true;

        case REML_TAG_STRING: {
            reml_string_t* value = (reml_string_t*)target;
            return value->length >= 0 && (value->length == 0 || value->data != NULL);
        }

        case REML_TAG_TUPLE: {
            reml_tuple_t* tuple = (reml_tuple_t*)target;
            return reml_match_check_items(tuple->items, tuple->len, depth);
        }

        case REML_TAG_RECORD: {
            reml_record_t* record = (reml_record_t*)target;
            return reml_match_check_items(record->values, record->field_count, depth);
        }

        case REML_TAG_ARRAY: {
            reml_array_t* array = (reml_array_t*)target;
            return reml_match_check_items(array->items, array->len, depth);
        }

        case REML_TAG_ADT: {
            reml_adt_t* adt = (reml_adt_t*)target;
            if (adt->payload == NULL) {
                return true;
            }
            return reml_match_check_value(adt->payload, depth + 1);
        }

        case REML_TAG_SET: {
            reml_set_t* set = (reml_set_t*)target;
            if (set->len < 0 || set->capacity < set->len) {
                return false;
            }
            return reml_match_check_items(set->items, set->len, depth);
        }

        case REML_TAG_CLOSURE: {
            reml_closure_t* closure = (reml_closure_t*)target;
            return closure->code_ptr != NULL;
        }

        case REML_TAG_GENERATOR: {
            reml_generator_t* generator = (reml_generator_t*)target;
            return generator->thunk != NULL;
        }

        case REML_TAG_GENERATOR_FN: {
            reml_generator_from_fn_t* generator = (reml_generator_from_fn_t*)target;
            return generator->closure != NULL;
        }

        case REML_TAG_ITER_ADAPTER: {
            reml_iter_adapter_t* adapter = (reml_iter_adapter_t*)target;
            return adapter->generator != NULL && (adapter->kind == 0 || adapter->kind == 1);
        }

        case REML_TAG_OP_LEVEL: {
            reml_op_level_t* level = (reml_op_level_t*)target;
            return level->builder != NULL;
        }

        default:
            return false;
    }
}

/**
 * @brief Validates structure for the minimal pattern match check.
 * @param[in] target Value to check.
 * @return True if the structure supports matching, otherwise false.
 */
bool reml_match_check(void* target) {
    return reml_match_check_value(target, 0);
}

/** Returns the decimal string from a boxed integer's `to_string` method. */
static void* reml_method_to_string_i64(void* env, int64_t argc, void** argv) {
    (void)argc;
    (void)argv;
    if (env == NULL) {
        panic("to_string env is null");
    }
    int64_t value = reml_unbox_i64(env);
    char digits[21];
    int length = reml_boxed_int_is_unsigned(env)
        ? snprintf(digits, sizeof digits, "%" PRIu64, (uint64_t)value)
        : snprintf(digits, sizeof digits, "%" PRId64, value);
    if (length < 0 || (size_t)length >= sizeof digits) {
        panic("to_string snprintf failed");
    }
    char* buf = (char*)mem_alloc((size_t)length + 1);
    if (buf == NULL) {
        panic("to_string alloc failed");
    }
    reml_string_register_owned_data(buf);
    memcpy(buf, digits, (size_t)length + 1);
    reml_string_t result = {buf, (int64_t)length};
    return reml_box_string(result);
}

/** Dispatches the `Lex.parseI64` method to its implementation. */
static void* reml_method_lex_parse_i64(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc < 1 || argv == NULL) {
        panic("Lex.parseI64 missing argument");
    }
    reml_string_t value = reml_unbox_string(argv[0]);
    int64_t radix = 10;
    if (argc >= 2) {
        radix = reml_unbox_i64(argv[1]);
    }
    return Lex_u002EparseI64(value, radix);
}

/** Dispatches the `Lex.parseU64` method to its implementation. */
static void* reml_method_lex_parse_u64(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc < 1 || argv == NULL) {
        panic("Lex.parseU64 missing argument");
    }
    reml_string_t value = reml_unbox_string(argv[0]);
    int64_t radix = 0;
    if (argc >= 2) {
        radix = reml_unbox_i64(argv[1]);
    }
    return Lex_u002EparseU64(value, radix);
}

/** Dispatches the `Lex.parseF64` method to its implementation. */
static void* reml_method_lex_parse_f64(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc < 1 || argv == NULL) {
        panic("Lex.parseF64 missing argument");
    }
    reml_string_t value = reml_unbox_string(argv[0]);
    return Lex_u002EparseF64(value);
}

/** Dispatches `Text.as_bytes` by passing the input string unchanged into the Bytes representation. */
static void* reml_method_text_as_bytes(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc < 1 || argv == NULL) {
        panic("Text.as_bytes missing argument");
    }
    return argv[0];
}

/** Minimal bridge that treats an ADT constructor with a payload as a closure. */
static void* reml_method_adt_payload_ctor(void* env, int64_t argc, void** argv) {
    if (env == NULL) {
        panic("ADT payload constructor env is null");
    }
    if (argc != 1 || argv == NULL) {
        panic("ADT payload constructor expects one argument");
    }
    return reml_adt_new((int32_t)reml_unbox_i64(env), argv[0]);
}

/** Dispatches `Map.from_list` by folding the list into a map. */
static void* reml_method_map_from_list(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc != 1 || argv == NULL) {
        panic("Map.from_list expects one argument");
    }

    void* map = Map_u002Eempty_map();
    void* entries = argv[0];
    if (entries == NULL) {
        return map;
    }

    uint32_t tag = reml_get_type_tag(entries);
    if (tag == REML_TAG_ARRAY) {
        reml_array_t* array = (reml_array_t*)entries;
        for (int64_t index = 0; index < array->len; index++) {
            void* pair_ptr = array->items[index];
            if (pair_ptr == NULL) {
                panic("Map.from_list pair is null");
            }
            uintptr_t key = (uintptr_t)reml_tuple_get(pair_ptr, 0);
            uintptr_t value = (uintptr_t)reml_tuple_get(pair_ptr, 1);
            void* next_map = Map_u002Einsert(map, key, value);
            dec_ref(map);
            map = next_map;
        }
        return map;
    }

    reml_list_node_t* node = (reml_list_node_t*)entries;
    while (node != NULL) {
        void* pair_ptr = node->head;
        if (pair_ptr == NULL) {
            panic("Map.from_list pair is null");
        }
        uintptr_t key = (uintptr_t)reml_tuple_get(pair_ptr, 0);
        uintptr_t value = (uintptr_t)reml_tuple_get(pair_ptr, 1);
        void* next_map = Map_u002Einsert(map, key, value);
        dec_ref(map);
        map = next_map;
        node = node->tail;
    }
    return map;
}

/** Dispatches `Set.from_list` by folding an array or list into a set. */
static void* reml_method_set_from_list(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc != 1 || argv == NULL) {
        panic("Set.from_list expects one argument");
    }
    return Set_u002Efrom_list(argv[0]);
}

/** Dispatches the `List.empty` method. */
static void* reml_method_list_empty(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    if (argc != 0) {
        panic("List.empty expects zero arguments");
    }
    return List_u002Eempty();
}

/** Dispatches the `List.singleton` method. */
static void* reml_method_list_singleton(void* env, int64_t argc, void** argv) {
    (void)env;
    if (argc != 1 || argv == NULL) {
        panic("List.singleton expects one argument");
    }
    return List_u002Epush_front(NULL, argv[0]);
}

/**
 * @brief Indexes an array, string, or list.
 * @param[in] target Value to index.
 * @param[in] index Nonnegative index.
 * @return Element at the index, or a pointer to the indexed byte for strings.
 */
void* reml_index_access(void* target, int64_t index) {
    if (target == NULL) {
        panic("index target is null");
    }
    if (index < 0) {
        panic("index out of bounds");
    }

    reml_object_header_t* header = REML_GET_HEADER(target);
    if ((header->type_tag & REML_TYPE_TAG_MASK) == REML_TAG_ARRAY) {
        reml_array_t* array = (reml_array_t*)target;
        if (array->items == NULL) {
            panic("index target array items is null");
        }
        if (index >= array->len) {
            panic("index out of bounds");
        }
        return array->items[index];
    }
    if ((header->type_tag & REML_TYPE_TAG_MASK) == REML_TAG_STRING) {
        reml_string_t* value = (reml_string_t*)target;
        if (value->data == NULL) {
            panic("index target string data is null");
        }
        if (index >= value->length) {
            panic("index out of bounds");
        }
        return (void*)(value->data + index);
    }

    reml_list_node_t* node = (reml_list_node_t*)target;
    int64_t cursor = index;
    while (node != NULL && cursor > 0) {
        node = node->tail;
        cursor--;
    }
    if (node == NULL) {
        panic("index out of bounds");
    }
    return node->head;
}

/**
 * @brief Resolves a field on a record, ADT, or built-in value.
 * @param[in] target Value to access.
 * @param[in] field Field name to resolve.
 * @return Field value, or NULL if it cannot be resolved.
 */
/**
 * Reports whether REML_DEBUG_FIELD_ACCESS is set to a non-empty value.
 *
 * The environment is read once. Field access is on the hot path of every
 * record and ADT read, so it must not call getenv each time.
 */
static bool reml_debug_field_access_enabled(void) {
    static atomic_int cached = -1;
    int state = atomic_load_explicit(&cached, memory_order_relaxed);
    if (state < 0) {
        const char* value = getenv("REML_DEBUG_FIELD_ACCESS");
        state = (value != NULL && value[0] != '\0') ? 1 : 0;
        atomic_store_explicit(&cached, state, memory_order_relaxed);
    }
    return state == 1;
}

bool reml_source_metadata_record_field_index(void* value, const char* field, int64_t* index_out);

static void* field_access(void* target, const char* field, const char* record_fallback) {
#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_field_access: target=%p field=%s\n",
            target, field ? field : "(null)");
#endif
    if (target == NULL) {
        return NULL;
    }
    if (field == NULL) {
        panic("field access field is null");
    }

    uint32_t tag = reml_get_type_tag(target);
    while (tag == REML_TAG_ADT) {
        reml_adt_t* adt = (reml_adt_t*)target;
        if (reml_debug_field_access_enabled()) {
            uint32_t payload_tag = adt->payload ? reml_get_type_tag(adt->payload) : 0;
            fprintf(stderr,
                    "[DEBUG] field_access: adt tag=%d payload=%p payload_tag=%u\n",
                    adt->tag, adt->payload, payload_tag);
        }
        if (adt->payload == NULL) {
            break;
        }
        target = adt->payload;
        tag = reml_get_type_tag(target);
    }
    if (reml_debug_field_access_enabled()) {
        fprintf(stderr, "[DEBUG] field_access: target=%p tag=%u field=%s\n",
                target, tag, field);
    }
    if (tag == REML_TAG_RECORD || tag == 0) {
        reml_record_t* record = (reml_record_t*)target;
        if (record->values == NULL || record->field_count <= 0) {
            return NULL;
        }
        int64_t cached_index = 0;
        if (reml_source_metadata_record_field_index(target, field, &cached_index)) {
            if (cached_index < record->field_count) {
                return record->values[cached_index];
            }
            panic("record source field index out of bounds");
        }
        reml_string_t source_schema = {0};
        if (reml_source_metadata_record(target, &source_schema)
            && source_schema.data != NULL
            && source_schema.length >= 0) {
            int64_t field_index = 0;
            int64_t start = 0;
            size_t requested_length = strlen(field);
            for (int64_t cursor = 0; cursor <= source_schema.length; cursor++) {
                bool boundary = cursor == source_schema.length
                    || (unsigned char)source_schema.data[cursor] == 0x1f;
                if (!boundary) {
                    continue;
                }
                int64_t length = cursor - start;
                if ((size_t)length == requested_length
                    && memcmp(source_schema.data + start, field, requested_length) == 0) {
                    if (field_index < record->field_count) {
                        return record->values[field_index];
                    }
                    panic("record source field index out of bounds");
                }
                field_index += 1;
                start = cursor + 1;
            }
        }
        if (record_fallback != NULL) {
            field = record_fallback;
        }
        if (strcmp(field, "added") == 0 && record->field_count > 0) {
            return record->values[0];
        }
        if ((strcmp(field, "modified") == 0 || strcmp(field, "changed") == 0)
            && record->field_count > 1) {
            return record->values[1];
        }
        if (strcmp(field, "removed") == 0) {
            if (record->field_count > 2) {
                return record->values[2];
            }
            if (record->field_count > 1) {
                return record->values[1];
            }
        }
        if (strcmp(field, "attributes") == 0 && record->field_count > 0) {
            return record->values[record->field_count - 1];
        }
        if (strcmp(field, "current") == 0 && record->field_count > 1) {
            return record->values[record->field_count - 2];
        }
        if (strcmp(field, "previous") == 0 && record->field_count > 2) {
            return record->values[record->field_count - 3];
        }
        if (strcmp(field, "data_type") == 0 && record->field_count > 0) {
            return record->values[0];
        }
        if (strcmp(field, "description") == 0 && record->field_count == 4
            && record->values[3] != NULL
            && reml_get_type_tag(record->values[3]) == REML_TAG_BOOL) {
            return record->values[1];
        }
        if (strcmp(field, "required") == 0 && record->field_count == 4
            && record->values[3] != NULL
            && reml_get_type_tag(record->values[3]) == REML_TAG_BOOL) {
            return record->values[3];
        }
        if (strcmp(field, "name") == 0) {
            if (record->field_count == 4 && record->values[3] != NULL
                && reml_get_type_tag(record->values[3]) == REML_TAG_BOOL
                && record->values[2] != NULL) {
                return record->values[2];
            }
            if (record->field_count == 2 && record->values[1] != NULL) {
                return record->values[1];
            }
            return record->values[0];
        }
        if (record->field_count == 3) {
            if (strcmp(field, "added") == 0) {
                return record->values[0];
            }
            if (strcmp(field, "removed") == 0) {
                return record->values[1];
            }
            if (strcmp(field, "modified") == 0 || strcmp(field, "changed") == 0) {
                return record->values[2];
            }
        }
        if (record->field_count == 4) {
            if (strcmp(field, "name") == 0) {
                return record->values[0];
            }
            if (strcmp(field, "previous") == 0) {
                return record->values[1];
            }
            if (strcmp(field, "current") == 0) {
                return record->values[2];
            }
            if (strcmp(field, "attributes") == 0) {
                return record->values[3];
            }
        }
        if (record->field_count == 2) {
            if (strcmp(field, "ast") == 0) {
                return record->values[0];
            }
            if (strcmp(field, "cst") == 0) {
                return record->values[1];
            }
            if (strcmp(field, "name") == 0) {
                return record->values[0];
            }
            if (strcmp(field, "data_type") == 0) {
                return record->values[1];
            }
        }
        if (record->field_count == 4
            && record->values[3] != NULL
            && reml_get_type_tag(record->values[3]) == REML_TAG_BOOL) {
            if (strcmp(field, "data_type") == 0) {
                return record->values[0];
            }
            if (strcmp(field, "description") == 0) {
                return record->values[1];
            }
            if (strcmp(field, "name") == 0) {
                return record->values[2];
            }
            if (strcmp(field, "required") == 0) {
                return record->values[3];
            }
        }
        char* end = NULL;
        long long index = strtoll(field, &end, 10);
        if (end == field || *end != '\0') {
            panic("record field name is not numeric");
        }
        if (index < 0 || index >= record->field_count) {
            panic("record field index out of bounds");
        }
        return record->values[index];
    }
    if (tag == REML_TAG_ADT) {
        reml_adt_t* adt = (reml_adt_t*)target;
        if (adt->payload == NULL) {
            if (strcmp(field, "Get") == 0) {
                return reml_adt_new(0, NULL);
            }
            if (strcmp(field, "Post") == 0) {
                return reml_adt_new(1, NULL);
            }
            if (strcmp(field, "Put") == 0) {
                return reml_adt_new(2, NULL);
            }
            if (strcmp(field, "Patch") == 0) {
                return reml_adt_new(3, NULL);
            }
            if (strcmp(field, "Delete") == 0) {
                return reml_adt_new(4, NULL);
            }
            if (strcmp(field, "Head") == 0) {
                return reml_adt_new(5, NULL);
            }
            if (strcmp(field, "Options") == 0) {
                return reml_adt_new(6, NULL);
            }
            if (strcmp(field, "InvalidScheme") == 0) {
                return reml_adt_new(0, NULL);
            }
            if (strcmp(field, "InvalidHost") == 0) {
                return reml_adt_new(1, NULL);
            }
            if (strcmp(field, "InvalidPort") == 0) {
                return reml_adt_new(2, NULL);
            }
            if (strcmp(field, "InvalidPath") == 0) {
                return reml_adt_new(3, NULL);
            }
            if (strcmp(field, "InvalidQuery") == 0) {
                return reml_adt_new(4, NULL);
            }
            if (strcmp(field, "InvalidFragment") == 0) {
                return reml_adt_new(5, NULL);
            }
            if (strcmp(field, "MissingAuthority") == 0) {
                return reml_adt_new(6, NULL);
            }
            if (strcmp(field, "UnsupportedScheme") == 0) {
                return reml_adt_new(7, NULL);
            }
            if (strcmp(field, "InvalidEncoding") == 0) {
                return reml_adt_new(8, NULL);
            }
            if (strcmp(field, "Timeout") == 0) {
                return reml_adt_new(0, NULL);
            }
            if (strcmp(field, "ConnectionFailed") == 0) {
                return reml_adt_new(1, NULL);
            }
            if (strcmp(field, "InvalidResponse") == 0) {
                return reml_adt_new(2, NULL);
            }
            if (strcmp(field, "RedirectLoop") == 0) {
                return reml_adt_new(3, NULL);
            }
            if (strcmp(field, "BodyTooLarge") == 0) {
                return reml_adt_new(4, NULL);
            }
            if (strcmp(field, "TlsUnavailable") == 0) {
                return reml_adt_new(5, NULL);
            }
            if (strcmp(field, "ProtocolViolation") == 0) {
                return reml_adt_new(6, NULL);
            }
            if (strcmp(field, "InvalidUrl") == 0) {
                return reml_adt_new(7, NULL);
            }
            if (strcmp(field, "DnsFailure") == 0) {
                return reml_adt_new(0, NULL);
            }
            if (strcmp(field, "ConnectionRefused") == 0) {
                return reml_adt_new(1, NULL);
            }
            if (strcmp(field, "ConnectionReset") == 0) {
                return reml_adt_new(2, NULL);
            }
            if (strcmp(field, "NetworkUnreachable") == 0) {
                return reml_adt_new(4, NULL);
            }
            if (strcmp(field, "InvalidAddress") == 0) {
                return reml_adt_new(5, NULL);
            }
            if (strcmp(field, "PermissionDenied") == 0) {
                return reml_adt_new(6, NULL);
            }
            if (strcmp(field, "Unsupported") == 0) {
                return reml_adt_new(8, NULL);
            }
            if (strcmp(field, "Null") == 0) {
                return reml_adt_new(0, NULL);
            }
            if (strcmp(field, "NFC") == 0) {
                return reml_adt_new(0, NULL);
            }
            if (strcmp(field, "NFD") == 0) {
                return reml_adt_new(1, NULL);
            }
            if (strcmp(field, "NFKC") == 0) {
                return reml_adt_new(2, NULL);
            }
            if (strcmp(field, "NFKD") == 0) {
                return reml_adt_new(3, NULL);
            }
            if (strcmp(field, "Bool") == 0) {
                return reml_closure_new(reml_box_i64(1), (void*)reml_method_adt_payload_ctor);
            }
            if (strcmp(field, "Number") == 0) {
                return reml_closure_new(reml_box_i64(2), (void*)reml_method_adt_payload_ctor);
            }
            if (strcmp(field, "String") == 0) {
                return reml_closure_new(reml_box_i64(3), (void*)reml_method_adt_payload_ctor);
            }
            if (strcmp(field, "Array") == 0) {
                return reml_closure_new(reml_box_i64(4), (void*)reml_method_adt_payload_ctor);
            }
            if (strcmp(field, "Object") == 0) {
                return reml_closure_new(reml_box_i64(5), (void*)reml_method_adt_payload_ctor);
            }
            if (adt->tag == 0 && strcmp(field, "empty") == 0) {
                return reml_closure_new(NULL, (void*)reml_method_list_empty);
            }
            if ((adt->tag == 0 || adt->tag == 2) && strcmp(field, "singleton") == 0) {
                return reml_closure_new(NULL, (void*)reml_method_list_singleton);
            }
            if (strcmp(field, "from_list") == 0) {
                if (adt->tag == 1) {
                    return reml_closure_new(NULL, (void*)reml_method_map_from_list);
                }
                if (adt->tag == 2) {
                    return reml_closure_new(NULL, (void*)reml_method_set_from_list);
                }
            }
            if (strcmp(field, "parseI64") == 0) {
                return reml_closure_new(NULL, (void*)reml_method_lex_parse_i64);
            }
            if (strcmp(field, "parseU64") == 0) {
                return reml_closure_new(NULL, (void*)reml_method_lex_parse_u64);
            }
            if (strcmp(field, "parseF64") == 0) {
                return reml_closure_new(NULL, (void*)reml_method_lex_parse_f64);
            }
            if (strcmp(field, "as_bytes") == 0) {
                return reml_closure_new(NULL, (void*)reml_method_text_as_bytes);
            }
        }
    }
    if (tag == REML_TAG_OP_LEVEL) {
        if (strcmp(field, "prefix") == 0) {
            return reml_closure_new(target, (void*)reml_op_level_prefix);
        }
        if (strcmp(field, "postfix") == 0) {
            return reml_closure_new(target, (void*)reml_op_level_postfix);
        }
        if (strcmp(field, "infixl") == 0) {
            return reml_closure_new(target, (void*)reml_op_level_infixl);
        }
        if (strcmp(field, "infixr") == 0) {
            return reml_closure_new(target, (void*)reml_op_level_infixr);
        }
        if (strcmp(field, "infixn") == 0) {
            return reml_closure_new(target, (void*)reml_op_level_infixn);
        }
        if (strcmp(field, "ternary") == 0) {
            return reml_closure_new(target, (void*)reml_op_level_ternary);
        }
        panic("op_level field not found");
    }
    if (tag == REML_TAG_CLOSURE) {
        reml_closure_t* closure = (reml_closure_t*)target;
        if (strcmp(field, "env") == 0) {
            return closure->env;
        }
        if (strcmp(field, "code_ptr") == 0) {
            return closure->code_ptr;
        }
        panic("closure field not found");
    }
    if (tag == REML_TAG_INT) {
        if (strcmp(field, "to_string") == 0) {
            return reml_closure_new(target, (void*)reml_method_to_string_i64);
        }
        panic("int field not found");
    }

    panic("field access type tag mismatch");
    return NULL;
}

void* reml_field_access(void* target, const char* field) {
    return field_access(target, field, NULL);
}

void* reml_record_pattern_field(void* target, const char* field, const char* legacy_index) {
    return field_access(target, field, legacy_index);
}

/**
 * @brief Invokes a closure and returns its result.
 * @param[in] callee Call target tagged `REML_TAG_CLOSURE`.
 * @param[in] argc Argument count.
 * @param[in] argv Argument array.
 * @return Value returned by the closure body.
 */
static void* call_closure(
    void* callee, int64_t argc, void** argv, void* layouts, bool owns_arguments
) {
    if (callee == NULL) {
        return NULL;
    }
    if (reml_get_type_tag(callee) != REML_TAG_CLOSURE) {
        panic("call callee is not closure");
    }
    reml_closure_t* closure = (reml_closure_t*)callee;
    if (closure->code_ptr == NULL) {
        panic("call code_ptr is null");
    }
    // 所有権を受けられるクロージャだけが、負の引数個数を通じて
    // argv の末尾にある所有権の表を見る。表は呼び出しごとに独立する。
    if (owns_arguments && closure->supports_owned_args) {
        argc = ~argc;
    }
    if (closure->needs_call_layouts) {
        typedef void* (*reml_layout_closure_fn)(void*, int64_t, void**, void*);
        reml_layout_closure_fn fn = (reml_layout_closure_fn)closure->code_ptr;
        if (closure->creator_layouts != NULL) {
            void* resolved = reml_raw_layout_bundle_resolve_v2(closure->creator_layouts, layouts);
            if (resolved == NULL) {
                panic("closure layouts have an undefined or duplicate entry");
            }
            void* result = fn(closure->env, argc, argv, resolved);
            dec_ref(resolved);
            return result;
        }
        if (layouts == NULL) {
            panic("layout-aware closure requires invocation layouts");
        }
        return fn(closure->env, argc, argv, layouts);
    }
    typedef void* (*reml_closure_fn)(void* env, int64_t argc, void** argv);
    reml_closure_fn fn = (reml_closure_fn)closure->code_ptr;
    return fn(closure->env, argc, argv);
}

void* reml_call_with_layouts_propagating_v1(
    void* callee, int64_t argc, void** argv, void* layouts
) {
    return call_closure(callee, argc, argv, layouts, false);
}

void reml_own_call_arg_v1(int64_t argc, void** argv, int64_t index) {
    if (argc < 0) {
        uint8_t* owned = argv[~argc];
        if (owned[index]) {
            owned[index] = 0;
            return;
        }
    }
    inc_ref(argv[index]);
}

void* reml_call_with_owned_args_v1(
    void* callee, int64_t argc, void** argv, void* layouts, bool propagating
) {
    uint64_t before = reml_panic_generation();
    void* result = call_closure(callee, argc, argv, layouts, true);
    uint8_t* owned = argv[argc];
    for (int64_t index = 0; index < argc; ++index) {
        if (owned[index]) {
            dec_ref(argv[index]);
        }
    }
    if (!propagating && reml_panic_generation() != before) {
        reml_panic_finish();
    }
    return result;
}

void* reml_call_propagating(void* callee, int64_t argc, void** argv) {
    return reml_call_with_layouts_propagating_v1(callee, argc, argv, NULL);
}

void* reml_call_with_layouts_v1(void* callee, int64_t argc, void** argv, void* layouts) {
    uint64_t before = reml_panic_generation();
    void* result = reml_call_with_layouts_propagating_v1(callee, argc, argv, layouts);
    if (reml_panic_generation() != before) {
        // C callers cannot interpret the temporary return value from generated code.
        reml_panic_finish();
    }
    return result;
}

void* reml_call(void* callee, int64_t argc, void** argv) {
    return reml_call_with_layouts_v1(callee, argc, argv, NULL);
}

bool reml_call_checked_v1(void* callee, int64_t argc, void** argv, void** result) {
    uint64_t before = reml_panic_generation();
    *result = reml_call_propagating(callee, argc, argv);
    if (reml_panic_generation() == before) {
        return true;
    }
    dec_ref(*result);
    *result = NULL;
    return false;
}

/** Selects the effect diagnostic destination from the environment. */
static reml_os_file_t reml_effect_log_file(int* should_close) {
    if (should_close == NULL) {
        return reml_os_stderr();
    }
    *should_close = 0;
    const char* log_path = getenv("REML_EFFECT_LOG_PATH");
    if (log_path == NULL || log_path[0] == '\0') {
        return reml_os_stderr();
    }
    reml_os_file_t file;
    if (reml_os_file_open_write(log_path, 0, &file) != REML_OS_SUCCESS) {
        return reml_os_stderr();
    }
    *should_close = 1;
    return file;
}

/**
 * @brief Emits a diagnostic event in `[diagnostic]` format.
 * @param[in] code Diagnostic code. NULL is printed as (null).
 * @param[in] message Diagnostic message. NULL is printed as an empty string.
 */
void reml_std_system_diagnostics_emit_effect(const char* code, const char* message) {
    const char* safe_code = code ? code : "(null)";
    const char* safe_message = message ? message : "";
    int should_close = 0;
    reml_os_file_t file = reml_effect_log_file(&should_close);
    char line_buffer[512];
    int length = snprintf(
        line_buffer,
        sizeof(line_buffer),
        "[diagnostic] %s %s\n",
        safe_code,
        safe_message
    );
    if (length > 0) {
        reml_os_file_write_all(&file, line_buffer, (size_t)length);
    }
    if (should_close) {
        reml_os_file_close(&file);
    }
}

/**
 * @brief Emits an audit event in `[audit]` format.
 * @param[in] event Audit event name. NULL is printed as (null).
 */
void reml_std_system_audit_emit_effect(const char* event) {
    const char* safe_event = event ? event : "(null)";
    int should_close = 0;
    reml_os_file_t file = reml_effect_log_file(&should_close);
    char line_buffer[256];
    int length = snprintf(
        line_buffer,
        sizeof(line_buffer),
        "[audit] %s\n",
        safe_event
    );
    if (length > 0) {
        reml_os_file_write_all(&file, line_buffer, (size_t)length);
    }
    if (should_close) {
        reml_os_file_close(&file);
    }
}

/**
 * @brief Emits an event with metadata in `[diagnostic]` format.
 * @param[in] code Diagnostic code.
 * @param[in] message Diagnostic message.
 * @param[in] metadata_json JSON to append. An empty value uses the ordinary diagnostic format.
 */
void reml_std_system_diagnostics_emit_effect_with_metadata(
    const char* code,
    const char* message,
    const char* metadata_json
) {
    if (metadata_json == NULL || metadata_json[0] == '\0') {
        reml_std_system_diagnostics_emit_effect(code, message);
        return;
    }
    const char* safe_code = code ? code : "(null)";
    const char* safe_message = message ? message : "";
    int should_close = 0;
    reml_os_file_t file = reml_effect_log_file(&should_close);
    char line_buffer[768];
    int length = snprintf(
        line_buffer,
        sizeof(line_buffer),
        "[diagnostic] %s %s meta=%s\n",
        safe_code,
        safe_message,
        metadata_json
    );
    if (length > 0) {
        reml_os_file_write_all(&file, line_buffer, (size_t)length);
    }
    if (should_close) {
        reml_os_file_close(&file);
    }
}

/**
 * @brief Emits an event with metadata in `[audit]` format.
 * @param[in] event Audit event name.
 * @param[in] metadata_json JSON to append. An empty value uses the ordinary audit format.
 */
void reml_std_system_audit_emit_effect_with_metadata(const char* event, const char* metadata_json) {
    if (metadata_json == NULL || metadata_json[0] == '\0') {
        reml_std_system_audit_emit_effect(event);
        return;
    }
    const char* safe_event = event ? event : "(null)";
    int length = snprintf(NULL, 0, "[audit] %s %s\n", safe_event, metadata_json);
    if (length < 0) return;
    char* line = malloc((size_t)length + 1U);
    if (line == NULL) return;
    snprintf(line, (size_t)length + 1U, "[audit] %s %s\n", safe_event, metadata_json);
    int should_close = 0;
    reml_os_file_t file = reml_effect_log_file(&should_close);
    reml_os_file_write_all(&file, line, (size_t)length);
    free(line);
    if (should_close) {
        reml_os_file_close(&file);
    }
}

/** Records an unhandled effect in the audit and diagnostic logs and aborts execution. */
static void reml_emit_unhandled_operation(const char* effect) {
    const char* label = effect != NULL ? effect : "(null)";
    reml_std_system_audit_emit_effect("effects.handler.unhandled_operation");
    char diag_buffer[256];
    snprintf(
        diag_buffer,
        sizeof(diag_buffer),
        "unhandled effect: %s",
        label
    );
    reml_std_system_diagnostics_emit_effect(
        "effects.handler.unhandled_operation",
        diag_buffer
    );
    panic("unhandled effect");
}

/** Holds the stack snapshot and resume payload for the perform continuation. */
typedef struct {
    jmp_buf env;
    uint8_t* stack_copy;
    size_t stack_size;
    uint8_t* stack_low;
    uint8_t* stack_high;
    void* resume_payload;
    const char* effect;
    reml_effect_defer_t* defer_top;
    reml_effect_defer_t* defer_tail;
    reml_effect_stack_mask_t* effect_masks;
    reml_effect_stack_mask_t* effect_mask_tail;
    bool partial_stack;
    struct reml_effect_handle_scope* handle_scope;
} reml_continuation_t;

/** Tracks the perform and handler continuations during a nested resume. */
typedef struct reml_active_resume {
    reml_continuation_t* perform_cont;
    reml_continuation_t* handler_cont;
    reml_continuation_t* completion_cont;
    reml_continuation_t* discard_return;
    void* resume_result;
    struct reml_effect_handle_scope* handle_scope;
    struct reml_active_resume* prev;
} reml_active_resume_t;

/** Handle boundary where a non-resuming handler discards the target continuation and returns. */
typedef struct reml_effect_handle_scope {
    jmp_buf env;
    void* result;
    size_t effect_depth;
    reml_effect_stack_mask_t* effect_mask_base;
    reml_effect_defer_t* defer_base;
    reml_active_resume_t* active_resume_base;
    reml_active_resume_t* completing_resume_base;
    struct reml_effect_handle_scope* prev;
} reml_effect_handle_scope_t;

/** Holds the setjmp return target and cleanup state during generator execution. */
typedef struct reml_generator_run {
    jmp_buf env;
    reml_generator_t* generator;
    uint8_t* stack_high;
    uint64_t id;
    struct reml_generator_run* previous;
    reml_effect_defer_t* defer_base;
} reml_generator_run_t;

static REML_THREAD_LOCAL uintptr_t g_stack_base = 0;
static REML_THREAD_LOCAL int g_stack_base_ready = 0;
static REML_THREAD_LOCAL reml_active_resume_t* g_active_resume = NULL;
static REML_THREAD_LOCAL reml_active_resume_t* g_completing_resume = NULL;
static REML_THREAD_LOCAL reml_effect_handle_scope_t* g_effect_handle_scope = NULL;
static REML_THREAD_LOCAL reml_effect_defer_t* g_root_effect_defer_top = NULL;
static REML_THREAD_LOCAL int g_async_scheduler_thread = 0;
static REML_THREAD_LOCAL bool g_async_select_candidate_thread = false;
static REML_THREAD_LOCAL reml_generator_run_t* g_generator_run = NULL;
static REML_THREAD_LOCAL uint64_t g_generator_run_seq = 1;
static const int64_t REML_ASYNC_OP_SLEEP_MS = 1;
static const int64_t REML_ASYNC_OP_WAIT_IO_MS = 2;
static const int64_t REML_ASYNC_OP_SLEEP_MS_CANCELABLE = 3;
static const int64_t REML_ASYNC_OP_CANCEL_AFTER_MS = 4;
static const int64_t REML_ASYNC_OP_TIMEOUT_MS = 5;
static const int64_t REML_ASYNC_TASK_TAG_VALUE = 1;
static const int64_t REML_ASYNC_TASK_TAG_HANDLE = 2;

static reml_effect_defer_t** reml_effect_defer_slot(void) {
    reml_fiber_context_t* fiber = reml_fiber_current();
    return fiber != NULL && fiber->fiber_id != 0
        ? &fiber->effect_defer_top
        : &g_root_effect_defer_top;
}

void reml_effect_defer_push(reml_effect_defer_t* defer, void (*action)(void*), void* env) {
    if (g_effect_handle_scope == NULL) {
        return;
    }
    reml_effect_defer_t** top = reml_effect_defer_slot();
    *defer = (reml_effect_defer_t){ *top, action, env };
    *top = defer;
}

void reml_effect_defer_pop(reml_effect_defer_t* defer) {
    reml_effect_defer_t** top = reml_effect_defer_slot();
    if (*top == defer) {
        *top = defer->previous;
    }
}

void reml_effect_defer_remove_v1(reml_effect_defer_t* defer) {
    if (defer == NULL) {
        return;
    }
    reml_effect_defer_t** entry = reml_effect_defer_slot();
    while (*entry != NULL) {
        if (*entry == defer) {
            *entry = defer->previous;
            return;
        }
        entry = &(*entry)->previous;
    }
}

void reml_effect_release_owner_slot_v1(void* env) {
    void** slot = env;
    void* owner = *slot;
    *slot = NULL;
    dec_ref(owner);
}

void reml_effect_release_string_slot_v1(void* env) {
    reml_string_t* slot = env;
    reml_string_t owner = *slot;
    *slot = (reml_string_t){0};
    reml_string_release(owner);
}

static void reml_effect_defer_unwind(reml_effect_defer_t* base) {
    reml_effect_defer_t** top = reml_effect_defer_slot();
    while (*top != base && *top != NULL) {
        reml_effect_defer_t* defer = *top;
        *top = defer->previous;
        reml_panic_cleanup_enter();
        defer->action(defer->env);
        reml_panic_cleanup_leave();
    }
}

/** Estimates the top of the current thread's stack. */
static uintptr_t reml_detect_stack_base(uint8_t* stack_low) {
    if (stack_low == NULL) {
        return 0;
    }
#if defined(__APPLE__)
    uintptr_t stack_base = (uintptr_t)pthread_get_stackaddr_np(pthread_self());
    if (stack_base >= (uintptr_t)stack_low) {
        return stack_base;
    }
#elif defined(__linux__)
    pthread_attr_t attr;
    if (pthread_getattr_np(pthread_self(), &attr) == 0) {
        void* stack_addr = NULL;
        size_t stack_size = 0;
        if (pthread_attr_getstack(&attr, &stack_addr, &stack_size) == 0
            && stack_addr != NULL
            && stack_size > 0) {
            uintptr_t stack_base = (uintptr_t)((uint8_t*)stack_addr + stack_size);
            pthread_attr_destroy(&attr);
            if (stack_base >= (uintptr_t)stack_low) {
                return stack_base;
            }
        } else {
            pthread_attr_destroy(&attr);
        }
    }
#elif defined(REML_PLATFORM_WINDOWS)
    ULONG_PTR stack_low_limit = 0;
    ULONG_PTR stack_high_limit = 0;
    GetCurrentThreadStackLimits(&stack_low_limit, &stack_high_limit);
    if (stack_high_limit >= (ULONG_PTR)stack_low) {
        return (uintptr_t)stack_high_limit;
    }
#endif
    return (uintptr_t)stack_low;
}

/**
 * @brief Sets the stack base address used for continuation snapshots.
 * @param[in] stack_base Address treated as the top of the current thread's stack.
 */
void reml_effect_stack_set_stack_base(void* stack_base) {
    g_stack_base = (uintptr_t)stack_base;
    g_stack_base_ready = 1;
}

/** Installs a stack boundary for one C export call and returns the previous boundary. */
void* reml_effect_stack_swap_stack_base_v1(void* stack_base) {
    void* previous = g_stack_base_ready ? (void*)g_stack_base : NULL;
    g_stack_base = (uintptr_t)stack_base;
    g_stack_base_ready = stack_base != NULL;
    return previous;
}

/** Allocates and initializes an empty continuation on the heap. */
static reml_continuation_t* reml_continuation_new(void) {
    reml_continuation_t* cont =
        (reml_continuation_t*)malloc(sizeof(reml_continuation_t));
    if (cont == NULL) {
        panic("continuation allocation failed");
    }
    memset(cont, 0, sizeof(reml_continuation_t));
    return cont;
}

/** Frees the continuation and its stack copy. */
static void reml_continuation_free(reml_continuation_t* cont) {
    if (cont == NULL) {
        return;
    }
    if (cont->stack_copy != NULL) {
        free(cont->stack_copy);
    }
    free(cont);
}

/** Creates a node for the active resume chain. */
static reml_active_resume_t* reml_active_resume_new(
    reml_continuation_t* perform_cont,
    reml_continuation_t* handler_cont,
    reml_active_resume_t* prev
) {
    reml_active_resume_t* active =
        (reml_active_resume_t*)malloc(sizeof(reml_active_resume_t));
    if (active == NULL) {
        panic("active resume allocation failed");
    }
    active->perform_cont = perform_cont;
    active->handler_cont = handler_cont;
    active->completion_cont = NULL;
    active->discard_return = NULL;
    active->resume_result = NULL;
    active->handle_scope = perform_cont->handle_scope;
    active->prev = prev;
    return active;
}

/** Destroys an active resume node and its continuations. */
static void reml_active_resume_free(reml_active_resume_t* active) {
    if (active == NULL) {
        return;
    }
    if (active->perform_cont != NULL) {
        reml_continuation_free(active->perform_cont);
        active->perform_cont = NULL;
    }
    if (active->handler_cont != NULL) {
        reml_continuation_free(active->handler_cont);
        active->handler_cont = NULL;
    }
    if (active->completion_cont != NULL) {
        reml_continuation_free(active->completion_cont);
        active->completion_cont = NULL;
    }
    reml_continuation_free(active->discard_return);
    free(active);
}

/** Reads REML_DEBUG_RESUME to determine whether resume debugging is enabled. */
static int reml_debug_resume_enabled(void) {
    const char* flag = getenv("REML_DEBUG_RESUME");
    if (flag == NULL || flag[0] == '\0') {
        return 0;
    }
    if (strcmp(flag, "1") == 0 || strcmp(flag, "true") == 0 || strcmp(flag, "TRUE") == 0) {
        return 1;
    }
    return 0;
}

/** Returns the effect name label used in continuation logs. */
static const char* reml_continuation_label(reml_continuation_t* cont) {
    if (cont == NULL) {
        return "(null)";
    }
    if (cont->effect != NULL) {
        return cont->effect;
    }
    return "(unknown)";
}

#if defined(__clang__)
#define REML_NO_SANITIZE_ADDRESS __attribute__((no_sanitize("address")))
#else
#define REML_NO_SANITIZE_ADDRESS
#endif

/** Copies the custom stack slice directly, including its ASan redzones. */
static REML_NO_SANITIZE_ADDRESS void reml_stack_copy_uninstrumented(
    uint8_t* destination,
    const uint8_t* source,
    size_t size
) {
    volatile uint8_t* output = destination;
    const volatile uint8_t* input = source;
    for (size_t index = 0; index < size; index += 1) {
        output[index] = input[index];
    }
}

/** Copies the current stack slice into the continuation. */
static REML_NO_SANITIZE_ADDRESS void reml_continuation_snapshot_between(
    reml_continuation_t* cont,
    uint8_t* stack_low,
    uint8_t* stack_high
) {
    cont->partial_stack = stack_high != NULL;
    if (stack_high == NULL) {
        if (!g_stack_base_ready) {
            g_stack_base = reml_detect_stack_base(stack_low);
            g_stack_base_ready = 1;
        }
        stack_high = (uint8_t*)g_stack_base;
    }
    cont->stack_low = stack_low;
    cont->stack_high = stack_high;
    if (cont->stack_high < cont->stack_low) {
        panic("stack base is below current stack pointer");
    }
    reml_effect_defer_t* defer = *reml_effect_defer_slot();
    reml_effect_stack_mask_t* mask = *reml_effect_stack_mask_slot();
    if (cont->partial_stack) {
        // A generator's caller can change between pulls. Save only its own registrations.
        for (; defer != NULL && (uintptr_t)defer < (uintptr_t)stack_high; defer = defer->previous) {
            if (cont->defer_top == NULL) {
                cont->defer_top = defer;
            }
            cont->defer_tail = defer;
        }
        for (; mask != NULL && (uintptr_t)mask < (uintptr_t)stack_high; mask = mask->previous) {
            if (cont->effect_masks == NULL) {
                cont->effect_masks = mask;
            }
            cont->effect_mask_tail = mask;
        }
    } else {
        cont->defer_top = defer;
        cont->effect_masks = mask;
    }
    cont->stack_size = (size_t)(cont->stack_high - cont->stack_low);
    cont->stack_copy = (uint8_t*)malloc(cont->stack_size);
    if (cont->stack_copy == NULL) {
        panic("stack copy allocation failed");
    }
    if (reml_debug_resume_enabled()) {
        fprintf(stderr,
                "[DEBUG] snapshot: cont=%p effect=%s low=%p high=%p size=%zu copy=%p\n",
                (void*)cont,
                reml_continuation_label(cont),
                (void*)cont->stack_low,
                (void*)cont->stack_high,
                cont->stack_size,
                (void*)cont->stack_copy);
    }
    reml_stack_copy_uninstrumented(cont->stack_copy, cont->stack_low, cont->stack_size);
}

static void reml_continuation_snapshot(reml_continuation_t* cont, uint8_t* stack_low) {
    reml_continuation_snapshot_between(cont, stack_low, NULL);
}

#if defined(_MSC_VER)
#define REML_NOINLINE __declspec(noinline)
#elif defined(__GNUC__) || defined(__clang__)
#define REML_NOINLINE __attribute__((noinline))
#else
#define REML_NOINLINE
#endif

/** Restores the saved stack slice and resumes the continuation with `longjmp`. */
static REML_NOINLINE REML_NO_SANITIZE_ADDRESS void reml_resume_restore(
    reml_continuation_t* cont
) {
    volatile uint8_t buffer[4096];
    (void)buffer;
    if ((uint8_t*)&buffer[0] > cont->stack_low) {
        reml_resume_restore(cont);
        return;
    }
    if (reml_debug_resume_enabled()) {
        fprintf(stderr,
                "[DEBUG] restore: cont=%p effect=%s low=%p size=%zu copy=%p\n",
                (void*)cont,
                reml_continuation_label(cont),
                (void*)cont->stack_low,
                cont->stack_size,
                (void*)cont->stack_copy);
    }
    reml_stack_copy_uninstrumented(cont->stack_low, cont->stack_copy, cont->stack_size);
    reml_effect_defer_t** top = reml_effect_defer_slot();
    reml_effect_stack_mask_t** masks = reml_effect_stack_mask_slot();
    if (!cont->partial_stack) {
        *top = cont->defer_top;
        *masks = cont->effect_masks;
    } else {
        if (cont->defer_tail != NULL) {
            cont->defer_tail->previous = *top;
            *top = cont->defer_top;
        }
        if (cont->effect_mask_tail != NULL) {
            cont->effect_mask_tail->previous = *masks;
            *masks = cont->effect_masks;
        }
    }
    longjmp(cont->env, 1);
}

/** 外側のハンドラが放棄する範囲に含まれる、内側の再開かを調べる。 */
static bool reml_effect_scope_inside(
    reml_effect_handle_scope_t* scope,
    reml_effect_handle_scope_t* boundary
) {
    if (scope == NULL || boundary == NULL) {
        return false;
    }
    for (scope = scope->prev; scope != NULL; scope = scope->prev) {
        if (scope == boundary) {
            return true;
        }
    }
    return false;
}

/** 待機中の操作節のスタックを復元し、後始末だけを実行させる。 */
static void reml_discard_active_handler(reml_active_resume_t* active) {
    reml_effect_defer_unwind(active->handle_scope->defer_base);
    uint8_t stack_marker = 0;
    reml_continuation_t* back = reml_continuation_new();
    back->effect = "resume.discard";
    reml_continuation_snapshot(back, &stack_marker);
    if (setjmp(back->env) == 0) {
        active->discard_return = back;
        reml_resume_restore(active->handler_cont);
    }
    reml_active_resume_free(active);
}

/** 操作節が保持する、一度も再開されなかった中断計算の後始末。 */
static void reml_effect_discard_perform(void* env) {
    reml_resume_frame_t* frame = (reml_resume_frame_t*)env;
    if (frame->resumed != 0 || frame->data == NULL) {
        return;
    }
    reml_continuation_t* cont = (reml_continuation_t*)frame->data;
    reml_effect_handle_scope_t* boundary = cont->handle_scope;
    frame->resumed = 1;
    frame->data = NULL;
    reml_effect_defer_t** top = reml_effect_defer_slot();
    reml_effect_defer_t* base = *top;
    reml_effect_stack_mask_t** masks = reml_effect_stack_mask_slot();
    reml_effect_stack_mask_t* previous_masks = *masks;
    *top = cont->defer_top;
    *masks = cont->effect_masks;
    reml_continuation_free(cont);
    while (g_active_resume != NULL
            && reml_effect_scope_inside(g_active_resume->handle_scope, boundary)) {
        reml_discard_active_handler(g_active_resume);
    }
    reml_effect_defer_unwind(base);
    *masks = previous_masks;
}

/** 操作節ごと放棄されたとき、中断した計算を片付けて再開用フレームも解放する。 */
static void reml_effect_drop_resume_frame(void* env) {
    reml_effect_discard_perform(env);
    mem_free(env);
}

/** Checks whether the given effect allows reentrant resume. */
static int reml_reentrant_resume_allowed(const char* effect) {
    if (effect != NULL
        && (strcmp(effect, "effect.generator.yield") == 0
            || strcmp(effect, "Generator::yield") == 0
            || strcmp(effect, "Generator.yield") == 0)) {
        return 1;
    }
    if (reml_std_system_runtime_capability_reentrant_resume_allowed != NULL) {
        return reml_std_system_runtime_capability_reentrant_resume_allowed(effect) != 0;
    }
    return 0;
}

/** Reads the environment flag that controls reentrant async resume. */
static int reml_async_reentrant_resume_enabled(void) {
    const char* flag = getenv("REML_ASYNC_REENTRANT_RESUME");
    if (flag == NULL || flag[0] == '\0') {
        return 0;
    }
    if (strcmp(flag, "1") == 0 || strcmp(flag, "true") == 0 || strcmp(flag, "TRUE") == 0) {
        return 1;
    }
    return 0;
}

/** Checks whether the current thread is an async scheduler thread. */
static int reml_async_in_scheduler_thread(void) {
    return g_async_scheduler_thread != 0;
}

/**
 * @brief Sets the async scheduler flag for the current thread.
 * @param[in] enabled A nonzero value sets the flag, and zero clears it.
 */
void reml_std_concurrency_task_set_scheduler_thread(int enabled) {
    g_async_scheduler_thread = enabled != 0 ? 1 : 0;
    reml_effect_stack_use_thread_local(g_async_scheduler_thread);
}

/** Trampoline that resumes the perform continuation from an async resume frame. */
static void* reml_resume_trampoline_async(reml_resume_frame_t* frame, void* payload) {
    if (frame == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "async resume frame is null"
        );
        panic("async resume frame is null");
    }
    reml_continuation_t* perform_cont = (reml_continuation_t*)frame->data;
    if (perform_cont == NULL || perform_cont->stack_copy == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "async resume continuation is missing"
        );
        panic("async resume continuation is null");
    }
    frame->data = NULL;
    perform_cont->resume_payload = payload;
    reml_resume_restore(perform_cont);
    return NULL;
}

/** Trampoline that resumes the perform continuation from a simple resume frame. */
static void* reml_resume_trampoline_simple(reml_resume_frame_t* frame, void* payload) {
    if (frame == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume frame is null"
        );
        panic("resume frame is null");
    }
    reml_continuation_t* perform_cont = (reml_continuation_t*)frame->data;
    if (perform_cont == NULL || perform_cont->stack_copy == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume continuation is missing"
        );
        panic("resume continuation is null");
    }
    frame->data = NULL;
    perform_cont->resume_payload = payload;
    reml_resume_restore(perform_cont);
    return NULL;
}

/**
 * @brief Creates a resume frame containing a function pointer and data.
 * @param[in] fn Function to call when resuming.
 * @param[in] data Internal data passed to the resume function.
 * @return Initialized resume frame.
 */
reml_resume_frame_t* reml_resume_frame_new(reml_resume_fn fn, void* data) {
    if (fn == NULL) {
        panic("resume frame fn is null");
    }
    reml_resume_frame_t* frame =
        (reml_resume_frame_t*)mem_alloc(sizeof(reml_resume_frame_t));
    frame->fn = fn;
    frame->data = data;
    frame->resume_id = 0;
    frame->resumed = 0;
    return frame;
}

/**
 * @brief Resumes the perform continuation while tracking active resumes.
 * @param[in] frame Resume frame to run.
 * @param[in] payload Value passed to the perform continuation.
 * @return Resume result delivered when control returns to the handler.
 */
void* reml_resume_trampoline(reml_resume_frame_t* frame, void* payload) {
    if (frame == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume frame is null"
        );
        panic("resume frame is null");
    }
    reml_continuation_t* perform_cont = (reml_continuation_t*)frame->data;
    if (perform_cont == NULL || perform_cont->stack_copy == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume continuation is missing"
        );
        panic("resume continuation is null");
    }
    uint8_t stack_marker = 0;
    reml_continuation_t* handler_cont = reml_continuation_new();
    handler_cont->effect = "resume.handler";
    reml_continuation_snapshot(handler_cont, &stack_marker);
    int resumed = setjmp(handler_cont->env);
    if (resumed != 0) {
        reml_active_resume_t* active = g_active_resume;
        if (active == NULL) {
            panic("resume returned without active state");
        }
        if (active->discard_return != NULL) {
            g_active_resume = active->prev;
            reml_effect_defer_unwind(active->handle_scope->defer_base);
            reml_resume_restore(active->discard_return);
            return NULL;
        }
        void* result = active->resume_result;
        reml_active_resume_t* prev = active->prev;
        g_active_resume = prev;
        g_completing_resume = active;
        return result;
    }
    g_active_resume = reml_active_resume_new(perform_cont, handler_cont, g_active_resume);
    frame->data = NULL;
    perform_cont->resume_payload = payload;
    reml_resume_restore(perform_cont);
    return NULL;
}

/**
 * @brief Converts the public resume pointer to a frame and resumes it once.
 * @param[in] resume_ptr Opaque pointer to a `reml_resume_frame_t`.
 * @param[in] payload Value passed to the resume function.
 * @return Value returned by the frame's resume function.
 */
void* reml_resume_invoke(void* resume_ptr, void* payload) {
    if (resume_ptr == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume called with null frame"
        );
        panic("resume frame is null");
    }
    reml_resume_frame_t* frame = (reml_resume_frame_t*)resume_ptr;
    if (frame->resumed != 0) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume called more than once (multi-shot resume is not supported)"
        );
        panic("resume frame already used");
    }
    frame->resumed = 1;
    if (frame->fn == NULL) {
        panic("resume frame fn is null");
    }
    void* result = frame->fn(frame, payload);
    frame->data = NULL;
    return result;
}

/** Allocates a completion continuation for the active resume when needed. */
static int reml_resume_capture_completion_if_needed(
    reml_active_resume_t* active,
    void** completed
) {
    if (completed != NULL) {
        *completed = NULL;
    }
    if (active == NULL) {
        return 0;
    }
    if (active->completion_cont != NULL) {
        return 0;
    }
    uint8_t stack_marker = 0;
    reml_continuation_t* completion_cont = reml_continuation_new();
    completion_cont->effect = "resume.completion";
    reml_continuation_snapshot(completion_cont, &stack_marker);
    int resumed = setjmp(completion_cont->env);
    if (resumed != 0) {
        void* result = completion_cont->resume_payload;
        reml_continuation_free(completion_cont);
        if (completed != NULL) {
            *completed = result;
        }
        return 1;
    }
    active->completion_cont = completion_cont;
    return 0;
}

/** Returns the root node of the active resume chain. */
static reml_active_resume_t* reml_active_resume_root(reml_active_resume_t* active) {
    reml_active_resume_t* root = active;
    while (root != NULL && root->prev != NULL
            && root->prev->handle_scope == root->handle_scope) {
        root = root->prev;
    }
    return root;
}

/** Returns a value to the handler of the given active resume. */
static void* reml_resume_deliver_to_handler(reml_active_resume_t* active, void* value) {
    if (active == NULL) {
        return value;
    }
    active->resume_result = value;
    reml_continuation_t* handler_cont = active->handler_cont;
    reml_continuation_t* perform_cont = active->perform_cont;
    active->perform_cont = NULL;
    if (perform_cont != NULL) {
        reml_continuation_free(perform_cont);
    }
    reml_resume_restore(handler_cont);
    return NULL;
}

/**
 * @brief Returns the completion value to the handler during an active resume and otherwise returns the input.
 * @param[in] value Value to return.
 * @return The input value if no resume is active, or NULL when returning to the handler.
 */
void* reml_std_concurrency_task_resume_return_if_needed(void* value) {
    if (g_active_resume == NULL) {
        return value;
    }
    reml_active_resume_t* active = g_active_resume;
    reml_active_resume_t* root = reml_active_resume_root(active);
    void* completed = NULL;
    if (reml_resume_capture_completion_if_needed(root, &completed)) {
        return completed;
    }
    return reml_resume_deliver_to_handler(active, value);
}

void* reml_effect_resume_return_if_needed(void* scope, void* value) {
    if (g_active_resume == NULL || g_active_resume->handle_scope != scope) {
        return value;
    }
    return reml_std_concurrency_task_resume_return_if_needed(value);
}

/**
 * @brief Delivers the operation handler's result to the resume completion target instead of the original perform site.
 * @param[in] value Value produced by the operation handler.
 * @return NULL after delivery to an outer active resume, or the delivered result on normal return.
 */
static void* reml_complete_resumed_handler_result(void* value) {
    reml_active_resume_t* active = g_completing_resume;
    if (active == NULL) {
        return value;
    }
    g_completing_resume = NULL;
    reml_active_resume_t* prev = active->prev;
    bool shares_scope = prev != NULL && prev->handle_scope == active->handle_scope;
    reml_continuation_t* completion_cont = active->completion_cont;
    active->completion_cont = NULL;
    reml_active_resume_free(active);
    if (completion_cont == NULL) {
        return shares_scope ? reml_resume_deliver_to_handler(prev, value) : value;
    }
    completion_cont->resume_payload = value;
    reml_resume_restore(completion_cont);
    return NULL;
}

/** Rewinds the active resume chain to the point where the handle scope was entered. */
static void reml_effect_handle_unwind_resumes(reml_effect_handle_scope_t* scope) {
    while (g_active_resume != scope->active_resume_base) {
        reml_active_resume_t* active = g_active_resume;
        if (active == NULL) {
            break;
        }
        g_active_resume = active->prev;
        active->prev = NULL;
        reml_active_resume_free(active);
    }
    g_active_resume = scope->active_resume_base;
    g_completing_resume = scope->completing_resume_base;
}

/** Delivers the result of a non-resuming operation handler to the corresponding handle boundary. */
static REML_NOINLINE void reml_effect_handle_abort(void* scope_ptr, void* value) {
    reml_effect_handle_scope_t* scope = (reml_effect_handle_scope_t*)scope_ptr;
    if (scope == NULL) {
        panic("effect handler scope is null");
    }
    reml_effect_defer_unwind(scope->defer_base);
    // 同じ handle への再開を待つ操作節には、放棄の結果を resume の値として返す。
    reml_active_resume_t* active = g_active_resume;
    if (active != NULL && active->handle_scope == scope) {
        void* completed = NULL;
        if (!reml_resume_capture_completion_if_needed(reml_active_resume_root(active), &completed)) {
            (void)reml_resume_deliver_to_handler(active, value);
        }
        value = completed;
    }
    scope->result = value;
    longjmp(scope->env, 1);
}

/**
 * @brief Runs the target in a delimited handle scope.
 * @param[in] target Target function that takes the scope and captured environment.
 * @param[in] env_ptr Captured environment of the target.
 * @param[out] escape Request of the target to leave the enclosing function or loop. May be NULL.
 * @return Normal target result or the abort value of a non-resuming handler.
 */
static void* reml_effect_handle_run_scope(
    reml_effect_handle_target_fn target, void* env_ptr, reml_handle_escape_t* escape
) {
    if (target == NULL) {
        panic("effect handle target is null");
    }
    reml_effect_handle_scope_t* scope =
        (reml_effect_handle_scope_t*)malloc(sizeof(reml_effect_handle_scope_t));
    if (scope == NULL) {
        panic("effect handle scope allocation failed");
    }
    memset(scope, 0, sizeof(reml_effect_handle_scope_t));
    // 外側のハンドラがこの handle ごと放棄すると、下の free には到達しない。
    reml_effect_defer_t cleanup;
    reml_effect_defer_push(&cleanup, free, scope);
    scope->effect_depth = reml_effect_stack_depth();
    scope->effect_mask_base = *reml_effect_stack_mask_slot();
    scope->defer_base = *reml_effect_defer_slot();
    scope->active_resume_base = g_active_resume;
    scope->completing_resume_base = g_completing_resume;
    scope->prev = g_effect_handle_scope;
    g_effect_handle_scope = scope;
    int aborted = setjmp(scope->env);
    if (aborted == 0) {
        void* result = target(scope, env_ptr);
        // 対象計算が panic で途中から戻ると、完了値を届ける処理を通らない。
        // 再開を待つ操作節へ戻し、節の後始末を実行させる。
        result = reml_effect_resume_return_if_needed(scope, result);
        reml_effect_stack_unwind_to(scope->effect_depth);
        *reml_effect_stack_mask_slot() = scope->effect_mask_base;
        g_effect_handle_scope = scope->prev;
        reml_effect_defer_pop(&cleanup);
        if (escape != NULL) {
            reml_effect_handle_take_escape(scope, escape);
        }
        free(scope);
        return result;
    }
    void* result = scope->result;
    reml_effect_stack_unwind_to(scope->effect_depth);
    *reml_effect_stack_mask_slot() = scope->effect_mask_base;
    reml_effect_handle_unwind_resumes(scope);
    g_effect_handle_scope = scope->prev;
    reml_effect_defer_pop(&cleanup);
    if (escape != NULL) {
        reml_effect_handle_take_escape(scope, escape);
    }
    free(scope);
    return result;
}

void* reml_effect_handle_run(reml_effect_handle_target_fn target, void* env_ptr) {
    return reml_effect_handle_run_scope(target, env_ptr, NULL);
}

void* reml_effect_handle_run_escaping_v1(
    reml_effect_handle_target_fn target, void* env_ptr, reml_handle_escape_t* escape
) {
    reml_effect_defer_t cleanup;
    reml_effect_defer_push(&cleanup, dec_ref, env_ptr);
    void* result = reml_effect_handle_run_scope(target, env_ptr, escape);
    reml_effect_defer_pop(&cleanup);
    dec_ref(env_ptr);
    return result;
}

void* reml_effect_handle_run_owned_v1(reml_effect_handle_target_fn target, void* env_ptr) {
    return reml_effect_handle_run_escaping_v1(target, env_ptr, NULL);
}

/**
 * @brief Destroys the resume frame and its retained continuation data.
 * @param[in] frame Frame to destroy. A null pointer is a no-op.
 */
void reml_resume_frame_dispose(reml_resume_frame_t* frame) {
    if (frame == NULL) {
        return;
    }
    if (frame->data != NULL) {
        reml_continuation_free((reml_continuation_t*)frame->data);
        frame->data = NULL;
    }
    mem_free(frame);
}

/** Returns the currently running generator context. */
static reml_generator_run_t* reml_generator_run_current(void) {
    return g_generator_run;
}

/** Safely destroys the resume frame after the generator no longer needs it. */
static void reml_generator_dispose_resume_if_needed(reml_generator_run_t* run) {
    if (run == NULL
        || run->generator == NULL
        || run->generator->resume_to_dispose == NULL) {
        return;
    }
    reml_resume_frame_dispose(run->generator->resume_to_dispose);
    run->generator->resume_to_dispose = NULL;
}

/** Handles a generator yield at the perform site, creates the resume slot, and returns to the caller. */
static void* reml_generator_yield_perform(const char* effect, void* payload, bool owned) {
    reml_generator_run_t* run = reml_generator_run_current();
    if (run == NULL || run->generator == NULL) {
        const char* label = effect != NULL ? effect : "effect.generator.yield";
        if (owned) {
            dec_ref(payload);
        }
        reml_emit_unhandled_operation(label);
        return NULL;
    }
    reml_generator_t* generator = run->generator;
    if (generator->resume_slot != NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "generator yield while previous resume slot is active"
        );
        panic("generator yield while resume slot is active");
    }
    if (generator->last_value != NULL) {
        dec_ref(generator->last_value);
        generator->last_value = NULL;
    }
    reml_continuation_t* cont = reml_continuation_new();
    cont->effect = "effect.generator.yield";
    uint8_t* stack_high = (uint8_t*)generator->stack_high;
    if (stack_high == NULL) {
        stack_high = run->stack_high;
        generator->stack_high = stack_high;
    }
#if !defined(_MSC_VER) || !defined(_M_X64)
    uint8_t stack_marker = 0;
    reml_continuation_snapshot_between(cont, &stack_marker, stack_high);
#endif
    int resumed = setjmp(cont->env);
    if (resumed != 0) {
        void* result = cont->resume_payload;
        reml_continuation_free(cont);
        reml_generator_dispose_resume_if_needed(run);
        return result;
    }
#if defined(_MSC_VER) && defined(_M_X64)
    // Restore the stack from the saved stack pointer, including the Win64 parameter home area.
    uint64_t stack_pointer;
    memcpy(&stack_pointer, (const char*)cont->env + offsetof(_JUMP_BUFFER, Rsp),
        sizeof(stack_pointer));
    // SEH unwinding cannot resume a restored frame.
    // Leave run->env intact so control can return normally to the caller.
    const uint64_t frame = 0;
    memcpy((char*)cont->env + offsetof(_JUMP_BUFFER, Frame), &frame, sizeof(frame));
    reml_continuation_snapshot_between(cont, (uint8_t*)(uintptr_t)stack_pointer, stack_high);
#endif
    reml_resume_frame_t* resume_frame =
        reml_resume_frame_new(reml_resume_trampoline_simple, cont);
    generator->resume_slot = resume_frame;
    generator->last_value = payload;
    if (!owned && payload != NULL) {
        inc_ref(payload);
    }
    reml_generator_dispose_resume_if_needed(run);
    longjmp(run->env, 1);
    return NULL;
}

void reml_generator_yield_owned(void* payload) {
    (void)reml_generator_yield_perform("effect.generator.yield", payload, true);
}

/**
 * @brief Creates a generator object that holds the execution state for a thunk.
 * @param[in] thunk Generator body closure.
 * @return Initialized generator object.
 */
void* reml_generator_new(void* thunk) {
    if (thunk == NULL) {
        panic("generator thunk is null");
    }
    reml_generator_t* generator = (reml_generator_t*)mem_alloc(sizeof(reml_generator_t));
    reml_set_type_tag(generator, REML_TAG_GENERATOR);
    generator->thunk = thunk;
    generator->resume_slot = NULL;
    generator->resume_to_dispose = NULL;
    generator->last_value = NULL;
    generator->stack_high = NULL;
    generator->done = 0;
    inc_ref(thunk);
    return generator;
}

/**
 * @brief Advances a generator and transfers ownership of the yielded value.
 * @param[in] generator_ptr Generator object.
 * @param[out] value Next yielded value, which may be NULL.
 * @return Whether a value was yielded.
 */
bool reml_generator_pull(void* generator_ptr, void** value) {
    *value = NULL;
    if (generator_ptr == NULL) {
        panic("generator next target is null");
    }
    reml_generator_t* generator = (reml_generator_t*)generator_ptr;
    if (generator->done != 0) {
        return false;
    }
    reml_generator_run_t run;
    run.generator = generator;
    uint8_t stack_marker = 0;
    run.stack_high = &stack_marker;
    run.id = g_generator_run_seq++;
    run.previous = g_generator_run;
    run.defer_base = *reml_effect_defer_slot();
    g_generator_run = &run;
    int resumed = setjmp(run.env);
    if (resumed != 0) {
        reml_generator_dispose_resume_if_needed(&run);
        g_generator_run = run.previous;
        *reml_effect_defer_slot() = run.defer_base;
        *value = generator->last_value;
        generator->last_value = NULL;
        return generator->done == 0;
    }
    if (generator->resume_slot != NULL) {
        reml_resume_frame_t* resume = generator->resume_slot;
        generator->resume_slot = NULL;
        generator->resume_to_dispose = resume;
        (void)reml_resume_invoke(resume, NULL);
        reml_generator_dispose_resume_if_needed(&run);
    } else if (generator->thunk != NULL) {
        (void)reml_call(generator->thunk, 0, NULL);
    }
    reml_generator_run_t* current_run = reml_generator_run_current();
    if (current_run != NULL && current_run->id != run.id) {
        generator->done = 1;
        generator->stack_high = NULL;
        longjmp(current_run->env, 1);
    }
    g_generator_run = run.previous;
    generator->done = 1;
    generator->stack_high = NULL;
    return false;
}

void* reml_generator_next(void* generator_ptr) {
    void* value = NULL;
    (void)reml_generator_pull(generator_ptr, &value);
    return value;
}

/**
 * @brief Releases the generator's resume slot, retained value, and thunk reference.
 * @param[in] generator_ptr Generator to destroy. A null pointer is a no-op.
 */
void reml_generator_drop(void* generator_ptr) {
    if (generator_ptr == NULL) {
        return;
    }
    reml_generator_t* generator = (reml_generator_t*)generator_ptr;
    if (generator->resume_slot != NULL) {
        reml_resume_frame_dispose(generator->resume_slot);
        generator->resume_slot = NULL;
    }
    if (generator->resume_to_dispose != NULL) {
        reml_resume_frame_dispose(generator->resume_to_dispose);
        generator->resume_to_dispose = NULL;
    }
    if (generator->last_value != NULL) {
        dec_ref(generator->last_value);
        generator->last_value = NULL;
    }
    generator->stack_high = NULL;
    if (generator->thunk != NULL) {
        dec_ref(generator->thunk);
        generator->thunk = NULL;
    }
    generator->done = 1;
}

/** Queue entry that hands a resume call to a downstream thread. */
typedef struct reml_async_resume_job {
    void* resume_ptr;
    void* value;
    struct reml_async_resume_job* next;
} reml_async_resume_job_t;

static reml_async_resume_job_t* g_async_resume_head = NULL;
static reml_async_resume_job_t* g_async_resume_tail = NULL;
static pthread_mutex_t g_async_resume_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_async_resume_cond = PTHREAD_COND_INITIALIZER;

/** Queue entry for a resume request to run on the scheduler thread. */
typedef struct reml_async_scheduler_job {
    void* resume_ptr;
    void* payload;
    uint64_t scope_id;
    struct reml_async_scheduler_job* next;
} reml_async_scheduler_job_t;

static reml_async_scheduler_job_t* g_async_scheduler_head = NULL;
static reml_async_scheduler_job_t* g_async_scheduler_tail = NULL;
static pthread_mutex_t g_async_scheduler_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_async_scheduler_cond = PTHREAD_COND_INITIALIZER;
static pthread_t g_async_scheduler_thread_id;
static int g_async_scheduler_started = 0;
static int g_async_scheduler_enabled = -1;

/** Internal state for an async task's execution and result. */
typedef struct reml_async_task {
    uint64_t id;
    uint64_t scope_id;
    const char* spawn_site;
    int cleanup_state;
    bool started;
    int completed;
    uint64_t completed_at_ns;
    int joined;
    int orphan_reported;
    bool discard_result;
    void* cancel_token;
    bool cancel_requested;
    bool scope_cancel_requested;
    reml_string_t cancel_reason;
    void* queued_payload;
    void* failure;
    void* result;
    struct reml_async_task* next;
    bool scoped_member;   /* task_scope.spawn で起動した子 */
    bool dispatched;   /* ワーカーへ渡したタスク。正常終了前に完了を待つ */
    uint64_t awaited_task;   /* 完了を待っている子。取消しの要求をこの子へ伝える */
    enum {
        REML_TASK_DETACHED = 0,
        REML_TASK_SPAWNED,       /* `spawn`。`panic` を `scope` へ知らせる */
        REML_TASK_SPAWNED_TRY,   /* `try spawn`。`Err` も `scope` へ知らせる */
        REML_TASK_RACE_ARM,      /* `race` の枝。最初の完了を `race` へ知らせる */
    } structure;
    int64_t race_index;
    bool failure_taken;   /* 失敗を `scope` が引き取った */
} reml_async_task_t;

/** 実行中の `scope` か `race`。始めたスレッドの上で入れ子になる。 */
typedef struct reml_scope_frame {
    uint64_t scope_id;
    struct reml_scope_frame* outer;   /* 同じタスクの、外側の `scope` */
    struct reml_scope_frame* next;    /* `g_scope_frames` の次 */
    atomic_bool failed;
    void* failure;    /* 最初に `panic` した子の失敗 */
    void* returned;   /* `try spawn` の子が最初に返した `Err` */
    size_t cleanup_depth;       /* 始めたときの後始末の深さ */
    uint64_t panic_generation;  /* 始めたときの `panic` の状態 */
    int64_t race_count;
    uint64_t race_winner;
} reml_scope_frame_t;

static reml_scope_frame_t* g_scope_frames = NULL;
static REML_THREAD_LOCAL reml_scope_frame_t* g_scope_innermost = NULL;
/* 選んだ枝の結果。`race_wait` が置き、直後の `race_take` が取り出す。 */
static REML_THREAD_LOCAL void* g_race_value = NULL;
static REML_THREAD_LOCAL void* g_race_failure = NULL;

typedef struct {
    reml_resume_frame_t frame;
    uint64_t task_id;
} reml_async_task_frame_t;

static reml_async_task_t* g_async_task_head = NULL;
static pthread_mutex_t g_async_task_mutex = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t g_async_task_completed = PTHREAD_COND_INITIALIZER;
static REML_THREAD_LOCAL reml_async_task_t* g_async_task_running = NULL;
/* Number of threads currently inside `reml_async_task_run` or a `scope`. While it is zero no
 * wait can be interrupted, so cancellation polling can return without touching thread-local storage
 * (which costs a function call per access on some platforms). A thread's own increment is
 * sequenced before its own polls, so a thread that runs a task always observes a non-zero value. */
static atomic_int g_async_task_running_threads = 0;
static int g_async_task_atexit_registered = 0;
static REML_THREAD_LOCAL uint64_t g_async_task_scope_current = 0;

static void reml_async_task_run(reml_async_task_t* task, void* payload, void* (*resolve)(void*));

/** A waiting worker may run its queued dependency without using another worker. */
static bool reml_async_task_run_queued_locked(reml_async_task_t* task) {
    if (task->started) {
        return false;
    }
    task->started = true;
    void* payload = task->queued_payload;
    task->queued_payload = NULL;
    inc_ref(payload);
    uint64_t previous_scope = g_async_task_scope_current;
    g_async_task_scope_current = task->scope_id;
    size_t depth = task->dispatched ? reml_effect_stack_depth() : 0;
    pthread_mutex_unlock(&g_async_task_mutex);
    // ワーカーへ渡した子を待ち合わせ側で実行するときは、待ち合わせ側のハンドラを見せない。
    reml_effect_stack_mask_t** masks = reml_effect_stack_mask_slot();
    reml_effect_stack_mask_t mask;
    if (depth > 0) {
        mask = (reml_effect_stack_mask_t){reml_effect_stack_current(), 0, depth, *masks};
        *masks = &mask;
    }
    reml_async_task_run(task, payload, reml_async_resolve_payload);
    if (depth > 0) {
        *masks = mask.previous;
    }
    dec_ref(payload);
    g_async_task_scope_current = previous_scope;
    pthread_mutex_lock(&g_async_task_mutex);
    return true;
}
static uint64_t g_async_task_seq = 1;
static uint64_t g_async_task_scope_seq = 1;

/** Internal state for async task scope settings and counters. */
typedef struct reml_async_task_scope {
    uint64_t id;
    uint64_t parent_id;
    int closed;
    char origin[64];
    int64_t pending_count;
    int64_t join_timeout_ms;
    int cancel_on_timeout;
    int64_t cleanup_joined;
    int64_t cleanup_cancelled;
    int64_t cleanup_leaked;
    struct reml_async_task_scope* next;
} reml_async_task_scope_t;

static reml_async_task_scope_t* g_async_task_scope_head = NULL;

/** Bounded ring buffer that briefly retains completed scope statistics without heap owners. */
typedef struct reml_async_task_scope_tombstone {
    uint64_t id;
    int64_t cleanup_joined;
    int64_t cleanup_cancelled;
    int64_t cleanup_leaked;
} reml_async_task_scope_tombstone_t;

#define REML_ASYNC_TASK_SCOPE_TOMBSTONE_CAPACITY 64
static reml_async_task_scope_tombstone_t
    g_async_task_scope_tombstones[REML_ASYNC_TASK_SCOPE_TOMBSTONE_CAPACITY];
static size_t g_async_task_scope_tombstone_next = 0;

/** Internal constants classifying async task cleanup results. */
enum {
    REML_ASYNC_TASK_CLEANUP_PENDING = 0,
    REML_ASYNC_TASK_CLEANUP_JOINED = 1,
    REML_ASYNC_TASK_CLEANUP_CANCELLED = 2,
    REML_ASYNC_TASK_CLEANUP_LEAKED = 3,
};

/** Reads a task scope environment variable as int64, falling back to the default if invalid. */
static int64_t reml_async_task_scope_env_i64(const char* name, int64_t fallback) {
    if (name == NULL || name[0] == '\0') {
        return fallback;
    }
    const char* value = getenv(name);
    if (value == NULL || value[0] == '\0') {
        return fallback;
    }
    char* end = NULL;
    long long parsed = strtoll(value, &end, 10);
    if (end == value || *end != '\0') {
        return fallback;
    }
    return (int64_t)parsed;
}

/** Reads a task scope environment variable as a boolean, falling back to the default if invalid. */
static int reml_async_task_scope_env_bool(const char* name, int fallback) {
    if (name == NULL || name[0] == '\0') {
        return fallback;
    }
    const char* value = getenv(name);
    if (value == NULL || value[0] == '\0') {
        return fallback;
    }
    if (strcmp(value, "1") == 0 || strcmp(value, "true") == 0 || strcmp(value, "TRUE") == 0) {
        return 1;
    }
    if (strcmp(value, "0") == 0 || strcmp(value, "false") == 0 || strcmp(value, "FALSE") == 0) {
        return 0;
    }
    return fallback;
}

/** Reads the monotonic clock in milliseconds. */
static uint64_t reml_async_monotonic_ms(void) {
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0) {
        return 0;
    }
    return (uint64_t)now.tv_sec * 1000ULL + (uint64_t)(now.tv_nsec / 1000000ULL);
}

static bool reml_async_read_monotonic_ns(uint64_t* output) {
    struct timespec now;
    if (clock_gettime(CLOCK_MONOTONIC, &now) != 0) {
        return false;
    }
    *output = (uint64_t)now.tv_sec * 1000000000ULL + (uint64_t)now.tv_nsec;
    return true;
}

static int reml_async_try_duration_ms(void* value, int64_t* out_ms);
static int reml_async_try_nonnegative_duration_ms(void* value, int64_t* out_ms);

/** Constructs a public AsyncError result in the requested record layout. */
static void* reml_async_error_result(
    int32_t kind_tag, const char* message, bool structural_errors
) {
    if (message == NULL) {
        message = "task scope error";
    }
    void* kind = reml_adt_new(kind_tag, NULL);
    reml_string_t text = {message, (int64_t)strlen(message)};
    void* boxed_message = reml_box_string(text);
    void* cause = List_u002Eempty();
    void* metadata = Map_u002Eempty_map();
    void* native_fields[5] = {kind, boxed_message, NULL, cause, metadata};
    void* structural_fields[5] = {cause, kind, boxed_message, metadata, NULL};
    void* error = reml_record_from(5, structural_errors ? structural_fields : native_fields);
    dec_ref(kind);
    dec_ref(boxed_message);
    dec_ref(cause);
    dec_ref(metadata);
    return reml_result_err_payload(error);
}

/** Keeps the scope body's error and prepends the incomplete cleanup to its cause list. */
static void* reml_async_task_scope_add_cleanup_cause(void* primary_result) {
    reml_record_t* primary = reml_adt_payload(primary_result);
    if (primary == NULL || reml_get_type_tag(primary) != REML_TAG_RECORD
        || primary->field_count != 5 || primary->values == NULL) {
        return primary_result;
    }
    const char* message = "task scope cleanup incomplete";
    void* kind = reml_adt_new(14, NULL); /* CleanupIncomplete */
    void* text = reml_box_string((reml_string_t){message, (int64_t)strlen(message)});
    void* metadata = Map_u002Eempty_map();
    void* origin = reml_adt_new(0, NULL); /* Task */
    void* fields[] = {kind, text, metadata, origin, NULL};
    void* link = reml_record_from(5, fields);
    void* cause = List_u002Epush_front(primary->values[0], link);
    void* error_fields[5];
    memcpy(error_fields, primary->values, sizeof(error_fields));
    error_fields[0] = cause;
    void* error = reml_record_from(5, error_fields);
    dec_ref(kind);
    dec_ref(text);
    dec_ref(metadata);
    dec_ref(origin);
    dec_ref(link);
    dec_ref(cause);
    dec_ref(primary_result);
    return reml_result_err_payload(error);
}

/** Converts the registered task runtime's AsyncError at the LLVM structural boundary. */
void* reml_native_async_error_to_structural_v1(void* result) {
    reml_record_t* native = reml_adt_payload(result);
    if (native == NULL || reml_get_type_tag(native) != REML_TAG_RECORD
        || native->field_count != 5 || native->values == NULL) {
        return result;
    }
    void** values = native->values;
    void* causes = List_u002Eempty();
    for (reml_list_node_t* node = values[3]; node != NULL; node = node->tail) {
        reml_record_t* link = node->head;
        void** native_link = link->values;
        void* link_fields[] = {
            native_link[0], native_link[1], native_link[4], native_link[2], native_link[3],
        };
        void* structural_link = reml_record_from(5, link_fields);
        void* next = List_u002Epush_back(causes, structural_link);
        dec_ref(causes);
        dec_ref(structural_link);
        causes = next;
    }
    void* fields[] = {causes, values[0], values[1], values[4], values[2]};
    void* error = reml_record_from(5, fields);
    reml_string_t diagnostic;
    if (reml_private_diagnostic_lookup(native, &diagnostic)) {
        reml_private_diagnostic_register(error, diagnostic.data, diagnostic.length);
    }
    dec_ref(causes);
    dec_ref(result);
    return reml_result_err_payload(error);
}

/** Reads the scope options record and applies settings such as the join timeout. */
static int reml_async_task_scope_apply_options(
    reml_async_task_scope_t* scope,
    void* options_value,
    const char* default_origin
) {
    if (scope == NULL) {
        return 0;
    }
    scope->join_timeout_ms = -1;
    scope->cancel_on_timeout = -1;
    if (default_origin != NULL && default_origin[0] != '\0') {
        snprintf(scope->origin, sizeof(scope->origin), "%s", default_origin);
    }
    if (options_value == NULL) {
        return 1;
    }
    if (reml_get_type_tag(options_value) != REML_TAG_RECORD) {
        return 0;
    }
    reml_record_t* record = (reml_record_t*)options_value;
    if (record->field_count != 3 || record->values == NULL) {
        return 0;
    }
    /* The canonical physical order of TaskScopeOptions is by layoutIndex:
     * [join_timeout, cancel_on_timeout, origin]. */
    void** values = record->values;
    void* join_value = values[0];
    int64_t join_ms = 0;
    if (join_value != NULL) {
        if (!reml_async_try_nonnegative_duration_ms(join_value, &join_ms)) {
            return 0;
        }
        scope->join_timeout_ms = join_ms;
    }
    void* cancel_value = values[1];
    if (cancel_value == NULL || reml_get_type_tag(cancel_value) != REML_TAG_BOOL) {
        return 0;
    }
    scope->cancel_on_timeout = reml_unbox_bool(cancel_value) ? 1 : 0;
    void* origin_value = values[2];
    if (origin_value != NULL) {
        if (reml_get_type_tag(origin_value) != REML_TAG_STRING) {
            return 0;
        }
        reml_string_t origin = reml_unbox_string(origin_value);
        if (origin.length < 0 || (origin.length > 0 && origin.data == NULL)) {
            return 0;
        }
        if (origin.length > 0) {
            int length = (int)origin.length;
            if (length >= (int)sizeof(scope->origin)) {
                length = (int)sizeof(scope->origin) - 1;
            }
            snprintf(scope->origin, sizeof(scope->origin), "%.*s", length, origin.data);
        }
    }
    return 1;
}

/** Internal cancellation token representation shared by the sleep and cancellation APIs. */
typedef struct reml_async_cancel_token {
    pthread_mutex_t mutex;
    int cancelled;
} reml_async_cancel_token_t;

/** Async utility that sleeps for the given number of milliseconds. */
static void reml_async_sleep_internal(int64_t ms) {
    if (ms <= 0) {
        return;
    }
    struct timespec req;
    req.tv_sec = (time_t)(ms / 1000);
    req.tv_nsec = (long)((ms % 1000) * 1000000L);
    nanosleep(&req, NULL);
}

/** Looks up a scope by ID in the scope list while holding the lock. */
static reml_async_task_scope_t* reml_async_task_scope_find_locked(uint64_t scope_id) {
    reml_async_task_scope_t* cursor = g_async_task_scope_head;
    while (cursor != NULL) {
        if (cursor->id == scope_id) {
            return cursor;
        }
        cursor = cursor->next;
    }
    return NULL;
}

static reml_async_task_scope_tombstone_t* reml_async_task_scope_tombstone_find_locked(
    uint64_t scope_id
) {
    for (size_t index = 0; index < REML_ASYNC_TASK_SCOPE_TOMBSTONE_CAPACITY; index++) {
        if (g_async_task_scope_tombstones[index].id == scope_id) {
            return &g_async_task_scope_tombstones[index];
        }
    }
    return NULL;
}

static void reml_async_task_scope_reclaim_locked(uint64_t scope_id) {
    reml_async_task_scope_t** link = &g_async_task_scope_head;
    while (*link != NULL) {
        reml_async_task_scope_t* scope = *link;
        if (scope->id != scope_id) {
            link = &scope->next;
            continue;
        }
        reml_async_task_scope_tombstone_t* tombstone =
            &g_async_task_scope_tombstones[g_async_task_scope_tombstone_next];
        g_async_task_scope_tombstone_next =
            (g_async_task_scope_tombstone_next + 1) % REML_ASYNC_TASK_SCOPE_TOMBSTONE_CAPACITY;
        tombstone->id = scope->id;
        tombstone->cleanup_joined = scope->cleanup_joined;
        tombstone->cleanup_cancelled = scope->cleanup_cancelled;
        tombstone->cleanup_leaked = scope->cleanup_leaked;
        *link = scope->next;
        mem_free(scope);
        return;
    }
}

/** Registers a scope while holding the lock, updating and returning an existing entry if present. */
static reml_async_task_scope_t* reml_async_task_scope_register_locked(
    uint64_t scope_id,
    const char* origin
) {
    if (scope_id == 0) {
        return NULL;
    }
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    if (scope != NULL) {
        if (origin != NULL && origin[0] != '\0') {
            snprintf(scope->origin, sizeof(scope->origin), "%s", origin);
        }
        return scope;
    }
    scope = (reml_async_task_scope_t*)mem_alloc(sizeof(reml_async_task_scope_t));
    if (scope == NULL) {
        panic("async task scope allocation failed");
    }
    memset(scope, 0, sizeof(reml_async_task_scope_t));
    scope->id = scope_id;
    scope->join_timeout_ms = -1;
    scope->cancel_on_timeout = -1;
    if (origin != NULL && origin[0] != '\0') {
        snprintf(scope->origin, sizeof(scope->origin), "%s", origin);
    }
    scope->next = g_async_task_scope_head;
    g_async_task_scope_head = scope;
    return scope;
}

/** Updates scope cleanup counters while holding the lock. */
static void reml_async_task_scope_record_cleanup_locked(uint64_t scope_id, int cleanup_state) {
    if (scope_id == 0) {
        return;
    }
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    if (scope == NULL) {
        return;
    }
    if (cleanup_state == REML_ASYNC_TASK_CLEANUP_JOINED) {
        scope->cleanup_joined++;
        return;
    }
    if (cleanup_state == REML_ASYNC_TASK_CLEANUP_CANCELLED) {
        scope->cleanup_cancelled++;
        return;
    }
    if (cleanup_state == REML_ASYNC_TASK_CLEANUP_LEAKED) {
        scope->cleanup_leaked++;
        return;
    }
}

/** Returns a scope state label from the pending task count. */
static const char* reml_async_task_scope_state(int64_t pending) {
    return pending > 0 ? "pending" : "done";
}

/** Builds the diagnostic metadata JSON for a scope cleanup event. */
static void reml_async_task_scope_build_metadata(
    char* buffer,
    size_t buffer_len,
    uint64_t scope_id,
    int64_t pending,
    const char* cleanup
) {
    const char* state = reml_async_task_scope_state(pending);
    const char* safe_cleanup = cleanup != NULL ? cleanup : "joined";
    snprintf(
        buffer,
        buffer_len,
        "{\"event.kind\":\"async.task_scope.cleanup\",\"task.scope_id\":%" PRIu64
        ",\"task.state\":\"%s\",\"task.cleanup\":\"%s\",\"task.pending_count\":%" PRId64 "}",
        scope_id,
        state,
        safe_cleanup,
        pending
    );
}

/** Emits counts of unjoined tasks as audit and diagnostic events. */
static void reml_async_task_scope_emit_unjoined(
    uint64_t scope_id,
    int64_t total,
    int64_t completed,
    int64_t pending,
    const char* detail
) {
    if (total <= 0) {
        return;
    }
    char meta_buffer[256];
    reml_async_task_scope_build_metadata(
        meta_buffer,
        sizeof(meta_buffer),
        scope_id,
        pending,
        "leaked"
    );
    reml_std_system_audit_emit_effect_with_metadata("effects.async.task_unjoined", meta_buffer);
    char diag_buffer[320];
    snprintf(
        diag_buffer,
        sizeof(diag_buffer),
        "scope=%" PRIu64 " unjoined async tasks: total=%" PRId64 " completed=%" PRId64
        " pending=%" PRId64 " detail=%s",
        scope_id,
        total,
        completed,
        pending,
        detail != NULL ? detail : "scope_cleanup"
    );
    reml_std_system_diagnostics_emit_effect_with_metadata("effects.async.task_unjoined", diag_buffer, meta_buffer);
}

/**
 * @brief Performs an async sleep for a duration in milliseconds.
 * @param[in] ms Sleep duration in milliseconds.
 * @return Always zero.
 */
int reml_std_concurrency_task_sleep_ms(int64_t ms) {
    reml_async_sleep_internal(ms);
    return 0;
}

/**
 * @brief Sleeps for a duration in milliseconds as a fallback for asynchronous I/O waits.
 * @param[in] ms Sleep duration in milliseconds.
 * @return Always zero.
 */
int reml_std_concurrency_task_wait_io_ms(int64_t ms) {
    reml_async_sleep_internal(ms);
    return 0;
}

/** Scans unjoined tasks and emits leak diagnostics at process exit. */
static void reml_async_task_report_leaks(void) {
    size_t total = 0;
    size_t completed = 0;
    size_t pending = 0;
    pthread_mutex_lock(&g_async_task_mutex);
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->joined || task->discard_result) {
            continue;
        }
        if (!task->orphan_reported) {
            task->orphan_reported = 1;
            task->cleanup_state = REML_ASYNC_TASK_CLEANUP_LEAKED;
            reml_async_task_scope_record_cleanup_locked(
                task->scope_id,
                REML_ASYNC_TASK_CLEANUP_LEAKED
            );
        }
        total++;
        if (task->completed) {
            completed++;
        } else {
            pending++;
        }
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (total == 0) {
        return;
    }
    reml_std_system_audit_emit_effect("effects.async.task_unjoined");
    char diag_buffer[256];
    snprintf(
        diag_buffer,
        sizeof(diag_buffer),
        "unjoined async tasks detected: total=%zu completed=%zu pending=%zu",
        total,
        completed,
        pending
    );
    reml_std_system_diagnostics_emit_effect("effects.async.task_unjoined", diag_buffer);
}

/** Registers an async task in the global list and installs the exit hook if needed. */
static void reml_async_task_register(reml_async_task_t* task) {
    if (task == NULL) {
        return;
    }
    pthread_mutex_lock(&g_async_task_mutex);
    task->id = g_async_task_seq++;
    if (task->scope_id != 0) {
        reml_async_task_scope_t* scope =
            reml_async_task_scope_register_locked(task->scope_id, task->spawn_site);
        if (scope != NULL) {
            scope->pending_count++;
            task->spawn_site = scope->origin;
        }
    }
    task->next = g_async_task_head;
    g_async_task_head = task;
    if (!g_async_task_atexit_registered) {
        atexit(reml_async_task_report_leaks);
        g_async_task_atexit_registered = 1;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
}

/** Looks for the given task pointer in the task list while holding the lock. */
static reml_async_task_t* reml_async_task_lookup_locked(uint64_t id) {
    for (reml_async_task_t* cursor = g_async_task_head; cursor != NULL; cursor = cursor->next) {
        if (cursor->id == id) {
            return cursor;
        }
    }
    return NULL;
}

/** Detaches the task from the list and updates scope counters while holding the lock. */
static void reml_async_task_detach_locked(reml_async_task_t* task) {
    if (task == NULL) {
        return;
    }
    reml_async_task_t** cursor = &g_async_task_head;
    while (*cursor != NULL) {
        if (*cursor == task) {
            *cursor = task->next;
            task->next = NULL;
            if (task->scope_id != 0) {
                reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(task->scope_id);
                if (scope != NULL && scope->pending_count > 0) {
                    scope->pending_count--;
                }
                reml_async_task_scope_record_cleanup_locked(task->scope_id, task->cleanup_state);
            }
            return;
        }
        cursor = &((*cursor)->next);
    }
}

/** タスクの結果が引き取られなかった場合も、レジストリの所有参照を解放する。 */
static void reml_async_task_dispose(reml_async_task_t* task) {
    if (task->cancel_reason.data) {
        reml_string_release(task->cancel_reason);
    }
    reml_panic_dispose_task_failure(task->failure);
    dec_ref(task->result);
    mem_free(task);
}

/**
 * @brief Creates an async cancellation token.
 * @return Newly created cancellation token.
 */
void* reml_std_concurrency_task_cancel_token_new(void) {
    reml_async_cancel_token_t* token =
        (reml_async_cancel_token_t*)malloc(sizeof(reml_async_cancel_token_t));
    if (token == NULL) {
        panic("async cancel token allocation failed");
    }
    if (pthread_mutex_init(&token->mutex, NULL) != 0) {
        free(token);
        panic("async cancel token mutex init failed");
    }
    token->cancelled = 0;
    return token;
}

/**
 * @brief Destroys a cancellation token.
 * @param[in] token_ptr Token to destroy.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_free(void* token_ptr) {
    reml_async_cancel_token_t* token = (reml_async_cancel_token_t*)token_ptr;
    if (token == NULL) {
        return 0;
    }
    pthread_mutex_destroy(&token->mutex);
    free(token);
    return 0;
}

/**
 * @brief Marks a cancellation token as canceled.
 * @param[in] token_ptr Token to cancel.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_cancel(void* token_ptr) {
    reml_async_cancel_token_t* token = (reml_async_cancel_token_t*)token_ptr;
    if (token == NULL) {
        return 0;
    }
    pthread_mutex_lock(&token->mutex);
    token->cancelled = 1;
    pthread_mutex_unlock(&token->mutex);
    return 0;
}

/** Checks whether the token is canceled in a thread-safe manner. */
static int reml_async_cancel_token_is_cancelled(void* token_ptr) {
    reml_async_cancel_token_t* token = (reml_async_cancel_token_t*)token_ptr;
    if (token == NULL) {
        return 0;
    }
    pthread_mutex_lock(&token->mutex);
    int cancelled = token->cancelled;
    pthread_mutex_unlock(&token->mutex);
    return cancelled;
}

/**
 * @brief Sleeps in short intervals so cancellation can interrupt the wait.
 * @param[in] ms Sleep duration in milliseconds.
 * @param[in] token_ptr Token to check for cancellation.
 * @return One if canceled before the end of the wait, zero otherwise.
 */
int reml_std_concurrency_task_sleep_ms_cancelable(int64_t ms, void* token_ptr) {
    /*
     * Legacy fallback boundary:
     * - When async_scheduler.rs is active (time/metrics with the scheduler),
     *   the Rust implementation using ClockProvider takes precedence.
     * - This C fallback supports compatibility and configurations without the scheduler.
     */
    const int64_t step_ms = 5;
    int64_t remaining = ms;
    while (remaining > 0) {
        if (reml_async_cancel_token_is_cancelled(token_ptr)) {
            return 1;
        }
        int64_t chunk = remaining > step_ms ? step_ms : remaining;
        reml_async_sleep_internal(chunk);
        remaining -= chunk;
    }
    return reml_async_cancel_token_is_cancelled(token_ptr) ? 1 : 0;
}

/** Holds the delay and token passed to the cancel-after thread. */
typedef struct reml_async_cancel_after_ctx {
    int64_t ms;
    void* token_ptr;
} reml_async_cancel_after_ctx_t;

/** Worker thread that waits for the delay and then cancels the token. */
static void* reml_async_cancel_after_thread_main(void* arg) {
    reml_async_cancel_after_ctx_t* ctx = (reml_async_cancel_after_ctx_t*)arg;
    if (ctx != NULL) {
        reml_async_sleep_internal(ctx->ms);
        reml_std_concurrency_task_cancel_token_cancel(ctx->token_ptr);
        free(ctx);
    }
    return NULL;
}

/**
 * @brief Starts an async timer that cancels the token after a delay in milliseconds.
 * @param[in] ms Delay before cancellation in milliseconds.
 * @param[in] token_ptr Token to cancel.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_after_ms(int64_t ms, void* token_ptr) {
    /*
     * Legacy fallback boundary:
     * - async_scheduler.rs handles the ClockProvider-based cancellation timer.
     * - Use this function in compatibility mode when the scheduler path is unavailable.
     */
    reml_async_cancel_after_ctx_t* ctx =
        (reml_async_cancel_after_ctx_t*)malloc(sizeof(reml_async_cancel_after_ctx_t));
    if (ctx == NULL) {
        panic("async cancel thread allocation failed");
    }
    ctx->ms = ms;
    ctx->token_ptr = token_ptr;
    pthread_t thread;
    if (pthread_create(&thread, NULL, reml_async_cancel_after_thread_main, ctx) != 0) {
        free(ctx);
        panic("async cancel thread spawn failed");
    }
    pthread_detach(thread);
    return 0;
}

/** Creates an initial async task and registers it globally. */
static reml_async_task_t* reml_async_task_new(void* payload, bool started) {
    reml_async_task_t* task = (reml_async_task_t*)mem_alloc(sizeof(reml_async_task_t));
    if (task == NULL) {
        panic("async task allocation failed");
    }
    task->id = 0;
    task->scope_id = g_async_task_scope_current;
    task->spawn_site = "effect.async.spawn";
    task->cleanup_state = REML_ASYNC_TASK_CLEANUP_PENDING;
    task->started = started;
    task->completed = 0;
    task->completed_at_ns = 0;
    task->joined = 0;
    task->orphan_reported = 0;
    task->discard_result = false;
    task->cancel_token = NULL;
    task->cancel_requested = false;
    task->cancel_reason = (reml_string_t){0};
    task->scope_cancel_requested = false;
    task->scoped_member = false;
    task->dispatched = false;
    task->awaited_task = 0;
    task->structure = REML_TASK_DETACHED;
    task->race_index = 0;
    task->failure_taken = false;
    task->queued_payload = payload;
    task->failure = NULL;
    task->result = NULL;
    task->next = NULL;
    reml_async_task_register(task);
    return task;
}

uint64_t reml_std_concurrency_task_scope_begin_with_options(void* options_value, const char* default_origin);

/**
 * @brief Starts an async task scope with default options.
 * @param[in] origin Label identifying the scope's origin.
 * @return ID of the newly created scope.
 */
uint64_t reml_std_concurrency_task_scope_begin(const char* origin) {
    return reml_std_concurrency_task_scope_begin_with_options(NULL, origin);
}

/**
 * @brief Starts an async task scope using an options record.
 * @param[in] options_value Options record containing settings such as the join timeout.
 * @param[in] default_origin Default origin label.
 * @return ID of the newly created scope.
 */
uint64_t reml_std_concurrency_task_scope_begin_with_options(void* options_value, const char* default_origin) {
    pthread_mutex_lock(&g_async_task_mutex);
    uint64_t parent_id = g_async_task_scope_current;
    uint64_t scope_id = g_async_task_scope_seq++;
    if (scope_id == 0) {
        scope_id = g_async_task_scope_seq++;
    }
    reml_async_task_scope_t* scope =
        reml_async_task_scope_register_locked(scope_id, default_origin);
    scope->parent_id = parent_id;
    if (!reml_async_task_scope_apply_options(scope, options_value, default_origin)) {
        reml_async_task_scope_reclaim_locked(scope_id);
        pthread_mutex_unlock(&g_async_task_mutex);
        return 0;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    g_async_task_scope_current = scope_id;
    return scope_id;
}

/**
 * @brief Gets the current thread's async task scope ID.
 * @return Current scope ID, or zero if unset.
 */
uint64_t reml_std_concurrency_task_scope_current(void) {
    return g_async_task_scope_current;
}

/**
 * @brief Sets the current thread's async task scope to the given ID.
 * @param[in] scope_id Scope ID to set.
 */
void reml_std_concurrency_task_scope_enter(uint64_t scope_id) {
    g_async_task_scope_current = scope_id;
}

/**
 * @brief Leaves the given scope, clearing the current scope if applicable.
 * @param[in] scope_id Scope ID to leave.
 */
void reml_std_concurrency_task_scope_leave(uint64_t scope_id) {
    if (scope_id == 0) {
        return;
    }
    uint64_t parent_id = 0;
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    if (scope != NULL) {
        parent_id = scope->parent_id;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (g_async_task_scope_current == scope_id) {
        g_async_task_scope_current = parent_id;
    }
}

/**
 * @brief Associates a cancellation token with an async task.
 * @param[in] task_value Task value.
 * @param[in] token_value Token value or handle to associate.
 * @return One if the association succeeded, zero otherwise.
 */
int reml_std_concurrency_task_bind_cancel_token(void* task_value, void* token_value) {
    if (task_value == NULL || token_value == NULL) {
        return 0;
    }
    uint64_t task_id = reml_async_task_id_from_value(task_value, NULL);
    if (task_id == 0) {
        return 0;
    }
    void* token_ptr = token_value;
    int64_t token_handle = 0;
    if (reml_async_try_unbox_i64(token_value, &token_handle)) {
        token_ptr = (void*)(uintptr_t)token_handle;
    }
    if (token_ptr == NULL) {
        return 0;
    }
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_t* tracked = reml_async_task_lookup_locked(task_id);
    if (tracked != NULL) {
        tracked->cancel_token = token_ptr;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    return tracked != NULL ? 1 : 0;
}

/** 取消しを要求する。`join` などで子を待っているタスクへの要求は、その子にも伝える。 */
static bool reml_async_task_request_locked(reml_async_task_t* task, reml_string_t reason) {
    if (!task || task->completed || task->cancel_requested) {
        return false;
    }
    task->cancel_requested = true;
    if (reason.data) {
        reml_string_retain(reason);
        task->cancel_reason = reason;
    }
    if (task->cancel_token) {
        reml_std_concurrency_task_cancel_token_cancel(task->cancel_token);
    }
    if (task->awaited_task != 0) {
        (void)reml_async_task_request_locked(
            reml_async_task_lookup_locked(task->awaited_task), (reml_string_t){0}
        );
    }
    // `scope` の終わりで待っているタスクを起こす。
    pthread_cond_broadcast(&g_async_task_completed);
    return true;
}

/**
 * このスレッドが入っている `scope` のうち、子が失敗し、今の処理を中断するものを返す。
 * 後始末は中断しない。ただし、その後始末の中で始めた `scope` なら中断する。
 */
static reml_scope_frame_t* reml_scope_interrupting(void) {
    size_t depth = reml_panic_cleanup_depth();
    for (reml_scope_frame_t* frame = g_scope_innermost; frame != NULL; frame = frame->outer) {
        if (frame->cleanup_depth >= depth && atomic_load_explicit(&frame->failed, memory_order_acquire)) {
            return frame;
        }
    }
    return NULL;
}

static bool reml_async_wait_interrupted_locked(void) {
    return reml_scope_interrupting() != NULL
        || (!reml_panic_in_cleanup() && g_async_task_running != NULL
            && g_async_task_running->cancel_requested);
}

/**
 * 実行中のタスクが `task` の完了を待ち始めることを記録し、待つ側のタスクを返す。
 * 待つ側がすでに取り消されていれば、`task` へもすぐに要求する。後始末の中の待機では何もしない。
 */
static reml_async_task_t* reml_async_task_await_begin_locked(reml_async_task_t* task) {
    reml_async_task_t* owner = g_async_task_running;
    if (owner == NULL || reml_panic_in_cleanup()) {
        return NULL;
    }
    owner->awaited_task = task->id;
    if (owner->cancel_requested) {
        (void)reml_async_task_request_locked(task, (reml_string_t){0});
    }
    return owner;
}

static void reml_async_task_await_end_locked(reml_async_task_t* owner) {
    if (owner != NULL) {
        owner->awaited_task = 0;
    }
}

void reml_native_task_request_cancel_v1(void* task, void* reason) {
    uint64_t id = reml_async_task_id_from_value(task, NULL);
    if (id == 0) {
        return;
    }
    if (reml_is_ctor_tag(reason, 1)) {
        reason = reml_adt_payload(reason);
    }
    reml_string_t text = {0};
    if (reason && reml_get_type_tag(reason) == REML_TAG_STRING) {
        text = reml_unbox_string(reason);
    }
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_request_locked(reml_async_task_lookup_locked(id), text);
    pthread_mutex_unlock(&g_async_task_mutex);
}

bool reml_native_task_cancel_requested_v1(void) {
    if (atomic_load_explicit(&g_async_task_running_threads, memory_order_relaxed) == 0) {
        return false;
    }
    if (reml_scope_interrupting() != NULL) {
        return true;
    }
    reml_async_task_t* task = g_async_task_running;
    if (task == NULL || reml_panic_in_cleanup()) {
        return false;
    }
    pthread_mutex_lock(&g_async_task_mutex);
    bool requested = task->cancel_requested;
    pthread_mutex_unlock(&g_async_task_mutex);
    return requested;
}

bool reml_native_task_poll_cancellation_v1(void) {
    if (atomic_load_explicit(&g_async_task_running_threads, memory_order_relaxed) == 0) {
        return false;
    }
    reml_scope_frame_t* scope = reml_scope_interrupting();
    if (scope != NULL) {
        if (reml_panic_generation() != scope->panic_generation) {
            return false;
        }
        reml_panic_interrupt_scope(scope->cleanup_depth);
        return true;
    }
    reml_async_task_t* task = g_async_task_running;
    if (!task || reml_panic_generation() != 0) {
        return false;
    }
    pthread_mutex_lock(&g_async_task_mutex);
    bool requested = task->cancel_requested;
    reml_string_t reason = task->cancel_reason;
    pthread_mutex_unlock(&g_async_task_mutex);
    return requested && reml_panic_raise_task_cancellation(reason);
}

/** Collects one completed, unjoined task in the scope. */
static int reml_async_task_scope_join_completed_once(uint64_t scope_id, void** child_failure) {
    reml_async_task_t* ready = NULL;
    pthread_mutex_lock(&g_async_task_mutex);
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id != scope_id || task->joined || !task->completed) {
            continue;
        }
        task->joined = 1;
        if (child_failure != NULL && *child_failure == NULL && task->failure != NULL
            && !task->scope_cancel_requested) {
            *child_failure = task->failure;
            task->failure = NULL;
        }
        if (task->cleanup_state == REML_ASYNC_TASK_CLEANUP_PENDING) {
            task->cleanup_state = REML_ASYNC_TASK_CLEANUP_JOINED;
        }
        ready = task;
        reml_async_task_detach_locked(task);
        break;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (ready != NULL) {
        reml_async_task_dispose(ready);
        return 1;
    }
    return 0;
}

/** Repeats join operations until all completed tasks in the scope are collected. */
static void reml_async_task_scope_join_completed_all(uint64_t scope_id, void** child_failure) {
    while (reml_async_task_scope_join_completed_once(scope_id, child_failure)) {
    }
}

/** Requests cancellation of pending tasks in the scope and returns their count. */
static int64_t reml_async_task_scope_cancel_pending(uint64_t scope_id) {
    int64_t cancelled = 0;
    pthread_mutex_lock(&g_async_task_mutex);
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id != scope_id || task->joined || task->completed) {
            continue;
        }
        if (reml_async_task_request_locked(task, (reml_string_t){0})) {
            task->scope_cancel_requested = true;
            cancelled++;
        }
        if (task->cleanup_state == REML_ASYNC_TASK_CLEANUP_PENDING) {
            task->cleanup_state = REML_ASYNC_TASK_CLEANUP_CANCELLED;
        }
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    return cancelled;
}

/** Records tasks still pending at the end of the scope as leaked. */
static bool reml_async_task_scope_mark_leaked(uint64_t scope_id) {
    bool pending = false;
    pthread_mutex_lock(&g_async_task_mutex);
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id != scope_id || task->joined || task->completed) {
            continue;
        }
        pending = true;
        if (!task->orphan_reported) {
            task->orphan_reported = 1;
            task->cleanup_state = REML_ASYNC_TASK_CLEANUP_LEAKED;
            reml_async_task_scope_record_cleanup_locked(
                task->scope_id,
                REML_ASYNC_TASK_CLEANUP_LEAKED
            );
        }
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    return pending;
}

static void reml_async_task_scope_run_queued(uint64_t scope_id) {
    if (!reml_async_in_scheduler_thread()) {
        return;
    }
    pthread_mutex_lock(&g_async_task_mutex);
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id == scope_id && !task->joined && !task->started) {
            reml_async_task_t* owner = reml_async_task_await_begin_locked(task);
            (void)reml_async_task_run_queued_locked(task);
            reml_async_task_await_end_locked(owner);
            break;
        }
    }
    pthread_mutex_unlock(&g_async_task_mutex);
}

/** Counts joined, canceled, and leaked tasks at scope exit and emits audit events and diagnostics as needed. */
static bool reml_async_task_scope_cleanup(
    uint64_t scope_id, bool cancel_for_body_failure, void** child_failure
) {
    int64_t total = 0;
    int64_t completed = 0;
    int64_t pending = 0;
    int64_t timeout_ms = reml_async_task_scope_env_i64(
        "REML_ASYNC_TASK_SCOPE_JOIN_TIMEOUT_MS",
        child_failure != NULL ? -1 : 100
    );
    int64_t cancel_grace_ms = reml_async_task_scope_env_i64(
        "REML_ASYNC_TASK_SCOPE_CANCEL_GRACE_MS",
        50
    );
    int cancel_on_timeout = reml_async_task_scope_env_bool(
        "REML_ASYNC_TASK_SCOPE_CANCEL_ON_TIMEOUT",
        1
    );
    int64_t scope_timeout_ms = -1;
    int scope_cancel_on_timeout = -1;
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    if (scope != NULL) {
        scope_timeout_ms = scope->join_timeout_ms;
        scope_cancel_on_timeout = scope->cancel_on_timeout;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (scope_timeout_ms >= 0) {
        timeout_ms = scope_timeout_ms;
    }
    if (scope_cancel_on_timeout >= 0) {
        cancel_on_timeout = scope_cancel_on_timeout;
    }
    if (cancel_for_body_failure) {
        timeout_ms = 0;
        cancel_on_timeout = 1;
    }

    reml_async_task_scope_join_completed_all(scope_id, child_failure);
    if (!reml_std_concurrency_task_scope_snapshot(scope_id, &total, &completed, &pending) || total <= 0) {
        return true;
    }

    uint64_t start = reml_async_monotonic_ms();
    while (pending > 0 && (child_failure == NULL || *child_failure == NULL)) {
        // 待っている側への取消しは、本体の失敗と同じように残りの子へ伝える。
        if (reml_native_task_cancel_requested_v1()) {
            cancel_for_body_failure = true;
            break;
        }
        if (timeout_ms >= 0 && reml_async_monotonic_ms() - start >= (uint64_t)timeout_ms) {
            break;
        }
        if (timeout_ms < 0) {
            reml_async_task_scope_run_queued(scope_id);
        }
        reml_async_drain_resume_queue();
        reml_async_task_scope_join_completed_all(scope_id, child_failure);
        reml_async_sleep_internal(1);
        if (!reml_std_concurrency_task_scope_snapshot(scope_id, &total, &completed, &pending)) {
            return true;
        }
    }

    if (!reml_std_concurrency_task_scope_snapshot(scope_id, &total, &completed, &pending) || total <= 0) {
        return true;
    }

    bool failed = cancel_for_body_failure || (child_failure != NULL && *child_failure != NULL);
    if (pending > 0 && timeout_ms >= 0 && !failed) {
        char meta_buffer[256];
        const char* cleanup = cancel_on_timeout ? "cancelled" : "leaked";
        reml_async_task_scope_build_metadata(
            meta_buffer,
            sizeof(meta_buffer),
            scope_id,
            pending,
            cleanup
        );
        reml_std_system_audit_emit_effect_with_metadata("effects.async.task_scope_timeout", meta_buffer);
        char timeout_diag[256];
        snprintf(
            timeout_diag,
            sizeof(timeout_diag),
            "scope=%" PRIu64 " join timeout: pending=%" PRId64 " timeout_ms=%" PRId64,
            scope_id,
            pending,
            timeout_ms
        );
        reml_std_system_diagnostics_emit_effect_with_metadata(
            "effects.async.task_scope_timeout",
            timeout_diag,
            meta_buffer
        );
    }

    if (pending > 0 && (failed || cancel_on_timeout)) {
        int64_t cancelled = reml_async_task_scope_cancel_pending(scope_id);
        if (cancelled > 0) {
            char meta_buffer[256];
            reml_async_task_scope_build_metadata(
                meta_buffer,
                sizeof(meta_buffer),
                scope_id,
                pending,
                "cancelled"
            );
            reml_std_system_audit_emit_effect_with_metadata("effects.async.task_scope_cancelled", meta_buffer);
            char cancel_diag[256];
            snprintf(
                cancel_diag,
                sizeof(cancel_diag),
                "scope=%" PRIu64 " cancel_all invoked: cancelled=%" PRId64,
                scope_id,
                cancelled
            );
            reml_std_system_diagnostics_emit_effect_with_metadata(
                "effects.async.task_scope_cancelled",
                cancel_diag,
                meta_buffer
            );
        }
        uint64_t cancel_start = reml_async_monotonic_ms();
        while (pending > 0) {
            if (cancel_grace_ms >= 0
                && reml_async_monotonic_ms() - cancel_start >= (uint64_t)cancel_grace_ms) {
                break;
            }
            reml_async_task_scope_run_queued(scope_id);
            reml_async_drain_resume_queue();
            reml_async_task_scope_join_completed_all(scope_id, child_failure);
            reml_async_sleep_internal(1);
            if (!reml_std_concurrency_task_scope_snapshot(scope_id, &total, &completed, &pending)) {
                return true;
            }
        }
    }

    reml_async_task_scope_join_completed_all(scope_id, child_failure);
    if (!reml_std_concurrency_task_scope_snapshot(scope_id, &total, &completed, &pending) || total <= 0) {
        return true;
    }

    if (!reml_async_task_scope_mark_leaked(scope_id)) {
        reml_async_task_scope_join_completed_all(scope_id, child_failure);
        return true;
    }
    char meta_buffer[256];
    reml_async_task_scope_build_metadata(
        meta_buffer,
        sizeof(meta_buffer),
        scope_id,
        pending,
        "leaked"
    );
    reml_std_system_audit_emit_effect_with_metadata("effects.async.task_scope_leaked", meta_buffer);
    char leak_diag[256];
    snprintf(
        leak_diag,
        sizeof(leak_diag),
        "scope=%" PRIu64 " cleanup leaked: total=%" PRId64 " completed=%" PRId64
        " pending=%" PRId64,
        scope_id,
        total,
        completed,
        pending
    );
    reml_std_system_diagnostics_emit_effect_with_metadata(
        "effects.async.task_scope_leaked",
        leak_diag,
        meta_buffer
    );
    reml_async_task_scope_emit_unjoined(scope_id, total, completed, pending, "scope_cleanup");
    return false;
}

/**
 * @brief Finishes the given scope and cleans up its remaining tasks.
 * @param[in] scope_id Scope ID to finish.
 */
static bool reml_async_task_scope_end(
    uint64_t scope_id, bool cancel_for_body_failure, void** child_failure
) {
    if (scope_id == 0) {
        return true;
    }
    uint64_t parent_id = 0;
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    if (scope != NULL) {
        scope->closed = 1;
        parent_id = scope->parent_id;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (g_async_task_scope_current == scope_id) {
        g_async_task_scope_current = parent_id;
    }
    bool cleaned = reml_async_task_scope_cleanup(scope_id, cancel_for_body_failure, child_failure);
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_reclaim_locked(scope_id);
    pthread_mutex_unlock(&g_async_task_mutex);
    return cleaned;
}

static int reml_async_task_scope_finish_registered(
    uint64_t scope_id, bool failed, void** error_out
) {
#if defined(__GNUC__) || defined(__clang__)
    if (reml_std_concurrency_task_scope_finish_registered == NULL) {
        return 0;
    }
#endif
    return reml_std_concurrency_task_scope_finish_registered((int64_t)scope_id, failed, error_out);
}

void reml_std_concurrency_task_scope_end(uint64_t scope_id) {
    (void)reml_async_task_scope_finish_registered(scope_id, false, NULL);
    (void)reml_async_task_scope_end(scope_id, false, NULL);
}

/** Uses one scope frame to validate options, invoke the callback, and clean up all owners. */
static void* reml_async_task_scope_run(
    void* options_value,
    void* body,
    const char* default_origin,
    bool structural_errors
) {
    if (body == NULL || reml_get_type_tag(body) != REML_TAG_CLOSURE) {
        return reml_async_error_result(11, "task scope body is not callable", structural_errors);
    }
    uint64_t scope_id = reml_std_concurrency_task_scope_begin_with_options(
        options_value,
        default_origin
    );
    if (scope_id == 0) {
        return reml_async_error_result(4, "invalid TaskScopeOptions", structural_errors);
    }
    reml_std_concurrency_task_scope_enter(scope_id);
    void* scope_handle = reml_box_i64((int64_t)scope_id);
    void* args[1] = {scope_handle};
    uint64_t panic_before = reml_panic_generation();
    void* result = structural_errors ? reml_call_propagating(body, 1, args) : reml_call(body, 1, args);
    dec_ref(scope_handle);
    bool body_panicked = reml_panic_generation() != panic_before;
    void* body_failure = body_panicked && panic_before == 0 ? reml_panic_take_task_failure(true) : NULL;

    bool failed = body_panicked || result == NULL || !reml_is_ctor_Ok(result);
    if (!body_panicked && (result == NULL || (!reml_is_ctor_Ok(result) && !reml_is_ctor_Err(result)))) {
        if (result != NULL) {
            dec_ref(result);
        }
        result = reml_async_error_result(
            11, "task scope body returned a non-Result value", structural_errors
        );
        failed = 1;
    }
    void* registered_error = NULL;
    int finish_status = reml_async_task_scope_finish_registered(scope_id, failed, &registered_error);
    if (!failed && finish_status < 0) {
        dec_ref(result);
        if (registered_error == NULL) {
            result = reml_async_error_result(11, "task scope child join failed", structural_errors);
        } else {
            result = structural_errors
                ? reml_native_async_error_to_structural_v1(registered_error)
                : registered_error;
        }
        failed = 1;
    }
    reml_std_concurrency_task_scope_leave(scope_id);
    void* child_failure = NULL;
    bool cleaned = reml_async_task_scope_end(
        scope_id, structural_errors && failed, structural_errors ? &child_failure : NULL
    );
    if (body_panicked) {
        dec_ref(result);
        reml_panic_dispose_task_failure(child_failure);
        if (body_failure != NULL) {
            reml_panic_restore_task_failure(body_failure);
        }
        if (!cleaned) {
            static const char message[] = "task scope cleanup incomplete";
            reml_panic_raise(message, sizeof(message) - 1);
        }
        return NULL;
    }
    if (structural_errors && reml_native_task_poll_cancellation_v1()) {
        dec_ref(result);
        reml_panic_dispose_task_failure(child_failure);
        if (!cleaned) {
            static const char message[] = "task scope cleanup incomplete";
            reml_panic_raise(message, sizeof(message) - 1);
        }
        return NULL;
    }
    if (child_failure != NULL) {
        if (failed) {
            reml_panic_dispose_task_failure(child_failure);
        } else {
            dec_ref(result);
            result = reml_panic_task_failure_result(child_failure, true);
            failed = 1;
        }
    }
    if (structural_errors && !cleaned) {
        if (failed) {
            result = reml_async_task_scope_add_cleanup_cause(result);
        } else {
            dec_ref(result);
            result = reml_async_error_result(14, "task scope cleanup incomplete", true);
        }
    }
    return result;
}

void* reml_std_concurrency_task_scope_run_with_options(
    void* options_value, void* body, const char* default_origin
) {
    return reml_async_task_scope_run(options_value, body, default_origin, false);
}

void* reml_std_concurrency_task_scope_run_structural(
    void* options_value, void* body, const char* default_origin
) {
    return reml_async_task_scope_run(options_value, body, default_origin, true);
}

/**
 * @brief Counts total, completed, and pending tasks in the scope.
 * @param[in] scope_id Scope ID to inspect.
 * @param[out] out_total Receives the total task count.
 * @param[out] out_completed Receives the completed task count.
 * @param[out] out_pending Receives the pending task count.
 * @return One for a valid scope ID, zero otherwise.
 */
int reml_std_concurrency_task_scope_snapshot(
    uint64_t scope_id,
    int64_t* out_total,
    int64_t* out_completed,
    int64_t* out_pending
) {
    if (scope_id == 0) {
        return 0;
    }
    int64_t total = 0;
    int64_t completed = 0;
    int64_t pending = 0;
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    reml_async_task_scope_tombstone_t* tombstone =
        reml_async_task_scope_tombstone_find_locked(scope_id);
    if (scope == NULL && tombstone == NULL) {
        pthread_mutex_unlock(&g_async_task_mutex);
        return 0;
    }
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id != scope_id || task->joined) {
            continue;
        }
        total++;
        if (task->completed) {
            completed++;
        } else {
            pending++;
        }
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (out_total != NULL) {
        *out_total = total;
    }
    if (out_completed != NULL) {
        *out_completed = completed;
    }
    if (out_pending != NULL) {
        *out_pending = pending;
    }
    return 1;
}

/**
 * @brief Gets the scope's joined, canceled, and leaked task counts.
 * @param[in] scope_id Scope ID to inspect.
 * @param[out] out_joined Receives the joined count.
 * @param[out] out_cancelled Receives the canceled count.
 * @param[out] out_leaked Receives the leaked count.
 * @return One if the scope exists, zero otherwise.
 */
int reml_std_concurrency_task_scope_cleanup_stats(
    uint64_t scope_id,
    int64_t* out_joined,
    int64_t* out_cancelled,
    int64_t* out_leaked
) {
    if (scope_id == 0) {
        return 0;
    }
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_t* scope = reml_async_task_scope_find_locked(scope_id);
    reml_async_task_scope_tombstone_t* tombstone =
        reml_async_task_scope_tombstone_find_locked(scope_id);
    if (scope == NULL && tombstone == NULL) {
        pthread_mutex_unlock(&g_async_task_mutex);
        return 0;
    }
    int64_t joined = scope != NULL ? scope->cleanup_joined : tombstone->cleanup_joined;
    int64_t cancelled =
        scope != NULL ? scope->cleanup_cancelled : tombstone->cleanup_cancelled;
    int64_t leaked = scope != NULL ? scope->cleanup_leaked : tombstone->cleanup_leaked;
    pthread_mutex_unlock(&g_async_task_mutex);
    if (out_joined != NULL) {
        *out_joined = joined;
    }
    if (out_cancelled != NULL) {
        *out_cancelled = cancelled;
    }
    if (out_leaked != NULL) {
        *out_leaked = leaked;
    }
    return 1;
}

static reml_scope_frame_t* reml_scope_frame_find_locked(uint64_t scope_id) {
    reml_scope_frame_t* frame = g_scope_frames;
    while (frame != NULL && frame->scope_id != scope_id) {
        frame = frame->next;
    }
    return frame;
}

/** 未完了の子へ取消しを要求する。 */
static void reml_scope_cancel_children_locked(uint64_t scope_id) {
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id == scope_id && !task->completed
            && reml_async_task_request_locked(task, (reml_string_t){0})) {
            task->scope_cancel_requested = true;
        }
    }
}

/** 完了した子の結果を `scope` に反映する。取り消した子の終わりは失敗に数えない。 */
static void reml_scope_child_completed_locked(reml_async_task_t* task) {
    if (task->structure == REML_TASK_DETACHED) {
        return;
    }
    reml_scope_frame_t* frame = reml_scope_frame_find_locked(task->scope_id);
    if (task->structure == REML_TASK_RACE_ARM) {
        if (frame != NULL && frame->race_winner == 0) {
            frame->race_winner = task->id;
        }
        return;
    }
    bool panicked = task->failure != NULL && !reml_panic_task_failure_is_cancellation(task->failure);
    bool returned = false;
    if (task->structure == REML_TASK_SPAWNED_TRY && task->failure == NULL) {
        if (reml_is_ctor_Err(task->result)) {
            returned = true;
        } else {
            void* result = task->result;
            task->result = reml_adt_payload(result);
            inc_ref(task->result);
            dec_ref(result);
        }
    }
    if (!panicked && !returned) {
        return;
    }
    task->failure_taken = true;
    if (frame == NULL || atomic_load_explicit(&frame->failed, memory_order_relaxed)) {
        return;
    }
    if (panicked) {
        frame->failure = task->failure;
        task->failure = NULL;
    } else {
        frame->returned = task->result;
        task->result = NULL;
    }
    atomic_store_explicit(&frame->failed, true, memory_order_release);
    reml_scope_cancel_children_locked(frame->scope_id);
}

/** 終了時の後始末を終えた結果を、待機しているスレッドに公開する。 */
static void reml_async_task_complete(reml_async_task_t* task, void* value, void* failure) {
    pthread_mutex_lock(&g_async_task_mutex);
    task->result = value;
    task->failure = failure;
    task->completed = 1;
    reml_scope_child_completed_locked(task);
    reml_async_read_monotonic_ns(&task->completed_at_ns);
    bool discard = task->discard_result;
    if (discard) {
        reml_async_task_detach_locked(task);
    }
    pthread_cond_broadcast(&g_async_task_completed);
    pthread_mutex_unlock(&g_async_task_mutex);
    if (discard) {
        reml_async_task_dispose(task);
    }
}

/** Claims the queued job by stable ID. A waiter may already have run and reclaimed it. */
static reml_async_task_t* reml_async_task_claim_frame(reml_resume_frame_t* frame) {
    uint64_t task_id = ((reml_async_task_frame_t*)frame)->task_id;
    mem_free(frame);
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_t* task = reml_async_task_lookup_locked(task_id);
    if (task != NULL && !task->started) {
        task->started = true;
        task->queued_payload = NULL;
    } else {
        task = NULL;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    return task;
}

/** Resume trampoline that reports task completion and frees the frame. */
static void* reml_async_task_complete_resume(reml_resume_frame_t* frame, void* payload) {
    if (frame == NULL) {
        return payload;
    }
    reml_async_task_t* task = reml_async_task_claim_frame(frame);
    if (task != NULL) {
        reml_async_task_complete(task, payload, NULL);
    }
    return payload;
}

/** タスクの識別子を取り出す。回収したタスクの識別子は別のタスクに再利用しない。 */
static uint64_t reml_async_task_id_from_value(void* task_value, void** out_value) {
    if (out_value != NULL) {
        *out_value = NULL;
    }
    if (task_value == NULL) {
        return 0;
    }
    if (reml_get_type_tag(task_value) == REML_TAG_TUPLE) {
        reml_tuple_t* tuple = (reml_tuple_t*)task_value;
        if (tuple->len < 2 || tuple->items == NULL) {
            return 0;
        }
        int64_t tag = 0;
        if (!reml_async_try_unbox_i64(tuple->items[0], &tag)) {
            return 0;
        }
        if (tag == REML_ASYNC_TASK_TAG_VALUE) {
            if (out_value != NULL) {
                *out_value = tuple->items[1];
            }
            return 0;
        }
        if (tag == REML_ASYNC_TASK_TAG_HANDLE) {
            int64_t handle = 0;
            if (!reml_async_try_unbox_i64(tuple->items[1], &handle)) {
                return 0;
            }
            return (uint64_t)handle;
        }
        return 0;
    }
    if (reml_get_type_tag(task_value) == REML_TAG_INT) {
        int64_t handle = reml_unbox_i64(task_value);
        return (uint64_t)handle;
    }
    return 0;
}

/**
 * @brief Creates a cancellation token as an integer handle.
 * @return Int handle containing the token pointer.
 */
void* reml_std_concurrency_task_cancel_token_new_handle(void) {
    void* token_ptr = reml_std_concurrency_task_cancel_token_new();
    return reml_box_i64((int64_t)(uintptr_t)token_ptr);
}

/**
 * @brief Releases a cancellation token represented as a handle.
 * @param[in] token_handle Token handle to release.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_free_handle(void* token_handle) {
    if (token_handle == NULL) {
        return 0;
    }
    void* token_ptr = (void*)(uintptr_t)reml_unbox_i64(token_handle);
    return reml_std_concurrency_task_cancel_token_free(token_ptr);
}

/**
 * @brief Marks a cancellation token represented as a handle as canceled.
 * @param[in] token_handle Token handle to cancel.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_token_cancel_handle(void* token_handle) {
    if (token_handle == NULL) {
        return 0;
    }
    void* token_ptr = (void*)(uintptr_t)reml_unbox_i64(token_handle);
    return reml_std_concurrency_task_cancel_token_cancel(token_ptr);
}

/** Checks cancellation through an Int handle. NULL is treated as not canceled. */
int reml_std_concurrency_task_cancel_token_is_cancelled_handle(void* token_handle) {
    if (token_handle == NULL) {
        return 0;
    }
    void* token_ptr = (void*)(uintptr_t)reml_unbox_i64(token_handle);
    return reml_async_cancel_token_is_cancelled(token_ptr);
}

/**
 * @brief Sleeps with cancellation using a token handle.
 * @param[in] ms Sleep duration in milliseconds.
 * @param[in] token_handle Token handle to check for cancellation.
 * @return One if canceled, zero otherwise.
 */
int reml_std_concurrency_task_sleep_ms_cancelable_handle(int64_t ms, void* token_handle) {
    if (token_handle == NULL) {
        return reml_std_concurrency_task_sleep_ms_cancelable(ms, NULL);
    }
    void* token_ptr = (void*)(uintptr_t)reml_unbox_i64(token_handle);
    return reml_std_concurrency_task_sleep_ms_cancelable(ms, token_ptr);
}

/**
 * @brief Starts a cancel-after timer for the token handle.
 * @param[in] ms Delay before cancellation in milliseconds.
 * @param[in] token_handle Token handle to cancel.
 * @return Always zero.
 */
int reml_std_concurrency_task_cancel_after_ms_handle(int64_t ms, void* token_handle) {
    if (token_handle == NULL) {
        return reml_std_concurrency_task_cancel_after_ms(ms, NULL);
    }
    void* token_ptr = (void*)(uintptr_t)reml_unbox_i64(token_handle);
    return reml_std_concurrency_task_cancel_after_ms(ms, token_ptr);
}

/**
 * @brief Creates an async payload tuple for the `sleep_ms` operation.
 * @param[in] ms_handle Sleep duration handle.
 * @return Tuple containing the operation code and arguments.
 */
void* reml_std_concurrency_task_payload_sleep_ms(void* ms_handle) {
    void* op_handle = reml_box_i64(REML_ASYNC_OP_SLEEP_MS);
    void* items[2] = { op_handle, ms_handle };
    void* tuple = reml_tuple_from(2, items);
    dec_ref(op_handle);
    return tuple;
}

/**
 * @brief Creates an async payload tuple for the `wait_io_ms` operation.
 * @param[in] ms_handle Wait duration handle.
 * @return Tuple containing the operation code and arguments.
 */
void* reml_std_concurrency_task_payload_wait_io_ms(void* ms_handle) {
    void* op_handle = reml_box_i64(REML_ASYNC_OP_WAIT_IO_MS);
    void* items[2] = { op_handle, ms_handle };
    void* tuple = reml_tuple_from(2, items);
    dec_ref(op_handle);
    return tuple;
}

/**
 * @brief Creates an async payload tuple for the `sleep_ms_cancelable` operation.
 * @param[in] ms_handle Sleep duration handle.
 * @param[in] token_handle Cancellation token handle.
 * @return Tuple containing the operation code and arguments.
 */
void* reml_std_concurrency_task_payload_sleep_ms_cancelable(void* ms_handle, void* token_handle) {
    void* op_handle = reml_box_i64(REML_ASYNC_OP_SLEEP_MS_CANCELABLE);
    void* items[3] = { op_handle, ms_handle, token_handle };
    void* tuple = reml_tuple_from(3, items);
    dec_ref(op_handle);
    return tuple;
}

/**
 * @brief Creates an async payload tuple for the `cancel_after_ms` operation.
 * @param[in] ms_handle Delay handle.
 * @param[in] token_handle Cancellation token handle.
 * @return Tuple containing the operation code and arguments.
 */
void* reml_std_concurrency_task_payload_cancel_after_ms(void* ms_handle, void* token_handle) {
    void* op_handle = reml_box_i64(REML_ASYNC_OP_CANCEL_AFTER_MS);
    void* items[3] = { op_handle, ms_handle, token_handle };
    void* tuple = reml_tuple_from(3, items);
    dec_ref(op_handle);
    return tuple;
}

/**
 * @brief Creates an async payload tuple for the `timeout` operation.
 * @param[in] future_payload Future payload to evaluate.
 * @param[in] limit_ms_handle Timeout duration handle.
 * @param[in] origin_handle Origin label used in diagnostics.
 * @return Tuple containing the operation code and arguments.
 */
void* reml_std_concurrency_task_payload_timeout(void* future_payload, void* limit_ms_handle, void* origin_handle) {
    void* op_handle = reml_box_i64(REML_ASYNC_OP_TIMEOUT_MS);
    void* items[4] = { op_handle, future_payload, limit_ms_handle, origin_handle };
    void* tuple = reml_tuple_from(4, items);
    dec_ref(op_handle);
    return tuple;
}

/** Borrowed origin label for timeout diagnostics. */
typedef struct reml_async_origin_view {
    const char* data;
    int64_t length;
} reml_async_origin_view_t;

/** Gets the display label from an origin handle for timeout diagnostics. */
static reml_async_origin_view_t reml_async_timeout_origin_label(void* origin_handle) {
    static const char* k_default = "user_deadline";
    if (origin_handle == NULL) {
        return (reml_async_origin_view_t){k_default, (int64_t)strlen(k_default)};
    }
    if (reml_get_type_tag(origin_handle) != REML_TAG_STRING) {
        return (reml_async_origin_view_t){k_default, (int64_t)strlen(k_default)};
    }
    reml_string_t origin = reml_unbox_string(origin_handle);
    if (origin.data == NULL || origin.length <= 0) {
        return (reml_async_origin_view_t){k_default, (int64_t)strlen(k_default)};
    }
    return (reml_async_origin_view_t){origin.data, origin.length};
}

/** Emits timeout audit and diagnostic events with the elapsed wait duration. */
static void reml_async_emit_timeout_diag(int64_t waited, int64_t limit, void* origin_handle) {
    reml_async_origin_view_t origin = reml_async_timeout_origin_label(origin_handle);
    const char* clock_mode = "system";
    const char* mode = getenv("REML_E2E_TIME_MODE");
    if (mode != NULL && mode[0] != '\0') {
        if (strcmp(mode, "virtual") == 0 || strcmp(mode, "VIRTUAL") == 0) {
            clock_mode = "virtual";
        } else if (strcmp(mode, "manual") == 0 || strcmp(mode, "MANUAL") == 0) {
            clock_mode = "manual";
        }
    }
    char meta_buffer[256];
    int meta_len = snprintf(
        meta_buffer,
        sizeof(meta_buffer),
        "{\"async.timeout.waited\":%" PRId64 ",\"async.timeout.limit\":%" PRId64 ",\"event.kind\":\"async.timeout\",\"time.clock.mode\":\"%s\"}",
        waited,
        limit,
        clock_mode
    );
    char buffer[256];
    snprintf(
        buffer,
        sizeof(buffer),
        "waited=%" PRId64 " limit=%" PRId64 " origin=%.*s",
        waited,
        limit,
        (int)origin.length,
        origin.data
    );
    if (meta_len > 0 && meta_len < (int)sizeof(meta_buffer)) {
        reml_std_system_audit_emit_effect_with_metadata("async.timeout", meta_buffer);
        reml_std_system_diagnostics_emit_effect_with_metadata("async.timeout", buffer, meta_buffer);
        return;
    }
    reml_std_system_audit_emit_effect("async.timeout");
    reml_std_system_diagnostics_emit_effect("async.timeout", buffer);
}

/** Builds a timeout error ADT with `(waited, limit, origin)` metadata. */
static void* reml_async_timeout_err(int64_t waited, int64_t limit, void* origin_handle) {
    void* waited_box = reml_box_i64(waited);
    void* limit_box = reml_box_i64(limit);
    int created_origin = 0;
    if (origin_handle == NULL) {
        const char* origin = "user_deadline";
        reml_string_t origin_value = {origin, (int64_t)strlen(origin)};
        origin_handle = reml_box_string(origin_value);
        created_origin = 1;
    }
    void* items[3] = { waited_box, limit_box, origin_handle };
    void* meta = reml_tuple_from(3, items);
    dec_ref(waited_box);
    dec_ref(limit_box);
    if (created_origin) {
        dec_ref(origin_handle);
    }
    void* result = reml_adt_new(1, meta);
    dec_ref(meta);
    return result;
}

/** Checks whether the end-to-end clock uses virtual or manual mode. */
static int reml_async_e2e_virtual_time_mode(void) {
    const char* mode = getenv("REML_E2E_TIME_MODE");
    if (mode == NULL || mode[0] == '\0') {
        return 0;
    }
    return strcmp(mode, "virtual") == 0
        || strcmp(mode, "manual") == 0
        || strcmp(mode, "VIRTUAL") == 0
        || strcmp(mode, "MANUAL") == 0;
}

/** Estimates the timeout payload's wait duration in virtual or manual clock mode. */
static int reml_async_virtual_timeout_waited_ms(void* future_payload, int64_t* out_waited_ms) {
    if (future_payload == NULL || out_waited_ms == NULL) {
        return 0;
    }
    if (reml_get_type_tag(future_payload) != REML_TAG_TUPLE) {
        return 0;
    }
    reml_tuple_t* tuple = (reml_tuple_t*)future_payload;
    if (tuple->len < 2 || tuple->items == NULL) {
        return 0;
    }
    int64_t op = 0;
    if (!reml_async_try_unbox_i64(tuple->items[0], &op)) {
        return 0;
    }
    if (op != REML_ASYNC_OP_SLEEP_MS && op != REML_ASYNC_OP_WAIT_IO_MS) {
        return 0;
    }
    int64_t waited = 0;
    if (!reml_async_try_unbox_i64(tuple->items[1], &waited)) {
        return 0;
    }
    *out_waited_ms = waited >= 0 ? waited : 0;
    return 1;
}

/** Extracts an `int64_t` only from an Int value. */
static int reml_async_try_unbox_i64(void* value, int64_t* out) {
    if (value == NULL || out == NULL) {
        return 0;
    }
    if (reml_get_type_tag(value) != REML_TAG_INT) {
        return 0;
    }
    *out = reml_unbox_i64(value);
    return 1;
}

/** Extracts milliseconds from an Int or a canonical Duration record. */
static int reml_async_try_duration_ms(void* value, int64_t* out_ms) {
    if (value == NULL || out_ms == NULL) {
        return 0;
    }
    int64_t direct = 0;
    if (reml_async_try_unbox_i64(value, &direct)) {
        *out_ms = direct >= 0 ? direct : 0;
        return 1;
    }

    if (reml_get_type_tag(value) != REML_TAG_RECORD) {
        return 0;
    }
    reml_record_t* record = (reml_record_t*)value;
    if (record->field_count < 2 || record->values == NULL) {
        return 0;
    }

    int64_t nanos = 0;
    int64_t seconds = 0;
    if (!reml_async_try_unbox_i64(record->values[1], &nanos) ||
        !reml_async_try_unbox_i64(record->values[0], &seconds)) {
        return 0;
    }

    int64_t nanos_ms = nanos / 1000000;
    if (seconds > INT64_MAX / 1000 ||
        (seconds == INT64_MAX / 1000 && nanos_ms > INT64_MAX % 1000)) {
        *out_ms = INT64_MAX;
    } else if (seconds < 0 || nanos_ms < 0) {
        *out_ms = 0;
    } else {
        *out_ms = seconds * 1000 + nanos_ms;
    }
    return 1;
}

/** Converts a Duration to milliseconds for TaskScopeOptions, rejecting negative values and noncanonical nanos. */
static int reml_async_try_nonnegative_duration_ms(void* value, int64_t* out_ms) {
    if (value == NULL || out_ms == NULL) {
        return 0;
    }
    int64_t direct = 0;
    if (reml_async_try_unbox_i64(value, &direct)) {
        if (direct < 0) {
            return 0;
        }
        *out_ms = direct;
        return 1;
    }
    if (reml_get_type_tag(value) != REML_TAG_RECORD) {
        return 0;
    }
    reml_record_t* record = (reml_record_t*)value;
    if (record->field_count != 2 || record->values == NULL) {
        return 0;
    }
    int64_t seconds = 0;
    int64_t nanos = 0;
    if (!reml_async_try_unbox_i64(record->values[0], &seconds)
        || !reml_async_try_unbox_i64(record->values[1], &nanos)
        || seconds < 0
        || nanos < 0
        || nanos >= 1000000000) {
        return 0;
    }
    int64_t nanos_ms = nanos / 1000000;
    if (seconds > INT64_MAX / 1000
        || (seconds == INT64_MAX / 1000 && nanos_ms > INT64_MAX % 1000)) {
        *out_ms = INT64_MAX;
    } else {
        *out_ms = seconds * 1000 + nanos_ms;
    }
    return 1;
}

/** Interprets the async operation tuple, runs the operation, and returns its result. */
static void* reml_async_resolve_op_tuple(void* payload) {
    if (payload == NULL || reml_get_type_tag(payload) != REML_TAG_TUPLE) {
        return NULL;
    }
    reml_tuple_t* tuple = (reml_tuple_t*)payload;
    if (tuple->len < 2 || tuple->items == NULL) {
        return NULL;
    }
    int64_t op = 0;
    if (!reml_async_try_unbox_i64(tuple->items[0], &op)) {
        return NULL;
    }
    int64_t ms = 0;
    if (op == REML_ASYNC_OP_SLEEP_MS || op == REML_ASYNC_OP_WAIT_IO_MS) {
        if (!reml_async_try_unbox_i64(tuple->items[1], &ms)) {
            return NULL;
        }
        int result = (op == REML_ASYNC_OP_SLEEP_MS)
                         ? reml_std_concurrency_task_sleep_ms(ms)
                         : reml_std_concurrency_task_wait_io_ms(ms);
        return reml_box_i64((int64_t)result);
    }
    if (op == REML_ASYNC_OP_SLEEP_MS_CANCELABLE || op == REML_ASYNC_OP_CANCEL_AFTER_MS) {
        if (tuple->len < 3) {
            return NULL;
        }
        if (!reml_async_try_unbox_i64(tuple->items[1], &ms)) {
            return NULL;
        }
        void* token_ptr = NULL;
        int64_t token_handle = 0;
        if (reml_async_try_unbox_i64(tuple->items[2], &token_handle)) {
            token_ptr = (void*)(uintptr_t)token_handle;
        } else {
            token_ptr = tuple->items[2];
        }
        int result = (op == REML_ASYNC_OP_SLEEP_MS_CANCELABLE)
                         ? reml_std_concurrency_task_sleep_ms_cancelable(ms, token_ptr)
                         : reml_std_concurrency_task_cancel_after_ms(ms, token_ptr);
        return reml_box_i64((int64_t)result);
    }
    if (op == REML_ASYNC_OP_TIMEOUT_MS) {
        if (tuple->len < 3) {
            return NULL;
        }
        if (!reml_async_try_duration_ms(tuple->items[2], &ms)) {
            return NULL;
        }
        int64_t limit_ms = ms >= 0 ? ms : 0;
        void* origin_handle = tuple->len >= 4 ? tuple->items[3] : NULL;
        if (reml_async_e2e_virtual_time_mode()) {
            int64_t waited = 0;
            if (reml_async_virtual_timeout_waited_ms(tuple->items[1], &waited)) {
                if (waited <= limit_ms) {
                    return reml_adt_new(0, reml_box_i64(0));
                }
                reml_async_emit_timeout_diag(waited, limit_ms, origin_handle);
                return reml_async_timeout_err(waited, limit_ms, origin_handle);
            }
        }
        uint64_t start = reml_async_monotonic_ms();
        void* value = reml_async_resolve_payload(tuple->items[1]);
        uint64_t now = reml_async_monotonic_ms();
        int64_t waited = now >= start ? (int64_t)(now - start) : 0;
        if (waited <= limit_ms) {
            return reml_adt_new(0, value);
        }
        reml_async_emit_timeout_diag(waited, limit_ms, origin_handle);
        return reml_async_timeout_err(waited, limit_ms, origin_handle);
    }
    return NULL;
}

typedef int (*reml_standard_future_poller_t)(void* future, void** output);
static REML_THREAD_LOCAL bool g_async_task_capture_failure = false;
static _Atomic(reml_standard_future_poller_t) g_standard_future_poller = NULL;

void* reml_native_task_call_with_args_v1(void* closure, int64_t argc, void** argv) {
    if (g_async_task_running || g_async_task_capture_failure) {
        return reml_call_propagating(closure, argc, argv);
    }
    return reml_call(closure, argc, argv);
}

void* reml_native_task_call_payload_v1(void* closure) {
    return reml_native_task_call_with_args_v1(closure, 0, NULL);
}

/** Evaluates a standard task's future and converts its own panic to a join failure. */
int reml_native_task_run_ready_v1(
    void* future, reml_standard_future_poller_t poll, void** output
) {
    uint64_t before = reml_panic_generation();
    bool previous = g_async_task_capture_failure;
    g_async_task_capture_failure = true;
    int status = poll(future, output);
    g_async_task_capture_failure = previous;
    if (before == 0 && reml_panic_generation() != 0) {
        void* failure = reml_panic_take_task_failure(false);
        if (failure != NULL) {
            dec_ref(*output);
            *output = reml_panic_task_failure_result(failure, false);
            return -1;
        }
    }
    return status;
}

void reml_native_future_set_poller_v1(reml_standard_future_poller_t poller) {
    atomic_store_explicit(&g_standard_future_poller, poller, memory_order_release);
}

/** 標準ライブラリのFutureを一段実行する。UnitのNULLも完了値として返す。 */
int reml_native_future_try_poll_v1(void* future, void** output) {
    reml_standard_future_poller_t poller =
        atomic_load_explicit(&g_standard_future_poller, memory_order_acquire);
    if (poller == NULL) {
        return 0;
    }
    int status = poller(future, output);
    if (status < 0) {
        panic("Futureの結果はすでに回収されています。");
    }
    return status;
}

/** Runs one future and returns its value, including a future returned by its body. */
static void* reml_async_resolve_payload(void* payload) {
    if (payload == NULL) {
        return NULL;
    }
    void* resolved = reml_async_resolve_op_tuple(payload);
    if (resolved != NULL) {
        return resolved;
    }
    if (reml_get_type_tag(payload) == REML_TAG_CLOSURE) {
        return reml_native_task_call_payload_v1(payload);
    }
    if (reml_native_future_try_poll_v1(payload, &resolved)) {
        return resolved;
    }
    return payload;
}

/** Reads and caches the `REML_ASYNC_SCHEDULER` setting. */
static int reml_async_scheduler_is_enabled(void) {
    if (g_async_scheduler_enabled >= 0) {
        return g_async_scheduler_enabled;
    }
    const char* flag = getenv("REML_ASYNC_SCHEDULER");
    if (flag == NULL || flag[0] == '\0') {
        g_async_scheduler_enabled = 0;
        return 0;
    }
    if (strcmp(flag, "1") == 0 || strcmp(flag, "true") == 0 || strcmp(flag, "TRUE") == 0) {
        g_async_scheduler_enabled = 1;
        return 1;
    }
    g_async_scheduler_enabled = 0;
    return 0;
}

/**
 * `spawn` はワーカーで実行する。`REML_ASYNC_SCHEDULER` が `0` / `false` なら起動した場で実行する。
 * `await` の再開は、従来どおり明示的に有効にした場合だけワーカーを使う。
 */
bool reml_native_task_workers_enabled_v1(void) {
    const char* flag = getenv("REML_ASYNC_SCHEDULER");
    return flag == NULL
        || (strcmp(flag, "0") != 0 && strcmp(flag, "false") != 0 && strcmp(flag, "FALSE") != 0);
}

/** Resets the cached async scheduler setting to its initial state. */
void reml_std_concurrency_task_scheduler_reset_config_cache(void) {
    g_async_scheduler_enabled = -1;
}

#if defined(__GNUC__) || defined(__clang__)
/** Checks whether the effect kind allows parallel resumes. */
static int reml_parallel_resume_effect_allowed(const char* effect) {
    if (effect == NULL) {
        return 0;
    }
    return strcmp(effect, "effect.async.await") == 0;
}

/** Reports whether the runtime supports reentrant resume. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) int reml_std_system_runtime_capability_reentrant_resume_allowed(const char* effect) {
    if (effect == NULL) {
        return 0;
    }
    if (!reml_parallel_resume_effect_allowed(effect)) {
        return 0;
    }
    if (reml_async_scheduler_is_enabled()) {
        return 1;
    }
    return reml_async_reentrant_resume_enabled();
}
#endif

/** Default implementation of the fiber stage mismatch diagnostic hook. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) int reml_runtime_emit_fiber_stage_mismatch(void) {
    return 0;
}
#endif

__attribute__((weak)) void* reml_runtime_io_perform(const char* effect, void* payload);
#else
/** Checks whether the effect kind allows parallel resumes. */
static int reml_parallel_resume_effect_allowed(const char* effect) {
    if (effect == NULL) {
        return 0;
    }
    return strcmp(effect, "effect.async.await") == 0;
}

/** Reports whether the runtime supports reentrant resume. */
#if !defined(REML_RUNTIME_RUST_EMBEDDED)
int reml_std_system_runtime_capability_reentrant_resume_allowed(const char* effect) {
    if (effect == NULL) {
        return 0;
    }
    if (!reml_parallel_resume_effect_allowed(effect)) {
        return 0;
    }
    if (reml_async_scheduler_is_enabled()) {
        return 1;
    }
    return reml_async_reentrant_resume_enabled();
}

/** Default implementation of the fiber stage mismatch diagnostic hook. */
int reml_runtime_emit_fiber_stage_mismatch(void) {
    return 0;
}

/** Default implementation that returns NULL when the `IO.perform` hook is unlinked. */
void* reml_runtime_io_perform(const char* effect, void* payload) {
    (void)effect;
    (void)payload;
    return NULL;
}
#endif
#endif

/** Adds one resume job to the scheduler work queue. */
static void reml_async_scheduler_enqueue_job(void* resume_ptr, void* payload) {
    reml_async_scheduler_job_t* job =
        (reml_async_scheduler_job_t*)mem_alloc(sizeof(reml_async_scheduler_job_t));
    if (job == NULL) {
        panic("async scheduler job allocation failed");
    }
    job->resume_ptr = resume_ptr;
    job->payload = payload;
    job->scope_id = g_async_task_scope_current;
    job->next = NULL;
    pthread_mutex_lock(&g_async_scheduler_mutex);
    if (g_async_scheduler_tail != NULL) {
        g_async_scheduler_tail->next = job;
    } else {
        g_async_scheduler_head = job;
    }
    g_async_scheduler_tail = job;
    pthread_cond_signal(&g_async_scheduler_cond);
    pthread_mutex_unlock(&g_async_scheduler_mutex);
}

/** Takes one job from the scheduler work queue. */
static reml_async_scheduler_job_t* reml_async_scheduler_dequeue_job(void) {
    pthread_mutex_lock(&g_async_scheduler_mutex);
    while (g_async_scheduler_head == NULL) {
        pthread_cond_wait(&g_async_scheduler_cond, &g_async_scheduler_mutex);
    }
    reml_async_scheduler_job_t* job = g_async_scheduler_head;
    if (job != NULL) {
        g_async_scheduler_head = job->next;
        if (g_async_scheduler_head == NULL) {
            g_async_scheduler_tail = NULL;
        }
    }
    pthread_mutex_unlock(&g_async_scheduler_mutex);
    return job;
}

/** Main scheduler loop that resolves payloads and schedules resumes. */
static void* reml_async_scheduler_thread_main(void* arg) {
    (void)arg;
    reml_std_concurrency_task_set_scheduler_thread(1);
    for (;;) {
        reml_async_scheduler_job_t* job = reml_async_scheduler_dequeue_job();
        if (job == NULL) {
            continue;
        }
        uint64_t prev_scope = g_async_task_scope_current;
        if (job->scope_id != 0) {
            g_async_task_scope_current = job->scope_id;
        }
        if (!reml_native_task_run_job_v1(job->resume_ptr, job->payload, reml_async_resolve_payload)) {
            void* value = reml_async_resolve_payload(job->payload);
            reml_std_concurrency_task_schedule_resume(job->resume_ptr, value);
        }
        g_async_task_scope_current = prev_scope;
        mem_free(job);
    }
    return NULL;
}

/** Determines the worker count from the environment or the CPU core count. */
static int reml_async_scheduler_worker_count(void) {
    const char* env = getenv("REML_ASYNC_WORKERS");
    if (env != NULL && env[0] != '\0') {
        char* end = NULL;
        long parsed = strtol(env, &end, 10);
        if (end != env && *end == '\0' && parsed > 0) {
            return (int)parsed;
        }
    }
    long cores = sysconf(_SC_NPROCESSORS_ONLN);
    if (cores <= 0) {
        return 1;
    }
    return (int)cores;
}

/** Starts the async scheduler worker threads once. */
static void reml_async_scheduler_start(void) {
    if (g_async_scheduler_started) {
        return;
    }
    g_async_scheduler_started = 1;
    int worker_count = reml_async_scheduler_worker_count();
    for (int i = 0; i < worker_count; i++) {
        pthread_t thread_id;
        if (pthread_create(&thread_id, NULL, reml_async_scheduler_thread_main, NULL) != 0) {
            g_async_scheduler_started = 0;
            panic("async scheduler thread spawn failed");
        }
        pthread_detach(thread_id);
    }
}

#if defined(__GNUC__) || defined(__clang__)
/** Public entry point for submitting a resume job to the async scheduler. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
__attribute__((weak)) int reml_async_scheduler_enqueue(void* resume_ptr, void* payload) {
    if (!reml_native_task_workers_enabled_v1()) {
        return 0;
    }
    reml_async_scheduler_start();
    reml_async_scheduler_enqueue_job(resume_ptr, payload);
    return 1;
}
#endif
#else
/** Public entry point for submitting a resume job to the async scheduler. */
#if !defined(REML_RUNTIME_RUST_EMBEDDED)
int reml_async_scheduler_enqueue(void* resume_ptr, void* payload) {
    if (!reml_native_task_workers_enabled_v1()) {
        return 0;
    }
    reml_async_scheduler_start();
    reml_async_scheduler_enqueue_job(resume_ptr, payload);
    return 1;
}
#endif
#if defined(_MSC_VER) && defined(REML_RUNTIME_RUST_EMBEDDED)
/* COFF alternatename fallback used when rustc omits the strong Rust export
 * from an integration-test executable. Keep the native scheduler semantics. */
int reml_windows_fallback_async_scheduler_enqueue(void* resume_ptr, void* payload) {
    if (!reml_native_task_workers_enabled_v1()) {
        return 0;
    }
    reml_async_scheduler_start();
    reml_async_scheduler_enqueue_job(resume_ptr, payload);
    return 1;
}
#endif
#endif

/**
 * @brief Adds a resume request to the async resume queue.
 * @param[in] resume_ptr Resume pointer to invoke.
 * @param[in] value Value to pass when resuming.
 */
void reml_std_concurrency_task_schedule_resume(void* resume_ptr, void* value) {
    reml_async_resume_job_t* job =
        (reml_async_resume_job_t*)mem_alloc(sizeof(reml_async_resume_job_t));
    if (job == NULL) {
        panic("async resume job allocation failed");
    }
    job->resume_ptr = resume_ptr;
    job->value = value;
    job->next = NULL;
    pthread_mutex_lock(&g_async_resume_mutex);
    if (g_async_resume_tail != NULL) {
        g_async_resume_tail->next = job;
    } else {
        g_async_resume_head = job;
    }
    g_async_resume_tail = job;
    pthread_cond_signal(&g_async_resume_cond);
    pthread_mutex_unlock(&g_async_resume_mutex);
}

/** Removes one job from the async resume queue. */
static reml_async_resume_job_t* reml_async_dequeue_resume_job(void) {
    pthread_mutex_lock(&g_async_resume_mutex);
    reml_async_resume_job_t* job = g_async_resume_head;
    if (job != NULL) {
        g_async_resume_head = job->next;
        if (g_async_resume_head == NULL) {
            g_async_resume_tail = NULL;
        }
    }
    pthread_mutex_unlock(&g_async_resume_mutex);
    return job;
}

/** Drains the async resume queue and returns the last result. */
static void* reml_async_drain_resume_queue(void) {
    void* last_result = NULL;
    for (;;) {
        reml_async_resume_job_t* job = reml_async_dequeue_resume_job();
        if (job == NULL) {
            break;
        }
        last_result = reml_resume_invoke(job->resume_ptr, job->value);
        mem_free(job);
    }
    return last_result;
}

/** Waits for an entry to arrive on the async resume queue, then processes the queue. */
static void* reml_async_wait_and_drain_resume_queue(void) {
    pthread_mutex_lock(&g_async_resume_mutex);
    while (g_async_resume_head == NULL) {
        pthread_cond_wait(&g_async_resume_cond, &g_async_resume_mutex);
    }
    pthread_mutex_unlock(&g_async_resume_mutex);
    return reml_async_drain_resume_queue();
}

/** Default `effect.async.await` handler that evaluates the payload and coordinates resumption. */
static void* reml_async_await_handler(void* resume_ptr, void* payload, void* env_ptr) {
    (void)env_ptr;
    int scheduled = 0;
    if (reml_async_scheduler_is_enabled() && reml_async_scheduler_enqueue != NULL) {
        scheduled = reml_async_scheduler_enqueue(resume_ptr, payload) != 0;
    }
    if (!scheduled) {
        void* value = reml_async_resolve_payload(payload);
        // With the scheduler disabled, return synchronously without resuming.
        return value;
    }
    return reml_async_wait_and_drain_resume_queue();
}

/** Saves and resumes the continuation for `effect.async.await`. */
static void* reml_async_await_perform(void* payload) {
    uint8_t stack_marker = 0;
    reml_continuation_t* cont = reml_continuation_new();
    cont->effect = "effect.async.await";
    reml_continuation_snapshot(cont, &stack_marker);
    int resumed = setjmp(cont->env);
    if (resumed != 0) {
        void* result = cont->resume_payload;
        reml_continuation_free(cont);
        return result;
    }
    reml_resume_frame_t* resume_frame =
        reml_resume_frame_new(reml_resume_trampoline_async, cont);
    void* result = reml_async_await_handler(resume_frame, payload, NULL);
    if (resume_frame->resumed != 0) {
        if (result == NULL && cont->resume_payload != NULL) {
            result = cont->resume_payload;
        }
        reml_continuation_free(cont);
        return result;
    }
    resume_frame->resumed = 1;
    resume_frame->data = NULL;
    reml_continuation_free(cont);
    return result;
}

static void reml_async_task_run(reml_async_task_t* task, void* payload, void* (*resolve)(void*)) {
    reml_async_task_t* previous = g_async_task_running;
    reml_scope_frame_t* waiting_scopes = g_scope_innermost;
    g_async_task_running = task;
    g_scope_innermost = NULL;
    atomic_fetch_add_explicit(&g_async_task_running_threads, 1, memory_order_relaxed);
    void* waiting_panic = reml_panic_detach_state();
    void* value = reml_native_task_poll_cancellation_v1() ? NULL : resolve(payload);
    if (reml_panic_generation() == 0) {
        reml_native_task_poll_cancellation_v1();
    }
    void* failure = reml_panic_generation() != 0 ? reml_panic_take_task_failure(true) : NULL;
    reml_panic_attach_state(waiting_panic);
    if (value == payload) {
        inc_ref(value);
    }
    if (failure) {
        dec_ref(value);
        value = NULL;
    }
    g_async_task_running = previous;
    g_scope_innermost = waiting_scopes;
    atomic_fetch_sub_explicit(&g_async_task_running_threads, 1, memory_order_relaxed);
    reml_async_task_complete(task, value, failure);
}

bool reml_native_task_run_job_v1(void* resume, void* payload, void* (*resolve)(void*)) {
    reml_resume_frame_t* frame = resume;
    if (!frame || frame->fn != reml_async_task_complete_resume) {
        return false;
    }
    reml_async_task_t* task = reml_async_task_claim_frame(frame);
    if (task != NULL) {
        reml_async_task_run(task, payload, resolve);
    }
    dec_ref(payload);
    return true;
}

static void* reml_async_task_handle_new(uint64_t id) {
    void* tag = reml_box_i64(REML_ASYNC_TASK_TAG_HANDLE);
    void* handle = reml_box_i64((int64_t)id);
    void* items[2] = { tag, handle };
    void* tuple = reml_tuple_from(2, items);
    dec_ref(tag);
    dec_ref(handle);
    return tuple;
}

static void* reml_async_select_candidate_main(void* argument) {
    reml_async_task_t* task = argument;
    void* payload = task->queued_payload;
    task->queued_payload = NULL;
    g_async_task_scope_current = task->scope_id;
    g_async_select_candidate_thread = true;
    reml_async_task_run(task, payload, reml_async_resolve_payload);
    dec_ref(payload);
    return NULL;
}

/** 現在のスレッドがタスクを実行中かを返す。取消しを受け取る可能性がある待機だけを区切るために使う。 */
bool reml_native_task_is_running_v1(void) {
    return g_async_task_running != NULL || g_scope_innermost != NULL;
}

/** キューへ渡し、タスクの値を返す。渡せないときはその場で最後まで実行する。 */
static void* reml_async_task_dispatch(reml_async_task_t* task, void* payload) {
    uint64_t id = task->id;
    bool structured = task->structure != REML_TASK_DETACHED;
    int scheduled = 0;
    // 呼び出し側のハンドラは別のスレッドから使えない。引き継ぐ起動では、ある間はその場で実行する。
    if ((structured || reml_effect_stack_depth() == 0) && reml_async_scheduler_enqueue != NULL) {
        reml_async_task_frame_t* frame =
            (reml_async_task_frame_t*)mem_alloc(sizeof(reml_async_task_frame_t));
        frame->frame = (reml_resume_frame_t){.fn = reml_async_task_complete_resume};
        frame->task_id = id;
        inc_ref(payload);
        task->dispatched = true;
        scheduled = reml_async_scheduler_enqueue(&frame->frame, payload) != 0;
        if (!scheduled) {
            dec_ref(payload);
            mem_free(frame);
        }
    }
    if (!scheduled) {
        pthread_mutex_lock(&g_async_task_mutex);
        // その場で実行するタスクは、打ち切られて未完了のまま残っても終了前に待たない。
        // `scope` の子は `scope` が待つ。印は、呼び出し側のハンドラを隠すために残す。
        task->dispatched = structured;
        reml_async_task_run_queued_locked(task);
        pthread_mutex_unlock(&g_async_task_mutex);
    }
    return reml_async_task_handle_new(id);
}

static void reml_async_task_take_completed_locked(
    reml_async_task_t* task, void** value, void** failure
) {
    task->joined = 1;
    *value = task->result;
    *failure = task->failure;
    task->result = NULL;
    task->failure = NULL;
    if (task->cleanup_state == REML_ASYNC_TASK_CLEANUP_PENDING) {
        task->cleanup_state = REML_ASYNC_TASK_CLEANUP_JOINED;
    }
    reml_async_task_detach_locked(task);
}

static bool reml_async_task_take(
    uint64_t id, void** value, void** cancellation, bool* failure_taken
) {
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_t* task = reml_async_task_lookup_locked(id);
    if (!task || task == g_async_task_running || task->joined) {
        pthread_mutex_unlock(&g_async_task_mutex);
        return false;
    }
    task->joined = 1;
    reml_async_task_t* owner = reml_async_task_await_begin_locked(task);
    while (!task->completed) {
        if (!task->cancel_requested && reml_async_wait_interrupted_locked()) {
            (void)reml_async_task_request_locked(task, (reml_string_t){0});
            continue;
        }
        if ((!reml_async_in_scheduler_thread() && !g_async_select_candidate_thread)
            || !reml_async_task_run_queued_locked(task)) {
            pthread_cond_wait(&g_async_task_completed, &g_async_task_mutex);
        }
    }
    reml_async_task_await_end_locked(owner);
    *failure_taken = task->failure_taken;
    reml_async_task_take_completed_locked(task, value, cancellation);
    pthread_mutex_unlock(&g_async_task_mutex);
    reml_async_task_dispose(task);
    return true;
}

/** 待つ側が取り消されていれば、回収した結果を捨てて取消しを送出する。 */
static bool reml_async_task_join_cancelled(void* value, void* failure) {
    if (!reml_native_task_poll_cancellation_v1()) {
        return false;
    }
    dec_ref(value);
    reml_panic_dispose_task_failure(failure);
    return true;
}

/** Observes the native candidates together while holding the task mutex.
 * Null entries are checked by the Rust provider. A selected native task is consumed only when requested.
 * Returns -2 for cancellation, -1 for invalid state, 0 for pending, or 1 for a winner.
 */
int32_t reml_native_task_race_poll_v3(
    void* const* handles, size_t count, size_t ready_rust_index,
    size_t successful_rust_index, bool prefer_success,
    bool cancelled, bool wait, bool take_winner, size_t* winner, void** result
) {
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_t* selected = NULL;
    reml_async_task_t* queued = NULL;
    bool selected_success = prefer_success && successful_rust_index < count;
    size_t index = selected_success ? successful_rust_index : ready_rust_index;
    for (size_t i = 0; i < count; ++i) {
        if (handles[i] == NULL) {
            continue;
        }
        uint64_t id = reml_async_task_id_from_value(handles[i], NULL);
        reml_async_task_t* task = id ? reml_async_task_lookup_locked(id) : NULL;
        if (task == NULL || task->joined || task == g_async_task_running) {
            pthread_mutex_unlock(&g_async_task_mutex);
            return -1;
        }
        bool success = prefer_success && task->failure == NULL;
        if (task->completed
            && ((success && !selected_success) || (success == selected_success && i < index))) {
            selected = task;
            index = i;
            selected_success = success;
        }
        if (!task->started && (queued == NULL || task->id < queued->id)) {
            queued = task;
        }
    }
    if (cancelled) {
        pthread_mutex_unlock(&g_async_task_mutex);
        return -2;
    }
    if (index < count) {
        *winner = index;
        if (!take_winner) {
            pthread_mutex_unlock(&g_async_task_mutex);
            *result = NULL;
            return 1;
        }
        void* value = NULL;
        void* failure = NULL;
        if (selected != NULL) {
            reml_async_task_take_completed_locked(selected, &value, &failure);
        }
        pthread_mutex_unlock(&g_async_task_mutex);
        if (selected != NULL) {
            reml_async_task_dispose(selected);
            *result = failure ? reml_panic_task_failure_result(failure, false)
                              : reml_result_ok_payload(value);
        }
        return 1;
    }
    if (wait && queued != NULL && (reml_async_in_scheduler_thread() || g_async_select_candidate_thread)) {
        reml_async_task_run_queued_locked(queued);
        pthread_mutex_unlock(&g_async_task_mutex);
        return 0;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    if (wait) {
        reml_async_drain_resume_queue();
        reml_async_sleep_internal(1);
    }
    return 0;
}

bool reml_native_task_race_cancel_remaining_v1(
    void* const* handles, size_t count, uint64_t timeout_ns
) {
    uint64_t started = 0;
    bool clock_ready = reml_async_read_monotonic_ns(&started);
    pthread_mutex_lock(&g_async_task_mutex);
    for (size_t i = 0; i < count; ++i) {
        uint64_t id = reml_async_task_id_from_value(handles[i], NULL);
        reml_async_task_t* task = id ? reml_async_task_lookup_locked(id) : NULL;
        if (reml_async_task_request_locked(task, (reml_string_t){0})) {
            task->scope_cancel_requested = true;
            if (task->cleanup_state == REML_ASYNC_TASK_CLEANUP_PENDING) {
                task->cleanup_state = REML_ASYNC_TASK_CLEANUP_CANCELLED;
            }
        }
    }
    for (;;) {
        reml_async_task_t* finished = NULL;
        reml_async_task_t* queued = NULL;
        bool pending = false;
        for (size_t i = 0; i < count; ++i) {
            uint64_t id = reml_async_task_id_from_value(handles[i], NULL);
            reml_async_task_t* task = id ? reml_async_task_lookup_locked(id) : NULL;
            if (task == NULL) {
                continue;
            }
            if (task->completed) {
                if (clock_ready && task->completed_at_ns > started
                    && task->completed_at_ns - started > timeout_ns) {
                    pending = true;
                    continue;
                }
                if (!task->joined) {
                    finished = task;
                    break;
                }
                continue;
            }
            pending = true;
            if (!task->started && (queued == NULL || task->id < queued->id)) {
                queued = task;
            }
        }
        if (finished != NULL) {
            finished->joined = 1;
            if (finished->cleanup_state == REML_ASYNC_TASK_CLEANUP_PENDING) {
                finished->cleanup_state = REML_ASYNC_TASK_CLEANUP_JOINED;
            }
            reml_async_task_detach_locked(finished);
            pthread_mutex_unlock(&g_async_task_mutex);
            reml_async_task_dispose(finished);
            pthread_mutex_lock(&g_async_task_mutex);
            continue;
        }
        uint64_t now = 0;
        if (!pending || !clock_ready || !reml_async_read_monotonic_ns(&now)
            || now - started >= timeout_ns) {
            pthread_mutex_unlock(&g_async_task_mutex);
            return !pending;
        }
        if (queued != NULL && (reml_async_in_scheduler_thread() || g_async_select_candidate_thread)) {
            reml_async_task_run_queued_locked(queued);
            continue;
        }
        pthread_mutex_unlock(&g_async_task_mutex);
        reml_async_sleep_internal(1);
        pthread_mutex_lock(&g_async_task_mutex);
    }
}

void reml_native_task_note_race_cleanup_incomplete_v1(void) {
    if (reml_native_task_cancel_requested_v1()) {
        reml_native_task_poll_cancellation_v1();
        reml_panic_record_task_cleanup_incomplete_v1();
    }
}

void* reml_native_task_join_result_v1(void* task) {
    void* value = NULL;
    uint64_t id = reml_async_task_id_from_value(task, NULL);
    if (id == 0) {
        return NULL;
    }
    void* cancellation = NULL;
    bool failure_taken = false;
    if (!reml_async_task_take(id, &value, &cancellation, &failure_taken)) {
        return reml_async_error_result(11, "task was already joined or is invalid", false);
    }
    if (reml_async_task_join_cancelled(value, cancellation)) {
        return NULL;
    }
    if (cancellation) {
        return reml_panic_task_failure_result(cancellation, false);
    }
    return reml_result_ok_payload(value);
}

/** 標準関数の起動。`scope_id` が0でなければ、そのスコープの子として登録する。 */
void* reml_native_task_spawn_v1(void* work, uint64_t scope_id) {
    uint64_t previous = g_async_task_scope_current;
    if (scope_id != 0) {
        g_async_task_scope_current = scope_id;
    }
    reml_async_task_t* task = reml_async_task_new(work, false);
    g_async_task_scope_current = previous;
    if (scope_id != 0) {
        pthread_mutex_lock(&g_async_task_mutex);
        task->scoped_member = true;
        if (reml_scope_frame_find_locked(scope_id) != NULL) {
            task->structure = REML_TASK_SPAWNED;
        }
        pthread_mutex_unlock(&g_async_task_mutex);
    }
    return reml_async_task_dispatch(task, work);
}

/** `task_scope.cancel` の対象となる、未完了の子へ取消しを要求する。 */
void reml_native_task_scope_cancel_members_v1(uint64_t scope_id) {
    pthread_mutex_lock(&g_async_task_mutex);
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id == scope_id && !task->joined && !task->completed
            && (task->scoped_member || task->structure != REML_TASK_DETACHED)) {
            (void)reml_async_task_request_locked(task, (reml_string_t){0});
        }
    }
    pthread_mutex_unlock(&g_async_task_mutex);
}

static bool reml_scope_wait(reml_scope_frame_t* frame, bool first, bool until_done);

/**
 * 言語の `scope` なら、子の完了だけを待って true を返す。結果と失敗は `join` と `scope` が受け取る。
 */
bool reml_native_task_scope_wait_children_v1(uint64_t scope_id) {
    pthread_mutex_lock(&g_async_task_mutex);
    reml_scope_frame_t* frame = reml_scope_frame_find_locked(scope_id);
    pthread_mutex_unlock(&g_async_task_mutex);
    if (frame == NULL) {
        return false;
    }
    if (!reml_scope_wait(frame, false, false)) {
        (void)reml_native_task_poll_cancellation_v1();
    }
    return true;
}

/** `task_scope.join_all`。起動順に回収し、最初の失敗を返す。すべて成功すれば NULL。 */
void* reml_native_task_scope_join_members_v1(uint64_t scope_id) {
    for (;;) {
        uint64_t next = 0;
        pthread_mutex_lock(&g_async_task_mutex);
        for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
            if (task->scope_id == scope_id && task->scoped_member && !task->joined
                && (next == 0 || task->id < next)) {
                next = task->id;
            }
        }
        pthread_mutex_unlock(&g_async_task_mutex);
        if (next == 0) {
            return NULL;
        }
        void* handle = reml_async_task_handle_new(next);
        void* result = reml_native_task_join_result_v1(handle);
        dec_ref(handle);
        if (result == NULL || !reml_is_ctor_Ok(result)) {
            return result;
        }
        dec_ref(result);
    }
}

/** 正常終了の前に、ワーカーへ渡したまま回収されていないタスクの完了を待つ。 */
void reml_native_task_drain_spawned_v1(void) {
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_t* task = g_async_task_head;
    while (task != NULL) {
        if (!task->dispatched || task->completed) {
            task = task->next;
            continue;
        }
        if (!reml_async_task_run_queued_locked(task)) {
            pthread_cond_wait(&g_async_task_completed, &g_async_task_mutex);
        }
        task = g_async_task_head;
    }
    pthread_mutex_unlock(&g_async_task_mutex);
}

/** 式の `scope` か `race` を始め、`TaskScope` の値を返す。 */
static void* reml_scope_enter(void) {
    reml_scope_frame_t* frame = calloc(1, sizeof(*frame));
    if (frame == NULL) {
        panic("scope allocation failed");
    }
    frame->scope_id = reml_std_concurrency_task_scope_begin("scope");
    frame->outer = g_scope_innermost;
    frame->cleanup_depth = reml_panic_cleanup_depth();
    frame->panic_generation = reml_panic_generation();
    atomic_init(&frame->failed, false);
    pthread_mutex_lock(&g_async_task_mutex);
    frame->next = g_scope_frames;
    g_scope_frames = frame;
    pthread_mutex_unlock(&g_async_task_mutex);
    g_scope_innermost = frame;
    atomic_fetch_add_explicit(&g_async_task_running_threads, 1, memory_order_relaxed);
    return reml_box_i64((int64_t)frame->scope_id);
}

/** 閉じていなければ、その `scope` を返す。中の `scope` は先に閉じるので、いつも最も内側にある。 */
static reml_scope_frame_t* reml_scope_open_frame(void* token) {
    reml_scope_frame_t* frame = g_scope_innermost;
    return frame != NULL && frame->scope_id == (uint64_t)reml_unbox_i64(token) ? frame : NULL;
}

/**
 * 子がすべて終わるまで待つ。`race` では最初の1つを待つ。
 *
 * 待っている側が中断されたら false を返す。取消しを要求した後の待機は `until_done` を指定し、
 * 始まっていない子をこのスレッドで終わらせる。
 */
static bool reml_scope_wait(reml_scope_frame_t* frame, bool first, bool until_done) {
    pthread_mutex_lock(&g_async_task_mutex);
    for (;;) {
        if (!until_done && reml_async_wait_interrupted_locked()) {
            pthread_mutex_unlock(&g_async_task_mutex);
            return false;
        }
        if (first && frame->race_winner != 0) {
            break;
        }
        reml_async_task_t* pending = NULL;
        reml_async_task_t* queued = NULL;
        for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
            if (task->scope_id != frame->scope_id || task->completed) {
                continue;
            }
            pending = task;
            if (!task->started && (queued == NULL || task->id < queued->id)) {
                queued = task;
            }
        }
        if (pending == NULL) {
            break;
        }
        if (queued != NULL
            && (until_done || reml_async_in_scheduler_thread() || g_async_select_candidate_thread)) {
            reml_async_task_t* owner = reml_async_task_await_begin_locked(queued);
            (void)reml_async_task_run_queued_locked(queued);
            reml_async_task_await_end_locked(owner);
            continue;
        }
        pthread_cond_wait(&g_async_task_completed, &g_async_task_mutex);
    }
    pthread_mutex_unlock(&g_async_task_mutex);
    return true;
}

/** 終わった子を回収し、`scope` を取り除く。子の失敗があれば呼び出し元へ伝える。 */
static void reml_scope_dismantle(reml_scope_frame_t* frame) {
    reml_async_task_scope_join_completed_all(frame->scope_id, NULL);
    reml_std_concurrency_task_scope_leave(frame->scope_id);
    (void)reml_async_task_scope_finish_registered(frame->scope_id, false, NULL);
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_scope_reclaim_locked(frame->scope_id);
    reml_scope_frame_t** link = &g_scope_frames;
    while (*link != frame) {
        link = &(*link)->next;
    }
    *link = frame->next;
    bool owner_cancelled = g_async_task_running != NULL && g_async_task_running->cancel_requested;
    pthread_mutex_unlock(&g_async_task_mutex);
    g_scope_innermost = frame->outer;
    atomic_fetch_sub_explicit(&g_async_task_running_threads, 1, memory_order_relaxed);
    if (atomic_load_explicit(&frame->failed, memory_order_acquire)) {
        reml_panic_resolve_scope(
            frame->failure, frame->returned, frame->cleanup_depth, frame->panic_generation,
            owner_cancelled && frame->cleanup_depth == 0
        );
    }
    free(frame);
}

/** 残りの子を取り消し、後始末を待って閉じる。 */
static void reml_scope_abort(reml_scope_frame_t* frame) {
    pthread_mutex_lock(&g_async_task_mutex);
    reml_scope_cancel_children_locked(frame->scope_id);
    pthread_mutex_unlock(&g_async_task_mutex);
    // `Task.cancellation` で渡した印も取消しにする。
    (void)reml_async_task_scope_finish_registered(frame->scope_id, true, NULL);
    (void)reml_scope_wait(frame, false, true);
    reml_scope_dismantle(frame);
}

static void* reml_scope_finish(void* token) {
    reml_scope_frame_t* frame = reml_scope_open_frame(token);
    if (frame == NULL) {
        return NULL;
    }
    if (reml_scope_wait(frame, false, false)) {
        reml_scope_dismantle(frame);
        return NULL;
    }
    if (atomic_load_explicit(&frame->failed, memory_order_acquire)) {
        reml_scope_abort(frame);
    } else {
        // 外側の `scope` の失敗か、このタスクの取消し。後始末の `scope_close` が閉じる。
        (void)reml_native_task_poll_cancellation_v1();
    }
    return NULL;
}

static void* reml_scope_close(void* token) {
    reml_scope_frame_t* frame = reml_scope_open_frame(token);
    if (frame != NULL) {
        reml_scope_abort(frame);
    }
    return NULL;
}

/** 言語の `spawn`。最も内側の `scope` の子として起動する。呼び出し側のハンドラは引き継がない。 */
static void* reml_scope_spawn(void* payload, bool propagates_error) {
    reml_scope_frame_t* frame = g_scope_innermost;
    if (frame == NULL) {
        panic("spawn requires an enclosing scope");
    }
    uint64_t previous = g_async_task_scope_current;
    g_async_task_scope_current = frame->scope_id;
    reml_async_task_t* task = reml_async_task_new(payload, false);
    g_async_task_scope_current = previous;
    task->structure = propagates_error ? REML_TASK_SPAWNED_TRY : REML_TASK_SPAWNED;
    return reml_async_task_dispatch(task, payload);
}

/** `race` の枝を、専用のスレッドで始める。ワーカーの空きを待つと、期限の枝が遅れて始まる。 */
static bool reml_race_arm(void* payload) {
    reml_scope_frame_t* frame = g_scope_innermost;
    uint64_t previous = g_async_task_scope_current;
    g_async_task_scope_current = frame->scope_id;
    inc_ref(payload);
    reml_async_task_t* task = reml_async_task_new(payload, true);
    g_async_task_scope_current = previous;
    task->structure = REML_TASK_RACE_ARM;
    task->race_index = frame->race_count++;
    pthread_t thread;
    if (pthread_create(&thread, NULL, reml_async_select_candidate_main, task) != 0) {
        pthread_mutex_lock(&g_async_task_mutex);
        reml_async_task_detach_locked(task);
        pthread_mutex_unlock(&g_async_task_mutex);
        dec_ref(payload);
        reml_async_task_dispose(task);
        static const char message[] = "race could not start a thread";
        reml_panic_raise(message, sizeof(message) - 1);
        return false;
    }
    pthread_detach(thread);
    return true;
}

/** 選ばれた枝の結果を取り出し、枝の番号を返す。残りに終わった枝があれば、次の候補にする。 */
static int64_t reml_race_take_winner(reml_scope_frame_t* frame, void** value, void** failure) {
    pthread_mutex_lock(&g_async_task_mutex);
    reml_async_task_t* winner = reml_async_task_lookup_locked(frame->race_winner);
    int64_t index = winner->race_index;
    reml_async_task_take_completed_locked(winner, value, failure);
    reml_async_task_t* next = NULL;
    for (reml_async_task_t* task = g_async_task_head; task != NULL; task = task->next) {
        if (task->scope_id == frame->scope_id && task->completed
            && (next == NULL || task->race_index < next->race_index)) {
            next = task;
        }
    }
    frame->race_winner = next != NULL ? next->id : 0;
    pthread_mutex_unlock(&g_async_task_mutex);
    reml_async_task_dispose(winner);
    return index;
}

static void* reml_race_wait(void* token) {
    reml_scope_frame_t* frame = reml_scope_open_frame(token);
    if (!reml_scope_wait(frame, true, false)) {
        (void)reml_native_task_poll_cancellation_v1();
        return NULL;
    }
    void* value = NULL;
    void* failure = NULL;
    int64_t index = reml_race_take_winner(frame, &value, &failure);
    reml_scope_abort(frame);
    // 後始末の待機で別のタスクを動かすことがあるので、終わってから置く。
    g_race_value = value;
    g_race_failure = failure;
    return reml_box_i64(index);
}

static void* reml_race_take(void) {
    void* value = g_race_value;
    void* failure = g_race_failure;
    g_race_value = NULL;
    g_race_failure = NULL;
    if (failure != NULL) {
        reml_panic_restore_task_failure(failure);
    }
    return value;
}

/**
 * `Task.race`・`first_ok`・`timeout` の本体。計算を同時に始め、残りの後始末を終えてから戻る。
 *
 * 1 は選んだ計算の値を `results[*winner]` に置いた。0 は `first_ok` ですべて `Err` だったか、
 * 計算がなかった。-1 は計算の `panic` か、待っている側の取消しを送出した。
 * `results` に置いた値の所有権は呼び出し元へ渡す。
 */
int32_t reml_native_task_race_works_v1(
    void* const* works, size_t count, bool first_ok, size_t* winner, void** results
) {
    if (count == 0) {
        return 0;
    }
    dec_ref(reml_scope_enter());
    reml_scope_frame_t* frame = g_scope_innermost;
    for (size_t index = 0; index < count; ++index) {
        if (!reml_race_arm(works[index])) {
            reml_scope_abort(frame);
            return -1;
        }
    }
    for (size_t remaining = count; remaining > 0; --remaining) {
        if (!reml_scope_wait(frame, true, false)) {
            reml_scope_abort(frame);
            (void)reml_native_task_poll_cancellation_v1();
            return -1;
        }
        void* value = NULL;
        void* failure = NULL;
        size_t index = (size_t)reml_race_take_winner(frame, &value, &failure);
        if (failure != NULL) {
            reml_scope_abort(frame);
            dec_ref(value);
            reml_panic_restore_task_failure(failure);
            return -1;
        }
        results[index] = value;
        if (!first_ok || !reml_is_ctor_Err(value)) {
            *winner = index;
            reml_scope_abort(frame);
            return 1;
        }
    }
    reml_scope_abort(frame);
    return 0;
}

/** `join`。成功値を返す。子の失敗は `scope` が知らせ、個別に取り消した子は `panic` にする。 */
static void* reml_async_join_perform(void* task) {
    void* value = NULL;
    uint64_t id = reml_async_task_id_from_value(task, &value);
    if (id == 0) {
        if (!value) {
            panic("async join received invalid task");
        }
        return value;
    }
    void* failure = NULL;
    bool failure_taken = false;
    if (!reml_async_task_take(id, &value, &failure, &failure_taken)) {
        static const char message[] = "task was already joined";
        reml_panic_raise(message, sizeof(message) - 1);
        return NULL;
    }
    if (reml_async_task_join_cancelled(value, failure)) {
        return NULL;
    }
    if (failure || failure_taken) {
        if (!failure || reml_panic_task_failure_is_cancellation(failure)) {
            static const char message[] = "joined task was cancelled";
            dec_ref(value);
            reml_panic_dispose_task_failure(failure);
            reml_panic_raise(message, sizeof(message) - 1);
        } else {
            reml_panic_restore_task_failure(failure);
        }
        return NULL;
    }
    return value;
}

/** Internal state and join information for a Thread fiber handle. */
typedef struct reml_thread_fiber_handle {
    reml_fiber_context_t* context;
    void* result;
    int completed;
    int joined;
    reml_resume_frame_t* join_resume;
    reml_fiber_context_t* join_waiter_ctx;
    uint64_t scheduler_id;
    uint64_t last_resume_id;
    uint64_t join_waiter_id;
    uint64_t join_resume_id;
} reml_thread_fiber_handle_t;

/** Arguments passed to the start trampoline when spawning a Thread fiber. */
typedef struct reml_thread_start {
    reml_thread_fiber_handle_t* handle;
    void* thunk;
} reml_thread_start_t;

static reml_scheduler_t* g_thread_scheduler = NULL;
static uint64_t g_thread_next_id = 1;
static reml_fiber_context_t g_thread_root_fiber = {0, NULL, REML_FIBER_STATUS_RUNNING, NULL};
static int g_thread_tls_override_checked = 0;

/** Treats an environment flag as enabled for 1, true, or TRUE. */
static int reml_env_flag_enabled(const char* name) {
    const char* flag = getenv(name);
    if (flag == NULL || flag[0] == '\0') {
        return 0;
    }
    if (strcmp(flag, "1") == 0 || strcmp(flag, "true") == 0 || strcmp(flag, "TRUE") == 0) {
        return 1;
    }
    return 0;
}

/** Applies the fiber TLS disable override once. */
static void reml_thread_apply_tls_override(void) {
    if (g_thread_tls_override_checked) {
        return;
    }
    g_thread_tls_override_checked = 1;
    if (reml_env_flag_enabled("REML_FIBER_TLS_DISABLED")) {
        reml_fiber_set_tls_enabled(0);
    }
}

/** Checks the test flag that forces thread spawn to fail. */
static int reml_thread_spawn_forced_failure(void) {
    return reml_env_flag_enabled("REML_THREAD_SPAWN_FAIL");
}

/** Checks the test flag that forces a panic when starting a Thread fiber. */
static int reml_thread_force_panic(void) {
    return reml_env_flag_enabled("REML_THREAD_PANIC");
}

/** Checks the test flag that forces an unknown result kind in fiber completion audits. */
static int reml_thread_force_result_kind_unknown(void) {
    return reml_env_flag_enabled("REML_FIBER_RESULT_KIND_UNKNOWN");
}

/** Lazily initializes and returns the Thread scheduler. */
static reml_scheduler_t* reml_thread_scheduler(void) {
    if (g_thread_scheduler == NULL) {
        g_thread_scheduler = reml_scheduler_new();
    }
    return g_thread_scheduler;
}

/** Returns the current fiber context, using the root context if unset. */
static reml_fiber_context_t* reml_thread_current_fiber(void) {
    reml_fiber_context_t* current = reml_fiber_current();
    if (current != NULL) {
        return current;
    }
    if (g_thread_root_fiber.effect_stack == NULL) {
        g_thread_root_fiber.effect_stack = reml_effect_stack_current();
    }
    return &g_thread_root_fiber;
}

/** Checks that the TLS requirements for Thread fibers are met. */
static int reml_thread_fiber_capability_ok(void) {
    reml_thread_apply_tls_override();
    if (reml_fiber_tls_enabled()) {
        return 1;
    }
    reml_runtime_emit_fiber_stage_mismatch();
    reml_std_system_audit_emit_effect("effects.contract.stage_mismatch");
    reml_std_system_diagnostics_emit_effect(
        "effects.contract.stage_mismatch",
        "runtime.fiber is not registered (thread.local capability is unavailable)"
    );
    panic("runtime.fiber is not registered (thread.local capability is unavailable)");
    return 0;
}

/** Handles auditing, diagnostics, and panic when thread spawn fails. */
static void reml_thread_spawn_failed(const char* detail) {
    reml_std_system_audit_emit_effect("effects.thread.spawn_failed");
    reml_std_system_diagnostics_emit_effect("effects.thread.spawn_failed", detail);
    panic(detail);
}

/** Conditionally releases the context and result retained by a Thread fiber handle. */
static void reml_thread_fiber_release_resources(reml_thread_fiber_handle_t* handle,
                                                int release_result) {
    if (handle == NULL) {
        return;
    }
    if (release_result && handle->result != NULL) {
        dec_ref(handle->result);
        handle->result = NULL;
    }
    if (handle->context != NULL) {
        if (handle->context->effect_stack != NULL) {
            reml_effect_stack_free(handle->context->effect_stack);
            handle->context->effect_stack = NULL;
        }
        free(handle->context);
        handle->context = NULL;
    }
}

/** Releases the Thread fiber handle and its resources. */
static void reml_thread_fiber_release_handle(reml_thread_fiber_handle_t* handle,
                                             int release_result) {
    if (handle == NULL) {
        return;
    }
    reml_thread_fiber_release_resources(handle, release_result);
    free(handle);
}

/**
 * @brief Destroys a Thread fiber handle and audits disposal if it was not joined.
 * @param[in] fiber_handle Fiber handle to destroy.
 */
void reml_thread_fiber_drop(void* fiber_handle) {
    if (fiber_handle == NULL) {
        return;
    }
    reml_thread_fiber_handle_t* handle = (reml_thread_fiber_handle_t*)fiber_handle;
    if (handle->joined) {
        reml_thread_fiber_release_handle(handle, 0);
        return;
    }
    if (handle->context != NULL) {
        reml_std_system_audit_fiber_dropped(
            handle->context->fiber_id,
            handle->scheduler_id,
            handle->last_resume_id,
            2u
        );
    }
    handle->joined = 1;
    if (handle->join_resume != NULL) {
        reml_resume_frame_t* resume = handle->join_resume;
        handle->join_resume = NULL;
        reml_std_system_audit_emit_effect("effects.thread.join_invalid");
        reml_std_system_diagnostics_emit_effect(
            "effects.thread.join_invalid",
            "fiber dropped while join is pending"
        );
        if (handle->join_waiter_ctx != NULL) {
            reml_fiber_switch(handle->join_waiter_ctx);
        }
        handle->join_waiter_ctx = NULL;
        reml_resume_invoke(resume, NULL);
    }
    reml_thread_fiber_release_handle(handle, 1);
}

/** Trampoline that starts a Thread fiber when the scheduler invokes it. */
static void* reml_thread_fiber_start(reml_resume_frame_t* frame, void* payload) {
    (void)payload;
    if (frame == NULL || frame->data == NULL) {
        panic("thread fiber start frame is null");
    }
    reml_thread_start_t* start = (reml_thread_start_t*)frame->data;
    reml_thread_fiber_handle_t* handle = start->handle;
    if (handle == NULL || handle->context == NULL) {
        panic("thread fiber handle is null");
    }
    handle->last_resume_id = frame->resume_id;
    void* thunk = start->thunk;
    free(start);
    reml_fiber_switch(handle->context);
    handle->context->status = REML_FIBER_STATUS_RUNNING;
    reml_fiber_mark_started(handle->context->fiber_id);
    if (reml_thread_force_panic()) {
        panic("thread fiber forced panic");
    }
    void* result = reml_call(thunk, 0, NULL);
    handle->result = result;
    if (handle->result != NULL) {
        inc_ref(handle->result);
    }
    handle->completed = 1;
    handle->context->status = REML_FIBER_STATUS_DONE;
    uint32_t result_kind = handle->result != NULL ? 1u : 0u;
    if (reml_thread_force_result_kind_unknown()) {
        result_kind = 2u;
    }
    reml_std_system_audit_fiber_completed(
        handle->context->fiber_id,
        handle->scheduler_id,
        handle->last_resume_id,
        (uint32_t)handle->context->status,
        result_kind
    );
    if (handle->join_resume != NULL) {
        if (handle->join_waiter_id != 0 || handle->join_resume_id != 0) {
            size_t queue_depth = reml_sched_queue_depth(reml_thread_scheduler());
            reml_std_system_audit_fiber_woken(
                handle->join_waiter_id,
                handle->scheduler_id,
                handle->join_resume_id,
                handle->context != NULL ? handle->context->fiber_id : 0,
                queue_depth
            );
        }
        reml_resume_frame_t* resume = handle->join_resume;
        handle->join_resume = NULL;
        handle->join_waiter_id = 0;
        handle->join_resume_id = 0;
        if (handle->join_waiter_ctx != NULL) {
            reml_fiber_switch(handle->join_waiter_ctx);
        }
        handle->join_waiter_ctx = NULL;
        reml_resume_invoke(resume, result);
    }
    return result;
}

/** Handles `Thread.spawn` and returns a fiber handle. */
static void* reml_thread_spawn_perform(void* payload) {
    if (!reml_thread_fiber_capability_ok()) {
        return NULL;
    }
    if (payload == NULL) {
        panic("thread spawn received null thunk");
    }
    if (reml_thread_spawn_forced_failure()) {
        reml_thread_spawn_failed("thread spawn forced failure");
    }
    reml_thread_fiber_handle_t* handle =
        (reml_thread_fiber_handle_t*)malloc(sizeof(reml_thread_fiber_handle_t));
    if (handle == NULL) {
        reml_thread_spawn_failed("thread fiber handle allocation failed");
    }
    memset(handle, 0, sizeof(reml_thread_fiber_handle_t));
    reml_fiber_context_t* context =
        (reml_fiber_context_t*)malloc(sizeof(reml_fiber_context_t));
    if (context == NULL) {
        reml_thread_spawn_failed("thread fiber context allocation failed");
    }
    context->fiber_id = g_thread_next_id++;
    context->effect_stack = reml_effect_stack_new();
    context->status = REML_FIBER_STATUS_SUSPENDED;
    handle->context = context;
    reml_scheduler_t* scheduler = reml_thread_scheduler();
    handle->scheduler_id = reml_sched_id(scheduler);
    reml_thread_start_t* start =
        (reml_thread_start_t*)malloc(sizeof(reml_thread_start_t));
    if (start == NULL) {
        reml_thread_spawn_failed("thread fiber start allocation failed");
    }
    start->handle = handle;
    start->thunk = payload;
    reml_resume_frame_t* resume_frame =
        reml_resume_frame_new(reml_thread_fiber_start, start);
    reml_sched_enqueue(scheduler, context, resume_frame);
    handle->last_resume_id = resume_frame->resume_id;
    {
        reml_fiber_context_t* parent = reml_thread_current_fiber();
        uint64_t parent_id = parent != NULL ? parent->fiber_id : 0;
        reml_std_system_audit_fiber_spawned(
            context->fiber_id,
            parent_id,
            handle->scheduler_id,
            handle->last_resume_id,
            (uint64_t)(uintptr_t)context->effect_stack
        );
    }
    return handle;
}

/** Handles `Thread.yield` by yielding control to the next runnable fiber. */
static void* reml_thread_yield_perform(void* payload) {
    if (!reml_thread_fiber_capability_ok()) {
        return NULL;
    }
    (void)payload;
    reml_fiber_context_t* current = reml_thread_current_fiber();
    reml_scheduler_t* scheduler = reml_thread_scheduler();
    uint8_t stack_marker = 0;
    reml_continuation_t* cont = reml_continuation_new();
    cont->effect = "Thread::yield";
    reml_continuation_snapshot(cont, &stack_marker);
    int resumed = setjmp(cont->env);
    if (resumed != 0) {
        void* result = cont->resume_payload;
        reml_continuation_free(cont);
        return result;
    }
    reml_resume_frame_t* resume_frame =
        reml_resume_frame_new(reml_resume_trampoline_simple, cont);
    reml_sched_enqueue(scheduler, current, resume_frame);
    if (current != NULL) {
        reml_std_system_audit_fiber_yielded(
            current->fiber_id,
            reml_sched_id(scheduler),
            resume_frame->resume_id,
            reml_sched_queue_depth(scheduler)
        );
    }
    reml_fiber_context_t* next = NULL;
    reml_resume_frame_t* next_resume = NULL;
    if (!reml_sched_dequeue(scheduler, &next, &next_resume) || next_resume == NULL) {
        return NULL;
    }
    reml_fiber_switch(next);
    return reml_resume_invoke(next_resume, NULL);
}

/** Handles `Thread.join` by waiting for the fiber to complete. */
static void* reml_thread_join_perform(void* fiber_handle) {
    if (!reml_thread_fiber_capability_ok()) {
        return NULL;
    }
    if (fiber_handle == NULL) {
        panic("thread join received null handle");
    }
    reml_thread_fiber_handle_t* handle = (reml_thread_fiber_handle_t*)fiber_handle;
    if (reml_debug_resume_enabled()) {
        fprintf(stderr,
                "[DEBUG] join perform: handle=%p joined=%d completed=%d join_resume=%p context=%p\n",
                (void*)handle,
                handle->joined,
                handle->completed,
                (void*)handle->join_resume,
                (void*)handle->context);
    }
    if (handle->joined || handle->join_resume != NULL) {
        reml_std_system_audit_emit_effect("effects.thread.join_invalid");
        reml_std_system_diagnostics_emit_effect(
            "effects.thread.join_invalid",
            "thread join called more than once"
        );
        panic("thread join called more than once");
    }
    if (handle->completed) {
        handle->joined = 1;
        void* result = handle->result;
        reml_thread_fiber_release_resources(handle, 0);
        return result;
    }
    reml_fiber_context_t* current = reml_thread_current_fiber();
    reml_scheduler_t* scheduler = reml_thread_scheduler();
    uint8_t stack_marker = 0;
    reml_continuation_t* cont = reml_continuation_new();
    cont->effect = "Thread::join";
    reml_continuation_snapshot(cont, &stack_marker);
    int resumed = setjmp(cont->env);
    if (resumed != 0) {
        if (reml_debug_resume_enabled()) {
            fprintf(stderr,
                    "[DEBUG] join resumed: handle=%p result=%p\n",
                    (void*)handle,
                    cont->resume_payload);
        }
        handle->joined = 1;
        void* result = cont->resume_payload;
        reml_continuation_free(cont);
        reml_thread_fiber_release_resources(handle, 0);
        if (reml_debug_resume_enabled()) {
            fprintf(stderr,
                    "[DEBUG] join cleanup done: handle=%p\n",
                    (void*)handle);
        }
        return result;
    }
    reml_resume_frame_t* resume_frame =
        reml_resume_frame_new(reml_resume_trampoline_simple, cont);
    reml_sched_assign_resume_id(scheduler, resume_frame);
    handle->join_resume = resume_frame;
    handle->join_waiter_id = current != NULL ? current->fiber_id : 0;
    handle->join_resume_id = resume_frame->resume_id;
    handle->join_waiter_ctx = current;
    if (current != NULL) {
        reml_std_system_audit_fiber_parked(
            current->fiber_id,
            reml_sched_id(scheduler),
            resume_frame->resume_id,
            handle->context != NULL ? handle->context->fiber_id : 0,
            reml_sched_queue_depth(scheduler)
        );
    }
    reml_sched_park(scheduler, current);
    reml_fiber_context_t* next = NULL;
    reml_resume_frame_t* next_resume = NULL;
    if (!reml_sched_dequeue(scheduler, &next, &next_resume) || next_resume == NULL) {
        reml_std_system_audit_emit_effect("effects.thread.join_invalid");
        reml_std_system_diagnostics_emit_effect(
            "effects.thread.join_invalid",
            "thread join has no runnable fiber to resume"
        );
        return NULL;
    }
    reml_fiber_switch(next);
    return reml_resume_invoke(next_resume, NULL);
}

/** Dispatches by effect name to a built-in operation or a registered handler. */
extern void* reml_std_io_effect_v1(const char* effect, void* payload, uint64_t launch);

static void* reml_perform_impl(
    const char* effect, void* payload, bool standard_io, bool payload_owned, uint64_t launch
) {
    if (effect == NULL) {
        panic("perform effect is null");
    }
    if (getenv("REML_IO_TRACE") != NULL) {
        if (strncmp(effect, "IO::", 4) == 0
            || strncmp(effect, "IO.", 3) == 0) {
            fprintf(stderr, "[io-trace] perform %s payload=%p\n", effect, payload);
        }
    }
    static const char async_prefix[] = "effect.async.";
    if (strncmp(effect, async_prefix, sizeof(async_prefix) - 1) == 0) {
        const char* operation = effect + sizeof(async_prefix) - 1;
        if (strcmp(operation, "spawn") == 0) {
            return reml_scope_spawn(payload, false);
        }
        if (strcmp(operation, "spawn_try") == 0) {
            return reml_scope_spawn(payload, true);
        }
        if (strcmp(operation, "join") == 0) {
            return reml_async_join_perform(payload);
        }
        if (strcmp(operation, "scope_enter") == 0) {
            return reml_scope_enter();
        }
        if (strcmp(operation, "scope_finish") == 0) {
            return reml_scope_finish(payload);
        }
        if (strcmp(operation, "scope_close") == 0) {
            return reml_scope_close(payload);
        }
        if (strcmp(operation, "race_arm") == 0) {
            (void)reml_race_arm(payload);
            return NULL;
        }
        if (strcmp(operation, "race_wait") == 0) {
            return reml_race_wait(payload);
        }
        if (strcmp(operation, "race_take") == 0) {
            return reml_race_take();
        }
    }
    reml_effect_frame_t* frame = reml_effect_stack_find(effect);
    if ((frame == NULL || frame->handler_ptr == NULL)
        && (strcmp(effect, "Time::sleep") == 0
            || strcmp(effect, "Time.sleep") == 0
            || strcmp(effect, "std::time::sleep") == 0
            || strcmp(effect, "std.time.sleep") == 0)) {
        return reml_time_sleep_perform(payload);
    }
    // ワーカー上でも、このタスクが設置したハンドラは通常どおり使える。
    if (reml_async_in_scheduler_thread() && (frame == NULL || frame->handler_ptr == NULL)) {
        if (strcmp(effect, "effect.async.await") == 0) {
            /* 現在のワーカーで待機を進め、同じキューに再開処理を預けない。 */
            return reml_async_resolve_payload(payload);
        }
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "perform called in async scheduler thread (payload must be pure)"
        );
        panic("perform called in async scheduler thread");
    }
    if (frame == NULL || frame->handler_ptr == NULL) {
        if (standard_io) {
            return reml_std_io_effect_v1(effect, payload, launch);
        }
        if (strcmp(effect, "std::time::now") == 0
            || strcmp(effect, "std.time.now") == 0
            || strcmp(effect, "Time::now") == 0
            || strcmp(effect, "Time.now") == 0) {
            return reml_time_now_perform(0);
        }
        if (strcmp(effect, "std::time::instant_now") == 0
            || strcmp(effect, "std.time.instant_now") == 0
            || strcmp(effect, "Time::instant_now") == 0
            || strcmp(effect, "Time.instant_now") == 0) {
            return reml_time_now_perform(1);
        }
        if (strcmp(effect, "effect.async.await") == 0) {
            if (g_async_select_candidate_thread) {
                if (reml_native_task_poll_cancellation_v1()) {
                    return NULL;
                }
                void* value = reml_async_resolve_payload(payload);
                if (reml_native_task_poll_cancellation_v1()) {
                    if (value != payload) {
                        dec_ref(value);
                    }
                    return NULL;
                }
                return value;
            }
            return reml_async_await_perform(payload);
        }
        if (strcmp(effect, "Thread::spawn") == 0
            || strcmp(effect, "Thread.spawn") == 0
        ) {
            return reml_thread_spawn_perform(payload);
        }
        if (strcmp(effect, "Thread::yield") == 0
            || strcmp(effect, "Thread.yield") == 0
        ) {
            return reml_thread_yield_perform(payload);
        }
        if (strcmp(effect, "Thread::join") == 0
            || strcmp(effect, "Thread.join") == 0
        ) {
            return reml_thread_join_perform(payload);
        }
        if (strcmp(effect, "effect.generator.yield") == 0
            || strcmp(effect, "Generator::yield") == 0
            || strcmp(effect, "Generator.yield") == 0) {
            return reml_generator_yield_perform(effect, payload, false);
        }
        if (g_io_perform_hook != NULL) {
            void* io_result = g_io_perform_hook(effect, payload);
            if (io_result != NULL) {
                return io_result;
            }
        }
        if (reml_runtime_io_perform != NULL) {
            void* io_result = reml_runtime_io_perform(effect, payload);
            if (io_result != NULL) {
                return io_result;
            }
        }
        reml_emit_unhandled_operation(effect);
        return NULL;
    }
    reml_effect_handler_fn handler = (reml_effect_handler_fn)frame->handler_ptr;
    reml_effect_handle_scope_t* handle_scope = frame->handle_scope_ptr;
    if (frame->resume_fn_ptr == NULL) {
        reml_std_system_audit_emit_effect("effects.handler.invalid_resume");
        reml_std_system_diagnostics_emit_effect(
            "effects.handler.invalid_resume",
            "resume function pointer is null"
        );
        panic("resume fn pointer is null");
    }
    uint8_t stack_marker = 0;
    reml_continuation_t* cont = reml_continuation_new();
    cont->effect = effect;
    cont->handle_scope = handle_scope;
    reml_continuation_snapshot(cont, &stack_marker);
    int resumed = setjmp(cont->env);
    if (resumed != 0) {
        void* result = cont->resume_payload;
        return result;
    }
    reml_resume_frame_t* resume_frame =
        reml_resume_frame_new((reml_resume_fn)frame->resume_fn_ptr, cont);
    reml_effect_defer_t pending;
    if (handle_scope != NULL) {
        // 操作節で生じる効果からは中断した処理を一つの後始末として扱う。
        // 通常の再開後に操作節へ戻っても、処理済みの defer は復活しない。
        *reml_effect_defer_slot() = handle_scope->defer_base;
        reml_effect_defer_push(&pending, reml_effect_drop_resume_frame, resume_frame);
    }
    reml_effect_defer_t handler_payload_cleanup;
    if (payload_owned) {
        // perform 側が再開して引数を解放した後も、操作節は自分の引数を読める。
        inc_ref(payload);
        reml_effect_defer_push(&handler_payload_cleanup, dec_ref, payload);
    }
    reml_effect_stack_mask_t** masks = reml_effect_stack_mask_slot();
    reml_effect_stack_mask_t mask;
    if (handle_scope != NULL) {
        // 操作節では中断した対象のハンドラーを外し、継続の再開時に探索範囲を復元する。
        mask = (reml_effect_stack_mask_t){
            reml_effect_stack_current(), handle_scope->effect_depth, reml_effect_stack_depth(), *masks,
        };
        *masks = &mask;
    }
    void* result = handler(resume_frame, payload, frame->handler_env_ptr);
    if (handle_scope != NULL) {
        *masks = mask.previous;
    }
    if (payload_owned) {
        reml_effect_defer_pop(&handler_payload_cleanup);
        dec_ref(payload);
    }
    if (handle_scope != NULL) {
        reml_effect_defer_pop(&pending);
    }
    if (resume_frame->resumed == 0) {
        if (handle_scope != NULL) {
            reml_effect_drop_resume_frame(resume_frame);
            reml_effect_handle_abort(handle_scope, result);
        }
        resume_frame->resumed = 1;
        resume_frame->data = NULL;
        reml_continuation_free(cont);
        return result;
    }
    if (handle_scope != NULL) {
        // `resume` は節の外へ持ち出せないため、節が終われば参照は残らない。
        mem_free(resume_frame);
    }
    if (g_completing_resume != NULL) {
        return reml_complete_resumed_handler_result(result);
    }
    return result;
}

/**
 * @brief Performs an effect using a variadic argument list.
 * @param[in] effect Name of the effect to perform.
 * @return Result of the effect.
 */
void* reml_perform(const char* effect, ...) {
    va_list args;
    va_start(args, effect);
    void* payload = va_arg(args, void*);
    va_end(args);
    return reml_perform_impl(effect, payload, false, false, 0);
}

/**
 * @brief Performs an effect with one payload argument.
 * @param[in] effect Name of the effect to perform.
 * @param[in] payload Value to pass to the handler.
 * @return Result of the effect.
 */
void* reml_perform1(const char* effect, void* payload) {
    return reml_perform_impl(effect, payload, false, false, 0);
}

/**
 * @brief Performs an effect and consumes the payload reference.
 *
 * The payload is released after the operation returns, or when the handler abandons the
 * suspended computation.
 */
void* reml_perform_owned_v1(const char* effect, void* payload) {
    reml_effect_defer_t cleanup;
    reml_effect_defer_push(&cleanup, dec_ref, payload);
    void* result = reml_perform_impl(effect, payload, false, true, 0);
    reml_effect_defer_pop(&cleanup);
    dec_ref(payload);
    return result;
}

/** Runs a handler's return clause and consumes the reference to the target's value. */
void* reml_effect_handler_return_owned_v1(
    reml_effect_handler_fn handler, void* value, void* env_ptr
) {
    reml_effect_defer_t cleanup;
    reml_effect_defer_push(&cleanup, dec_ref, value);
    void* result = handler(NULL, value, env_ptr);
    reml_effect_defer_pop(&cleanup);
    dec_ref(value);
    return result;
}

/* A frontend-resolved standard Io operation keeps ordinary handler lookup. */
void* reml_perform_standard_io_v1(const char* effect, void* payload, uint64_t launch) {
    return reml_perform_impl(effect, payload, true, true, launch);
}

void* reml_perform_standard_io_owned_v1(const char* effect, void* payload, uint64_t launch) {
    reml_effect_defer_t cleanup;
    reml_effect_defer_push(&cleanup, dec_ref, payload);
    void* result = reml_perform_standard_io_v1(effect, payload, launch);
    reml_effect_defer_pop(&cleanup);
    dec_ref(payload);
    return result;
}

/**
 * @brief Returns the length of an array or string.
 * @param[in] target Value to measure.
 * @return Element count or string length.
 */
int64_t len(void* target) {
    if (target == NULL) {
        panic("len target is null");
    }
    uint32_t tag = reml_get_type_tag(target);
    if (tag == REML_TAG_ARRAY) {
        reml_array_t* array = (reml_array_t*)target;
        return array->len;
    }
    if (tag == REML_TAG_STRING) {
        reml_string_t* value = (reml_string_t*)target;
        return value->length;
    }
    panic("len type tag mismatch");
    return 0;
}
