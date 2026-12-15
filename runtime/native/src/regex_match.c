/**
 * @file regex_match.c
 * @brief Full-string regular expression matching with PCRE2.
 */

#include "reml_runtime.h"
#include <stdlib.h>

#ifndef REML_RUNTIME_USE_PCRE2
#error "PCRE2 is required for reml_regex_match"
#endif

#define PCRE2_CODE_UNIT_WIDTH 8
#include <pcre2.h>

/**
 * @brief Checks whether the regular expression matches the entire string.
 *
 * @param value String to check.
 * @param pattern PCRE2 regular expression pattern.
 * @param pattern_length Pattern length in bytes.
 * @return True on a match, or false on a mismatch or compilation failure.
 *
 * @note An empty input may have a null data pointer.
 * @note Uses `PCRE2_ANCHORED | PCRE2_ENDANCHORED` to require a full match.
 */
bool reml_regex_match_len(reml_string_t value, const char* pattern, size_t pattern_length) {
    if (pattern == NULL || value.length < 0 || (value.data == NULL && value.length != 0)) {
        return false;
    }
    const char* subject = value.data == NULL ? "" : value.data;

    int errorcode = 0;
    PCRE2_SIZE erroroffset = 0;
    pcre2_code* regex = pcre2_compile(
        (PCRE2_SPTR)pattern,
        pattern_length,
        0,
        &errorcode,
        &erroroffset,
        NULL
    );
    if (regex == NULL) {
        return false;
    }

    pcre2_match_data* match_data = pcre2_match_data_create_from_pattern(regex, NULL);
    if (match_data == NULL) {
        pcre2_code_free(regex);
        return false;
    }

    int result = pcre2_match(
        regex,
        (PCRE2_SPTR)subject,
        (PCRE2_SIZE)value.length,
        0,
        PCRE2_ANCHORED | PCRE2_ENDANCHORED,
        match_data,
        NULL
    );

    pcre2_match_data_free(match_data);
    pcre2_code_free(regex);
    return result >= 0;
}

bool reml_regex_match(reml_string_t value, const char* pattern) {
    return value.data != NULL && reml_regex_match_len(value, pattern, PCRE2_ZERO_TERMINATED);
}

bool reml_regex_match_boxed_len(void* value, const char* pattern, size_t pattern_length) {
    if (value == NULL) {
        return false;
    }
    int tag = reml_get_type_tag(value);
    if (tag == REML_TAG_STRING) {
        return reml_regex_match_len(reml_unbox_string(value), pattern, pattern_length);
    }
    if (tag != REML_TAG_ARRAY) {
        return false;
    }

    const reml_array_t* array = value;
    if (array->len == 0) {
        return reml_regex_match_len((reml_string_t){NULL, 0}, pattern, pattern_length);
    }
    if (array->len < 0 || (uint64_t)array->len > SIZE_MAX || array->items == NULL) {
        return false;
    }
    unsigned char* bytes = malloc((size_t)array->len);
    if (bytes == NULL) {
        return false;
    }
    for (int64_t i = 0; i < array->len; ++i) {
        void* item = array->items[i];
        if (item == NULL || reml_get_type_tag(item) != REML_TAG_INT) {
            free(bytes);
            return false;
        }
        int64_t byte = reml_unbox_i64(item);
        if (byte < 0 || byte > UINT8_MAX) {
            free(bytes);
            return false;
        }
        bytes[i] = (unsigned char)byte;
    }
    bool matched = reml_regex_match_len(
        (reml_string_t){(const char*)bytes, array->len}, pattern, pattern_length
    );
    free(bytes);
    return matched;
}
