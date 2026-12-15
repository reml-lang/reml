/* Canonical ABI conformance adapter used to lock Reml's initial WIT mapping. */

typedef unsigned char u8;
typedef unsigned int u32;
typedef long long i64;

extern u8 __heap_base;
static u32 cursor;

static u32 align_to(u32 value, u32 alignment) {
    if (alignment <= 1u) return value;
    return (value + alignment - 1u) & ~(alignment - 1u);
}

static void ensure_memory(u32 end) {
    u32 current = __builtin_wasm_memory_size(0) * 65536u;
    if (end <= current) return;
    u32 pages = (end - current + 65535u) / 65536u;
    if (__builtin_wasm_memory_grow(0, pages) == (u32)-1) __builtin_trap();
}

u32 reml_component_realloc(u32 old_pointer, u32 old_size, u32 alignment, u32 new_size) {
    if (new_size == 0u) return 0u;
    if (cursor == 0u) cursor = align_to((u32)&__heap_base, 8u);
    u32 result = align_to(cursor, alignment == 0u ? 1u : alignment);
    ensure_memory(result + new_size);
    if (old_pointer != 0u) {
        u32 copied = old_size < new_size ? old_size : new_size;
        for (u32 index = 0; index < copied; index++)
            ((u8 *)result)[index] = ((u8 *)old_pointer)[index];
    }
    cursor = result + new_size;
    return result;
}

void reml_component_initialize(void) {}

static u32 return_area(u32 size, u32 alignment) {
    return reml_component_realloc(0u, 0u, alignment, size);
}

u32 echo_string(u32 pointer, u32 length) {
    u32 result = return_area(8u, 4u);
    ((u32 *)result)[0] = pointer;
    ((u32 *)result)[1] = length;
    return result;
}

u32 echo_list(u32 pointer, u32 length) {
    return echo_string(pointer, length);
}

u32 echo_record(i64 x, i64 y) {
    u32 result = return_area(16u, 8u);
    ((i64 *)result)[0] = x;
    ((i64 *)result)[1] = y;
    return result;
}

u32 echo_variant(u32 tag, i64 payload) {
    u32 result = return_area(16u, 8u);
    ((u8 *)result)[0] = (u8)tag;
    ((i64 *)(result + 8u))[0] = payload;
    return result;
}

u32 echo_option(u32 tag, i64 payload) {
    return echo_variant(tag, payload);
}

u32 echo_result(u32 tag, i64 pointer_or_value, u32 length) {
    u32 result = return_area(16u, 8u);
    ((u8 *)result)[0] = (u8)tag;
    if (tag == 0u) {
        ((i64 *)(result + 8u))[0] = pointer_or_value;
    } else {
        ((u32 *)(result + 8u))[0] = (u32)pointer_or_value;
        ((u32 *)(result + 8u))[1] = length;
    }
    return result;
}

u32 echo_enum(u32 value) { return value; }
u32 echo_flags(u32 value) { return value; }
