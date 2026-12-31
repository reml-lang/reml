/**
 * @file pattern_table.c
 * @brief Matches whole values against the tables of regular expression patterns.
 */

#include "reml_runtime.h"
#include "../include/reml_pattern_table.h"

bool reml_pattern_table_match(const char* data, intptr_t length, const unsigned char* table) {
    unsigned state = reml_pattern_table_start(table);
    for (intptr_t i = 0; i < length && state != 0; ++i) {
        state = reml_pattern_table_next(table, state, (unsigned char)data[i]);
    }
    return reml_pattern_table_accepts(table, state);
}

bool reml_pattern_table_match_boxed(void* value, const unsigned char* table) {
    if (value == NULL) {
        return false;
    }
    int tag = reml_get_type_tag(value);
    if (tag == REML_TAG_STRING) {
        reml_string_t text = reml_unbox_string(value);
        return reml_pattern_table_match(text.data, (intptr_t)text.length, table);
    }
    if (tag != REML_TAG_ARRAY) {
        return false;
    }
    const reml_array_t* array = value;
    unsigned state = reml_pattern_table_start(table);
    for (int64_t i = 0; i < array->len && state != 0; ++i) {
        void* item = array->items[i];
        if (item == NULL || reml_get_type_tag(item) != REML_TAG_INT) {
            return false;
        }
        int64_t byte = reml_unbox_i64(item);
        if (byte < 0 || byte > UINT8_MAX) {
            return false;
        }
        state = reml_pattern_table_next(table, state, (unsigned char)byte);
    }
    return reml_pattern_table_accepts(table, state);
}
