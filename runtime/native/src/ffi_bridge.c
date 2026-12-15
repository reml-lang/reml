/**
 * ffi_bridge.c - FFI bridge helpers.
 *
 * runtime/native/include/reml_ffi_bridge.h で宣言する接続処理を実装する。
 * 呼び出し結果の集計と、Span および文字列の変換を担当する。
 * Rust 側の所有権と監査情報の受け渡しについては
 * runtime/ffi/README.md を参照。
 */

#include "../include/reml_ffi_bridge.h"
#include "../include/reml_atomic.h"
#include <limits.h>

/** Native C generator thunk that yields multiple times. */
static void* reml_ffi_generator_sequence_thunk(void* env, int64_t argc, void** argv) {
    (void)argc;
    (void)argv;
    if (env == NULL || reml_get_type_tag(env) != REML_TAG_RECORD) {
        return NULL;
    }
    reml_record_t* record = (reml_record_t*)env;
    if (record->field_count <= 0 || record->values == NULL) {
        return NULL;
    }
    for (int64_t index = 0; index < record->field_count; index++) {
        void* payload = record->values[index];
        if (index + 1 == record->field_count) {
            return reml_perform1("Generator.yield", payload);
        }
        (void)reml_perform1("Generator.yield", payload);
    }
    return NULL;
}

/** Native C generator thunk that panics immediately. */
static void* reml_ffi_generator_panic_thunk(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argc;
    (void)argv;
    panic("ffi generator helper panic");
}

/* ========== Metrics counters ========== */

/** Total calls through the FFI bridge. */
static atomic_uint_fast64_t bridge_total_calls = 0;
/** Calls recorded as successful. */
static atomic_uint_fast64_t bridge_success_calls = 0;
/** Non-null results returned by borrow. */
static atomic_uint_fast64_t bridge_borrowed_results = 0;
/** Non-null results returned by transfer of ownership. */
static atomic_uint_fast64_t bridge_transferred_results = 0;
/** Number of NULL arguments passed to the result acquisition APIs. */
static atomic_uint_fast64_t bridge_null_results = 0;

/* ========== Marshalling helpers ========== */

/**
 * @brief Converts a Reml string to an FFI span.
 *
 * @param[in] source Borrowed source string. A null pointer produces an empty span.
 * @return Converted span. A nonpositive source length produces a zero-length span.
 */
reml_span_t reml_ffi_box_string(const reml_string_t* source) {
    if (source == NULL || source->data == NULL) {
        return reml_ffi_make_span(NULL, 0);
    }

    size_t length = 0;
    if (source->length > 0) {
        length = (size_t)source->length;
    }

    return reml_ffi_make_span((void*)source->data, length);
}

/**
 * @brief Converts an FFI span to a Reml string.
 *
 * @param[in] span Source span. A null pointer produces `{ .data = NULL, .length = 0 }`.
 * @return Converted string with the length capped at `INT64_MAX`.
 */
reml_string_t reml_ffi_unbox_span(const reml_span_t* span) {
    reml_string_t result;
    result.data = NULL;
    result.length = 0;

    if (span == NULL || span->data == NULL) {
        return result;
    }

    result.data = (const char*)span->data;
    if (span->length > (size_t)INT64_MAX) {
        result.length = INT64_MAX;
    } else {
        result.length = (int64_t)span->length;
    }

    return result;
}

/**
 * @brief Acquires a borrowed result pointer and updates the metrics counters.
 *
 * @param[in] value Pointer to treat as a borrowed result.
 * @return The input pointer. A NULL value increments only the null result counter.
 */
void* reml_ffi_acquire_borrowed_result(void* value) {
    if (value == NULL) {
        atomic_fetch_add_explicit(&bridge_null_results, 1, memory_order_relaxed);
        return NULL;
    }

    atomic_fetch_add_explicit(&bridge_borrowed_results, 1, memory_order_relaxed);
    return value;
}

/**
 * @brief Acquires a transferred result pointer and updates the metrics counters.
 *
 * @param[in] value Pointer to treat as a result that transfers ownership.
 * @return The input pointer. A NULL value increments only the null result counter.
 */
void* reml_ffi_acquire_transferred_result(void* value) {
    if (value == NULL) {
        atomic_fetch_add_explicit(&bridge_null_results, 1, memory_order_relaxed);
        return NULL;
    }

    atomic_fetch_add_explicit(&bridge_transferred_results, 1, memory_order_relaxed);
    return value;
}

/* ========== Metrics API ========== */

/**
 * @brief Records the result of an FFI call and updates the success rate counters.
 *
 * @param[in] status Call status.
 */
void reml_ffi_bridge_record_status(reml_ffi_bridge_status_t status) {
    atomic_fetch_add_explicit(&bridge_total_calls, 1, memory_order_relaxed);
    if (status == REML_FFI_BRIDGE_STATUS_SUCCESS) {
        atomic_fetch_add_explicit(&bridge_success_calls, 1, memory_order_relaxed);
    }
}

/**
 * @brief Resets all FFI bridge metric counters to zero.
 */
void reml_ffi_bridge_reset_metrics(void) {
    atomic_store_explicit(&bridge_total_calls, 0, memory_order_relaxed);
    atomic_store_explicit(&bridge_success_calls, 0, memory_order_relaxed);
    atomic_store_explicit(&bridge_borrowed_results, 0, memory_order_relaxed);
    atomic_store_explicit(&bridge_transferred_results, 0, memory_order_relaxed);
    atomic_store_explicit(&bridge_null_results, 0, memory_order_relaxed);
}

/**
 * @brief Returns a snapshot of FFI bridge metrics.
 *
 * @return Structure containing the counters at the time of the call.
 */
reml_ffi_bridge_metrics_t reml_ffi_bridge_get_metrics(void) {
    reml_ffi_bridge_metrics_t snapshot;
    snapshot.total_calls =
        atomic_load_explicit(&bridge_total_calls, memory_order_relaxed);
    snapshot.success_calls =
        atomic_load_explicit(&bridge_success_calls, memory_order_relaxed);
    snapshot.borrowed_results =
        atomic_load_explicit(&bridge_borrowed_results, memory_order_relaxed);
    snapshot.transferred_results =
        atomic_load_explicit(&bridge_transferred_results, memory_order_relaxed);
    snapshot.null_results =
        atomic_load_explicit(&bridge_null_results, memory_order_relaxed);
    return snapshot;
}

/**
 * @brief Returns the success rate of recorded calls.
 *
 * @return `success_calls / total_calls`, or `1.0` if no calls have been recorded.
 */
double reml_ffi_bridge_pass_rate(void) {
    uint64_t total =
        atomic_load_explicit(&bridge_total_calls, memory_order_relaxed);
    uint64_t success =
        atomic_load_explicit(&bridge_success_calls, memory_order_relaxed);
    if (total == 0) {
        return 1.0;
    }
    return (double)success / (double)total;
}

void* reml_ffi_make_generator_sequence(int64_t len, void** values) {
    if (len < 0) {
        return NULL;
    }

    void* env = NULL;
    if (len > 0) {
        if (values == NULL) {
            return NULL;
        }
        env = reml_record_from(len, values);
        if (env == NULL) {
            return NULL;
        }
    }

    void* closure =
        reml_closure_new(env, (void*)reml_ffi_generator_sequence_thunk);
    if (env != NULL) {
        dec_ref(env);
    }
    if (closure == NULL) {
        return NULL;
    }
    void* generator = reml_generator_new(closure);
    dec_ref(closure);
    return generator;
}

void* reml_ffi_make_two_step_generator(void* first, void* second) {
    void* values[2] = {first, second};
    return reml_ffi_make_generator_sequence(2, values);
}

void* reml_ffi_make_panic_generator(void) {
    void* closure = reml_closure_new(NULL, (void*)reml_ffi_generator_panic_thunk);
    if (closure == NULL) {
        return NULL;
    }
    void* generator = reml_generator_new(closure);
    dec_ref(closure);
    return generator;
}
