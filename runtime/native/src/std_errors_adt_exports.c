#include "../include/reml_runtime.h"
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

enum {
    REML_ERRORS_RESULT_TAG_OK = 0,
    REML_ERRORS_RESULT_TAG_ERR = 1,
};

static void* result_with_owned_payload(int32_t tag, void* payload) {
    void* result = reml_adt_new(tag, payload);
    dec_ref(payload);
    return result;
}

static void* error_thunk_result(void* error_thunk, bool reject_null) {
    void* error = reml_call(error_thunk, 0, NULL);
    if (error == NULL && reject_null) {
        return NULL;
    }
    void* result = reml_adt_new(REML_ERRORS_RESULT_TAG_ERR, error);
    if (error != NULL) {
        dec_ref(error);
    }
    return result;
}

static void* call_with_owned_argument(void* closure, void* argument, void* owner) {
    void* arguments[1] = { argument };
    void* mapped = reml_call(closure, 1, arguments);
    dec_ref(owner);
    return mapped;
}

static void* call_option_callback(void* option, void* closure, bool* out_valid) {
    if (option == NULL) {
        *out_valid = false;
        return NULL;
    }
    if (closure == NULL) {
        dec_ref(option);
        *out_valid = false;
        return NULL;
    }
    *out_valid = true;
    return call_with_owned_argument(closure, reml_option_payload(option), option);
}

static void* map_result_owned(
    void* result,
    void* closure,
    int32_t pass_tag,
    int32_t mapped_tag
) {
    if (reml_is_ctor_tag(result, pass_tag)) {
        return result;
    }
    if (!reml_is_ctor_tag(result, mapped_tag)) {
        dec_ref(result);
        return NULL;
    }
    void* mapped = call_with_owned_argument(closure, reml_adt_payload(result), result);
    if (mapped == NULL) {
        return NULL;
    }
    return result_with_owned_payload(mapped_tag, mapped);
}

void* reml_std_errors_option_none_v1(void) {
    return NULL;
}

void* reml_std_errors_option_some_v1(void* value) {
    return reml_option_some(value);
}

void* reml_std_errors_option_map_v1(void* option, void* closure) {
    bool valid = false;
    void* value = call_option_callback(option, closure, &valid);
    if (!valid) {
        return NULL;
    }
    return reml_option_some(value);
}

void* reml_std_errors_option_and_then_v1(void* option, void* closure) {
    bool valid = false;
    void* value = call_option_callback(option, closure, &valid);
    return valid ? value : NULL;
}

void* reml_std_errors_option_ok_or_v1(void* option, void* error) {
    if (option != NULL) {
        return result_with_owned_payload(
            REML_ERRORS_RESULT_TAG_OK,
            reml_take_ctor_payload_Some(option)
        );
    }
    return error_thunk_result(error, true);
}

void* reml_std_errors_ensure_v1(void* condition, void* error) {
    if (condition == NULL || reml_get_type_tag(condition) != REML_TAG_BOOL) {
        return NULL;
    }
    if (reml_unbox_bool(condition)) {
        return reml_adt_new(REML_ERRORS_RESULT_TAG_OK, NULL);
    }
    return error_thunk_result(error, false);
}

void* reml_std_errors_ensure_not_null_v1(void* value, void* error) {
    if (value != NULL) {
        return result_with_owned_payload(REML_ERRORS_RESULT_TAG_OK, value);
    }
    return error_thunk_result(error, false);
}

void* reml_std_errors_result_err_v1(void* error) {
    return result_with_owned_payload(REML_ERRORS_RESULT_TAG_ERR, error);
}

void* reml_std_errors_result_and_then_v1(void* result, void* closure) {
    if (reml_is_ctor_tag(result, REML_ERRORS_RESULT_TAG_ERR)) {
        return result;
    }
    if (!reml_is_ctor_tag(result, REML_ERRORS_RESULT_TAG_OK)) {
        dec_ref(result);
        return NULL;
    }
    return call_with_owned_argument(closure, reml_adt_payload(result), result);
}

void* reml_std_errors_result_is_err_v1(void* result) {
    return reml_box_bool(reml_is_ctor_tag(result, REML_ERRORS_RESULT_TAG_ERR) ? 1 : 0);
}

void* reml_std_errors_result_is_ok_v1(void* result) {
    return reml_box_bool(reml_is_ctor_tag(result, REML_ERRORS_RESULT_TAG_OK) ? 1 : 0);
}

void* reml_std_errors_result_ok_v1(void* value) {
    return result_with_owned_payload(REML_ERRORS_RESULT_TAG_OK, value);
}

void* reml_std_errors_result_map_v1(void* result, void* closure) {
    return map_result_owned(
        result,
        closure,
        REML_ERRORS_RESULT_TAG_ERR,
        REML_ERRORS_RESULT_TAG_OK
    );
}

void* reml_std_errors_result_map_error_v1(void* result, void* closure) {
    return map_result_owned(
        result,
        closure,
        REML_ERRORS_RESULT_TAG_OK,
        REML_ERRORS_RESULT_TAG_ERR
    );
}

void* reml_std_errors_result_unwrap_or_v1(void* result, void* fallback) {
    if (reml_is_ctor_tag(result, REML_ERRORS_RESULT_TAG_OK)) {
        void* payload = reml_adt_payload(result);
        inc_ref(payload);
        dec_ref(result);
        dec_ref(fallback);
        return payload;
    }
    if (reml_is_ctor_tag(result, REML_ERRORS_RESULT_TAG_ERR)) {
        dec_ref(result);
        return fallback;
    }
    dec_ref(result);
    dec_ref(fallback);
    return NULL;
}
