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

/*
 * Shared constructors without a payload. `compare` returns one of three of these on every call,
 * and compiled code did not always release the result, so each call leaked an object. A shared
 * object has a reference count far above anything the program can drop, so `dec_ref` never frees
 * it and no allocation is needed.
 */
#define REML_SHARED_NULLARY_COUNT 32
#define REML_SHARED_NULLARY_REFS 0x40000000u

typedef struct {
    reml_object_header_t header;
    reml_adt_t adt;
} reml_shared_adt_t;

#define REML_SHARED_ADT(n) {{REML_SHARED_NULLARY_REFS, REML_TAG_ADT}, {(n), NULL}}

static reml_shared_adt_t g_shared_nullary[REML_SHARED_NULLARY_COUNT] = {
    REML_SHARED_ADT(0),  REML_SHARED_ADT(1),  REML_SHARED_ADT(2),  REML_SHARED_ADT(3),
    REML_SHARED_ADT(4),  REML_SHARED_ADT(5),  REML_SHARED_ADT(6),  REML_SHARED_ADT(7),
    REML_SHARED_ADT(8),  REML_SHARED_ADT(9),  REML_SHARED_ADT(10), REML_SHARED_ADT(11),
    REML_SHARED_ADT(12), REML_SHARED_ADT(13), REML_SHARED_ADT(14), REML_SHARED_ADT(15),
    REML_SHARED_ADT(16), REML_SHARED_ADT(17), REML_SHARED_ADT(18), REML_SHARED_ADT(19),
    REML_SHARED_ADT(20), REML_SHARED_ADT(21), REML_SHARED_ADT(22), REML_SHARED_ADT(23),
    REML_SHARED_ADT(24), REML_SHARED_ADT(25), REML_SHARED_ADT(26), REML_SHARED_ADT(27),
    REML_SHARED_ADT(28), REML_SHARED_ADT(29), REML_SHARED_ADT(30), REML_SHARED_ADT(31),
};

/**
 * @brief Returns the shared payload-less ADT with the given tag (0..2), or a new one otherwise.
 *
 * @param[in] tag Constructor tag.
 * @return ADT object. For tags 0..2 it is shared and never freed.
 */
void* reml_adt_nullary_shared(int32_t tag) {
    if (tag >= 0 && tag < REML_SHARED_NULLARY_COUNT) {
        return &g_shared_nullary[tag].adt;
    }
    return reml_adt_new(tag, NULL);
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
