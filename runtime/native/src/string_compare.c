/**
 * @file string_compare.c
 * @brief Exact byte comparisons for string carriers.
 *
 * Added with the built-in type class implementations in Phase 2, weeks 22-23.
 * Used by callers that need to preserve the original byte sequence.
 */

#include "../include/reml_runtime.h"
#include <string.h>

/**
 * @brief Compares strings for byte equality.
 *
 * @param s1 First string (fat pointer).
 * @param s2 Second string (fat pointer).
 * @return One if equal, zero otherwise.
 *
 * @note A null string pointer compares equal only to another null pointer.
 */
int32_t string_eq(const reml_string_t* s1, const reml_string_t* s2) {
    if (s1 == NULL || s2 == NULL) {
        // Handle null pointers before comparing lengths.
        return (s1 == s2) ? 1 : 0;
    }

    // Strings of different lengths are unequal.
    if (s1->length != s2->length) {
        return 0;
    }

    // Two empty strings are equal.
    if (s1->length == 0) {
        return 1;
    }

    // Compare bytes.
    return (memcmp(s1->data, s2->data, (size_t)s1->length) == 0) ? 1 : 0;
}

/**
 * @brief Compares strings in lexicographic byte order.
 *
 * @param s1 First string (fat pointer).
 * @param s2 Second string (fat pointer).
 * @return Negative if s1 < s2, zero if s1 == s2, and positive if s1 > s2.
 *
 * @note NULL sorts before non-null values.
 * @note Uses lexicographic order of the bytes without decoding UTF-8.
 */
int32_t string_compare(const reml_string_t* s1, const reml_string_t* s2) {
    if (s1 == NULL || s2 == NULL) {
        // Sort null pointers first.
        if (s1 == NULL && s2 == NULL) return 0;
        return (s1 == NULL) ? -1 : 1;
    }

    // Find the shorter length.
    int64_t min_len = (s1->length < s2->length) ? s1->length : s2->length;

    // Compare bytes up to the shorter length.
    int cmp = min_len > 0 ? memcmp(s1->data, s2->data, (size_t)min_len) : 0;
    if (cmp != 0) {
        return cmp;
    }

    // If the shared prefix matches, compare lengths.
    if (s1->length < s2->length) return -1;
    if (s1->length > s2->length) return 1;
    return 0;
}

/**
 * @brief Checks whether a string starts with a prefix, like starts_with.
 *
 * @param value String to check (fat pointer).
 * @param prefix Prefix to match (fat pointer).
 * @return One if value starts with prefix.
 *
 * @note An empty prefix always matches.
 */
bool string_starts_with(reml_string_t value, reml_string_t prefix) {
    if (prefix.length == 0) {
        return true;
    }
    if (value.data == NULL || prefix.data == NULL) {
        return false;
    }
    if (value.length < prefix.length) {
        return false;
    }
    return memcmp(value.data, prefix.data, (size_t)prefix.length) == 0;
}
