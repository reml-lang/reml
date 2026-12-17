/**
 * @file mem_alloc.c
 * @brief Runtime heap allocation, deallocation, and type tag operations.
 *
 * Allocates 8-byte-aligned storage, initializes the object header,
 * and returns a pointer to the payload.
 */

#include "../include/reml_runtime.h"
#include "../include/reml_atomic.h"
#include <stdlib.h>
#include <string.h>

#ifdef REML_PLATFORM_WINDOWS
#include <windows.h>
#endif

/* ========== Debug support ========== */

#ifdef DEBUG
#include <stdio.h>

// Tracks allocations in debug builds only.
static atomic_size_t alloc_count = 0;
static atomic_size_t free_count = 0;

/** @brief Prints allocation, free, and estimated leak counts to stderr for debugging. */
void reml_debug_print_alloc_stats(void) {
    size_t allocs = atomic_load(&alloc_count);
    size_t frees = atomic_load(&free_count);
    fprintf(stderr, "[DEBUG] Total allocations: %zu, frees: %zu, leaked: %zu\n",
            allocs, frees, allocs - frees);
}

/** @brief Returns the cumulative allocation count for debugging. */
size_t reml_debug_get_alloc_count(void) {
    return atomic_load(&alloc_count);
}

/** @brief Returns the cumulative free count for debugging. */
size_t reml_debug_get_free_count(void) {
    return atomic_load(&free_count);
}
#endif

/* ========== Helpers ========== */

/**
 * @brief Rounds a size up to an 8-byte boundary.
 *
 * @param[in] size Unrounded size in bytes.
 * @return Size rounded up to an 8-byte boundary.
 */
static inline size_t align_to_8(size_t size) {
    return (size + 7) & ~(size_t)7;
}

/* ========== Memory allocation ========== */

/* Typed Rust payloads follow Rust's existing out-of-memory termination policy.
 * The shared implementation preserves the public mem_alloc panic policy, layout, and release contract.
 * This entry point is internal to the runtime and stays out of the public header.
 */
#if defined(__GNUC__) || defined(__clang__)
__attribute__((visibility("hidden")))
#endif
void* reml_private_mem_alloc_try(size_t size) {
    // Round up to an 8-byte boundary.
    size_t aligned_size = align_to_8(size);

    // Compute the size of the header and payload.
    size_t total_size = sizeof(reml_object_header_t) + aligned_size;

#ifdef REML_PLATFORM_WINDOWS
    void* raw_ptr = VirtualAlloc(NULL, total_size, MEM_COMMIT | MEM_RESERVE,
                                 PAGE_READWRITE);
#else
    void* raw_ptr = malloc(total_size);
#endif
    if (raw_ptr == NULL) {
        return NULL;
    }

    // Initialize the header.
    reml_object_header_t* header = (reml_object_header_t*)raw_ptr;
    reml_atomic_u32_store(&header->refcount, 1, memory_order_relaxed);
    header->type_tag = 0;  // The caller sets the type tag, which may be left unset in Phase 1.

    // Zero the payload to avoid exposing uninitialized data.
    void* payload = (char*)raw_ptr + sizeof(reml_object_header_t);
    memset(payload, 0, aligned_size);

#ifdef DEBUG
    atomic_fetch_add(&alloc_count, 1);
    fprintf(stderr, "[DEBUG] mem_alloc: size=%zu, aligned=%zu, ptr=%p\n",
            size, aligned_size, payload);
#endif

    // Return the payload pointer, keeping the header internal to the allocator.
    return payload;
}

/**
 * @brief Allocates heap storage with an object header and returns the payload pointer.
 *
 * @param[in] size Requested payload size in bytes.
 * @return Pointer to the start of the allocated payload.
 *
 * @note Calls `panic` without returning if allocation fails.
 */
void* mem_alloc(size_t size) {
    void* payload = reml_private_mem_alloc_try(size);
    if (payload == NULL) {
#ifdef REML_PLATFORM_WINDOWS
        panic("Memory allocation failed (VirtualAlloc)");
#else
        panic("Memory allocation failed");
#endif
    }
    return payload;
}

/* ========== Memory release ========== */

/**
 * @brief Releases storage allocated by `mem_alloc`.
 *
 * @param[in] ptr Pointer to the start of the payload, which may be NULL.
 */
void mem_free(void* ptr) {
    if (ptr == NULL) {
        // Skip null pointers.
        return;
    }

    // Find the header from the payload pointer.
    reml_object_header_t* header = REML_GET_HEADER(ptr);

#ifdef DEBUG
    atomic_fetch_add(&free_count, 1);
    uint32_t refcount = reml_atomic_u32_load(&header->refcount, memory_order_relaxed);
    fprintf(stderr, "[DEBUG] mem_free: ptr=%p, refcount=%u, type_tag=%u\n",
            ptr, refcount, header->type_tag);

    // Detect double release in debug builds only.
    if (refcount == 0xDEADBEEF) {
        fprintf(stderr, "[ERROR] Double free detected at %p\n", ptr);
        panic("Double free detected");
    }

    // Mark as freed in debug builds only.
    reml_atomic_u32_store(&header->refcount, 0xDEADBEEF, memory_order_relaxed);
#endif

#ifdef REML_PLATFORM_WINDOWS
    if (VirtualFree(header, 0, MEM_RELEASE) == 0) {
#ifdef DEBUG
        fprintf(stderr, "[ERROR] VirtualFree failed for ptr=%p (error=%lu)\n",
                ptr, GetLastError());
#endif
        panic("VirtualFree failed");
    }
#else
    free(header);
#endif
}

/* ========== Utilities ========== */

/**
 * @brief Sets the object header's type tag.
 *
 * @param[in] ptr Payload pointer immediately after its header, which may be NULL.
 * @param[in] type_tag Type tag to set.
 */
void reml_set_type_tag(void* ptr, uint32_t type_tag) {
    if (ptr == NULL) {
        return;
    }

    reml_object_header_t* header = REML_GET_HEADER(ptr);
    // Keep the runtime-owned high bits (record metadata) when the tag is set again.
    header->type_tag = (header->type_tag & ~REML_TYPE_TAG_MASK) | (type_tag & REML_TYPE_TAG_MASK);
}

/**
 * @brief Gets the object header's type tag.
 *
 * @param[in] ptr Payload pointer immediately after its header, which may be NULL.
 * @return Type tag, or zero if the pointer is NULL.
 */
uint32_t reml_get_type_tag(void* ptr) {
    if (ptr == NULL) {
        return 0;
    }

    reml_object_header_t* header = REML_GET_HEADER(ptr);
    uint32_t tag = header->type_tag & REML_TYPE_TAG_MASK;
    if (tag == REML_TAG_PATH_POSIX || tag == REML_TAG_PATH_WINDOWS) {
        return REML_TAG_STRING;
    }
    if (tag == REML_TAG_C_STRUCT) {
        return REML_TAG_RECORD;
    }
    return tag == REML_TAG_UINT_BOX ? REML_TAG_INT : tag;
}

bool reml_path_has_native_style(void* value) {
    if (value == NULL) {
        return true;
    }
    // Legacy boxed paths have no explicit style and use the host interpretation.
#ifdef _WIN32
    return (REML_GET_HEADER(value)->type_tag & REML_TYPE_TAG_MASK) != REML_TAG_PATH_POSIX;
#else
    return (REML_GET_HEADER(value)->type_tag & REML_TYPE_TAG_MASK) != REML_TAG_PATH_WINDOWS;
#endif
}

bool reml_boxed_int_is_unsigned(void* ptr) {
    return ptr != NULL && (REML_GET_HEADER(ptr)->type_tag & REML_TYPE_TAG_MASK) == REML_TAG_UINT_BOX;
}
