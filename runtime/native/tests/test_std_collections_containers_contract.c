#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdint.h>
#include <stdlib.h>

static int buffer_payload_release_count = 0;

static void release_buffer_payload(void* payload) {
    buffer_payload_release_count += 1;
    free(payload);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif
    void* canonical_empty_map = reml_std_collections_map_empty();
    void* compatibility_empty_map = reml_std_collections_map_empty_map();
    assert(canonical_empty_map != compatibility_empty_map);
    assert(reml_get_type_tag(canonical_empty_map) == REML_TAG_MAP);
    assert(reml_get_type_tag(compatibility_empty_map) == REML_TAG_MAP);

    void* canonical_empty_set = reml_std_collections_set_empty();
    void* compatibility_empty_set = reml_std_collections_set_empty_set();
    assert(canonical_empty_set != compatibility_empty_set);
    assert(reml_get_type_tag(canonical_empty_set) == REML_TAG_SET);
    assert(reml_get_type_tag(compatibility_empty_set) == REML_TAG_SET);

    void* map_key = reml_box_i64(11);
    void* map_value = reml_box_i64(22);
    void* map = reml_std_collections_map_insert(NULL, map_key, map_value);
    assert(map != NULL);
    assert(reml_std_collections_map_contains_key(map, map_key));
    dec_ref(map_key);
    dec_ref(map_value);

    void* set = reml_std_collections_set_empty_set();
    void* set_value = reml_box_i64(31);
    void* next_set = reml_std_collections_set_insert(set, set_value);
    dec_ref(set);
    set = next_set;
    assert(reml_std_collections_set_contains(set, set_value));
    assert(reml_std_collections_set_len(set) == 1);
    dec_ref(set_value);

    void* result = reml_buffer_with_capacity_checked_v1(0);
    assert(reml_is_ctor_Ok(result));
    void* root = reml_adt_payload(result);
    void* shared = reml_buffer_share_checked_v1(root);
    for (int64_t index = 0; index < 7; index += 1) {
        int64_t* payload = (int64_t*)malloc(sizeof(*payload));
        assert(payload != NULL);
        *payload = index + 41;
        void* value = reml_foreign_owner_new(payload, (void*)release_buffer_payload);
        reml_buffer_push_checked_v1(index < 6 ? shared : root, value);
    }
    assert(reml_buffer_len_checked_v1(root) == 7);
    assert(reml_buffer_len_checked_v1(shared) == 7);
    assert(buffer_payload_release_count == 0);

    void* table = reml_table_new_checked_v2();
    void* table_alias = reml_table_share_checked_v2(table);
    reml_table_insert_checked_v2(table_alias, reml_box_i64(51), reml_box_i64(61));
    void* table_snapshot = reml_table_freeze_checked_v2(table);
    dec_ref(table_alias);
    reml_map_t* frozen = (reml_map_t*)table_snapshot;
    assert(frozen != NULL && frozen->head != NULL);
    assert(reml_unbox_i64((void*)frozen->head->value) == 61);
    dec_ref(table_snapshot);

    reml_std_collections_native_map_dispose(map);
    reml_std_collections_native_map_dispose(canonical_empty_map);
    reml_std_collections_native_map_dispose(compatibility_empty_map);
    reml_std_collections_native_set_dispose(set);
    reml_std_collections_native_set_dispose(canonical_empty_set);
    reml_std_collections_native_set_dispose(compatibility_empty_set);
    dec_ref(result);
    assert(reml_buffer_len_checked_v1(shared) == 7);
    assert(buffer_payload_release_count == 0);
    dec_ref(shared);
    assert(buffer_payload_release_count == 7);
    dec_ref(table);
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
