/* Initial generated-shape adapter between Reml's private layout and Canonical ABI. */
#include "portable_panic_report.h"

typedef unsigned char u8;
typedef unsigned int u32;
extern void *mem_alloc(u32 size);
extern void mem_free(void *pointer);
extern int reml_core_entry_v1(void);
extern unsigned long long reml_wasm_panic_report_v1(void);
extern void *reml_box_i64(long long value);
extern long long reml_unbox_i64(void *payload);
extern void *reml_list_from_values_v1(long long length, void **items);
extern long long reml_std_collections_list_len(void *value);
extern void *reml_list_index_v1(void *value, long long index);
extern void dec_ref(void *payload);
extern void *echo_list(void *value);
extern void *reml_record_from(int length, void **items);
extern void *echo_record(void *value);
extern void *reml_adt_new(int tag, void *payload);
extern int reml_is_ctor_tag(void *payload, int tag);
extern void *reml_adt_payload(void *payload);
extern void *echo_variant(void *value);
extern void *echo_option(void *value);
extern void *echo_result(void *value);

#ifdef REML_WASM_LAUNCH_CAPABILITIES
extern u8 *reml_wasm_prepare_launch_grants_v1(u32 length);
extern void reml_wasm_seal_launch_grants_v1(void);
extern unsigned long long reml_panic_generation(void);
extern int reml_wasm_panic_finish_v1(void);
extern long long echo_int(long long value);
extern u32 reml_component_echo_string(u32 pointer, u32 length);

u32 reml_component_prepare_launch_grants(u32 pointer, u32 length) {
    if (length == 0) return 0;
    u8 *destination = reml_wasm_prepare_launch_grants_v1(length);
    if (destination) {
        const u8 *source = (const u8 *)pointer;
        for (u32 index = 0; index < length; ++index)
            destination[index] = source[index];
        reml_wasm_seal_launch_grants_v1();
    }
    mem_free((void *)pointer);
    return destination != (void *)0;
}

static int direct_call_failed(void *input) {
    if (reml_panic_generation() == 0) return 0;
    dec_ref(input);
    return 1;
}
#endif

typedef struct {
    int len;
    void **items;
} reml_sequence;

u32 reml_component_realloc(u32 old_pointer, u32 old_size, u32 alignment, u32 new_size) {
    (void)alignment;
    if (new_size == 0u) return 0u;
    u8 *result = (u8 *)mem_alloc(new_size);
    if (old_pointer != 0u) {
        u32 copied = old_size < new_size ? old_size : new_size;
        for (u32 index = 0; index < copied; index++)
            result[index] = ((u8 *)old_pointer)[index];
    }
    return (u32)result;
}

void reml_component_initialize(void) {}

/* Canonical ABI の文字列とリストはポインターと要素数の組で表す。 */
typedef struct {
    u8 kind;
    const u8 *message;
    u32 length;
    u8 truncated;
} component_failure;

typedef struct {
    u8 origin;
    component_failure primary;
    component_failure *cleanup_failures;
    u32 cleanup_count;
    u8 cleanup_truncated;
} component_run_failure;

typedef struct {
    u8 kind;
    union {
        int status;
        component_run_failure failure;
    } payload;
} component_run_result;

_Static_assert(sizeof(component_failure) == 16, "WIT failure のメモリ表現");
_Static_assert(sizeof(component_run_failure) == 32, "WIT run-failure のメモリ表現");
_Static_assert(sizeof(component_run_result) == 36, "WIT result のメモリ表現");

static component_run_result run_result;

static const u8 *read_failure(
    const u8 *entry, const u8 *end, component_failure *failure, u8 *kind
) {
    if (end - entry < PANIC_ENTRY_HEADER) __builtin_trap();
    *kind = entry[0] & ~PANIC_TEXT_TRUNCATED;
    failure->kind = *kind == PANIC_CAPABILITY_DENIED ? 2u : *kind != 0;
    failure->length = entry[1] | ((u32)entry[2] << 8);
    failure->truncated = (entry[0] & PANIC_TEXT_TRUNCATED) != 0;
    entry += PANIC_ENTRY_HEADER;
    if ((u32)(end - entry) < failure->length) __builtin_trap();
    failure->message = entry;
    return entry + failure->length;
}

static int read_run_failure(unsigned long long report, component_run_failure *failure) {
    u32 length = (u32)(report >> 32);
    if (length == 0) return 0;
    if (length > PANIC_REPORT_LIMIT) __builtin_trap();
    const u8 *entry = (const u8 *)(u32)report;
    const u8 *end = entry + length;
    u8 flags = *entry++;
    if (flags & ~(PANIC_PRIMARY_CLEANUP | PANIC_REPORT_TRUNCATED)) __builtin_trap();

    u8 kind;
    entry = read_failure(entry, end, &failure->primary, &kind);
    if (kind != 0 && kind != PANIC_CAPABILITY_DENIED &&
        !(kind == PANIC_PRIMARY_ERROR && (flags & PANIC_PRIMARY_CLEANUP)))
        __builtin_trap();
    failure->origin = kind != PANIC_PRIMARY_ERROR && (flags & PANIC_PRIMARY_CLEANUP);
    failure->cleanup_truncated = (flags & PANIC_REPORT_TRUNCATED) != 0;
    failure->cleanup_count = 0;
    failure->cleanup_failures = (void *)0;
    if (entry != end) {
        u32 capacity = (u32)(end - entry) / PANIC_ENTRY_HEADER;
        failure->cleanup_failures = mem_alloc(capacity * sizeof(component_failure));
        while (entry != end) {
            component_failure *next = &failure->cleanup_failures[failure->cleanup_count];
            entry = read_failure(entry, end, next, &kind);
            if (kind != 0 && kind != PANIC_CLEANUP_ERROR && kind != PANIC_CAPABILITY_DENIED)
                __builtin_trap();
            ++failure->cleanup_count;
        }
    }
    return 1;
}

u32 reml_component_run(void) {
    int status = reml_core_entry_v1();
    run_result.kind = read_run_failure(reml_wasm_panic_report_v1(), &run_result.payload.failure);
    if (!run_result.kind) run_result.payload.status = status;
    return (u32)&run_result;
}

void reml_component_run_post_return(u32 pointer) {
    component_run_result *result = (component_run_result *)pointer;
    if (result->kind == 1) {
        mem_free(result->payload.failure.cleanup_failures);
        result->payload.failure.cleanup_failures = (void *)0;
    }
}

u32 reml_component_echo_list(u32 pointer, u32 length) {
    if (length > 0x1fffffffu) __builtin_trap();
    long long *input_values = (long long *)pointer;
    void **boxed = (void **)mem_alloc(length * 4u);
    for (u32 index = 0; index < length; index++)
        boxed[index] = reml_box_i64(input_values[index]);
    void *input = reml_list_from_values_v1(length, boxed);
    for (u32 index = 0; index < length; index++) dec_ref(boxed[index]);
    mem_free(boxed);

    void *output = echo_list(input);
#ifdef REML_WASM_LAUNCH_CAPABILITIES
    if (direct_call_failed(input)) return 0;
#endif
    long long output_length = reml_std_collections_list_len(output);
    if (output_length < 0 || output_length > 0x1fffffffu) __builtin_trap();
    u32 output_pointer = (u32)mem_alloc((u32)output_length * 8u);
    long long *output_values = (long long *)output_pointer;
    for (long long index = 0; index < output_length; index++)
        output_values[index] = reml_unbox_i64(reml_list_index_v1(output, index));

    u32 *return_area = (u32 *)mem_alloc(8u);
    return_area[0] = output_pointer;
    return_area[1] = (u32)output_length;
    dec_ref(input);
    return (u32)return_area;
}

u32 reml_component_echo_record(long long x, long long y) {
    void *fields[2] = {reml_box_i64(x), reml_box_i64(y)};
    void *input = reml_record_from(2, fields);
    dec_ref(fields[0]);
    dec_ref(fields[1]);
    reml_sequence *output = (reml_sequence *)echo_record(input);
#ifdef REML_WASM_LAUNCH_CAPABILITIES
    if (direct_call_failed(input)) return 0;
#endif
    if (output->len != 2) __builtin_trap();
    long long *return_area = (long long *)mem_alloc(16u);
    return_area[0] = reml_unbox_i64(output->items[0]);
    return_area[1] = reml_unbox_i64(output->items[1]);
    dec_ref(input);
    return (u32)return_area;
}

static u32 tagged_i64_return(void *output, int first_tag, int second_tag) {
    u32 *return_area = (u32 *)mem_alloc(16u);
    if (reml_is_ctor_tag(output, first_tag)) {
        ((u8 *)return_area)[0] = 0u;
        ((long long *)((u8 *)return_area + 8u))[0] =
            reml_unbox_i64(reml_adt_payload(output));
    } else if (reml_is_ctor_tag(output, second_tag)) {
        ((u8 *)return_area)[0] = 1u;
        void *payload = reml_adt_payload(output);
        if (payload != (void *)0)
            ((long long *)((u8 *)return_area + 8u))[0] = reml_unbox_i64(payload);
    } else {
        __builtin_trap();
    }
    return (u32)return_area;
}

u32 reml_component_echo_variant(u32 tag, long long payload) {
    void *boxed = tag == 0u ? reml_box_i64(payload) : (void *)0;
    void *input = reml_adt_new((int)tag, boxed);
    dec_ref(boxed);
    void *output = echo_variant(input);
#ifdef REML_WASM_LAUNCH_CAPABILITIES
    if (direct_call_failed(input)) return 0;
#endif
    u32 result = tagged_i64_return(output, 0, 1);
    dec_ref(input);
    return result;
}

u32 reml_component_echo_option(u32 tag, long long payload) {
    int internal_tag = tag == 0u ? 1 : 0;
    void *boxed = tag == 0u ? (void *)0 : reml_box_i64(payload);
    void *input = reml_adt_new(internal_tag, boxed);
    dec_ref(boxed);
    void *output = echo_option(input);
#ifdef REML_WASM_LAUNCH_CAPABILITIES
    if (direct_call_failed(input)) return 0;
#endif
    u32 *return_area = (u32 *)mem_alloc(16u);
    if (reml_is_ctor_tag(output, 1)) {
        ((u8 *)return_area)[0] = 0u;
    } else if (reml_is_ctor_tag(output, 0)) {
        ((u8 *)return_area)[0] = 1u;
        ((long long *)((u8 *)return_area + 8u))[0] =
            reml_unbox_i64(reml_adt_payload(output));
    } else {
        __builtin_trap();
    }
    dec_ref(input);
    return (u32)return_area;
}

u32 reml_component_echo_result(u32 tag, long long payload) {
    void *boxed = reml_box_i64(payload);
    void *input = reml_adt_new((int)tag, boxed);
    dec_ref(boxed);
    void *output = echo_result(input);
#ifdef REML_WASM_LAUNCH_CAPABILITIES
    if (direct_call_failed(input)) return 0;
#endif
    u32 result = tagged_i64_return(output, 0, 1);
    dec_ref(input);
    return result;
}

#ifdef REML_WASM_LAUNCH_CAPABILITIES
/* 各成功値のアラインメントで、共通の失敗レコードの開始位置が決まる。 */
typedef struct {
    u8 kind;
    union {
        long long alignment;
        component_run_failure failure;
    } payload;
} component_aligned_result;

_Static_assert(__builtin_offsetof(component_aligned_result, payload) == 8,
               "8バイト境界の WIT result のメモリ表現");

static component_run_result result_align4;
static component_aligned_result result_align8;

static void direct_result(u8 *kind, component_run_failure *payload, const void *output, u32 length) {
    reml_wasm_panic_finish_v1();
    *kind = read_run_failure(reml_wasm_panic_report_v1(), payload);
    if (!*kind) {
        const u8 *source = output;
        u8 *destination = (u8 *)payload;
        for (u32 index = 0; index < length; ++index)
            destination[index] = source[index];
    }
}

static u32 direct_aggregate_result(u32 output, u32 length, u32 alignment) {
    if (alignment == 4u) {
        direct_result(&result_align4.kind, &result_align4.payload.failure, (void *)output, length);
        mem_free((void *)output);
        return (u32)&result_align4;
    }
    direct_result(&result_align8.kind, &result_align8.payload.failure, (void *)output, length);
    mem_free((void *)output);
    return (u32)&result_align8;
}

u32 reml_component_guarded_echo_int(long long value) {
    reml_wasm_seal_launch_grants_v1();
    long long output = echo_int(value);
    direct_result(&result_align8.kind, &result_align8.payload.failure, &output, 8);
    return (u32)&result_align8;
}

u32 reml_component_guarded_echo_string(u32 pointer, u32 length) {
    reml_wasm_seal_launch_grants_v1();
    return direct_aggregate_result(reml_component_echo_string(pointer, length), 8, 4);
}

u32 reml_component_guarded_echo_list(u32 pointer, u32 length) {
    reml_wasm_seal_launch_grants_v1();
    return direct_aggregate_result(reml_component_echo_list(pointer, length), 8, 4);
}

u32 reml_component_guarded_echo_record(long long x, long long y) {
    reml_wasm_seal_launch_grants_v1();
    return direct_aggregate_result(reml_component_echo_record(x, y), 16, 8);
}

u32 reml_component_guarded_echo_variant(u32 tag, long long payload) {
    reml_wasm_seal_launch_grants_v1();
    return direct_aggregate_result(reml_component_echo_variant(tag, payload), 16, 8);
}

u32 reml_component_guarded_echo_option(u32 tag, long long payload) {
    reml_wasm_seal_launch_grants_v1();
    return direct_aggregate_result(reml_component_echo_option(tag, payload), 16, 8);
}

u32 reml_component_guarded_echo_result(u32 tag, long long payload) {
    reml_wasm_seal_launch_grants_v1();
    return direct_aggregate_result(reml_component_echo_result(tag, payload), 16, 8);
}

void reml_component_guarded_post4(u32 pointer) {
    reml_component_run_post_return(pointer);
}

void reml_component_guarded_post8(u32 pointer) {
    component_aligned_result *result = (component_aligned_result *)pointer;
    if (result->kind) {
        mem_free(result->payload.failure.cleanup_failures);
        result->payload.failure.cleanup_failures = (void *)0;
    }
}
#endif
