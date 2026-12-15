#include "reml_runtime.h"
#include "reml/stdlib/v3/text.h"

#include <assert.h>
#include <string.h>

static reml_string_t text(const char* value) {
    reml_string_t result = {value, (int64_t)strlen(value)};
    return result;
}

int main(void) {
#ifdef DEBUG
    size_t alloc_before = reml_debug_get_alloc_count();
    size_t free_before = reml_debug_get_free_count();
#endif
    reml_string_t hello = text("hello");
    reml_string_t world = text(" world");
    assert(reml_std_text_len(hello) == 5);
    assert(reml_std_text_byte_len(hello) == 5);
    assert(reml_std_text_display_width(hello) == 5);
    assert(reml_std_text_starts_with(hello, text("he")));

    reml_string_t joined = reml_std_text_append(hello, world);
    assert(joined.length == 11);
    assert(memcmp(joined.data, "hello world", 11) == 0);

    reml_string_t slice = reml_std_text_slice(joined, 6, 11);
    assert(slice.length == 5);
    assert(memcmp(slice.data, "world", 5) == 0);
    reml_string_t suffix = reml_std_text_slice_from(joined, 6);
    assert(suffix.length == 5);
    assert(memcmp(suffix.data, "world", 5) == 0);

    reml_string_t empty = reml_std_text_empty();
    assert(empty.length == 0);

    void* builder = reml_std_text_builder();
    assert(builder != NULL);
    assert(reml_get_type_tag(builder) == REML_TAG_FOREIGN_OWNER);
    assert(reml_std_text_push_str(builder, text("hello")) == builder);
    reml_string_t built = reml_std_text_finish(builder);
    assert(built.length == 5);
    assert(memcmp(built.data, "hello", 5) == 0);
    void* boxed_built = reml_box_string(built);
    dec_ref(boxed_built);
    assert(reml_std_text_push_str(builder, text("ignored")) == NULL);
    assert(reml_std_text_finish(builder).length == 0);
    dec_ref(builder);

    void* literal = reml_box_string(text("world"));
    void* pattern = reml_adt_new(0, literal);
    dec_ref(literal);
    void* found = reml_std_text_find(joined, pattern);
    assert(found != NULL);
    assert(reml_unbox_i64(found) == 6);
    dec_ref(found);
    assert(reml_std_text_find(hello, pattern) == NULL);
    dec_ref(pattern);
    assert(reml_std_text_find(hello, NULL) == NULL);

    void* typed_residual_payload = reml_box_string(text("world"));
    void* typed_residual_pattern = reml_adt_new(1, typed_residual_payload);
    dec_ref(typed_residual_payload);
    assert(reml_std_text_find(joined, typed_residual_pattern) == NULL);
    dec_ref(typed_residual_pattern);

    void* unknown_payload = reml_box_string(text("world"));
    void* unknown_pattern = reml_adt_new(2, unknown_payload);
    dec_ref(unknown_payload);
    assert(reml_std_text_find(joined, unknown_pattern) == NULL);
    dec_ref(unknown_pattern);

    void* mismatched_payload = reml_box_i64(6);
    void* mismatched_pattern = reml_adt_new(0, mismatched_payload);
    dec_ref(mismatched_payload);
    assert(reml_std_text_find(joined, mismatched_pattern) == NULL);
    dec_ref(mismatched_pattern);

    dec_ref(reml_box_string(joined));
    dec_ref(reml_box_string(slice));
    dec_ref(reml_box_string(suffix));
#ifdef DEBUG
    assert(reml_debug_get_alloc_count() - alloc_before ==
           reml_debug_get_free_count() - free_before);
#endif
    return 0;
}
