#ifndef REML_EMBED_H
#define REML_EMBED_H

/**
 * @file reml_embed.h
 * @brief C ABI for the Reml embedding API (Phase 4).
 *
 * The minimal ABI lets C code call the Rust implementations of `reml_create_context`,
 * `reml_load_module`, `reml_run`, and `reml_dispose_context`.
 */

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct reml_embed_context_t reml_embed_context_t;

/**
 * @brief Result codes for embedding API calls.
 */
typedef enum {
    /** Success. */
    REML_EMBED_STATUS_OK = 0,
    /** General error. Call `reml_last_error` for details. */
    REML_EMBED_STATUS_ERROR = 1,
    /** ABI version mismatch. */
    REML_EMBED_STATUS_ABI_MISMATCH = 2,
    /** Unsupported on the current target. */
    REML_EMBED_STATUS_UNSUPPORTED_TARGET = 3,
    /** Invalid argument. */
    REML_EMBED_STATUS_INVALID_ARGUMENT = 4
} reml_embed_status_t;

/**
 * @brief Creates an embedding context.
 *
 * @param[in] abi_version NUL-terminated ABI version string requested by the caller.
 * @param[out] out_context Receives a non-null pointer to the created context on success.
 * @return Status code for the operation.
 *
 * @note Returns `REML_EMBED_STATUS_ABI_MISMATCH` on an ABI version mismatch.
 * @note Returns `REML_EMBED_STATUS_INVALID_ARGUMENT` for invalid arguments.
 */
reml_embed_status_t reml_create_context(
    const char* abi_version,
    reml_embed_context_t** out_context
);

/**
 * @brief Loads UTF-8 module source into the context.
 *
 * @param[in] context Target context.
 * @param[in] source Pointer to the module source.
 * @param[in] length Length of `source` in bytes.
 * @return Status code for the operation.
 */
reml_embed_status_t reml_load_module(
    reml_embed_context_t* context,
    const unsigned char* source,
    size_t length
);

/**
 * @brief Runs the given entry point.
 *
 * @param[in] context Target context.
 * @param[in] entrypoint Name of the entry point to run, such as `"main"`.
 * @return Status code for the operation.
 */
reml_embed_status_t reml_run(
    reml_embed_context_t* context,
    const char* entrypoint
);

/**
 * @brief Disposes of an embedding context.
 *
 * @param[in] context Context to dispose of.
 * @return Status code for the operation.
 */
reml_embed_status_t reml_dispose_context(reml_embed_context_t* context);

/**
 * @brief Returns a description of the most recent error.
 *
 * @param[in] context Target context, which may be NULL.
 * @return Error message, or possibly NULL when no error has occurred.
 */
const char* reml_last_error(const reml_embed_context_t* context);

#ifdef __cplusplus
}
#endif

#endif /* REML_EMBED_H */
