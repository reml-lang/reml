/**
 * @file result.c
 * @brief Minimal ADT support for Result and Option (Phase 1).
 *
 * Represents a Result as an ADT with a tag and payload, and provides
 * Ok and Err constructors and payload accessors.
 */

#include "../include/reml_runtime.h"
#include <errno.h>
#include <stdlib.h>
#include <string.h>

/** @brief Result constructor tags. */
enum {
    REML_RESULT_TAG_OK = 0,
    REML_RESULT_TAG_ERR = 1,
};

/**
 * @brief Constructs a Result ADT from a constructor tag and payload.
 *
 * @param tag Constructor tag.
 * @param payload Payload pointer to store.
 * @return Newly created ADT object.
 */
static reml_adt_t* reml_alloc_result(int32_t tag, void* payload) {
    reml_adt_t* adt = (reml_adt_t*)mem_alloc(sizeof(reml_adt_t));
    reml_set_type_tag(adt, REML_TAG_ADT);
    adt->tag = tag;
    adt->payload = payload;
    return adt;
}

/**
 * @brief Constructs a Result with an i64 Ok payload.
 *
 * @param value Integer to store in Ok.
 * @return Result object with the Ok constructor.
 */
void* Ok(int64_t value) {
    void* boxed = reml_box_i64(value);
    return reml_alloc_result(REML_RESULT_TAG_OK, boxed);
}

/**
 * @brief Constructs a Result with a string Err payload.
 *
 * @param value String to store in Err.
 * @return Result object with the Err constructor.
 */
void* Err(reml_string_t value) {
    void* boxed = reml_box_string(value);
    return reml_alloc_result(REML_RESULT_TAG_ERR, boxed);
}

/** Normalizes a std.parse numeric conversion failure to the canonical StringError record. */
static void* reml_parse_string_error(
    const char* message,
    int64_t offset,
    unsigned char byte
) {
    reml_string_t detail = {message, (int64_t)strlen(message)};
    void* fields[3] = {
        reml_box_i64(offset),
        reml_box_i64((int64_t)byte),
        reml_box_string(detail),
    };
    void* error = reml_record_from(3, fields);
    for (size_t i = 0; i < 3; i++) {
        dec_ref(fields[i]);
    }
    return reml_result_err_payload(error);
}

/**
 * @brief Wraps an arbitrary payload in Ok.
 *
 * @param payload Payload pointer to store in Ok.
 * @return Result object with the Ok constructor.
 */
void* reml_result_ok_payload(void* payload) {
    return reml_alloc_result(REML_RESULT_TAG_OK, payload);
}

/**
 * @brief Wraps an arbitrary payload in Err.
 *
 * @param payload Payload pointer to store in Err.
 * @return Result object with the Err constructor.
 */
void* reml_result_err_payload(void* payload) {
    return reml_alloc_result(REML_RESULT_TAG_ERR, payload);
}

/**
 * @brief Checks whether the object has the Ok constructor.
 *
 * @param ptr Object to check.
 * @return True for Ok, otherwise false.
 */
bool reml_is_ctor_Ok(void* ptr) {
    if (ptr == NULL) {
        return false;
    }
    if (reml_get_type_tag(ptr) != REML_TAG_ADT) {
        return false;
    }
    return ((reml_adt_t*)ptr)->tag == REML_RESULT_TAG_OK;
}

/**
 * @brief Checks whether the object has the Err constructor.
 *
 * @param ptr Object to check.
 * @return True for Err, otherwise false.
 */
bool reml_is_ctor_Err(void* ptr) {
    if (ptr == NULL) {
        return false;
    }
    if (reml_get_type_tag(ptr) != REML_TAG_ADT) {
        return false;
    }
    return ((reml_adt_t*)ptr)->tag == REML_RESULT_TAG_ERR;
}

/**
 * @brief Gets the payload of an Ok constructor.
 *
 * @param ptr Result object with the Ok constructor.
 * @return Ok payload.
 *
 * @note Panics without returning if ptr is not Ok.
 */
void* reml_ctor_payload_Ok(void* ptr) {
    if (!reml_is_ctor_Ok(ptr)) {
        panic("ctor_payload Ok mismatch");
    }
    return ((reml_adt_t*)ptr)->payload;
}

/**
 * @brief Retains an independent owner of the Ok payload and consumes one owning Result reference.
 *
 * Retains the payload before releasing the Result. Other aliases to a shared Result remain intact,
 * and the payload stays alive even when the consumed Result reference was the last owner.
 */
void* reml_take_ctor_payload_Ok(void* ptr) {
    if (!reml_is_ctor_Ok(ptr)) {
        panic("take_ctor_payload Ok mismatch");
    }
    void* payload = ((reml_adt_t*)ptr)->payload;
    inc_ref(payload);
    dec_ref(ptr);
    return payload;
}

/**
 * @brief Gets the payload of an Err constructor.
 *
 * @param ptr Result object with the Err constructor.
 * @return Err payload.
 *
 * @note Panics without returning if ptr is not Err.
 */
void* reml_ctor_payload_Err(void* ptr) {
    if (!reml_is_ctor_Err(ptr)) {
        panic("ctor_payload Err mismatch");
    }
    return ((reml_adt_t*)ptr)->payload;
}

/* An ordinary Some uses its payload directly. Wrap only NULL and values that already
 * carry this tag to distinguish None, Some(None), and Some(Some(None)). */
#define REML_OPTION_WRAPPER_TAG (-1)

void* reml_option_some(void* payload) {
    if (payload != NULL && !reml_is_ctor_tag(payload, REML_OPTION_WRAPPER_TAG)) {
        return payload;
    }
    void* option = reml_adt_new(REML_OPTION_WRAPPER_TAG, payload);
    dec_ref(payload);
    return option;
}

void* reml_option_payload(void* option) {
    if (reml_is_ctor_tag(option, REML_OPTION_WRAPPER_TAG)) {
        return reml_adt_payload(option);
    }
    return option;
}

void* reml_ctor_payload_Some(void* ptr) {
    if (ptr == NULL) {
        panic("ctor_payload Some mismatch");
    }
    return reml_option_payload(ptr);
}

void* reml_take_ctor_payload_Some(void* ptr) {
    void* payload = reml_ctor_payload_Some(ptr);
    if (payload != ptr) {
        inc_ref(payload);
        dec_ref(ptr);
    }
    return payload;
}

static bool reml_call1(void* closure, void* arg0, void** result) {
    void* args[1] = {arg0};
    return reml_call_checked_v1(closure, 1, args, result);
}

/* 関数を呼んで結果を捨て、元の値を返す。パニックしたら NULL を返す。 */
static void* reml_tap(void* value, void* closure, void* payload) {
    void* ignored;
    if (!reml_call1(closure, payload, &ignored)) {
        return NULL;
    }
    dec_ref(ignored);
    inc_ref(value);
    return value;
}

/*
 * 値を取り出すメソッドは引数を借用し、呼び出し元が所有する値を返す。
 * 関数の panic は、生成コードが呼び出し後に調べて伝える。
 */
static void* reml_retained(void* value) {
    inc_ref(value);
    return value;
}

static void* reml_apply1(void* closure, void* arg0) {
    void* args[1] = {arg0};
    return reml_call_propagating(closure, 1, args);
}

static void* reml_expect_failed(void* message) {
    reml_string_t text = reml_unbox_string(message);
    reml_panic_raise(text.data, text.length);
    return NULL;
}

void* Option_u002Eunwrap_or(void* option_value, void* fallback) {
    return reml_retained(
        option_value == NULL ? fallback : reml_option_payload(option_value)
    );
}

void* Option_u002Eunwrap_or_else(void* option_value, void* fallback) {
    return option_value == NULL ? reml_call_propagating(fallback, 0, NULL)
                                : reml_retained(reml_option_payload(option_value));
}

void* Option_u002Eexpect(void* option_value, void* message) {
    return option_value == NULL ? reml_expect_failed(message)
                                : reml_retained(reml_option_payload(option_value));
}

bool Option_u002Eis_none(void* option_value) {
    return option_value == NULL;
}

void* Option_u002Ematch(void* option_value, void* some, void* none) {
    if (option_value == NULL) {
        return reml_call_propagating(none, 0, NULL);
    }
    return reml_apply1(some, reml_option_payload(option_value));
}

void* Option_u002Etap_some(void* option_value, void* closure) {
    if (option_value != NULL) {
        return reml_tap(option_value, closure, reml_option_payload(option_value));
    }
    return reml_retained(option_value);
}

void* Option_u002Emap(void* option_value, void* f) {
    if (option_value == NULL) {
        return NULL;
    }
    void* mapped;
    return reml_call1(f, reml_option_payload(option_value), &mapped) ? reml_option_some(mapped) : NULL;
}

void* Option_u002Eok_or(void* option_value, void* err_closure) {
    if (option_value == NULL) {
        void* err_value;
        return reml_call_checked_v1(err_closure, 0, NULL, &err_value)
            ? reml_result_err_payload(err_value)
            : NULL;
    }
    return reml_result_ok_payload(reml_retained(reml_option_payload(option_value)));
}

bool Result_u002Eis_ok(void* result_value) {
    return reml_is_ctor_Ok(result_value);
}

bool Result_u002Eis_err(void* result_value) {
    return reml_is_ctor_Err(result_value);
}

void* Result_u002Eunwrap_or(void* result_value, void* fallback) {
    return reml_retained(
        reml_is_ctor_Ok(result_value) ? reml_ctor_payload_Ok(result_value) : fallback
    );
}

void* Result_u002Eunwrap_or_else(void* result_value, void* fallback) {
    return reml_is_ctor_Ok(result_value)
        ? reml_retained(reml_ctor_payload_Ok(result_value))
        : reml_apply1(fallback, reml_ctor_payload_Err(result_value));
}

void* Result_u002Eexpect(void* result_value, void* message) {
    return reml_is_ctor_Ok(result_value) ? reml_retained(reml_ctor_payload_Ok(result_value))
                                         : reml_expect_failed(message);
}

void* Result_u002Eor_else(void* result_value, void* recover) {
    return reml_is_ctor_Ok(result_value)
        ? reml_retained(result_value)
        : reml_apply1(recover, reml_ctor_payload_Err(result_value));
}

void* Result_u002Eto_option(void* result_value) {
    return reml_is_ctor_Ok(result_value)
        ? reml_option_some(reml_retained(reml_ctor_payload_Ok(result_value)))
        : NULL;
}

void* Result_u002Efrom_option(void* option_value, void* error) {
    return option_value == NULL
        ? reml_result_err_payload(reml_retained(error))
        : reml_result_ok_payload(reml_retained(reml_option_payload(option_value)));
}

void* Result_u002Ematch(void* result_value, void* ok, void* err) {
    if (reml_is_ctor_Ok(result_value)) {
        return reml_apply1(ok, reml_ctor_payload_Ok(result_value));
    }
    return reml_apply1(err, reml_ctor_payload_Err(result_value));
}

void* Result_u002Etap_ok(void* result_value, void* closure) {
    if (reml_is_ctor_Ok(result_value)) {
        return reml_tap(result_value, closure, reml_ctor_payload_Ok(result_value));
    }
    return reml_retained(result_value);
}

void* Result_u002Etap_err(void* result_value, void* closure) {
    if (reml_is_ctor_Err(result_value)) {
        return reml_tap(result_value, closure, reml_ctor_payload_Err(result_value));
    }
    return reml_retained(result_value);
}

void* Result_u002Emap(void* result_value, void* f) {
    if (reml_is_ctor_Ok(result_value)) {
        void* mapped;
        return reml_call1(f, reml_ctor_payload_Ok(result_value), &mapped)
            ? reml_result_ok_payload(mapped)
            : NULL;
    }
    return reml_retained(result_value);
}

void* Result_u002Eand_then(void* result_value, void* f) {
    if (reml_is_ctor_Ok(result_value)) {
        void* next;
        (void)reml_call1(f, reml_ctor_payload_Ok(result_value), &next);
        return next;
    }
    return reml_retained(result_value);
}

/**
 * @brief Parses a decimal integer string and returns a Result.
 *
 * @param value String to parse.
 * @return Ok(i64) on success, or Err(StringError) on failure.
 */
void* parse_int(reml_string_t value) {
    const char* data = value.data;
    int64_t length = value.length;
    if (data == NULL || length <= 0) {
        return reml_parse_string_error("parse_int failed", 0, 0);
    }
    char* buf = (char*)malloc((size_t)length + 1);
    if (buf == NULL) {
        panic("parse_int out of memory");
    }
    memcpy(buf, data, (size_t)length);
    buf[length] = '\0';

    errno = 0;
    char* end = NULL;
    long long parsed = strtoll(buf, &end, 10);
    int success = (errno == 0 && end != buf && end == buf + length);
    int64_t error_offset = end == buf
        ? 0
        : (end < buf + length ? (int64_t)(end - buf) : length - 1);
    unsigned char error_byte = (unsigned char)buf[error_offset];
    free(buf);

    if (!success) {
        return reml_parse_string_error("parse_int failed", error_offset, error_byte);
    }
    return Ok((int64_t)parsed);
}

/** Explicit v1 compatibility entry point for the legacy decimal-only ABI. */
void* std_u002Eparse_u002Eparse_i64_v1(reml_string_t value) {
    return parse_int(value);
}

/**
 * @brief Parses a signed integer using the given base and returns a Result.
 *
 * @param value String to parse.
 * @param radix Number base from 2 through 36.
 * @return Ok(i64) on success, or Err(StringError) on failure.
 */
static void* parse_int_with_radix(reml_string_t value, int radix) {
    const char* data = value.data;
    int64_t length = value.length;
    if (data == NULL || length <= 0 || radix < 2 || radix > 36) {
        unsigned char byte = data != NULL && length > 0 ? (unsigned char)data[0] : 0;
        return reml_parse_string_error("parse_int failed", 0, byte);
    }
    char* buf = (char*)malloc((size_t)length + 1);
    if (buf == NULL) {
        panic("parse_int out of memory");
    }
    memcpy(buf, data, (size_t)length);
    buf[length] = '\0';

    errno = 0;
    char* end = NULL;
    long long parsed = strtoll(buf, &end, radix);
    int success = (errno == 0 && end != buf && end == buf + length);
    int64_t error_offset = end == buf
        ? 0
        : (end < buf + length ? (int64_t)(end - buf) : length - 1);
    unsigned char error_byte = (unsigned char)buf[error_offset];
    free(buf);

    if (!success) {
        return reml_parse_string_error("parse_int failed", error_offset, error_byte);
    }
    return Ok((int64_t)parsed);
}

/**
 * @brief i64 parsing entry point compatible with `Lex.parseI64`.
 *
 * @param value String to parse.
 * @param radix Number base, defaulting to 10 when omitted.
 * @return The same Result as `parse_int_with_radix`.
 */
void* Lex_u002EparseI64(reml_string_t value, int64_t radix) {
    return parse_int_with_radix(value, (int)radix);
}

/** Canonical two-argument native ABI entry point for `std.parse.parse_i64`. */
void* std_u002Eparse_u002Eparse_i64_v2(reml_string_t value, int64_t radix) {
    return parse_int_with_radix(value, (int)radix);
}

/** Canonical two-argument symbol for `std.parse.parse_i64` with a required radix. */
void* std_u002Eparse_u002Eparse_i64(reml_string_t value, int64_t radix) {
    return std_u002Eparse_u002Eparse_i64_v2(value, radix);
}

/**
 * @brief Parses an f64 value compatibly with `Lex.parseF64` and returns a Result.
 *
 * @param value String to parse.
 * @return Ok(f64) on success, or Err("parse_float failed") on failure.
 */
void* Lex_u002EparseF64(reml_string_t value) {
    const char* data = value.data;
    int64_t length = value.length;
    if (data == NULL || length <= 0) {
        const char* msg = "parse_float failed";
        reml_string_t err = {msg, (int64_t)strlen(msg)};
        return Err(err);
    }
    char* buf = (char*)malloc((size_t)length + 1);
    if (buf == NULL) {
        panic("parse_float out of memory");
    }
    memcpy(buf, data, (size_t)length);
    buf[length] = '\0';

    errno = 0;
    char* end = NULL;
    double parsed = strtod(buf, &end);
    int success = (errno == 0 && end != buf && *end == '\0');
    free(buf);

    if (!success) {
        const char* msg = "parse_float failed";
        reml_string_t err = {msg, (int64_t)strlen(msg)};
        return Err(err);
    }
    void* boxed = reml_box_float(parsed);
    return reml_alloc_result(REML_RESULT_TAG_OK, boxed);
}

/**
 * @brief Checks whether the string contains U+0301 (Combining Acute Accent).
 *
 * @param value Reference to the string to check.
 * @return True if the character is present, otherwise false.
 */
static bool reml_string_contains_combining_acute(const reml_string_t* value) {
    if (value == NULL || value->data == NULL || value->length <= 0) {
        return false;
    }
    const unsigned char* data = (const unsigned char*)value->data;
    for (int64_t i = 0; i + 1 < value->length; i++) {
        if (data[i] == 0xCC && data[i + 1] == 0x81) {
            return true;
        }
    }
    return false;
}

/**
 * @brief Parses a u64 value compatibly with `Lex.parseU64` and returns a Result.
 *
 * @param value String to parse.
 * @return Ok with the u64 bits stored in an i64 on success, or Err("parse_uint failed") on failure.
 *
 * @note A 0x or 0X prefix selects hexadecimal, 0b or 0B binary, and 0o or 0O octal.
 */
void* Lex_u002EparseU64(reml_string_t value, int64_t radix) {
    const char* data = value.data;
    int64_t length = value.length;
    if (data == NULL || length <= 0) {
        const char* msg = "parse_uint failed";
        reml_string_t err = {msg, (int64_t)strlen(msg)};
        return Err(err);
    }
    char* buf = (char*)malloc((size_t)length + 1);
    if (buf == NULL) {
        panic("parse_uint out of memory");
    }
    memcpy(buf, data, (size_t)length);
    buf[length] = '\0';

    int base = 10;
    const char* digits = buf;
    if (radix > 0) {
        if (radix < 2 || radix > 36) {
            free(buf);
            const char* msg = "parse_uint failed";
            reml_string_t err = {msg, (int64_t)strlen(msg)};
            return Err(err);
        }
        base = (int)radix;
    } else if (length >= 2 && buf[0] == '0') {
        if (buf[1] == 'x' || buf[1] == 'X') {
            base = 16;
            digits = buf + 2;
        } else if (buf[1] == 'b' || buf[1] == 'B') {
            base = 2;
            digits = buf + 2;
        } else if (buf[1] == 'o' || buf[1] == 'O') {
            base = 8;
            digits = buf + 2;
        }
    }

    errno = 0;
    char* end = NULL;
    unsigned long long parsed = strtoull(digits, &end, base);
    int success = (errno == 0 && end != digits && *end == '\0');
    free(buf);

    if (!success) {
        const char* msg = "parse_uint failed";
        reml_string_t err = {msg, (int64_t)strlen(msg)};
        return Err(err);
    }
    return Ok((int64_t)parsed);
}

/**
 * @brief Performs a minimal NFC check compatible with `Lex.requireNfc`.
 *
 * @param value String to check.
 * @return Err("nfc_required") if the string contains U+0301, otherwise Ok(value).
 */
void* Lex_u002ErequireNfc(reml_string_t value) {
    if (reml_string_contains_combining_acute(&value)) {
        const char* msg = "nfc_required";
        reml_string_t err = {msg, (int64_t)strlen(msg)};
        return reml_alloc_result(REML_RESULT_TAG_ERR, reml_box_string(err));
    }
    return reml_alloc_result(REML_RESULT_TAG_OK, reml_box_string(value));
}

/**
 * @brief Minimal stub for `Lex.warnConfusable`.
 *
 * @param value Input string, unused.
 * @return Pointer to the canonical unit value.
 */
void* Lex_u002EwarnConfusable(reml_string_t value) {
    (void)value;
    static uint8_t unit_value = 0;
    return &unit_value;
}
