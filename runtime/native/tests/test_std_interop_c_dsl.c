#include "../include/reml_runtime.h"

#undef NDEBUG
#include <assert.h>
#include <math.h>
#include <stdio.h>
#include <string.h>

#if defined(_WIN32)
#include <windows.h>
#else
#include <dlfcn.h>
#endif

/* C-only提供元の内部入口を検証する。 */
void* reml_std_interop_ffi_load_v1(void* path, void* options);
void* reml_std_interop_ffi_close_v1(void* library);
void* reml_std_interop_ffi_symbol_v1(void* library, void* name, void* layouts);
void* reml_std_interop_ffi_call_v1(void* function, void* arguments);

void* reml_interop_resource_owned_from_value_v1(void* value);
void* reml_interop_resource_test_owned_i64_v1(int64_t value);
bool reml_interop_resource_borrow_is_active_v1(void* handle);
void* reml_std_interop_resource_close_v1(void* handle, void* layouts);
void* reml_std_interop_resource_is_closed_v1(void* handle, void* layouts);
void* reml_std_interop_resource_limit_v1(void* handle, void* policy, void* layouts);
void* reml_std_interop_resource_owned_v1(void* raw, void* release, void* layouts);
void* reml_std_interop_resource_transfer_v1(void* handle, void* target, void* layouts);

static void* escaped_borrow_from_error = NULL;
static void* escaped_borrow_from_null = NULL;
static int resource_release_count = 0;

static void* resource_release(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1 && argv != NULL && argv[0] != NULL);
    resource_release_count += 1;
    return NULL;
}

static void* close_during_borrow(void* env, int64_t argc, void** argv) {
    assert(env != NULL);
    assert(argc == 1 && argv != NULL);
    assert(reml_interop_resource_borrow_is_active_v1(argv[0]));
    inc_ref(env);
    void* closed = reml_std_interop_resource_close_v1(env, NULL);
    assert(reml_is_ctor_Ok(closed));
    assert(resource_release_count == 0);
    dec_ref(closed);

    inc_ref(env);
    void* repeated = reml_std_interop_resource_close_v1(env, NULL);
    assert(reml_is_ctor_Err(repeated));
    assert(resource_release_count == 0);
    assert(reml_interop_resource_borrow_is_active_v1(argv[0]));
    dec_ref(repeated);
    return reml_result_ok_payload(NULL);
}

static void* borrow_escape_ok(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1 && argv != NULL);
    assert(reml_interop_resource_borrow_is_active_v1(argv[0]));
    inc_ref(argv[0]);
    return reml_result_ok_payload(argv[0]);
}

static void* borrow_escape_error(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1 && argv != NULL);
    assert(reml_interop_resource_borrow_is_active_v1(argv[0]));
    escaped_borrow_from_error = argv[0];
    inc_ref(escaped_borrow_from_error);
    return reml_result_err_payload(NULL);
}

static void* borrow_escape_null(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1 && argv != NULL);
    assert(reml_interop_resource_borrow_is_active_v1(argv[0]));
    escaped_borrow_from_null = argv[0];
    inc_ref(escaped_borrow_from_null);
    return NULL;
}

typedef struct {
    FILE* file;
    unsigned releases;
    bool release_panics;
    bool body_panics;
    bool body_fails;
    void* escaped;
    void* handle;
} resource_file_test_t;

static void keep_file_test_state(void* payload) {
    (void)payload;
}

static void* test_file_descriptor(resource_file_test_t* state) {
    assert(state->file != NULL);
    void* pointer = reml_foreign_owner_new(state, (void*)keep_file_test_state);
    void* fields[] = {pointer, NULL, NULL};
    void* descriptor = reml_record_from(3, fields);
    dec_ref(pointer);
    return descriptor;
}

static void* release_test_file(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    void* pointer = reml_field_access(argv[0], "0");
    resource_file_test_t* state = reml_foreign_owner_payload(pointer);
    assert(state->file != NULL && state->releases == 0);
    assert(fclose(state->file) == 0);
    state->file = NULL;
    ++state->releases;
    if (state->release_panics) {
        puts("外部ファイルの解放を一度実行");
        static const char message[] = "resource release failed";
        reml_panic_raise(message, sizeof(message) - 1);
    }
    return NULL;
}

static void* borrow_close_then_fail(void* env, int64_t argc, void** argv) {
    assert(argc == 1);
    resource_file_test_t* state = reml_foreign_owner_payload(env);
    assert(reml_interop_resource_borrow_is_active_v1(argv[0]));
    state->escaped = argv[0];
    inc_ref(state->escaped);
    inc_ref(state->handle);
    void* closed = reml_std_interop_resource_close_v1(state->handle, NULL);
    assert(reml_is_ctor_Ok(closed));
    dec_ref(closed);
    assert(state->releases == 0 && fputs("borrowed", state->file) >= 0);
    if (state->body_panics) {
        static const char message[] = "resource body panicked";
        reml_panic_raise(message, sizeof(message) - 1);
        return NULL;
    }
    if (!state->body_fails) {
        return reml_result_ok_payload(NULL);
    }
    static const char message_text[] = "resource body returned Err";
    void* message = reml_box_string((reml_string_t){message_text, sizeof(message_text) - 1});
    return reml_result_err_payload(message);
}

static void* test_file_layouts(void) {
    void* layouts = reml_raw_layout_bundle_new_v2(2);
    assert(layouts != NULL);
    for (size_t i = 0; i < 2; ++i) {
        bool valid = reml_raw_layout_bundle_set_v2(
            layouts, i, sizeof(void*), _Alignof(void*), false, REML_RAW_CARRIER_HANDLE_V2
        );
        assert(valid);
    }
    return layouts;
}

static void test_resource_cleanup_diagnostic(bool body_panics, bool body_fails) {
    resource_file_test_t state = {
        .file = tmpfile(), .release_panics = true,
        .body_panics = body_panics, .body_fails = body_fails,
    };
    void* layouts = test_file_layouts();
    void* release = reml_closure_new(NULL, (void*)release_test_file);
    void* registered = reml_std_interop_resource_owned_v1(test_file_descriptor(&state), release, layouts);
    assert(reml_is_ctor_Ok(registered));
    state.handle = reml_ctor_payload_Ok(registered);
    void* env = reml_foreign_owner_new(&state, (void*)keep_file_test_state);
    void* borrow = reml_closure_new(env, (void*)borrow_close_then_fail);
    dec_ref(env);
    void* returned = reml_std_interop_resource_borrow_v1(state.handle, borrow, layouts);
    assert(returned == NULL && reml_panic_generation() == (body_panics ? 2 : 1));
    dec_ref(borrow);
    dec_ref(registered);
    dec_ref(release);
    dec_ref(layouts);
    assert(state.releases == 1 && state.file == NULL);
    assert(!reml_interop_resource_borrow_is_active_v1(state.escaped));
    dec_ref(state.escaped);
    reml_panic_finish();
    assert(false);
}

/* Satisfies the weak Rust task scope hook reference in the C-only runtime test. */
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
) {
    (void)scope_id;
    (void)cancelled;
    (void)error_out;
    return 0;
}

static reml_string_t text(const char* value) {
    reml_string_t result;
    result.data = value;
    result.length = (int64_t)strlen(value);
    return result;
}

static void assert_string(void* value, const char* expected) {
    assert(value != NULL);
    assert(reml_get_type_tag(value) == REML_TAG_STRING);
    reml_string_t actual = reml_unbox_string(value);
    assert(actual.length == (int64_t)strlen(expected));
    assert(memcmp(actual.data, expected, (size_t)actual.length) == 0);
}

static void* borrow_rejects_transfer(void* env, int64_t argc, void** argv) {
    assert(argc == 1 && reml_interop_resource_borrow_is_active_v1(argv[0]));
    resource_file_test_t* state = reml_foreign_owner_payload(env);
    void* target = reml_adt_new(0, NULL);
    inc_ref(state->handle);
    void* result = reml_std_interop_resource_transfer_v1(state->handle, target, NULL);
    assert(reml_is_ctor_Err(result));
    void* pair = reml_ctor_payload_Err(result);
    assert(reml_tuple_get(pair, 0) == state->handle);
    assert_string(reml_field_access(reml_tuple_get(pair, 1), "1"),
                  "resource.transfer.active_borrow");
    dec_ref(result);
    dec_ref(target);
    assert(state->file != NULL && fputs("after rejected transfer", state->file) >= 0);
    return reml_result_ok_payload(NULL);
}

static void test_resource_file_transfer(void) {
    resource_file_test_t state = {.file = tmpfile()};
    void* descriptor = test_file_descriptor(&state);
    void* release = reml_closure_new(NULL, (void*)release_test_file);
    void* rejected = reml_std_interop_resource_owned_v1(descriptor, release, NULL);
    assert(reml_is_ctor_Err(rejected));
    void* recovery = reml_ctor_payload_Err(rejected);
    void* recovered = reml_tuple_get(recovery, 0);
    assert(recovered == descriptor && state.releases == 0);
    assert_string(reml_field_access(reml_tuple_get(recovery, 1), "1"),
                  "resource.owned.invalid_descriptor");
    assert(fputs("after rejected registration", state.file) >= 0);
    inc_ref(recovered);
    dec_ref(rejected);

    void* layouts = test_file_layouts();
    void* registered = reml_std_interop_resource_owned_v1(recovered, release, layouts);
    assert(reml_is_ctor_Ok(registered));
    state.handle = reml_ctor_payload_Ok(registered);
    inc_ref(state.handle);
    dec_ref(registered);
    dec_ref(release);
    void* env = reml_foreign_owner_new(&state, (void*)keep_file_test_state);
    void* borrow = reml_closure_new(env, (void*)borrow_rejects_transfer);
    dec_ref(env);
    void* result = reml_std_interop_resource_borrow_v1(state.handle, borrow, layouts);
    assert(reml_is_ctor_Ok(result));
    dec_ref(result);

    void* target = reml_adt_new(0, NULL);
    void* transferred = reml_std_interop_resource_transfer_v1(state.handle, target, NULL);
    assert(reml_is_ctor_Ok(transferred));
    assert(state.releases == 0 && fputs("while transferred", state.file) >= 0);
    void* stale = reml_std_interop_resource_borrow_v1(reml_ctor_payload_Ok(transferred),
                                                     borrow, layouts);
    assert(reml_is_ctor_Err(stale));
    assert_string(reml_field_access(reml_ctor_payload_Err(stale), "1"),
                  "resource.borrow.invalid_owner");
    dec_ref(stale);
    dec_ref(transferred);
    assert(state.releases == 1 && state.file == NULL);
    dec_ref(target);
    dec_ref(borrow);
    dec_ref(layouts);
}

static void assert_error(
    void* result,
    int32_t expected_kind,
    const char* expected_message,
    const char* expected_library,
    const char* expected_symbol
) {
    assert(reml_is_ctor_Err(result));
    void* payload = reml_ctor_payload_Err(result);
    assert(reml_get_type_tag(payload) == REML_TAG_RECORD);
    reml_record_t* error = (reml_record_t*)payload;
    assert(error->field_count == 4);
    assert(reml_is_ctor_tag(error->values[0], expected_kind));
    assert_string(error->values[1], expected_message);
    if (expected_library == NULL) {
        assert(error->values[2] == NULL);
    } else {
        assert_string(error->values[2], expected_library);
    }
    if (expected_symbol == NULL) {
        assert(error->values[3] == NULL);
    } else {
        assert_string(error->values[3], expected_symbol);
    }
}

static void* lookup_symbol(uintptr_t handle, const char* name) {
#if defined(_WIN32)
    return (void*)GetProcAddress((HMODULE)handle, name);
#else
    return dlsym((void*)handle, name);
#endif
}

static void* f64_to_f64_signature(void) {
    void* parameter = reml_std_interop_c_dsl_double();
    assert(reml_get_type_tag(parameter) == REML_TAG_ADT);
    assert(reml_is_ctor_tag(parameter, 11));
    void* parameters[] = {parameter};
    void* parameter_array = reml_array_from(1, parameters);
    void* returns = reml_std_interop_c_dsl_double();
    void* signature = reml_std_interop_c_dsl_fn_sig(
        parameter_array,
        returns,
        false
    );
    dec_ref(parameter);
    dec_ref(parameter_array);
    dec_ref(returns);
    reml_record_t* descriptor = (reml_record_t*)signature;
    assert(descriptor->field_count == 3);
    assert(reml_is_ctor_tag(descriptor->values[1], 11));
    return signature;
}

static void* f64_blob(double value) {
    uint64_t bits = 0;
    memcpy(&bits, &value, sizeof(bits));
    void* items[8];
    for (int64_t index = 0; index < 8; index++) {
        items[index] = reml_box_i64((int64_t)((bits >> (8 * index)) & UINT8_MAX));
    }
    void* blob = reml_array_from(8, items);
    for (int64_t index = 0; index < 8; index++) {
        dec_ref(items[index]);
    }
    return blob;
}

static double unbox_f64_blob(void* value) {
    assert(value != NULL && reml_get_type_tag(value) == REML_TAG_ARRAY);
    reml_array_t* bytes = (reml_array_t*)value;
    assert(bytes->len == 8 && bytes->items != NULL);
    uint64_t bits = 0;
    for (int64_t index = 0; index < 8; index++) {
        assert(reml_get_type_tag(bytes->items[index]) == REML_TAG_INT);
        bits |= ((uint64_t)reml_unbox_i64(bytes->items[index])) << (8 * index);
    }
    double decoded = 0.0;
    memcpy(&decoded, &bits, sizeof(decoded));
    return decoded;
}

int main(int argc, char** argv) {
    if (argc == 2 && strcmp(argv[1], "resource-body-panic") == 0) {
        test_resource_cleanup_diagnostic(true, false);
    }
    if (argc == 2 && strcmp(argv[1], "resource-body-error") == 0) {
        test_resource_cleanup_diagnostic(false, true);
    }
    if (argc == 2 && strcmp(argv[1], "resource-release-panic") == 0) {
        test_resource_cleanup_diagnostic(false, false);
    }
    test_resource_file_transfer();
    void* invalid_arena = reml_std_interop_ffi_arena_v1(0);
    assert_error(invalid_arena, 3, "ffi.arena.invalid_limit", NULL, NULL);
    dec_ref(invalid_arena);

    void* arena_result = reml_std_interop_ffi_arena_v1(64);
    assert(reml_is_ctor_Ok(arena_result));
    void* arena_owner = reml_ctor_payload_Ok(arena_result);
    assert(reml_get_type_tag(arena_owner) == REML_TAG_FOREIGN_OWNER);
    assert(reml_foreign_owner_payload(arena_owner) != NULL);
    dec_ref(arena_result);

    void* marshal_arena_result = reml_std_interop_ffi_arena_v1(sizeof(double));
    assert(reml_is_ctor_Ok(marshal_arena_result));
    void* marshal_arena = reml_ctor_payload_Ok(marshal_arena_result);
    void* marshal_layouts = reml_raw_layout_bundle_new_v2(1);
    assert(reml_raw_layout_bundle_set_v2(
        marshal_layouts,
        0,
        sizeof(double),
        _Alignof(double),
        true,
        REML_RAW_CARRIER_F64_V2
    ));
    void* marshal_input = reml_box_float(12.5);
    void* marshaled =
        reml_std_interop_ffi_marshal_v1(marshal_input, marshal_arena, marshal_layouts);
    assert(reml_is_ctor_Ok(marshaled));
    void* foreign_value = reml_ctor_payload_Ok(marshaled);
    void* unmarshaled = reml_std_interop_ffi_unmarshal_v1(foreign_value, marshal_layouts);
    assert(reml_is_ctor_Ok(unmarshaled));
    assert(fabs(reml_unbox_float(reml_ctor_payload_Ok(unmarshaled)) - 12.5) < 0.000001);
    dec_ref(unmarshaled);

    void* over_limit =
        reml_std_interop_ffi_marshal_v1(marshal_input, marshal_arena, marshal_layouts);
    assert_error(over_limit, 3, "ffi.arena.limit_exceeded", NULL, NULL);
    dec_ref(over_limit);
    dec_ref(marshaled);

    /* Dropping the value releases the reservation, and failed marshalling preserves the budget. */
    void* marshaled_after_drop =
        reml_std_interop_ffi_marshal_v1(marshal_input, marshal_arena, marshal_layouts);
    assert(reml_is_ctor_Ok(marshaled_after_drop));
    inc_ref(marshaled_after_drop);
    dec_ref(marshal_arena_result);
    void* foreign_after_arena_drop = reml_ctor_payload_Ok(marshaled_after_drop);
    void* unmarshal_after_arena_drop =
        reml_std_interop_ffi_unmarshal_v1(foreign_after_arena_drop, marshal_layouts);
    assert(reml_is_ctor_Ok(unmarshal_after_arena_drop));
    assert(fabs(
        reml_unbox_float(reml_ctor_payload_Ok(unmarshal_after_arena_drop)) - 12.5
    ) < 0.000001);
    dec_ref(unmarshal_after_arena_drop);
    dec_ref(marshaled_after_drop);
    dec_ref(marshaled_after_drop);
    dec_ref(marshal_input);
    dec_ref(marshal_layouts);

    void* resource_value = reml_box_i64(17);
    void* resource_owner = reml_interop_resource_owned_from_value_v1(resource_value);
    assert(resource_owner != NULL);
    dec_ref(resource_value);
    void* resource_layouts = reml_raw_layout_bundle_new_v2(2);
    assert(reml_raw_layout_bundle_set_v2(
        resource_layouts,
        0,
        sizeof(int64_t),
        _Alignof(int64_t),
        true,
        REML_RAW_CARRIER_I64_V2
    ));
    assert(reml_raw_layout_bundle_set_v2(
        resource_layouts,
        1,
        sizeof(void*),
        _Alignof(void*),
        false,
        REML_RAW_CARRIER_HANDLE_V2
    ));

    void* ok_callback = reml_closure_new(NULL, (void*)borrow_escape_ok);
    void* borrowed_result = reml_std_interop_resource_borrow_v1(
        resource_owner,
        ok_callback,
        resource_layouts
    );
    assert(reml_is_ctor_Ok(borrowed_result));
    void* escaped_borrow = reml_ctor_payload_Ok(borrowed_result);
    assert(!reml_interop_resource_borrow_is_active_v1(escaped_borrow));

    void* error_callback = reml_closure_new(NULL, (void*)borrow_escape_error);
    void* error_result = reml_std_interop_resource_borrow_v1(
        resource_owner,
        error_callback,
        resource_layouts
    );
    assert(reml_is_ctor_Err(error_result));
    assert(escaped_borrow_from_error != NULL);
    assert(!reml_interop_resource_borrow_is_active_v1(escaped_borrow_from_error));

    void* null_callback = reml_closure_new(NULL, (void*)borrow_escape_null);
    void* null_result = reml_std_interop_resource_borrow_v1(
        resource_owner,
        null_callback,
        resource_layouts
    );
    assert_error(
        null_result,
        7,
        "resource.borrow.callback_returned_null",
        NULL,
        NULL
    );
    assert(escaped_borrow_from_null != NULL);
    assert(!reml_interop_resource_borrow_is_active_v1(escaped_borrow_from_null));

    dec_ref(null_result);
    dec_ref(null_callback);
    dec_ref(escaped_borrow_from_null);
    escaped_borrow_from_null = NULL;
    dec_ref(error_result);
    dec_ref(error_callback);
    dec_ref(escaped_borrow_from_error);
    escaped_borrow_from_error = NULL;
    dec_ref(borrowed_result);
    dec_ref(ok_callback);
    dec_ref(resource_layouts);
    dec_ref(resource_owner);

    /* resource lifecycle: limit / close / owned / transfer / exactly-once release. */
    void* lifecycle_layouts = reml_raw_layout_bundle_new_v2(2);
    assert(reml_raw_layout_bundle_set_v2(
        lifecycle_layouts,
        0,
        sizeof(int64_t),
        _Alignof(int64_t),
        true,
        REML_RAW_CARRIER_I64_V2
    ));
    assert(reml_raw_layout_bundle_set_v2(
        lifecycle_layouts,
        1,
        sizeof(void*),
        _Alignof(void*),
        false,
        REML_RAW_CARRIER_HANDLE_V2
    ));

    void* zero_owner = reml_interop_resource_test_owned_i64_v1(18);
    void* zero_limit = reml_box_i64(0);
    void* deny_transfer = reml_box_bool(0);
    void* limit_fields[2] = {zero_limit, deny_transfer};
    void* zero_policy = reml_record_from(2, limit_fields);
    zero_owner = reml_std_interop_resource_limit_v1(zero_owner, zero_policy, NULL);
    assert(zero_owner != NULL);
    void* zero_callback = reml_closure_new(NULL, (void*)borrow_escape_ok);
    void* limited_borrow = reml_std_interop_resource_borrow_v1(
        zero_owner,
        zero_callback,
        lifecycle_layouts
    );
    assert_error(limited_borrow, 5, "resource.borrow.limit_exceeded", NULL, NULL);

    void* native_host = reml_adt_new(0, NULL);
    void* denied_transfer = reml_std_interop_resource_transfer_v1(
        zero_owner,
        native_host,
        NULL
    );
    assert(reml_is_ctor_Err(denied_transfer));
    void* denied_payload = reml_ctor_payload_Err(denied_transfer);
    void* recovered_owner = reml_tuple_get(denied_payload, 0);
    inc_ref(recovered_owner);
    dec_ref(denied_transfer);
    void* open_value = reml_std_interop_resource_is_closed_v1(recovered_owner, NULL);
    assert(open_value != NULL && reml_unbox_bool(open_value) == 0);
    dec_ref(open_value);
    void* zero_closed = reml_std_interop_resource_close_v1(recovered_owner, NULL);
    assert(reml_is_ctor_Ok(zero_closed));
    dec_ref(zero_closed);
    dec_ref(native_host);
    dec_ref(limited_borrow);
    dec_ref(zero_callback);
    dec_ref(zero_policy);
    dec_ref(deny_transfer);
    dec_ref(zero_limit);

    void* raw_value = reml_box_i64(19);
    void* foreign_ptr_fields[3] = {raw_value, NULL, NULL};
    void* foreign_ptr = reml_record_from(3, foreign_ptr_fields);
    dec_ref(raw_value);
    void* release_callback = reml_closure_new(NULL, (void*)resource_release);
    void* owned_result = reml_std_interop_resource_owned_v1(
        foreign_ptr,
        release_callback,
        lifecycle_layouts
    );
    assert(reml_is_ctor_Ok(owned_result));
    void* lifecycle_owner = reml_ctor_payload_Ok(owned_result);
    inc_ref(lifecycle_owner);
    dec_ref(owned_result);
    assert(resource_release_count == 0);

    void* close_callback = reml_closure_new(lifecycle_owner, (void*)close_during_borrow);
    void* deferred = reml_std_interop_resource_borrow_v1(
        lifecycle_owner,
        close_callback,
        lifecycle_layouts
    );
    assert(reml_is_ctor_Ok(deferred));
    assert(resource_release_count == 1);
    void* closed_value = reml_std_interop_resource_is_closed_v1(lifecycle_owner, NULL);
    assert(closed_value != NULL && reml_unbox_bool(closed_value) == 1);
    dec_ref(closed_value);

    inc_ref(lifecycle_owner);
    void* repeated_close = reml_std_interop_resource_close_v1(lifecycle_owner, NULL);
    assert_error(repeated_close, 5, "resource.close.already_closed", NULL, NULL);
    assert(resource_release_count == 1);
    dec_ref(repeated_close);
    dec_ref(deferred);
    dec_ref(close_callback);
    dec_ref(lifecycle_owner);
    dec_ref(release_callback);

    void* transfer_owner = reml_interop_resource_test_owned_i64_v1(20);
    void* transfer_target = reml_adt_new(0, NULL);
    void* transferred = reml_std_interop_resource_transfer_v1(
        transfer_owner,
        transfer_target,
        NULL
    );
    assert(reml_is_ctor_Ok(transferred));
    void* transferred_owner = reml_ctor_payload_Ok(transferred);
    void* transferred_closed =
        reml_std_interop_resource_is_closed_v1(transferred_owner, NULL);
    assert(transferred_closed != NULL && reml_unbox_bool(transferred_closed) == 1);
    dec_ref(transferred_closed);
    dec_ref(transferred);
    dec_ref(transfer_target);
    dec_ref(lifecycle_layouts);

    void* platform_library_path = reml_box_string(text(REML_FFI_TEST_LIBRARY));
    void* local_options = reml_adt_new(0, NULL);
    void* platform_opened =
        reml_std_interop_ffi_load_v1(platform_library_path, local_options);
    assert(reml_is_ctor_Ok(platform_opened));
    void* platform_library = reml_ctor_payload_Ok(platform_opened);
    assert(reml_get_type_tag(platform_library) == REML_TAG_FOREIGN_OWNER);
    assert(reml_foreign_owner_payload(platform_library) != NULL);

    void* platform_layouts = reml_raw_layout_bundle_new_v2(2);
    assert(platform_layouts != NULL);
    assert(reml_raw_layout_bundle_set_v2(
        platform_layouts,
        0,
        sizeof(double),
        _Alignof(double),
        true,
        REML_RAW_CARRIER_F64_V2
    ));
    assert(reml_raw_layout_bundle_set_v2(
        platform_layouts,
        1,
        sizeof(double),
        _Alignof(double),
        true,
        REML_RAW_CARRIER_F64_V2
    ));
    void* platform_symbol_name = reml_box_string(text("reml_ffi_test_sentinel"));
    void* platform_function_result = reml_std_interop_ffi_symbol_v1(
        platform_library,
        platform_symbol_name,
        platform_layouts
    );
    assert(reml_is_ctor_Ok(platform_function_result));
    void* platform_function = reml_ctor_payload_Ok(platform_function_result);
    assert(reml_get_type_tag(platform_function) == REML_TAG_FOREIGN_OWNER);
    void* platform_missing_symbol_name =
        reml_box_string(text("reml_ffi_definitely_missing_symbol"));
    void* platform_missing_symbol = reml_std_interop_ffi_symbol_v1(
        platform_library,
        platform_missing_symbol_name,
        platform_layouts
    );
    assert_error(
        platform_missing_symbol,
        1,
        "ffi.symbol.not_found",
        NULL,
        "reml_ffi_definitely_missing_symbol"
    );
    dec_ref(platform_missing_symbol);
    dec_ref(platform_missing_symbol_name);
    void* platform_argument = reml_box_float(5.0);
    void* platform_called =
        reml_std_interop_ffi_call_v1(platform_function, platform_argument);
    assert(reml_is_ctor_Ok(platform_called));
    assert(fabs(reml_unbox_float(reml_ctor_payload_Ok(platform_called)) - 32.0) < 0.000001);
    dec_ref(platform_called);

    inc_ref(platform_library);
    inc_ref(platform_library);
    void* platform_closed = reml_std_interop_ffi_close_v1(platform_library);
    assert(reml_is_ctor_Ok(platform_closed));
    assert(reml_ctor_payload_Ok(platform_closed) == NULL);
    void* platform_closed_twice = reml_std_interop_ffi_close_v1(platform_library);
    assert_error(
        platform_closed_twice,
        5,
        "ffi.library.already_closed",
        NULL,
        NULL
    );
    dec_ref(platform_closed_twice);
    dec_ref(platform_closed);
    assert(reml_get_type_tag(platform_library) == REML_TAG_FOREIGN_OWNER);
    void* platform_symbol_after_close = reml_std_interop_ffi_symbol_v1(
        platform_library,
        platform_symbol_name,
        platform_layouts
    );
    assert_error(
        platform_symbol_after_close,
        5,
        "ffi.library.closed",
        NULL,
        NULL
    );
    dec_ref(platform_symbol_after_close);
    dec_ref(platform_opened);

    /* The function's lease keeps the OS handle open after the public library owner is released. */
    void* platform_called_after_close =
        reml_std_interop_ffi_call_v1(platform_function, platform_argument);
    assert(reml_is_ctor_Ok(platform_called_after_close));
    assert(fabs(
        reml_unbox_float(reml_ctor_payload_Ok(platform_called_after_close)) - 32.0
    ) < 0.000001);
    dec_ref(platform_called_after_close);
    dec_ref(platform_argument);
    dec_ref(platform_function_result);
    dec_ref(platform_symbol_name);
    dec_ref(platform_layouts);
    dec_ref(local_options);
    dec_ref(platform_library_path);

    void* platform_missing_path =
        reml_box_string(text("/definitely/missing/reml-platform-ffi-library"));
    void* platform_missing_options = reml_adt_new(0, NULL);
    void* platform_missing =
        reml_std_interop_ffi_load_v1(platform_missing_path, platform_missing_options);
    assert_error(
        platform_missing,
        0,
        "ffi.library.not_found",
        "/definitely/missing/reml-platform-ffi-library",
        NULL
    );
    dec_ref(platform_missing);
    dec_ref(platform_missing_options);
    dec_ref(platform_missing_path);

    void* pointer_inner = reml_std_interop_c_dsl_double();
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(pointer_inner)->refcount,
        memory_order_relaxed
    ) == 1);
    void* pointer_type = reml_std_interop_c_dsl_ptr(pointer_inner);
    void* const_pointer_type = reml_std_interop_c_dsl_const_ptr(pointer_inner);
    assert(reml_is_ctor_tag(pointer_type, 12));
    assert(reml_is_ctor_tag(const_pointer_type, 13));
    assert(reml_adt_payload(pointer_type) == pointer_inner);
    assert(reml_adt_payload(const_pointer_type) == pointer_inner);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(pointer_inner)->refcount,
        memory_order_relaxed
    ) == 3);
    assert(reml_std_interop_c_dsl_ptr(NULL) == NULL);
    assert(reml_std_interop_c_dsl_const_ptr(NULL) == NULL);
    dec_ref(pointer_type);
    dec_ref(const_pointer_type);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(pointer_inner)->refcount,
        memory_order_relaxed
    ) == 1);
    dec_ref(pointer_inner);

    void* safe_opened = reml_std_interop_c_bind_library(text(REML_FFI_TEST_LIBRARY));
    assert(reml_is_ctor_Ok(safe_opened));
    void* safe_library = reml_ctor_payload_Ok(safe_opened);
    assert(reml_get_type_tag(safe_library) == REML_TAG_RECORD);
    reml_record_t* safe_library_record = (reml_record_t*)safe_library;
    assert(safe_library_record->field_count == 2);
    assert(reml_get_type_tag(safe_library_record->values[1]) == REML_TAG_FOREIGN_OWNER);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(safe_library_record->values[1])->refcount,
        memory_order_relaxed
    ) == 1);
    inc_ref(safe_opened);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(safe_opened)->refcount,
        memory_order_relaxed
    ) == 2);
    dec_ref(safe_opened);

    void* safe_missing =
        reml_std_interop_c_bind_library(text("/definitely/missing/reml-safe-ffi-library"));
    assert_error(
        safe_missing,
        0,
        "ffi.library.not_found",
        "/definitely/missing/reml-safe-ffi-library",
        NULL
    );

    void* opened = reml_std_interop_c_dsl_bind_library(text(REML_FFI_TEST_LIBRARY));
    assert(reml_is_ctor_Ok(opened));
    void* library = reml_ctor_payload_Ok(opened);
    reml_record_t* library_record = (reml_record_t*)library;
    assert(reml_get_type_tag(library_record->values[1]) == REML_TAG_FOREIGN_OWNER);
    uintptr_t native_handle = (uintptr_t)reml_foreign_owner_payload(library_record->values[1]);

    typedef void (*reset_fn)(void);
    typedef int64_t* (*alloc_fn)(int64_t);
    typedef int64_t (*borrow_fn)(const int64_t*);
    typedef void (*consume_fn)(int64_t*);
    typedef int64_t (*count_fn)(void);
    reset_fn ownership_reset = NULL;
    alloc_fn ownership_alloc = NULL;
    borrow_fn ownership_borrow = NULL;
    consume_fn ownership_free = NULL;
    consume_fn ownership_take = NULL;
    count_fn allocation_count = NULL;
    count_fn free_count = NULL;
    void* address = lookup_symbol(native_handle, "reml_ffi_ownership_reset");
    memcpy(&ownership_reset, &address, sizeof(ownership_reset));
    address = lookup_symbol(native_handle, "reml_ffi_ownership_alloc");
    memcpy(&ownership_alloc, &address, sizeof(ownership_alloc));
    address = lookup_symbol(native_handle, "reml_ffi_ownership_borrow");
    memcpy(&ownership_borrow, &address, sizeof(ownership_borrow));
    address = lookup_symbol(native_handle, "reml_ffi_ownership_free");
    memcpy(&ownership_free, &address, sizeof(ownership_free));
    address = lookup_symbol(native_handle, "reml_ffi_ownership_take");
    memcpy(&ownership_take, &address, sizeof(ownership_take));
    address = lookup_symbol(native_handle, "reml_ffi_ownership_allocation_count");
    memcpy(&allocation_count, &address, sizeof(allocation_count));
    address = lookup_symbol(native_handle, "reml_ffi_ownership_free_count");
    memcpy(&free_count, &address, sizeof(free_count));
    assert(ownership_reset != NULL && ownership_alloc != NULL);
    assert(ownership_borrow != NULL && ownership_free != NULL && ownership_take != NULL);
    assert(allocation_count != NULL && free_count != NULL);
    ownership_reset();
    int64_t* borrowed_pointer = ownership_alloc(41);
    assert(ownership_borrow(borrowed_pointer) == 41);
    assert(allocation_count() == 1 && free_count() == 0);
    ownership_free(borrowed_pointer);
    int64_t* transferred_pointer = ownership_alloc(42);
    ownership_take(transferred_pointer);
    assert(allocation_count() == 2 && free_count() == 2);

    void* symbol = reml_box_string(text("reml_ffi_test_sentinel"));
    void* signature = f64_to_f64_signature();
    void* bound = reml_std_interop_c_dsl_bind_fn(
        library,
        symbol,
        signature
    );
    assert(reml_is_ctor_Ok(bound));
    void* raw = reml_ctor_payload_Ok(bound);

    void* safe_bound = reml_std_interop_c_get_function_v1(
        safe_library,
        text("reml_ffi_test_sentinel"),
        signature
    );
    assert(reml_is_ctor_Ok(safe_bound));
    void* safe_raw = reml_ctor_payload_Ok(safe_bound);
    void* safe_argument = reml_box_float(5.0);
    void* safe_arguments[] = {safe_argument};
    void* safe_raw_called = reml_call(safe_raw, 1, safe_arguments);
    assert(reml_is_ctor_Ok(safe_raw_called));
    assert(fabs(reml_unbox_float(reml_ctor_payload_Ok(safe_raw_called)) - 32.0) < 0.000001);

    void* wrapper_name = reml_box_string(text("fixture.sentinel"));
    void* wrapper_null_check = reml_box_bool(0);
    void* wrapper_spec_fields[4] = {
        wrapper_name,
        wrapper_null_check,
        NULL,
        NULL,
    };
    void* wrapper_spec = reml_record_from(4, wrapper_spec_fields);
    dec_ref(wrapper_name);
    dec_ref(wrapper_null_check);
    void* wrapped_result = reml_std_interop_c_dsl_wrap_v1(raw, wrapper_spec);
    assert(reml_is_ctor_Ok(wrapped_result));
    void* wrapped = reml_ctor_payload_Ok(wrapped_result);
    assert(reml_get_type_tag(wrapped) == REML_TAG_CLOSURE);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(raw)->refcount,
        memory_order_relaxed
    ) == 2);
    void* wrapped_argument = reml_box_float(5.0);
    void* wrapped_arguments[] = {wrapped_argument};
    void* wrapped_called = reml_call(wrapped, 1, wrapped_arguments);
    assert(reml_is_ctor_Ok(wrapped_called));
    assert(fabs(reml_unbox_float(reml_ctor_payload_Ok(wrapped_called)) - 32.0) < 0.000001);

    void* empty_wrapper_name = reml_box_string(text(""));
    void* invalid_spec_fields[4] = {empty_wrapper_name, NULL, NULL, NULL};
    void* invalid_spec = reml_record_from(4, invalid_spec_fields);
    dec_ref(empty_wrapper_name);
    void* invalid_wrapper = reml_std_interop_c_dsl_wrap_v1(raw, invalid_spec);
    assert_error(invalid_wrapper, 3, "ffi.wrap.invalid_argument", NULL, NULL);

    void* missing_symbol_name = reml_box_string(text("reml_ffi_symbol_that_does_not_exist"));
    void* missing_signature = f64_to_f64_signature();
    void* missing_symbol = reml_std_interop_c_dsl_bind_fn(
        library,
        missing_symbol_name,
        missing_signature
    );
    assert_error(
        missing_symbol,
        1,
        "ffi.symbol.not_found",
        REML_FFI_TEST_LIBRARY,
        "reml_ffi_symbol_that_does_not_exist"
    );

    void* empty_parameters = reml_array_from(0, NULL);
    void* int_return = reml_std_interop_c_dsl_int();
    void* unsupported_signature = reml_std_interop_c_dsl_fn_sig(
        empty_parameters,
        int_return,
        false
    );
    void* unsupported =
        reml_std_interop_c_dsl_bind_fn(library, symbol, unsupported_signature);
    assert_error(
        unsupported,
        2,
        "ffi.bind_fn.unsupported_signature",
        NULL,
        "reml_ffi_test_sentinel"
    );

    void* missing_library =
        reml_std_interop_c_dsl_bind_library(text("/definitely/missing/reml-ffi-library"));
    assert_error(
        missing_library,
        0,
        "ffi.library.not_found",
        "/definitely/missing/reml-ffi-library",
        NULL
    );

    /* The bound closure retains the library owner, so the open Result can be released first. */
    dec_ref(opened);
    void* argument = reml_box_float(5.0);
    void* arguments[] = {argument};
    void* called = reml_call(raw, 1, arguments);
    assert(reml_is_ctor_Ok(called));
    assert(fabs(reml_unbox_float(reml_ctor_payload_Ok(called)) - 32.0) < 0.000001);

    void* serialized_args = f64_blob(5.0);
    void* safe_called = reml_std_interop_c_call_ffi_v1(raw, serialized_args);
    assert(reml_is_ctor_Ok(safe_called));
    assert(fabs(unbox_f64_blob(reml_ctor_payload_Ok(safe_called)) - 32.0) < 0.000001);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(raw)->refcount,
        memory_order_relaxed
    ) == 2);
    assert(reml_atomic_u32_load(
        &REML_GET_HEADER(serialized_args)->refcount,
        memory_order_relaxed
    ) == 1);

    void* capability_id = reml_box_string(text("c-ffi"));
    void* capability_stage = reml_box_string(text("stable"));
    void* capability_fields[2] = {capability_id, capability_stage};
    void* capability = reml_record_from(2, capability_fields);
    dec_ref(capability_id);
    dec_ref(capability_stage);
    void* guarded_called = reml_std_interop_c_call_with_capability_v1(
        capability,
        raw,
        serialized_args
    );
    assert(reml_is_ctor_Ok(guarded_called));
    assert(fabs(unbox_f64_blob(reml_ctor_payload_Ok(guarded_called)) - 32.0) < 0.000001);
    void* denied_capability_id = reml_box_string(text("ffi-denied"));
    void* denied_fields[1] = {denied_capability_id};
    void* denied_capability = reml_record_from(1, denied_fields);
    dec_ref(denied_capability_id);
    void* denied = reml_std_interop_c_call_with_capability_v1(
        denied_capability,
        raw,
        serialized_args
    );
    assert_error(denied, 3, "ffi.capability.denied", NULL, NULL);

    void* malformed_items[1] = {reml_box_i64(0)};
    void* malformed_args = reml_array_from(1, malformed_items);
    dec_ref(malformed_items[0]);
    void* malformed = reml_std_interop_c_call_ffi_v1(raw, malformed_args);
    assert_error(malformed, 3, "ffi.call.invalid_serialized_args", NULL, NULL);

    dec_ref(missing_library);
    dec_ref(invalid_wrapper);
    dec_ref(invalid_spec);
    dec_ref(wrapped_called);
    dec_ref(wrapped_argument);
    dec_ref(wrapped_result);
    dec_ref(wrapper_spec);
    dec_ref(safe_raw_called);
    dec_ref(safe_argument);
    dec_ref(safe_bound);
    dec_ref(unsupported);
    dec_ref(unsupported_signature);
    dec_ref(empty_parameters);
    dec_ref(int_return);
    dec_ref(missing_symbol);
    dec_ref(missing_symbol_name);
    dec_ref(missing_signature);
    dec_ref(called);
    dec_ref(malformed);
    dec_ref(malformed_args);
    dec_ref(denied);
    dec_ref(denied_capability);
    dec_ref(guarded_called);
    dec_ref(capability);
    dec_ref(safe_called);
    dec_ref(serialized_args);
    dec_ref(argument);
    dec_ref(bound);
    dec_ref(signature);
    dec_ref(symbol);
    dec_ref(safe_missing);
    dec_ref(safe_opened);
    return 0;
}
