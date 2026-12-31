/* Reml wasm32 Core guest runtime: no libc, OS service, or host-engine dependency. */

#include "../native/include/reml_fixed_integer.h"

REML_FLOAT_POWI(float, reml_float_powi_f32_v1)
REML_FLOAT_POWI(double, reml_float_powi_f64_v1)
#include "../native/include/reml_raw_layout.h"
#include "../native/include/reml_pattern_table.h"

typedef unsigned char u8;
typedef unsigned int u32;
typedef unsigned long long u64;
typedef unsigned long usize;
typedef int isize;
typedef long long i64;

/* llc lowers whole-array copies to these. A linked host library may bring its own. */
__attribute__((weak)) void *memcpy(void *restrict destination, const void *restrict source, usize size) {
    u8 *output = destination;
    const u8 *input = source;
    while (size-- != 0) *output++ = *input++;
    return destination;
}

__attribute__((weak)) void *memset(void *destination, int value, usize size) {
    u8 *output = destination;
    while (size-- != 0) *output++ = (u8)value;
    return destination;
}

typedef struct {
    u32 refcount;
    u32 type_tag;
    usize capacity;
    void *next_free;
} reml_header;

typedef struct {
    isize len;
    void **items;
} reml_sequence;

typedef struct {
    reml_sequence sequence;
    void *owner;
} reml_list_sequence;

typedef struct {
    const u8 *data;
    isize length;
} reml_string;

typedef struct {
    int tag;
    void *payload;
    reml_string name;
} reml_adt;

typedef struct {
    reml_sequence fields;
    reml_string schema;
} reml_record;

typedef struct {
    void *env;
    void *code_ptr;
    u8 needs_call_layouts;
    void *creator_layouts;
} reml_closure;

typedef struct {
    int64_t count;
    reml_raw_type_layout_v2_t layouts[];
} reml_layout_bundle;

typedef enum {
    REML_WASM_PARSE_IDENTIFIER = 1,
    REML_WASM_PARSE_MANY = 2,
} reml_wasm_parse_kind;

typedef struct reml_wasm_parse_parser {
    u32 magic;
    u32 generation;
    reml_wasm_parse_kind kind;
    struct reml_wasm_parse_parser *child;
} reml_wasm_parse_parser;

typedef struct {
    void *value;
    void *diagnostics;
} reml_wasm_parse_result;

typedef struct {
    i64 max_input_bytes;
    i64 max_steps;
} reml_wasm_parse_run_config;

typedef struct {
    u32 generation;
    u32 occupied;
    i64 status;
} reml_wasm_parse_session_slot;

enum {
    REML_WASM_PARSE_MAGIC = 0x52504d31u,
    REML_WASM_PARSE_SESSION_CAPACITY = 64,
};

static reml_wasm_parse_session_slot reml_wasm_parse_sessions[REML_WASM_PARSE_SESSION_CAPACITY];
static u8 reml_wasm_parse_unit;
static const reml_wasm_parse_run_config reml_wasm_parse_default_config = {
    16 * 1024 * 1024,
    1000000,
};

enum {
    REML_TAG_INT = 1,
    REML_TAG_FLOAT = 2,
    REML_TAG_BOOL = 3,
    REML_TAG_STRING = 4,
    REML_TAG_TUPLE = 5,
    REML_TAG_RECORD = 6,
    REML_TAG_CLOSURE = 7,
    REML_TAG_ADT = 8,
    REML_TAG_CHAR = 10,
    REML_TAG_ARRAY = 11,
    REML_TAG_LIST = 17,
    REML_TAG_MAP = 18,
    REML_TAG_UINT = 23,
    REML_TAG_RAW_LAYOUT_BUNDLE = 25,
};

extern u8 __heap_base;
static usize heap_cursor;
static reml_header *free_list;

static usize align8(usize value) { return (value + 7u) & ~7u; }

static void ensure_memory(usize end) {
    usize current_pages = __builtin_wasm_memory_size(0);
    usize current_bytes = current_pages * 65536u;
    if (end <= current_bytes) return;
    usize missing_pages = (end - current_bytes + 65535u) / 65536u;
    if (__builtin_wasm_memory_grow(0, missing_pages) == (usize)-1) __builtin_trap();
}

static reml_header *header(void *payload);

void *mem_alloc(usize size) {
    usize capacity = align8(size == 0 ? 1u : size);
    reml_header **link = &free_list;
    while (*link != (void *)0) {
        reml_header *candidate = *link;
        if (candidate->capacity >= capacity) {
            *link = (reml_header *)candidate->next_free;
            candidate->refcount = 1;
            candidate->type_tag = 0;
            candidate->next_free = (void *)0;
            return (void *)(candidate + 1);
        }
        link = (reml_header **)&candidate->next_free;
    }
    if (heap_cursor == 0) heap_cursor = align8((usize)&__heap_base);
    usize header = heap_cursor;
    usize payload = header + sizeof(reml_header);
    usize end = payload + capacity;
    ensure_memory(end);
    heap_cursor = end;
    reml_header *metadata = (reml_header *)header;
    metadata->refcount = 1;
    metadata->type_tag = 0;
    metadata->capacity = capacity;
    metadata->next_free = (void *)0;
    return (void *)payload;
}

void mem_free(void *payload) {
    if (payload == (void *)0) return;
    reml_header *metadata = header(payload);
    metadata->refcount = 0;
    metadata->type_tag = 0;
    metadata->next_free = free_list;
    free_list = metadata;
}

static reml_header *header(void *payload) {
    return (reml_header *)((u8 *)payload - sizeof(reml_header));
}

void reml_set_type_tag(void *payload, u32 tag) {
    if (payload == (void *)0) __builtin_trap();
    header(payload)->type_tag = tag;
}

u32 reml_get_type_tag(void *payload) {
    if (payload == (void *)0) __builtin_trap();
    return header(payload)->type_tag;
}

void inc_ref(void *payload) {
    if (payload != (void *)0) header(payload)->refcount += 1;
}

void dec_ref(void *payload) {
    if (payload == (void *)0) return;
    reml_header *metadata = header(payload);
    if (metadata->refcount == 0) __builtin_trap();
    metadata->refcount -= 1;
    if (metadata->refcount != 0) return;
    if (metadata->type_tag == REML_TAG_LIST) {
        void *owner = ((reml_list_sequence *)payload)->owner;
        if (owner != (void *)0) {
            dec_ref(owner);
            mem_free(payload);
            return;
        }
    }
    switch (metadata->type_tag) {
        case REML_TAG_TUPLE:
        case REML_TAG_RECORD:
        case REML_TAG_LIST:
        case REML_TAG_MAP:
        case REML_TAG_ARRAY: {
            reml_sequence *sequence = (reml_sequence *)payload;
            for (isize index = 0; index < sequence->len; index++)
                dec_ref(sequence->items[index]);
            mem_free(sequence->items);
            break;
        }
        case REML_TAG_ADT:
            dec_ref(((reml_adt *)payload)->payload);
            break;
        case REML_TAG_CLOSURE:
            dec_ref(((reml_closure *)payload)->env);
            dec_ref(((reml_closure *)payload)->creator_layouts);
            break;
        default:
            break;
    }
    mem_free(payload);
}

void panic(const char *message) {
    (void)message;
    __builtin_trap();
}

int64_t reml_cast_int_checked(int64_t value, int32_t source_kind, int32_t target_kind, int32_t target_bits) {
    if (!reml_fixed_int_cast_fits(value, source_kind, target_kind, target_bits)) {
        panic("E7101: integer cast out of range");
    }
    return value;
}

int64_t reml_cast_float_to_int_checked(double value, int32_t target_kind, int32_t target_bits) {
    double truncated = __builtin_trunc(value);
    if (!reml_fixed_float_cast_fits(truncated, target_kind, target_bits)) {
        panic("E7102: float to int cast out of range");
    }
    return target_kind == 0 ? (int64_t)truncated : (int64_t)(uint64_t)truncated;
}

i64 reml_int_add_checked(i64 left, i64 right) {
    i64 result;
    if (__builtin_add_overflow(left, right, &result)) __builtin_trap();
    return result;
}

i64 reml_int_sub_checked(i64 left, i64 right) {
    i64 result;
    if (__builtin_sub_overflow(left, right, &result)) __builtin_trap();
    return result;
}

i64 reml_int_mul_checked(i64 left, i64 right) {
    // On wasm32, __builtin_mul_overflow requires the external __multi3 routine.
    // Unsigned magnitudes represent INT64_MIN and permit an overflow check before multiplication.
    u64 left_magnitude = left < 0 ? 0ULL - (u64)left : (u64)left;
    u64 right_magnitude = right < 0 ? 0ULL - (u64)right : (u64)right;
    u64 min_magnitude = 1ULL << 63;
    u64 limit = (left < 0) != (right < 0) ? min_magnitude : min_magnitude - 1;
    if (right_magnitude != 0 && left_magnitude > limit / right_magnitude)
        __builtin_trap();
    return left * right;
}

i64 reml_int_div_checked(i64 left, i64 right) {
    if (right == 0 || (left == (-9223372036854775807LL - 1LL) && right == -1))
        __builtin_trap();
    return left / right;
}

i64 reml_int_rem_checked(i64 left, i64 right) {
    if (right == 0 || (left == (-9223372036854775807LL - 1LL) && right == -1))
        __builtin_trap();
    return left % right;
}

uint64_t reml_fixed_int_checked(
    uint64_t left, uint64_t right, int32_t operation, int32_t is_unsigned, int32_t bits
) {
    uint64_t result;
    if (!reml_fixed_int_result(left, right, operation, is_unsigned, bits, &result)) {
        __builtin_trap();
    }
    return result;
}

static void *zeroed_items(isize length) {
    if (length <= 0) return (void *)0;
    usize bytes = (usize)length * sizeof(void *);
    u8 *items = (u8 *)mem_alloc(bytes);
    for (usize index = 0; index < bytes; index++) items[index] = 0;
    return items;
}

void *reml_box_i64(i64 value) {
    i64 *payload = (i64 *)mem_alloc(sizeof(i64));
    reml_set_type_tag(payload, REML_TAG_INT);
    *payload = value;
    return payload;
}

i64 reml_unbox_i64(void *payload) {
    u32 tag = reml_get_type_tag(payload);
    if (tag != REML_TAG_INT && tag != REML_TAG_UINT) __builtin_trap();
    return *(i64 *)payload;
}

void *reml_box_u64(u64 value) {
    u64 *payload = (u64 *)mem_alloc(sizeof(u64));
    reml_set_type_tag(payload, REML_TAG_UINT);
    *payload = value;
    return payload;
}

void *reml_box_bool(u8 value) {
    u8 *payload = (u8 *)mem_alloc(sizeof(u8));
    reml_set_type_tag(payload, REML_TAG_BOOL);
    *payload = value ? 1 : 0;
    return payload;
}

u8 reml_unbox_bool(void *payload) {
    if (reml_get_type_tag(payload) != REML_TAG_BOOL) __builtin_trap();
    return *(u8 *)payload;
}

void *reml_box_float(double value) {
    double *payload = (double *)mem_alloc(sizeof(double));
    reml_set_type_tag(payload, REML_TAG_FLOAT);
    *payload = value;
    return payload;
}

double reml_unbox_float(void *payload) {
    if (reml_get_type_tag(payload) != REML_TAG_FLOAT) __builtin_trap();
    return *(double *)payload;
}

void *reml_box_char(u32 value) {
    if (value > 0x10ffffu || (value >= 0xd800u && value <= 0xdfffu)) __builtin_trap();
    u32 *payload = (u32 *)mem_alloc(sizeof(u32));
    reml_set_type_tag(payload, REML_TAG_CHAR);
    *payload = value;
    return payload;
}

u32 reml_unbox_char(void *payload) {
    if (reml_get_type_tag(payload) != REML_TAG_CHAR) __builtin_trap();
    return *(u32 *)payload;
}

void *reml_box_string(reml_string value) {
    reml_string *payload = (reml_string *)mem_alloc(sizeof(reml_string));
    reml_set_type_tag(payload, REML_TAG_STRING);
    *payload = value;
    return payload;
}

reml_string reml_unbox_string(void *payload) {
    if (reml_get_type_tag(payload) != REML_TAG_STRING) __builtin_trap();
    return *(reml_string *)payload;
}

/* String-shaped Bytes whose backing data shares the reference-counted allocation. */
void *reml_wasm_box_bytes(const u8 *bytes, usize length) {
    if (length > 0x7fffffffu - sizeof(reml_string)) __builtin_trap();
    reml_string *payload = (reml_string *)mem_alloc(sizeof(reml_string) + length);
    reml_set_type_tag(payload, REML_TAG_STRING);
    u8 *data = (u8 *)(payload + 1);
    for (usize index = 0; index < length; ++index) data[index] = bytes[index];
    *payload = (reml_string){data, (isize)length};
    return payload;
}

reml_string reml_str_concat(reml_string left, reml_string right) {
    if (left.length <= 0) return right;
    if (right.length <= 0) return left;
    if (left.data == (void *)0 || right.data == (void *)0) __builtin_trap();
    isize length = left.length + right.length;
    u8 *data = (u8 *)mem_alloc((usize)length + 1u);
    for (isize index = 0; index < left.length; index++) data[index] = left.data[index];
    for (isize index = 0; index < right.length; index++) data[left.length + index] = right.data[index];
    data[length] = 0;
    reml_string result = {data, length};
    return result;
}

void *reml_str_concat_parts(
    const u8 *left_data,
    isize left_length,
    const u8 *right_data,
    isize right_length,
    isize *out_length
) {
    if (left_length < 0 || right_length < 0 || out_length == (void *)0) __builtin_trap();
    if ((left_length > 0 && left_data == (void *)0) ||
        (right_length > 0 && right_data == (void *)0)) __builtin_trap();
    isize length = left_length + right_length;
    u8 *data = (u8 *)mem_alloc((usize)length + 1u);
    for (isize index = 0; index < left_length; index++) data[index] = left_data[index];
    for (isize index = 0; index < right_length; index++) data[left_length + index] = right_data[index];
    data[length] = 0;
    *out_length = length;
    return data;
}

/* Matches runtime/native/src/string_compare.c. */
int string_eq(const reml_string *left, const reml_string *right) {
    if (left == (void *)0 || right == (void *)0) return left == right;
    if (left->length != right->length) return 0;
    for (isize index = 0; index < left->length; index++)
        if (left->data[index] != right->data[index]) return 0;
    return 1;
}

int string_compare(const reml_string *left, const reml_string *right) {
    if (left == (void *)0 || right == (void *)0) return (left != (void *)0) - (right != (void *)0);
    isize shared = left->length < right->length ? left->length : right->length;
    for (isize index = 0; index < shared; index++)
        if (left->data[index] != right->data[index])
            return (int)left->data[index] - (int)right->data[index];
    return (left->length > right->length) - (left->length < right->length);
}

static reml_sequence *sequence_new(isize length, u32 tag) {
    if (length < 0) __builtin_trap();
    usize size = sizeof(reml_sequence);
    if (tag == REML_TAG_RECORD) size = sizeof(reml_record);
    if (tag == REML_TAG_LIST) size = sizeof(reml_list_sequence);
    reml_sequence *sequence = (reml_sequence *)mem_alloc(size);
    reml_set_type_tag(sequence, tag);
    if (tag == REML_TAG_RECORD) ((reml_record *)sequence)->schema = (reml_string){0};
    if (tag == REML_TAG_LIST) ((reml_list_sequence *)sequence)->owner = (void *)0;
    sequence->len = length;
    sequence->items = (void **)zeroed_items(length);
    return sequence;
}

static void *sequence_from(isize length, void **source, u32 tag) {
    if (length > 0 && source == (void *)0) __builtin_trap();
    reml_sequence *sequence = sequence_new(length, tag);
    for (isize index = 0; index < length; index++) {
        sequence->items[index] = source[index];
        inc_ref(source[index]);
    }
    return sequence;
}

void *reml_tuple_from(isize length, void **items) {
    return sequence_from(length, items, REML_TAG_TUPLE);
}

void *reml_array_from(isize length, void **items) {
    return sequence_from(length, items, REML_TAG_ARRAY);
}

/* Matches whole values, like runtime/native/src/pattern_table.c. */
_Bool reml_pattern_table_match(const u8 *data, isize length, const u8 *table) {
    unsigned state = reml_pattern_table_start(table);
    for (isize index = 0; index < length && state != 0; ++index)
        state = reml_pattern_table_next(table, state, data[index]);
    return reml_pattern_table_accepts(table, state);
}

_Bool reml_pattern_table_match_boxed(void *value, const u8 *table) {
    if (value == (void *)0) return 0;
    if (reml_get_type_tag(value) == REML_TAG_STRING) {
        reml_string text = reml_unbox_string(value);
        return reml_pattern_table_match(text.data, text.length, table);
    }
    if (reml_get_type_tag(value) != REML_TAG_ARRAY) return 0;
    const reml_sequence *array = value;
    unsigned state = reml_pattern_table_start(table);
    for (isize index = 0; index < array->len && state != 0; ++index) {
        void *item = array->items[index];
        if (item == (void *)0 || reml_get_type_tag(item) != REML_TAG_INT) return 0;
        i64 byte = reml_unbox_i64(item);
        if (byte < 0 || byte > 255) return 0;
        state = reml_pattern_table_next(table, state, (u8)byte);
    }
    return reml_pattern_table_accepts(table, state);
}

i64 reml_array_length(void *value) {
    if (reml_get_type_tag(value) != REML_TAG_ARRAY) __builtin_trap();
    return ((reml_sequence *)value)->len;
}

void *reml_array_get(void *value, i64 index) {
    i64 length = reml_array_length(value);
    if (index < 0 || index >= length) __builtin_trap();
    return ((reml_sequence *)value)->items[index];
}

void reml_panic_raise(const char *data, i64 length);

void *reml_array_get_propagating(void *value, i64 index) {
    i64 length = reml_array_length(value);
    if (index >= 0 && index < length) return ((reml_sequence *)value)->items[index];
    const char message[] = "array index is out of bounds";
    reml_panic_raise(message, sizeof(message) - 1);
    return (void *)0;
}

void *reml_array_slice(void *value, i64 front, i64 back) {
    i64 length = reml_array_length(value);
    if (front < 0 || back < 0 || front > length || back > length - front)
        __builtin_trap();
    isize count = (isize)(length - front - back);
    void **items = ((reml_sequence *)value)->items;
    return reml_array_from(count, count == 0 ? (void *)0 : items + front);
}

void *reml_record_from(isize length, void **values) {
    return sequence_from(length, values, REML_TAG_RECORD);
}

static void *new_closure(void *env, void *code_ptr, u8 needs_call_layouts, void *creator_layouts) {
    reml_closure *closure = (reml_closure *)mem_alloc(sizeof(reml_closure));
    reml_set_type_tag(closure, REML_TAG_CLOSURE);
    closure->env = env;
    closure->code_ptr = code_ptr;
    closure->needs_call_layouts = needs_call_layouts;
    closure->creator_layouts = creator_layouts;
    inc_ref(env);
    inc_ref(creator_layouts);
    return closure;
}

void *reml_closure_new(void *env, void *code_ptr) {
    return new_closure(env, code_ptr, 0, (void *)0);
}

void *reml_closure_new_with_layouts_v1(void *env, void *code_ptr) {
    return new_closure(env, code_ptr, 1, (void *)0);
}

void *reml_closure_new_with_creator_layouts_v1(void *env, void *code_ptr, void *creator_layouts) {
    if (creator_layouts == (void *)0) __builtin_trap();
    return new_closure(env, code_ptr, 1, creator_layouts);
}

void *reml_closure_bind_creator_layouts_v1(void *value, void *invocation_layouts) {
    if (value == (void *)0 || reml_get_type_tag(value) != REML_TAG_CLOSURE)
        __builtin_trap();
    const reml_closure *closure = (const reml_closure *)value;
    if (!closure->needs_call_layouts) {
        inc_ref(value);
        return value;
    }
    void *resolved = reml_raw_layout_bundle_resolve_v2(closure->creator_layouts, invocation_layouts);
    if (resolved == (void *)0) __builtin_trap();
    void *bound = new_closure(closure->env, closure->code_ptr, 1, resolved);
    dec_ref(resolved);
    return bound;
}

void *reml_call_with_layouts_v1(void *callee, i64 argc, void **argv, void *layouts) {
    if (callee == (void *)0 || reml_get_type_tag(callee) != REML_TAG_CLOSURE)
        __builtin_trap();
    reml_closure *closure = (reml_closure *)callee;
    if (closure->code_ptr == (void *)0) __builtin_trap();
    if (closure->needs_call_layouts) {
        typedef void *(*layout_closure_fn)(void *, i64, void **, void *);
        layout_closure_fn call = (layout_closure_fn)closure->code_ptr;
        if (closure->creator_layouts != (void *)0) {
            void *resolved = reml_raw_layout_bundle_resolve_v2(closure->creator_layouts, layouts);
            if (resolved == (void *)0) __builtin_trap();
            void *result = call(closure->env, argc, argv, resolved);
            dec_ref(resolved);
            return result;
        }
        if (layouts == (void *)0) __builtin_trap();
        return call(closure->env, argc, argv, layouts);
    }
    typedef void *(*closure_fn)(void *, i64, void **);
    return ((closure_fn)closure->code_ptr)(closure->env, argc, argv);
}

void *reml_call(void *callee, i64 argc, void **argv) {
    return reml_call_with_layouts_v1(callee, argc, argv, (void *)0);
}

void *reml_call_propagating(void *callee, i64 argc, void **argv) {
    return reml_call(callee, argc, argv);
}

void *reml_call_with_layouts_propagating_v1(void *callee, i64 argc, void **argv, void *layouts) {
    return reml_call_with_layouts_v1(callee, argc, argv, layouts);
}

void *reml_raw_layout_bundle_new_v2(int64_t count) {
    if (count <= 0 || count > REML_RAW_LAYOUT_BUNDLE_MAX_ENTRIES) return (void *)0;
    reml_layout_bundle *bundle = mem_alloc(
        sizeof(reml_layout_bundle) + (usize)count * sizeof(reml_raw_type_layout_v2_t));
    reml_set_type_tag(bundle, REML_TAG_RAW_LAYOUT_BUNDLE);
    bundle->count = count;
    for (int64_t index = 0; index < count; index++) {
        bundle->layouts[index].schema_version = 0;
    }
    return bundle;
}

static reml_raw_type_layout_v2_t *layout_bundle_slot(void *owner, int64_t index) {
    if (owner == (void *)0 || reml_get_type_tag(owner) != REML_TAG_RAW_LAYOUT_BUNDLE)
        return (void *)0;
    reml_layout_bundle *bundle = owner;
    if (index < 0 || index >= bundle->count) return (void *)0;
    return &bundle->layouts[index];
}

bool reml_raw_layout_bundle_set_v2(
    void *owner, int64_t index, uint64_t size, uint64_t align, bool copyable, uint8_t carrier_kind
) {
    reml_raw_type_layout_v2_t *layout = layout_bundle_slot(owner, index);
    return layout != (void *)0
        && reml_raw_layout_init_v2(layout, size, align, copyable, carrier_kind);
}

bool reml_raw_layout_bundle_get_v2(
    void *owner, int64_t index, reml_raw_type_layout_v2_t *out_layout
) {
    const reml_raw_type_layout_v2_t *layout = layout_bundle_slot(owner, index);
    if (layout == (void *)0 || out_layout == (void *)0
        || layout->schema_version != REML_RAW_TYPE_LAYOUT_SCHEMA_V2) {
        return false;
    }
    *out_layout = *layout;
    return true;
}

bool reml_raw_layout_bundle_copy_v2(
    void *destination, int64_t destination_index, void *source, int64_t source_index
) {
    reml_raw_type_layout_v2_t layout;
    return reml_raw_layout_bundle_get_v2(source, source_index, &layout)
        && reml_raw_layout_bundle_set_v2(
            destination, destination_index, layout.size, layout.align,
            layout.copyable != 0, layout.carrier_kind);
}

void *reml_raw_layout_bundle_resolve_v2(void *creator, void *invocation) {
    if (creator == (void *)0 || reml_get_type_tag(creator) != REML_TAG_RAW_LAYOUT_BUNDLE)
        return (void *)0;
    reml_layout_bundle *fixed = creator;
    if (invocation == (void *)0) {
        if (!reml_raw_layout_merge_v2(NULL, fixed->layouts, NULL, fixed->count))
            return (void *)0;
        inc_ref(creator);
        return creator;
    }
    if (reml_get_type_tag(invocation) != REML_TAG_RAW_LAYOUT_BUNDLE)
        return (void *)0;
    reml_layout_bundle *supplied = invocation;
    if (supplied->count != fixed->count) return (void *)0;
    reml_layout_bundle *resolved = reml_raw_layout_bundle_new_v2(fixed->count);
    if (resolved == (void *)0) return (void *)0;
    if (!reml_raw_layout_merge_v2(resolved->layouts, fixed->layouts, supplied->layouts, fixed->count)) {
        dec_ref(resolved);
        return (void *)0;
    }
    return resolved;
}

void *reml_tuple_get(void *payload, isize index) {
    reml_sequence *sequence = (reml_sequence *)payload;
    if (reml_get_type_tag(payload) != REML_TAG_TUPLE || index < 0 || index >= sequence->len)
        __builtin_trap();
    return sequence->items[index];
}

static reml_sequence *list_sequence(void *list) {
    if (list == (void *)0) return (void *)0;
    u32 tag = reml_get_type_tag(list);
    if (tag != REML_TAG_LIST && tag != REML_TAG_ARRAY) __builtin_trap();
    return (reml_sequence *)list;
}

void *reml_list_from_values_v1(i64 length, void **values) {
    if (length < 0 || length > __INTPTR_MAX__) __builtin_trap();
    return sequence_from((isize)length, values, REML_TAG_LIST);
}

i64 reml_std_collections_list_len(void *list) {
    const reml_sequence *sequence = list_sequence(list);
    return sequence == (void *)0 ? 0 : sequence->len;
}

i64 std_u002Ecollections_u002Elist_u002Elength(void *list) {
    return reml_std_collections_list_len(list);
}

void *reml_list_index_v1(void *list, i64 index) {
    if (index < 0 || index >= reml_std_collections_list_len(list)) __builtin_trap();
    return list_sequence(list)->items[index];
}

void *reml_list_index_propagating_v1(void *list, i64 index) {
    if (index >= 0 && index < reml_std_collections_list_len(list))
        return list_sequence(list)->items[index];
    const char message[] = "List index is out of range";
    reml_panic_raise(message, sizeof(message) - 1);
    return (void *)0;
}

void *reml_list_slice_v1(void *list, i64 front, i64 back) {
    i64 length = reml_std_collections_list_len(list);
    if (front < 0 || back < 0 || front > length || back > length - front) __builtin_trap();
    isize count = (isize)(length - front - back);
    if (count == 0) return sequence_from(0, (void *)0, REML_TAG_LIST);
    void *owner = list;
    if (reml_get_type_tag(list) == REML_TAG_LIST) {
        void *root = ((reml_list_sequence *)list)->owner;
        if (root != (void *)0) owner = root;
    }
    reml_list_sequence *view = (reml_list_sequence *)mem_alloc(sizeof(reml_list_sequence));
    reml_set_type_tag(view, REML_TAG_LIST);
    view->sequence = (reml_sequence){count, list_sequence(list)->items + front};
    view->owner = owner;
    inc_ref(owner);
    return view;
}

void *reml_std_collections_list_empty(void) {
    return sequence_from(0, (void *)0, REML_TAG_LIST);
}

void *reml_std_collections_list_singleton(void *value) {
    return sequence_from(1, &value, REML_TAG_LIST);
}

void *reml_std_collections_list_append(void *left, void *right) {
    const reml_sequence *parts[2] = {list_sequence(left), list_sequence(right)};
    isize left_length = parts[0] == (void *)0 ? 0 : parts[0]->len;
    isize right_length = parts[1] == (void *)0 ? 0 : parts[1]->len;
    if (left_length > __INTPTR_MAX__ - right_length) __builtin_trap();
    reml_sequence *result = sequence_new(left_length + right_length, REML_TAG_LIST);
    isize next = 0;
    for (usize part = 0; part < 2; part++) {
        if (parts[part] == (void *)0) continue;
        for (isize index = 0; index < parts[part]->len; index++) {
            void *item = parts[part]->items[index];
            inc_ref(item);
            result->items[next++] = item;
        }
    }
    return result;
}

_Bool std_u002Ecollections_u002Elist_u002Eis_empty(void *list) {
    const reml_sequence *sequence = list_sequence(list);
    return sequence == (void *)0 || sequence->len == 0;
}

void *std_u002Ecollections_u002Elist_u002Epop_front(void *list) {
    const reml_sequence *sequence = list_sequence(list);
    if (sequence == (void *)0 || sequence->len == 0) return (void *)0;

    void *tail = reml_list_slice_v1(list, 1, 0);
    void *fields[2] = {sequence->items[0], tail};
    // Wasm LLVMのnullableなOption ABIでは、Someはtupleの所有ポインタを直接返す。
    void *result = reml_tuple_from(2, fields);
    dec_ref(tail);
    return result;
}

void *reml_adt_new(int tag, void *payload) {
    reml_adt *value = (reml_adt *)mem_alloc(sizeof(reml_adt));
    reml_set_type_tag(value, REML_TAG_ADT);
    value->tag = tag;
    value->payload = payload;
    value->name = (reml_string){0};
    inc_ref(payload);
    return value;
}

int reml_is_ctor_tag(void *payload, int tag) {
    return payload != (void *)0 && reml_get_type_tag(payload) == REML_TAG_ADT
        && ((reml_adt *)payload)->tag == tag;
}

void *reml_adt_payload(void *payload) {
    if (payload == (void *)0) return (void *)0;
    if (reml_get_type_tag(payload) != REML_TAG_ADT) __builtin_trap();
    return ((reml_adt *)payload)->payload;
}

_Bool reml_is_ctor_Ok(void *payload) { return reml_is_ctor_tag(payload, 0); }
_Bool reml_is_ctor_Err(void *payload) { return reml_is_ctor_tag(payload, 1); }

void *reml_ctor_payload_Ok(void *payload) {
    if (!reml_is_ctor_Ok(payload)) __builtin_trap();
    return reml_adt_payload(payload);
}

void *reml_take_ctor_payload_Ok(void *value) {
    void *payload = reml_ctor_payload_Ok(value);
    inc_ref(payload);
    dec_ref(value);
    return payload;
}

void *reml_ctor_payload_Err(void *payload) {
    if (!reml_is_ctor_Err(payload)) __builtin_trap();
    return reml_adt_payload(payload);
}

void *reml_ctor_payload_Some(void *value) {
    if (value == (void *)0) __builtin_trap();
    return value;
}

void *reml_take_ctor_payload_Some(void *value) {
    return reml_ctor_payload_Some(value);
}

/* Checked math uses the same fixed-integer operation as ordinary Wasm arithmetic. */
static void *math_result(int tag, void *payload) {
    void *result = reml_adt_new(tag, payload);
    dec_ref(payload);
    return result;
}

static void *checked_integer_result(
    u64 left, u64 right, int operation, int is_unsigned, int bits
) {
    u64 value;
    if (operation == REML_FIXED_INT_DIV && right == 0) {
        return math_result(1, reml_adt_new(0, (void *)0)); /* DivisionByZero */
    }
    if (operation == REML_FIXED_INT_POW && (i64)right < 0) {
        return math_result(1, reml_adt_new(2, (void *)0)); /* NegativeExponent */
    }
    if ((operation == REML_FIXED_INT_SHL || operation == REML_FIXED_INT_SHR) && right >= (u64)bits) {
        return math_result(1, reml_adt_new(3, (void *)0)); /* InvalidShiftCount */
    }
    if (!reml_fixed_int_result(left, right, operation, is_unsigned, bits, &value)) {
        return math_result(1, reml_adt_new(1, (void *)0)); /* Overflow */
    }
    return math_result(0, is_unsigned ? reml_box_u64(value) : reml_box_i64((i64)value));
}

#define DEFINE_CHECKED_INTEGER(NAME, OP) \
    void *reml_std_math_checked_##NAME##_i64_v1(i64 left, i64 right) { \
        return checked_integer_result((u64)left, (u64)right, OP, 0, 64); \
    } \
    void *reml_std_math_checked_##NAME##_u64_v1(u64 left, u64 right) { \
        return checked_integer_result(left, right, OP, 1, 64); \
    } \
    void *reml_std_math_checked_##NAME##_fixed_v1(u64 left, u64 right, int is_unsigned, int bits) { \
        return checked_integer_result(left, right, OP, is_unsigned, bits); \
    }

DEFINE_CHECKED_INTEGER(add, REML_FIXED_INT_ADD)
DEFINE_CHECKED_INTEGER(sub, REML_FIXED_INT_SUB)
DEFINE_CHECKED_INTEGER(mul, REML_FIXED_INT_MUL)
DEFINE_CHECKED_INTEGER(div, REML_FIXED_INT_DIV)

#undef DEFINE_CHECKED_INTEGER

void *reml_std_math_checked_pow_fixed_v1(u64 value, i64 count, int is_unsigned, int bits) {
    return checked_integer_result(value, (u64)count, REML_FIXED_INT_POW, is_unsigned, bits);
}

void *reml_std_math_checked_shl_fixed_v1(u64 value, i64 count, int is_unsigned, int bits) {
    return checked_integer_result(value, (u64)count, REML_FIXED_INT_SHL, is_unsigned, bits);
}

void *reml_std_math_checked_shr_fixed_v1(u64 value, i64 count, int is_unsigned, int bits) {
    return checked_integer_result(value, (u64)count, REML_FIXED_INT_SHR, is_unsigned, bits);
}

/* Match the stable ClampError tags and preserve a NaN input when bounds are valid. */
static int clamp_error_tag(double lower, double upper) {
    if (lower != lower || upper != upper) return 1; /* NaNBound */
    if (lower > upper) return 0; /* ReversedBounds */
    return -1;
}

static double clamp_valid_value(double value, double lower, double upper) {
    if (value < lower) return lower;
    if (value > upper) return upper;
    return value;
}

void *reml_std_math_checked_clamp_v1(double value, double lower, double upper) {
    int tag = clamp_error_tag(lower, upper);
    if (tag >= 0) return math_result(1, reml_adt_new(tag, (void *)0));
    return math_result(0, reml_box_float(clamp_valid_value(value, lower, upper)));
}

double std_u002Emath_u002Eclamp(double value, double lower, double upper) {
    int tag = clamp_error_tag(lower, upper);
    if (tag < 0) return clamp_valid_value(value, lower, upper);
    static const char reversed[] = "std.math.clamp: lower bound exceeds upper bound";
    static const char nan[] = "std.math.clamp: a bound is NaN";
    if (tag == 0) {
        reml_panic_raise(reversed, sizeof(reversed) - 1);
    } else {
        reml_panic_raise(nan, sizeof(nan) - 1);
    }
    return __builtin_nan("");
}

void reml_source_metadata_register_adt(void *value, const char *name, i64 length) {
    if (value != (void *)0 && reml_get_type_tag(value) == REML_TAG_ADT)
        ((reml_adt *)value)->name = (reml_string){(const u8 *)name, (isize)length};
}

void reml_source_metadata_register_record(void *value, const char *schema, i64 length) {
    if (value != (void *)0 && reml_get_type_tag(value) == REML_TAG_RECORD)
        ((reml_record *)value)->schema = (reml_string){(const u8 *)schema, (isize)length};
}

#include "portable_panic.inc"
#include "portable_launch_capabilities.inc"

static int reml_wasm_parse_identifier_byte(u8 byte, int first) {
    if ((byte >= (u8)'a' && byte <= (u8)'z') ||
        (byte >= (u8)'A' && byte <= (u8)'Z') || byte == (u8)'_') return 1;
    return !first && byte >= (u8)'0' && byte <= (u8)'9';
}

static int reml_wasm_parse_eval(
    const reml_wasm_parse_parser *parser,
    const u8 *input,
    isize length,
    isize *cursor,
    i64 *steps,
    i64 max_steps
) {
    if (parser == (void *)0 || parser->magic != REML_WASM_PARSE_MAGIC ||
        length < 0 || cursor == (void *)0 || steps == (void *)0) return -2;
    if (*steps >= max_steps) return -4;
    *steps += 1;
    if (parser->kind == REML_WASM_PARSE_IDENTIFIER) {
        isize offset = *cursor;
        if (offset >= length || !reml_wasm_parse_identifier_byte(input[offset], 1)) return 0;
        offset += 1;
        while (offset < length && reml_wasm_parse_identifier_byte(input[offset], 0)) {
            if (*steps >= max_steps) return -4;
            *steps += 1;
            offset += 1;
        }
        *cursor = offset;
        return 1;
    }
    if (parser->kind == REML_WASM_PARSE_MANY) {
        while (*cursor < length) {
            isize before = *cursor;
            int status = reml_wasm_parse_eval(
                parser->child, input, length, cursor, steps, max_steps
            );
            if (status < 0) return status;
            if (status == 0) {
                *cursor = before;
                break;
            }
            if (*cursor <= before) return -5;
        }
        return 1;
    }
    return -2;
}

reml_wasm_parse_parser *reml_std_parse_identifier_v1(void) {
    reml_wasm_parse_parser *parser =
        (reml_wasm_parse_parser *)mem_alloc(sizeof(reml_wasm_parse_parser));
    parser->magic = REML_WASM_PARSE_MAGIC;
    parser->generation = 1;
    parser->kind = REML_WASM_PARSE_IDENTIFIER;
    parser->child = (void *)0;
    return parser;
}

reml_wasm_parse_parser *reml_std_parse_many(reml_wasm_parse_parser *child) {
    if (child == (void *)0 || child->magic != REML_WASM_PARSE_MAGIC) return (void *)0;
    reml_wasm_parse_parser *parser =
        (reml_wasm_parse_parser *)mem_alloc(sizeof(reml_wasm_parse_parser));
    parser->magic = REML_WASM_PARSE_MAGIC;
    parser->generation = 1;
    parser->kind = REML_WASM_PARSE_MANY;
    parser->child = child;
    return parser;
}

const reml_wasm_parse_run_config *reml_std_parse_run_config_default(void) {
    return &reml_wasm_parse_default_config;
}

reml_wasm_parse_result reml_std_parse_run(
    reml_wasm_parse_parser *parser,
    const reml_string *input,
    const reml_wasm_parse_run_config *config
) {
    reml_wasm_parse_result result = {(void *)0, (void *)0};
    if (parser == (void *)0 || input == (void *)0 || input->length < 0 ||
        (input->length > 0 && input->data == (void *)0)) return result;
    if (config == (void *)0) config = &reml_wasm_parse_default_config;
    if (input->length > config->max_input_bytes || config->max_steps <= 0) {
        result.diagnostics = (void *)4;
        return result;
    }
    isize cursor = 0;
    i64 steps = 0;
    int status = reml_wasm_parse_eval(
        parser, input->data, input->length, &cursor, &steps, config->max_steps
    );
    if (status == 1) result.value = &reml_wasm_parse_unit;
    else if (status < 0) result.diagnostics = (void *)(usize)(-status);
    else result.diagnostics = (void *)1;
    return result;
}

void reml_std_parse_parser_release(reml_wasm_parse_parser *parser) {
    if (parser == (void *)0 || parser->magic != REML_WASM_PARSE_MAGIC) return;
    parser->magic = 0;
    mem_free(parser);
}

/* Versioned serialized-plan/session ABI used by Core Wasm provider validation.
 * plan[0]: 1=identifier, 2=many(identifier). No host callback is accepted. */
u64 reml_std_parse_wasm_session_new_v1(
    const u8 *plan,
    isize plan_length,
    const u8 *input,
    isize input_length,
    i64 max_steps
) {
    if (plan == (void *)0 || plan_length != 1 || input_length < 0 ||
        (input_length > 0 && input == (void *)0) || max_steps <= 0 ||
        (plan[0] != 1 && plan[0] != 2)) return 0;
    reml_wasm_parse_parser identifier = {
        REML_WASM_PARSE_MAGIC, 1, REML_WASM_PARSE_IDENTIFIER, (void *)0
    };
    reml_wasm_parse_parser many = {
        REML_WASM_PARSE_MAGIC, 1, REML_WASM_PARSE_MANY, &identifier
    };
    isize cursor = 0;
    i64 steps = 0;
    int status = reml_wasm_parse_eval(
        plan[0] == 1 ? &identifier : &many,
        input,
        input_length,
        &cursor,
        &steps,
        max_steps
    );
    for (u32 index = 0; index < REML_WASM_PARSE_SESSION_CAPACITY; index++) {
        reml_wasm_parse_session_slot *slot = &reml_wasm_parse_sessions[index];
        if (!slot->occupied) {
            slot->generation += 1;
            if (slot->generation == 0) slot->generation = 1;
            slot->occupied = 1;
            slot->status = status;
            return ((u64)slot->generation << 32) | (u64)(index + 1);
        }
    }
    return 0;
}

i64 reml_std_parse_wasm_session_status_v1(u64 handle) {
    u32 slot_id = (u32)handle;
    u32 generation = (u32)(handle >> 32);
    if (slot_id == 0 || slot_id > REML_WASM_PARSE_SESSION_CAPACITY) return -3;
    reml_wasm_parse_session_slot *slot = &reml_wasm_parse_sessions[slot_id - 1];
    if (!slot->occupied || slot->generation != generation) return -3;
    return slot->status;
}

i64 reml_std_parse_wasm_session_dispose_v1(u64 handle) {
    u32 slot_id = (u32)handle;
    u32 generation = (u32)(handle >> 32);
    if (slot_id == 0 || slot_id > REML_WASM_PARSE_SESSION_CAPACITY) return -3;
    reml_wasm_parse_session_slot *slot = &reml_wasm_parse_sessions[slot_id - 1];
    if (!slot->occupied || slot->generation != generation) return -3;
    slot->occupied = 0;
    slot->status = 0;
    return 0;
}

int reml_std_parse_wasm_provider_selftest_v1(void) {
    const u8 identifier_plan[] = {1};
    const u8 many_plan[] = {2};
    const u8 invalid_plan[] = {9};
    const u8 identifier[] = {'a', 'l', 'p', 'h', 'a'};
    const u8 invalid_input[] = {'1'};
    if (reml_std_parse_wasm_session_new_v1(invalid_plan, 1, identifier, 5, 64) != 0) return 1;
    u64 handle = reml_std_parse_wasm_session_new_v1(identifier_plan, 1, identifier, 5, 64);
    if (handle == 0 || reml_std_parse_wasm_session_status_v1(handle) != 1) return 2;
    if (reml_std_parse_wasm_session_dispose_v1(handle) != 0) return 3;
    if (reml_std_parse_wasm_session_status_v1(handle) != -3) return 4;
    if (reml_std_parse_wasm_session_dispose_v1(handle) != -3) return 5;
    u64 failure = reml_std_parse_wasm_session_new_v1(
        identifier_plan, 1, invalid_input, 1, 64
    );
    if (failure == 0 || reml_std_parse_wasm_session_status_v1(failure) != 0) return 6;
    if (reml_std_parse_wasm_session_dispose_v1(failure) != 0) return 7;
    u64 budget = reml_std_parse_wasm_session_new_v1(many_plan, 1, identifier, 5, 1);
    if (budget == 0 || reml_std_parse_wasm_session_status_v1(budget) != -4) return 8;
    if (reml_std_parse_wasm_session_dispose_v1(budget) != 0) return 9;
    u64 replacement = reml_std_parse_wasm_session_new_v1(identifier_plan, 1, identifier, 5, 64);
    if (replacement == 0 || replacement == handle) return 10;
    if (reml_std_parse_wasm_session_status_v1(handle) != -3) return 11;
    if (reml_std_parse_wasm_session_dispose_v1(replacement) != 0) return 12;
    return 0;
}

/* Linker-GC removes this probe from published modules. Runtime tests export it explicitly. */
int reml_portable_runtime_selftest(void) {
    usize settled_cursor = 0;
    for (int iteration = 0; iteration < 10000; iteration++) {
        void *left = reml_box_i64(iteration);
        void *right = reml_box_i64(iteration + 1);
        void *items[2] = {left, right};
        void *tuple = reml_tuple_from(2, items);
        dec_ref(left);
        dec_ref(right);
        if (reml_unbox_i64(reml_tuple_get(tuple, 0)) != iteration) return 1;
        if (reml_unbox_i64(reml_tuple_get(tuple, 1)) != iteration + 1) return 2;
        dec_ref(tuple);

        void *empty = reml_std_collections_list_empty();
        if (!std_u002Ecollections_u002Elist_u002Eis_empty(empty) ||
            std_u002Ecollections_u002Elist_u002Epop_front(empty) != (void *)0)
            return 5;
        dec_ref(empty);

        void *value = reml_box_i64(iteration);
        void *list = reml_std_collections_list_singleton(value);
        dec_ref(value);
        if (std_u002Ecollections_u002Elist_u002Eis_empty(list)) return 6;
        void *popped = std_u002Ecollections_u002Elist_u002Epop_front(list);
        dec_ref(list);
        if (reml_unbox_i64(reml_tuple_get(popped, 0)) != iteration) return 7;
        if (!std_u002Ecollections_u002Elist_u002Eis_empty(reml_tuple_get(popped, 1)))
            return 8;
        dec_ref(popped);

        void *first = reml_box_i64(iteration);
        void *second = reml_box_i64(iteration + 1);
        void *array_items[2] = {first, second};
        void *array = reml_array_from(2, array_items);
        dec_ref(first);
        dec_ref(second);
        void *pair = std_u002Ecollections_u002Elist_u002Epop_front(array);
        dec_ref(array);
        void *rest = std_u002Ecollections_u002Elist_u002Epop_front(reml_tuple_get(pair, 1));
        dec_ref(pair);
        if (reml_unbox_i64(reml_tuple_get(rest, 0)) != iteration + 1) return 9;
        dec_ref(rest);

        if (iteration == 0) settled_cursor = heap_cursor;
        else if (heap_cursor != settled_cursor) return 3;
    }
    return free_list == (void *)0 ? 4 : 0;
}
