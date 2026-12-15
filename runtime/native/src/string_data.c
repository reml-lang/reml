/**
 * @file string_data.c
 * @brief String data access utilities.
 *
 * Corresponds to LLVM IR `@reml_str_data(Str) -> ptr`.
 * Returns the data field of a `reml_string_t`.
 */

#include "../include/reml_runtime.h"

/**
 * @brief Extracts the data pointer from a `reml_string_t`.
 *
 * @param value String value passed as a struct.
 * @return Pointer to the start of the string data.
 *
 * @note The pointer remains valid for the lifetime of the string buffer referenced by `value`.
 */
const char* reml_str_data(reml_string_t value) {
    return value.data;
}
