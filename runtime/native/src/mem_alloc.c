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
#elif !defined(DEBUG)
#include <pthread.h>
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

/* ========== Thread-local small-object slab allocator ========== */

#if !defined(REML_PLATFORM_WINDOWS) && !defined(DEBUG)
#define REML_USE_SLAB_ALLOC 1

enum {
    REML_SLAB_NUM_CLASSES = 7,
    REML_SLAB_CHUNK_SHIFT = 16,
    REML_SLAB_CHUNK_SIZE = 1u << REML_SLAB_CHUNK_SHIFT,
    REML_SLAB_HEADER_SIZE = 128,
    REML_SLAB_DIR_SLOTS = 32768,
    REML_SLAB_DIR_TOMBSTONE = 1,
};

#define REML_SLAB_CHUNK_MASK (~(uintptr_t)(REML_SLAB_CHUNK_SIZE - 1))
#define REML_SLAB_MAGIC 0x52454D4C534C4142ULL

static const uint32_t k_slab_slot_sizes[REML_SLAB_NUM_CLASSES] = {
    16, 24, 32, 48, 64, 96, 128
};

static inline int reml_slab_class_for_total(size_t total_size) {
    if (total_size <= 16) return 0;
    if (total_size <= 24) return 1;
    if (total_size <= 32) return 2;
    if (total_size <= 48) return 3;
    if (total_size <= 64) return 4;
    if (total_size <= 96) return 5;
    if (total_size <= 128) return 6;
    return -1;
}

typedef struct reml_slab_slot {
    struct reml_slab_slot* next;
} reml_slab_slot_t;

struct reml_slab_pool;

typedef struct reml_slab_chunk {
    uint64_t magic;
    struct reml_slab_pool* owner;
    struct reml_slab_chunk* next;
    struct reml_slab_chunk* prev;
    reml_slab_slot_t* local_free;
    _Atomic(uintptr_t) remote_free;
    uint32_t size_class;
    uint32_t slot_size;
    uint32_t capacity;
    uint32_t used_bump;
    uint32_t in_use;
    _Atomic(uint32_t) remote_count;
    bool full;
} reml_slab_chunk_t;

_Static_assert(sizeof(reml_slab_chunk_t) <= REML_SLAB_HEADER_SIZE,
               "slab chunk header must fit in 128 bytes");

typedef struct reml_slab_pool {
    reml_slab_chunk_t* active[REML_SLAB_NUM_CLASSES];
    /* Chunks that may have a free slot. */
    reml_slab_chunk_t* chunks[REML_SLAB_NUM_CLASSES];
    /* Chunks found exhausted. Keeping them apart bounds the search for a free slot. */
    reml_slab_chunk_t* full[REML_SLAB_NUM_CLASSES];
} reml_slab_pool_t;

/* Global chunk directory for O(1) lock-free lookup in mem_free (seqlock-protected). */
static _Atomic(uintptr_t) g_slab_dir[REML_SLAB_DIR_SLOTS];
static _Atomic(uint64_t) g_slab_dir_seq = 0;
static atomic_flag g_slab_dir_lock = ATOMIC_FLAG_INIT;
static size_t g_slab_dir_count = 0;

static pthread_key_t g_slab_pool_key;
static pthread_once_t g_slab_pool_once = PTHREAD_ONCE_INIT;
static _Thread_local reml_slab_pool_t* tls_slab_pool = NULL;
static _Thread_local bool tls_slab_exited = false;

static inline size_t reml_slab_dir_hash(uintptr_t addr) {
    uint64_t x = (uint64_t)(addr >> REML_SLAB_CHUNK_SHIFT);
    x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9ULL;
    x = (x ^ (x >> 27)) * 0x94d049bb133111ebULL;
    return (size_t)(x ^ (x >> 31)) & (REML_SLAB_DIR_SLOTS - 1);
}

static bool reml_slab_dir_insert(uintptr_t addr) {
    while (atomic_flag_test_and_set_explicit(&g_slab_dir_lock, memory_order_acquire)) {}
    if (g_slab_dir_count * 2 >= REML_SLAB_DIR_SLOTS) {
        atomic_flag_clear_explicit(&g_slab_dir_lock, memory_order_release);
        return false;
    }
    uint64_t seq = atomic_load_explicit(&g_slab_dir_seq, memory_order_relaxed);
    atomic_store_explicit(&g_slab_dir_seq, seq + 1, memory_order_release);

    size_t idx = reml_slab_dir_hash(addr);
    size_t first_tombstone = SIZE_MAX;
    for (size_t step = 0; step < REML_SLAB_DIR_SLOTS; ++step) {
        uintptr_t cur = atomic_load_explicit(&g_slab_dir[idx], memory_order_relaxed);
        if (cur == 0) {
            size_t dst = first_tombstone != SIZE_MAX ? first_tombstone : idx;
            atomic_store_explicit(&g_slab_dir[dst], addr, memory_order_relaxed);
            g_slab_dir_count += 1;
            break;
        }
        if (cur == REML_SLAB_DIR_TOMBSTONE && first_tombstone == SIZE_MAX) {
            first_tombstone = idx;
        }
        idx = (idx + 1) & (REML_SLAB_DIR_SLOTS - 1);
    }

    atomic_store_explicit(&g_slab_dir_seq, seq + 2, memory_order_release);
    atomic_flag_clear_explicit(&g_slab_dir_lock, memory_order_release);
    return true;
}

static void reml_slab_dir_remove(uintptr_t addr) {
    while (atomic_flag_test_and_set_explicit(&g_slab_dir_lock, memory_order_acquire)) {}
    uint64_t seq = atomic_load_explicit(&g_slab_dir_seq, memory_order_relaxed);
    atomic_store_explicit(&g_slab_dir_seq, seq + 1, memory_order_release);

    size_t idx = reml_slab_dir_hash(addr);
    for (size_t step = 0; step < REML_SLAB_DIR_SLOTS; ++step) {
        uintptr_t cur = atomic_load_explicit(&g_slab_dir[idx], memory_order_relaxed);
        if (cur == 0) {
            break;
        }
        if (cur == addr) {
            atomic_store_explicit(&g_slab_dir[idx], REML_SLAB_DIR_TOMBSTONE, memory_order_relaxed);
            if (g_slab_dir_count > 0) {
                g_slab_dir_count -= 1;
            }
            break;
        }
        idx = (idx + 1) & (REML_SLAB_DIR_SLOTS - 1);
    }

    atomic_store_explicit(&g_slab_dir_seq, seq + 2, memory_order_release);
    atomic_flag_clear_explicit(&g_slab_dir_lock, memory_order_release);
}

static inline bool reml_slab_dir_contains(uintptr_t addr) {
    for (;;) {
        uint64_t s1 = atomic_load_explicit(&g_slab_dir_seq, memory_order_acquire);
        if ((s1 & 1u) != 0) {
            continue;
        }
        bool found = false;
        size_t idx = reml_slab_dir_hash(addr);
        for (size_t step = 0; step < REML_SLAB_DIR_SLOTS; ++step) {
            uintptr_t cur = atomic_load_explicit(&g_slab_dir[idx], memory_order_relaxed);
            if (cur == 0) {
                break;
            }
            if (cur == addr) {
                found = true;
                break;
            }
            idx = (idx + 1) & (REML_SLAB_DIR_SLOTS - 1);
        }
        uint64_t s2 = atomic_load_explicit(&g_slab_dir_seq, memory_order_acquire);
        if (s1 == s2) {
            return found;
        }
    }
}

static void reml_slab_chunk_drain_remote(reml_slab_chunk_t* chunk) {
    uintptr_t head = atomic_exchange_explicit(&chunk->remote_free, 0, memory_order_acquire);
    if (head == 0) {
        return;
    }
    uint32_t drained = 0;
    reml_slab_slot_t* slot = (reml_slab_slot_t*)head;
    while (slot != NULL) {
        reml_slab_slot_t* next = slot->next;
        slot->next = chunk->local_free;
        chunk->local_free = slot;
        drained += 1;
        slot = next;
    }
    atomic_fetch_sub_explicit(&chunk->remote_count, drained, memory_order_relaxed);
    chunk->in_use -= drained;
}

/** @brief Links a chunk at the head of the list matching its `full` flag. */
static void reml_slab_chunk_link(reml_slab_pool_t* pool, reml_slab_chunk_t* chunk, bool full) {
    reml_slab_chunk_t** head = full ? &pool->full[chunk->size_class] : &pool->chunks[chunk->size_class];
    chunk->full = full;
    chunk->prev = NULL;
    chunk->next = *head;
    if (*head != NULL) {
        (*head)->prev = chunk;
    }
    *head = chunk;
}

static void reml_slab_chunk_unlink(reml_slab_pool_t* pool, reml_slab_chunk_t* chunk) {
    if (chunk->prev != NULL) {
        chunk->prev->next = chunk->next;
    } else if (chunk->full) {
        pool->full[chunk->size_class] = chunk->next;
    } else {
        pool->chunks[chunk->size_class] = chunk->next;
    }
    if (chunk->next != NULL) {
        chunk->next->prev = chunk->prev;
    }
}

static void reml_slab_pool_destroy(void* arg) {
    reml_slab_pool_t* pool = (reml_slab_pool_t*)arg;
    if (pool == NULL) {
        return;
    }
    tls_slab_pool = NULL;
    tls_slab_exited = true;
    for (int list = 0; list < 2 * REML_SLAB_NUM_CLASSES; ++list) {
        int cls = list / 2;
        reml_slab_chunk_t* chunk = list % 2 != 0 ? pool->full[cls] : pool->chunks[cls];
        while (chunk != NULL) {
            reml_slab_chunk_t* next = chunk->next;
            reml_slab_chunk_drain_remote(chunk);
            if (chunk->in_use == 0) {
                reml_slab_dir_remove((uintptr_t)chunk);
                free(chunk);
            } else {
                chunk->owner = NULL;
                chunk->next = NULL;
                chunk->prev = NULL;
            }
            chunk = next;
        }
    }
    free(pool);
}

static void reml_slab_init_key(void) {
    pthread_key_create(&g_slab_pool_key, reml_slab_pool_destroy);
}

static reml_slab_pool_t* reml_slab_get_pool(void) {
    if (tls_slab_pool != NULL) {
        return tls_slab_pool;
    }
    if (tls_slab_exited) {
        return NULL;
    }
    pthread_once(&g_slab_pool_once, reml_slab_init_key);
    reml_slab_pool_t* pool = (reml_slab_pool_t*)calloc(1, sizeof(reml_slab_pool_t));
    if (pool == NULL) {
        return NULL;
    }
    if (pthread_setspecific(g_slab_pool_key, pool) != 0) {
        free(pool);
        return NULL;
    }
    tls_slab_pool = pool;
    return pool;
}

static reml_slab_chunk_t* reml_slab_chunk_new(reml_slab_pool_t* pool, int cls) {
    void* raw = NULL;
    if (posix_memalign(&raw, REML_SLAB_CHUNK_SIZE, REML_SLAB_CHUNK_SIZE) != 0 || raw == NULL) {
        return NULL;
    }
    if (!reml_slab_dir_insert((uintptr_t)raw)) {
        free(raw);
        return NULL;
    }
    reml_slab_chunk_t* chunk = (reml_slab_chunk_t*)raw;
    uint32_t slot_size = k_slab_slot_sizes[cls];
    chunk->magic = REML_SLAB_MAGIC;
    chunk->owner = pool;
    chunk->local_free = NULL;
    atomic_init(&chunk->remote_free, 0);
    chunk->size_class = (uint32_t)cls;
    chunk->slot_size = slot_size;
    chunk->capacity = (REML_SLAB_CHUNK_SIZE - REML_SLAB_HEADER_SIZE) / slot_size;
    chunk->used_bump = 0;
    chunk->in_use = 0;
    atomic_init(&chunk->remote_count, 0);
    reml_slab_chunk_link(pool, chunk, false);
    return chunk;
}

static inline void* reml_slab_chunk_pop(reml_slab_chunk_t* chunk) {
    reml_slab_slot_t* slot = chunk->local_free;
    if (slot != NULL) {
        chunk->local_free = slot->next;
        chunk->in_use += 1;
        return slot;
    }
    if (chunk->used_bump < chunk->capacity) {
        void* ptr = (char*)chunk + REML_SLAB_HEADER_SIZE +
                    (size_t)chunk->used_bump * chunk->slot_size;
        chunk->used_bump += 1;
        chunk->in_use += 1;
        return ptr;
    }
    return NULL;
}

static void* reml_slab_alloc_slow(reml_slab_pool_t* pool, int cls) {
    // Every step returns or moves one chunk away, so the cost is amortized over earlier frees.
    while (pool->chunks[cls] != NULL) {
        reml_slab_chunk_t* chunk = pool->chunks[cls];
        reml_slab_chunk_drain_remote(chunk);
        void* slot = reml_slab_chunk_pop(chunk);
        if (slot != NULL) {
            pool->active[cls] = chunk;
            return slot;
        }
        reml_slab_chunk_unlink(pool, chunk);
        reml_slab_chunk_link(pool, chunk, true);
    }
    // Other threads cannot relink a chunk, so look for their frees before taking new memory.
    for (reml_slab_chunk_t* chunk = pool->full[cls]; chunk != NULL; chunk = chunk->next) {
        if (atomic_load_explicit(&chunk->remote_free, memory_order_relaxed) == 0) {
            continue;
        }
        reml_slab_chunk_unlink(pool, chunk);
        reml_slab_chunk_link(pool, chunk, false);
        reml_slab_chunk_drain_remote(chunk);
        pool->active[cls] = chunk;
        return reml_slab_chunk_pop(chunk);
    }
    reml_slab_chunk_t* fresh = reml_slab_chunk_new(pool, cls);
    if (fresh == NULL) {
        return NULL;
    }
    pool->active[cls] = fresh;
    return reml_slab_chunk_pop(fresh);
}

static inline void* reml_slab_alloc(int cls) {
    reml_slab_pool_t* pool = reml_slab_get_pool();
    if (pool == NULL) {
        return NULL;
    }
    reml_slab_chunk_t* active = pool->active[cls];
    if (active != NULL) {
        void* slot = reml_slab_chunk_pop(active);
        if (slot != NULL) {
            return slot;
        }
    }
    return reml_slab_alloc_slow(pool, cls);
}

static bool reml_slab_free(reml_object_header_t* header) {
    uintptr_t chunk_addr = (uintptr_t)header & REML_SLAB_CHUNK_MASK;
    if (!reml_slab_dir_contains(chunk_addr)) {
        return false;
    }
    reml_slab_chunk_t* chunk = (reml_slab_chunk_t*)chunk_addr;
    if (chunk->magic != REML_SLAB_MAGIC) {
        return false;
    }
    reml_slab_pool_t* pool = tls_slab_pool;
    if (pool != NULL && chunk->owner == pool) {
        reml_slab_slot_t* slot = (reml_slab_slot_t*)header;
        slot->next = chunk->local_free;
        chunk->local_free = slot;
        chunk->in_use -= 1;
        if (chunk->in_use == 0 && chunk != pool->active[chunk->size_class]) {
            reml_slab_chunk_unlink(pool, chunk);
            reml_slab_dir_remove(chunk_addr);
            free(chunk);
        } else if (chunk->full) {
            reml_slab_chunk_unlink(pool, chunk);
            reml_slab_chunk_link(pool, chunk, false);
        }
        return true;
    }

    // Cross-thread or orphaned chunk free: push onto lock-free MPSC remote_free list.
    reml_slab_slot_t* slot = (reml_slab_slot_t*)header;
    uintptr_t old_head = atomic_load_explicit(&chunk->remote_free, memory_order_relaxed);
    do {
        slot->next = (reml_slab_slot_t*)old_head;
    } while (!atomic_compare_exchange_weak_explicit(
        &chunk->remote_free, &old_head, (uintptr_t)slot,
        memory_order_release, memory_order_relaxed));
    atomic_fetch_add_explicit(&chunk->remote_count, 1, memory_order_relaxed);
    return true;
}
#endif /* !REML_PLATFORM_WINDOWS && !DEBUG */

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
#elif defined(REML_USE_SLAB_ALLOC)
    void* raw_ptr = NULL;
    int slab_class = reml_slab_class_for_total(total_size);
    if (slab_class >= 0) {
        raw_ptr = reml_slab_alloc(slab_class);
    }
    if (raw_ptr == NULL) {
        raw_ptr = malloc(total_size);
    }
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
#elif defined(REML_USE_SLAB_ALLOC)
    if (!reml_slab_free(header)) {
        free(header);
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
