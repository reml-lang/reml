#include "../include/reml_runtime.h"

/** Internal representation of an ADT constructor tag and payload. */
typedef struct {
    /** Tag identifying the constructor. */
    int32_t tag;
    /** Payload associated with the constructor. */
    void* payload;
} reml_adt_t;

/**
 * @brief Creates an ADT from a constructor tag and payload.
 *
 * @param[in] tag Constructor tag.
 * @param[in] payload Payload for the ADT to retain.
 * @return Newly created ADT object.
 * @note Retains `payload` with `inc_ref`.
 */
void* reml_adt_new(int32_t tag, void* payload) {
    reml_adt_t* adt = (reml_adt_t*)mem_alloc(sizeof(reml_adt_t));
    reml_set_type_tag(adt, REML_TAG_ADT);
    adt->tag = tag;
    adt->payload = payload;
    inc_ref(payload);
    return adt;
}

/**
 * @brief Checks whether the value is an ADT with the given constructor tag.
 *
 * @param[in] ptr Value to check.
 * @param[in] tag Constructor tag to match.
 * @return True if the value is an ADT with the matching tag, otherwise false.
 */
bool reml_is_ctor_tag(void* ptr, int32_t tag) {
    if (ptr == NULL) {
        return false;
    }
    if (reml_get_type_tag(ptr) != REML_TAG_ADT) {
        return false;
    }
    return ((reml_adt_t*)ptr)->tag == tag;
}

/**
 * @brief Gets the payload from an ADT.
 *
 * @param[in] ptr Source ADT value.
 * @return Stored payload, or NULL if `ptr == NULL`.
 * @note Calls `panic` if a non-null `ptr` has a type tag other than ADT.
 */
void* reml_adt_payload(void* ptr) {
    if (ptr == NULL) {
        return NULL;
    }
    if (reml_get_type_tag(ptr) != REML_TAG_ADT) {
        panic("adt_payload type mismatch");
    }
    return ((reml_adt_t*)ptr)->payload;
}

void reml_private_copy_adt_record_metadata(void* to, void* from, bool is_record);

/* The compiler lends this slot exclusively for the duration of the match arm. */
void** reml_adt_write_record_field_v1(void** owner, int64_t index) {
    reml_adt_t* adt = *owner;
    if (adt == NULL || reml_get_type_tag(adt) != REML_TAG_ADT) {
        panic("invalid ADT write place");
    }
    reml_record_t* record = adt->payload;
    if (record == NULL || reml_get_type_tag(record) != REML_TAG_RECORD ||
        index < 0 || index >= record->field_count) {
        panic("invalid ADT record field write place");
    }
    bool shared_adt = reml_atomic_u32_load(&REML_GET_HEADER(adt)->refcount, memory_order_acquire) != 1;
    bool shared_record = reml_atomic_u32_load(&REML_GET_HEADER(record)->refcount, memory_order_acquire) != 1;
    if (shared_adt || shared_record) {
        reml_record_t* detached = reml_record_from(record->field_count, record->values);
        reml_private_copy_adt_record_metadata(detached, record, true);
        if (shared_adt) {
            reml_adt_t* replacement = reml_adt_new(adt->tag, detached);
            reml_private_copy_adt_record_metadata(replacement, adt, false);
            dec_ref(detached);
            *owner = replacement;
            dec_ref(adt);
        } else {
            adt->payload = detached;
            dec_ref(record);
        }
        record = detached;
    }
    return &record->values[index];
}
