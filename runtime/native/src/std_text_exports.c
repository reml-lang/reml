/*
 * Native export bridge for the current std.text mainline reading.
 *
 * This physical path now matches the canonical std.text reading while Text.*
 * current facade and std.text.* compat surface remain co-located. Public ABI,
 * header declarations, and richer text export split stay unchanged here.
 */
#include "../include/reml_runtime.h"
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/*
 * Accumulates bytes in a buffer that grows geometrically, so a sequence of
 * push_str calls costs time proportional to the total text, not to its square.
 * The buffer is private to the builder; finish copies it into a new string.
 */
typedef struct {
    char* data;
    int64_t length;
    int64_t capacity;
    bool finished;
} reml_text_builder_t;

static void text_builder_release(void* payload) {
    reml_text_builder_t* builder = (reml_text_builder_t*)payload;
    if (builder == NULL) {
        return;
    }
    free(builder->data);
    mem_free(builder);
}

static reml_text_builder_t* text_builder_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    return (reml_text_builder_t*)reml_foreign_owner_payload(owner);
}

static reml_string_t text_empty_string(void) {
    reml_string_t empty = {NULL, 0};
    return empty;
}

static bool text_is_continuation(unsigned char byte) {
    return (byte & 0xc0U) == 0x80U;
}

/* Decode one well-formed UTF-8 scalar. Invalid input is consumed one byte at a
 * time and represented as U+FFFD so indexing remains total and deterministic. */
static int64_t text_decode_scalar(
    const char* data,
    int64_t length,
    int64_t offset,
    reml_char_t* scalar
) {
    if (data == NULL || scalar == NULL || offset < 0 || offset >= length) {
        return 0;
    }

    const unsigned char* bytes = (const unsigned char*)data;
    unsigned char first = bytes[offset];
    if (first < 0x80U) {
        *scalar = (reml_char_t)first;
        return 1;
    }
    if (first >= 0xc2U && first <= 0xdfU && offset + 1 < length &&
        text_is_continuation(bytes[offset + 1])) {
        *scalar = (reml_char_t)(((first & 0x1fU) << 6) | (bytes[offset + 1] & 0x3fU));
        return 2;
    }
    if (first >= 0xe0U && first <= 0xefU && offset + 2 < length &&
        text_is_continuation(bytes[offset + 1]) && text_is_continuation(bytes[offset + 2]) &&
        !(first == 0xe0U && bytes[offset + 1] < 0xa0U) &&
        !(first == 0xedU && bytes[offset + 1] >= 0xa0U)) {
        *scalar = (reml_char_t)(((first & 0x0fU) << 12) |
            ((bytes[offset + 1] & 0x3fU) << 6) | (bytes[offset + 2] & 0x3fU));
        return 3;
    }
    if (first >= 0xf0U && first <= 0xf4U && offset + 3 < length &&
        text_is_continuation(bytes[offset + 1]) && text_is_continuation(bytes[offset + 2]) &&
        text_is_continuation(bytes[offset + 3]) &&
        !(first == 0xf0U && bytes[offset + 1] < 0x90U) &&
        !(first == 0xf4U && bytes[offset + 1] >= 0x90U)) {
        *scalar = (reml_char_t)(((first & 0x07U) << 18) |
            ((bytes[offset + 1] & 0x3fU) << 12) |
            ((bytes[offset + 2] & 0x3fU) << 6) | (bytes[offset + 3] & 0x3fU));
        return 4;
    }

    *scalar = (reml_char_t)0xfffdU;
    return 1;
}

static int64_t text_scalar_count(reml_string_t value) {
    int64_t count = 0;
    int64_t offset = 0;
    reml_char_t scalar = 0;
    while (offset < value.length) {
        int64_t width = text_decode_scalar(value.data, value.length, offset, &scalar);
        if (width <= 0) {
            break;
        }
        offset += width;
        count += 1;
    }
    return count;
}

static reml_string_t text_copy_range(reml_string_t value, int64_t start, int64_t end) {
    if (value.data == NULL || value.length <= 0) {
        return text_empty_string();
    }
    if (start < 0) {
        start = 0;
    }
    if (end < 0) {
        end = 0;
    }
    if (start > value.length) {
        start = value.length;
    }
    if (end > value.length) {
        end = value.length;
    }
    if (end <= start) {
        return text_empty_string();
    }

    int64_t out_len = end - start;
    char* out = (char*)mem_alloc((size_t)out_len + 1U);
    memcpy(out, value.data + start, (size_t)out_len);
    out[out_len] = '\0';
    reml_string_register_owned_data(out);
    reml_string_t result = {out, out_len};
    return result;
}

static bool text_pattern_payload(void* pattern, reml_string_t* out) {
    if (pattern == NULL || out == NULL) {
        return false;
    }
    /*
     * tag 1 is the typed GraphemeSeq variant.  Its native owner graph is not
     * connected yet, so it must remain fail-closed instead of being mistaken
     * for the historical string payload.
     */
    if (!reml_is_ctor_tag(pattern, 0)) {
        return false;
    }
    void* payload = reml_adt_payload(pattern);
    if (payload == NULL || reml_get_type_tag(payload) != REML_TAG_STRING) {
        return false;
    }
    *out = reml_unbox_string(payload);
    return true;
}

static int64_t text_find_index(reml_string_t value, reml_string_t pattern) {
    if (value.data == NULL || pattern.data == NULL || value.length < 0 || pattern.length < 0) {
        return -1;
    }
    if (pattern.length == 0) {
        return 0;
    }
    if (value.length < pattern.length) {
        return -1;
    }
    int64_t last = value.length - pattern.length;
    for (int64_t i = 0; i <= last; i++) {
        if (memcmp(value.data + i, pattern.data, (size_t)pattern.length) == 0) {
            return i;
        }
    }
    return -1;
}

REML_WEAK int64_t reml_std_text_len(reml_string_t value) {
    if (value.data == NULL || value.length <= 0) {
        return 0;
    }
    return text_scalar_count(value);
}

REML_WEAK int64_t reml_std_text_byte_len(reml_string_t value) {
    if (value.length < 0) {
        return 0;
    }
    return value.length;
}

REML_WEAK reml_string_t reml_std_text_append(reml_string_t left, reml_string_t right) {
    return reml_str_concat(left, right);
}

REML_WEAK void* reml_std_text_char_at(reml_string_t value, int64_t index) {
    if (value.data == NULL || index < 0) {
        return reml_box_char(0);
    }
    int64_t scalar_index = 0;
    int64_t offset = 0;
    reml_char_t scalar = 0;
    while (offset < value.length) {
        int64_t width = text_decode_scalar(value.data, value.length, offset, &scalar);
        if (width <= 0) {
            break;
        }
        if (scalar_index == index) {
            return reml_box_char(scalar);
        }
        offset += width;
        scalar_index += 1;
    }
    return reml_box_char(0);
}

REML_WEAK reml_string_t reml_std_text_empty(void) {
    return text_empty_string();
}

REML_WEAK reml_string_t reml_std_text_from_char(void* value) {
    reml_char_t ch = reml_unbox_char(value);
    if (ch > 0x10ffffU || (ch >= 0xd800U && ch <= 0xdfffU)) {
        return text_empty_string();
    }
    int64_t width = ch <= 0x7fU ? 1 : (ch <= 0x7ffU ? 2 : (ch <= 0xffffU ? 3 : 4));
    char* out = (char*)mem_alloc((size_t)width + 1U);
    if (width == 1) {
        out[0] = (char)ch;
    } else if (width == 2) {
        out[0] = (char)(0xc0U | (ch >> 6));
        out[1] = (char)(0x80U | (ch & 0x3fU));
    } else if (width == 3) {
        out[0] = (char)(0xe0U | (ch >> 12));
        out[1] = (char)(0x80U | ((ch >> 6) & 0x3fU));
        out[2] = (char)(0x80U | (ch & 0x3fU));
    } else {
        out[0] = (char)(0xf0U | (ch >> 18));
        out[1] = (char)(0x80U | ((ch >> 12) & 0x3fU));
        out[2] = (char)(0x80U | ((ch >> 6) & 0x3fU));
        out[3] = (char)(0x80U | (ch & 0x3fU));
    }
    out[width] = '\0';
    reml_string_register_owned_data(out);
    reml_string_t result = {out, width};
    return result;
}

REML_WEAK bool reml_std_text_starts_with(reml_string_t value, reml_string_t prefix) {
    return string_starts_with(value, prefix);
}

REML_WEAK void* reml_std_text_builder(void) {
    reml_text_builder_t* builder = (reml_text_builder_t*)mem_alloc(sizeof(reml_text_builder_t));
    builder->data = NULL;
    builder->length = 0;
    builder->capacity = 0;
    builder->finished = false;
    return reml_foreign_owner_new(builder, (void*)text_builder_release);
}

REML_WEAK void* reml_std_text_push_str(void* builder_ptr, reml_string_t value) {
    reml_text_builder_t* builder = text_builder_payload(builder_ptr);
    if (builder == NULL || builder->finished) {
        return NULL;
    }
    if (value.data == NULL || value.length <= 0) {
        return builder_ptr;
    }
    if (value.length > INT64_MAX - builder->length) {
        panic("text builder length overflow");
    }
    int64_t needed = builder->length + value.length;
    if (needed > builder->capacity) {
        int64_t next_capacity = builder->capacity < 64 ? 64 : builder->capacity;
        while (next_capacity < needed) {
            if (next_capacity > INT64_MAX / 2) {
                next_capacity = needed;
                break;
            }
            next_capacity *= 2;
        }
        char* grown = (char*)realloc(builder->data, (size_t)next_capacity);
        if (grown == NULL) {
            panic("text builder allocation failed");
        }
        builder->data = grown;
        builder->capacity = next_capacity;
    }
    memcpy(builder->data + builder->length, value.data, (size_t)value.length);
    builder->length = needed;
    return builder_ptr;
}

REML_WEAK reml_string_t reml_std_text_finish(void* builder_ptr) {
    reml_text_builder_t* builder = text_builder_payload(builder_ptr);
    if (builder == NULL || builder->finished) {
        return text_empty_string();
    }
    builder->finished = true;
    reml_string_t current = {builder->data, builder->length};
    reml_string_t result = text_copy_range(current, 0, current.length);
    free(builder->data);
    builder->data = NULL;
    builder->length = 0;
    builder->capacity = 0;
    return result;
}

REML_WEAK void* reml_std_text_find(reml_string_t value, void* pattern) {
    reml_string_t extracted = {NULL, 0};
    if (!text_pattern_payload(pattern, &extracted)) {
        return NULL;
    }
    int64_t index = text_find_index(value, extracted);
    if (index < 0) {
        return NULL;
    }
    return reml_box_i64(index);
}

REML_WEAK reml_string_t reml_std_text_replace(
    reml_string_t value,
    void* pattern,
    reml_string_t replacement
) {
    reml_string_t extracted = {NULL, 0};
    if (!text_pattern_payload(pattern, &extracted)) {
        return value;
    }
    if (value.data == NULL || value.length <= 0 || extracted.length <= 0) {
        return value;
    }
    int64_t hit_count = 0;
    int64_t cursor = 0;
    while (cursor <= value.length - extracted.length) {
        if (memcmp(value.data + cursor, extracted.data, (size_t)extracted.length) == 0) {
            hit_count += 1;
            cursor += extracted.length;
        } else {
            cursor += 1;
        }
    }
    if (hit_count == 0) {
        return value;
    }

    int64_t replacement_len =
        (replacement.data == NULL || replacement.length < 0) ? 0 : replacement.length;
    int64_t out_len = value.length + hit_count * (replacement_len - extracted.length);
    char* out = (char*)mem_alloc((size_t)out_len + 1);
    reml_string_register_owned_data(out);

    int64_t read_index = 0;
    int64_t write_index = 0;
    while (read_index < value.length) {
        bool matched = (read_index <= value.length - extracted.length) &&
            (memcmp(value.data + read_index, extracted.data, (size_t)extracted.length) == 0);
        if (matched) {
            if (replacement_len > 0) {
                memcpy(out + write_index, replacement.data, (size_t)replacement_len);
                write_index += replacement_len;
            }
            read_index += extracted.length;
            continue;
        }
        out[write_index++] = value.data[read_index++];
    }
    out[write_index] = '\0';
    reml_string_t result = {out, out_len};
    return result;
}

REML_WEAK int64_t reml_std_text_display_width(reml_string_t value) {
    if (value.data == NULL || value.length <= 0) {
        return 0;
    }
    /* The canonical representative for the initial Text gate only requires ASCII width. */
    return value.length;
}

REML_WEAK reml_string_t reml_std_text_slice(reml_string_t value, int64_t start, int64_t end) {
    return text_copy_range(value, start, end);
}

REML_WEAK reml_string_t reml_std_text_slice_from(reml_string_t value, int64_t start) {
    return text_copy_range(value, start, value.length);
}
