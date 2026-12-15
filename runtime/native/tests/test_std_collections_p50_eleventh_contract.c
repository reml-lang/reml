#include "reml_runtime.h"
#include "reml/stdlib/v3/collections.h"

#include <assert.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include <unistd.h>

static void* int_list(const int64_t* values, size_t len) {
    void* list = reml_std_collections_list_empty();
    for (size_t index = 0; index < len; index += 1) {
        void* value = reml_box_i64(values[index]);
        void* next = reml_std_collections_list_push_back(list, value);
        dec_ref(list);
        dec_ref(value);
        list = next;
    }
    return list;
}

static void assert_boxed_string(void* value, const char* expected) {
    reml_string_t actual = reml_unbox_string(value);
    size_t expected_len = strlen(expected);
    assert(actual.length == (int64_t)expected_len);
    assert(memcmp(actual.data, expected, expected_len) == 0);
}

int main(void) {
#ifdef DEBUG
    size_t allocations_before = reml_debug_get_alloc_count();
    size_t frees_before = reml_debug_get_free_count();
#endif

    void* table = reml_table_new_checked_v2();
    reml_table_insert_checked_v2(table, reml_box_i64(1), reml_box_i64(20));
    void* map = reml_table_freeze_checked_v2(table);
    dec_ref(table);
    reml_map_t* map_handle = (reml_map_t*)map;
    assert(map_handle->head != NULL);
    assert(map_handle->head->next == NULL);
    assert(reml_unbox_i64((void*)map_handle->head->key) == 1);
    assert(reml_unbox_i64((void*)map_handle->head->value) == 20);
    dec_ref(map);

    char csv_path[160];
    int path_len = snprintf(
        csv_path,
        sizeof(csv_path),
        "/tmp/reml-p50-collections-table-%ld.csv",
        (long)getpid()
    );
    assert(path_len > 0 && (size_t)path_len < sizeof(csv_path));
    FILE* csv = fopen(csv_path, "wb");
    assert(csv != NULL);
    assert(fputs("alpha,1\nbeta,2\n", csv) >= 0);
    assert(fclose(csv) == 0);

    void* boxed_path = reml_box_string((reml_string_t){csv_path, path_len});
    void* loaded = reml_std_collections_table_load_csv_v2(boxed_path);
    dec_ref(boxed_path);
    assert(reml_is_ctor_Ok(loaded));
    void* loaded_table = reml_adt_payload(loaded);
    inc_ref(loaded_table);
    dec_ref(loaded);

    void* loaded_map = reml_table_freeze_checked_v2(loaded_table);
    dec_ref(loaded_table);
    reml_map_t* loaded_map_handle = (reml_map_t*)loaded_map;
    assert(loaded_map_handle->head != NULL);
    assert_boxed_string((void*)loaded_map_handle->head->key, "alpha");
    assert_boxed_string((void*)loaded_map_handle->head->value, "1");
    assert(loaded_map_handle->head->next != NULL);
    assert_boxed_string((void*)loaded_map_handle->head->next->key, "beta");
    assert_boxed_string((void*)loaded_map_handle->head->next->value, "2");
    dec_ref(loaded_map);

    assert(remove(csv_path) == 0);
    boxed_path = reml_box_string((reml_string_t){csv_path, path_len});
    void* missing = reml_std_collections_table_load_csv_v2(boxed_path);
    dec_ref(boxed_path);
    assert(reml_is_ctor_Err(missing));
    assert(reml_adt_payload(missing) != NULL);
    dec_ref(missing);

    const int64_t values[] = {3, 1, 2};
    void* list = int_list(values, 3);
    void* iter = reml_std_collections_list_iter(list);
    void* collected = reml_buffer_from_iter_checked_v1(iter);
    dec_ref(iter);
    dec_ref(list);
    assert(reml_is_ctor_Ok(collected));
    void* buffer = reml_adt_payload(collected);
    assert(reml_buffer_len_checked_v1(buffer) == 3);
    for (int64_t index = 0; index < 3; index += 1) {
        void* value = reml_buffer_get_checked_v1(buffer, index);
        assert(reml_unbox_i64(value) == values[index]);
        dec_ref(value);
    }
    dec_ref(collected);

#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - allocations_before ==
           reml_debug_get_free_count() - frees_before);
#endif
    return 0;
}
