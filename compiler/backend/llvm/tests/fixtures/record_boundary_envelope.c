#include "reml_runtime.h"
#include <assert.h>
#include <stdio.h>

/* Exercise the LLVM-generated conversions in both directions with native carriers. */
extern void* envelope_forward(void*);
extern void* envelope_backward(void*);
extern void* mixed_forward(void*);
extern void* mixed_backward(void*);
extern void* list_forward(void*);
extern void* list_backward(void*);
extern void* reml_std_io_reader_open(reml_string_t);

static void verify_record(int tag, bool legacy) {
    void* fields[6] = {NULL};
    int size = tag == 0 ? 4 : legacy ? 5 : 6;
    if (tag == 0) {
        fields[0] = reml_box_i64(16384);
        fields[1] = reml_adt_new(1, NULL);
        fields[2] = reml_adt_new(0, NULL);
    } else {
        fields[0] = reml_adt_new(0, NULL);
        fields[1] = reml_box_string((reml_string_t){"message", 7});
        fields[2] = reml_box_string((reml_string_t){"path", 4});
        fields[3] = reml_box_string((reml_string_t){"operation", 9});
        fields[4] = reml_box_string((reml_string_t){"capability", 10});
        if (!legacy) {
            void* detail[] = {
                reml_box_string((reml_string_t){"abc", 3}),
                reml_box_i64(5),
            };
            fields[5] = reml_record_from(2, detail);
            dec_ref(detail[0]);
            dec_ref(detail[1]);
        }
    }
    void* native = reml_record_from(size, fields);
    for (int i = 0; i < size; ++i) dec_ref(fields[i]);
    void* original = reml_adt_new(tag, native);
    dec_ref(native);
    void* structural = envelope_forward(original);
    assert(reml_is_ctor_tag(structural, tag));
    assert(reml_adt_payload(original) == native); /* The borrowed source stays intact. */
    dec_ref(original);
    reml_record_t* record = reml_adt_payload(structural);
    int options_order[4] = {1, 0, 2, 3};
    int error_order[6] = {4, 0, 1, 3, 2, 5};
    int* order = tag == 0 ? options_order : error_order;
    int current_size = tag == 0 ? 4 : 6;
    assert(record->field_count == current_size);
    for (int i = 0; i < current_size; ++i) assert(record->values[i] == fields[order[i]]);
    void* roundtrip = envelope_backward(structural);
    dec_ref(structural);
    record = reml_adt_payload(roundtrip);
    for (int i = 0; i < current_size; ++i) assert(record->values[i] == fields[i]);
    dec_ref(roundtrip);
}

static void* io_error(const char* message, int64_t length) {
    void* fields[5] = {
        reml_adt_new(3, NULL),
        reml_box_string((reml_string_t){message, length}),
        NULL,
        NULL,
        NULL,
    };
    void* record = reml_record_from(5, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    return record;
}

static void verify_list(void) {
    void* first = io_error("first", 5);
    void* second = io_error("second", 6);
    void* tail = reml_std_collections_list_push_front(NULL, second);
    void* source = reml_std_collections_list_push_front(tail, first);
    dec_ref(tail);
    dec_ref(first);
    dec_ref(second);

    void* structural = list_forward(source);
    reml_list_node_t* source_node = source;
    reml_list_node_t* structural_node = structural;
    assert(structural_node != source_node);
    assert(((reml_record_t*)structural_node->head)->values[1] ==
           ((reml_record_t*)source_node->head)->values[0]);
    assert(((reml_record_t*)structural_node->tail->head)->values[1] ==
           ((reml_record_t*)source_node->tail->head)->values[0]);
    dec_ref(source);

    void* native = list_backward(structural);
    dec_ref(structural);
    reml_list_node_t* native_node = native;
    assert(((reml_record_t*)native_node->head)->values[0] != NULL);
    assert(((reml_record_t*)native_node->tail->head)->values[0] != NULL);
    assert(native_node->tail->tail == NULL);
    dec_ref(native);
}

int main(void) {
    for (int tag = 0; tag < 2; ++tag) {
        verify_record(tag, false);
        void* empty = reml_adt_new(tag, NULL);
        void* converted = envelope_forward(empty);
        dec_ref(empty);
        assert(reml_is_ctor_tag(converted, tag));
        assert(reml_adt_payload(converted) == NULL);
        void* restored = envelope_backward(converted);
        dec_ref(converted);
        assert(reml_is_ctor_tag(restored, tag));
        assert(reml_adt_payload(restored) == NULL);
        dec_ref(restored);
    }
    verify_record(1, true);
    /* The Ok branch returns its own owner even when no conversion is needed. */
    void* number = reml_box_i64(42);
    void* original = reml_adt_new(0, number);
    dec_ref(number);
    void* copied = mixed_forward(original);
    assert(copied == original);
    dec_ref(original);
    assert(reml_unbox_i64(reml_adt_payload(copied)) == 42);
    void* restored = mixed_backward(copied);
    dec_ref(copied);
    assert(reml_unbox_i64(reml_adt_payload(restored)) == 42);
    dec_ref(restored);
    /* A real provider error still exposes its fields after the borrowed source is released. */
    void* failed = reml_std_io_reader_open((reml_string_t){"", 0});
    assert(reml_is_ctor_tag(failed, 1));
    void* error = mixed_forward(failed);
    dec_ref(failed);
    void* payload = reml_adt_payload(error);
    void* kind = reml_field_access(payload, "kind");
    assert(reml_is_ctor_tag(kind, 3));
    assert(((reml_record_t*)payload)->values[1] == kind);
    void* native_error = mixed_backward(error);
    dec_ref(error);
    assert(((reml_record_t*)reml_adt_payload(native_error))->values[0] == kind);
    dec_ref(native_error);
    verify_list();
    puts("record envelope roundtrip PASS");
    return 0;
}
