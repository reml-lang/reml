#include "../include/reml_runtime.h"

#include <assert.h>
#include <stdint.h>

/* Satisfies the standalone native test linker. The strong Rust provider is outside this test's scope. */
int reml_std_concurrency_task_scope_finish_registered(
    int64_t scope_id, int cancelled, void** error_out
) {
    (void)scope_id;
    (void)cancelled;
    (void)error_out;
    return 0;
}

static void* layout_callback(void* env, int64_t argc, void** argv, void* layouts) {
    assert(argc == 1);
    reml_raw_type_layout_v2_t layout = {0};
    assert(reml_raw_layout_bundle_get_v2(layouts, 0, &layout));
    return reml_box_i64(reml_unbox_i64(env) + reml_unbox_i64(argv[0]) + (int64_t)layout.size);
}

static void* legacy_callback(void* env, int64_t argc, void** argv) {
    assert(argc == 1);
    return reml_box_i64(reml_unbox_i64(env) + reml_unbox_i64(argv[0]));
}

static void test_layout_closure_calls(void* integer_layouts, void* boolean_layouts) {
    void* base = reml_box_i64(32);
    void* ordinary = reml_closure_new(base, (void*)legacy_callback);
    void* polymorphic = reml_closure_new_with_layouts_v1(base, (void*)layout_callback);
    dec_ref(base);
    void* input = reml_box_i64(2);
    void* args[] = {input};
    void* first = reml_call_with_layouts_v1(polymorphic, 1, args, integer_layouts);
    void* second = reml_call_with_layouts_propagating_v1(polymorphic, 1, args, boolean_layouts);
    void* legacy = reml_call_with_layouts_v1(ordinary, 1, args, integer_layouts);
    void* legacy_without_layouts = reml_call(ordinary, 1, args);
    assert(reml_unbox_i64(first) == 42);
    assert(reml_unbox_i64(second) == 35);
    assert(reml_unbox_i64(legacy) == 34);
    assert(reml_unbox_i64(legacy_without_layouts) == 34);
    void* bound_ordinary = reml_closure_bind_creator_layouts_v1(ordinary, integer_layouts);
    assert(bound_ordinary == ordinary);
    dec_ref(ordinary);
    void* bound_legacy = reml_call(bound_ordinary, 1, args);
    assert(reml_unbox_i64(bound_legacy) == 34);
    dec_ref(bound_legacy);
    dec_ref(bound_ordinary);
    dec_ref(legacy_without_layouts);
    dec_ref(legacy);
    dec_ref(second);
    dec_ref(first);
    dec_ref(input);
    dec_ref(polymorphic);
}

static void* mixed_layout_callback(void* env, int64_t argc, void** argv, void* layouts) {
    (void)argv;
    assert(argc == 0);
    reml_raw_type_layout_v2_t fixed, selected;
    assert(reml_raw_layout_bundle_get_v2(layouts, 0, &fixed));
    assert(reml_raw_layout_bundle_get_v2(layouts, 1, &selected));
    return reml_box_i64(reml_unbox_i64(env) + fixed.size + selected.size);
}

static void test_closure_creator_layouts(void) {
    void* creator = reml_raw_layout_bundle_new_v2(2);
    void* first = reml_raw_layout_bundle_new_v2(2);
    void* second = reml_raw_layout_bundle_new_v2(2);
    assert(creator && first && second);
    assert(reml_raw_layout_bundle_set_v2(creator, 0, 8, 8, true, REML_RAW_CARRIER_I64_V2));
    assert(reml_raw_layout_bundle_set_v2(first, 1, 8, 8, true, REML_RAW_CARRIER_I64_V2));
    assert(reml_raw_layout_bundle_set_v2(second, 1, 1, 1, false, REML_RAW_CARRIER_BOOL_V2));
    assert(reml_raw_layout_bundle_resolve_v2(creator, NULL) == NULL);
    assert(reml_raw_layout_bundle_resolve_v2(creator, creator) == NULL);
    void* base = reml_box_i64(26);
    void* closure = reml_closure_new_with_creator_layouts_v1(
        base, (void*)mixed_layout_callback, creator);
    dec_ref(base);
    dec_ref(creator);
    void* both_integers = reml_call_with_layouts_v1(closure, 0, NULL, first);
    void* second_boolean = reml_call_with_layouts_propagating_v1(closure, 0, NULL, second);
    assert(reml_unbox_i64(both_integers) == 42);
    assert(reml_unbox_i64(second_boolean) == 35);
    void* bound = reml_closure_bind_creator_layouts_v1(closure, first);
    dec_ref(both_integers);
    dec_ref(second_boolean);
    dec_ref(closure);
    dec_ref(first);
    dec_ref(second);
    void* bound_result = reml_call(bound, 0, NULL);
    assert(reml_unbox_i64(bound_result) == 42);
    dec_ref(bound_result);
    dec_ref(bound);

    void* fixed = reml_raw_layout_bundle_new_v2(2);
    assert(reml_raw_layout_bundle_set_v2(fixed, 0, 8, 8, true, REML_RAW_CARRIER_I64_V2));
    assert(reml_raw_layout_bundle_set_v2(fixed, 1, 8, 8, true, REML_RAW_CARRIER_I64_V2));
    base = reml_box_i64(26);
    closure = reml_closure_new_with_creator_layouts_v1(base, (void*)mixed_layout_callback, fixed);
    dec_ref(base);
    dec_ref(fixed);
    void* result = reml_call(closure, 0, NULL);
    assert(reml_unbox_i64(result) == 42);
    dec_ref(result);
    dec_ref(closure);
}

int main(void) {
    assert(sizeof(reml_raw_type_layout_v1_t) == 32);
    assert(offsetof(reml_raw_type_layout_v1_t, schema_version) == 0);
    assert(offsetof(reml_raw_type_layout_v1_t, size) == 8);
    assert(offsetof(reml_raw_type_layout_v1_t, align) == 16);
    assert(offsetof(reml_raw_type_layout_v1_t, copyable) == 24);
    assert(sizeof(reml_raw_type_layout_v2_t) == 32);
    assert(offsetof(reml_raw_type_layout_v2_t, carrier_kind) == 25);
    assert(sizeof(reml_raw_pointer_token_v1_t) == 32);
    assert(offsetof(reml_raw_pointer_token_v1_t, schema_version) == 0);
    assert(offsetof(reml_raw_pointer_token_v1_t, address) == 8);
    assert(offsetof(reml_raw_pointer_token_v1_t, allocation_id) == 16);
    assert(offsetof(reml_raw_pointer_token_v1_t, generation) == 24);
    void* bundle = reml_raw_layout_bundle_new_v1(2);
    assert(bundle != NULL);
    assert(reml_raw_layout_bundle_set_v1(bundle, 0, 8, 8, true));
    assert(reml_raw_layout_bundle_set_v1(bundle, 1, 4, 4, false));
    assert(!reml_raw_layout_bundle_set_v1(bundle, 2, 1, 1, true));
    assert(!reml_raw_layout_bundle_set_v1(bundle, 1, 4, 3, false));

    reml_raw_type_layout_v1_t first = {0};
    reml_raw_type_layout_v1_t second = {0};
    assert(reml_raw_layout_bundle_get_v1(bundle, 0, &first));
    assert(reml_raw_layout_bundle_get_v1(bundle, 1, &second));
    assert(first.schema_version == REML_RAW_TYPE_LAYOUT_SCHEMA_V1);
    assert(first.size == 8 && first.align == 8 && first.copyable == 1);
    assert(second.size == 4 && second.align == 4 && second.copyable == 0);

    void* bundle_v2 = reml_raw_layout_bundle_new_v2(2);
    assert(bundle_v2 != NULL);
    assert(reml_raw_layout_bundle_set_v2(
        bundle_v2, 0, 8, 8, true, REML_RAW_CARRIER_I64_V2));
    assert(reml_raw_layout_bundle_set_v2(
        bundle_v2, 1, sizeof(void*), _Alignof(void*), true, REML_RAW_CARRIER_HANDLE_V2));
    assert(!reml_raw_layout_bundle_set_v2(
        bundle_v2, 0, 8, 8, true, REML_RAW_CARRIER_UNSUPPORTED_V2));
    reml_raw_type_layout_v2_t layout_v2 = {0};
    assert(reml_raw_layout_bundle_get_v2(bundle_v2, 1, &layout_v2));
    assert(layout_v2.schema_version == REML_RAW_TYPE_LAYOUT_SCHEMA_V2);
    assert(layout_v2.size == sizeof(void*) && layout_v2.align == _Alignof(void*));
    assert(layout_v2.copyable == 1 && layout_v2.carrier_kind == REML_RAW_CARRIER_HANDLE_V2);
    assert(!reml_raw_layout_bundle_get_v1(bundle_v2, 0, &first));
    assert(!reml_raw_layout_bundle_get_v2(bundle, 0, &layout_v2));

    void* forwarded = reml_raw_layout_bundle_new_v2(1);
    assert(forwarded != NULL);
    assert(reml_raw_layout_bundle_set_v2(bundle_v2, 1, 1, 1, false, REML_RAW_CARRIER_BOOL_V2));
    assert(reml_raw_layout_bundle_copy_v2(forwarded, 0, bundle_v2, 1));
    assert(!reml_raw_layout_bundle_copy_v2(forwarded, 0, bundle, 0));
    assert(!reml_raw_layout_bundle_copy_v2(forwarded, 0, bundle_v2, 2));
    assert(!reml_raw_layout_bundle_copy_v2(forwarded, 1, bundle_v2, 1));
    assert(reml_raw_layout_bundle_get_v2(forwarded, 0, &layout_v2));
    assert(layout_v2.size == 1 && layout_v2.align == 1 && layout_v2.copyable == 0);
    assert(layout_v2.carrier_kind == REML_RAW_CARRIER_BOOL_V2);
    test_layout_closure_calls(bundle_v2, forwarded);
    test_closure_creator_layouts();
    dec_ref(forwarded);

    void* closure = reml_closure_new(bundle, NULL);
    assert(closure != NULL);
    dec_ref(bundle);
    assert(reml_closure_env(closure) != NULL);
    dec_ref(closure);
    dec_ref(bundle_v2);
    return 0;
}
