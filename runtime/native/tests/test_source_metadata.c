#include "../include/reml_runtime.h"

#include <assert.h>
#include <string.h>

static void test_variant_key_identity(void) {
    const char identity[] = "First\x1f" "Same";
    const char other[] = "Second\x1f" "Same";
    void* untyped = reml_adt_new(0, NULL);
    void* left = reml_adt_new(0, NULL);
    void* right = reml_adt_new(0, NULL);
    void* distinct = reml_adt_new(0, NULL);
    void* unit_payload = reml_adt_new(0, NULL);
    reml_source_metadata_register_variant(left, identity, sizeof(identity) - 1, 0);
    reml_source_metadata_register_variant(right, identity, sizeof(identity) - 1, 0);
    reml_source_metadata_register_variant(distinct, other, sizeof(other) - 1, 0);
    reml_source_metadata_register_variant(unit_payload, identity, sizeof(identity) - 1, 1);

    reml_source_variant_t variant;
    assert(reml_source_metadata_variant(left, &variant));
    assert(variant.arity == 0 && variant.owner.length == 5 && variant.name.length == 4);
    assert(memcmp(variant.owner.data, "First", 5) == 0);
    assert(memcmp(variant.name.data, "Same", 4) == 0);
    reml_string_t constructor = {0};
    assert(reml_source_metadata_adt(left, &constructor));
    assert(constructor.length == 4 && memcmp(constructor.data, "Same", 4) == 0);
    assert(reml_collection_key_equals((uintptr_t)left, (uintptr_t)right));
    assert(!reml_collection_key_equals((uintptr_t)left, (uintptr_t)distinct));
    assert(reml_collection_key_order((uintptr_t)left, (uintptr_t)distinct) < 0);
    assert(!reml_collection_key_equals((uintptr_t)left, (uintptr_t)unit_payload));
    assert(!reml_collection_key_equals((uintptr_t)left, (uintptr_t)untyped));

    dec_ref(untyped);
    dec_ref(left);
    dec_ref(right);
    dec_ref(distinct);
    dec_ref(unit_payload);
}

int main(void) {
    int adt_value = 0;
    int record_value = 0;
    const char constructor[] = "Add";
    const char schema[] = "left\x1fright";
    reml_string_t output = {0};

    reml_source_metadata_register_adt(
        &adt_value, constructor, (int64_t)strlen(constructor));
    assert(reml_source_metadata_adt(&adt_value, &output));
    assert(output.length == 3);
    assert(memcmp(output.data, constructor, 3) == 0);
    reml_source_variant_t variant;
    assert(!reml_source_metadata_variant(&adt_value, &variant));

    reml_source_metadata_register_record(
        &record_value, schema, (int64_t)strlen(schema));
    assert(reml_source_metadata_record(&record_value, &output));
    assert(output.length == (int64_t)strlen(schema));
    assert(memcmp(output.data, schema, (size_t)output.length) == 0);

    reml_source_metadata_unregister(&adt_value);
    reml_source_metadata_unregister(&record_value);
    assert(!reml_source_metadata_adt(&adt_value, &output));
    assert(!reml_source_metadata_record(&record_value, &output));

    void* values[] = {reml_box_i64(41), reml_box_i64(42)};
    void* record = reml_record_from(2, values);
    dec_ref(values[0]);
    dec_ref(values[1]);
    assert(reml_unbox_i64(reml_record_pattern_field(record, "right", "0")) == 41);
    reml_source_metadata_register_record(record, schema, (int64_t)strlen(schema));
    assert(reml_unbox_i64(reml_record_pattern_field(record, "right", "0")) == 42);
    dec_ref(record);
    test_variant_key_identity();
    return 0;
}
