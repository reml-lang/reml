#include "../include/reml_runtime.h"

#include <stdlib.h>

#if defined(__GNUC__) || defined(__clang__)
#define REML_WEAK __attribute__((weak))
#else
#define REML_WEAK
#endif

/*
 * `std_interop_c_raw_exports.c` is the minimal native bridge for `std.interop.c.raw`.
 * This file contains the minimal pointer/span bridge for `std.interop.c.raw`.
 * The semantic owner remains in the Rust unsafe-operations module.
 */

typedef struct {
    uint64_t magic;
    int64_t count;
    reml_raw_type_layout_v1_t layouts[];
} reml_raw_layout_bundle_v1_t;

typedef struct {
    uint64_t magic;
    int64_t count;
    reml_raw_type_layout_v2_t layouts[];
} reml_raw_layout_bundle_v2_t;

static const uint64_t REML_RAW_LAYOUT_BUNDLE_MAGIC_V1 = UINT64_C(0x524D4C41594F5554);
static const uint64_t REML_RAW_LAYOUT_BUNDLE_MAGIC_V2 = UINT64_C(0x524D4C41594F5632);

static void raw_layout_bundle_release(void* payload) { free(payload); }

static reml_raw_layout_bundle_v1_t* raw_layout_bundle_payload(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_raw_layout_bundle_v1_t* bundle =
        (reml_raw_layout_bundle_v1_t*)reml_foreign_owner_payload(owner);
    if (bundle == NULL || bundle->magic != REML_RAW_LAYOUT_BUNDLE_MAGIC_V1) {
        return NULL;
    }
    return bundle;
}

static reml_raw_layout_bundle_v2_t* raw_layout_bundle_payload_v2(void* owner) {
    if (owner == NULL || reml_get_type_tag(owner) != REML_TAG_FOREIGN_OWNER) {
        return NULL;
    }
    reml_raw_layout_bundle_v2_t* bundle =
        (reml_raw_layout_bundle_v2_t*)reml_foreign_owner_payload(owner);
    if (bundle == NULL || bundle->magic != REML_RAW_LAYOUT_BUNDLE_MAGIC_V2) {
        return NULL;
    }
    return bundle;
}

void* reml_raw_layout_bundle_new_v1(int64_t count) {
    if (count <= 0 || count > 1024) {
        return NULL;
    }
    size_t layouts_size = 0;
    if ((uint64_t)count > SIZE_MAX / sizeof(reml_raw_type_layout_v1_t)) {
        return NULL;
    }
    layouts_size = (size_t)count * sizeof(reml_raw_type_layout_v1_t);
    if (layouts_size > SIZE_MAX - sizeof(reml_raw_layout_bundle_v1_t)) {
        return NULL;
    }
    reml_raw_layout_bundle_v1_t* bundle =
        (reml_raw_layout_bundle_v1_t*)calloc(1, sizeof(*bundle) + layouts_size);
    if (bundle == NULL) {
        return NULL;
    }
    bundle->magic = REML_RAW_LAYOUT_BUNDLE_MAGIC_V1;
    bundle->count = count;
    void* owner = reml_foreign_owner_new(bundle, (void*)raw_layout_bundle_release);
    if (owner == NULL) {
        free(bundle);
    }
    return owner;
}

bool reml_raw_layout_bundle_set_v1(
    void* owner,
    int64_t index,
    uint64_t size,
    uint64_t align,
    bool copyable
) {
    reml_raw_layout_bundle_v1_t* bundle = raw_layout_bundle_payload(owner);
    if (bundle == NULL || index < 0 || index >= bundle->count || align == 0
        || (align & (align - 1)) != 0) {
        return false;
    }
    reml_raw_type_layout_v1_t* layout = &bundle->layouts[index];
    layout->schema_version = REML_RAW_TYPE_LAYOUT_SCHEMA_V1;
    layout->size = size;
    layout->align = align;
    layout->copyable = copyable ? 1 : 0;
    return true;
}

bool reml_raw_layout_bundle_get_v1(
    void* owner,
    int64_t index,
    reml_raw_type_layout_v1_t* out_layout
) {
    reml_raw_layout_bundle_v1_t* bundle = raw_layout_bundle_payload(owner);
    if (bundle == NULL || out_layout == NULL || index < 0 || index >= bundle->count) {
        return false;
    }
    const reml_raw_type_layout_v1_t* layout = &bundle->layouts[index];
    if (layout->schema_version != REML_RAW_TYPE_LAYOUT_SCHEMA_V1) {
        return false;
    }
    *out_layout = *layout;
    return true;
}

void* reml_raw_layout_bundle_new_v2(int64_t count) {
    if (count <= 0 || count > REML_RAW_LAYOUT_BUNDLE_MAX_ENTRIES
        || (uint64_t)count > SIZE_MAX / sizeof(reml_raw_type_layout_v2_t)) {
        return NULL;
    }
    size_t layouts_size = (size_t)count * sizeof(reml_raw_type_layout_v2_t);
    if (layouts_size > SIZE_MAX - sizeof(reml_raw_layout_bundle_v2_t)) {
        return NULL;
    }
    reml_raw_layout_bundle_v2_t* bundle =
        (reml_raw_layout_bundle_v2_t*)calloc(1, sizeof(*bundle) + layouts_size);
    if (bundle == NULL) {
        return NULL;
    }
    bundle->magic = REML_RAW_LAYOUT_BUNDLE_MAGIC_V2;
    bundle->count = count;
    void* owner = reml_foreign_owner_new(bundle, (void*)raw_layout_bundle_release);
    if (owner == NULL) {
        free(bundle);
    }
    return owner;
}

bool reml_raw_layout_bundle_set_v2(
    void* owner,
    int64_t index,
    uint64_t size,
    uint64_t align,
    bool copyable,
    uint8_t carrier_kind
) {
    reml_raw_layout_bundle_v2_t* bundle = raw_layout_bundle_payload_v2(owner);
    if (bundle == NULL || index < 0 || index >= bundle->count) {
        return false;
    }
    return reml_raw_layout_init_v2(&bundle->layouts[index], size, align, copyable, carrier_kind);
}

bool reml_raw_layout_bundle_get_v2(
    void* owner,
    int64_t index,
    reml_raw_type_layout_v2_t* out_layout
) {
    reml_raw_layout_bundle_v2_t* bundle = raw_layout_bundle_payload_v2(owner);
    if (bundle == NULL || out_layout == NULL || index < 0 || index >= bundle->count) {
        return false;
    }
    const reml_raw_type_layout_v2_t* layout = &bundle->layouts[index];
    if (layout->schema_version != REML_RAW_TYPE_LAYOUT_SCHEMA_V2) {
        return false;
    }
    *out_layout = *layout;
    return true;
}

bool reml_raw_layout_bundle_copy_v2(
    void* destination, int64_t destination_index, void* source, int64_t source_index
) {
    reml_raw_type_layout_v2_t layout = {0};
    return reml_raw_layout_bundle_get_v2(source, source_index, &layout)
        && reml_raw_layout_bundle_set_v2(
            destination, destination_index, layout.size, layout.align,
            layout.copyable != 0, layout.carrier_kind);
}

void* reml_raw_layout_bundle_resolve_v2(void* creator, void* invocation) {
    const reml_raw_layout_bundle_v2_t* fixed = raw_layout_bundle_payload_v2(creator);
    if (fixed == NULL) {
        return NULL;
    }
    if (invocation == NULL) {
        if (!reml_raw_layout_merge_v2(NULL, fixed->layouts, NULL, fixed->count)) {
            return NULL;
        }
        inc_ref(creator);
        return creator;
    }
    const reml_raw_layout_bundle_v2_t* supplied = raw_layout_bundle_payload_v2(invocation);
    if (supplied == NULL || supplied->count != fixed->count) {
        return NULL;
    }
    void* owner = reml_raw_layout_bundle_new_v2(fixed->count);
    reml_raw_layout_bundle_v2_t* merged = raw_layout_bundle_payload_v2(owner);
    if (merged == NULL
        || !reml_raw_layout_merge_v2(merged->layouts, fixed->layouts, supplied->layouts, fixed->count)) {
        if (owner != NULL) {
            dec_ref(owner);
        }
        return NULL;
    }
    return owner;
}

/* Fail-closed fallback for standalone native tests that do not link the Rust registry provider. */
#if !(defined(_WIN32) && defined(REML_RUNTIME_RUST_EMBEDDED))
REML_WEAK bool reml_raw_memory_is_handle_v1(void* handle) {
    (void)handle;
    return false;
}

/* Without the registry no handle exists, so the value is already an address. */
REML_WEAK void* reml_raw_memory_asm_address_v1(void* value) {
    return value;
}
#endif

static void* raw_addr_of_impl(int64_t value) { return (void*)(uintptr_t)value; }

static void* raw_require_non_null_impl(void* ptr) { return ptr; }

static void* raw_span_from_raw_parts_impl(void* ptr, int64_t len) {
    (void)len;
    return ptr;
}

static void* raw_span_split_at_impl(void* span, int64_t index) {
    (void)index;
    return span;
}

static void* raw_bounds_check_impl(void* ptr, int64_t span_len, int64_t start, int64_t end) {
    (void)span_len;
    (void)start;
    (void)end;
    return ptr;
}

REML_WEAK void* reml_std_interop_c_raw_addr_of(int64_t value) { return raw_addr_of_impl(value); }

REML_WEAK void* reml_std_interop_c_raw_require_non_null(void* ptr) {
    return raw_require_non_null_impl(ptr);
}

REML_WEAK void* reml_std_interop_c_raw_span_from_raw_parts(void* ptr, int64_t len) {
    return raw_span_from_raw_parts_impl(ptr, len);
}

REML_WEAK void* reml_std_interop_c_raw_span_split_at(void* span, int64_t index) {
    return raw_span_split_at_impl(span, index);
}

REML_WEAK void* reml_std_interop_c_raw_bounds_check(
    void* ptr,
    int64_t span_len,
    int64_t start,
    int64_t end
) {
    return raw_bounds_check_impl(ptr, span_len, start, end);
}

/*
 * A Reml value handed to C as a `void *`. The payload is kept in an `Option` box so
 * that values represented by null, such as `()` and `None`, still have an address.
 */
typedef struct {
    uint64_t magic;
    void* option;
} reml_held_v1_t;

static const uint64_t REML_HELD_MAGIC_V1 = UINT64_C(0x524D4C48454C4431);

/* Takes ownership of the `Some` value. */
void* reml_held_new_v1(void* option) {
    reml_held_v1_t* held = (reml_held_v1_t*)malloc(sizeof(*held));
    if (held == NULL) {
        panic("cannot allocate a held value");
    }
    held->magic = REML_HELD_MAGIC_V1;
    held->option = option;
    return held;
}

static reml_held_v1_t* require_held(void* address) {
    reml_held_v1_t* held = (reml_held_v1_t*)address;
    if (held == NULL || held->magic != REML_HELD_MAGIC_V1) {
        panic("the address does not refer to a held value; it may have been taken already");
    }
    return held;
}

/* Returns a new owner of the payload and keeps the box. */
void* reml_held_read_v1(void* address) {
    void* payload = reml_option_payload(require_held(address)->option);
    inc_ref(payload);
    return payload;
}

/* Returns the payload owner and releases the box. */
void* reml_held_take_v1(void* address) {
    reml_held_v1_t* held = require_held(address);
    void* option = held->option;
    void* payload = reml_option_payload(option);
    inc_ref(payload);
    dec_ref(option);
    held->magic = 0;
    free(held);
    return payload;
}
