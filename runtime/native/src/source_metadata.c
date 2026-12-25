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

/*
 * Metadata is keyed by object address. Each kind group keeps its own chained hash
 * table so that registering, looking up, and releasing one object does not scan
 * every live object. The tables grow when the load factor reaches one entry per
 * bucket. All access happens under reml_source_metadata_lock.
 */
typedef struct {
    reml_source_metadata_entry_t** buckets;
    size_t mask;
    size_t count;
} reml_source_metadata_table_t;

enum { REML_SOURCE_METADATA_TABLE_INITIAL = 1024 };

static reml_source_metadata_table_t reml_source_metadata_table = {NULL, 0, 0};
static reml_source_metadata_table_t reml_collection_layout_table = {NULL, 0, 0};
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

/*
 * ADT constructor names and record schemas come from the program's types, so there are few
 * distinct ones, but every ADT or record value registers one. Their text is stored once in an
 * intern table and entries point at it, which removes a malloc, a copy and a free per object.
 * Interned text is never freed, so a pointer returned by a lookup stays valid. Diagnostic and
 * audit JSON varies per call and is still copied per entry.
 */
typedef struct reml_source_metadata_text {
    struct reml_source_metadata_text* next;
    size_t length;
    uint64_t hash;
    char bytes[];
} reml_source_metadata_text_t;

static reml_source_metadata_text_t** reml_source_metadata_text_buckets = NULL;
static size_t reml_source_metadata_text_mask = 0;
static size_t reml_source_metadata_text_count = 0;

static bool reml_source_metadata_is_interned(uint8_t kind) {
    return kind == REML_SOURCE_METADATA_ADT || kind == REML_SOURCE_METADATA_RECORD;
}

/* Returns the interned copy of the text, or NULL on allocation failure. Lock must be held. */
static const char* reml_source_metadata_intern(const char* name, size_t length) {
    uint64_t hash = 1469598103934665603ull;
    for (size_t index = 0; index < length; index++) {
        hash = (hash ^ (unsigned char)name[index]) * 1099511628211ull;
    }
    if (reml_source_metadata_text_buckets == NULL) {
        reml_source_metadata_text_mask = 255;
        reml_source_metadata_text_buckets = (reml_source_metadata_text_t**)calloc(
            reml_source_metadata_text_mask + 1, sizeof(*reml_source_metadata_text_buckets));
        if (reml_source_metadata_text_buckets == NULL) {
            return NULL;
        }
    }
    reml_source_metadata_text_t** head =
        &reml_source_metadata_text_buckets[hash & reml_source_metadata_text_mask];
    for (reml_source_metadata_text_t* text = *head; text != NULL; text = text->next) {
        if (text->hash == hash && text->length == length
            && memcmp(text->bytes, name, length) == 0) {
            return text->bytes;
        }
    }
    reml_source_metadata_text_t* text =
        (reml_source_metadata_text_t*)malloc(sizeof(*text) + length + 1);
    if (text == NULL) {
        return NULL;
    }
    text->length = length;
    text->hash = hash;
    memcpy(text->bytes, name, length);
    text->bytes[length] = '\0';
    if (reml_source_metadata_text_count > reml_source_metadata_text_mask) {
        size_t next_size = (reml_source_metadata_text_mask + 1) * 2;
        reml_source_metadata_text_t** next =
            (reml_source_metadata_text_t**)calloc(next_size, sizeof(*next));
        if (next != NULL) {
            for (size_t index = 0; index <= reml_source_metadata_text_mask; index++) {
                reml_source_metadata_text_t* entry = reml_source_metadata_text_buckets[index];
                while (entry != NULL) {
                    reml_source_metadata_text_t* following = entry->next;
                    size_t slot = entry->hash & (next_size - 1);
                    entry->next = next[slot];
                    next[slot] = entry;
                    entry = following;
                }
            }
            free(reml_source_metadata_text_buckets);
            reml_source_metadata_text_buckets = next;
            reml_source_metadata_text_mask = next_size - 1;
        }
    }
    head = &reml_source_metadata_text_buckets[hash & reml_source_metadata_text_mask];
    text->next = *head;
    *head = text;
    reml_source_metadata_text_count += 1;
    return text->bytes;
}

/*
 * ADT identities are kept in the object itself. `reml_adt_t` has four bytes of padding after the
 * constructor tag, and `mem_alloc` zeroes it. It holds a descriptor id: an index into an
 * append-only table of (identity text, arity) pairs that is shared by all ADT values of the same
 * constructor. Registering, reading and releasing an ADT then touches no lock and no hash table.
 * Id 0 means no identity. Descriptors are never freed, so a pointer from a lookup stays valid.
 */
typedef struct {
    int32_t tag;
    uint32_t meta;
    void* payload;
} reml_source_metadata_adt_view_t;

typedef struct reml_source_metadata_descriptor {
    const char* text;
    int64_t length;
    int64_t arity;
    uint32_t id;
    struct reml_source_metadata_descriptor* next;
} reml_source_metadata_descriptor_t;

enum {
    REML_DESCRIPTOR_CHUNK = 1024,
    REML_DESCRIPTOR_CHUNKS = 4096,
};

static reml_source_metadata_descriptor_t* _Atomic reml_descriptor_chunks[REML_DESCRIPTOR_CHUNKS];
static uint32_t reml_descriptor_count = 0;
static reml_source_metadata_descriptor_t* reml_descriptor_buckets[1024];

/* Counts of table entries that can be keyed by an ADT value. When zero, releasing an ADT skips the tables. */
static atomic_size_t reml_source_metadata_private_entries = 0;
static atomic_size_t reml_source_metadata_layout_entries = 0;

static bool reml_source_metadata_is_adt_object(const void* value) {
    return value != NULL && reml_get_type_tag((void*)value) == REML_TAG_ADT;
}

/*
 * A record keeps its descriptor id in the high 16 bits of its header's `type_tag`. A record whose
 * id would not fit, or any value that is neither an ADT nor a record, falls back to the tables.
 */
static bool reml_source_metadata_is_record_object(const void* value) {
    if (value == NULL) {
        return false;
    }
    uint32_t tag = REML_GET_HEADER((void*)value)->type_tag & REML_TYPE_TAG_MASK;
    return tag == REML_TAG_RECORD || tag == REML_TAG_C_STRUCT;
}

static uint32_t reml_source_metadata_record_id(const void* value) {
    return __atomic_load_n(&REML_GET_HEADER((void*)value)->type_tag, __ATOMIC_ACQUIRE)
        >> REML_TYPE_TAG_META_SHIFT;
}

static void reml_source_metadata_set_record_id(void* value, uint32_t id) {
    uint32_t* tag = &REML_GET_HEADER(value)->type_tag;
    uint32_t current = __atomic_load_n(tag, __ATOMIC_RELAXED);
    uint32_t next;
    do {
        next = (current & REML_TYPE_TAG_MASK) | (id << REML_TYPE_TAG_META_SHIFT);
    } while (!__atomic_compare_exchange_n(
        tag, &current, next, false, __ATOMIC_RELEASE, __ATOMIC_RELAXED));
}

static const reml_source_metadata_descriptor_t* reml_source_metadata_descriptor_for(uint32_t id) {
    if (id == 0) {
        return NULL;
    }
    uint32_t index = id - 1;
    reml_source_metadata_descriptor_t* chunk = atomic_load_explicit(
        &reml_descriptor_chunks[index / REML_DESCRIPTOR_CHUNK], memory_order_acquire);
    return chunk == NULL ? NULL : &chunk[index % REML_DESCRIPTOR_CHUNK];
}

/* Returns the descriptor id for the identity and arity, creating it if needed. 0 on failure. Lock held. */
static uint32_t reml_source_metadata_descriptor_id(const char* name, int64_t length, int64_t arity) {
    const char* text = NULL;
    if (length > 0) {
        text = reml_source_metadata_intern(name, (size_t)length);
        if (text == NULL) {
            return 0;
        }
    }
    size_t slot = (((uintptr_t)text >> 4) ^ ((size_t)length * 31u) ^ ((size_t)(arity + 1) * 131u))
        & 1023u;
    for (reml_source_metadata_descriptor_t* found = reml_descriptor_buckets[slot]; found != NULL;
         found = found->next) {
        if (found->text == text && found->length == length && found->arity == arity) {
            return found->id;
        }
    }
    if (reml_descriptor_count >= (uint32_t)REML_DESCRIPTOR_CHUNK * REML_DESCRIPTOR_CHUNKS) {
        return 0;
    }
    uint32_t index = reml_descriptor_count;
    reml_source_metadata_descriptor_t* chunk =
        atomic_load_explicit(&reml_descriptor_chunks[index / REML_DESCRIPTOR_CHUNK], memory_order_relaxed);
    if (chunk == NULL) {
        chunk = (reml_source_metadata_descriptor_t*)calloc(
            REML_DESCRIPTOR_CHUNK, sizeof(*chunk));
        if (chunk == NULL) {
            return 0;
        }
        atomic_store_explicit(
            &reml_descriptor_chunks[index / REML_DESCRIPTOR_CHUNK], chunk, memory_order_release);
    }
    reml_source_metadata_descriptor_t* created = &chunk[index % REML_DESCRIPTOR_CHUNK];
    created->text = text;
    created->length = length;
    created->arity = arity;
    created->id = index + 1;
    created->next = reml_descriptor_buckets[slot];
    reml_descriptor_buckets[slot] = created;
    reml_descriptor_count = index + 1;
    return index + 1;
}

static void reml_source_metadata_dispose(reml_source_metadata_entry_t* entry) {
    if (entry->kind == REML_COLLECTION_KEY_LAYOUT) {
        dec_ref(entry->data);
    } else if (!reml_source_metadata_is_interned(entry->kind)) {
        free(entry->data);
    }
    free(entry);
}

static reml_source_metadata_table_t* reml_source_metadata_table_for(uint8_t kind) {
    return kind == REML_COLLECTION_KEY_LAYOUT ? &reml_collection_layout_table : &reml_source_metadata_table;
}

static size_t reml_source_metadata_hash(const void* value, size_t mask) {
    uint64_t key = (uint64_t)((uintptr_t)value >> 4);
    return (size_t)((key * 0x9E3779B97F4A7C15ull) >> 32) & mask;
}

/* Returns the chain head for the value. The caller must hold the lock. */
static reml_source_metadata_entry_t** reml_source_metadata_list(
    reml_source_metadata_table_t* table, const void* value
) {
    if (table->buckets == NULL) {
        table->buckets = (reml_source_metadata_entry_t**)calloc(
            REML_SOURCE_METADATA_TABLE_INITIAL, sizeof(*table->buckets));
        if (table->buckets == NULL) {
            panic("source metadata table allocation failed");
        }
        table->mask = REML_SOURCE_METADATA_TABLE_INITIAL - 1;
    }
    return &table->buckets[reml_source_metadata_hash(value, table->mask)];
}

/* Doubles the bucket array once entries outnumber buckets. The caller must hold the lock. */
static void reml_source_metadata_grow(reml_source_metadata_table_t* table) {
    if (table->buckets == NULL || table->count <= table->mask + 1) {
        return;
    }
    size_t next_size = (table->mask + 1) * 2;
    reml_source_metadata_entry_t** next =
        (reml_source_metadata_entry_t**)calloc(next_size, sizeof(*next));
    if (next == NULL) {
        return; // Keep the current table; chains just get longer.
    }
    size_t next_mask = next_size - 1;
    for (size_t index = 0; index <= table->mask; index++) {
        reml_source_metadata_entry_t* entry = table->buckets[index];
        while (entry != NULL) {
            reml_source_metadata_entry_t* following = entry->next;
            size_t slot = reml_source_metadata_hash(entry->value, next_mask);
            entry->next = next[slot];
            next[slot] = entry;
            entry = following;
        }
    }
    free(table->buckets);
    table->buckets = next;
    table->mask = next_mask;
}

/* Tracks entries that can be keyed by an ADT so releasing an ADT can skip the tables when none exist. */
static void reml_source_metadata_count_kind(uint8_t kind, int delta) {
    if (kind == REML_COLLECTION_KEY_LAYOUT) {
        if (delta > 0) atomic_fetch_add(&reml_source_metadata_layout_entries, 1);
        else atomic_fetch_sub(&reml_source_metadata_layout_entries, 1);
    } else {
        if (delta > 0) atomic_fetch_add(&reml_source_metadata_private_entries, 1);
        else atomic_fetch_sub(&reml_source_metadata_private_entries, 1);
    }
}

static void reml_source_metadata_insert(reml_source_metadata_entry_t* entry) {
    reml_source_metadata_entry_t* previous = NULL;
    reml_source_metadata_acquire();
    reml_source_metadata_table_t* table = reml_source_metadata_table_for(entry->kind);
    reml_source_metadata_entry_t** head = reml_source_metadata_list(table, entry->value);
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
    if (previous == NULL) {
        table->count += 1;
        reml_source_metadata_grow(table);
        reml_source_metadata_count_kind(entry->kind, 1);
    }
    reml_source_metadata_release();
    if (previous != NULL) {
        reml_source_metadata_dispose(previous);
    }
}

#define REML_DESCRIPTOR_TLS_CACHE_SIZE 64

typedef struct {
    const char* name;
    int64_t name_length;
    int64_t variant_arity;
    uint32_t id;
} reml_descriptor_tls_entry_t;

static _Thread_local reml_descriptor_tls_entry_t
    reml_descriptor_tls_cache[REML_DESCRIPTOR_TLS_CACHE_SIZE];

static inline uint32_t reml_source_metadata_cached_descriptor_id(
    const char* name, int64_t name_length, int64_t variant_arity
) {
    size_t slot = (((uintptr_t)name >> 3) ^ (uintptr_t)variant_arity) & (REML_DESCRIPTOR_TLS_CACHE_SIZE - 1);
    reml_descriptor_tls_entry_t* entry = &reml_descriptor_tls_cache[slot];
    if (entry->id != 0 && entry->name == name && entry->name_length == name_length
        && entry->variant_arity == variant_arity) {
        return entry->id;
    }
    reml_source_metadata_acquire();
    uint32_t id = reml_source_metadata_descriptor_id(name, name_length, variant_arity);
    reml_source_metadata_release();
    if (id != 0) {
        entry->name = name;
        entry->name_length = name_length;
        entry->variant_arity = variant_arity;
        entry->id = id;
    }
    return id;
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
    if (kind == REML_SOURCE_METADATA_ADT && reml_source_metadata_is_adt_object(value)) {
        uint32_t id = reml_source_metadata_cached_descriptor_id(name, name_length, variant_arity);
        if (id == 0) {
            panic("source metadata allocation failed");
        }
        __atomic_store_n(&((reml_source_metadata_adt_view_t*)value)->meta, id, __ATOMIC_RELEASE);
        return;
    }
    if (kind == REML_SOURCE_METADATA_RECORD && reml_source_metadata_is_record_object(value)) {
        uint32_t id = reml_source_metadata_cached_descriptor_id(name, name_length, variant_arity);
        if (id != 0 && id <= REML_TYPE_TAG_MASK) {
            reml_source_metadata_set_record_id(value, id);
            return;
        }
        // The id does not fit in the header, so this record uses the table.
    }
    char* copy = NULL;
    bool interned = reml_source_metadata_is_interned(kind);
    if (name_length > 0 && !interned) {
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
    if (interned && name_length > 0) {
        reml_source_metadata_acquire();
        copy = (char*)reml_source_metadata_intern(name, (size_t)name_length);
        reml_source_metadata_release();
        if (copy == NULL) {
            free(entry);
            panic("source metadata allocation failed");
        }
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

/*
 * A nullary constructor of a source type has no payload, so one object per constructor is enough.
 * The object cannot be shared by tag alone: it carries the identity of its type, which structural
 * comparison reads. The caller owns one slot per constructor. A very high reference count keeps
 * `dec_ref` from freeing the published object.
 */
void* reml_adt_nullary_variant_init(
    void** slot, int32_t tag, const char* identity, int64_t length
) {
    void* made = reml_adt_new(tag, NULL);
    reml_source_metadata_register_variant(made, identity, length, 0);
    reml_object_header_t* header = (reml_object_header_t*)made - 1;
    reml_atomic_u32_store(&header->refcount, 0x40000000u, memory_order_relaxed);
    void* published = NULL;
    if (__atomic_compare_exchange_n(
            slot, &published, made, false, __ATOMIC_ACQ_REL, __ATOMIC_ACQUIRE
        )) {
        return made;
    }
    // Another thread published first. Release the object built here.
    reml_atomic_u32_store(&header->refcount, 1u, memory_order_relaxed);
    dec_ref(made);
    return published;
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
    if (kind == REML_SOURCE_METADATA_ADT && reml_source_metadata_is_adt_object(value)) {
        uint32_t id = __atomic_load_n(
            &((const reml_source_metadata_adt_view_t*)value)->meta, __ATOMIC_ACQUIRE);
        const reml_source_metadata_descriptor_t* descriptor =
            reml_source_metadata_descriptor_for(id);
        if (descriptor == NULL) {
            return false;
        }
        output->data = descriptor->text;
        output->length = descriptor->length;
        if (variant_arity != NULL) {
            *variant_arity = descriptor->arity;
        }
        return true;
    }
    if (kind == REML_SOURCE_METADATA_RECORD && reml_source_metadata_is_record_object(value)) {
        const reml_source_metadata_descriptor_t* descriptor =
            reml_source_metadata_descriptor_for(reml_source_metadata_record_id(value));
        if (descriptor != NULL) {
            output->data = descriptor->text;
            output->length = descriptor->length;
            if (variant_arity != NULL) {
                *variant_arity = descriptor->arity;
            }
            return true;
        }
        if (atomic_load_explicit(&reml_source_metadata_private_entries, memory_order_acquire) == 0) {
            return false;
        }
    }
    bool found = false;
    reml_source_metadata_acquire();
    for (reml_source_metadata_entry_t* entry = *reml_source_metadata_list(
             reml_source_metadata_table_for(kind), value);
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
    if (!is_record && reml_source_metadata_is_adt_object(to) && reml_source_metadata_is_adt_object(from)) {
        uint32_t id = __atomic_load_n(
            &((const reml_source_metadata_adt_view_t*)from)->meta, __ATOMIC_ACQUIRE);
        __atomic_store_n(&((reml_source_metadata_adt_view_t*)to)->meta, id, __ATOMIC_RELEASE);
        return;
    }
    if (is_record && reml_source_metadata_is_record_object(to)
        && reml_source_metadata_is_record_object(from)) {
        uint32_t id = reml_source_metadata_record_id(from);
        if (id != 0) {
            reml_source_metadata_set_record_id(to, id);
            return;
        }
    }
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

/*
 * Field lookups by name repeat the same (record type, field name) pairs. Scanning the schema text
 * for the field on every access was the largest remaining cost, so each thread remembers where a
 * field sits in the schema. The key is the record's descriptor id and the address of the field
 * name, and a hit is checked against the schema text, so a reused address with other text is
 * caught and rescanned.
 */
typedef struct {
    uint32_t id;
    const char* field;
    int64_t index;
    int64_t offset;
    int64_t length;
} reml_field_cache_entry_t;

enum { REML_FIELD_CACHE_SIZE = 512 };
static _Thread_local reml_field_cache_entry_t reml_field_cache[REML_FIELD_CACHE_SIZE];

/*
 * Finds the position of `field` in the record's source field schema without a lock.
 * Returns false when the record keeps its schema in a table, or the field is not in it, and the
 * caller falls back to the general lookup.
 */
bool reml_source_metadata_record_field_index(void* value, const char* field, int64_t* index_out) {
    if (value == NULL || field == NULL || !reml_source_metadata_is_record_object(value)) {
        return false;
    }
    uint32_t id = reml_source_metadata_record_id(value);
    const reml_source_metadata_descriptor_t* descriptor = reml_source_metadata_descriptor_for(id);
    if (descriptor == NULL || descriptor->text == NULL) {
        return false;
    }
    size_t slot = (((uintptr_t)field >> 3) ^ ((uintptr_t)id * 2654435761u)) % REML_FIELD_CACHE_SIZE;
    reml_field_cache_entry_t* entry = &reml_field_cache[slot];
    if (entry->id == id && entry->field == field
        && memcmp(descriptor->text + entry->offset, field, (size_t)entry->length) == 0
        && field[entry->length] == '\0') {
        *index_out = entry->index;
        return true;
    }
    size_t requested = strlen(field);
    int64_t index = 0;
    int64_t start = 0;
    for (int64_t cursor = 0; cursor <= descriptor->length; cursor++) {
        bool boundary = cursor == descriptor->length
            || (unsigned char)descriptor->text[cursor] == 0x1f;
        if (!boundary) {
            continue;
        }
        if ((size_t)(cursor - start) == requested
            && memcmp(descriptor->text + start, field, requested) == 0) {
            *entry = (reml_field_cache_entry_t){id, field, index, start, (int64_t)requested};
            *index_out = index;
            return true;
        }
        index += 1;
        start = cursor + 1;
    }
    return false;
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
    reml_source_metadata_table_t* table, void* value, reml_source_metadata_entry_t** removed
) {
    reml_source_metadata_entry_t** cursor = reml_source_metadata_list(table, value);
    while (*cursor != NULL) {
        if ((*cursor)->value == value) {
            reml_source_metadata_entry_t* previous = *cursor;
            *cursor = previous->next;
            previous->next = *removed;
            *removed = previous;
            table->count -= 1;
            reml_source_metadata_count_kind(previous->kind, -1);
            continue;
        }
        cursor = &(*cursor)->next;
    }
}

void reml_source_metadata_unregister(void* value) {
    if (value == NULL) {
        return;
    }
    if ((reml_source_metadata_is_adt_object(value) || reml_source_metadata_is_record_object(value))
        && atomic_load_explicit(&reml_source_metadata_private_entries, memory_order_acquire) == 0
        && atomic_load_explicit(&reml_source_metadata_layout_entries, memory_order_acquire) == 0) {
        return; // An ADT keeps its identity inside the object and has no table entries.
    }
    reml_source_metadata_entry_t* removed = NULL;
    reml_source_metadata_acquire();
    reml_source_metadata_extract(&reml_source_metadata_table, value, &removed);
    reml_source_metadata_extract(&reml_collection_layout_table, value, &removed);
    reml_source_metadata_release();
    // Also check the layout owner's metadata when releasing that owner.
    while (removed != NULL) {
        reml_source_metadata_entry_t* entry = removed;
        removed = entry->next;
        reml_source_metadata_dispose(entry);
    }
}
