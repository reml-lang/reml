#include "reml_runtime.h"

#include <assert.h>
#include <stdio.h>
#include <string.h>

extern void* reml_interop_resource_test_owned_i64_v1(int64_t value);
extern int64_t resource_borrow_ok(void* owner);
extern int64_t resource_borrow_error(void* owner);
extern int64_t resource_recover_transfer(void* owner);
extern int64_t resource_borrow_panic(void* owner);
extern int64_t resource_close_panic(void* owner);
extern int64_t resource_register_and_close(void* raw, void* release);
extern int64_t resource_outlives_result(void* raw, void* release);

static FILE* file;
static unsigned releases;

static void keep_file(void* value) {
    (void)value;
}

static void* release_file(void* env, int64_t argc, void** argv) {
    assert(argc == 1 && argv[0] != NULL && releases == 0);
    assert(reml_field_access(argv[0], "0") == env);
    assert(reml_foreign_owner_payload(env) == file);
    assert(fclose(file) == 0);
    file = NULL;
    ++releases;
    return NULL;
}

static void* panic_on_release(void* env, int64_t argc, void** argv) {
    release_file(env, argc, argv);
    static const char message[] = "public resource release panicked";
    reml_panic_raise(message, sizeof(message) - 1);
    return NULL;
}

static void* file_descriptor(void) {
    file = tmpfile();
    assert(file != NULL && fputs("FFI資源", file) >= 0);
    void* pointer = reml_foreign_owner_new(file, (void*)keep_file);
    void* fields[] = {pointer, NULL, NULL};
    void* descriptor = reml_record_from(3, fields);
    dec_ref(pointer);
    return descriptor;
}

int main(int argc, char** argv) {
    assert(argc == 2);
    char stack_base;
    reml_effect_stack_set_stack_base(&stack_base);
    bool outlives = strcmp(argv[1], "outlives-result") == 0;
    if (outlives || strcmp(argv[1], "register") == 0) {
        void* raw = file_descriptor();
        void* release = reml_closure_new(reml_field_access(raw, "0"), (void*)release_file);
        int64_t result = outlives ? resource_outlives_result(raw, release)
                                  : resource_register_and_close(raw, release);
        assert(result == 42);
        assert(releases == 1 && file == NULL);
        dec_ref(raw);
        dec_ref(release);
        return 42;
    }
    if (strcmp(argv[1], "close-panic") == 0) {
        void* raw = file_descriptor();
        void* release = reml_closure_new(reml_field_access(raw, "0"), (void*)panic_on_release);
        void* layouts = reml_raw_layout_bundle_new_v2(1);
        assert(reml_raw_layout_bundle_set_v2(layouts, 0, sizeof(int64_t), _Alignof(int64_t),
                                             true, REML_RAW_CARRIER_I64_V2));
        void* registered = reml_std_interop_resource_owned_v1(raw, release, layouts);
        assert(reml_is_ctor_Ok(registered));
        void* owner = reml_ctor_payload_Ok(registered);
        inc_ref(owner);
        assert(resource_close_panic(owner) == 0);
        assert(releases == 1 && file == NULL && reml_panic_generation() == 1);
        dec_ref(registered);
        dec_ref(release);
        dec_ref(layouts);
        reml_panic_finish();
        return 40;
    }
    void* owner = reml_interop_resource_test_owned_i64_v1(42);
    assert(owner != NULL);
    if (strcmp(argv[1], "transfer") == 0) {
        return (int)resource_recover_transfer(owner);
    }
    if (strcmp(argv[1], "borrow-panic") == 0) {
        assert(resource_borrow_panic(owner) == 0);
        assert(reml_panic_generation() == 1);
        dec_ref(owner);
        reml_panic_finish();
        return 40;
    }
    int64_t result = strcmp(argv[1], "borrow-ok") == 0 ? resource_borrow_ok(owner)
                                                     : resource_borrow_error(owner);
    dec_ref(owner);
    return (int)result;
}
