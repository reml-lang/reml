/**
 * boxing.c - Primitive boxing and unboxing.
 *
 * Minimal API for backend lowering of literals.
 * Boxed values are reference-counted heap objects.
 */

#include "../include/reml_runtime.h"
#include "../include/reml_fixed_integer.h"
#include <math.h>
#include <stdio.h>
#include <string.h>

/**
 * @brief Checks whether a code point is a valid Unicode scalar value.
 *
 * @param[in] value Code point to check.
 * @return One if valid, zero otherwise.
 */
static int reml_char_is_valid(reml_char_t value) {
    if (value > 0x10FFFFu) {
        return 0;
    }
    if (value >= 0xD800u && value <= 0xDFFFu) {
        return 0;
    }
    return 1;
}

static int64_t cast_failure(const char* message, bool propagating) {
    if (propagating) {
        reml_panic_raise(message, (int64_t)strlen(message));
    } else {
        panic(message);
    }
    return 0;
}

static int64_t cast_int(int64_t value, int32_t source_kind, int32_t target_kind,
                        int32_t target_bits, bool propagating) {
    if (!reml_fixed_int_cast_fits(value, source_kind, target_kind, target_bits)) {
        return cast_failure("E7101: integer cast out of range", propagating);
    }
    return value;
}

int64_t reml_cast_int_checked(int64_t value, int32_t source_kind, int32_t target_kind, int32_t target_bits) {
    return cast_int(value, source_kind, target_kind, target_bits, false);
}

int64_t reml_cast_int_propagating(int64_t value, int32_t source_kind, int32_t target_kind, int32_t target_bits) {
    return cast_int(value, source_kind, target_kind, target_bits, true);
}

static int64_t cast_float_to_int(double value, int32_t target_kind, int32_t target_bits, bool propagating) {
    double truncated = trunc(value);
    if (!reml_fixed_float_cast_fits(truncated, target_kind, target_bits)) {
        return cast_failure("E7102: float to int cast out of range", propagating);
    }
    return target_kind == 0 ? (int64_t)truncated : (int64_t)(uint64_t)truncated;
}

int64_t reml_cast_float_to_int_checked(double value, int32_t target_kind, int32_t target_bits) {
    return cast_float_to_int(value, target_kind, target_bits, false);
}

int64_t reml_cast_float_to_int_propagating(double value, int32_t target_kind, int32_t target_bits) {
    return cast_float_to_int(value, target_kind, target_bits, true);
}

double reml_cast_int_to_float_checked(int64_t value, int32_t source_kind, int32_t target_bits) {
    if (source_kind == 2) {
        return value ? 1.0 : 0.0;
    }
    // Round directly to binary32, then widen exactly to binary64 for the ABI.
    if (source_kind == 1) {
        uint64_t unsigned_value = (uint64_t)value;
        return target_bits == 32 ? (double)(float)unsigned_value : (double)unsigned_value;
    }
    return target_bits == 32 ? (double)(float)value : (double)value;
}

double reml_cast_float_to_float_checked(double value, int32_t target_bits) {
    if (target_bits == 32) {
        float narrowed = (float)value;
        return (double)narrowed;
    }
    return value;
}

uint8_t reml_cast_to_bool_from_int(int64_t value) {
    return value == 0 ? 0u : 1u;
}

uint8_t reml_cast_to_bool_from_float(double value) {
    return value == 0.0 ? 0u : 1u;
}

static int64_t cast_int_to_char(int64_t value, bool propagating) {
    if (value < 0 || value > 0x10FFFFll || !reml_char_is_valid((reml_char_t)value)) {
        return cast_failure("E7103: invalid char cast", propagating);
    }
    return value;
}

reml_char_t reml_cast_int_to_char_checked(int64_t value) {
    return (reml_char_t)cast_int_to_char(value, false);
}

int64_t reml_cast_int_to_char_propagating(int64_t value) {
    return cast_int_to_char(value, true);
}

/*
 * Small integers are boxed very often (flags, counters, buffer elements), and each box was a
 * malloc/free pair. `reml_box_i64_shared` returns a shared, statically allocated object for the
 * values 0..255. Its reference count is permanent, so `dec_ref` never frees it. Nothing writes to
 * a boxed integer after creation. Only compiled code calls it: runtime code and tests that attach
 * finalizers or compare object identity keep using `reml_box_i64`, which always returns a fresh
 * object.
 */
#define REML_SMALL_INT_COUNT 256

typedef struct {
    reml_object_header_t header;
    int64_t value;
} reml_small_int_t;

#define REML_SI(n) {{REML_PERMANENT_REFS, REML_TAG_INT}, (n)}
#define REML_SI4(n) REML_SI(n), REML_SI((n) + 1), REML_SI((n) + 2), REML_SI((n) + 3)
#define REML_SI16(n) REML_SI4(n), REML_SI4((n) + 4), REML_SI4((n) + 8), REML_SI4((n) + 12)
#define REML_SI64(n) REML_SI16(n), REML_SI16((n) + 16), REML_SI16((n) + 32), REML_SI16((n) + 48)

static reml_small_int_t g_small_ints[REML_SMALL_INT_COUNT] = {
    REML_SI64(0), REML_SI64(64), REML_SI64(128), REML_SI64(192),
};

/**
 * @brief Boxes a 64-bit integer in a Reml integer heap object.
 *
 * @param[in] value Integer to box.
 * @return Boxed integer object.
 */
void* reml_box_i64(int64_t value) {
#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_box_i64: value=%lld\n", (long long)value);
#endif
    int64_t* payload = (int64_t*)mem_alloc(sizeof(int64_t));
    reml_set_type_tag(payload, REML_TAG_INT);
    *payload = value;
#ifdef DEBUG
    fprintf(stderr, "[DEBUG] reml_box_i64: payload=%p\n", (void*)payload);
#endif
    return payload;
}

/**
 * @brief Boxes a 64-bit integer, sharing one object per small value.
 *
 * @param[in] value Integer to box.
 * @return Boxed integer object. For 0..255 it is shared and never freed.
 */
void* reml_box_i64_shared(int64_t value) {
    if (value >= 0 && value < REML_SMALL_INT_COUNT) {
        return &g_small_ints[value].value;
    }
    return reml_box_i64(value);
}

void* reml_box_u64(uint64_t value) {
    uint64_t* payload = mem_alloc(sizeof(*payload));
    reml_set_type_tag(payload, REML_TAG_UINT_BOX);
    *payload = value;
    return payload;
}

/**
 * @brief Extracts the 64-bit integer from a Reml integer object.
 *
 * @param[in] ptr Integer object.
 * @return Unboxed integer value.
 * @note Calls `panic` if `ptr` is NULL or has a type tag other than `REML_TAG_INT`.
 */
int64_t reml_unbox_i64(void* ptr) {
    if (ptr == NULL) {
        panic("i64 unbox target is null");
    }
    if (reml_get_type_tag(ptr) != REML_TAG_INT) {
        panic("i64 unbox type tag mismatch");
    }
    return *(int64_t*)ptr;
}

/* Every comparison closure returns a boxed bool, so both values are shared, permanent objects. */
typedef struct {
    reml_object_header_t header;
    union {
        uint8_t value;
        uint64_t alignment;
    } payload;
} reml_shared_bool_t;

static reml_shared_bool_t g_shared_bools[2] = {
    {{REML_PERMANENT_REFS, REML_TAG_BOOL}, {.value = 0}},
    {{REML_PERMANENT_REFS, REML_TAG_BOOL}, {.value = 1}},
};

/**
 * @brief Returns the boxed boolean, which is shared and never freed.
 *
 * @param[in] value Boolean to box. Zero is false, and nonzero is true.
 * @return Boxed bool object. Callers must not write to it or attach a finalizer to it.
 */
void* reml_box_bool(uint8_t value) {
    return &g_shared_bools[value ? 1 : 0].payload.value;
}

/**
 * @brief Extracts the boolean from a Reml bool object.
 *
 * @param[in] ptr Bool object.
 * @return Unboxed boolean as zero or one.
 * @note Calls `panic` if `ptr` is NULL or has a type tag other than `REML_TAG_BOOL`.
 */
uint8_t reml_unbox_bool(void* ptr) {
    if (ptr == NULL) {
        panic("bool unbox target is null");
    }
    if (reml_get_type_tag(ptr) != REML_TAG_BOOL) {
        panic("bool unbox type tag mismatch");
    }
    return *(uint8_t*)ptr ? 1u : 0u;
}

/**
 * @brief Boxes a floating-point value in a Reml float heap object.
 *
 * @param[in] value Floating-point value to box.
 * @return Boxed float object.
 */
void* reml_box_float(double value) {
    double* payload = (double*)mem_alloc(sizeof(double));
    reml_set_type_tag(payload, REML_TAG_FLOAT);
    *payload = value;
    return payload;
}

/**
 * @brief Extracts the floating-point value from a Reml float object.
 *
 * @param[in] ptr Float object.
 * @return Unboxed floating-point value.
 * @note Calls `panic` if `ptr` is NULL or has a type tag other than `REML_TAG_FLOAT`.
 */
double reml_unbox_float(void* ptr) {
    if (ptr == NULL) {
        panic("float unbox target is null");
    }
    if (reml_get_type_tag(ptr) != REML_TAG_FLOAT) {
        panic("float unbox type tag mismatch");
    }
    return *(double*)ptr;
}

/**
 * @brief Boxes a Unicode scalar value in a Reml char heap object.
 *
 * @param[in] value Unicode scalar value to box.
 * @return Boxed char object.
 * @note Calls `panic` if `value` is not a valid Unicode scalar.
 */
void* reml_box_char(reml_char_t value) {
    if (!reml_char_is_valid(value)) {
        panic("char scalar value out of range");
    }
    reml_char_t* payload = (reml_char_t*)mem_alloc(sizeof(reml_char_t));
    reml_set_type_tag(payload, REML_TAG_CHAR);
    *payload = value;
    return payload;
}

/**
 * @brief Extracts the Unicode scalar value from a Reml char object.
 *
 * @param[in] ptr Char object.
 * @return Unboxed Unicode scalar value.
 * @note Calls `panic` if `ptr` is NULL or has a type tag other than `REML_TAG_CHAR`.
 */
reml_char_t reml_unbox_char(void* ptr) {
    if (ptr == NULL) {
        panic("char unbox target is null");
    }
    if (reml_get_type_tag(ptr) != REML_TAG_CHAR) {
        panic("char unbox type tag mismatch");
    }
    return *(reml_char_t*)ptr;
}

/**
 * @brief Boxes a Reml string value in a string heap object.
 *
 * @param[in] value String to box.
 * @return Boxed string object.
 */
void* reml_box_string(reml_string_t value) {
    reml_string_t* payload = (reml_string_t*)mem_alloc(sizeof(reml_string_t));
    reml_set_type_tag(payload, REML_TAG_STRING);
    *payload = value;
    return payload;
}

/**
 * @brief Extracts the string value from a Reml string object.
 *
 * @param[in] ptr String object.
 * @return Unboxed string value.
 * @note Calls `panic` if `ptr` is NULL or has a type tag other than `REML_TAG_STRING`.
 */
reml_string_t reml_unbox_string(void* ptr) {
    if (ptr == NULL) {
        panic("string unbox target is null");
    }
    if (reml_get_type_tag(ptr) != REML_TAG_STRING) {
        panic("string unbox type tag mismatch");
    }
    return *(reml_string_t*)ptr;
}

reml_string_t reml_take_unbox_string(void* ptr) {
    reml_string_t value = reml_unbox_string(ptr);
    reml_string_t* payload = (reml_string_t*)ptr;
    // `destroy_string` must not release the transferred buffer when the wrapper
    // owner is dropped below. The ownership registry remains attached to the
    // returned `reml_string_t` and can be reclaimed if it is boxed again.
    payload->data = NULL;
    payload->length = 0;
    dec_ref(ptr);
    return value;
}
