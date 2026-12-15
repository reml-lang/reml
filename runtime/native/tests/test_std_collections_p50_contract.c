#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>
#include <stdlib.h>

extern void* reml_std_collections_iter_collect_callbacks(
    void* iter,
    void* builder,
    int64_t limit,
    void* push,
    void* finish);

static int predicate_mode = 0;
static int predicate_calls = 0;
static int collect_push_calls = 0;
static int collect_fail_at = -1;
static int builder_release_calls = 0;

static void release_builder_payload(void* payload) {
    builder_release_calls += 1;
    free(payload);
}

static void* new_builder(void) {
    int64_t* payload = (int64_t*)malloc(sizeof(*payload));
    assert(payload != NULL);
    *payload = 0;
    return reml_foreign_owner_new(payload, (void*)release_builder_payload);
}

static void* predicate_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    assert(argc == 1);
    int64_t value = reml_unbox_i64(argv[0]);
    predicate_calls += 1;
    bool matched = false;
    if (predicate_mode == 0) matched = value < 3;
    if (predicate_mode == 1) matched = value == 2;
    if (predicate_mode == 2) matched = value == 3;
    return reml_box_bool(matched ? 1 : 0);
}

static void* collect_error(void) {
    void* kind = reml_adt_new(7, NULL);
    void* audit_fields[4] = {NULL, NULL, NULL, NULL};
    void* audit = reml_record_from(4, audit_fields);
    void* fields[6] = {kind, NULL, NULL, audit, NULL, NULL};
    void* error = reml_record_from(6, fields);
    dec_ref(kind);
    dec_ref(audit);
    return reml_result_err_payload(error);
}

static void* collect_push_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 2);
    int call = collect_push_calls++;
    if (call == collect_fail_at) return collect_error();
    return reml_result_ok_payload(NULL);
}

static void* collect_finish_callback(void* env, int64_t argc, void** argv) {
    (void)env;
    (void)argv;
    assert(argc == 1);
    void* value = reml_box_i64(collect_push_calls);
    void* audit_fields[4] = {NULL, NULL, NULL, NULL};
    void* audit = reml_record_from(4, audit_fields);
    void* fields[2] = {value, audit};
    void* outcome = reml_record_from(2, fields);
    dec_ref(value);
    dec_ref(audit);
    return outcome;
}

static void assert_collect_kind(void* result, int32_t expected_tag) {
    assert(reml_is_ctor_Err(result));
    void* error = reml_adt_payload(result);
    reml_record_t* record = (reml_record_t*)error;
    assert(record->field_count == 6);
    assert(reml_is_ctor_tag(record->values[0], expected_tag));
}

static void assert_bounds_kind(void* result, int32_t expected_tag) {
    assert(reml_is_ctor_Err(result));
    void* error = reml_adt_payload(result);
    reml_record_t* record = (reml_record_t*)error;
    assert(record->field_count == 4);
    assert(reml_is_ctor_tag(record->values[0], expected_tag));
}

static void* collect_outcome_value(void* result) {
    assert(reml_is_ctor_Ok(result));
    reml_record_t* outcome = (reml_record_t*)reml_adt_payload(result);
    assert(outcome->field_count == 2);
    return outcome->values[0];
}

static void* pair_list(bool duplicate_key) {
    void* list = NULL;
    for (int64_t index = 0; index < 2; index += 1) {
        void* key = reml_box_i64(duplicate_key ? 1 : index + 1);
        void* value = reml_box_i64((index + 1) * 10);
        void* fields[2] = {key, value};
        void* pair = reml_tuple_from(2, fields);
        void* next = List_u002Epush_back(list, pair);
        dec_ref(list);
        dec_ref(pair);
        dec_ref(key);
        dec_ref(value);
        list = next;
    }
    return list;
}

static void assert_duplicate_key(void* result) {
    assert_collect_kind(result, 2);
    reml_record_t* error = (reml_record_t*)reml_adt_payload(result);
    assert(reml_unbox_i64(error->values[4]) == 1);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif
    void* list = List_u002Erange(1, 5);
    void* predicate = reml_closure_new(NULL, (void*)predicate_callback);

    predicate_mode = 0;
    predicate_calls = 0;
    void* iter = reml_std_collections_list_iter(list);
    assert(!reml_std_collections_iter_all(iter, predicate));
    assert(predicate_calls == 3);
    dec_ref(iter);

    predicate_mode = 1;
    predicate_calls = 0;
    iter = reml_std_collections_list_iter(list);
    assert(reml_std_collections_iter_any(iter, predicate));
    assert(predicate_calls == 2);
    dec_ref(iter);

    predicate_mode = 2;
    predicate_calls = 0;
    iter = reml_std_collections_list_iter(list);
    void* found = reml_std_collections_iter_find(iter, predicate);
    assert(reml_unbox_i64(found) == 3);
    assert(predicate_calls == 3);
    dec_ref(found);
    dec_ref(iter);

    iter = reml_std_collections_list_iter(list);
    void* chunks = reml_std_collections_iter_chunks(iter, 2);
    assert(reml_is_ctor_Ok(chunks));
    dec_ref(chunks);
    dec_ref(iter);
    iter = reml_std_collections_list_iter(list);
    chunks = reml_std_collections_iter_chunks(iter, 0);
    assert_collect_kind(chunks, 1);
    dec_ref(chunks);
    dec_ref(iter);

    iter = reml_std_collections_list_iter(list);
    void* windows = reml_std_collections_iter_windows(iter, 3);
    assert(reml_is_ctor_Ok(windows));
    dec_ref(windows);
    dec_ref(iter);
    iter = reml_std_collections_list_iter(list);
    windows = reml_std_collections_iter_windows(iter, -1);
    assert_collect_kind(windows, 1);
    dec_ref(windows);
    dec_ref(iter);

    iter = reml_std_collections_list_iter(list);
    void* converted = reml_std_collections_list_from_iter(iter);
    assert(reml_is_ctor_Ok(converted));
    dec_ref(converted);
    dec_ref(iter);

    void* inserted_value = reml_box_i64(9);
    void* inserted = reml_std_collections_list_insert(list, 2, inserted_value);
    assert(reml_is_ctor_Ok(inserted));
    assert(std_u002Ecollections_u002Elist_u002Elength(
               reml_adt_payload(inserted)) == 5);
    assert(std_u002Ecollections_u002Elist_u002Elength(list) == 4);
    dec_ref(inserted);
    dec_ref(inserted_value);
    inserted_value = reml_box_i64(9);
    inserted = reml_std_collections_list_insert(list, -1, inserted_value);
    assert_bounds_kind(inserted, 0);
    dec_ref(inserted);
    inserted = reml_std_collections_list_insert(list, 5, inserted_value);
    assert_bounds_kind(inserted, 1);
    dec_ref(inserted);
    dec_ref(inserted_value);

    void* push = reml_closure_new(NULL, (void*)collect_push_callback);
    void* finish = reml_closure_new(NULL, (void*)collect_finish_callback);

    collect_push_calls = 0;
    collect_fail_at = -1;
    builder_release_calls = 0;
    iter = reml_std_collections_list_iter(list);
    void* collected = reml_std_collections_iter_collect_callbacks(
        iter, new_builder(), 4, push, finish);
    assert(reml_is_ctor_Ok(collected));
    assert(collect_push_calls == 4);
    assert(builder_release_calls == 1);
    dec_ref(collected);
    dec_ref(iter);

    collect_push_calls = 0;
    iter = reml_std_collections_list_iter(list);
    void* limited = reml_std_collections_iter_collect_callbacks(
        iter, new_builder(), 2, push, finish);
    assert_collect_kind(limited, 1);
    assert(collect_push_calls == 2);
    assert(builder_release_calls == 2);
    dec_ref(limited);
    dec_ref(iter);

    collect_push_calls = 0;
    collect_fail_at = 1;
    iter = reml_std_collections_list_iter(list);
    void* rejected = reml_std_collections_iter_collect_callbacks(
        iter, new_builder(), 4, push, finish);
    assert_collect_kind(rejected, 7);
    assert(collect_push_calls == 2);
    assert(builder_release_calls == 3);
    dec_ref(rejected);
    dec_ref(iter);

    collect_push_calls = 0;
    collect_fail_at = -1;
    iter = reml_std_collections_list_iter(list);
    void* negative_limit = reml_std_collections_iter_collect_callbacks(
        iter, new_builder(), -1, push, finish);
    assert_collect_kind(negative_limit, 1);
    assert(collect_push_calls == 0);
    assert(builder_release_calls == 4);
    dec_ref(negative_limit);
    dec_ref(iter);

    iter = reml_std_collections_list_iter(list);
    void* compatibility = reml_std_collections_iter_collect_list(iter);
    assert(reml_is_ctor_Ok(compatibility));
    reml_record_t* compatibility_outcome =
        (reml_record_t*)reml_adt_payload(compatibility);
    assert(compatibility_outcome->field_count == 2);
    assert(std_u002Ecollections_u002Elist_u002Elength(
               compatibility_outcome->values[0]) == 4);
    dec_ref(compatibility);
    dec_ref(iter);

    iter = reml_std_collections_list_iter(list);
    void* buffer = reml_std_collections_iter_collect_buffer_v1(iter);
    assert(reml_buffer_len_checked_v1(collect_outcome_value(buffer)) == 4);
    dec_ref(buffer);
    dec_ref(iter);

    iter = reml_std_collections_list_iter(list);
    void* set = reml_std_collections_iter_collect_set(iter);
    reml_set_t* set_value = (reml_set_t*)collect_outcome_value(set);
    assert(reml_get_type_tag(set_value) == REML_TAG_SET);
    assert(set_value->len == 4);
    dec_ref(set);
    dec_ref(iter);

    void* pairs = pair_list(false);
    iter = reml_std_collections_list_iter(pairs);
    void* map = reml_std_collections_iter_collect_map(iter);
    assert(reml_get_type_tag(collect_outcome_value(map)) == REML_TAG_MAP);
    dec_ref(map);
    dec_ref(iter);
    iter = reml_std_collections_list_iter(pairs);
    void* table = reml_std_collections_iter_collect_table_v2(iter);
    assert(reml_get_type_tag(collect_outcome_value(table)) == REML_TAG_FOREIGN_OWNER);
    dec_ref(table);
    dec_ref(iter);
    dec_ref(pairs);

    void* duplicates = pair_list(true);
    iter = reml_std_collections_list_iter(duplicates);
    void* duplicate_map = reml_std_collections_iter_collect_map(iter);
    assert_duplicate_key(duplicate_map);
    dec_ref(duplicate_map);
    dec_ref(iter);
    iter = reml_std_collections_list_iter(duplicates);
    void* duplicate_table = reml_std_collections_iter_collect_table_v2(iter);
    assert_duplicate_key(duplicate_table);
    dec_ref(duplicate_table);
    dec_ref(iter);
    dec_ref(duplicates);

    dec_ref(push);
    dec_ref(finish);
    dec_ref(predicate);
    dec_ref(list);
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
