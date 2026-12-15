#ifndef REML_FFI_BRIDGE_H
#define REML_FFI_BRIDGE_H

/**
 * @file reml_ffi_bridge.h
 * @brief FFI bridge helper API.
 *
 * FFI 呼び出しで共有する参照カウントと Span の処理を宣言する。
 * 実装は runtime/native/src/ffi_bridge.c、
 * Rust 側の所有権と監査情報の受け渡しは runtime/ffi/README.md、
 * 公開する契約は libraries/std/interop/reference.md を参照。
 */

#include "reml_runtime.h"

#ifdef __cplusplus
extern "C" {
#endif

/**
 * @brief FFI span representation shared by borrowed and transferred values.
 */
typedef struct {
    void* data;    /**< Pointer to the first element, which may be NULL. */
    size_t length; /**< Element count, interpreted by the marshalling code. */
} reml_span_t;

/**
 * @brief FFI bridge call status.
 */
typedef enum {
    /** Call succeeded. */
    REML_FFI_BRIDGE_STATUS_SUCCESS = 0,
    /** Call failed. */
    REML_FFI_BRIDGE_STATUS_FAILURE = 1
} reml_ffi_bridge_status_t;

/**
 * @brief Snapshot of FFI bridge metrics.
 */
typedef struct {
    uint64_t total_calls;         /**< Total calls. */
    uint64_t success_calls;       /**< Calls recorded as successful. */
    uint64_t borrowed_results;    /**< Non-null results returned by borrow. */
    uint64_t transferred_results; /**< Non-null results returned by transfer of ownership. */
    uint64_t null_results;        /**< Results that were NULL. */
} reml_ffi_bridge_metrics_t;

/**
 * @brief Acquires a borrowed value while retaining a reference.
 *
 * @param[in] value Value to borrow, which may be NULL.
 * @return Input pointer unchanged.
 *
 * @note Calls `inc_ref` if `value != NULL`.
 */
static inline void* reml_ffi_acquire_borrowed(void* value) {
    if (value != NULL) {
        inc_ref(value);
    }
    return value;
}

/**
 * @brief Acquires a value whose ownership is transferred.
 *
 * @param[in] value Value to transfer, which may be NULL.
 * @return Input pointer unchanged.
 */
static inline void* reml_ffi_acquire_transferred(void* value) {
    return value;
}

/**
 * @brief Releases a transferred value.
 *
 * @param[in] value Value to release, which may be NULL.
 *
 * @note Calls `dec_ref` if `value != NULL`.
 */
static inline void reml_ffi_release_transferred(void* value) {
    if (value != NULL) {
        dec_ref(value);
    }
}

/**
 * @brief Constructs a span.
 *
 * @param[in] data Pointer to the first element, which may be NULL.
 * @param[in] length Number of elements.
 * @return The span. When `data == NULL`, its length is normalized to zero.
 */
static inline reml_span_t reml_ffi_make_span(void* data, size_t length) {
    reml_span_t span;
    span.data = data;
    span.length = data == NULL ? 0 : length;
    return span;
}

/**
 * @brief Converts a Reml string to an FFI span.
 *
 * @param[in] source Source string, which may be NULL.
 * @return Converted span, or an empty span if `source` or `source->data` is NULL.
 */
reml_span_t reml_ffi_box_string(const reml_string_t* source);

/**
 * @brief Converts an FFI span to a Reml string.
 *
 * @param[in] span Source span, which may be NULL.
 * @return Converted string, or an empty string if `span` or `span->data` is NULL.
 */
reml_string_t reml_ffi_unbox_span(const reml_span_t* span);

/**
 * @brief Records and returns a borrowed result.
 *
 * @param[in] value Result to record, which may be NULL.
 * @return Input pointer unchanged.
 */
void* reml_ffi_acquire_borrowed_result(void* value);

/**
 * @brief Records and returns a result that transfers ownership.
 *
 * @param[in] value Result to record, which may be NULL.
 * @return Input pointer unchanged.
 */
void* reml_ffi_acquire_transferred_result(void* value);

/**
 * @brief Records the result of an FFI call.
 *
 * @param[in] status Call status.
 */
void reml_ffi_bridge_record_status(reml_ffi_bridge_status_t status);

/**
 * @brief Resets the FFI bridge metrics.
 */
void reml_ffi_bridge_reset_metrics(void);

/**
 * @brief Returns the current FFI bridge metrics.
 *
 * @return A metrics snapshot by value.
 */
reml_ffi_bridge_metrics_t reml_ffi_bridge_get_metrics(void);

/**
 * @brief Calculates the success rate between 0.0 and 1.0.
 *
 * @return `success_calls / total_calls`, or `1.0` if no calls have been recorded.
 */
double reml_ffi_bridge_pass_rate(void);

/**
 * @brief Creates a generator that yields multiple times using a native C closure.
 *
 * @param[in] len Number of payloads to yield. Zero produces an immediately complete generator.
 * @param[in] values Array of payloads to yield. Must be non-null when `len > 0`.
 * @return New generator, or NULL on failure.
 */
void* reml_ffi_make_generator_sequence(int64_t len, void** values);

/**
 * @brief Creates a generator that panics on the first `generator_next` call.
 *
 * @return New generator, or NULL on failure.
 */
void* reml_ffi_make_panic_generator(void);

/**
 * @brief Creates a generator that yields twice using a native C closure.
 *
 * @param[in] first First payload to yield, which may be NULL.
 * @param[in] second Second payload to yield, which may be NULL.
 * @return New generator, or NULL on failure.
 */
void* reml_ffi_make_two_step_generator(void* first, void* second);

/**
 * @brief Convenience helper for recording a successful result.
 */
static inline void reml_ffi_bridge_record_success(void) {
    reml_ffi_bridge_record_status(REML_FFI_BRIDGE_STATUS_SUCCESS);
}

/**
 * @brief Convenience helper for recording a failed result.
 */
static inline void reml_ffi_bridge_record_failure(void) {
    reml_ffi_bridge_record_status(REML_FFI_BRIDGE_STATUS_FAILURE);
}

#ifdef __cplusplus
}
#endif

#endif /* REML_FFI_BRIDGE_H */
