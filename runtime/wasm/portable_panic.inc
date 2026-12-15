/* Included by portable_core.c to share the boxed value layout. */
#include "portable_panic_report.h"

enum { PANIC_TEXT_LIMIT = 1024 };

typedef struct panic_returned_error {
    void *result;
    struct panic_returned_error *next;
} panic_returned_error;

typedef struct panic_failure {
    reml_string message;
    u64 generation;
    const char *capability_id;
    u8 required_stage;
    u8 actual_stage;
    panic_returned_error *errors;
    struct panic_failure *next;
    bool truncated;
} panic_failure;

static u64 panic_generation;
static u32 panic_cleanup_depth;
static bool panic_primary_cleanup;
static panic_failure *panic_first;
static panic_failure *panic_last;
static u8 panic_report[PANIC_REPORT_LIMIT];
static usize panic_report_length;

u64 reml_panic_generation(void) { return panic_generation; }
void reml_panic_cleanup_enter(void) { ++panic_cleanup_depth; }
void reml_panic_cleanup_leave(void) { --panic_cleanup_depth; }

/* Cut at a UTF-8 boundary before copying text out of a borrowed string. */
static usize panic_text_length(const u8 *data, u64 length) {
    if (length <= PANIC_TEXT_LIMIT) return (usize)length;
    usize end = PANIC_TEXT_LIMIT;
    while (end != 0 && (data[end] & 0xc0u) == 0x80u) --end;
    return end;
}

void reml_panic_raise(const char *data, i64 length) {
    if (data == (void *)0 || length < 0) {
        data = "panic";
        length = 5;
    }
    if (panic_first == (void *)0) panic_primary_cleanup = panic_cleanup_depth != 0;
    panic_failure *failure = mem_alloc(sizeof(panic_failure));
    usize size = panic_text_length((const u8 *)data, (u64)length);
    u8 *copy = mem_alloc(size);
    for (usize index = 0; index < size; ++index) copy[index] = (u8)data[index];
    *failure = (panic_failure){
        .message = {copy, (isize)size},
        .generation = ++panic_generation,
        .truncated = size != (u64)length,
    };
    if (panic_last != (void *)0) panic_last->next = failure;
    else panic_first = failure;
    panic_last = failure;
}

void reml_panic_keep_returned_error_v1(void *result, u64 before) {
    if (panic_generation <= before || !reml_is_ctor_Err(result) ||
        (before == 0 && !panic_primary_cleanup)) return;
    panic_failure *failure = panic_first;
    while (failure != (void *)0 && failure->generation != before + 1) failure = failure->next;
    if (failure == (void *)0 || (failure->errors && failure->errors->result == result)) return;
    panic_returned_error *error = mem_alloc(sizeof(panic_returned_error));
    inc_ref(result);
    *error = (panic_returned_error){result, failure->errors};
    failure->errors = error;
}

typedef struct {
    u8 bytes[PANIC_TEXT_LIMIT];
    usize length;
    bool truncated;
} panic_value;

static void panic_append(panic_value *text, const u8 *bytes, usize size) {
    if (size > PANIC_TEXT_LIMIT - text->length) {
        text->truncated = true;
        return;
    }
    for (usize index = 0; index < size; ++index) text->bytes[text->length++] = bytes[index];
}

static void panic_literal(panic_value *text, const char *literal) {
    usize size = 0;
    while (literal[size] != '\0') ++size;
    panic_append(text, (const u8 *)literal, size);
}

static void panic_unsigned(panic_value *text, u64 value) {
    u8 digits[20];
    usize start = sizeof(digits);
    do {
        digits[--start] = (u8)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    panic_append(text, digits + start, sizeof(digits) - start);
}

static void panic_integer(panic_value *text, i64 value) {
    if (value < 0) panic_literal(text, "-");
    panic_unsigned(text, value < 0 ? 0u - (u64)value : (u64)value);
}

static void panic_character(panic_value *text, u32 value) {
    static const u8 digits[] = "0123456789ABCDEF";
    u8 encoded[6];
    usize start = sizeof(encoded);
    do {
        encoded[--start] = digits[value & 15u];
        value >>= 4;
    } while (value != 0 || sizeof(encoded) - start < 4);
    panic_literal(text, "U+");
    panic_append(text, encoded + start, sizeof(encoded) - start);
}

/* A hexadecimal significand carries all binary64 bits without a libc formatter. */
static void panic_float(panic_value *text, double value) {
    static const u8 digits[] = "0123456789abcdef";
    union { double value; u64 bits; } carrier = {.value = value};
    u64 fraction = carrier.bits & ((1ULL << 52) - 1u);
    u32 exponent = (u32)((carrier.bits >> 52) & 0x7ffu);
    if (carrier.bits >> 63) panic_literal(text, "-");
    if (exponent == 0x7ffu) {
        panic_literal(text, fraction == 0 ? "inf" : "nan");
        return;
    }
    panic_literal(text, exponent == 0 ? "0x0" : "0x1");
    if (fraction != 0) {
        u8 encoded[13];
        usize length = 0;
        do {
            encoded[length++] = digits[fraction >> 48];
            fraction = (fraction << 4) & ((1ULL << 52) - 1u);
        } while (fraction != 0);
        panic_literal(text, ".");
        panic_append(text, encoded, length);
    }
    panic_literal(text, "p");
    panic_integer(text, ((carrier.bits << 1) == 0) ? 0 : (i64)(exponent == 0 ? 1 : exponent) - 1023);
}

static void render_panic_value(panic_value *text, const void *value, unsigned depth) {
    if (text->truncated) return;
    if (depth >= 32) {
        panic_literal(text, "…");
        text->truncated = true;
        return;
    }
    if (value == (void *)0) {
        panic_literal(text, "()");
        return;
    }
    u32 tag = header((void *)value)->type_tag;
    switch (tag) {
        case REML_TAG_INT: panic_integer(text, *(const i64 *)value); return;
        case REML_TAG_UINT: panic_unsigned(text, *(const u64 *)value); return;
        case REML_TAG_FLOAT: panic_float(text, *(const double *)value); return;
        case REML_TAG_BOOL: panic_literal(text, *(const u8 *)value ? "true" : "false"); return;
        case REML_TAG_CHAR: panic_character(text, *(const u32 *)value); return;
        case REML_TAG_STRING: {
            const reml_string *string = value;
            if (string->length > 0) {
                usize size = panic_text_length(string->data, (u64)string->length);
                panic_append(text, string->data, size);
                text->truncated |= size != (usize)string->length;
            }
            return;
        }
        case REML_TAG_ADT: {
            const reml_adt *adt = value;
            if (adt->name.data != (void *)0) {
                isize start = 0;
                for (isize index = 1; index < adt->name.length; ++index) {
                    if (adt->name.data[index - 1] == ':' && adt->name.data[index] == ':')
                        start = index + 1;
                }
                panic_append(text, adt->name.data + start, (usize)(adt->name.length - start));
            } else {
                panic_literal(text, "<variant>");
            }
            if (adt->payload != (void *)0) {
                panic_literal(text, "(");
                render_panic_value(text, adt->payload, depth + 1);
                panic_literal(text, ")");
            }
            return;
        }
        case REML_TAG_TUPLE:
        case REML_TAG_RECORD:
        case REML_TAG_ARRAY:
        case REML_TAG_LIST: {
            const reml_sequence *sequence = value;
            reml_string schema = tag == REML_TAG_RECORD
                ? ((const reml_record *)value)->schema : (reml_string){0};
            panic_literal(text, tag == REML_TAG_RECORD ? "{" : tag == REML_TAG_TUPLE ? "(" : "[");
            for (isize index = 0; index < sequence->len && !text->truncated; ++index) {
                if (index != 0) panic_literal(text, ", ");
                if (schema.length > 0) {
                    isize end = 0;
                    while (end < schema.length && schema.data[end] != 0x1fu) ++end;
                    panic_append(text, schema.data, (usize)end);
                    panic_literal(text, ": ");
                    isize consumed = end + (end < schema.length);
                    schema.data += consumed;
                    schema.length -= consumed;
                }
                render_panic_value(text, sequence->items[index], depth + 1);
            }
            panic_literal(text, tag == REML_TAG_RECORD ? "}" : tag == REML_TAG_TUPLE ? ")" : "]");
            return;
        }
        default:
            panic_literal(text, "<runtime value tag ");
            panic_unsigned(text, tag);
            panic_literal(text, ">");
            return;
    }
}

/* The frame begins with origin/truncation flags. Each entry has a kind byte,
 * a 16-bit little-endian length and UTF-8 text. Core and WASI use the same frame. */
static void append_panic_entry(u8 kind, const u8 *data, usize length, bool truncated) {
    if ((panic_report[0] & PANIC_REPORT_TRUNCATED) != 0) return;
    if (panic_report_length + PANIC_ENTRY_HEADER + length > PANIC_REPORT_LIMIT) {
        panic_report[0] |= PANIC_REPORT_TRUNCATED;
        return;
    }
    panic_report[panic_report_length++] = kind | (truncated ? PANIC_TEXT_TRUNCATED : 0);
    panic_report[panic_report_length++] = (u8)length;
    panic_report[panic_report_length++] = (u8)(length >> 8);
    for (usize index = 0; index < length; ++index) panic_report[panic_report_length++] = data[index];
}

static const char *panic_stage_name(u8 stage) {
    if (stage == 1) return "experimental";
    if (stage == 2) return "beta";
    return "stable";
}

static void append_panic_capability(const panic_failure *failure) {
    panic_value detail;
    detail.length = 0;
    detail.truncated = false;
    usize size = 0;
    while (size < PANIC_TEXT_LIMIT - 26 && failure->capability_id[size] != 0) ++size;
    panic_append(&detail, (const u8 *)failure->capability_id, size);
    panic_literal(&detail, "@");
    panic_literal(&detail, panic_stage_name(failure->required_stage));
    if (failure->actual_stage) {
        panic_literal(&detail, "@");
        panic_literal(&detail, panic_stage_name(failure->actual_stage));
    }
    append_panic_entry(PANIC_CAPABILITY_DENIED, detail.bytes, detail.length,
                       failure->capability_id[size] != 0);
}

int reml_wasm_panic_finish_v1(void) {
    panic_report_length = 0;
    if (panic_first == (void *)0) return 0;
    panic_report[panic_report_length++] = panic_primary_cleanup ? PANIC_PRIMARY_CLEANUP : 0u;
    for (panic_failure *failure = panic_first; failure != (void *)0;) {
        for (panic_returned_error *error = failure->errors; error != (void *)0;) {
            panic_value display;
            display.length = 0;
            display.truncated = false;
            render_panic_value(&display, reml_adt_payload(error->result), 0);
            append_panic_entry(panic_report_length == 1 ? PANIC_PRIMARY_ERROR : PANIC_CLEANUP_ERROR,
                               display.bytes, display.length, display.truncated);
            panic_returned_error *next = error->next;
            dec_ref(error->result);
            mem_free(error);
            error = next;
        }
        if (failure->capability_id) {
            append_panic_capability(failure);
        } else {
            append_panic_entry(0, failure->message.data, (usize)failure->message.length,
                               failure->truncated);
        }
        panic_failure *next = failure->next;
        mem_free((void *)failure->message.data);
        mem_free(failure);
        failure = next;
    }
    panic_first = panic_last = (void *)0;
    panic_generation = 0;
    panic_cleanup_depth = 0;
    return 1;
}

u64 reml_wasm_panic_report_v1(void) {
    return ((u64)panic_report_length << 32) | (u32)(usize)panic_report;
}

u64 reml_fixed_int_propagating(
    u64 left, u64 right, int32_t operation, int32_t is_unsigned, int32_t bits
) {
    u64 result;
    if (reml_fixed_int_result(left, right, operation, is_unsigned, bits, &result)) return result;
    if (right == 0 && (operation == REML_FIXED_INT_DIV || operation == REML_FIXED_INT_REM))
        reml_panic_raise("division by zero", sizeof("division by zero") - 1);
    else if (operation == REML_FIXED_INT_POW && (i64)right < 0)
        reml_panic_raise("negative integer exponent", sizeof("negative integer exponent") - 1);
    else if (operation >= REML_FIXED_INT_SHL && operation <= REML_FIXED_INT_LSHR)
        reml_panic_raise("shift count out of range", sizeof("shift count out of range") - 1);
    else
        reml_panic_raise("integer overflow", sizeof("integer overflow") - 1);
    return 0;
}

i64 reml_cast_int_propagating(i64 value, int32_t source_kind, int32_t target_kind, int32_t bits) {
    if (reml_fixed_int_cast_fits(value, source_kind, target_kind, bits)) return value;
    const char message[] = "E7101: integer cast out of range";
    reml_panic_raise(message, sizeof(message) - 1);
    return 0;
}

i64 reml_cast_float_to_int_propagating(double value, int32_t target_kind, int32_t bits) {
    double truncated = __builtin_trunc(value);
    if (reml_fixed_float_cast_fits(truncated, target_kind, bits))
        return target_kind == 0 ? (i64)truncated : (i64)(u64)truncated;
    const char message[] = "E7102: float to int cast out of range";
    reml_panic_raise(message, sizeof(message) - 1);
    return 0;
}

i64 reml_cast_int_to_char_propagating(i64 value) {
    if (value >= 0 && value <= 0x10ffffu && (value < 0xd800u || value > 0xdfffu)) return value;
    const char message[] = "integer cast out of Char range";
    reml_panic_raise(message, sizeof(message) - 1);
    return 0;
}
