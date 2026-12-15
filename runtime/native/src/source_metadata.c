#include "../include/reml_runtime.h"

#include <stdatomic.h>
#include <stdlib.h>
#include <string.h>

typedef struct reml_source_metadata_entry {
    void* value;
    uint8_t kind;
    void* data;
    int64_t name_length;
    int64_t variant_arity;
    struct reml_source_metadata_entry* next;
} reml_source_metadata_entry_t;

enum {
    REML_SOURCE_METADATA_ADT = 1,
    REML_SOURCE_METADATA_RECORD = 2,
    REML_PRIVATE_DIAGNOSTIC = 3,
    REML_PRIVATE_AUDIT_CONTEXT = 4,
    REML_COLLECTION_KEY_LAYOUT = 5,
};

static reml_source_metadata_entry_t* reml_source_metadata_head = NULL;
static reml_source_metadata_entry_t* reml_collection_layout_head = NULL;
static atomic_flag reml_source_metadata_lock = ATOMIC_FLAG_INIT;

static void reml_source_metadata_acquire(void) {
    while (atomic_flag_test_and_set_explicit(
        &reml_source_metadata_lock,
        memory_order_acquire
    )) {
    }
}

static void reml_source_metadata_release(void) {
    atomic_flag_clear_explicit(&reml_source_metadata_lock, memory_order_release);
}

static void reml_source_metadata_dispose(reml_source_metadata_entry_t* entry) {
    if (entry->kind == REML_COLLECTION_KEY_LAYOUT) {
        dec_ref(entry->data);
    } else {
        free(entry->data);
    }
    free(entry);
}

static reml_source_metadata_entry_t** reml_source_metadata_list(uint8_t kind) {
    return kind == REML_COLLECTION_KEY_LAYOUT ? &reml_collection_layout_head : &reml_source_metadata_head;
}

static void reml_source_metadata_insert(reml_source_metadata_entry_t* entry) {
    reml_source_metadata_entry_t* previous = NULL;
    reml_source_metadata_acquire();
    reml_source_metadata_entry_t** head = reml_source_metadata_list(entry->kind);
    reml_source_metadata_entry_t** cursor = head;
    while (*cursor != NULL) {
        if ((*cursor)->value == entry->value && (*cursor)->kind == entry->kind) {
            previous = *cursor;
            *cursor = previous->next;
            break;
        }
        cursor = &(*cursor)->next;
    }
    entry->next = *head;
    *head = entry;
    reml_source_metadata_release();
    if (previous != NULL) {
        reml_source_metadata_dispose(previous);
    }
}

static void reml_source_metadata_register(
    void* value,
    uint8_t kind,
    const char* name,
    int64_t name_length,
    int64_t variant_arity
) {
    if (value == NULL || name == NULL || name_length < 0) {
        return;
    }
    char* copy = NULL;
    if (name_length > 0) {
        copy = (char*)malloc((size_t)name_length);
        if (copy == NULL) {
            panic("source metadata allocation failed");
        }
        memcpy(copy, name, (size_t)name_length);
    }
    reml_source_metadata_entry_t* entry =
        (reml_source_metadata_entry_t*)malloc(sizeof(reml_source_metadata_entry_t));
    if (entry == NULL) {
        free(copy);
        panic("source metadata entry allocation failed");
    }
    entry->value = value;
    entry->kind = kind;
    entry->data = copy;
    entry->name_length = name_length;
    entry->variant_arity = variant_arity;
    reml_source_metadata_insert(entry);
}

void reml_source_metadata_register_adt(
    void* value,
    const char* constructor_name,
    int64_t name_length
) {
    reml_source_metadata_register(
        value,
        REML_SOURCE_METADATA_ADT,
        constructor_name,
        name_length,
        -1
    );
}

void reml_source_metadata_register_variant(
    void* value, const char* identity, int64_t length, int64_t arity
) {
    reml_source_metadata_register(value, REML_SOURCE_METADATA_ADT, identity, length, arity);
}

void reml_source_metadata_register_record(
    void* value,
    const char* field_schema,
    int64_t schema_length
) {
    reml_source_metadata_register(
        value,
        REML_SOURCE_METADATA_RECORD,
        field_schema,
        schema_length,
        -1
    );
}

static bool reml_source_metadata_lookup(
    const void* value,
    uint8_t kind,
    reml_string_t* output,
    int64_t* variant_arity
) {
    if (value == NULL || output == NULL) {
        return false;
    }
    bool found = false;
    reml_source_metadata_acquire();
    for (reml_source_metadata_entry_t* entry = *reml_source_metadata_list(kind);
         entry != NULL;
         entry = entry->next) {
        if (entry->value == value && entry->kind == kind) {
            output->data = entry->data;
            output->length = entry->name_length;
            if (variant_arity != NULL) {
                *variant_arity = entry->variant_arity;
            }
            found = true;
            break;
        }
    }
    reml_source_metadata_release();
    return found;
}

/* Both objects are owned by the caller for the duration of this copy. */
void reml_private_copy_adt_record_metadata(void* to, void* from, bool is_record) {
    uint8_t kind = is_record ? REML_SOURCE_METADATA_RECORD : REML_SOURCE_METADATA_ADT;
    reml_string_t identity;
    int64_t arity;
    if (reml_source_metadata_lookup(from, kind, &identity, &arity)) {
        reml_source_metadata_register(to, kind, identity.data, identity.length, arity);
    }
}

bool reml_source_metadata_adt(void* value, reml_string_t* constructor_name) {
    int64_t arity;
    if (!reml_source_metadata_lookup(value, REML_SOURCE_METADATA_ADT, constructor_name, &arity)) {
        return false;
    }
    if (arity >= 0 && constructor_name->length > 0) {
        const char* split = memchr(constructor_name->data, '\x1f', (size_t)constructor_name->length);
        if (split == NULL) {
            return false;
        }
        constructor_name->length -= split - constructor_name->data + 1;
        constructor_name->data = split + 1;
    }
    return true;
}

bool reml_source_metadata_variant(void* value, reml_source_variant_t* variant) {
    reml_string_t identity;
    int64_t arity;
    if (variant == NULL
        || !reml_source_metadata_lookup(value, REML_SOURCE_METADATA_ADT, &identity, &arity)
        || arity < 0 || identity.length < 3) {
        return false;
    }
    const char* split = memchr(identity.data, '\x1f', (size_t)identity.length);
    if (split == NULL || split == identity.data || split == identity.data + identity.length - 1) {
        return false;
    }
    const int64_t owner_len = split - identity.data;
    variant->owner = (reml_string_t){identity.data, owner_len};
    variant->name = (reml_string_t){split + 1, identity.length - owner_len - 1};
    variant->arity = arity;
    return true;
}

bool reml_source_metadata_record(void* value, reml_string_t* field_schema) {
    return reml_source_metadata_lookup(
        value,
        REML_SOURCE_METADATA_RECORD,
        field_schema,
        NULL
    );
}

/* Stores this separately from the public field schema and removes it on the last owner drop. */
void reml_private_diagnostic_register(void* value, const char* json, int64_t length) {
    reml_source_metadata_register(value, REML_PRIVATE_DIAGNOSTIC, json, length, -1);
}

bool reml_private_diagnostic_lookup(void* value, reml_string_t* json) {
    return reml_source_metadata_lookup(value, REML_PRIVATE_DIAGNOSTIC, json, NULL);
}

/* Stores this separately from the public AuditEvent sum payload and removes it on the last owner drop. */
void reml_private_audit_context_register(void* value, const char* json, int64_t length) {
    reml_source_metadata_register(value, REML_PRIVATE_AUDIT_CONTEXT, json, length, -1);
}

bool reml_private_audit_context_lookup(void* value, reml_string_t* json) {
    return reml_source_metadata_lookup(value, REML_PRIVATE_AUDIT_CONTEXT, json, NULL);
}

void reml_collection_key_layout_attach(void* collection, void* owner) {
    if (collection == NULL || owner == NULL) {
        return;
    }
    reml_source_metadata_entry_t* entry = malloc(sizeof(*entry));
    if (entry == NULL) {
        panic("collection key layout allocation failed");
        return;
    }
    inc_ref(owner);
    *entry = (reml_source_metadata_entry_t){
        .value = collection, .kind = REML_COLLECTION_KEY_LAYOUT, .data = owner
    };
    reml_source_metadata_insert(entry);
}

void* reml_collection_key_layout_owner(const void* collection) {
    reml_string_t view;
    return reml_source_metadata_lookup(collection, REML_COLLECTION_KEY_LAYOUT, &view, NULL)
        ? (void*)view.data : NULL;
}

void reml_collection_key_layout_inherit(void* target, const void* source) {
    reml_collection_key_layout_attach(target, reml_collection_key_layout_owner(source));
}

static void reml_source_metadata_extract(
    reml_source_metadata_entry_t** cursor, void* value, reml_source_metadata_entry_t** removed
) {
    while (*cursor != NULL) {
        if ((*cursor)->value == value) {
            reml_source_metadata_entry_t* previous = *cursor;
            *cursor = previous->next;
            previous->next = *removed;
            *removed = previous;
            continue;
        }
        cursor = &(*cursor)->next;
    }
}

void reml_source_metadata_unregister(void* value) {
    if (value == NULL) {
        return;
    }
    reml_source_metadata_entry_t* removed = NULL;
    reml_source_metadata_acquire();
    reml_source_metadata_extract(&reml_source_metadata_head, value, &removed);
    reml_source_metadata_extract(&reml_collection_layout_head, value, &removed);
    reml_source_metadata_release();
    // Also check the layout owner's metadata when releasing that owner.
    while (removed != NULL) {
        reml_source_metadata_entry_t* entry = removed;
        removed = entry->next;
        reml_source_metadata_dispose(entry);
    }
}
