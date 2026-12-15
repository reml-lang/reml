#ifndef REML_ATOMIC_H
#define REML_ATOMIC_H

/**
 * @file reml_atomic.h
 * @brief Minimal compatibility layer for atomic operations.
 *
 * On MSVC, Win32 Interlocked operations provide the required subset of `stdatomic.h`.
 * Other compilers use C11 `<stdatomic.h>` directly.
 */

#include "reml_platform.h"
#include <stdint.h>
#include <stddef.h>

#if REML_COMPILER_MSVC
#include <windows.h>

/** @brief MSVC-compatible atomic type for the 32-bit reference count in an object header. */
typedef volatile LONG reml_atomic_u32_t;

/** @brief MSVC-compatible atomic type for unsigned 64-bit counters. */
typedef volatile LONG64 atomic_uint_fast64_t;
/** @brief MSVC-compatible atomic type for `size_t` counters. */
typedef volatile LONG64 atomic_size_t;

/**
 * @brief MSVC-compatible memory order enumeration.
 *
 * The current Interlocked implementation accepts the `order` argument for compatibility.
 * Actual ordering follows the guarantees of the Win32 atomic API.
 */
typedef enum {
    memory_order_relaxed = 0,
    memory_order_consume,
    memory_order_acquire,
    memory_order_release,
    memory_order_acq_rel,
    memory_order_seq_cst
} memory_order;

/**
 * @brief Loads a 64-bit atomic value.
 *
 * @param[in] obj Object to load.
 * @param[in] order Requested memory order, unused by the MSVC implementation.
 * @return The loaded value.
 */
static inline uint64_t atomic_load_explicit(const atomic_uint_fast64_t* obj,
                                            memory_order order) {
    (void)order;
    return (uint64_t)InterlockedCompareExchange64((volatile LONG64*)obj, 0, 0);
}

/**
 * @brief Stores a 64-bit atomic value.
 *
 * @param[out] obj Object to update.
 * @param[in] value Value to store.
 * @param[in] order Requested memory order, unused by the MSVC implementation.
 */
static inline void atomic_store_explicit(atomic_uint_fast64_t* obj,
                                         uint64_t value,
                                         memory_order order) {
    (void)order;
    InterlockedExchange64((volatile LONG64*)obj, (LONG64)value);
}

/**
 * @brief Adds to a 64-bit atomic value and returns its previous value.
 *
 * @param[in,out] obj Counter to update.
 * @param[in] value Amount to add.
 * @param[in] order Requested memory order, unused by the MSVC implementation.
 * @return The value before addition.
 */
static inline uint64_t atomic_fetch_add_explicit(atomic_uint_fast64_t* obj,
                                                 uint64_t value,
                                                 memory_order order) {
    (void)order;
    return (uint64_t)InterlockedExchangeAdd64((volatile LONG64*)obj,
                                              (LONG64)value);
}

/**
 * @brief Loads an `atomic_size_t` value.
 *
 * @param[in] obj Object to load.
 * @return The loaded value.
 */
static inline size_t atomic_load(const atomic_size_t* obj) {
    return (size_t)InterlockedCompareExchange64((volatile LONG64*)obj, 0, 0);
}

/**
 * @brief Adds to an `atomic_size_t` value and returns its previous value.
 *
 * @param[in,out] obj Counter to update.
 * @param[in] value Amount to add.
 * @return The value before addition.
 */
static inline size_t atomic_fetch_add(atomic_size_t* obj, size_t value) {
    return (size_t)InterlockedExchangeAdd64((volatile LONG64*)obj,
                                            (LONG64)value);
}

/**
 * @brief Stores an `atomic_size_t` value.
 *
 * @param[out] obj Object to update.
 * @param[in] value Value to store.
 */
static inline void atomic_store(atomic_size_t* obj, size_t value) {
    InterlockedExchange64((volatile LONG64*)obj, (LONG64)value);
}

#else
#include <stdatomic.h>
typedef _Atomic uint_least32_t reml_atomic_u32_t;
#endif /* REML_COMPILER_MSVC */

/** @brief Loads the 32-bit reference count with the requested memory order. */
static inline uint32_t reml_atomic_u32_load(const reml_atomic_u32_t* obj,
                                            memory_order order) {
#if REML_COMPILER_MSVC
    (void)order;
    return (uint32_t)InterlockedCompareExchange((volatile LONG*)obj, 0, 0);
#else
    return (uint32_t)atomic_load_explicit(obj, order);
#endif
}

/** @brief Stores the 32-bit reference count with the requested memory order. */
static inline void reml_atomic_u32_store(reml_atomic_u32_t* obj,
                                         uint32_t value,
                                         memory_order order) {
#if REML_COMPILER_MSVC
    (void)order;
    InterlockedExchange((volatile LONG*)obj, (LONG)value);
#else
    atomic_store_explicit(obj, value, order);
#endif
}

/** @brief Adds to the 32-bit reference count and returns its previous value. */
static inline uint32_t reml_atomic_u32_fetch_add(reml_atomic_u32_t* obj,
                                                 uint32_t value,
                                                 memory_order order) {
#if REML_COMPILER_MSVC
    (void)order;
    return (uint32_t)InterlockedExchangeAdd((volatile LONG*)obj, (LONG)value);
#else
    return (uint32_t)atomic_fetch_add_explicit(obj, value, order);
#endif
}

/** @brief Subtracts from the 32-bit reference count and returns its previous value. */
static inline uint32_t reml_atomic_u32_fetch_sub(reml_atomic_u32_t* obj,
                                                 uint32_t value,
                                                 memory_order order) {
#if REML_COMPILER_MSVC
    (void)order;
    return (uint32_t)InterlockedExchangeAdd((volatile LONG*)obj, -(LONG)value);
#else
    return (uint32_t)atomic_fetch_sub_explicit(obj, value, order);
#endif
}

#endif /* REML_ATOMIC_H */
