#ifndef REML_EFFECT_STACK_H
#define REML_EFFECT_STACK_H

/**
 * @file effects/stack.h
 * @brief Effect handler stack management API.
 */

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/**
 * @brief Effect handler function signature.
 *
 * @param[in] resume_ptr Opaque resume frame pointer.
 * @param[in] payload Payload passed to perform.
 * @param[in] env_ptr Handler environment pointer.
 * @return Handler result value.
 */
typedef void* (*reml_effect_handler_fn)(void* resume_ptr, void* payload, void* env_ptr);

/**
 * @brief One frame on the effect stack.
 */
typedef struct {
    const char* effect_name; /**< Effect name. */
    void* handler_ptr;       /**< Handler function pointer. */
    void* resume_fn_ptr;     /**< Resume function pointer. */
    void* handler_env_ptr;   /**< Handler environment pointer. */
    void* handle_scope_ptr;  /**< Opaque pointer to the corresponding handle boundary. */
    uint8_t resumed;         /**< Flag indicating whether the continuation has been resumed. */
} reml_effect_frame_t;

/**
 * @brief Stack containing an array of effect frames.
 */
typedef struct {
    reml_effect_frame_t* frames; /**< Frame array. */
    size_t len;                  /**< Number of active frames. */
    size_t cap;                  /**< Allocated array capacity. */
} reml_effect_stack_t;

/** Suspended frames that an active operation clause cannot dispatch to. */
typedef struct reml_effect_stack_mask {
    reml_effect_stack_t* stack;
    size_t first;
    size_t end;
    struct reml_effect_stack_mask* previous;
} reml_effect_stack_mask_t;

/** Returns the current thread's active clause masks for continuation save and restore. */
reml_effect_stack_mask_t** reml_effect_stack_mask_slot(void);

/** 現在のスレッドが、専用のハンドラの積み場所を使うかを切り替える。 */
void reml_effect_stack_use_thread_local(int enabled);

/**
 * @brief Returns the effect stack for the current execution context.
 *
 * @return Current stack, or the global stack if unset.
 */
reml_effect_stack_t* reml_effect_stack_current(void);
/**
 * @brief Gets the global effect stack.
 *
 * @return Global stack.
 */
reml_effect_stack_t* reml_effect_stack_global(void);
/**
 * @brief Resets the global effect stack to empty.
 */
void reml_effect_stack_reset_global(void);

/**
 * @brief Creates a new effect stack on the heap.
 *
 * @return Newly created stack.
 *
 * @note Calls `panic` if allocation fails.
 */
reml_effect_stack_t* reml_effect_stack_new(void);
/**
 * @brief Frees a heap-allocated effect stack.
 *
 * @param[in] stack Stack to free. A null pointer is a no-op.
 */
void reml_effect_stack_free(reml_effect_stack_t* stack);
/**
 * @brief Clones an effect stack.
 *
 * @param[in] stack Source stack.
 * @return Cloned stack, or NULL if `stack == NULL`.
 *
 * @note Calls `panic` if allocating the frame array fails.
 */
reml_effect_stack_t* reml_effect_stack_clone(reml_effect_stack_t* stack);

/**
 * @brief Pushes an effect handler frame onto the current stack.
 *
 * @param[in] effect_name Effect name, which may be NULL.
 * @param[in] handler_ptr Handler function pointer.
 * @param[in] resume_fn_ptr Resume function pointer.
 * @param[in] handler_env_ptr Handler environment pointer.
 * @return Always one.
 */
int reml_effect_stack_push(const char* effect_name,
                           void* handler_ptr,
                           void* resume_fn_ptr,
                           void* handler_env_ptr,
                           void* handle_scope_ptr);

/** @brief Returns the depth of the current stack. */
size_t reml_effect_stack_depth(void);

/** @brief Rewinds the current stack to the given depth. */
void reml_effect_stack_unwind_to(size_t depth);
/**
 * @brief Pops the top frame from the current stack.
 *
 * @param[out] out_frame Receives the popped frame. May be NULL.
 * @return One on success, or zero if the stack is empty.
 */
int reml_effect_stack_pop(reml_effect_frame_t* out_frame);
/**
 * @brief Finds the most recent frame for the given effect.
 *
 * @param[in] effect_name Effect to find. A null name produces NULL.
 * @return Pointer to the matching frame, or NULL if none matches.
 */
reml_effect_frame_t* reml_effect_stack_find(const char* effect_name);

#ifdef __cplusplus
}
#endif

#endif /* REML_EFFECT_STACK_H */
